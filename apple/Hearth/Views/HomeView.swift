// Home, where the app opens (docs/design.md, "Home"), as Files and Notes
// open: the large title with search in the bar, New ("+", into one's top
// folder; making things is New's, no row of round buttons on the page)
// and the account in the toolbar (HomeToolbar, Shells.swift), a one-time tip pointing to
// Hearth in the Files app (iPhone and iPad), then plain lists of the
// recent files and the favourites (when there are any) under their
// headings, both in Hearth's order. Drawn from the
// device's cache first; Hearth's answer follows behind.

import HearthCore
import HearthKit
import SwiftUI
#if os(iOS)
import UIKit
#endif

struct HomeView: View {
    let account: Account
    let files: FilesModel
    let presenter: Presenter
    /// Files' Recent, from "See all".
    let seeAll: () -> Void
    /// Files' Favourites, from the favourites' "See all".
    let seeFavourites: () -> Void
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    /// The Files app's tip was shown once (marked as it shows: the next
    /// start has a plain Home).
    @AppStorage("home.filesAppSeen") private var filesAppSeen = false
    /// The tip shows on this Home until closed (read once, at the start).
    @State private var filesAppTip = false
    @State private var query = ""
    private static let formats = Formats()
    /// How many recent files Home lists before "See all": five, so the
    /// favourites start above the fold.
    private static let shown = 5
    /// How many favourites Home lists before "See all".
    private static let favouritesShown = 5
    /// Home's widest column (iPad, Mac).
    private static let column: CGFloat = 720

    var body: some View {
        let recent = files.homePlace(.recent)
        let favourites = files.homePlace(.favourites)
        ScrollView {
            // A plain stack: Home holds a dozen rows at most, and every one
            // is in the tree (lazily, the favourites below the fold at the
            // largest text were not there to be found).
            VStack(alignment: .leading, spacing: 0) {
                #if os(iOS)
                if filesAppTip { filesAppRow }
                #endif
                SectionHead(title: "Recent", seeAll: recent.count > 0 ? seeAll : nil, id: "home.seeall")
                if recent.count > 0 {
                    ForEach(0..<min(recent.count, Self.shown), id: \.self) { i in
                        if let row = recent.row(at: i), !row.notPlaced {
                            FileRow(entry: row.entry, formats: Self.formats, files: files, presenter: presenter, app: app,
                                    swipes: false)
                        }
                    }
                    // The cold start's end: Home's rows on screen.
                    .onAppear { app.budgets.homeShown() }
                } else if recent.known {
                    ContentUnavailableView { Label { Text("No recent files") } icon: { HearthIcon(name: "ic_clock", size: 48) } }
                        .frame(maxWidth: .infinity, minHeight: 240)
                } else {
                    // Not read yet and nothing cached: the place is held,
                    // no spinner.
                    Color.clear.frame(height: 240)
                }
                if favourites.count > 0 {
                    VStack(alignment: .leading, spacing: 0) {
                        SectionHead(title: "Favourites", seeAll: seeFavourites, id: "home.favourites.seeall")
                            .padding(.top, 12)
                        ForEach(0..<min(favourites.count, Self.favouritesShown), id: \.self) { i in
                            if let row = favourites.row(at: i) {
                                FileRow(entry: row.entry, formats: Self.formats, files: files, presenter: presenter, app: app,
                                        swipes: false, star: false)
                            }
                        }
                    }
                    .accessibilityElement(children: .contain)
                    .accessibilityIdentifier("home.favourites")
                }
            }
            // A readable column on iPad and the Mac.
            .frame(maxWidth: Self.column)
            .frame(maxWidth: .infinity)
            .padding(.bottom, gutter)
        }
        .background(Color(colours.page))
        .overlay {
            // Search in the bar, as Files' own: the results over Home
            // while there is text.
            if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                SearchResults(search: files.search, files: files, presenter: presenter)
                    .background(Color(colours.page))
            }
        }
        .modifier(Searching(query: $query, files: files))
        .accessibilityIdentifier("home")
        .navigationTitle("Home")
        .refreshable {
            await recent.refresh()
            await favourites.refresh()
        }
        .task {
            await recent.refresh()
            await favourites.refresh()
        }
        .onAppear {
            app.budgets.step("home")
            if !filesAppSeen {
                filesAppTip = true
                filesAppSeen = true
            }
        }
    }

    #if os(iOS)
    /// Hearth in the Files app (the File Provider domain added at sign-in),
    /// as a one-time tip: a quiet row with Open and a close button.
    private var filesAppRow: some View {
        HStack(spacing: 14) {
            HearthIcon(name: "ic_app_files").foregroundStyle(Color(colours.accent))
            Text("Hearth in the Files app").foregroundStyle(Color(colours.text))
            Spacer(minLength: 4)
            Button("Open") {
                if let url = URL(string: "shareddocuments://") { UIApplication.shared.open(url) }
            }
            .accessibilityIdentifier("home.filesapp.open")
            Button { filesAppTip = false } label: {
                HearthIcon(name: "ic_close", size: 18).foregroundStyle(Color(colours.muted))
            }
            .accessibilityLabel("Dismiss")
            .accessibilityIdentifier("home.filesapp.dismiss")
        }
        .padding(.horizontal, gutter)
        .frame(minHeight: 52)
        .accessibilityIdentifier("home.filesapp")
    }
    #endif
}

/// A list's section heading on a page, as Files' and Notes' read: the
/// title in bold, "See all" at its end when there is more.
struct SectionHead: View {
    let title: String
    let seeAll: (() -> Void)?
    let id: String
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(title).font(.title3.weight(.semibold)).foregroundStyle(Color(colours.text))
                .accessibilityAddTraits(.isHeader)
            Spacer()
            if let seeAll {
                Button("See all", action: seeAll).accessibilityIdentifier(id)
            }
        }
        .padding(.horizontal, gutter)
        .padding(.top, 16)
        .padding(.bottom, 4)
    }
}
