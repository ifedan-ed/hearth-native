// The Files list: folders first, then by name, each with its size and
// date; rows from the cache at once, then Hearth's answer.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// The rows are a lazy stack in a scroll view, not a List: SwiftUI's
/// List built every row of a folder before drawing its first (measured on
/// iOS 26 and macOS 26: all 100 pages of /Big's 10,000 entries read,
/// 1.3 to 2.4 s to the first row); the lazy stack builds the rows on
/// screen only.
struct FolderView: View {
    let folder: FolderModel
    let files: FilesModel
    /// Handed in, for the toolbar's New menu (see TransfersButton).
    let presenter: Presenter
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    /// One for the app: its format styles are made once.
    private static let formats = Formats()
    private var formats: Formats { Self.formats }

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(0..<folder.count, id: \.self) { index in
                    FileRow(entry: folder.entry(at: index), formats: formats, files: files, presenter: presenter, app: app)
                        .onAppear {
                            folder.rowAppeared(at: index)
                            // The kept Office page readies the editor for what shows.
                            if let e = folder.entry(at: index), e.isOffice { KeptOffice.current?.prepare(e.name) }
                        }
                }
            }
        }
        .background(Color(colours.page))
        .accessibilityIdentifier("files.list")
        .overlay {
            if folder.isEmpty {
                ContentUnavailableView { Label { Text("No files") } icon: { HearthIcon(name: "ic_app_files", size: 48) } }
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
            ToolbarItem(placement: .primaryAction) {
                NewMenu(dir: folder.path, files: files, presenter: presenter, mayCreate: folder.path == "/" || files.mayCreate(in: folder.path))
            }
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
    let files: FilesModel
    /// Handed in, not read from the environment: a folder pushed on the
    /// Mac's stack did not carry the stack's presenter (the app stopped).
    let presenter: Presenter
    let app: AppModel
    /// A second line instead of size and date (a share's who and role).
    var detail: String? = nil
    /// Draw the folder's chevron (a List on iOS draws its own).
    var chevron = true
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .title3) private var iconWidth: CGFloat = 36
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        if let entry {
            HStack(spacing: 0) {
                Group {
                    if entry.isDir {
                        NavigationLink(value: entry.path) { row(entry, chevron: chevron) }
                    } else {
                        Button { Task { await openEntry(entry, files: files, presenter: presenter, app: app) } } label: {
                            row(entry, chevron: false)
                        }
                    }
                }
                .buttonStyle(RowStyle())
                .accessibilityIdentifier("file.\(entry.name)")
                #if os(iOS)
                // The same items as a menu beside the row, a tap away (the
                // Mac has the right click, its own way, and no extra control
                // per row: a folder of 10,000 draws its first rows faster).
                Menu { ItemMenu(entry: entry, files: files, presenter: presenter, app: app) } label: {
                    // A plain image, not HearthIcon: the menu's label must stay
                    // in the accessibility tree (HearthIcon hides itself).
                    Image("ic_more").renderingMode(.template).resizable().frame(width: 22, height: 22)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(Rectangle())
                }
                .menuStyle(.button)
                .buttonStyle(.borderless)
                .menuIndicator(.hidden)
                .foregroundStyle(Color(colours.muted))
                .accessibilityLabel("More")
                .accessibilityIdentifier("file.\(entry.name).menu")
                .padding(.trailing, 8)
                #endif
            }
            .contextMenu { ItemMenu(entry: entry, files: files, presenter: presenter, app: app) }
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
        .padding(.vertical, 10)
        .frame(minHeight: 64)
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
            Thumbnail(entry: entry, files: files, width: iconWidth)
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name)
                        .foregroundStyle(Color(colours.text))
                        .lineLimit(2)
                        .truncationMode(.middle)
                    Text(detail ?? (entry.isDir ? formats.date(ms: entry.mtimeMs) : "\(formats.size(entry.size)) · \(formats.date(ms: entry.mtimeMs))"))
                        .font(.subheadline)
                        .foregroundStyle(Color(colours.muted))
                }
                Spacer(minLength: 0)
                if entry.favourite {
                    Image(systemName: "star.fill")
                        .font(.footnote)
                        .foregroundStyle(Color(colours.favourite))
                        .accessibilityLabel("Favourite")
                }
                if !entry.shared.isEmpty {
                    Image(systemName: entry.shared == "public" ? "link" : "person.2.fill")
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                        .accessibilityLabel("Shared")
                }
                switch entry.onDevice {
                case .kept:
                    Image(systemName: "arrow.down.circle.fill")
                        .font(.footnote)
                        .foregroundStyle(.tint)
                        .accessibilityLabel("Offline")
                case .opened, .no: EmptyView()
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

/// A file's thumbnail from the core (its own size on the device), or its
/// type's symbol.
struct Thumbnail: View {
    let entry: FileEntry
    let files: FilesModel
    let width: CGFloat
    @Environment(\.displayScale) private var scale
    @Environment(\.colours) private var colours
    @State private var image: Image?

    var body: some View {
        Group {
            if let image {
                image.resizable().scaledToFill()
                    .frame(width: width, height: width)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
            } else {
                // Fluent's icon for the kind, in the kind's colour (Design.swift).
                HearthIcon(name: FileKind.icon(entry), size: entry.isDir ? width : width * 0.85)
                    .foregroundStyle(FileKind.colour(entry, colours) ?? Color(colours.muted))
            }
        }
        .frame(width: width, alignment: .leading)
        // A lazy list reuses a row's view for another entry: the picture
        // is the entry's own (by id and etag), never the last one's.
        .task(id: "\(entry.id)-\(entry.etag)") {
            image = nil
            guard entry.hasPreview, !entry.isDir else { return }
            let px = UInt32((width * scale).rounded(.up))
            guard let path = try? await files.thumbnail(entry, px: px) else { return }
            image = Self.load(path)
        }
    }

    static func load(_ path: String) -> Image? {
        #if os(iOS)
        UIImage(contentsOfFile: path).map { Image(uiImage: $0) }
        #else
        NSImage(contentsOfFile: path).map { Image(nsImage: $0) }
        #endif
    }
}
