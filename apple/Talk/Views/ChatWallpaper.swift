// The chat's wallpaper (approved 2026-12-12, docs/design.md): a calm
// ground with four soft washes of colour and a scatter of small line
// doodles (Fluent icons) at low contrast, the same pattern in light and
// dark. Drawn once per size by a Canvas, behind the column.

import SwiftUI

struct ChatWallpaper: View {
    /// The doodles, in the order the tiles place them.
    private static let doodles = ["ic_doodle_home", "ic_doodle_heart", "ic_doodle_star", "ic_doodle_sunny", "ic_doodle_moon",
                                  "ic_doodle_cloud", "ic_doodle_book", "ic_doodle_leaf", "ic_doodle_fire", "ic_doodle_mail",
                                  "ic_doodle_music"]
    /// A tile's side: one doodle per tile, nudged inside it.
    private static let tile: CGFloat = 78

    var body: some View {
        ZStack {
            TalkTheme.ground
            GeometryReader { box in
                let w = box.size.width, h = box.size.height
                ZStack {
                    wash(TalkTheme.washes[0], at: CGPoint(x: w * 0.15, y: h * 0.1), size: box.size)
                    wash(TalkTheme.washes[1], at: CGPoint(x: w * 0.9, y: h * 0.3), size: box.size)
                    wash(TalkTheme.washes[2], at: CGPoint(x: w * 0.2, y: h * 0.8), size: box.size)
                    wash(TalkTheme.washes[3], at: CGPoint(x: w * 0.85, y: h * 0.95), size: box.size)
                }
            }
            Canvas { ctx, size in
                let images = Self.doodles.map { ctx.resolve(Image($0).renderingMode(.template)) }
                var n = 0
                var y: CGFloat = 0
                var row = 0
                while y < size.height {
                    var x: CGFloat = row % 2 == 0 ? 0 : Self.tile / 2
                    while x < size.width {
                        // A fixed scatter: the same doodle in the same place every time.
                        let jx = CGFloat((n * 37) % 23) - 11, jy = CGFloat((n * 53) % 19) - 9
                        var image = images[(n * 7) % images.count]
                        image.shading = .color(TalkTheme.doodle)
                        ctx.draw(image, in: CGRect(x: x + 20 + jx, y: y + 20 + jy, width: 24, height: 24))
                        x += Self.tile
                        n += 1
                    }
                    y += Self.tile
                    row += 1
                }
            }
        }
        .ignoresSafeArea()
        .accessibilityHidden(true)
    }

    private func wash(_ c: Color, at p: CGPoint, size: CGSize) -> some View {
        RadialGradient(colors: [c, c.opacity(0)], center: UnitPoint(x: p.x / max(size.width, 1), y: p.y / max(size.height, 1)),
                       startRadius: 0, endRadius: max(size.width, size.height) * 0.55)
    }
}
