// Hearth's shared pieces on Apple (docs/design.md, "Components"): the
// avatar, the kinds' colours (the icons, the mark and the prominent buttons
// are SharedUI's, shared with Hearth Talk). Every
// screen builds from these and the colours, so a card or a row looks the
// same everywhere and the same as on Android.

import HearthCore
import HearthGlance
import HearthKit
import SwiftUI

/// The swipe action that deletes or removes a row: red, with a bin, as
/// Mail and Files show theirs, in every list. The app's accent tint
/// (RootView) reaches swipe buttons too, and a destructive one took it:
/// Delete and Remove showed blue. The red is set here, once.
enum Swipe {
    static func delete(_ title: String = "Delete", action: @escaping () -> Void) -> some View {
        Button(role: .destructive, action: action) {
            Label(title, systemImage: "trash")
        }
        .tint(.red)
    }
}

/// The person's initials in a round accent badge.
struct Avatar: View {
    let name: String
    var size: CGFloat = 32
    @Environment(\.colours) private var colours

    var body: some View {
        // Sized to the circle, not Dynamic Type: at the largest sizes the
        // two initials outgrew the circle. The button holding it is read
        // out by its own label.
        Text(Self.initials(name))
            .font(.system(size: size * 0.4, weight: .semibold))
            .lineLimit(1)
            .foregroundStyle(Color(colours.accentSoftText))
            .frame(width: size, height: size)
            .background(Color(colours.accentSoft), in: Circle())
            .accessibilityHidden(true)
    }

    /// Up to two initials of `name`; "?" for none.
    static func initials(_ name: String) -> String {
        let parts = name.split(whereSeparator: { " ._@".contains($0) }).prefix(2)
        let s = parts.compactMap(\.first).map { String($0).uppercased() }.joined()
        return s.isEmpty ? "?" : s
    }
}

/// An entry's icon and colour: a folder's, or its kind's (FileKindMark).
enum FileKind {
    static func icon(_ entry: FileEntry) -> String {
        entry.isDir ? "ic_folder" : FileKindMark(mime: entry.mime).icon
    }

    /// The kind's colour, or nil for the muted text colour.
    static func colour(_ entry: FileEntry, _ colours: HearthColours) -> Color? {
        if entry.isDir { return Color(colours.folder) }
        return FileKindMark(mime: entry.mime).colour.map { Color(ThemedRGB(light: RGB($0.light), dark: RGB($0.dark))) }
    }
}

/// A place's icon in Hearth's set, by Hearth's id (the outline one, or the
/// filled one for the open place): the reader's is Library's book.
enum AppIcon {
    static func name(_ id: String, on: Bool = false) -> String {
        let base = id == "reader" ? "ic_app_library" : "ic_app_\(id)"
        return on ? base + "_on" : base
    }
}
