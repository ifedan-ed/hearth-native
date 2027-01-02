//! Asking a running sync service: one request, one reply, per
//! connection, each one line of JSON (hearth-sync's control.rs).
//!
//! The endpoint is the account's: a Unix socket in the service's home on
//! Linux and macOS (`control.sock`, mode 0600 in a 0700 home), a named
//! pipe on Windows ([`pipe_name`]). On Windows a named pipe's client side
//! is an ordinary file open, so this needs no dependency of its own on
//! any OS.
//!
//! A service that is not running is an answer of its own
//! ([`Asked::NotRunning`]), not an error: the app shows "not running"
//! and starts the service, which is an ordinary state, not a failure.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::protocol::{Reply, Request};

/// How long the app waits for a reply. The service answers between two
/// of the engine's steps, and one step can be a large chunk on a slow
/// line; a status that waits that long is shown as "busy" by the caller,
/// which asks on a thread of its own.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(300);

/// Where an account's service listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// A Unix socket (Linux, macOS).
    Socket(PathBuf),
    /// A named pipe, `\\.\pipe\<name>` (Windows).
    Pipe(String),
}

impl Endpoint {
    /// The endpoint of the service whose home is `home`, for account
    /// `account_id`, on the OS this is built for.
    pub fn for_account(home: &Path, account_id: &str) -> Endpoint {
        if cfg!(windows) {
            Endpoint::Pipe(pipe_name(home, account_id))
        } else {
            Endpoint::Socket(home.join("control.sock"))
        }
    }
}

/// The named pipe of the service whose home is `home`, for account
/// `account_id`: `\\.\pipe\hearth-sync-<account>-<home's hash>`.
///
/// Pipe names are one namespace for the whole computer, and the account
/// ids are each person's own (`a1` for everyone's first account), so the
/// id alone would let a second Windows user's service collide with the
/// first's. The home lies in each person's own app data, so its hash
/// (FNV-1a, 64 bits, over the path as given to the service with
/// `--home`) makes the name the person's; the id keeps it readable. The
/// service computes the same name from its `--home` (the stand-in does,
/// with the home folder's name as the id).
pub fn pipe_name(home: &Path, account_id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in home.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!(r"\\.\pipe\hearth-sync-{account_id}-{hash:016x}")
}

/// What asking gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// The service's reply.
    Reply(Reply),
    /// No service is listening at the endpoint.
    NotRunning,
}

/// Why an ask failed (a service that is not running is not a failure).
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    /// The connection broke or timed out.
    #[error("the sync service did not answer: {0}")]
    Io(#[from] std::io::Error),
    /// The service answered something that is not a reply.
    #[error("the sync service's answer cannot be read: {0}")]
    Reply(#[from] serde_json::Error),
}

/// Asks the service at `endpoint` once, waiting at most [`REPLY_TIMEOUT`].
pub fn ask(endpoint: &Endpoint, request: &Request) -> Result<Asked, LinkError> {
    ask_within(endpoint, request, REPLY_TIMEOUT)
}

/// Asks the service at `endpoint` once, waiting at most `limit` for the
/// whole exchange; past it the ask fails with `TimedOut` (a service hung
/// mid-step is "not answering", never a frozen app).
pub fn ask_within(endpoint: &Endpoint, request: &Request, limit: Duration) -> Result<Asked, LinkError> {
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    match endpoint {
        Endpoint::Socket(path) => ask_socket(path, &line, limit),
        Endpoint::Pipe(name) => ask_pipe(name, &line, limit),
    }
}

/// Writes the request and reads the one line of reply.
fn exchange(stream: impl std::io::Read + Write, line: &str) -> Result<Reply, LinkError> {
    let mut reader = BufReader::new(stream);
    reader.get_mut().write_all(line.as_bytes())?;
    reader.get_mut().flush()?;
    let mut reply = String::new();
    if reader.read_line(&mut reply)? == 0 {
        return Err(LinkError::Io(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "the connection closed without a reply",
        )));
    }
    Ok(serde_json::from_str(&reply)?)
}

#[cfg(unix)]
fn ask_socket(path: &Path, line: &str, limit: Duration) -> Result<Asked, LinkError> {
    use std::io::ErrorKind;
    use std::os::unix::net::UnixStream;
    let stream = match UnixStream::connect(path) {
        Ok(s) => s,
        // No socket file, or one left by a service that was killed.
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            return Ok(Asked::NotRunning);
        }
        Err(e) => return Err(e.into()),
    };
    stream.set_read_timeout(Some(limit))?;
    stream.set_write_timeout(Some(limit))?;
    exchange(stream, line).map(Asked::Reply)
}

#[cfg(not(unix))]
fn ask_socket(_path: &Path, _line: &str, _limit: Duration) -> Result<Asked, LinkError> {
    Err(LinkError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "a Unix socket endpoint on a system without them",
    )))
}

#[cfg(windows)]
fn ask_pipe(name: &str, line: &str, limit: Duration) -> Result<Asked, LinkError> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;

    // ERROR_FILE_NOT_FOUND: nobody serves the pipe. ERROR_PIPE_BUSY: the
    // service is answering another ask; it serves one at a time, so wait
    // briefly and try again rather than call it not running.
    const NOT_FOUND: i32 = 2;
    const BUSY: i32 = 231;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        // The other end may learn who asks, never act as them.
        let mut pipe = std::fs::OpenOptions::new();
        pipe.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION);
        match pipe.open(name) {
            Ok(pipe) if !owner::is_ours(&pipe)? => {
                return Err(LinkError::Io(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "another person's program answers in the sync service's place",
                )));
            }
            Ok(pipe) => return exchange_bounded(pipe, line, limit).map(Asked::Reply),
            Err(e) if e.raw_os_error() == Some(NOT_FOUND) => return Ok(Asked::NotRunning),
            Err(e) if e.raw_os_error() == Some(BUSY) && std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Whose a pipe is. Any program on the computer can make a pipe of the
/// service's name while the service is not running.
#[cfg(windows)]
mod owner {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::{Error, Result};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use windows_sys::Win32::Security::{
        EqualSid, GetKernelObjectSecurity, GetSecurityDescriptorOwner, GetTokenInformation, OWNER_SECURITY_INFORMATION,
        PSID, TOKEN_INFORMATION_CLASS, TOKEN_OWNER, TOKEN_QUERY, TOKEN_USER, TokenOwner, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// Room for one account's SID (68 bytes at most) and the head of the
    /// structure it comes in, aligned for either.
    type Room = [u64; 32];

    /// Whether the open `file` belongs to the person this process runs as.
    /// The service names them as its pipe's owner, run as an administrator
    /// or not. What an administrator's process makes otherwise belongs to
    /// the Administrators group: that owner is taken only when this
    /// process is such a one itself (its own things get the same owner).
    pub(super) fn is_ours(file: &File) -> Result<bool> {
        let (mut of_file, mut need) = (Room::default(), 0);
        // SAFETY: the file is open; the room is ours and its size given.
        check(unsafe {
            GetKernelObjectSecurity(
                file.as_raw_handle(),
                OWNER_SECURITY_INFORMATION,
                of_file.as_mut_ptr().cast(),
                size_of::<Room>() as u32,
                &raw mut need,
            )
        })?;
        let (mut owner, mut defaulted): (PSID, _) = (std::ptr::null_mut(), 0);
        // SAFETY: the call above filled `of_file` with a descriptor, which
        // `owner` points into; it lives to the end of this function.
        check(unsafe { GetSecurityDescriptorOwner(of_file.as_mut_ptr().cast(), &raw mut owner, &raw mut defaulted) })?;
        if owner.is_null() {
            return Ok(false);
        }

        let mut token = std::ptr::null_mut();
        // SAFETY: the process's own handle needs no closing; the token
        // written on success is ours, and closed by `OwnedHandle`.
        let token = unsafe {
            check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token))?;
            OwnedHandle::from_raw_handle(token)
        };
        let (user, makes) = (about(&token, TokenUser)?, about(&token, TokenOwner)?);
        // SAFETY: each room holds the structure asked for, whose SID points
        // into the same room; both live to the end of this function.
        unsafe {
            let user = (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let makes = (*makes.as_ptr().cast::<TOKEN_OWNER>()).Owner;
            Ok(EqualSid(owner, user) != 0 || EqualSid(owner, makes) != 0)
        }
    }

    /// What the system says of `token`. Boxed: the SID's pointer is into
    /// the room, which must stay where it is.
    fn about(token: &OwnedHandle, what: TOKEN_INFORMATION_CLASS) -> Result<Box<Room>> {
        let (mut room, mut need) = (Box::<Room>::default(), 0);
        let to: *mut c_void = room.as_mut_ptr().cast();
        // SAFETY: the token is open; the room is ours and its size given.
        check(unsafe {
            GetTokenInformation(token.as_raw_handle(), what, to, size_of::<Room>() as u32, &raw mut need)
        })?;
        Ok(room)
    }

    fn check(ok: i32) -> Result<()> {
        if ok == 0 { Err(Error::last_os_error()) } else { Ok(()) }
    }

    #[test]
    fn only_what_this_person_made_is_ours() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mine");
        std::fs::write(&path, "").unwrap();
        assert!(is_ours(&File::open(path).unwrap()).unwrap());
        // A file of the system's (TrustedInstaller's), which any person, an
        // administrator too, can only read.
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\ntdll.dll");
        assert!(!is_ours(&File::open(system).unwrap()).unwrap());
    }
}

/// The exchange over a pipe, bounded by `limit`. A synchronous pipe
/// handle has no read timeout of its own (unlike a socket), so the
/// exchange runs on a worker thread; past the limit its blocked read or
/// write is cancelled (`CancelSynchronousIo`), which makes it return
/// "aborted", and the worker is joined: no thread is left behind.
#[cfg(windows)]
fn exchange_bounded(pipe: std::fs::File, line: &str, limit: Duration) -> Result<Reply, LinkError> {
    use std::os::windows::io::AsRawHandle;
    use std::sync::mpsc;
    use windows_sys::Win32::System::IO::CancelSynchronousIo;

    let (tx, rx) = mpsc::channel();
    let line = line.to_owned();
    let worker = std::thread::Builder::new().name("hearth-desktop-ask".into()).spawn(move || {
        let _ = tx.send(exchange(pipe, &line));
    })?;
    if let Ok(answer) = rx.recv_timeout(limit) {
        let _ = worker.join();
        return answer;
    }
    // The worker may be between two calls when cancelled (nothing to
    // cancel then), so cancel until it reports, in short steps.
    loop {
        // SAFETY: the handle is the worker's own thread handle, valid
        // until `worker` is joined below; CancelSynchronousIo only asks
        // that thread's pending synchronous I/O to end.
        unsafe { CancelSynchronousIo(worker.as_raw_handle()) };
        if rx.recv_timeout(Duration::from_millis(50)).is_ok() {
            break;
        }
    }
    let _ = worker.join();
    Err(LinkError::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "the sync service did not answer in time")))
}

#[cfg(not(windows))]
fn ask_pipe(_name: &str, _line: &str, _limit: Duration) -> Result<Asked, LinkError> {
    Err(LinkError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "a named pipe endpoint on a system without them",
    )))
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn the_pipe_is_the_persons_and_the_accounts() {
        let ada = pipe_name(Path::new(r"C:\Users\ada\AppData\Local\Hearth\accounts\a1"), "a1");
        let ben = pipe_name(Path::new(r"C:\Users\ben\AppData\Local\Hearth\accounts\a1"), "a1");
        assert!(ada.starts_with(r"\\.\pipe\hearth-sync-a1-"), "{ada}");
        assert_eq!(ada.len(), r"\\.\pipe\hearth-sync-a1-".len() + 16);
        assert_ne!(ada, ben);
        assert_eq!(ada, pipe_name(Path::new(r"C:\Users\ada\AppData\Local\Hearth\accounts\a1"), "a1"));
    }
}

/// The pipe's client on Windows, against a server made with
/// `interprocess` as the stand-in makes it.
#[cfg(all(test, windows))]
mod pipe_tests {
    use super::*;
    use crate::protocol::Reply;
    use interprocess::local_socket::traits::Listener as _;
    use interprocess::local_socket::{GenericFilePath, ListenerOptions, ToFsName};

    fn listen(name: &str) -> interprocess::local_socket::Listener {
        ListenerOptions::new().name(name.to_fs_name::<GenericFilePath>().unwrap()).create_sync().unwrap()
    }

    #[test]
    fn a_pipe_nobody_serves_is_a_service_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let at = Endpoint::for_account(&dir.path().join("a1"), "a1");
        assert!(matches!(at, Endpoint::Pipe(_)));
        assert_eq!(ask(&at, &Request::Status).unwrap(), Asked::NotRunning);
    }

    #[test]
    fn a_pipe_that_never_answers_times_out_and_leaves_no_worker() {
        use std::time::Instant;
        let name = format!(r"\\.\pipe\hearth-sync-test-mute-{}", std::process::id());
        let listener = listen(&name);
        let server = std::thread::spawn(move || {
            // Accept, read nothing, answer nothing, hold the pipe open.
            let held = listener.accept().unwrap();
            std::thread::sleep(Duration::from_secs(3));
            drop(held);
        });
        let t = Instant::now();
        let err = ask_within(&Endpoint::Pipe(name), &Request::Status, Duration::from_millis(300)).unwrap_err();
        let LinkError::Io(e) = err else { panic!("{err:?}") };
        assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        server.join().unwrap();
    }

    #[test]
    fn one_line_asked_one_line_answered_over_the_pipe() {
        let dir = tempfile::tempdir().unwrap();
        let name = pipe_name(&dir.path().join("a1"), "a1");
        let listener = listen(&name);
        let server = std::thread::spawn(move || {
            let mut asked = Vec::new();
            for answer in ["{\"reply\":\"done\",\"text\":\"Paused\"}\n", "{\"reply\":\"done\",\"text\":\"Resumed\"}\n"]
            {
                let stream = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                reader.get_mut().write_all(answer.as_bytes()).unwrap();
                reader.get_mut().flush().unwrap();
                asked.push(line);
            }
            asked
        });
        let at = Endpoint::Pipe(name);
        assert_eq!(ask(&at, &Request::Pause).unwrap(), Asked::Reply(Reply::Done { text: "Paused".into() }));
        // A second connection right after the first: the listener's next
        // instance is already there, so this is never "not running".
        assert_eq!(ask(&at, &Request::Resume).unwrap(), Asked::Reply(Reply::Done { text: "Resumed".into() }));
        assert_eq!(server.join().unwrap(), ["{\"ask\":\"pause\"}\n", "{\"ask\":\"resume\"}\n"]);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::protocol::Reply;
    use std::os::unix::net::UnixListener;

    #[test]
    fn a_missing_socket_is_a_service_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let at = Endpoint::Socket(dir.path().join("control.sock"));
        assert_eq!(ask(&at, &Request::Status).unwrap(), Asked::NotRunning);
    }

    #[test]
    fn a_socket_left_by_a_killed_service_is_a_service_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        drop(UnixListener::bind(&path).unwrap());
        assert_eq!(ask(&Endpoint::Socket(path), &Request::Pause).unwrap(), Asked::NotRunning);
    }

    #[test]
    fn one_line_asked_one_line_answered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut asked = String::new();
            reader.read_line(&mut asked).unwrap();
            reader.get_mut().write_all(b"{\"reply\":\"done\",\"text\":\"Paused\"}\n").unwrap();
            asked
        });
        let got = ask(&Endpoint::Socket(path), &Request::Pause).unwrap();
        assert_eq!(got, Asked::Reply(Reply::Done { text: "Paused".into() }));
        assert_eq!(server.join().unwrap(), "{\"ask\":\"pause\"}\n");
    }

    #[test]
    fn a_socket_that_never_answers_times_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let held = listener.accept().unwrap();
            std::thread::sleep(Duration::from_secs(1));
            drop(held);
        });
        let err = ask_within(&Endpoint::Socket(path), &Request::Status, Duration::from_millis(200)).unwrap_err();
        let LinkError::Io(e) = err else { panic!("{err:?}") };
        assert!(matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut), "{e:?}");
        server.join().unwrap();
    }

    #[test]
    fn a_closed_connection_without_a_reply_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("control.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || drop(listener.accept().unwrap()));
        assert!(ask(&Endpoint::Socket(path), &Request::Status).is_err());
        server.join().unwrap();
    }

    #[test]
    fn the_endpoint_is_the_homes_socket_on_unix() {
        let at = Endpoint::for_account(Path::new("/h/a1"), "a1");
        assert_eq!(at, Endpoint::Socket(PathBuf::from("/h/a1/control.sock")));
    }
}
