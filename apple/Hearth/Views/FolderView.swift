// The Files list: folders first, then by name, each with its size and
// date; rows from the cache at once, then Hearth's answer.

import HearthCore
import HearthKit
import SwiftUI

/// The rows are a lazy stack in a scroll view, not a List: SwiftUI's
/// List built every row of a folder before drawing its first (measured on
/// iOS 26 and macOS 26: all 100 pages of /Big's 10,000 entries read,
/// 1.3 to 2.4 s to the first row); the lazy stack builds the rows on
/// screen only.
struct FolderView: View {
    let folder: FolderModel
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    /// One for the app: its format styles are made once.
    private static let formats = Formats()
    private var formats: Formats { Self.formats }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(0..<folder.count, id: \.self) { index in
                    FileRow(entry: folder.entry(at: index), formats: formats)
                        .onAppear { folder.rowAppeared(at: index) }
                }
            }
        }
        .background(Color(colours.surface))
        .accessibilityIdentifier("files.list")
        .overlay {
            if folder.isEmpty {
                ContentUnavailableView("No files", systemImage: "folder")
            } else if !folder.listed && folder.status == .refreshing {
                ProgressView()
            }
        }
        .safeAreaInset(edge: .bottom) {
            if case .failed(let message) = folder.status {
                Text(message)
                    .font(.footnote)
                    .foregroundStyle(Color(colours.danger))
                    .padding(8)
            }
        }
        .navigationTitle(folder.name ?? "Files")
        .toolbar {
            if folder.status == .offline {
                ToolbarItem(placement: Self.offlinePlacement) {
                    Label("Offline", systemImage: "wifi.slash")
                        .labelStyle(.titleAndIcon)
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                        .accessibilityIdentifier("files.offline")
                }
            }
        }
        .onAppear {
            folder.viewAppeared()
            app.budgets.step("folder")
        }
        .refreshable { await folder.refresh() }
        .task { await folder.refresh() }
    }
}

/// A row's pressed state: the tokens' third surface behind it.
struct RowStyle: ButtonStyle {
    @Environment(\.colours) private var colours

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(configuration.isPressed ? Color(colours.surface3) : Color.clear)
    }
}

extension FolderView {
    /// Where "Offline" shows: the top bar on iOS (the bottom one is under
    /// the tab bar), the toolbar's middle on the Mac.
    static var offlinePlacement: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .status
        #endif
    }
}

struct FileRow: View {
    let entry: FileEntry?
    let formats: Formats
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .title3) private var iconWidth: CGFloat = 28
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        if let entry {
            if entry.isDir {
                NavigationLink(value: entry.path) { row(entry, chevron: true) }
                    .buttonStyle(RowStyle())
                    .accessibilityIdentifier("file.\(entry.name)")
            } else {
                row(entry, chevron: false)
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("file.\(entry.name)")
            }
        } else {
            Text(verbatim: "—").foregroundStyle(Color(colours.muted)).redacted(reason: .placeholder)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .padding(.horizontal)
        }
    }

    /// A row as a plain list draws it: content, a chevron on folders, a
    /// separator inset to the text.
    private func row(_ entry: FileEntry, chevron: Bool) -> some View {
        HStack(spacing: 8) {
            content(entry)
            if chevron {
                Image(systemName: "chevron.forward")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(Color(colours.muted))
            }
        }
        .padding(.horizontal)
        .padding(.vertical, 8)
        .contentShape(Rectangle())
        .overlay(alignment: .bottom) {
            Rectangle()
                .fill(Color(colours.border))
                .frame(height: 1 / displayScale)
                .padding(.leading, typeSize.isAccessibilitySize ? 16 : 16 + iconWidth + 12)
        }
    }

    /// The icon beside the name; at the accessibility sizes, above it, so
    /// the name keeps the row's width (as the Files app does).
    private func content(_ entry: FileEntry) -> some View {
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
            : AnyLayout(HStackLayout(spacing: 12))
        return layout {
            Image(systemName: Self.symbol(entry))
                .font(.title3)
                .foregroundStyle(entry.isDir ? AnyShapeStyle(.tint) : AnyShapeStyle(Color(colours.muted)))
                .frame(width: iconWidth, alignment: .leading)
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name)
                        .foregroundStyle(Color(colours.text))
                        .lineLimit(2)
                    Text("\(formats.size(entry.size)) · \(formats.date(ms: entry.mtimeMs))")
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                }
                Spacer(minLength: 0)
                if entry.favourite {
                    Image(systemName: "star.fill")
                        .font(.footnote)
                        .foregroundStyle(Color(colours.favourite))
                        .accessibilityLabel("Favourite")
                }
            }
        }
    }

    /// The type's symbol, by its MIME type.
    static func symbol(_ entry: FileEntry) -> String {
        if entry.isDir { return "folder.fill" }
        let mime = entry.mime
        if mime.hasPrefix("image/") { return "photo" }
        if mime.hasPrefix("video/") { return "film" }
        if mime.hasPrefix("audio/") { return "waveform" }
        if mime == "application/pdf" { return "doc.richtext" }
        if mime.hasPrefix("text/") { return "doc.text" }
        return "doc"
    }
}
