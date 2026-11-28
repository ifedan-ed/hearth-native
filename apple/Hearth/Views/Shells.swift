// The signed-in frame. Phones: a tab bar with Files and Apps (the
// launcher). iPad and Mac: a sidebar of Files' places, the launcher in the
// toolbar (plan 5.2: no app's navigation lists the other apps).

import HearthCore
import HearthKit
import SwiftUI

/// The tabs of a phone.
enum PhoneTab: Hashable {
    case files, apps
}

struct PhoneShell: View {
    let account: Account
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    @State private var tab = PhoneTab.files
    @State private var settingsShown = false

    var body: some View {
        if let files = app.files {
            TabView(selection: $tab) {
                Tab("Files", systemImage: "folder", value: .files) {
                    FilesStack(files: files, root: "/", settingsShown: $settingsShown)
                }
                Tab("Apps", systemImage: "square.grid.2x2", value: .apps) {
                    NavigationStack {
                        ScrollView {
                            LauncherGrid(account: account) { opened($0) }
                                .padding()
                        }
                        .background(Color(colours.pageBackground))
                        .navigationTitle("Apps")
                        .toolbar { SettingsButton(shown: $settingsShown) }
                    }
                }
            }
            .sheet(isPresented: $settingsShown) {
                NavigationStack { SettingsView(account: account, core: app.core) }
            }
        }
    }

    private func opened(_ destination: AppDestination) {
        if destination == .files { tab = .files }
    }
}

struct SplitShell: View {
    let account: Account
    @Environment(AppModel.self) private var app
    @State private var place: String? = "/"
    @State private var launcherShown = false
    @State private var settingsShown = false

    var body: some View {
        if let files = app.files {
            NavigationSplitView {
                List(selection: $place) {
                    Label("All files", systemImage: "folder").tag("/")
                        .accessibilityIdentifier("place./")
                    ForEach(files.places, id: \.path) { entry in
                        Label(entry.name, systemImage: "folder").tag(entry.path)
                            .accessibilityIdentifier("place.\(entry.path)")
                    }
                }
                .navigationTitle("Files")
                #if os(macOS)
                .navigationSplitViewColumnWidth(min: 180, ideal: 220)
                #endif
            } detail: {
                FilesStack(files: files, root: place ?? "/", settingsShown: $settingsShown)
                    .id(place)
            }
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button("Apps", systemImage: "square.grid.2x2") { launcherShown = true }
                        .accessibilityIdentifier("launcher.open")
                        .popover(isPresented: $launcherShown) {
                            LauncherGrid(account: account) { _ in launcherShown = false }
                                .padding()
                                .frame(minWidth: 320)
                        }
                }
            }
            .sheet(isPresented: $settingsShown) {
                NavigationStack { SettingsView(account: account, core: app.core) }
                #if os(macOS)
                    .frame(minWidth: 420, minHeight: 360)
                #endif
            }
        }
    }
}

/// A folder and the folders opened from it.
struct FilesStack: View {
    let files: FilesModel
    let root: String
    @Binding var settingsShown: Bool
    @State private var opened: [String]

    init(files: FilesModel, root: String, settingsShown: Binding<Bool>) {
        self.files = files
        self.root = root
        _settingsShown = settingsShown
        _opened = State(initialValue: root == "/" ? LaunchSettings.testOpenPath.map { [$0] } ?? [] : [])
    }

    var body: some View {
        NavigationStack(path: $opened) {
            folder(root)
                .navigationDestination(for: String.self) { folder($0) }
        }
    }

    private func folder(_ path: String) -> some View {
        FolderView(folder: files.folder(path))
            .toolbar {
                #if os(iOS)
                SettingsButton(shown: $settingsShown)
                #endif
            }
    }
}

/// Settings on a phone or iPad (the Mac has its own Settings window).
struct SettingsButton: ToolbarContent {
    @Binding var shown: Bool

    var body: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            Button("Settings", systemImage: "person.crop.circle") { shown = true }
                .accessibilityIdentifier("settings.open")
        }
    }
}
