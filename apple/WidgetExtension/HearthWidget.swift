// Hearth's widget on the Home Screen. Small: Scan, Upload and Quick note.
// Medium: the newest files, each opening in Hearth. It draws what the app
// left in the App Group's container (HearthGlance) and asks nobody: the
// app has it drawn again when its files change.

import AppIntents
import HearthDesign
import HearthGlance
import SwiftUI
import WidgetKit

@main
struct HearthWidgets: WidgetBundle {
    var body: some Widget {
        ActionsWidget()
        RecentWidget()
    }
}

/// One drawing of a widget: what the app left, nil with nobody signed in.
struct GlanceEntry: TimelineEntry {
    let date: Date
    let glance: Glance?
}

/// Reads what the app left.
struct GlanceProvider: TimelineProvider {
    /// Drawn before anything is read, blurred by the system.
    func placeholder(in context: Context) -> GlanceEntry { GlanceEntry(date: .now, glance: Self.sample) }

    func getSnapshot(in context: Context, completion: @escaping (GlanceEntry) -> Void) {
        // The gallery's picture, before the app has left anything.
        let kept = Self.kept()
        completion(GlanceEntry(date: .now, glance: context.isPreview && kept?.files.isEmpty != false ? Self.sample : kept))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<GlanceEntry>) -> Void) {
        completion(Timeline(entries: [GlanceEntry(date: .now, glance: Self.kept())], policy: .never))
    }

    private static func kept() -> Glance? {
        guard let group = Bundle.main.object(forInfoDictionaryKey: "HearthAppGroup") as? String,
              let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return nil }
        return Glance.read(in: container)
    }

    private static let sample = Glance(files: [
        .init(path: "/Report.pdf", name: "Report.pdf", folder: "Files", kind: .pdf),
        .init(path: "/Budget.xlsx", name: "Budget.xlsx", folder: "Files", kind: .sheet),
        .init(path: "/Holiday.jpg", name: "Holiday.jpg", folder: "Photos", kind: .image),
        .init(path: "/Letter.docx", name: "Letter.docx", folder: "Documents", kind: .document),
    ])
}

/// Small: the three quick actions.
struct ActionsWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "com.danvics.hearth.widget.actions", provider: GlanceProvider()) { _ in
            ActionsView().containerBackground(for: .widget) { Themed.surface.colour }
        }
        .configurationDisplayName("Quick actions")
        .description("Scan, upload or write a quick note.")
        .supportedFamilies([.systemSmall])
    }
}

/// Medium: the newest files.
struct RecentWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "com.danvics.hearth.widget.recent", provider: GlanceProvider()) { entry in
            RecentView(glance: entry.glance).containerBackground(for: .widget) { Themed.surface.colour }
        }
        .configurationDisplayName("Recent files")
        .description("Your newest files in Hearth.")
        .supportedFamilies([.systemMedium])
    }
}

/// Hearth's colours by theme, from its design tokens.
private struct Themed {
    let light: UInt32
    let dark: UInt32

    static let surface = Themed(light: Tokens.Light.surface, dark: Tokens.Dark.surface)
    static let soft = Themed(light: Tokens.Light.surface2, dark: Tokens.Dark.surface2)
    static let text = Themed(light: Tokens.Light.text, dark: Tokens.Dark.text)
    static let muted = Themed(light: Tokens.Light.muted, dark: Tokens.Dark.muted)
    /// Hearth's first accent (a person's own choice stays in the app).
    static let accent = Themed(light: 0x0f6cbd, dark: 0x479ef5)

    var colour: Color {
        Color(uiColor: UIColor { [light, dark] traits in
            let v = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(red: CGFloat((v >> 16) & 0xff) / 255, green: CGFloat((v >> 8) & 0xff) / 255, blue: CGFloat(v & 0xff) / 255, alpha: 1)
        })
    }
}

/// The three actions, one under the other, each the widget's width.
private struct ActionsView: View {
    var body: some View {
        VStack(spacing: 8) {
            action("Scan", "ic_scan", ScanDocumentIntent())
            action("Upload", "ic_upload", UploadFileIntent())
            action("Quick note", "ic_quick_note", QuickNoteIntent())
        }
    }

    private func action(_ name: String, _ icon: String, _ intent: some AppIntent) -> some View {
        Button(intent: intent) {
            HStack(spacing: 8) {
                HearthIcon(name: icon, size: 20).foregroundStyle(Themed.accent.colour)
                Text(name)
                    .font(.subheadline.weight(.medium))
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                    .foregroundStyle(Themed.text.colour)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Themed.soft.colour, in: RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
    }
}

/// The newest files, as many as there is room for at the text size.
private struct RecentView: View {
    let glance: Glance?

    var body: some View {
        if let files = glance?.files, !files.isEmpty {
            ViewThatFits(in: .vertical) {
                ForEach((1...Glance.most).reversed(), id: \.self) { n in list(Array(files.prefix(n))) }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            // The names are hidden while the phone is locked, where the
            // person has that set.
            .privacySensitive()
        } else {
            VStack(spacing: 6) {
                HearthIcon(name: "ic_file", size: 28)
                Text(glance == nil ? "Open Hearth" : "No recent files").font(.subheadline)
            }
            .foregroundStyle(Themed.muted.colour)
        }
    }

    private func list(_ files: [Glance.File]) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            Text("Recent").font(.headline).foregroundStyle(Themed.text.colour)
            ForEach(files) { file in
                if let link = file.link { Link(destination: link) { row(file) } }
            }
        }
    }

    private func row(_ file: Glance.File) -> some View {
        HStack(spacing: 8) {
            HearthIcon(name: file.kind.icon, size: 20)
                .foregroundStyle(file.kind.colour.map { Themed(light: $0.light, dark: $0.dark).colour } ?? Themed.muted.colour)
            Text(file.name).font(.subheadline).lineLimit(1).truncationMode(.middle).foregroundStyle(Themed.text.colour)
            Spacer(minLength: 4)
            Text(file.folder).font(.caption).lineLimit(1).foregroundStyle(Themed.muted.colour)
        }
        .contentShape(Rectangle())
    }
}
