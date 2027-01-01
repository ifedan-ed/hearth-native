//! Server-sent events read by the core: Hearth's live event stream
//! (`GET /events`: Talk's messages, reads, typing and calls) and the
//! answers that arrive as events (a Copilot turn, `POST /copilot/send`:
//! operations marked `sse` in operations.txt).
//!
//! The stream is one long answer. It is read with no total timeout, but
//! with an idle one: Hearth writes a `ping` every few seconds, so a stream
//! that says nothing for [`IDLE`] is a dead connection (a phone that
//! changed networks), and the caller opens a new one.

use std::time::Duration;

use crate::{Client, Error, RawRequest, decode};

/// How long a stream may stay silent before it counts as dropped.
pub const IDLE: Duration = Duration::from_secs(75);

/// One event: its type (`talk`, `ping`, `hello`, ...) and its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The `event:` field.
    pub kind: String,
    /// The `data:` lines, joined by newlines.
    pub data: String,
}

/// An open stream.
pub struct EventStream {
    res: reqwest::Response,
    buf: Vec<u8>,
}

impl Client {
    /// Opens the event stream; a refusal (401, 426) is the usual error.
    pub async fn open_events(&self, req: &RawRequest) -> Result<EventStream, Error> {
        let res = self
            .raw_builder(req)?
            .header("Accept", "text/event-stream")
            // The stream lasts as long as the app is in front: no total
            // timeout, only the idle one while reading.
            .timeout(Duration::from_secs(365 * 24 * 3600))
            .send()
            .await
            .map_err(|_| Error::Offline)?;
        self.going()?;
        self.note_api(res.headers());
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            let body = res.bytes().await.map_err(|_| Error::Offline)?;
            return Err(decode::<serde_json::Value>("events", status, &body).err().unwrap_or(Error::Offline));
        }
        Ok(EventStream { res, buf: Vec::new() })
    }

    /// Sends a JSON request whose answer is an event stream (the
    /// generated calls of `sse` operations). A refusal before the stream
    /// (the chat is busy, the Copilot is off) is the usual error.
    pub(crate) async fn open_stream(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        headers: &[(&str, String)],
        body: Option<serde_json::Value>,
    ) -> Result<EventStream, Error> {
        // Sent again while Hearth restarts, as every call: the front's
        // answer comes before the stream, so nothing was asked of Hearth.
        let res = self
            .send_through_restarts(&method, || {
                Ok(self
                    .builder(method.clone(), path, query, headers, body.clone())?
                    .header("Accept", "text/event-stream")
                    // An answer may take minutes (a long turn's tools): no
                    // total timeout, only the idle one while reading
                    // (Hearth's keepalive comes every 15 s).
                    .timeout(Duration::from_secs(24 * 3600)))
            })
            .await?;
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            let body = res.bytes().await.map_err(|_| Error::Offline)?;
            return Err(decode::<serde_json::Value>(path, status, &body).err().unwrap_or(Error::Offline));
        }
        Ok(EventStream { res, buf: Vec::new() })
    }
}

impl EventStream {
    /// The next event; [`Error::Offline`] when the stream ended or went
    /// silent for [`IDLE`].
    pub async fn next(&mut self) -> Result<Event, Error> {
        loop {
            if let Some(ev) = take_event(&mut self.buf) {
                return Ok(ev);
            }
            match tokio::time::timeout(IDLE, self.res.chunk()).await {
                Ok(Ok(Some(chunk))) => self.buf.extend_from_slice(&chunk),
                _ => return Err(Error::Offline),
            }
        }
    }
}

/// Takes one whole event (ended by a blank line) from the front of `buf`,
/// skipping comments and events with no data.
fn take_event(buf: &mut Vec<u8>) -> Option<Event> {
    loop {
        let end = buf.windows(2).position(|w| w == b"\n\n")?;
        let block: Vec<u8> = buf.drain(..end + 2).collect();
        let text = String::from_utf8_lossy(&block);
        let (mut kind, mut data) = (String::from("message"), Vec::new());
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("event:") {
                kind = v.trim_start().to_string();
            } else if let Some(v) = line.strip_prefix("data:") {
                data.push(v.strip_prefix(' ').unwrap_or(v).to_string());
            }
        }
        if !data.is_empty() {
            return Some(Event { kind, data: data.join("\n") });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_split_on_blank_lines_and_comments_skipped() {
        let mut buf = b": hi\n\nevent: talk\ndata: {\"t\":\"typing\"}\n\nevent: ping\ndata: {}\n\nevent: par".to_vec();
        assert_eq!(take_event(&mut buf), Some(Event { kind: "talk".into(), data: "{\"t\":\"typing\"}".into() }));
        assert_eq!(take_event(&mut buf), Some(Event { kind: "ping".into(), data: "{}".into() }));
        assert_eq!(take_event(&mut buf), None);
        assert_eq!(buf, b"event: par");
    }
}
