//! The stand-in's thumbnails, made without any image library (stored
//! deflate blocks, CRC-32 and Adler-32 by hand): a picture's is a soft
//! diagonal blend of two colours, a document's a white page with grey
//! lines of text, so the apps' screenshots show thumbnails that read as
//! what they stand for (one flat colour read as a broken picture).

/// A picture's thumbnail: `w` x `h`, blending from `from` at the top left
/// to `to` at the bottom right.
pub(crate) fn picture(w: u32, h: u32, from: [u8; 3], to: [u8; 3]) -> Vec<u8> {
    let span = (w + h).max(2) - 2;
    encode(w, h, |x, y| {
        let t = (x + y) as f32 / span.max(1) as f32;
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        [mix(from[0], to[0]), mix(from[1], to[1]), mix(from[2], to[2])]
    })
}

/// A document's thumbnail: a white page, a margin, and grey bars for
/// lines of text (every other band of rows, the last line of each group
/// shorter).
pub(crate) fn page(w: u32, h: u32) -> Vec<u8> {
    let margin = w / 8;
    let line = (h / 24).max(1);
    encode(w, h, |x, y| {
        let band = y / line;
        let in_text = y > margin && y < h - margin && x >= margin && x < w - margin;
        let short = band % 10 == 9 && x > w / 2;
        if in_text && band.is_multiple_of(2) && !short { [200, 200, 204] } else { [255, 255, 255] }
    })
}

/// A `w` x `h` RGB PNG of the pixels `at(x, y)` gives.
fn encode(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    // Each row: filter type 0, then the pixels.
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            raw.extend_from_slice(&at(x, y));
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut c = kind.to_vec();
    c.extend_from_slice(data);
    out.extend_from_slice(&c);
    out.extend_from_slice(&crc32(&c).to_be_bytes());
}

/// zlib with stored (uncompressed) deflate blocks.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
    for (i, b) in blocks.iter().enumerate() {
        out.push(u8::from(i + 1 == blocks.len()));
        let n = b.len() as u16;
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(!n).to_le_bytes());
        out.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &x in data {
        c ^= x as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}
