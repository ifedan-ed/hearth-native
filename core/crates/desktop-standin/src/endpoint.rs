//! The stand-in's control endpoint: the same place and the same lines as
//! the real service's (hearth-core-desktop's `link`): `control.sock` in
//! the home on Unix, the pipe `link::pipe_name` gives on Windows, where
//! the account is the home folder's name (the apps' `accounts/<id>`).
//! One connection at a time, one request and one reply each. On Windows
//! the pipe keeps its default access (its creator reads and writes,
//! others may only read, so no one else can ask), and `interprocess`
//! keeps the next instance listening while one is answered, so an ask
//! between two connections never finds the pipe missing.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

use hearth_core_desktop::protocol::{Reply, Request};

/// Serves until `answer` says stop.
pub(crate) fn serve(home: &Path, mut answer: impl FnMut(Request) -> (Reply, bool)) -> std::io::Result<()> {
    let listener = listen(home)?;
    loop {
        let stream = accept(&listener)?;
        if one(stream, &mut answer)? {
            return Ok(());
        }
    }
}

/// Answers one connection; `true` when the service is to stop.
fn one(mut stream: impl Read + Write, answer: &mut impl FnMut(Request) -> (Reply, bool)) -> std::io::Result<bool> {
    let mut line = String::new();
    BufReader::new(&mut stream).read_line(&mut line)?;
    let (reply, stop) = match serde_json::from_str::<Request>(&line) {
        Ok(request) => answer(request),
        Err(e) => (Reply::Refused { text: format!("not a request: {e}") }, false),
    };
    let mut out = serde_json::to_string(&reply).map_err(std::io::Error::other)?;
    out.push('\n');
    stream.write_all(out.as_bytes())?;
    stream.flush()?;
    Ok(stop)
}

#[cfg(unix)]
type Listener = std::os::unix::net::UnixListener;

#[cfg(unix)]
fn listen(home: &Path) -> std::io::Result<Listener> {
    use std::os::unix::fs::PermissionsExt;
    let path = home.join("control.sock");
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = Listener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

#[cfg(unix)]
fn accept(listener: &Listener) -> std::io::Result<std::os::unix::net::UnixStream> {
    listener.accept().map(|(s, _)| s)
}

#[cfg(windows)]
type Listener = interprocess::local_socket::Listener;

#[cfg(windows)]
fn listen(home: &Path) -> std::io::Result<Listener> {
    use interprocess::local_socket::{GenericFilePath, ListenerOptions, ToFsName};
    let account = home
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| std::io::Error::other("the home has no account name"))?;
    let name = hearth_core_desktop::link::pipe_name(home, account);
    ListenerOptions::new().name(name.to_fs_name::<GenericFilePath>()?).create_sync()
}

#[cfg(windows)]
fn accept(listener: &Listener) -> std::io::Result<interprocess::local_socket::Stream> {
    use interprocess::local_socket::traits::Listener as _;
    listener.accept()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hearth_core_desktop::link::{Asked, Endpoint, ask};

    /// The app's link and the stand-in's endpoint agree on the place: the
    /// socket on Unix, the pipe on Windows.
    #[test]
    fn the_apps_link_talks_to_the_stand_in() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("a1");
        std::fs::create_dir(&home).unwrap();
        let at = Endpoint::for_account(&home, "a1");
        let server = std::thread::spawn(move || {
            serve(&home, |r| match r {
                Request::Stop => (Reply::Done { text: "Stopping".into() }, true),
                _ => (Reply::Done { text: "ok".into() }, false),
            })
        });
        let reply = loop {
            match ask(&at, &Request::Pause).unwrap() {
                Asked::NotRunning => std::thread::sleep(std::time::Duration::from_millis(10)),
                Asked::Reply(r) => break r,
            }
        };
        assert_eq!(reply, Reply::Done { text: "ok".into() });
        assert_eq!(ask(&at, &Request::Stop).unwrap(), Asked::Reply(Reply::Done { text: "Stopping".into() }));
        server.join().unwrap().unwrap();
    }
}
