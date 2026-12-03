//! Cross tests with the web's own crypto (docs/plans/talk-core.md,
//! section 1): web-vectors.json was sealed by Hearth's WebAssembly build
//! exactly as Talk's worker uses it (tools/crypt/web-vectors.mjs), and
//! must open here; core-vectors.json is sealed here and must open with
//! the web's (tools/crypt/web-check.mjs). Made-up people and words only.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hearth_core_talk::payload::{Body, Payload};
use hearth_crypt::identity::Identity;
use hearth_crypt::talk::{self, Keyring};
use serde_json::{Value, json};
use sha2::Digest;
use std::path::PathBuf;

fn here(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

fn b(v: &Value) -> Vec<u8> {
    STANDARD.decode(v.as_str().expect("base64 text")).expect("base64")
}

fn key32(v: &Value) -> [u8; 32] {
    b(v).try_into().expect("32 bytes")
}

/// Ben's keyring as a device of his opens it: his identity from his unlock
/// key, Ada's signing key from her public bundle.
fn bens_ring(v: &Value) -> Keyring {
    let (ada, ben) = (&v["people"][0], &v["people"][1]);
    let mut ring = Keyring::new(9);
    let id = talk::open_identity(&key32(&ben["unlock"]), &b(&ben["sealed"]), &b(&ben["public"]), 9, 1)
        .expect("Ben's identity");
    ring.add_identity(1, id);
    ring.add_signer(7, 1, &b(&ada["public"])[5 + 1216..]).expect("Ada's key");
    ring
}

#[test]
fn what_the_web_sealed_opens_in_the_core() {
    let v: Value = serde_json::from_slice(&std::fs::read(here("web-vectors.json")).unwrap()).unwrap();
    let room = v["room"].as_u64().unwrap();
    let mut ring = bens_ring(&v);

    // The generation Ada's web device made: signature, wrap, commitment.
    let g = &v["generation"];
    let key = ring
        .open_generation(&b(&g["wraps"]["9"]), room, 1, 7, 1, &key32(&g["commitment"]), &b(&g["signature"]))
        .expect("the web's generation opens");
    assert_eq!(*key, key32(&g["key"]));

    // Every message: its header, and its payload as the web wrote it.
    for m in v["messages"].as_array().unwrap() {
        let (head, plain) = ring.open(&b(&m["body"])).expect("the web's message opens");
        assert_eq!(head.kind as u64, m["kind"].as_u64().unwrap());
        assert_eq!(head.reference, m["ref"].as_u64().unwrap());
        assert_eq!(hearth_crypt::hex(&head.client), m["client"].as_str().unwrap());
        let opened: Value = serde_json::from_slice(&plain).unwrap();
        assert_eq!(opened, m["payload"]);
        // And the core reads it into what the apps draw.
        let p: Payload = serde_json::from_slice(&plain).unwrap();
        let body = Body::of(head.kind, &p);
        match m["payload"] {
            ref x if x["voice"].is_object() => {
                let Body::Voice { duration_ms, waveform, media } = body else { panic!("a voice note") };
                assert_eq!(duration_ms, 7000);
                assert_eq!(waveform.len(), 48);
                assert_eq!(media.id, 13);
            }
            ref x if x["notice"] == "call" => assert_eq!(body, Body::Call { video: true }),
            ref x if head.kind == talk::kind::MESSAGE && x["text"].is_string() => {
                assert_eq!(body.line(), x["text"].as_str().unwrap())
            }
            _ => {}
        }
    }

    // A changed byte anywhere is refused.
    let mut bad = b(&v["messages"][0]["body"]);
    let at = bad.len() / 2;
    bad[at] ^= 1;
    assert!(ring.open(&bad).is_err());

    // The passkey's wrap of Ada's unlock key opens with its PRF output,
    // and the PRF input is the web's.
    let p = &v["prf"];
    assert_eq!(hearth_crypt::hex(&talk::prf_input()), p["input"].as_str().unwrap());
    let unlock = talk::prf_unwrap(&b(&p["output"]), &b(&p["wrap"]), 7).expect("the PRF wrap opens");
    assert_eq!(*unlock, key32(&v["people"][0]["unlock"]));

    // The sealed file opens to its bytes.
    let dir = tempfile::tempdir().unwrap();
    let (sealed, plain) = (dir.path().join("sealed"), dir.path().join("plain"));
    std::fs::write(&sealed, b(&v["file"]["sealed"])).unwrap();
    hearth_core_talk::media::open_file(&sealed, &plain, &key32(&v["file"]["key"])).expect("the web's file opens");
    let got = std::fs::read(&plain).unwrap();
    assert_eq!(got.len() as u64, v["file"]["plainLen"].as_u64().unwrap());
    assert!(got.iter().enumerate().all(|(i, &x)| x as usize == (i * 7) % 251));
}

/// Seals the core's own vectors (written with HN_WRITE_VECTORS=1, for
/// tools/crypt/web-check.mjs) and, either way, checks the committed ones
/// open here too.
#[test]
fn what_the_core_seals_is_kept_for_the_web_check() {
    let path = here("core-vectors.json");
    if std::env::var("HN_WRITE_VECTORS").as_deref() == Ok("1") {
        std::fs::write(&path, serde_json::to_vec_pretty(&core_vectors()).unwrap()).unwrap();
    }
    let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut ring = bens_ring(&v);
    let g = &v["generation"];
    ring.open_generation(&b(&g["wraps"]["9"]), 42, 1, 7, 1, &key32(&g["commitment"]), &b(&g["signature"])).unwrap();
    for m in v["messages"].as_array().unwrap() {
        let (_, plain) = ring.open(&b(&m["body"])).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&plain).unwrap(), m["payload"]);
    }
}

/// The same shapes as the web's vectors, made by the core.
fn core_vectors() -> Value {
    let e = |x: &[u8]| STANDARD.encode(x);
    let person = |user: u64| {
        let unlock = *hearth_crypt::random_key().unwrap();
        let id = Identity::generate().unwrap();
        let sealed = talk::seal_identity(&unlock, &id, user, 1).unwrap();
        (unlock, id, sealed)
    };
    let (ada_unlock, ada, ada_sealed) = person(7);
    let (ben_unlock, ben, ben_sealed) = person(9);
    let (ada_pub, ben_pub) = (ada.public_bundle(), ben.public_bundle());
    let mut ring = Keyring::new(7);
    ring.add_identity(1, ada);
    let g = ring.new_generation(42, 1).unwrap();
    let wraps = json!({
        "7": e(&ring.wrap_for(&ada_pub, 42, 1).unwrap()),
        "9": e(&ring.wrap_for(&ben_pub, 42, 1).unwrap()),
    });
    let payloads = [
        (1u8, 0u64, json!({"v": 1, "text": "Lunch at one?"})),
        (4, 1, json!({"v": 1, "emoji": "🎉", "on": true})),
        (
            1,
            0,
            json!({"v": 1, "file": {"id": 5, "key": e(&[3; 32]), "mime": "image/png", "name": "Plan.png", "size": 1234, "w": 640, "h": 480}}),
        ),
        (5, 0, json!({"v": 1, "notice": "call", "video": false, "key": e(&[9; 32])})),
    ];
    let messages: Vec<Value> = payloads
        .iter()
        .enumerate()
        .map(|(i, (kind, reference, p))| {
            let client: [u8; 16] = rand::random();
            let body = ring.seal(*kind, 42, 1, *reference, client, p.to_string().as_bytes()).unwrap();
            json!({"seq": i + 1, "kind": kind, "ref": reference, "client": hearth_crypt::hex(&client), "body": e(&body), "payload": p})
        })
        .collect();
    let cred: [u8; 16] = rand::random();
    let cred_hash: [u8; 32] = sha2::Sha256::digest(cred).into();
    let prf: [u8; 32] = rand::random();
    let file_key = *hearth_crypt::random_key().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (plain, sealed) = (dir.path().join("plain"), dir.path().join("sealed"));
    std::fs::write(&plain, (0..150_000usize).map(|i| ((i * 7) % 251) as u8).collect::<Vec<_>>()).unwrap();
    hearth_core_talk::media::seal_file(&plain, &sealed, &file_key, hearth_crypt::stream::Header::random(16).unwrap())
        .unwrap();
    json!({
        "note": "Made by the core's test (crates/talk/tests/web.rs, HN_WRITE_VECTORS=1); made-up people and words.",
        "room": 42,
        "people": [
            {"user": 7, "unlock": e(&ada_unlock), "public": e(&ada_pub), "sealed": e(&ada_sealed)},
            {"user": 9, "unlock": e(&ben_unlock), "public": e(&ben_pub), "sealed": e(&ben_sealed)},
        ],
        "generation": {"gen": 1, "creator": 7, "creatorPgen": 1, "commitment": e(&g.commitment), "signature": e(&g.signature), "wraps": wraps, "key": e(&*g.key)},
        "messages": messages,
        "prf": {"user": 7, "output": e(&prf), "wrap": e(&talk::prf_wrap(&prf, &ada_unlock, 7, &cred_hash).unwrap())},
        "file": {"key": e(&file_key), "plainLen": 150_000, "sealed": e(&std::fs::read(&sealed).unwrap())},
    })
}
