// A place of Files that is not a folder: Recent, Favourites, Shared with
// you (with Add to My files), Shared by you, Links, Offline. A short list,
// so the platform's List (with swipe actions) is used.

import HearthCore
import HearthKit
import SwiftUI

struct PlaceView: View {
    let model: PlaceModel
    let files: FilesModel
    let presenter: Presenter
    /// The sort menu in this view's own bar; off in Files' stack (its
    /// FilesToolbar orders the bar's items).
    var ownToolbar = true
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    private static let formats = Formats()

    var body: some View {
        List {
            ForEach(0..<model.count, id: \.self) { index in
                if let row = model.row(at: index) { rowView(row) }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Color(colours.page))
        .accessibilityIdentifier("place.list")
        .overlay {
            if model.isEmpty {
                ContentUnavailableView {
                    Label { Text(Self.emptyWords(model.place)) } icon: { HearthIcon(name: model.place.icon, size: 48) }
                }
            } else if !model.known && model.status == .refreshing {
                ProgressView()
            }
        }
        .navigationTitle(model.place.title)
        .toolbar {
            if ownToolbar {
                ToolbarItem(placement: .primaryAction) { SortMenu(files: files, place: model.place) }
            }
            if model.status == .offline {
                ToolbarItem(placement: FolderView.offlinePlacement) {
                    Label("Offline", systemImage: "wifi.slash")
                        .labelStyle(.titleAndIcon)
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                        .accessibilityIdentifier("files.offline")
                }
            }
        }
        .refreshable { await model.refresh() }
        .task { await model.refresh() }
    }

    @ViewBuilder
    private func rowView(_ row: PlaceRow) -> some View {
        if row.notPlaced {
            // Shared with one, not in one's files yet: Add to My files.
            // Nothing to open or act on yet: its name, who shares it, and
            // Add to My files.
            HStack(spacing: 12) {
                Image(systemName: FileRow.symbol(row.entry))
                    .font(.title3)
                    .foregroundStyle(Color(colours.muted))
                VStack(alignment: .leading, spacing: 2) {
                    Text(row.entry.name).foregroundStyle(Color(colours.text))
                    if let d = row.detail {
                        Text(d).font(.footnote).foregroundStyle(Color(colours.muted))
                    }
                }
                Spacer(minLength: 8)
                Button("Add to My files") { Task { await files.addToMyFiles(row) } }
                    .buttonStyle(.bordered)
                    .padding(.trailing)
                    .accessibilityIdentifier("place.add.\(row.entry.name)")
            }
            .padding(.leading)
            .padding(.vertical, 8)
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        } else {
            FileRow(entry: row.entry, formats: Self.formats, files: files, presenter: presenter, app: app, detail: row.detail,
                    chevron: Self.ownChevron, swipes: false, star: model.place != .favourites)
                .listRowInsets(EdgeInsets())
                .listRowSeparator(.hidden)
                .listRowBackground(Color.clear)
                #if os(iOS)
                // The row's menu button is its one trailing mark: no
                // chevron from the List beside it.
                .navigationLinkIndicatorVisibility(.hidden)
                #endif
                .modifier(ListSwipes(entry: row.entry, files: files, presenter: presenter))
        }
    }

    /// A List on iOS draws a folder's chevron itself; the Mac's does not.
    static var ownChevron: Bool {
        #if os(iOS)
        false
        #else
        true
        #endif
    }

    static func emptyWords(_ place: Place) -> String {
        switch place {
        case .recent: "No recent files"
        case .favourites: "No favourites"
        case .sharedWithMe: "Nothing shared with you"
        case .sharedByMe: "Nothing shared by you"
        case .links: "No links"
        case .offline: "Nothing kept offline"
        case .myFiles: "No files"
        }
    }
}

/// What the search field found: the device's names at once, Hearth's
/// below them when it answers.
struct SearchResults: View {
    let search: SearchModel
    let files: FilesModel
    let presenter: Presenter
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    private static let formats = Formats()

    var body: some View {
        List {
            if !search.here.isEmpty {
                Section("On this device") {
                    ForEach(search.here, id: \.path) { row($0) }
                }
            }
            Section("Hearth") {
                ForEach(search.hearth, id: \.path) { row($0) }
                switch search.status {
                case .refreshing: ProgressView().frame(maxWidth: .infinity)
                case .offline: Label("Offline", systemImage: "wifi.slash").foregroundStyle(Color(colours.muted))
                case .failed(let m): Text(m).foregroundStyle(Color(colours.danger))
                case .idle:
                    if search.hearth.isEmpty && search.here.isEmpty {
                        Text("No results").foregroundStyle(Color(colours.muted))
                    }
                }
            }
        }
        .listStyle(.plain)
        .accessibilityIdentifier("search.results")
    }

    /// A result, with the folder it is in as its second line.
    private func row(_ e: FileEntry) -> some View {
        FileRow(entry: e, formats: Self.formats, files: files, presenter: presenter, app: app, detail: e.parent,
                chevron: PlaceView.ownChevron, swipes: false)
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
            .modifier(ListSwipes(entry: e, files: files, presenter: presenter))
    }
}

/// A List row's swipes (the platform's own, in a List): the same as the
/// lazy stack's SwipeActions, Make available offline towards the end and
/// the star towards the start, with Delete beside the star.
struct ListSwipes: ViewModifier {
    let entry: FileEntry
    let files: FilesModel
    let presenter: Presenter
    @Environment(\.colours) private var colours

    func body(content: Content) -> some View {
        let kept = entry.onDevice == .kept || entry.onDevice == .fetching
        content
            .swipeActions(edge: .trailing) {
                Button(entry.favourite ? "Remove from favourites" : "Add to favourites", systemImage: entry.favourite ? "star.slash" : "star") {
                    Task { await files.setFavourite(entry, !entry.favourite) }
                }
                .tint(Color(colours.favourite))
                if entry.mayDelete {
                    Button("Delete", systemImage: "trash", role: .destructive) { presenter.deleting = entry }
                }
            }
            .swipeActions(edge: .leading) {
                Button(kept ? "Remove download" : "Make available offline", systemImage: kept ? "icloud.slash" : "arrow.down.circle") {
                    Task { await files.keepOffline(entry, !kept) }
                }
                .tint(Color(colours.accent))
            }
    }
}
