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
                    FilesStack(files: files, root: "/", settingsShown: $settingsShown, launcher: nil)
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
            // A link to a folder: to Files first (its stack opens it).
            .onChange(of: app.route, initial: true) {
                if case .folder = app.route { tab = .files }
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
                FilesStack(files: files, root: place ?? "/", settingsShown: $settingsShown,
                           launcher: Launch(account: account, shown: $launcherShown))
                    .id(place)
            }
            // A link to a folder: from the top of Files (its stack opens it).
            .onChange(of: app.route, initial: true) {
                if case .folder = app.route { place = "/" }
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

/// The launcher in a folder's toolbar (iPad and Mac; phones have a tab).
struct Launch {
    let account: Account
    let shown: Binding<Bool>
}

/// A folder and the folders opened from it.
struct FilesStack: View {
    @Environment(AppModel.self) private var app
    let files: FilesModel
    let root: String
    @Binding var settingsShown: Bool
    let launcher: Launch?
    @State private var opened: [String]

    init(files: FilesModel, root: String, settingsShown: Binding<Bool>, launcher: Launch?) {
        self.files = files
        self.root = root
        self.launcher = launcher
        _settingsShown = settingsShown
        _opened = State(initialValue: [])
    }

    var body: some View {
        NavigationStack(path: $opened) {
            folder(root)
                .navigationDestination(for: String.self) { folder($0) }
        }
        #if os(macOS)
        .toolbar { launcherButton }
        #endif
        // A link to a folder opens it here, with the folders above it.
        .onChange(of: app.route, initial: true) {
            guard root == "/", case .folder(let path) = app.route else { return }
            opened = LinkRoute.chain(path)
            app.routeOpened()
        }
        .task {
            // Test builds: open a folder once the start has settled, as a
            // tap would (the budget of a folder's first rows).
            guard root == "/", let path = LaunchSettings.testOpenPath else { return }
            try? await Task.sleep(for: .seconds(1))
            opened = [path]
        }
        // One sheet for the stack (each folder's toolbar has the button).
        .sheet(isPresented: launcher?.shown ?? .constant(false)) {
            if let launcher {
                NavigationStack {
                    ScrollView {
                        LauncherGrid(account: launcher.account) { _ in launcher.shown.wrappedValue = false }
                            .padding()
                    }
                    .navigationTitle("Apps")
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) {
                            Button("Done") { launcher.shown.wrappedValue = false }
                                .accessibilityIdentifier("launcher.done")
                        }
                    }
                }
                .frame(minWidth: 360, minHeight: 300)
            }
        }
    }

    private func folder(_ path: String) -> some View {
        FolderView(folder: files.folder(path))
            #if os(iOS)
            .toolbar {
                launcherButton
                SettingsButton(shown: $settingsShown)
            }
            #endif
    }

    /// The launcher's button. On iOS each folder's bar carries it; on the
    /// Mac the stack carries it once, so opening a folder does not rebuild
    /// the window's toolbar (part of the folder budget, plan 5.4).
    @ToolbarContentBuilder private var launcherButton: some ToolbarContent {
        if let launcher {
            ToolbarItem(placement: .primaryAction) {
                Button("Apps", systemImage: "square.grid.2x2") { launcher.shown.wrappedValue = true }
                    .accessibilityIdentifier("launcher.open")
            }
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
