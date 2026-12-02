// Home, where the app opens (docs/design.md, "Home"): the round quick
// actions (Upload photos, Upload files, Scan, New folder; into one's
// top folder), the one-time card pointing to Hearth in the Files app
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
                quickActions
                #if os(iOS)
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
            .padding(.horizontal, gutter)
            .padding(.bottom, gutter)
        }
        .background(Color(colours.page))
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

    /// The four round actions, spread across the width.
    private var quickActions: some View {
        HStack(alignment: .top, spacing: 4) {
            RoundAction(icon: "ic_image_add", title: "Upload photos", id: "home.photos") { presenter.photosInto = "/" }
            RoundAction(icon: "ic_upload", title: "Upload files", id: "home.files") { presenter.filesInto = "/" }
            #if os(iOS)
            if DocumentCamera.supported {
                RoundAction(icon: "ic_scan", title: "Scan", id: "home.scan") { presenter.scanInto = "/" }
            }
            #endif
            RoundAction(icon: "ic_folder_plus", title: "New folder", id: "home.folder") {
                presenter.newName = ""
                presenter.newFolderIn = "/"
            }
        }
        .padding(.top, 8)
    }

    #if os(iOS)
    /// Hearth in the Files app (the File Provider domain added at sign-in):
    /// open it there, or dismiss the card for good.
    private var filesAppCard: some View {
        SoftCard {
            HStack(spacing: 14) {
                HearthIcon(name: "ic_app_files").foregroundStyle(Color(colours.accent))
                Text("Hearth in the Files app").foregroundStyle(Color(colours.text))
                Spacer(minLength: 4)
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
            .frame(minHeight: 60)
        }
        .accessibilityIdentifier("home.filesapp")
    }
    #endif
}
