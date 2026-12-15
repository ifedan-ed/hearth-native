//! The stand-in's HTTP server under parallel connections: every request
//! on a new connection is answered, however many connections are open
//! and idle (kept alive between a client's calls) when it comes.
//!
//! The core makes a few calls at once (Notes' section lists, four
//! joined), each on a connection of its own, while earlier connections
//! stay open in its pool. One of those calls once went unanswered until
//! the client's 60 s timeout (the stand-in had not read it): a new
//! connection waited for a server thread that never came.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::Duration;

struct Standin(Child, String);

impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin() -> Standin {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    err.read_line(&mut line).unwrap();
    assert!(line.contains("listening on"), "the stand-in did not start: {line}");
    let addr = line.trim().rsplit(' ').next().unwrap().to_string();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::sink());
    });
    Standin(child, addr)
}

/// One keep-alive GET on `c` for the web's plain page (any path outside
/// `/api/` and `/standin/`), its answer read whole (by Content-Length).
fn get(c: &mut TcpStream) -> std::io::Result<u16> {
    c.write_all(b"GET /link HTTP/1.1\r\nHost: standin\r\nConnection: keep-alive\r\n\r\n")?;
    let mut r = BufReader::new(c.try_clone()?);
    let mut status = String::new();
    r.read_line(&mut status)?;
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        r.read_line(&mut h)?;
        if h == "\r\n" || h.is_empty() {
            break;
        }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    r.read_exact(&mut body)?;
    Ok(status.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0))
}

#[test]
fn every_new_connection_is_answered_while_others_stay_open() {
    // A fresh stand-in each round: its server starts with a few idle
    // threads, the moment a burst of connections once found one short.
    for round in 0..40 {
        let s = standin();
        // A burst of new connections at once, as joined calls make them,
        // each left open after its answer (a client's pool keeps them).
        let (tx, rx) = mpsc::channel();
        let burst = 8;
        for _ in 0..burst {
            let (tx, addr) = (tx.clone(), s.1.clone());
            std::thread::spawn(move || {
                let mut c = TcpStream::connect(&addr).unwrap();
                c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let answer = get(&mut c);
                let _ = tx.send((answer.map_err(|e| e.to_string()), c));
            });
        }
        let mut open = Vec::new();
        for i in 0..burst {
            let (answer, c) = rx
                .recv_timeout(Duration::from_secs(7))
                .unwrap_or_else(|_| panic!("round {round}: call {i} of {burst} not answered"));
            assert_eq!(answer, Ok(200), "round {round}: call {i} of {burst} not answered");
            open.push(c);
        }
    }
}
