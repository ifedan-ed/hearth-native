// The Trash place: what was deleted, as Hearth lists it (newest first),
// each with the folder it was in and when it went. Restore puts one back
// where it was; Delete forever is asked once; Empty Trash, in the bar's
// "⋯" menu while there is something in it, is asked once too. From a row's menu
// (touch and hold), its swipes, or its button at the row's end.

import HearthCore
import HearthKit
import SwiftUI

struct TrashList: View {
    let trash: TrashModel
    @Environment(\.colours) private var colours
    /// The item Delete forever asks about.
    @State private var deleting: TrashEntry?
    @State private var emptying = false

    var body: some View {
        List {
            ForEach(trash.items, id: \.id) { item in row(item) }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Color(colours.page))
        .accessibilityIdentifier("trash.list")
        .overlay {
            if trash.isEmpty {
                ContentUnavailableView {
                    Label { Text(PlaceView.emptyWords(.trash)) } icon: { HearthIcon(name: Place.trash.icon, size: 48) }
                }
            } else if !trash.known && trash.status == .refreshing {
                ProgressView()
            }
        }
        .navigationTitle(Place.trash.title)
        .toolbar {
            // In the "⋯" menu where the other places have Sort: a trash
            // icon here stood opposite the places menu's own (the open
            // place's icon), two bins on one bar.
            if !trash.items.isEmpty {
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Button(role: .destructive) { emptying = true } label: {
                            Label { Text("Empty Trash") } icon: { Image("ic_delete") }
                        }
                        .accessibilityIdentifier("trash.empty")
                    } label: {
                        Label { Text("More") } icon: { Image("ic_more_horizontal") }
                    }
                    .accessibilityIdentifier("trash.more")
                }
            }
            if trash.status == .offline {
                ToolbarItem(placement: FolderView.offlinePlacement) {
                    Label("Offline", systemImage: "wifi.slash")
                        .labelStyle(.titleAndIcon)
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                        .accessibilityIdentifier("files.offline")
                }
            }
        }
        .confirmationDialog("Empty the Trash?", isPresented: $emptying, titleVisibility: .visible) {
            Button("Empty Trash", role: .destructive) { Task { await trash.empty() } }
                .accessibilityIdentifier("trash.empty.confirm")
        }
        .confirmationDialog(deleting.map { "Delete \($0.name) forever?" } ?? "", isPresented: Binding(
            get: { deleting != nil }, set: { if !$0 { deleting = nil } }
        ), titleVisibility: .visible, presenting: deleting) { item in
            Button("Delete forever", role: .destructive) { Task { await trash.deleteForever(item) } }
                .accessibilityIdentifier("trash.delete.confirm")
        }
        .refreshable { await trash.refresh() }
        .task { await trash.refresh() }
    }

    private func row(_ item: TrashEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: item.isDir ? "folder.fill" : "doc")
                .font(.title3)
                .foregroundStyle(Color(item.isDir ? colours.folder : colours.muted))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).foregroundStyle(Color(colours.text)).lineLimit(2)
                Text("From \(TrashModel.folderName(of: item)) · \(Self.when(item))")
                    .font(.footnote)
                    .foregroundStyle(Color(colours.muted))
                    .lineLimit(2)
            }
            // The row's name for tools is on its words, not on the whole
            // row: set there it replaced the menu's own beside it.
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("trash.row.\(item.name)")
            Spacer(minLength: 8)
            Menu { actions(item) } label: {
                Image(systemName: "ellipsis")
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("More")
            .accessibilityIdentifier("trash.menu.\(item.name)")
        }
        .padding(.leading)
        .listRowInsets(EdgeInsets())
        .listRowBackground(Color.clear)
        .contextMenu { actions(item) }
        .swipeActions(edge: .leading) {
            Button("Restore", systemImage: "arrow.uturn.backward") { Task { await trash.restore(item) } }
                .tint(Color(colours.accent))
        }
        .swipeActions(edge: .trailing) {
            Button("Delete forever", systemImage: "trash", role: .destructive) { deleting = item }
        }
    }

    @ViewBuilder
    private func actions(_ item: TrashEntry) -> some View {
        Button("Restore", systemImage: "arrow.uturn.backward") { Task { await trash.restore(item) } }
            .accessibilityIdentifier("trash.restore")
        Button("Delete forever", systemImage: "trash", role: .destructive) { deleting = item }
            .accessibilityIdentifier("trash.delete")
    }

    /// When it was deleted, as the system writes a day and a time.
    private static func when(_ item: TrashEntry) -> String {
        Date(timeIntervalSince1970: TimeInterval(item.deletedMs) / 1000).formatted(date: .abbreviated, time: .shortened)
    }
}
