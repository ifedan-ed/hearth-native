// The icon and the gutter both apps draw with (docs/design.md): Fluent
// System Icons from each app's own Assets.xcassets/Icons (design/icons.json,
// written by tools/icons/generate.py).

import SwiftUI

/// The 16 pt gutter between a screen's edge and its content.
let gutter: CGFloat = 16

/// One of Hearth's icons (Fluent System Icons, drawn as a template so it
/// takes the foreground style), by its name in design/icons.json.
struct HearthIcon: View {
    let name: String
    var size: CGFloat = 24

    var body: some View {
        Image(name)
            .renderingMode(.template)
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}
