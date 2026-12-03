//! The web's WebM voice messages repackaged for Apple (src/voice.rs), on a
//! real recording made by Chrome's MediaRecorder as the web's Talk makes
//! them (tools/talk/web-voice.mjs: Chrome's fake microphone, a tone).
//! With HN_VOICE_OUT set, what the core makes of it is written there:
//! the Apple workflow's core job does (ci/apple/build-core.sh), and its
//! quick job plays it on an iPhone simulator (ci/apple/voice-probe.sh).

use std::path::PathBuf;

fn here(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(name)
}

/// The CAF's chunks: (type, body).
fn chunks(caf: &[u8]) -> Vec<([u8; 4], &[u8])> {
    assert_eq!(&caf[..8], b"caff\x00\x01\x00\x00");
    let mut out = Vec::new();
    let mut at = 8;
    while at < caf.len() {
        let kind: [u8; 4] = caf[at..at + 4].try_into().unwrap();
        let size = i64::from_be_bytes(caf[at + 4..at + 12].try_into().unwrap()) as usize;
        out.push((kind, &caf[at + 12..at + 12 + size]));
        at += 12 + size;
    }
    out
}

#[test]
fn a_web_voice_message_becomes_caf() {
    let webm = std::fs::read(here("web-voice.webm")).unwrap();
    let caf = hearth_core_talk::voice::webm_to_caf(&webm).unwrap();
    let c = chunks(&caf);
    assert_eq!(c.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [*b"desc", *b"chan", *b"pakt", *b"data"]);

    let desc = c[0].1;
    assert_eq!(f64::from_be_bytes(desc[..8].try_into().unwrap()), 48_000.0);
    assert_eq!(&desc[8..12], hearth_core_talk::voice::FORMAT);
    let per_packet = u32::from_be_bytes(desc[20..24].try_into().unwrap());
    assert_eq!(per_packet, 2880, "Chrome's recorder writes 60 ms packets");
    assert_eq!(u32::from_be_bytes(desc[24..28].try_into().unwrap()), 1, "mono");

    // Every packet of the recording (ffprobe counts 41), and the data is
    // exactly them, after the edit count.
    let pakt = c[2].1;
    let packets = i64::from_be_bytes(pakt[..8].try_into().unwrap());
    assert_eq!(packets, 41);
    let mut sizes = 0usize;
    let mut at = 24;
    for _ in 0..packets {
        let mut v = 0usize;
        loop {
            let b = pakt[at];
            at += 1;
            v = (v << 7) | (b & 0x7F) as usize;
            if b & 0x80 == 0 {
                break;
            }
        }
        sizes += v;
    }
    assert_eq!(at, pakt.len());
    assert_eq!(c[3].1.len(), 4 + sizes);
    // 2.4 seconds less the decoder's pre-skip.
    let valid = i64::from_be_bytes(pakt[8..16].try_into().unwrap());
    let priming = i32::from_be_bytes(pakt[16..20].try_into().unwrap());
    assert_eq!(valid + priming as i64, packets * per_packet as i64);

    if let Ok(out) = std::env::var("HN_VOICE_OUT") {
        std::fs::write(out, &caf).unwrap();
    }
}

#[test]
fn what_is_not_a_voice_message_is_refused() {
    assert!(hearth_core_talk::voice::webm_to_caf(b"not a webm file").is_err());
    assert!(hearth_core_talk::voice::webm_to_caf(&[]).is_err());
}
