//! The sync service's program and the commands the app runs it with.
//!
//! The program is named once, by the app: the `hearth-sync` it ships
//! beside itself in a release, the stand-in (`hearth-sync-standin`) in
//! tests. Nothing here guesses a path. The arguments are the same for
//! both, so the stand-in is replaced by the engine without the app
//! changing.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::protocol::Request;

/// Where the service keeps the device's token: the one place this
/// version of hearth-sync offers, a file in the account's home that only
/// the person can read (mode 0600, in a home of mode 0700). The system's
/// secret store (Secret Service, Keychain, Credential Manager) is the
/// plan's ask 2 to hearth-sync; this setting changes to `system` when the
/// pinned service has it.
pub const TOKEN_STORE: &str = "file";

/// The service's program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Its file.
    pub path: PathBuf,
}

impl Program {
    /// The command that connects a device: the service's own device
    /// grant in its machine mode (`--events`: JSON lines on stdout, no
    /// browser opened by it), the token kept where [`TOKEN_STORE`] says.
    pub fn connect(&self, home: &Path, server: &str, folder: &Path, device_name: &str) -> Command {
        let mut c = self.base(home);
        c.arg("connect")
            .arg(server)
            .arg(folder)
            .args(["--name", device_name, "--token-store", TOKEN_STORE, "--events"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    /// Starts the service in the background for `home` (the app's own
    /// start, as the OS's login entry would). The OS's entry is the
    /// normal way; this one is for the first start after sign-in and
    /// for starting it again from "Not running". What the service says
    /// of itself (its stops, pauses and failures, a few lines a day) goes
    /// to [`log_path`] in the home, added to what earlier runs said there.
    pub fn start(&self, home: &Path) -> std::io::Result<Child> {
        let path = log_path(home);
        // Years of lines; a service that ends at each start gets there sooner.
        if path.metadata().is_ok_and(|m| m.len() > 1 << 20) {
            let _ = std::fs::remove_file(&path);
        }
        let mut log = std::fs::OpenOptions::new();
        log.append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut log, 0o600);
        let log = log.open(path)?;
        self.base(home).arg("run").stdin(Stdio::null()).stdout(Stdio::null()).stderr(log).spawn()
    }

    /// The command that disconnects the device (the synced folder stays).
    pub fn disconnect(&self, home: &Path) -> Command {
        let mut c = self.base(home);
        c.arg("disconnect");
        c
    }

    /// The same without asking Hearth, for one it cannot be told of.
    pub fn forget(&self, home: &Path) -> Command {
        let mut c = self.disconnect(home);
        c.arg("--forget");
        c
    }

    fn base(&self, home: &Path) -> Command {
        let mut c = Command::new(&self.path);
        c.arg("--home").arg(home);
        no_console(&mut c);
        c
    }
}

/// On Windows the service is a console program and the app is not: each
/// command would open a console window of its own unless told not to
/// (CREATE_NO_WINDOW). Its output still reaches the app's pipes.
#[cfg(windows)]
fn no_console(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    c.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_console(_c: &mut Command) {}

/// The service's log in an account's home: its runs' own lines.
pub fn log_path(home: &Path) -> PathBuf {
    home.join("service.log")
}

/// Whether a request changes something (the app refreshes the status
/// after one).
pub fn changes(request: &Request) -> bool {
    !matches!(request, Request::Status | Request::Folders)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_names_the_home_first() {
        let p = Program { path: PathBuf::from("hearth-sync") };
        let home = Path::new("h");
        let args = |c: Command| c.get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(args(p.disconnect(home)), ["--home", "h", "disconnect"]);
        assert_eq!(args(p.forget(home)), ["--home", "h", "disconnect", "--forget"]);
        let connect = args(p.connect(home, "https://hearth.example", Path::new("F"), "laptop")).join(" ");
        assert_eq!(connect, "--home h connect https://hearth.example F --name laptop --token-store file --events");
    }
}
