//! One running instance of a desktop app per user (a Rustryx extension; Astryx has none): a
//! second start hands what it was started with to the instance already running, which brings
//! its window forward, and ends. LAM ASM's Windows app does this through Wails'
//! `SingleInstanceLock` (its bridge B-01); [`claim`] is the same for a Rustryx app.
//!
//! ```no_run
//! use rustryx_primitives::single_instance::{self, Claim};
//!
//! fn main() {
//!     // First thing, before the app starts its platform (and before it shows anything).
//!     let instance = match single_instance::claim("Company.Product") {
//!         Claim::Primary(instance) => instance,
//!         // The running instance has this start's command line now: nothing else to do.
//!         Claim::Secondary => return,
//!     };
//!     // ... gpui_platform::application().run(move |cx| started(instance, cx));
//! #   let _ = instance;
//! }
//!
//! fn started(instance: single_instance::Primary, cx: &mut gpui::App) {
//!     // Each later start, on the main thread: its arguments and working directory.
//!     instance.listen(cx, |launch, cx| {
//!         // Bring the window forward (or open it from the tray), open launch.args' route...
//!         let _ = (launch.args, cx);
//!     });
//! }
//! ```
//!
//! - **The id** names the app: one per app and user, the same in every version (Windows' app
//!   identity, `Company.Product`, is a good one). Each user has their own instance, and on
//!   Windows each sign-in session (a second session over Remote Desktop runs its own).
//! - **Windows:** a named pipe per user and session (`\\.\pipe\rustryx-single-instance.<id>.<SID>.<session>`)
//!   is both the lock and the line. The first start creates it (`FILE_FLAG_FIRST_PIPE_INSTANCE`,
//!   so only one can), admitting this user alone and nobody over the network, as LAM ASM's
//!   connector pipe does. A later start checks that the pipe's server runs as this user in
//!   this session, lets it take the foreground (`AllowSetForegroundWindow`: Windows lets the
//!   process the person just started bring a window forward, and that right passes to the
//!   first) and writes its command line. The lock ends with the process, however it ends.
//! - **macOS and Linux:** a lock file (`flock`) and a Unix socket beside it in the user's
//!   runtime directory (`$XDG_RUNTIME_DIR`; on macOS the per-user `$TMPDIR`). An app bundle
//!   started from the Finder or the Dock is single already on macOS (a second open goes to
//!   GPUI's `on_reopen`); the socket covers a binary started directly.
//! - **The web:** there is nothing to claim: [`claim`] always returns a primary whose
//!   [`Primary::listen`] does nothing.
//! - **When the running instance can't be told** within a few seconds (it hangs, or another
//!   user's process holds the name), the start runs on its own rather than not at all:
//!   [`Primary::is_single`] is false and [`Primary::unavailable`] says why.
//! - **No polling:** a thread waits on the pipe or socket and wakes only when a start
//!   arrives, so an idle app stays idle.

use std::path::PathBuf;
#[cfg(not(target_family = "wasm"))]
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::App;
use serde::{Deserialize, Serialize};

/// What a start of the app was started with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    /// Its command-line arguments, without the program's name. On Windows a start from a
    /// notification's click carries `--gpui-notification-activated` (fork patch R48).
    pub args: Vec<String>,
    /// The directory it started in, for relative paths among the arguments.
    pub cwd: Option<PathBuf>,
}

impl Launch {
    /// This process's start: its arguments and working directory.
    pub fn current() -> Self {
        Self {
            args: std::env::args_os()
                .skip(1)
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            cwd: std::env::current_dir().ok(),
        }
    }

    /// The value after `flag` (`--route /stats`, or `--route=/stats`), if the arguments
    /// have it.
    pub fn value_of(&self, flag: &str) -> Option<&str> {
        let mut args = self.args.iter();
        while let Some(arg) = args.next() {
            if arg == flag {
                return args.next().map(String::as_str);
            }
            if let Some(value) = arg
                .strip_prefix(flag)
                .and_then(|rest| rest.strip_prefix('='))
            {
                return Some(value);
            }
        }
        None
    }

    /// Whether the arguments include `flag`.
    pub fn has(&self, flag: &str) -> bool {
        self.args.iter().any(|arg| arg == flag)
    }
}

/// What [`claim`] found.
pub enum Claim {
    /// This process is the app's instance: run, and [`Primary::listen`] for later starts.
    Primary(Primary),
    /// Another instance runs, and was given this start's [`Launch`]: end this process.
    Secondary,
}

/// The app's running instance: it holds the lock for the life of the process and hears later
/// starts.
pub struct Primary {
    launches: Option<UnboundedReceiver<Launch>>,
    unavailable: Option<String>,
}

impl Primary {
    /// Whether this process holds the lock: false when the running instance couldn't be
    /// reached or the lock couldn't be made (always true on the web, where there is none).
    pub fn is_single(&self) -> bool {
        self.unavailable.is_none()
    }

    /// Why this process runs without the lock, when it does.
    pub fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }

    /// The next later start if one has arrived, without waiting: for tests, which hear starts
    /// off GPUI's main thread. An app uses [`Primary::listen`].
    #[doc(hidden)]
    pub fn try_next_launch(&mut self) -> Option<Launch> {
        self.launches.as_mut()?.try_recv().ok()
    }

    /// Calls `on_launch` on the main thread with each later start of the app, for as long as
    /// the app runs. Starts that arrived before this call (while the app was starting) come
    /// first, in order. Call it once, when the app runs (in `Application::run`'s callback).
    pub fn listen(mut self, cx: &mut App, mut on_launch: impl FnMut(Launch, &mut App) + 'static) {
        let Some(mut launches) = self.launches.take() else {
            return;
        };
        cx.spawn(async move |cx| {
            while let Some(launch) = launches.next().await {
                cx.update(|cx| on_launch(launch, cx));
            }
        })
        .detach();
    }
}

/// Claims the app `app_id` for this process, handing this start (its arguments and working
/// directory) to the instance already running if there is one. Call it first thing in `main`.
pub fn claim(app_id: &str) -> Claim {
    claim_with(app_id, Launch::current())
}

/// [`claim`], handing over `launch` instead of this process's own start.
pub fn claim_with(app_id: &str, launch: Launch) -> Claim {
    #[cfg(not(target_family = "wasm"))]
    {
        match claim_native(app_id, &launch, CLAIM_WAIT) {
            Ok(Some(launches)) => Claim::Primary(Primary {
                launches: Some(launches),
                unavailable: None,
            }),
            Ok(None) => Claim::Secondary,
            Err(error) => Claim::Primary(Primary {
                launches: None,
                unavailable: Some(error.to_string()),
            }),
        }
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = (app_id, launch);
        Claim::Primary(Primary {
            launches: None,
            unavailable: None,
        })
    }
}

/// How long a start tries to reach the running instance before it runs on its own.
#[cfg(not(target_family = "wasm"))]
const CLAIM_WAIT: Duration = Duration::from_secs(5);

/// What a start writes: this, the length of the JSON as four bytes (little-endian), the JSON.
#[cfg(not(target_family = "wasm"))]
const MAGIC: &[u8; 4] = b"RXSI";

/// The running instance's answer once it has a start.
#[cfg(not(target_family = "wasm"))]
const ACK: u8 = 0x06;

/// The longest start a running instance reads (Windows' command line is at most 32,767
/// characters).
#[cfg(not(target_family = "wasm"))]
const MAX_LAUNCH: usize = 1 << 20;

/// The lock and the channel's name for `app_id`: only letters, digits, `.`, `-` and `_`.
#[cfg(not(target_family = "wasm"))]
fn file_name(app_id: &str) -> String {
    let name: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if name.is_empty() { "app".into() } else { name }
}

/// Claims the lock, or hands `launch` to its holder: `Some` (the later starts) when this
/// process is the instance, `None` once the running one has `launch`.
#[cfg(not(target_family = "wasm"))]
fn claim_native(
    app_id: &str,
    launch: &Launch,
    wait: Duration,
) -> std::io::Result<Option<UnboundedReceiver<Launch>>> {
    use web_time::Instant;

    let frame = encode(launch)?;
    let deadline = Instant::now() + wait;
    let place = platform::Place::new(app_id)?;
    loop {
        if let Some(lock) = place.lock()? {
            let (sender, receiver) = futures::channel::mpsc::unbounded();
            platform::serve(lock, sender)?;
            return Ok(Some(receiver));
        }
        match place.hand_over(&frame, deadline) {
            Ok(()) => return Ok(None),
            // The instance ended between the two: claim again.
            Err(HandOver::Gone) => {}
            Err(HandOver::Failed(error)) => {
                if Instant::now() >= deadline {
                    return Err(error);
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the running instance did not answer",
            ));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Why a start couldn't be handed over.
#[cfg(not(target_family = "wasm"))]
enum HandOver {
    /// Nobody holds the lock any more.
    Gone,
    /// The holder couldn't be reached, or didn't answer.
    Failed(std::io::Error),
}

#[cfg(not(target_family = "wasm"))]
fn encode(launch: &Launch) -> std::io::Result<Vec<u8>> {
    let json = serde_json::to_vec(launch)?;
    let mut frame = Vec::with_capacity(8 + json.len());
    frame.extend_from_slice(MAGIC);
    frame.extend_from_slice(&(json.len() as u32).to_le_bytes());
    frame.extend_from_slice(&json);
    Ok(frame)
}

/// Writes a start and waits for the answer.
#[cfg(not(target_family = "wasm"))]
fn send(stream: &mut (impl std::io::Read + std::io::Write), frame: &[u8]) -> std::io::Result<()> {
    stream.write_all(frame)?;
    stream.flush()?;
    let mut answer = [0u8; 1];
    stream.read_exact(&mut answer)?;
    if answer[0] == ACK {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "the running instance refused the start",
        ))
    }
}

/// Reads a start and answers it.
#[cfg(not(target_family = "wasm"))]
fn receive(stream: &mut (impl std::io::Read + std::io::Write)) -> std::io::Result<Launch> {
    use std::io::{Error, ErrorKind};

    let mut head = [0u8; 8];
    stream.read_exact(&mut head)?;
    if &head[..4] != MAGIC {
        return Err(Error::new(ErrorKind::InvalidData, "not a start"));
    }
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if len > MAX_LAUNCH {
        return Err(Error::new(ErrorKind::InvalidData, "the start is too long"));
    }
    let mut json = vec![0u8; len];
    stream.read_exact(&mut json)?;
    let launch: Launch = serde_json::from_slice(&json)?;
    stream.write_all(&[ACK])?;
    stream.flush()?;
    Ok(launch)
}

#[cfg(windows)]
#[path = "single_instance/windows.rs"]
mod platform;

#[cfg(all(unix, not(target_family = "wasm")))]
#[path = "single_instance/unix.rs"]
mod platform;

#[cfg(test)]
#[path = "single_instance/tests.rs"]
mod tests;
