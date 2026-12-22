// Hearth's shared pieces on Apple (docs/design.md, "Components"): the
// avatar, the kinds' colours (the icons, the mark and the prominent buttons
// are SharedUI's, shared with Hearth Talk). Every
// screen builds from these and the colours, so a card or a row looks the
// same everywhere and the same as on Android.

import HearthCore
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

/// A file's kind: its icon and colour (OneDrive's way: documents blue,
/// sheets green, slides orange, PDFs red, pictures and videos purple;
/// folders the folder blue; the rest muted). Android's FileKind is the
/// same table.
enum FileKind {
    static func icon(_ entry: FileEntry) -> String {
        if entry.isDir { return "ic_folder" }
        let m = entry.mime
        if m == "application/pdf" { return "ic_file_pdf" }
        if m.hasPrefix("image/") { return "ic_file_image" }
        if m.hasPrefix("video/") { return "ic_file_video" }
        if m.hasPrefix("audio/") { return "ic_file_music" }
        if m.contains("spreadsheet") || m.contains("excel") || m == "text/csv" { return "ic_file_sheet" }
        if m.contains("presentation") || m.contains("powerpoint") { return "ic_file_slides" }
        if m.contains("wordprocessing") || m.contains("msword") || m.contains("opendocument.text") { return "ic_file_document" }
        if m == "application/zip" || m.contains("compressed") || m.contains("tar") { return "ic_file_archive" }
        return "ic_file"
    }

    /// The kind's colour, or nil for the muted text colour.
    static func colour(_ entry: FileEntry, _ colours: HearthColours) -> Color? {
        switch icon(entry) {
        case "ic_folder": Color(colours.folder)
        case "ic_file_pdf": Color(ThemedRGB(light: RGB(0xc50f1f), dark: RGB(0xe37d80)))
        case "ic_file_document": Color(ThemedRGB(light: RGB(0x185abd), dark: RGB(0x6ca0f0)))
        case "ic_file_sheet": Color(ThemedRGB(light: RGB(0x107c41), dark: RGB(0x54b054)))
        case "ic_file_slides": Color(ThemedRGB(light: RGB(0xc43e1c), dark: RGB(0xf0906c)))
        case "ic_file_image", "ic_file_video": Color(ThemedRGB(light: RGB(0x8764b8), dark: RGB(0xb9a3dc)))
        default: nil
        }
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
