//! `hearth-sync-standin`: a stand-in for the sync service, for the
//! desktop apps' tests and screenshots before the engine lands, and
//! after it for the screens a real run cannot reach on demand. Never
//! shipped.
//!
//! It takes the commands the apps give the real `hearth-sync` (see
//! hearth-core-desktop's `service`), with the same arguments, and
//! answers the same control protocol at the same endpoint. What it does
//! is set by two settings, each required where it is read and never
//! guessed:
//!
//! - `HEARTH_STANDIN_GRANT` for `connect`: `allow`, `deny`, `expire` or
//!   `fail`, then the milliseconds before the answer (`allow 1500`).
//! - `HEARTH_STANDIN_SCENE` for `run`: a scene of scene.rs
//!   (`up-to-date`, `syncing`, `conflicts`...).
//!
//! It writes only `settings.json` and the endpoint in the home it is
//! given, and touches no other file.

mod endpoint;
mod scene;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hearth_core_desktop::protocol::ConnectEvent;
use scene::{Connected, Scene, Service};

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hearth-sync-standin: {e}");
            ExitCode::FAILURE
        }
    }
}

/// One command, as `hearth-sync --home H <command> ...`.
fn run(args: Vec<String>) -> Result<(), String> {
    let (home, rest) = match args.as_slice() {
        [flag, home, rest @ ..] if flag == "--home" => (PathBuf::from(home), rest),
        _ => return Err("usage: --home FOLDER connect|run|disconnect ...".into()),
    };
    match rest {
        [cmd, server, folder, opts @ ..] if cmd == "connect" => connect(&home, server, folder, opts),
        [cmd] if cmd == "run" => serve(&home),
        [cmd, opts @ ..] if cmd == "disconnect" => disconnect(&home, opts),
        _ => Err(format!("unknown command: {rest:?}")),
    }
}

fn saved(home: &Path) -> PathBuf {
    home.join("settings.json")
}

fn required(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("{name} is not set"))
}

/// `connect SERVER FOLDER --name N --token-store file --events`.
fn connect(home: &Path, server: &str, folder: &str, opts: &[String]) -> Result<(), String> {
    if !opts.iter().any(|o| o == "--events") {
        return Err("the stand-in has the machine mode only (--events)".into());
    }
    let name = opts.windows(2).find(|w| w[0] == "--name").map(|w| w[1].clone()).ok_or("--name is required")?;
    let grant = required("HEARTH_STANDIN_GRANT")?;
    let (answer, ms) = grant.split_once(' ').ok_or("HEARTH_STANDIN_GRANT: \"<answer> <ms>\"")?;
    let ms: u64 = ms.parse().map_err(|_| "HEARTH_STANDIN_GRANT: the wait is not a number")?;
    if !server.starts_with("https://") && !server.starts_with("http://127.0.0.1") {
        return say(&ConnectEvent::Failed { text: "Not a Hearth server".into() });
    }
    say(&ConnectEvent::Grant {
        verify_url: format!("{server}/connect?grant=g_standin0001"),
        // A code grant: the screens' QR code and code are drawn.
        code: "KXTR-4492".into(),
        expires_in: 600,
    })?;
    std::thread::sleep(Duration::from_millis(ms));
    match answer {
        "allow" => {
            let who = Connected {
                server: server.into(),
                folder: folder.into(),
                user: "ada".into(),
                device: "d_standin".into(),
                name,
            };
            std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
            let text = serde_json::to_vec(&who).map_err(|e| e.to_string())?;
            std::fs::write(saved(home), text).map_err(|e| e.to_string())?;
            say(&ConnectEvent::Connected { user: who.user, device: who.device })
        }
        "deny" => say(&ConnectEvent::Denied),
        "expire" => say(&ConnectEvent::Expired),
        "fail" => say(&ConnectEvent::Failed { text: "Hearth cannot be reached".into() }),
        other => Err(format!("HEARTH_STANDIN_GRANT: unknown answer {other}")),
    }
}

fn say(event: &ConnectEvent) -> Result<(), String> {
    let line = serde_json::to_string(event).map_err(|e| e.to_string())?;
    println!("{line}");
    Ok(())
}

/// `disconnect [--forget]`: the server `https://gone.example` cannot be
/// told, so that device can only be forgotten.
fn disconnect(home: &Path, opts: &[String]) -> Result<(), String> {
    let who = connected(home)?;
    if who.server == "https://gone.example" && !opts.iter().any(|o| o == "--forget") {
        return Err("Hearth could not be told (no answer: gone.example)".into());
    }
    std::fs::remove_file(saved(home)).map_err(|e| e.to_string())
}

/// The device connected in `home`.
fn connected(home: &Path) -> Result<Connected, String> {
    let text = std::fs::read(saved(home)).map_err(|e| format!("not connected: {e}"))?;
    serde_json::from_slice(&text).map_err(|e| e.to_string())
}

/// `run`: serves the scene until `stop`.
fn serve(home: &Path) -> Result<(), String> {
    let who = connected(home)?;
    let name = required("HEARTH_STANDIN_SCENE")?;
    let scene = Scene::named(&name).ok_or(format!("HEARTH_STANDIN_SCENE: unknown scene {name}"))?;
    let mut service = Service::new(scene, who);
    endpoint::serve(home, |request| service.answer(request)).map_err(|e| e.to_string())
}
