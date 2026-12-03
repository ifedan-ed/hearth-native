// The Files list in the person's sort (folders first, by name, until
// they pick another), each row with its size and date; rows from the
// cache at once, then Hearth's answer. Rows swipe: towards the end, Make
// available offline; towards the start, the star.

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
    /// New and the sort menu in this view's own bar. Off inside Files'
    /// stack, whose FilesToolbar puts them in one order with Transfers and
    /// the account (two views adding items to one bar drew them in the
    /// order the views were made: Transfers, the avatar, New, Sort).
    var ownToolbar = true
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
            if ownToolbar {
                // "⋯" then "+", as Files' own bar (FilesToolbar).
                ToolbarItem(placement: .primaryAction) { SortMenu(files: files, place: .myFiles) }
                ToolbarItem(placement: .primaryAction) {
                    NewMenu(dir: folder.path, files: files, presenter: presenter, mayCreate: folder.path == "/" || files.mayCreate(in: folder.path))
                }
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
    /// Draw the folder's chevron (the Mac's rows; on iPhone and iPad the
    /// row's menu button stands at the end instead, as one mark, not two).
    var chevron = true
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    /// The picture's width: the phone's 36 pt, the Mac's 24 (Finder's
    /// rows are compact; a phone's size there read as a phone app).
    @ScaledMetric(relativeTo: .title3) private var iconWidth: CGFloat = FileRow.pictureWidth
    @Environment(\.displayScale) private var displayScale

    /// Swipes on the row (the lazy stack's own; a List draws its own).
    var swipes = true

    var body: some View {
        if let entry {
            rowWithMenu(entry)
                .modifier(SwipeActions(entry: entry, files: files, on: swipes && !entry.path.isEmpty))
        } else {
            Text(verbatim: "—").foregroundStyle(Color(colours.muted)).redacted(reason: .placeholder)
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .padding(.horizontal)
        }
    }

    /// The row, its menu beside it (iOS) and on a long press or right click.
    private func rowWithMenu(_ entry: FileEntry) -> some View {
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
                // The marks, read out with the row (a button's label folds
                // its images into the button, so they carry no element of
                // their own).
                .accessibilityValue(Self.marks(entry))
                #if os(iOS)
                // The same items as a menu beside the row, a tap away (the
                // Mac has the right click, its own way, and no extra control
                // per row: a folder of 10,000 draws its first rows faster).
                Menu { ItemMenu(entry: entry, files: files, presenter: presenter, app: app) } label: {
                    // A plain image, not HearthIcon: the menu's label must stay
                    // in the accessibility tree (HearthIcon hides itself).
                    // The horizontal ellipsis, the platform's "more"
                    // (the vertical one is Android's).
                    Image("ic_more_horizontal").renderingMode(.template).resizable().frame(width: 22, height: 22)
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
            // The separator under the whole row, the menu button too
            // (under the tappable part alone it stopped short of the edge).
            .overlay(alignment: .bottom) {
                Rectangle()
                    .fill(Color(colours.border))
                    .frame(height: 1 / displayScale)
                    .padding(.leading, typeSize.isAccessibilitySize ? 16 : 16 + iconWidth + 12)
            }
            // A long press lifts the item's picture above its menu, as
            // Files and Photos do.
            .contextMenu {
                ItemMenu(entry: entry, files: files, presenter: presenter, app: app)
            } preview: {
                ItemPreview(entry: entry, files: files)
            }
    }

    /// The picture's width at the default text size.
    static var pictureWidth: CGFloat {
        #if os(macOS)
        24
        #else
        36
        #endif
    }

    /// A row's height at the default text size (Finder's compact rows on
    /// the Mac; the phone's two-line rows elsewhere).
    static var rowHeight: CGFloat {
        #if os(macOS)
        36
        #else
        64
        #endif
    }

    /// A row as a plain list draws it: content, a chevron on folders, a
    /// separator inset to the text.
    private func row(_ entry: FileEntry, chevron: Bool) -> some View {
        HStack(spacing: 8) {
            content(entry)
            if chevron && Self.chevrons {
                Image(systemName: "chevron.forward")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(Color(colours.muted))
            }
        }
        .padding(.horizontal)
        .padding(.vertical, Self.rowHeight > 40 ? 10 : 4)
        .frame(minHeight: Self.rowHeight)
        .contentShape(Rectangle())
    }

    /// Folders' chevrons: the Mac only, where a row has no menu button.
    static var chevrons: Bool {
        #if os(macOS)
        true
        #else
        false
        #endif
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
                case .fetching:
                    // On its way: a ring filling with the download, empty
                    // while it waits (a network, or Wi-Fi).
                    ProgressView(value: files.fetched(entry) ?? 0)
                        .progressViewStyle(.circular)
                        .controlSize(.mini)
                        .tint(Color(colours.accent))
                        .accessibilityLabel("Downloading")
                case .opened, .no: EmptyView()
                }
            }
        }
    }

    /// The row's marks in words: favourite, shared, kept offline or on its
    /// way.
    static func marks(_ entry: FileEntry) -> String {
        var out: [String] = []
        if entry.favourite { out.append("Favourite") }
        if !entry.shared.isEmpty { out.append("Shared") }
        switch entry.onDevice {
        case .kept: out.append("Offline")
        case .fetching: out.append("Downloading")
        case .opened, .no: break
        }
        return out.joined(separator: ", ")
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

/// A row's swipes in the lazy stack, as Mail's and Files' rows swipe:
/// dragged towards the end, Make available offline (or Remove download);
/// towards the start, Add to favourites (or Remove). Past 96 points the
/// action runs and the row springs back; the colour and symbol behind say
/// which. iPhone and iPad only (the Mac has the row's menu).
///
/// The drag is UIKit's pan (HorizontalPan), not a SwiftUI DragGesture: a
/// pan that starts sideways is recognised and cancels the row's own tap
/// (a DragGesture beside the row's button let the button open the file at
/// the end of a swipe), and one that starts upwards or downwards never
/// begins, so the scroll view keeps it.
struct SwipeActions: ViewModifier {
    let entry: FileEntry
    let files: FilesModel
    let on: Bool
    @Environment(\.colours) private var colours
    @State private var offset: CGFloat = 0
    /// The swipe is past its threshold: a tick as it crosses either way,
    /// so the hand knows the action will run (Mail's rows do the same).
    @State private var armed = false
    /// Bumped when a swipe's action runs: the success haptic.
    @State private var ran = 0
    private static let threshold: CGFloat = 96

    func body(content: Content) -> some View {
        #if os(iOS)
        if on {
            content
                .background(Color(colours.page))
                .offset(x: offset)
                .background(alignment: offset > 0 ? .leading : .trailing) { behind }
                .gesture(HorizontalPan(changed: { x in
                    offset = x
                    let past = abs(x) > Self.threshold
                    if past != armed { armed = past }
                }, ended: swiped))
                .sensoryFeedback(.selection, trigger: armed)
                .sensoryFeedback(.success, trigger: ran)
                .accessibilityAction(named: kept ? "Remove download" : "Make available offline") { keep() }
                .accessibilityAction(named: entry.favourite ? "Remove from favourites" : "Add to favourites") { star() }
        } else {
            content
        }
        #else
        content
        #endif
    }

    private var kept: Bool { entry.onDevice == .kept || entry.onDevice == .fetching }

    /// The colour and symbol the row uncovers.
    @ViewBuilder private var behind: some View {
        if offset > 0 {
            Color(colours.accent).overlay(alignment: .leading) {
                Image(kept ? "ic_remove_download" : "ic_make_offline").renderingMode(.template)
                    .foregroundStyle(.white).padding(.leading, 24)
            }
        } else if offset < 0 {
            Color(colours.favourite).overlay(alignment: .trailing) {
                Image(entry.favourite ? "ic_star_off" : "ic_star").renderingMode(.template)
                    .foregroundStyle(.white).padding(.trailing, 24)
            }
        }
    }

    /// The pan ended `x` points sideways: past the threshold, the action.
    private func swiped(_ x: CGFloat) {
        if x > Self.threshold { keep(); ran += 1 } else if x < -Self.threshold { star(); ran += 1 }
        armed = false
        withAnimation(.snappy) { offset = 0 }
    }

    private func keep() {
        Task { await files.keepOffline(entry, !kept) }
    }

    private func star() {
        Task { await files.setFavourite(entry, !entry.favourite) }
    }
}

#if os(iOS)
/// A pan that begins only when it starts sideways (its velocity mostly
/// horizontal), for a row's swipes: UIKit then cancels the touches of the
/// views under it (the row's button), and a vertical pan is left to the
/// scroll view. `changed` hears the sideways distance as it moves, `ended`
/// the last one (also when the system cancels the pan).
struct HorizontalPan: UIGestureRecognizerRepresentable {
    let changed: (CGFloat) -> Void
    let ended: (CGFloat) -> Void

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.delegate = context.coordinator
        return pan
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Starts { Starts() }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let x = pan.translation(in: pan.view).x
        switch pan.state {
        case .changed: changed(x)
        case .ended, .cancelled, .failed: ended(x)
        default: break
        }
    }

    /// Lets the pan begin only sideways.
    @MainActor
    final class Starts: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return false }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y) * 1.5
        }
    }
}
#endif

/// The sort menu (the toolbar's): Name, Date modified, Size, Kind, the
/// direction, and Folders first; the place's own sort (Recent keeps its
/// own), kept by the core on the device.
struct SortMenu: View {
    let files: FilesModel
    let place: Place

    var body: some View {
        let sort = files.sort(for: place)
        Menu {
            Picker("Sort by", selection: Binding(get: { sort.key }, set: { set(key: $0) })) {
                ForEach(Self.keys, id: \.0) { pair in Text(pair.1).tag(pair.0) }
            }
            Picker("Order", selection: Binding(get: { sort.descending }, set: { set(descending: $0) })) {
                Text("Ascending").tag(false)
                Text("Descending").tag(true)
            }
            Toggle("Folders first", isOn: Binding(get: { sort.foldersFirst }, set: { set(foldersFirst: $0) }))
                .accessibilityIdentifier("sort.folders")
        } label: {
            // The bar's one "more" (Files' own "⋯" holds its view options).
            Label { Text("Sort") } icon: { Image("ic_more_horizontal") }
        }
        .accessibilityIdentifier("sort.menu")
    }

    /// The keys, with the web's words (and Kind).
    static var keys: [(SortKey, String)] { [(.name, "Name"), (.modified, "Date modified"), (.size, "Size"), (.kind, "Kind")] }

    private func set(key: SortKey? = nil, descending: Bool? = nil, foldersFirst: Bool? = nil) {
        var s = files.sort(for: place)
        if let key { s.key = key }
        if let descending { s.descending = descending }
        if let foldersFirst { s.foldersFirst = foldersFirst }
        files.setSort(s, for: place)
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
                    // A hairline round it: a white page's picture otherwise
                    // melts into the white list (Files draws the same).
                    .overlay {
                        RoundedRectangle(cornerRadius: 8, style: .continuous)
                            .strokeBorder(Color(colours.border), lineWidth: 1 / scale)
                    }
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

/// The picture a long press lifts above an item's menu: the file's
/// thumbnail at a size worth looking at (from the core's cache, as the
/// row's), or its kind's icon with its name for a folder or a file
/// without a preview.
struct ItemPreview: View {
    let entry: FileEntry
    let files: FilesModel
    @Environment(\.displayScale) private var scale
    @Environment(\.colours) private var colours
    @State private var image: Image?
    /// The preview's side: Files' previews are about this size on a phone.
    private static let side: CGFloat = 280

    var body: some View {
        Group {
            if let image {
                image.resizable().scaledToFit()
                    .frame(maxWidth: Self.side, maxHeight: Self.side)
            } else {
                VStack(spacing: 12) {
                    HearthIcon(name: FileKind.icon(entry), size: 64)
                        .foregroundStyle(FileKind.colour(entry, colours) ?? Color(colours.muted))
                    Text(entry.name)
                        .font(.headline)
                        .foregroundStyle(Color(colours.text))
                        .lineLimit(2)
                        .truncationMode(.middle)
                        .multilineTextAlignment(.center)
                }
                .padding(24)
                .frame(width: 220)
            }
        }
        .background(Color(colours.page))
        .task(id: "\(entry.id)-\(entry.etag)") {
            guard entry.hasPreview, !entry.isDir else { return }
            let px = UInt32((Self.side * scale).rounded(.up))
            guard let path = try? await files.thumbnail(entry, px: px) else { return }
            image = Thumbnail.load(path)
        }
    }
}
