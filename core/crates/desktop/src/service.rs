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

/// The service's program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Its file.
    pub path: PathBuf,
}

impl Program {
    /// The command that connects a device: the service's own device
    /// grant in its machine mode (`--events`: JSON lines on stdout, no
    /// browser opened by it), the token kept in the system's store.
    pub fn connect(&self, home: &Path, server: &str, folder: &Path, device_name: &str) -> Command {
        let mut c = self.base(home);
        c.arg("connect")
            .arg(server)
            .arg(folder)
            .args(["--name", device_name, "--token-store", "system", "--events"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    /// Starts the service in the background for `home` (the app's own
    /// start, as the OS's login entry would). The OS's entry is the
    /// normal way; this one is for the first start after sign-in and
    /// for starting it again from "Not running".
    pub fn start(&self, home: &Path) -> std::io::Result<Child> {
        self.base(home).arg("run").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    }

    /// The command that disconnects the device (the synced folder stays).
    pub fn disconnect(&self, home: &Path) -> Command {
        let mut c = self.base(home);
        c.arg("disconnect");
        c
    }

    fn base(&self, home: &Path) -> Command {
        let mut c = Command::new(&self.path);
        c.arg("--home").arg(home);
        c
    }
}

/// Whether a request changes something (the app refreshes the status
/// after one).
pub fn changes(request: &Request) -> bool {
    !matches!(request, Request::Status | Request::Folders)
}
