// Home, where the app opens (docs/design.md, "Home"): the round quick
// actions on iPhone and iPad (Upload photos, Upload files, Scan, New
// folder; into one's top folder; the Mac's toolbar has New instead),
// the one-time card pointing to Hearth in the Files app
// (iPhone and iPad), the recent files in a soft card, and the favourites
// in another when there are any (both in Hearth's order). Drawn from the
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
    @Environment(\.dynamicTypeSize) private var typeSize
    /// Home's card about the Files app was dismissed.
    @AppStorage("home.filesAppSeen") private var filesAppSeen = false
    private static let formats = Formats()
    /// How many recent files the card lists before "See all".
    private static let shown = 8
    /// How many favourites their card lists before "See all".
    private static let favouritesShown = 5

    var body: some View {
        let recent = files.homePlace(.recent)
        let favourites = files.homePlace(.favourites)
        ScrollView {
            VStack(spacing: 16) {
                #if os(iOS)
                quickActions
                if !filesAppSeen { filesAppCard }
                #endif
                SoftCard {
                    VStack(alignment: .leading, spacing: 0) {
                        HStack {
                            Text("Recent").font(.headline)
                            Spacer()
                            if recent.count > 0 {
                                Button("See all", action: seeAll).accessibilityIdentifier("home.seeall")
                            }
                        }
                        .padding(.horizontal, gutter)
                        .padding(.top, 14)
                        .padding(.bottom, 4)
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
                                .frame(minHeight: 240)
                        } else {
                            // Not read yet and nothing cached: the card keeps
                            // its height, no spinner.
                            Color.clear.frame(height: 240)
                        }
                    }
                    .padding(.bottom, 8)
                }
                .accessibilityIdentifier("home.recent")
                if favourites.count > 0 {
                    SoftCard {
                        VStack(alignment: .leading, spacing: 0) {
                            HStack {
                                Text("Favourites").font(.headline)
                                Spacer()
                                Button("See all", action: seeFavourites).accessibilityIdentifier("home.favourites.seeall")
                            }
                            .padding(.horizontal, gutter)
                            .padding(.top, 14)
                            .padding(.bottom, 4)
                            ForEach(0..<min(favourites.count, Self.favouritesShown), id: \.self) { i in
                                if let row = favourites.row(at: i) {
                                    FileRow(entry: row.entry, formats: Self.formats, files: files, presenter: presenter, app: app,
                                            swipes: false)
                                }
                            }
                        }
                        .padding(.bottom, 8)
                    }
                    .accessibilityIdentifier("home.favourites")
                }
            }
            // A readable column on iPad and the Mac: the phone's cards
            // stretched 900 pt wide read as a web page.
            .frame(maxWidth: Self.column)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, gutter)
            .padding(.bottom, gutter)
        }
        .background(Color(colours.page))
        #if os(macOS)
        // The Mac has no round actions (a phone's row of circles): New is
        // in the toolbar, as Files' own bar has it.
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                NewMenu(dir: "/", files: files, presenter: presenter, mayCreate: true)
            }
        }
        #endif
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
        .onAppear { app.budgets.step("home") }
    }

    /// Home's widest column (iPad, Mac).
    private static let column: CGFloat = 720

    #if os(iOS)
    /// The four round actions, spread across the width; at the
    /// accessibility text sizes one under another as rows (side by side
    /// they ran off both edges of the screen).
    private var quickActions: some View {
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(alignment: .top, spacing: 4))
        return layout {
            RoundAction(icon: "ic_image_add", title: "Upload photos", id: "home.photos") { presenter.photosInto = "/" }
            RoundAction(icon: "ic_upload", title: "Upload files", id: "home.files") { presenter.filesInto = "/" }
            if DocumentCamera.supported {
                RoundAction(icon: "ic_scan", title: "Scan", id: "home.scan") { presenter.scanInto = "/" }
            }
            RoundAction(icon: "ic_folder_plus", title: "New folder", id: "home.folder") {
                presenter.newName = ""
                presenter.newFolderIn = "/"
            }
        }
        .padding(.top, 8)
    }

    /// Hearth in the Files app (the File Provider domain added at sign-in):
    /// open it there, or dismiss the card for good.
    private var filesAppCard: some View {
        // At the accessibility sizes the name over its two buttons: in one
        // line they were cut at both edges.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(spacing: 14))
        return SoftCard {
            layout {
                HearthIcon(name: "ic_app_files").foregroundStyle(Color(colours.accent))
                Text("Hearth in the Files app").foregroundStyle(Color(colours.text))
                if !typeSize.isAccessibilitySize { Spacer(minLength: 4) }
                Button("Open") {
                    if let url = URL(string: "shareddocuments://") { UIApplication.shared.open(url) }
                }
                .accessibilityIdentifier("home.filesapp.open")
                Button { filesAppSeen = true } label: {
                    HearthIcon(name: "ic_close", size: 18).foregroundStyle(Color(colours.muted))
                }
                .accessibilityLabel("Dismiss")
                .accessibilityIdentifier("home.filesapp.dismiss")
            }
            .padding(.horizontal, gutter)
            .padding(.vertical, typeSize.isAccessibilitySize ? 12 : 0)
            .frame(minHeight: 60)
        }
        .accessibilityIdentifier("home.filesapp")
    }
    #endif
}
