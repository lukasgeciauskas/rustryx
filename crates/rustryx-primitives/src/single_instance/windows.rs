//! Windows: a named pipe per user and session is the lock and the line.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Error, ErrorKind};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;

use web_time::Instant;

use futures::channel::mpsc::UnboundedSender;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT, WaitNamedPipeW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::{HSTRING, PWSTR};

use super::{HandOver, Launch, file_name, receive, send};

/// The pipe's buffer each way.
const BUFFER: u32 = 4096;

/// The pipe for one app, user and session.
pub(super) struct Place {
    name: HSTRING,
    path: String,
    sid: String,
    session: u32,
}

/// The first pipe instance: holding it is holding the lock.
pub(super) struct Lock {
    pipe: Pipe,
    name: HSTRING,
    security: Security,
}

impl Place {
    pub(super) fn new(app_id: &str) -> io::Result<Self> {
        // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
        let sid = process_sid(unsafe { GetCurrentProcess() })?;
        let session = process_session(current_process_id())?;
        let path = format!(
            r"\\.\pipe\rustryx-single-instance.{}.{sid}.{session}",
            file_name(app_id)
        );
        Ok(Self {
            name: HSTRING::from(&path),
            path,
            sid,
            session,
        })
    }

    /// Creates the pipe's first instance: `None` when it exists already (another process holds
    /// the lock).
    pub(super) fn lock(&self) -> io::Result<Option<Lock>> {
        let security = Security::for_user(&self.sid)?;
        match create_instance(&self.name, &security, true) {
            Ok(pipe) => Ok(Some(Lock {
                pipe,
                name: self.name.clone(),
                security,
            })),
            Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Writes `frame` to the lock's holder and waits for its answer, until `deadline`.
    pub(super) fn hand_over(&self, frame: &[u8], deadline: Instant) -> Result<(), HandOver> {
        let mut pipe = self.connect(deadline)?;
        let server = server_process_id(&pipe).map_err(HandOver::Failed)?;
        // A pipe of this name made by another user or session isn't the app's instance.
        let same_user = process_session(server).is_ok_and(|session| session == self.session)
            && open_process(server)
                .and_then(|process| process_sid(process.0))
                .is_ok_and(|sid| sid == self.sid);
        if !same_user {
            return Err(HandOver::Failed(Error::new(
                ErrorKind::PermissionDenied,
                "another user's process holds the app's name",
            )));
        }
        // The person started this process, so it may take the foreground: let the running
        // instance do so instead. It fails harmlessly when this process may not either.
        // SAFETY: AllowSetForegroundWindow takes a process id and has no other inputs.
        let _ = unsafe { AllowSetForegroundWindow(server) };
        let frame = frame.to_vec();
        // A read from a pipe can't time out, so the exchange runs on a thread of its own that
        // is left behind if the instance never answers.
        let (done, result) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("single-instance-send".into())
            .spawn(move || {
                let _ = done.send(send(&mut pipe, &frame));
            })
            .map_err(HandOver::Failed)?;
        let wait = deadline.saturating_duration_since(Instant::now());
        match result.recv_timeout(wait) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(HandOver::Failed(error)),
            Err(_) => Err(HandOver::Failed(Error::new(
                ErrorKind::TimedOut,
                "the running instance did not answer",
            ))),
        }
    }

    fn connect(&self, deadline: Instant) -> Result<File, HandOver> {
        loop {
            let opened = OpenOptions::new()
                .read(true)
                .write(true)
                // The server may only identify this process, not act as it.
                .security_qos_flags(SECURITY_IDENTIFICATION.0)
                .open(&self.path);
            let error = match opened {
                Ok(file) => return Ok(file),
                Err(error) => error,
            };
            match error.raw_os_error() {
                Some(code) if code == ERROR_FILE_NOT_FOUND.0 as i32 => return Err(HandOver::Gone),
                Some(code) if code == ERROR_PIPE_BUSY.0 as i32 => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err(HandOver::Failed(error));
                    }
                    let millis = left.as_millis().clamp(1, u32::MAX as u128 - 1) as u32;
                    // SAFETY: the name is a live, NUL-terminated wide string.
                    let _ = unsafe { WaitNamedPipeW(&self.name, millis) };
                }
                _ => return Err(HandOver::Failed(error)),
            }
        }
    }
}

/// Serves the pipe on a thread of its own until the process ends: each start is answered and
/// sent to `sender`.
pub(super) fn serve(lock: Lock, sender: UnboundedSender<Launch>) -> io::Result<()> {
    std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            let Lock {
                mut pipe,
                name,
                security,
            } = lock;
            loop {
                // SAFETY: the pipe is a live instance this thread owns, used synchronously.
                let connected = unsafe { ConnectNamedPipe(pipe.0, None) };
                if let Err(error) = connected
                    && error.code() != ERROR_PIPE_CONNECTED.to_hresult()
                {
                    if error.code() != ERROR_NO_DATA.to_hresult() {
                        // The instance is broken: keep it (the lock) and serve no more,
                        // rather than spin.
                        loop {
                            std::thread::park();
                        }
                    }
                    // A start that left before it was served: ready the instance again.
                    // SAFETY: as above.
                    let _ = unsafe { DisconnectNamedPipe(pipe.0) };
                    continue;
                }
                // The next instance exists before this one is handed off, so the name (the
                // lock) never lapses.
                match create_instance(&name, &security, false) {
                    Ok(next) => {
                        let connected = std::mem::replace(&mut pipe, next);
                        let sender = sender.clone();
                        let _ = std::thread::Builder::new()
                            .name("single-instance-start".into())
                            .spawn(move || answer(connected, &sender));
                    }
                    Err(_) => {
                        // No second instance to be had: serve this one here and reuse it.
                        let handle = pipe.0;
                        // SAFETY: the File borrows the instance's handle and is forgotten
                        // below, so the instance stays this thread's.
                        let mut file =
                            std::mem::ManuallyDrop::new(unsafe { File::from_raw_handle(handle.0) });
                        if let Ok(launch) = receive(&mut *file) {
                            let _ = file.sync_all();
                            let _ = sender.unbounded_send(launch);
                        }
                        // SAFETY: the instance is live and this thread's.
                        let _ = unsafe { DisconnectNamedPipe(handle) };
                    }
                }
            }
        })?;
    Ok(())
}

/// Reads one start from a connected instance, answers it and closes the instance.
fn answer(pipe: Pipe, sender: &UnboundedSender<Launch>) {
    let handle = pipe.into_raw();
    // SAFETY: the File takes over the instance's handle and closes it when dropped.
    let mut file = unsafe { File::from_raw_handle(handle.0) };
    if let Ok(launch) = receive(&mut file) {
        // Waits until the start has read the answer: closing first would drop it.
        let _ = file.sync_all();
        let _ = sender.unbounded_send(launch);
    }
    // SAFETY: the handle is the File's, still open.
    let _ = unsafe { DisconnectNamedPipe(handle) };
}

fn create_instance(name: &HSTRING, security: &Security, first: bool) -> io::Result<Pipe> {
    let open_mode = if first {
        PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        PIPE_ACCESS_DUPLEX
    };
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the name is a live wide string and the attributes point at a security
    // descriptor that outlives the call.
    let handle = unsafe {
        CreateNamedPipeW(
            name,
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            Some(&raw const attributes),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
        return Err(Error::last_os_error());
    }
    Ok(Pipe(handle))
}

/// A pipe instance's handle, closed when dropped.
struct Pipe(HANDLE);

// SAFETY: a pipe handle may be used and closed from any thread.
unsafe impl Send for Pipe {}

impl Pipe {
    fn into_raw(self) -> HANDLE {
        let handle = self.0;
        std::mem::forget(self);
        handle
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned by this value.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A process's or token's handle, closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is open and owned by this value.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The pipe's security descriptor: this user, and nobody over the network (a deny that wins),
/// as LAM ASM's connector pipe (`internal/localpipe`).
struct Security(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is plain memory that is only read after it is made.
unsafe impl Send for Security {}

impl Security {
    fn for_user(sid: &str) -> io::Result<Self> {
        let sddl = HSTRING::from(format!("D:P(D;;GA;;;NU)(A;;GA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the string is live and NUL-terminated; the descriptor is written by the call
        // and freed with LocalFree (Drop).
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(Error::other)?;
        Ok(Self(descriptor))
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by ConvertStringSecurityDescriptor... with
        // LocalAlloc and is freed once.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn current_process_id() -> u32 {
    // SAFETY: GetCurrentProcessId has no preconditions.
    unsafe { GetCurrentProcessId() }
}

fn process_session(process_id: u32) -> io::Result<u32> {
    let mut session = 0u32;
    // SAFETY: the session id is written to a live u32.
    unsafe { ProcessIdToSessionId(process_id, &mut session) }.map_err(Error::other)?;
    Ok(session)
}

fn open_process(process_id: u32) -> io::Result<Owned> {
    // SAFETY: OpenProcess returns a handle the Owned closes.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }
        .map_err(Error::other)?;
    Ok(Owned(handle))
}

fn server_process_id(pipe: &File) -> io::Result<u32> {
    use std::os::windows::io::AsRawHandle;

    let mut process_id = 0u32;
    // SAFETY: the handle is the File's, open for the call; the id is written to a live u32.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut process_id) }
        .map_err(Error::other)?;
    Ok(process_id)
}

/// The user a process runs as, as a SID string (`S-1-5-21-…`).
fn process_sid(process: HANDLE) -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the process handle is live; the token handle is written and closed below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.map_err(Error::other)?;
    let token = Owned(token);
    let mut len = 0u32;
    // SAFETY: a first call with no buffer only writes the size it needs.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut len) };
    // u64s, so the TOKEN_USER at its start is aligned.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: the buffer is at least `len` bytes long and writable.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            len,
            &mut len,
        )
    }
    .map_err(Error::other)?;
    // SAFETY: the call wrote a TOKEN_USER at the buffer's (aligned) start.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: the SID points into the live buffer; the string is freed with LocalFree.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(Error::other)?;
    // SAFETY: the call wrote a NUL-terminated wide string.
    let sid = unsafe { text.to_string() }.map_err(Error::other);
    // SAFETY: the string was allocated with LocalAlloc and is freed once.
    let _ = unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid
}
