//! Signing in: the device grant, driven by the app, carried out by the
//! service (`connect --events`), which keeps the token. The app opens
//! the grant's page in the system browser and shows it as a QR code, so
//! a phone that is signed in can approve instead (passwords, second
//! factors and passkeys stay in the browser, as on the phones).
//!
//! [`Connecting::next_event`] blocks until the service's next line: the apps
//! call it on a thread of their own and hand each event to their UI.

use std::io::{BufRead, BufReader, Lines};
use std::path::Path;
use std::process::{Child, ChildStdout};

use crate::protocol::ConnectEvent;
use crate::service::Program;

/// Why the sign-in could not go on.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// The service's program could not be started or read.
    #[error("the sync service cannot be started: {0}")]
    Io(#[from] std::io::Error),
    /// A line that is not an event.
    #[error("the sync service wrote something unexpected: {0}")]
    Line(String),
}

/// A sign-in in progress.
pub struct Connecting {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    done: bool,
}

impl Connecting {
    /// Starts the service's grant for `server`, syncing `folder` from
    /// `home`, under the device name `device_name`.
    pub fn start(
        program: &Program,
        home: &Path,
        server: &str,
        folder: &Path,
        device_name: &str,
    ) -> Result<Connecting, ConnectError> {
        let mut child = program.connect(home, server, folder, device_name).spawn()?;
        let Some(out) = child.stdout.take() else {
            return Err(ConnectError::Line("no output".into()));
        };
        Ok(Connecting { child, lines: BufReader::new(out).lines(), done: false })
    }

    /// The next event. After a final one (connected, denied, expired,
    /// failed) the service has ended; asking again is an error.
    pub fn next_event(&mut self) -> Result<ConnectEvent, ConnectError> {
        if self.done {
            return Err(ConnectError::Line("the sign-in has ended".into()));
        }
        let event = match self.lines.next() {
            Some(line) => {
                let line = line?;
                serde_json::from_str::<ConnectEvent>(&line).map_err(|_| ConnectError::Line(line))?
            }
            // The program ended without a final line: its reason is on
            // stderr, which goes to the app's log through `Failed`.
            None => ConnectEvent::Failed { text: self.ended_reason() },
        };
        if event.is_final() {
            self.done = true;
            let _ = self.child.wait();
        }
        Ok(event)
    }

    /// Stops the sign-in (Cancel): the service is ended and no token is
    /// kept, since the grant's token is collected only by the service.
    pub fn cancel(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.done = true;
    }

    fn ended_reason(&mut self) -> String {
        let mut text = String::new();
        if let Some(mut err) = self.child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut err, &mut text);
        }
        let text = text.trim();
        if text.is_empty() { "the sync service ended".into() } else { text.to_string() }
    }
}

impl Drop for Connecting {
    /// A sign-in dropped while still going is cancelled.
    fn drop(&mut self) {
        if !self.done {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
