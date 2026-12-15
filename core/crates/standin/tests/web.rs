//! The stand-in's `--web`: Hearth's web app served signed in as demo for
//! the budgets' web reader timing (src/web.rs). A small app folder made
//! here stands for the one ci/apple/web-app.py fetches: its page, with
//! Hearth's signed-out boot element, and one built file.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command};

struct Standin(Child, String);

impl Drop for Standin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn standin(args: &[&str]) -> Result<Standin, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hearth-standin"))
        .args(["--listen", "127.0.0.1:0"])
        .args(args)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let mut line = String::new();
    err.read_line(&mut line).unwrap();
    if !line.contains("listening on") {
        let _ = child.wait();
        return Err(line);
    }
    let addr = line.trim().rsplit(' ').next().unwrap().to_string();
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut err, &mut std::io::sink());
    });
    Ok(Standin(child, addr))
}

/// One request on its own connection: the status, the headers (lower
/// case names) and the body as text.
fn call(addr: &str, method: &str, path: &str, extra: &str, body: &str) -> (u16, String, String) {
    let mut c = TcpStream::connect(addr).unwrap();
    write!(
        c,
        "{method} {path} HTTP/1.1\r\nHost: standin\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut all = String::new();
    c.read_to_string(&mut all).unwrap();
    let (head, body) = all.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_ascii_lowercase(), body.to_string())
}

/// An app folder as Hearth serves its page: the boot element signed out,
/// with Hearth's theming, and one built file.
fn app_folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::write(
        dir.path().join("index.html"),
        r##"<!doctype html><html><head><script id="boot" type="application/json">{"signedIn":false,"apps":[],"unread":0,"mailUnread":0,"confirmed":false,"theming":{"name":"Hearth","primary":"#0082c9"},"copilot":false}</script><script type="module" src="/assets/index-AbCd1234.js"></script></head><body><div id="root"></div></body></html>"##,
    )
    .unwrap();
    std::fs::write(dir.path().join("assets/index-AbCd1234.js"), "console.log('app')").unwrap();
    dir
}

#[test]
fn the_web_app_is_served_signed_in_and_times_the_open() {
    let dir = app_folder();
    let s = standin(&["--web", dir.path().to_str().unwrap()]).unwrap();

    // The Library's page: demo's boot (signed in, the CSRF token, no token
    // in the page), Hearth's theming kept, and the session's cookie.
    let (status, head, page) = call(&s.1, "GET", "/files/library", "", "");
    assert_eq!(status, 200);
    assert!(head.contains("set-cookie: hearth-standin=s-demo"), "{head}");
    assert!(page.contains(r#""signedIn":true"#) && page.contains(r#""csrf":"standin-csrf""#), "{page}");
    assert!(page.contains("#0082c9") && !page.contains(r#""token""#), "{page}");
    assert!(!page.contains("/standin/web-timing"), "no timing unless asked");
    // A book's page is the app's page too; a page of any other address
    // stays the stand-in's plain one.
    assert!(call(&s.1, "GET", "/reader/60", "", "").2.contains(r#""signedIn":true"#));
    assert!(!call(&s.1, "GET", "/notes", "", "").2.contains("signedIn"));

    // The timed page carries the book's place's words and its title, and
    // the watcher ahead of the timing script; the stand-in records that
    // it served open 4's page.
    let (_, _, timed) = call(&s.1, "GET", "/files/library?time=open&run=4", "", "");
    assert!(timed.contains(r#""She stood and watched it"#) && timed.contains(r#""Harbour Lights""#), "{timed}");
    let scripts = inline_scripts(&timed);
    assert_eq!(scripts.len(), 2, "the watcher and the timing script: {timed}");
    assert!(scripts[0].contains("addEventListener('error'"), "the watcher first: {}", scripts[0]);
    assert!(scripts[1].contains("card.click()"), "then the timing: {}", scripts[1]);

    // Built files, cached; nothing outside assets/.
    let (status, head, js) = call(&s.1, "GET", "/assets/index-AbCd1234.js", "", "");
    assert_eq!((status, js.as_str()), (200, "console.log('app')"));
    assert!(head.contains("content-type: text/javascript") && head.contains("immutable"), "{head}");
    assert_eq!(call(&s.1, "GET", "/assets/..%2Findex.html", "", "").0, 404);
    assert_eq!(call(&s.1, "GET", "/assets/none-AbCd1234.js", "", "").0, 404);

    // The web's calls are signed in by the cookie alone: the reader's
    // shelf and settings.
    let cookie = "Cookie: other=1; hearth-standin=s-demo\r\n";
    let (status, _, shelf) = call(&s.1, "GET", "/api/v1/reader/library", cookie, "");
    assert_eq!(status, 200);
    assert!(shelf.contains("Harbour Lights"), "{shelf}");
    let (status, _, settings) = call(&s.1, "GET", "/api/v1/me/reader", cookie, "");
    assert_eq!(status, 200);
    assert!(settings.contains(r#""fontSize":18"#) && settings.contains(r#""flow":"scroll""#), "{settings}");
    assert_eq!(call(&s.1, "GET", "/api/v1/reader/library", "", "").0, 401);

    // The page's reports (a stage, an error, the open), kept as sent and
    // listed oldest first after the stand-in's own record of the page.
    for report in [
        r#"{"run":"4","kind":"stage","stage":"card"}"#,
        r#"{"run":"4","kind":"error","message":"SyntaxError","where":"page:1:2"}"#,
        r#"{"run":"4","kind":"open","ms":120.5,"atPlace":true}"#,
    ] {
        assert_eq!(call(&s.1, "POST", "/standin/web-timing", "Content-Type: application/json\r\n", report).0, 204);
    }
    assert_eq!(call(&s.1, "POST", "/standin/web-timing", "", "not json").0, 400);
    let (_, _, kept) = call(&s.1, "GET", "/standin/web-timing", "", "");
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(
        kept,
        serde_json::json!({"timings": [
            {"run": "4", "kind": "served"},
            {"run": "4", "kind": "stage", "stage": "card"},
            {"run": "4", "kind": "error", "message": "SyntaxError", "where": "page:1:2"},
            {"run": "4", "kind": "open", "ms": 120.5, "atPlace": true},
        ]})
    );
}

/// The page scripts written into the page (no `src`), in order.
fn inline_scripts(page: &str) -> Vec<&str> {
    page.split("<script>").skip(1).map(|s| s.split("</script>").next().unwrap()).collect()
}

/// The names a script declares at its top level: its lines indented by
/// two spaces (the body of its one arrow function) that start `const` or
/// `let`, each `name =` of the line (`const a = 1, b = 2`).
fn top_level_names(script: &str) -> Vec<String> {
    script
        .lines()
        .filter_map(|l| l.strip_prefix("  ").filter(|l| !l.starts_with(' ')))
        .filter_map(|l| l.strip_prefix("const ").or_else(|| l.strip_prefix("let ")))
        .flat_map(|decl| decl.split(", ").filter_map(|part| part.split_once(" = ").map(|(n, _)| n.trim().to_string())))
        .collect()
}

/// The timed page's scripts must parse in a browser: a name declared
/// twice at the same level is a syntax error before any line runs, and
/// that page never reported (the build 16 run whose web opens were all
/// "reported nothing"). The browsers are not here, so this checks that
/// one fault, which a test of the served text cannot otherwise see.
#[test]
fn the_timed_page_scripts_declare_each_name_once() {
    let dir = app_folder();
    let s = standin(&["--web", dir.path().to_str().unwrap()]).unwrap();
    let (_, _, timed) = call(&s.1, "GET", "/files/library?time=open&run=1", "", "");
    for script in inline_scripts(&timed) {
        let names = top_level_names(script);
        assert!(names.contains(&"run".to_string()), "the run's number is read: {names:?}");
        let mut seen = std::collections::HashSet::new();
        for n in &names {
            assert!(seen.insert(n), "{n} declared twice in:\n{script}");
        }
    }
}

#[test]
fn without_web_the_pages_stay_plain_and_a_wrong_folder_stops_it() {
    let s = standin(&[]).unwrap();
    let (status, _, page) = call(&s.1, "GET", "/files/library", "", "");
    assert_eq!(status, 200);
    assert!(!page.contains("signedIn") && page.contains("<h1>Hearth</h1>"), "{page}");
    assert_eq!(call(&s.1, "GET", "/assets/index-AbCd1234.js", "", "").0, 200, "the plain page, as before");
    drop(s);

    // A folder that is not the app: the stand-in says so and does not start.
    let empty = tempfile::tempdir().unwrap();
    let err = standin(&["--web", empty.path().to_str().unwrap()]).err().expect("refused");
    assert!(err.contains("--web") && err.contains("index.html"), "{err}");
}
