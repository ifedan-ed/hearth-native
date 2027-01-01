//! The sign-in page's QR code, drawn from hearth-core-desktop's modules
//! (`qr::encode`): each module a whole number of device pixels, dark on
//! white in both looks, with the four-module quiet zone, so a phone reads
//! it at a glance and it is sharp at any scale.

use adw::prelude::*;
use hearth_core_desktop::qr::Qr;

/// The QR code's side, in the window's units.
const SIDE: i32 = 216;

/// A drawing area that shows a QR code.
pub(crate) fn widget() -> gtk::DrawingArea {
    gtk::DrawingArea::builder()
        .content_width(SIDE)
        .content_height(SIDE)
        .halign(gtk::Align::Center)
        .css_classes(["qr"])
        .build()
}

/// Shows `qr` in `area` (nothing for `None`).
pub(crate) fn show(area: &gtk::DrawingArea, qr: Option<Qr>) {
    area.set_draw_func(move |area, cr, width, height| {
        let Some(qr) = &qr else { return };
        let scale = area.scale_factor().max(1);
        let (cells, px) = layout(qr.size as i32, width.min(height) * scale);
        if px == 0 {
            return;
        }
        // Draw in device pixels, so every module edge falls on one.
        cr.scale(1.0 / scale as f64, 1.0 / scale as f64);
        let offset_x = ((width * scale - cells * px) / 2) as f64;
        let offset_y = ((height * scale - cells * px) / 2) as f64;
        cr.set_source_rgb(0.0, 0.0, 0.0);
        let n = qr.size as usize;
        for (i, dark) in qr.dark.iter().enumerate() {
            if *dark {
                let (x, y) = ((i % n) as i32 + 4, (i / n) as i32 + 4);
                cr.rectangle(offset_x + (x * px) as f64, offset_y + (y * px) as f64, px as f64, px as f64);
            }
        }
        let _ = cr.fill();
    });
    area.queue_draw();
}

/// The modules on a side with the quiet zone, and the whole device pixels
/// each module takes in `side` pixels.
pub(crate) fn layout(size: i32, side: i32) -> (i32, i32) {
    let cells = size + 8;
    (cells, side / cells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_are_whole_pixels_and_fit_with_the_quiet_zone() {
        let qr = hearth_core_desktop::qr::encode("https://hearth.example/connect?grant=g_standin0001").unwrap();
        let (cells, px) = layout(qr.size as i32, SIDE);
        assert!(px >= 4, "{px} px a module is too small to scan off a screen");
        assert!(cells * px <= SIDE);
        // On a doubled screen each module takes twice the pixels.
        assert!(layout(qr.size as i32, SIDE * 2).1 >= px * 2);
    }
}
