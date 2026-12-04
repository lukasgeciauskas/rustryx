//! macOS and Linux: a lock file and a Unix socket beside it, in the user's runtime directory.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use web_time::Instant;

use futures::channel::mpsc::UnboundedSender;

use super::{HandOver, Launch, file_name, receive, send};

/// How long the instance waits for a start that connected to write it.
const READ_WAIT: Duration = Duration::from_secs(5);

/// The lock file and the socket for one app and user.
pub(super) struct Place {
    lock: PathBuf,
    socket: PathBuf,
}

/// The lock, held while the file is open, and the socket it guards.
pub(super) struct Lock {
    _file: File,
    listener: UnixListener,
}

impl Place {
    pub(super) fn new(app_id: &str) -> io::Result<Self> {
        let user = std::env::var("USER")
            .or_else(|_| std::env::var("LOGNAME"))
            .map(|user| file_name(&user))
            .unwrap_or_default();
        let dir = runtime_dir();
        let mut base = format!("rustryx-si.{}.{user}", file_name(app_id));
        // A socket's path has room for about a hundred bytes (104 on macOS, whose $TMPDIR is
        // long): a long name becomes a hash of itself.
        if dir.join(format!("{base}.sock")).as_os_str().len() > 100 {
            base = format!("rustryx-si.{:016x}", fnv1a(base.as_bytes()));
        }
        Ok(Self {
            lock: dir.join(format!("{base}.lock")),
            socket: dir.join(format!("{base}.sock")),
        })
    }

    /// Takes the lock and listens on the socket: `None` when another process holds the lock.
    pub(super) fn lock(&self) -> io::Result<Option<Lock>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(&self.lock)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // A socket left by an instance that ended without removing it.
        match std::fs::remove_file(&self.socket) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = UnixListener::bind(&self.socket)?;
        std::fs::set_permissions(&self.socket, std::fs::Permissions::from_mode(0o600))?;
        Ok(Some(Lock {
            _file: file,
            listener,
        }))
    }

    /// Writes `frame` to the lock's holder and waits for its answer, until `deadline`.
    pub(super) fn hand_over(&self, frame: &[u8], deadline: Instant) -> Result<(), HandOver> {
        let mut stream = match UnixStream::connect(&self.socket) {
            Ok(stream) => stream,
            // Nobody listens: the holder has just ended (or hasn't bound its socket yet), so
            // claim again.
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                ) =>
            {
                return Err(HandOver::Gone);
            }
            Err(error) => return Err(HandOver::Failed(error)),
        };
        let wait = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        stream
            .set_read_timeout(Some(wait))
            .and_then(|()| stream.set_write_timeout(Some(wait)))
            .map_err(HandOver::Failed)?;
        send(&mut stream, frame).map_err(HandOver::Failed)
    }
}

/// Serves the socket on a thread of its own until the process ends: each start is answered
/// and sent to `sender`.
pub(super) fn serve(lock: Lock, sender: UnboundedSender<Launch>) -> io::Result<()> {
    std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            // The lock file stays open (held) as long as this thread runs.
            let Lock { _file, listener } = lock;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    // Out of descriptors, say: don't spin.
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let _ = stream.set_read_timeout(Some(READ_WAIT));
                let _ = stream.set_write_timeout(Some(READ_WAIT));
                if let Ok(launch) = receive(&mut stream) {
                    let _ = sender.unbounded_send(launch);
                }
            }
        })?;
    Ok(())
}

/// FNV-1a, 64 bits: a short name that stays the same from run to run.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The user's runtime directory: `$XDG_RUNTIME_DIR` on Linux (private to the user), the
/// per-user `$TMPDIR` on macOS, else the temporary directory.
fn runtime_dir() -> PathBuf {
    #[cfg(not(target_os = "macos"))]
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
        return dir.into();
    }
    std::env::temp_dir()
}
