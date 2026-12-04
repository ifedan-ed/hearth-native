//! The QR code of a sign-in page, for the phone to scan. Each app draws
//! the modules itself (crisp at any scale, in the OS's colours), so this
//! hands back the square of modules and nothing drawn.

use qrcode::{EcLevel, QrCode};

/// A QR code: `size` × `size` modules, row by row, `true` for dark.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Qr {
    /// Modules on a side (without the quiet zone, which the app leaves as
    /// four modules of background around it).
    pub size: u32,
    /// The modules, row by row.
    pub dark: Vec<bool>,
}

/// The QR code of `text` at error correction M (a phone's camera reads it
/// off a screen at a glance; H would make it denser for nothing).
pub fn encode(text: &str) -> Option<Qr> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).ok()?;
    let size = u32::try_from(code.width()).ok()?;
    let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Some(Qr { size, dark })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_page_is_a_small_square() {
        let qr = encode("https://hearth.example/connect?grant=g_0123456789abcdef").unwrap();
        assert_eq!(qr.dark.len() as u32, qr.size * qr.size);
        assert!(qr.size <= 41, "{} modules", qr.size);
        // The finder pattern's corner is dark.
        assert!(qr.dark[0]);
    }
}
