//! Voice messages the web recorded in WebM, made playable on Apple
//! (docs/plans/talk-core.md, section 5): Apple's players read no WebM, but
//! they decode the web's codec inside Apple's own container, CAF. So the
//! same audio packets are moved from one container to the other: no
//! decoding, no encoding, no codec library, no loss.
//!
//! The web now records MP4 first (Hearth's web/src/screens/talk/
//! voicetype.ts), which plays everywhere as it is; this is for the notes
//! recorded before, and for browsers that record WebM only.
//!
//! WebM is Matroska: EBML elements, each an id and a size (variable-length
//! integers), containers holding elements. The web's recorder writes the
//! segment and its clusters with an unknown size (it streams), so the
//! reader below never trusts a container's size: it steps into the
//! containers it needs and over every other element by its size.

use crate::{Error, Result};

// The Matroska elements read here (their ids with the length marker).
const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const AUDIO: u32 = 0xE1;
const BLOCK_GROUP: u32 = 0xA0;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63A2;
const CHANNELS: u32 = 0x9F;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK: u32 = 0xA1;

/// The containers the reader steps into rather than over.
const CONTAINERS: [u32; 6] = [SEGMENT, CLUSTER, TRACKS, TRACK_ENTRY, AUDIO, BLOCK_GROUP];

/// The codec's four-character format ID in CAF (Apple's
/// kAudioFormatOpus), written as bytes.
pub const FORMAT: &[u8; 4] = &[0x6F, 0x70, 0x75, 0x73];

/// The codec's clock: every packet's length is counted at 48 kHz.
const RATE: f64 = 48_000.0;

/// What the reader took from a WebM file.
#[derive(Debug, Default)]
struct Voice {
    codec: String,
    channels: u32,
    /// The decoder's samples to skip at the start (OpusHead's pre-skip).
    pre_skip: u32,
    packets: Vec<Vec<u8>>,
}

/// A WebM voice message's packets moved into CAF, which AVAudioPlayer and
/// AVAudioFile read on every Apple platform the app runs on.
pub fn webm_to_caf(webm: &[u8]) -> Result<Vec<u8>> {
    let v = read_webm(webm)?;
    if v.codec != "A_OPUS" || v.packets.is_empty() {
        return Err(Error::Local(format!("not a voice message this app repackages ({})", v.codec)));
    }
    Ok(write_caf(&v))
}

/// Reads one variable-length integer at `at`: its value (with or without
/// the length marker) and its length. All ones in the value bits is the
/// "unknown size" Matroska allows; it reads as u64::MAX.
fn vint(b: &[u8], at: usize, keep_marker: bool) -> Result<(u64, usize)> {
    let first = *b.get(at).ok_or_else(|| Error::Local("a broken WebM file".into()))?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || at + len > b.len() {
        return Err(Error::Local("a broken WebM file".into()));
    }
    let mut v = if keep_marker { first as u64 } else { (first as u64) & (0xFF >> len) };
    for &x in &b[at + 1..at + len] {
        v = (v << 8) | x as u64;
    }
    let all_ones = (1u64 << (7 * len)) - 1;
    if !keep_marker && v == all_ones {
        v = u64::MAX;
    }
    Ok((v, len))
}

fn read_webm(b: &[u8]) -> Result<Voice> {
    let mut v = Voice { channels: 1, ..Voice::default() };
    let mut at = 0;
    while at < b.len() {
        let (id, n) = vint(b, at, true)?;
        let (size, m) = vint(b, at + n, false)?;
        let body = at + n + m;
        let id = id as u32;
        if CONTAINERS.contains(&id) {
            at = body;
            continue;
        }
        if size == u64::MAX || body + size as usize > b.len() {
            // A leaf of unknown size, or one cut off: the recording ends here.
            break;
        }
        let data = &b[body..body + size as usize];
        match id {
            CODEC_ID => v.codec = String::from_utf8_lossy(data).into_owned(),
            CHANNELS => v.channels = data.iter().fold(0u32, |a, &x| (a << 8) | x as u32),
            // OpusHead: magic (8), version (1), channels (1), pre-skip (2, little-endian).
            CODEC_PRIVATE if data.len() >= 12 && &data[..8] == b"OpusHead" => {
                v.pre_skip = u16::from_le_bytes([data[10], data[11]]) as u32;
            }
            SIMPLE_BLOCK | BLOCK => v.packets.push(frame_of(data)?.to_vec()),
            _ => {}
        }
        at = body + size as usize;
    }
    Ok(v)
}

/// A block's frame: after the track number, the 16-bit time and the flags.
/// The web's recorder never laces several frames into one block; a laced
/// block is refused rather than read wrong.
fn frame_of(block: &[u8]) -> Result<&[u8]> {
    let (_, n) = vint(block, 0, false)?;
    let flags = *block.get(n + 2).ok_or_else(|| Error::Local("a broken WebM block".into()))?;
    if flags & 0x06 != 0 {
        return Err(Error::Local("a laced WebM block".into()));
    }
    Ok(&block[n + 3..])
}

/// How many samples (at 48 kHz) a packet holds, from its first byte (the
/// codec's table of contents: the frame size by configuration, then one,
/// two or a counted number of frames).
fn samples(packet: &[u8]) -> u32 {
    let Some(&toc) = packet.first() else { return 0 };
    let config = toc >> 3;
    // In tenths of a millisecond: SILK 10, 20, 40, 60; hybrid 10, 20; CELT 2.5, 5, 10, 20.
    let tenths = match config {
        0..=11 => [100, 200, 400, 600][(config % 4) as usize],
        12..=15 => [100, 200][(config % 2) as usize],
        _ => [25, 50, 100, 200][(config % 4) as usize],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => packet.get(1).map(|c| (c & 0x3F) as u32).unwrap_or(0),
    };
    frames * tenths * 48 / 10
}

/// Writes CAF (Apple's Core Audio Format): the file header, then the
/// chunks desc (the stream's description), chan (mono or stereo), pakt
/// (each packet's size, and its samples when they differ) and data.
fn write_caf(v: &Voice) -> Vec<u8> {
    let counts: Vec<u32> = v.packets.iter().map(|p| samples(p)).collect();
    let fixed = counts.windows(2).all(|w| w[0] == w[1]).then(|| counts[0]);
    let total: u64 = counts.iter().map(|&c| c as u64).sum();
    let mut out = b"caff\x00\x01\x00\x00".to_vec();

    let mut desc = Vec::with_capacity(32);
    desc.extend_from_slice(&RATE.to_be_bytes());
    desc.extend_from_slice(FORMAT);
    desc.extend_from_slice(&0u32.to_be_bytes()); // format flags
    desc.extend_from_slice(&0u32.to_be_bytes()); // bytes per packet: they vary
    desc.extend_from_slice(&fixed.unwrap_or(0).to_be_bytes()); // frames per packet
    desc.extend_from_slice(&v.channels.to_be_bytes());
    desc.extend_from_slice(&0u32.to_be_bytes()); // bits per channel: compressed
    chunk(&mut out, b"desc", &desc);

    // kAudioChannelLayoutTag_Mono (100 << 16 | 1) or _Stereo (101 << 16 | 2).
    let tag: u32 = if v.channels == 2 { (101 << 16) | 2 } else { (100 << 16) | 1 };
    let mut chan = tag.to_be_bytes().to_vec();
    chan.extend_from_slice(&[0; 8]); // channel bitmap, descriptions: none
    chunk(&mut out, b"chan", &chan);

    let mut pakt = Vec::new();
    pakt.extend_from_slice(&(v.packets.len() as i64).to_be_bytes());
    let valid = total.saturating_sub(v.pre_skip as u64);
    pakt.extend_from_slice(&(valid as i64).to_be_bytes());
    pakt.extend_from_slice(&(v.pre_skip as i32).to_be_bytes()); // priming frames
    pakt.extend_from_slice(&0i32.to_be_bytes()); // remainder frames
    for (p, &c) in v.packets.iter().zip(&counts) {
        ber(&mut pakt, p.len() as u64);
        if fixed.is_none() {
            ber(&mut pakt, c as u64);
        }
    }
    chunk(&mut out, b"pakt", &pakt);

    let mut data = 0u32.to_be_bytes().to_vec(); // edit count
    for p in &v.packets {
        data.extend_from_slice(p);
    }
    chunk(&mut out, b"data", &data);
    out
}

/// One CAF chunk: its type, its size (64-bit, big-endian) and its bytes.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(kind);
    out.extend_from_slice(&(body.len() as i64).to_be_bytes());
    out.extend_from_slice(body);
}

/// CAF's variable-length integer (BER: seven bits a byte, high bit set on
/// all but the last).
fn ber(out: &mut Vec<u8>, mut v: u64) {
    let mut bytes = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push(((v & 0x7F) as u8) | 0x80);
        v >>= 7;
    }
    bytes.reverse();
    out.extend_from_slice(&bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_lengths_come_from_the_table_of_contents() {
        // CELT fullband 20 ms, one frame: 960 samples.
        assert_eq!(samples(&[0xFC, 0]), 960);
        // SILK 60 ms, two frames.
        assert_eq!(samples(&[(3 << 3) | 1]), 2 * 2880);
        // Hybrid 10 ms, a counted three frames.
        assert_eq!(samples(&[(12 << 3) | 3, 3]), 3 * 480);
    }

    #[test]
    fn ber_is_seven_bits_a_byte() {
        let mut v = Vec::new();
        ber(&mut v, 300);
        assert_eq!(v, [0x82, 0x2C]);
        v.clear();
        ber(&mut v, 5);
        assert_eq!(v, [5]);
    }

    #[test]
    fn an_unknown_size_reads_as_such() {
        assert_eq!(vint(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF], 0, false).unwrap().0, u64::MAX);
        assert_eq!(vint(&[0x81], 0, false).unwrap(), (1, 1));
    }
}
