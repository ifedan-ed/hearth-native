// Home, where the app opens (docs/design.md, "Home"): the round quick
// actions (Upload photos, Upload files, Scan, New folder; into one's
// top folder), the Library (phones, where it has no tab), the one-time
// card pointing to Hearth in the Files app
// (iPhone and iPad), and the recent files in a soft card. Drawn from the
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
    /// Phones: the Library's place, pushed from its card (tablets have it
    /// in the sidebar: nil).
    let library: LauncherItem?
    /// Files' Recent, from "See all".
    let seeAll: () -> Void
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    /// Home's card about the Files app was dismissed.
    @AppStorage("home.filesAppSeen") private var filesAppSeen = false
    private static let formats = Formats()
    /// How many recent files the card lists before "See all".
    private static let shown = 8

    var body: some View {
        let recent = files.place(.recent)
        ScrollView {
            VStack(spacing: 16) {
                quickActions
                if let library { libraryCard(library) }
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
                                    FileRow(entry: row.entry, formats: Self.formats, files: files, presenter: presenter, app: app)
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
            }
            .padding(.horizontal, gutter)
            .padding(.bottom, gutter)
        }
        .background(Color(colours.page))
        .accessibilityIdentifier("home")
        .navigationTitle("Home")
        .refreshable { await recent.refresh() }
        .task { await recent.refresh() }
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

    /// The Library, one tap away on phones (its books and reading).
    private func libraryCard(_ item: LauncherItem) -> some View {
        NavigationLink(value: WebPlaceRoute(id: item.id)) {
            SoftCard {
                HStack(spacing: 14) {
                    HearthIcon(name: "ic_app_library").foregroundStyle(Color(colours.accent))
                    Text(item.name).foregroundStyle(Color(colours.text))
                    Spacer(minLength: 4)
                    HearthIcon(name: "ic_chevron_right", size: 18).foregroundStyle(Color(colours.muted))
                }
                .padding(.horizontal, gutter)
                .frame(minHeight: 60)
            }
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("home.library")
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
