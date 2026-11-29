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
    @State private var place = Place.myFiles
    @State private var presenter = Presenter()

    var body: some View {
        if let files = app.files {
            TabView(selection: $tab) {
                Tab("Files", systemImage: "folder", value: .files) {
                    FilesStack(files: files, place: place, root: "/", settingsShown: $settingsShown, launcher: nil,
                               switcher: $place, presenter: presenter, presents: true)
                        .id(place)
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
                if case .folder = app.route {
                    tab = .files
                    place = .myFiles
                }
            }
        }
    }

    private func opened(_ destination: AppDestination) {
        if destination == .files { tab = .files }
    }
}

/// The sidebar's selection: a place, or a top folder.
enum SidebarItem: Hashable {
    case place(Place)
    case folder(String)
}

struct SplitShell: View {
    let account: Account
    @Environment(AppModel.self) private var app
    @State private var place: SidebarItem? = .place(.myFiles)
    @State private var presenter = Presenter()
    @State private var launcherShown = false
    @State private var settingsShown = false

    var body: some View {
        if let files = app.files {
            NavigationSplitView {
                List(selection: $place) {
                    Section {
                        ForEach(Place.allCases, id: \.self) { p in
                            Label(p.title, systemImage: p.symbol).tag(SidebarItem.place(p))
                                .accessibilityIdentifier("place.\(p.rawValue)")
                        }
                    }
                    Section("Folders") {
                        ForEach(files.places, id: \.path) { entry in
                            Label(entry.name, systemImage: "folder").tag(SidebarItem.folder(entry.path))
                                .accessibilityIdentifier("place.\(entry.path)")
                        }
                    }
                }
                .navigationTitle("Files")
                #if os(macOS)
                .navigationSplitViewColumnWidth(min: 180, ideal: 220)
                #endif
            } detail: {
                FilesStack(files: files, place: sidebarPlace, root: sidebarRoot, settingsShown: $settingsShown,
                           launcher: Launch(account: account, shown: $launcherShown), switcher: nil,
                           presenter: presenter, presents: false)
                    .id(place)
            }
            .modifier(ItemPresentations(files: files, presenter: presenter))
            .environment(presenter)
            // A link to a folder: from the top of Files (its stack opens it).
            .onChange(of: app.route, initial: true) {
                if case .folder = app.route { place = .place(.myFiles) }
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

extension SplitShell {
    private var sidebarPlace: Place {
        if case .place(let p) = place { p } else { .myFiles }
    }

    private var sidebarRoot: String {
        if case .folder(let path) = place { path } else { "/" }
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
    @Environment(\.colours) private var colours
    let files: FilesModel
    /// What the stack starts at: My files (at `root`) or another place.
    let place: Place
    let root: String
    @Binding var settingsShown: Bool
    let launcher: Launch?
    /// Phones: the places switched in the top folder's bar.
    let switcher: Binding<Place>?
    @State private var opened: [String]
    /// What the stack has open: the shell's, so a split view can present
    /// from above its columns.
    let presenter: Presenter
    /// The stack presents its own sheets and alerts (phones). On iPad and
    /// the Mac the split view does: an alert asked for from a folder pushed
    /// in the detail column did not appear.
    let presents: Bool
    @State private var query = ""

    init(files: FilesModel, place: Place, root: String, settingsShown: Binding<Bool>, launcher: Launch?,
         switcher: Binding<Place>?, presenter: Presenter, presents: Bool) {
        self.files = files
        self.presenter = presenter
        self.presents = presents
        self.place = place
        self.root = root
        self.launcher = launcher
        self.switcher = switcher
        _settingsShown = settingsShown
        _opened = State(initialValue: [])
    }

    var body: some View {
        NavigationStack(path: $opened) {
            top
                .modifier(Searching(query: $query, files: files))
                .navigationDestination(for: String.self) { folder($0) }
        }
        // The sheets' contents see the presenter too: it is set outside
        // the modifier that presents them.
        .modifier(OptionalPresentations(files: files, presenter: presenter, on: presents))
        .environment(presenter)
        .overlay(alignment: .bottom) {
            if let notice = files.notice {
                Text(notice)
                    .padding(12)
                    .background(.bar, in: Capsule())
                    .padding()
                    .accessibilityIdentifier("files.notice")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        files.noticeSeen()
                    }
            }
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

    /// The stack's first screen: the search's results while searching,
    /// else the place.
    @ViewBuilder private var top: some View {
        Group {
            if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                SearchResults(search: files.search, files: files, presenter: presenter)
            } else if place == .myFiles {
                FolderView(folder: files.folder(root), files: files, presenter: presenter)
            } else {
                PlaceView(model: files.place(place), files: files, presenter: presenter)
            }
        }
        .toolbar {
            TransfersButton(model: files.transfers, presenter: presenter)
            if let switcher {
                ToolbarItem(placement: Self.switcherPlacement) {
                    Menu {
                        Picker("Place", selection: switcher) {
                            ForEach(Place.allCases, id: \.self) { p in
                                Label(p.title, systemImage: p.symbol).tag(p)
                            }
                        }
                    } label: {
                        Label("Places", systemImage: "sidebar.left")
                    }
                    .accessibilityIdentifier("place.switcher")
                }
            }
            #if os(iOS)
            launcherButton
            SettingsButton(shown: $settingsShown)
            #endif
        }
    }

    /// A folder opened in the stack, searchable as the top is (the
    /// results show over it while there is text).
    private func folder(_ path: String) -> some View {
        FolderView(folder: files.folder(path), files: files, presenter: presenter)
            .overlay {
                if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    SearchResults(search: files.search, files: files, presenter: presenter)
                        .background(Color(colours.surface))
                }
            }
            .modifier(Searching(query: $query, files: files))
            .toolbar {
                TransfersButton(model: files.transfers, presenter: presenter)
                #if os(iOS)
                launcherButton
                SettingsButton(shown: $settingsShown)
                #endif
            }
    }

    static var switcherPlacement: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .navigation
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

/// The search field: names on the device as typed, Hearth asked on
/// submit (and after a pause, by the model).
struct Searching: ViewModifier {
    @Binding var query: String
    let files: FilesModel

    func body(content: Content) -> some View {
        content
            .searchable(text: $query, prompt: "Search")
            .onChange(of: query) { files.search.search(query) }
            .onSubmit(of: .search) { Task { await files.search.askHearth(query) } }
    }
}

/// The item presentations, when this view is the one to present them.
struct OptionalPresentations: ViewModifier {
    let files: FilesModel
    let presenter: Presenter
    let on: Bool

    func body(content: Content) -> some View {
        if on {
            content.modifier(ItemPresentations(files: files, presenter: presenter))
        } else {
            content
        }
    }
}

/// Transfers, with a mark while something needs the person.
/// The presenter is handed in: toolbar items are drawn by the window's
/// toolbar on the Mac, outside the stack's environment.
struct TransfersButton: ToolbarContent {
    let model: TransfersModel
    let presenter: Presenter

    var body: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            Button { presenter.transfersShown = true } label: {
                Label("Transfers", systemImage: model.needsAttention ? "exclamationmark.arrow.triangle.2.circlepath"
                    : "arrow.up.arrow.down")
            }
            .badge(model.active)
            .accessibilityIdentifier("transfers.open")
        }
    }
}
