//! Standard rooms' messages (Hearth's docs/talk-format.md, "Standard
//! rooms"): a room the server can read sends its messages unsealed.
//!
//! The bytes keep a sealed message's 54-byte header, so every route, the
//! outbox, the events and the store carry both kinds the same way; only
//! the magic (`HRTC` rather than `HRTM`) and what follows differ: the
//! payload's JSON as it is, with no padding, no seal and no signature.
//! Generation and the sender's pgen are always 0 (a Standard room has no
//! keys). The sender is a member's id, 0 for what the server wrote (a bot,
//! the Copilot) or a guest's id negated; the header carries it as the
//! same eight bytes either way, so it is read here as signed.
//!
//! Opening needs no keys, so a Standard room reads and writes while the
//! person's Talk keys are still locked on this device.

use crate::{Error, Result};
use hearth_crypt::talk::{HEAD_LEN, Head, MAX_PAYLOAD, kind};

/// A Standard room's message starts with this.
pub const MAGIC: &[u8; 4] = b"HRTC";
/// The format's version (byte 4), as a sealed message's.
const VERSION: u8 = 1;

/// Whether stored bytes are a Standard room's message (rather than a
/// sealed one): the magic alone decides which way a message is opened.
pub fn is_plain(m: &[u8]) -> bool {
    m.len() >= MAGIC.len() && &m[..MAGIC.len()] == MAGIC
}

/// A Standard room's message read: its header (sender as Hearth's signed
/// id) and its payload's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainMessage<'a> {
    /// What the message is (`kind::MESSAGE`, `kind::REACTION`, ...).
    pub kind: u8,
    /// The room.
    pub room: i64,
    /// A member's id; 0 for the server (a bot, the Copilot); below 0 a
    /// guest.
    pub sender: i64,
    /// The message this one refers to (an edit's, a reaction's); 0 none.
    pub reference: i64,
    /// The sender's random id for it (the message's stable key).
    pub client: [u8; 16],
    /// The payload's JSON, as written.
    pub payload: &'a [u8],
}

/// Reads a Standard room's message, refusing what Hearth would refuse:
/// another magic or version, an unknown kind, no room, a generation or
/// pgen other than 0, a reference below 0, no payload or one over the
/// 64 KiB limit, a payload that is not one JSON object of version 1.
pub fn open(m: &[u8]) -> Result<PlainMessage<'_>> {
    if m.len() <= HEAD_LEN || m.len() > HEAD_LEN + MAX_PAYLOAD || !is_plain(m) || m[4] != VERSION {
        return Err(Error::Crypto);
    }
    if m[5] < kind::MESSAGE || m[5] > kind::LAST {
        return Err(Error::Crypto);
    }
    let i64_at = |i: usize| i64::from_be_bytes(m[i..i + 8].try_into().expect("8 bytes"));
    let u32_at = |i: usize| u32::from_be_bytes(m[i..i + 4].try_into().expect("4 bytes"));
    let (room, generation, sender, pgen, reference) = (i64_at(6), u32_at(14), i64_at(18), u32_at(26), i64_at(30));
    if room <= 0 || generation != 0 || pgen != 0 || reference < 0 {
        return Err(Error::Crypto);
    }
    let payload = &m[HEAD_LEN..];
    // One JSON object of version 1, as Hearth's ParsePlain checks: what
    // the view reads is then always a payload it can take apart. (A
    // struct would also take an array, `[1]`, so the object is read as
    // one.)
    let object: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(payload).map_err(|_| Error::Crypto)?;
    if object.get("v").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(Error::Crypto);
    }
    Ok(PlainMessage {
        kind: m[5],
        room,
        sender,
        reference,
        client: m[38..HEAD_LEN].try_into().expect("16 bytes"),
        payload,
    })
}

/// Writes a Standard room's message as `sender`: the header with
/// generation and pgen 0, then the payload as it is. Refuses a payload
/// over the limit (Hearth would).
pub fn build(kind: u8, room: i64, sender: i64, reference: i64, client: [u8; 16], payload: &[u8]) -> Result<Vec<u8>> {
    if payload.is_empty() || payload.len() > MAX_PAYLOAD {
        return Err(Error::Crypto);
    }
    // The sealed header's layout, written by the crypto crate so the two
    // kinds can never drift apart; only the magic is this kind's.
    let head = Head {
        kind,
        room: room as u64,
        generation: 0,
        sender: sender as u64,
        sender_pgen: 0,
        reference: reference as u64,
        client,
    };
    let mut out = Vec::with_capacity(HEAD_LEN + payload.len());
    out.extend_from_slice(&head.to_bytes());
    out[..MAGIC.len()].copy_from_slice(MAGIC);
    out.extend_from_slice(payload);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by Hearth's own talk.PlainMessage (internal/talk/plain.go)
    /// for these headers and payloads, client id 00 01 .. 0f: a guest's
    /// message (sender -7), a webhook's (sender 0, ref 3) and a member's
    /// vote (sender 41, a reaction to 5).
    const GO_VECTORS: [(&str, u8, i64, i64, &str); 3] = [
        (
            "485254430101000000000000000c00000000fffffffffffffff9000000000000000000000000000102030405060708090a0b0c0d0e0f7b2276223a312c2274657874223a2248656c6c6f222c2266726f6d223a224164612028677565737429222c226775657374223a747275657d",
            kind::MESSAGE,
            -7,
            0,
            r#"{"v":1,"text":"Hello","from":"Ada (guest)","guest":true}"#,
        ),
        (
            "485254430101000000000000000c000000000000000000000000000000000000000000000003000102030405060708090a0b0c0d0e0f7b2276223a312c2274657874223a224275696c642034313220706173736564222c22626f74223a22776562686f6f6b222c22626f744e616d65223a224349227d",
            kind::MESSAGE,
            0,
            3,
            r#"{"v":1,"text":"Build 412 passed","bot":"webhook","botName":"CI"}"#,
        ),
        (
            "485254430104000000000000000c000000000000000000000029000000000000000000000005000102030405060708090a0b0c0d0e0f7b2276223a312c22656d6f6a69223a2231efb88fe283a3222c226f6e223a747275657d",
            kind::REACTION,
            41,
            5,
            "{\"v\":1,\"emoji\":\"1\u{FE0F}\u{20E3}\",\"on\":true}",
        ),
    ];

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn client() -> [u8; 16] {
        std::array::from_fn(|i| i as u8)
    }

    #[test]
    fn builds_hearths_bytes_and_opens_them() {
        for (hex, k, sender, reference, payload) in GO_VECTORS {
            let want = unhex(hex);
            let built = build(k, 12, sender, reference, client(), payload.as_bytes()).unwrap();
            assert_eq!(built, want, "byte for byte as Hearth writes it");
            assert!(is_plain(&built));
            let m = open(&want).unwrap();
            assert_eq!(
                m,
                PlainMessage { kind: k, room: 12, sender, reference, client: client(), payload: payload.as_bytes() }
            );
        }
    }

    #[test]
    fn refuses_what_hearth_refuses() {
        let good = build(kind::MESSAGE, 12, 4, 0, client(), br#"{"v":1,"text":"x"}"#).unwrap();
        assert!(open(&good).is_ok());
        let broken = |at: usize, b: u8| {
            let mut m = good.clone();
            m[at] = b;
            m
        };
        assert!(open(&broken(3, b'M')).is_err(), "a sealed message's magic");
        assert!(open(&broken(4, 2)).is_err(), "another version");
        assert!(open(&broken(5, 0)).is_err(), "kind 0");
        assert!(open(&broken(5, kind::LAST + 1)).is_err(), "an unknown kind");
        assert!(open(&broken(17, 1)).is_err(), "a generation");
        assert!(open(&broken(29, 1)).is_err(), "a pgen");
        assert!(open(&broken(30, 0x80)).is_err(), "a reference below 0");
        assert!(open(&good[..HEAD_LEN]).is_err(), "no payload");
        let room0 = build(kind::MESSAGE, 0, 4, 0, client(), br#"{"v":1}"#).unwrap();
        assert!(open(&room0).is_err(), "no room");
        for p in [&br#"{"v":2}"#[..], b"[1]", b"not json", br#"{"text":"no version"}"#] {
            let m = build(kind::MESSAGE, 12, 4, 0, client(), p).unwrap();
            assert!(open(&m).is_err(), "{}", String::from_utf8_lossy(p));
        }
        assert!(build(kind::MESSAGE, 12, 4, 0, client(), &vec![b' '; MAX_PAYLOAD + 1]).is_err());
        assert!(build(kind::MESSAGE, 12, 4, 0, client(), b"").is_err());
    }
}
