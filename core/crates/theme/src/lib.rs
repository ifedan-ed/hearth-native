//! hearth-core-theme: the accent colours of a primary colour.
//!
//! The same derivation as Hearth's web (internal/theming, css.go and
//! ramp.go in the Hearth repository): the primary is the accent only;
//! the accent is the primary darkened (light) or lightened (dark) just
//! enough to read at WCAG AA (4.5:1) on white and on the darkest light
//! surface (#ebebeb), or on black and the dark surface (#292929); the
//! pale and deep tints are steps of Fluent 2's brand ramp, sixteen mixes
//! toward black and white. Written once here so every app paints the
//! same colours as the web for any instance's colour; the tests pin the
//! web's defaults (web/src/styles.css).

/// Hearth's default primary colour (internal/theming's DefaultPrimary).
pub const DEFAULT_PRIMARY: &str = "#0082c9";

/// The colours taken from the primary, `#rrggbb`, for light and dark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// The primary itself (the web's header).
    pub brand: String,
    /// Text on the primary.
    pub brand_text: String,
    /// Light: buttons, links, selection marks.
    pub accent: String,
    /// Light: the accent pressed or hovered.
    pub accent_hover: String,
    /// Light: text on the accent.
    pub accent_text: String,
    /// Light: a selected row's fill.
    pub accent_soft: String,
    /// Light: a selected row hovered.
    pub accent_soft_hover: String,
    /// Light: text on the soft fill.
    pub accent_soft_text: String,
    /// Dark: the accent.
    pub dark_accent: String,
    /// Dark: the accent hovered.
    pub dark_accent_hover: String,
    /// Dark: text on the accent.
    pub dark_accent_text: String,
    /// Dark: a selected row's fill.
    pub dark_accent_soft: String,
    /// Dark: a selected row hovered.
    pub dark_accent_soft_hover: String,
    /// Dark: text on the soft fill.
    pub dark_accent_soft_text: String,
}

/// A colour with channels from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgb(f64, f64, f64);

const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);
const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);

/// How far each ramp step mixes toward black (negative) or white,
/// brand10 to brand160 (ramp.go's rampMix).
const RAMP_MIX: [f64; 16] =
    [-0.80, -0.68, -0.58, -0.48, -0.36, -0.24, -0.12, 0.0, 0.12, 0.24, 0.36, 0.46, 0.56, 0.68, 0.82, 0.90];

impl Rgb {
    fn parse(s: &str) -> Option<Rgb> {
        if s.len() != 7 || !s.starts_with('#') {
            return None;
        }
        let n = u32::from_str_radix(&s[1..], 16).ok()?;
        let ch = |shift: u32| f64::from((n >> shift) & 0xff) / 255.0;
        Some(Rgb(ch(16), ch(8), ch(0)))
    }

    fn hex(self) -> String {
        let f = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", f(self.0), f(self.1), f(self.2))
    }

    fn mix(self, d: Rgb, t: f64) -> Rgb {
        Rgb(self.0 + (d.0 - self.0) * t, self.1 + (d.1 - self.1) * t, self.2 + (d.2 - self.2) * t)
    }

    fn luminance(self) -> f64 {
        let lin = |v: f64| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The least move toward `d` that makes `c` pass `ok`, judged as written
/// (#rrggbb), as the web's `toward`.
fn toward(c: Rgb, d: Rgb, ok: impl Fn(Rgb) -> bool) -> Rgb {
    let mut t = 0.0;
    while t <= 1.0 {
        let m = Rgb::parse(&c.mix(d, t).hex()).unwrap_or(d);
        if ok(m) {
            return m;
        }
        t += 0.02;
    }
    d
}

/// Fluent's step (10 to 160) of the colour's ramp.
fn step(c: Rgb, n: usize) -> Rgb {
    let t = RAMP_MIX[n / 10 - 1];
    if t < 0.0 { c.mix(BLACK, -t) } else { c.mix(WHITE, t) }
}

/// The palette of a primary colour; an unreadable value is the default.
pub fn palette_of(primary: &str) -> Palette {
    let p = Rgb::parse(&primary.to_ascii_lowercase())
        .or_else(|| Rgb::parse(DEFAULT_PRIMARY))
        .unwrap_or(Rgb(0.0, 0.51, 0.79));
    let light_surface = Rgb::parse("#ebebeb").unwrap_or(WHITE);
    let dark_surface = Rgb::parse("#292929").unwrap_or(BLACK);
    let accent = toward(p, BLACK, |c| contrast(c, WHITE) >= 4.5 && contrast(c, light_surface) >= 4.5);
    let dark = toward(p, WHITE, |c| contrast(c, BLACK) >= 4.5 && contrast(c, dark_surface) >= 4.5);
    let brand_text = if contrast(p, WHITE) < 3.0 { BLACK } else { WHITE };
    Palette {
        brand: p.hex(),
        brand_text: brand_text.hex(),
        accent: accent.hex(),
        accent_hover: accent.mix(BLACK, 0.12).hex(),
        accent_text: "#ffffff".into(),
        accent_soft: step(p, 160).hex(),
        accent_soft_hover: step(p, 150).hex(),
        accent_soft_text: step(p, 20).hex(),
        dark_accent: dark.hex(),
        dark_accent_hover: dark.mix(WHITE, 0.15).hex(),
        dark_accent_text: "#000000".into(),
        dark_accent_soft: step(p, 20).hex(),
        dark_accent_soft_hover: step(p, 30).hex(),
        dark_accent_soft_text: step(p, 150).hex(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The web's defaults (web/src/styles.css, light and dark), which
    /// internal/theming's own test pins for the same primary.
    #[test]
    fn default_primary_gives_the_webs_tokens() {
        let p = palette_of(DEFAULT_PRIMARY);
        assert_eq!(
            [&p.accent, &p.accent_hover, &p.accent_soft, &p.accent_soft_hover, &p.accent_soft_text],
            ["#006da9", "#006095", "#e6f3fa", "#d1e9f5", "#002a40"]
        );
        assert_eq!(
            [
                &p.dark_accent,
                &p.dark_accent_hover,
                &p.dark_accent_soft,
                &p.dark_accent_soft_hover,
                &p.dark_accent_soft_text
            ],
            ["#2e99d3", "#4da8da", "#002a40", "#003754", "#d1e9f5"]
        );
        assert_eq!((p.brand.as_str(), p.brand_text.as_str()), ("#0082c9", "#ffffff"));
    }

    #[test]
    fn a_pale_primary_still_gives_readable_accents() {
        let p = palette_of("#ffe066");
        let accent = Rgb::parse(&p.accent).unwrap();
        assert!(contrast(accent, WHITE) >= 4.5);
        assert_eq!(p.brand_text, "#000000");
        assert_eq!(palette_of("not a colour"), palette_of(DEFAULT_PRIMARY));
    }
}
