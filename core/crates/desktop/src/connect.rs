//! Signing in: the device grant, driven by the app, carried out by the
//! service (`connect --events`), which keeps the token. The app opens
//! the grant's page in the system browser and shows it as a QR code, so
//! a phone that is signed in can approve instead (passwords, second
//! factors and passkeys stay in the browser, as on the phones).
//!
//! [`Connecting::next_event`] blocks until the service's next line: the apps
//! call it on a thread of their own and hand each event to their UI. The
//! UI cancels through a [`Canceller`], which does not wait for that
//! thread: it ends the service, whose closed output ends the wait.

use std::io::{BufRead, BufReader, Lines};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdout};
use std::sync::{Arc, Mutex};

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
    child: Arc<Mutex<Child>>,
    lines: Lines<BufReader<ChildStdout>>,
    stderr: Option<ChildStderr>,
    done: bool,
}

/// Cancels a sign-in from another thread than the one waiting for its
/// next event (the UI's Cancel while a worker waits on the grant).
#[derive(Clone)]
pub struct Canceller {
    child: Arc<Mutex<Child>>,
}

impl Canceller {
    /// Ends the service's grant: no token is kept, since the grant's token
    /// is collected only by the service. The waiting [`Connecting`] then
    /// reads the end of the output and reports `Failed`, which the caller
    /// that cancelled ignores.
    pub fn cancel(&self) {
        end(&self.child);
    }
}

/// Kills and reaps the child (both harmless once it has ended).
fn end(child: &Mutex<Child>) {
    let mut c = child.lock().unwrap_or_else(|e| e.into_inner());
    let _ = c.kill();
    let _ = c.wait();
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
        let stderr = child.stderr.take();
        Ok(Connecting { child: Arc::new(Mutex::new(child)), lines: BufReader::new(out).lines(), stderr, done: false })
    }

    /// A handle that cancels this sign-in from any thread.
    pub fn canceller(&self) -> Canceller {
        Canceller { child: Arc::clone(&self.child) }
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
            let _ = self.child.lock().unwrap_or_else(|e| e.into_inner()).wait();
        }
        Ok(event)
    }

    /// Stops the sign-in (Cancel): the service is ended and no token is
    /// kept, since the grant's token is collected only by the service.
    pub fn cancel(mut self) {
        end(&self.child);
        self.done = true;
    }

    fn ended_reason(&mut self) -> String {
        let mut text = String::new();
        if let Some(mut err) = self.stderr.take() {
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
            end(&self.child);
        }
    }
}
