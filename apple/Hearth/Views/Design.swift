// Hearth's shared pieces on Apple (docs/design.md, "Components"): the
// icons (Fluent, from Assets.xcassets/Icons, design/icons.json), the round
// quick action, the soft card, the avatar, the kinds' colours. Every
// screen builds from these and the colours, so a card or a row looks the
// same everywhere and the same as on Android.

import HearthCore
import HearthKit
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

/// A round quick action (Home's Upload photos, New folder): a 64 pt soft
/// circle with the icon, its label under it; at the accessibility text
/// sizes a row (a 56 pt circle, the label beside it), so a column of them
/// fits the screen.
struct RoundAction: View {
    let icon: String
    let title: String
    let id: String
    let action: () -> Void
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let row = typeSize.isAccessibilitySize
        let layout = row ? AnyLayout(HStackLayout(spacing: 16)) : AnyLayout(VStackLayout(spacing: 8))
        Button(action: action) {
            layout {
                HearthIcon(name: icon, size: 26)
                    .foregroundStyle(Color(colours.text))
                    .frame(width: row ? 56 : 64, height: row ? 56 : 64)
                    .background(Color(colours.fill), in: Circle())
                Text(title)
                    .font(.subheadline)
                    .foregroundStyle(Color(colours.text))
                    .multilineTextAlignment(row ? .leading : .center)
                    .lineLimit(row ? 3 : 2)
                if row { Spacer(minLength: 0) }
            }
            .frame(maxWidth: .infinity, alignment: row ? .leading : .center)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(id)
    }
}

/// A soft card: the fill colour, 20 pt corners, no edge, no shadow.
struct SoftCard<Content: View>: View {
    @ViewBuilder let content: Content
    @Environment(\.colours) private var colours

    var body: some View {
        content
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 20, style: .continuous))
    }
}

/// The person's initials in a round accent badge.
struct Avatar: View {
    let name: String
    var size: CGFloat = 32
    @Environment(\.colours) private var colours

    var body: some View {
        Text(Self.initials(name))
            .font(size >= 48 ? .headline : .footnote.weight(.semibold))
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

/// The app's mark over sign-in and the Server screen: its icon, the name
/// under it, as Apple's own first screens show theirs. A list row of its
/// own on the grouped ground (no cell behind it).
struct AppMark: View {
    var body: some View {
        VStack(spacing: 12) {
            Image("Logo")
                .resizable()
                .frame(width: 80, height: 80)
                // The system's icon shape: a continuous rounded square.
                .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                .accessibilityHidden(true)
            Text("Hearth")
                .font(.largeTitle.weight(.bold))
                .accessibilityAddTraits(.isHeader)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 24)
        .listRowBackground(Color.clear)
        .listRowInsets(EdgeInsets())
    }
}

/// A form's main action as Apple's sign-in sheets draw it: a full-width
/// prominent button standing on the ground, not a blue word in a cell.
struct ProminentRow<Label: View>: View {
    /// The button's accessibility identifier (on the button itself, where
    /// the UI tests find it).
    let id: String
    let action: () -> Void
    @ViewBuilder let label: Label

    var body: some View {
        Button(action: action) {
            label
                .font(.body.weight(.semibold))
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .buttonBorderShape(.capsule)
        .keyboardShortcut(.defaultAction)
        .accessibilityIdentifier(id)
        .listRowBackground(Color.clear)
        .listRowInsets(EdgeInsets())
    }
}
