// The signed-in frame (docs/design.md, "Navigation"). Phones: a tab bar
// with Home, Files, Notes and Library; Settings from the account's
// button. iPad and Mac: a sidebar with Home, Files' places, Notes (with
// its notebooks and sections), Library and Settings. Notes (Views/Notes)
// and the Library (Views/Library) are native. Mail is the phone's own app;
// Talk is Hearth Talk, an app of its own (RootView's TalkHandoff hands it
// Talk links). The app opens on Home, never on a grid of apps; the
// web places are Hearth's pages in the app's own frame (WebPage.swift),
// kept warm for the session.

import HearthCore
import HearthKit
import SwiftUI

/// The tabs of a phone.
enum PhoneTab: Hashable {
    case home, files
    case app(String)
}

struct PhoneShell: View {
    let account: Account
    let places: WebPlaces
    @Environment(AppModel.self) private var app
    /// Home, except in the budgets' test builds that open a folder at
    /// start (Files is where that folder opens) or the Library's shelf.
    @State private var tab = LaunchSettings.testLibrary != nil ? PhoneTab.app(Navigation.library)
        : LaunchSettings.testOpenPath == nil ? PhoneTab.home : PhoneTab.files
    @State private var settingsShown = false
    @State private var place = Place.myFiles
    @State private var presenter = Presenter()
    @State private var homePresenter = Presenter()

    var body: some View {
        if let files = app.files {
            let main = Navigation.places(account)
            TabView(selection: $tab) {
                Tab(value: PhoneTab.home) {
                    NavigationStack {
                        HomeView(account: account, files: files, presenter: homePresenter,
                                 seeAll: { place = .recent; tab = .files },
                                 seeFavourites: { place = .favourites; tab = .files })
                        .toolbar { HomeToolbar(files: files, presenter: homePresenter, settingsShown: $settingsShown, account: account) }
                        .navigationDestination(for: String.self) {
                            FolderView(folder: files.folder($0), files: files, presenter: homePresenter)
                        }
                    }
                    .modifier(ItemPresentations(files: files, presenter: homePresenter))
                    .environment(homePresenter)
                } label: { TabLabel(title: "Home", icon: "ic_app_home") }
                Tab(value: PhoneTab.files) {
                    FilesStack(files: files, place: place, root: "/", settingsShown: $settingsShown, account: account,
                               switcher: $place, presenter: presenter, presents: true)
                        .id(place)
                } label: { TabLabel(title: "Files", icon: "ic_app_files") }
                ForEach(main) { item in
                    Tab(value: PhoneTab.app(item.id)) {
                        if item.destination == .notes, let notes = app.notes {
                            NotesPhone(notes: notes, account: AccountButton(account: account, shown: $settingsShown))
                        } else if item.destination == .library, let library = app.library {
                            NavigationStack {
                                LibraryScreen(library: library, account: AccountButton(account: account, shown: $settingsShown))
                            }
                        } else {
                            NavigationStack { appScreen(item) }
                        }
                    } label: { TabLabel(title: item.name, icon: AppIcon.name(item.id)) }
                }
            }
            .sheet(isPresented: $settingsShown) {
                NavigationStack { SettingsView(account: account, core: app.core) }
            }
            .modifier(CopilotPresentation())
            // A link to a folder, or a search asked for from outside: to
            // Files first (its stack opens it). A file, the scan and the
            // upload pickers (the system's search, quick actions and
            // Home Screen's menu) open over Files. A link
            // to the Library: its tab.
            .onChange(of: app.route, initial: true) {
                switch app.route {
                case .folder?, .search?:
                    tab = .files
                    place = .myFiles
                case .file?:
                    tab = .files
                    openSystemRoute(app: app, files: files, presenter: presenter)
                case .scan?, .upload?:
                    // Over Home when Home is in front (its own sheets are
                    // on screen already), else over Files.
                    if tab != .home { tab = .files }
                    openSystemRoute(app: app, files: files, presenter: tab == .home ? homePresenter : presenter)
                case .library?:
                    tab = .app(Navigation.library)
                    app.routeOpened()
                default:
                    break
                }
            }
            // A note asked for (New, a shortcut, a control): to Notes,
            // which opens it.
            .onChange(of: NoteRequests.shared.asked, initial: true) {
                if NoteRequests.shared.takeShow() { tab = .app("notes") }
            }
            .task {
                if Navigation.hasNotes(account) {
                    presenter.newNote = openNewNote
                    homePresenter.newNote = openNewNote
                    presenter.notes = app.notes
                    homePresenter.notes = app.notes
                }
                presenter.officeFormat = officeFormat(account)
                homePresenter.officeFormat = officeFormat(account)
                await prewarm(places, account: account, core: app.core)
            }
        }
    }

    /// A web place, with the account's button in its bar.
    @ViewBuilder private func appScreen(_ item: LauncherItem) -> some View {
        if case .web(let path) = item.destination {
            AppWebScreen(key: "app.\(item.id)", path: path, title: item.name, places: places)
                .toolbar {
                    CopilotToolbarButton()
                    SettingsButton(shown: $settingsShown, account: account)
                }
        }
    }
}

/// Opens what the system's search and quick actions ask for over the
/// shell: a file as a tap on its row opens it (.file), or the document
/// camera, scanning into the top folder (.scan; iPhone and iPad with a
/// camera), or a picker, uploading into the top folder (.upload).
/// The route is taken at once, so it opens only once.
@MainActor
func openSystemRoute(app: AppModel, files: FilesModel, presenter: Presenter) {
    let route = app.route
    app.routeOpened()
    switch route {
    case .file(let path)?:
        Task {
            guard let entry = await files.linkedFile(path) else { return }
            await openEntry(entry, files: files, presenter: presenter, app: app)
        }
    case .scan?:
        #if os(iOS)
        if DocumentCamera.supported { presenter.scanInto = "/" }
        #endif
    case .upload(let photos)?:
        if photos { presenter.photosInto = "/" } else { presenter.filesInto = "/" }
    default:
        break
    }
}

/// A tab's label: Hearth's icon (Fluent) and the name.
struct TabLabel: View {
    let title: String
    let icon: String

    var body: some View {
        Label { Text(title) } icon: { Image(icon) }
    }
}

/// New note: asked of Notes, which the shell then shows (it opens the
/// new note).
@MainActor
func openNewNote() {
    NoteRequests.shared.ask(.new)
}

/// New documents' format when the account has Office, else nil (New then
/// offers no documents).
@MainActor
func officeFormat(_ account: Account) -> String? {
    account.office.enabled ? account.office.format : nil
}

/// The web places start loading a moment after the first screen is up, so
/// their first visit shows a page, not a loading one.
@MainActor
func prewarm(_ places: WebPlaces, account: Account, core: any HearthProtocol) async {
    try? await Task.sleep(for: .milliseconds(1500))
    for item in Navigation.webPlaces(account) {
        if case .web(let path) = item.destination {
            try? await places.open("app.\(item.id)", path: path, core: core)
        }
    }
}

/// The sidebar's selection.
enum SidebarItem: Hashable {
    case home
    case place(Place)
    case folder(String)
    case app(String)
    /// Notes: every note, a notebook's, a section's or a tag's.
    case notes(NotesScope)
    case settings
}

struct SplitShell: View {
    let account: Account
    let places: WebPlaces
    @Environment(AppModel.self) private var app
    @Environment(\.colours) private var colours
    @State private var selection: SidebarItem? = LaunchSettings.testLibrary != nil ? .app(Navigation.library)
        : LaunchSettings.testOpenPath == nil ? .home : .place(.myFiles)
    /// The detail column's one stack: what is pushed over the selection's
    /// screen. Emptied in the same change as the selection, so the column
    /// never holds a path of the screen it is leaving.
    @State private var detailPath: [String] = []
    @State private var presenter = Presenter()
    @State private var settingsShown = false

    var body: some View {
        if let files = app.files {
            let main = Navigation.places(account)
            NavigationSplitView {
                List(selection: select) {
                    Label { Text("Home") } icon: { Image(selection == .home ? "ic_app_home_on" : "ic_app_home") }
                        .tag(SidebarItem.home)
                        .accessibilityIdentifier("nav.home")
                    Section("Files") {
                        ForEach(Place.allCases, id: \.self) { p in
                            // Hearth's own icons, as Home's and the apps' beside
                            // them (SF Symbols here drew a second icon set).
                            Label { Text(p.title) } icon: { Image(p.icon) }.tag(SidebarItem.place(p))
                                .accessibilityIdentifier("place.\(p.rawValue)")
                        }
                        SpacesButton()
                        ForEach(files.places, id: \.path) { entry in
                            Label { Text(entry.name) } icon: { Image("ic_app_files") }.tag(SidebarItem.folder(entry.path))
                                .accessibilityIdentifier("place.\(entry.path)")
                        }
                    }
                    Section {
                        ForEach(main) { item in
                            if item.destination == .notes, let notes = app.notes {
                                NotesSidebarItems(notes: notes, name: item.name, selected: notesScope) { SidebarItem.notes($0) }
                            } else {
                                Label { Text(item.name) } icon: { Image(AppIcon.name(item.id, on: selection == .app(item.id))) }
                                    .tag(SidebarItem.app(item.id))
                                    .accessibilityIdentifier("nav.\(item.id)")
                            }
                        }
                    }
                    #if os(iOS)
                    Label { Text("Settings") } icon: { Image("ic_settings") }
                        .tag(SidebarItem.settings)
                        .accessibilityIdentifier("nav.settings")
                    #endif
                }
                .navigationTitle(account.instanceName)
                #if os(macOS)
                .navigationSplitViewColumnWidth(min: 200, ideal: 240)
                #endif
            } detail: {
                NavigationStack(path: $detailPath) {
                    detail(files)
                        .id(selection)
                }
            }
            .modifier(ItemPresentations(files: files, presenter: presenter))
            .modifier(OptionalFolderDialogs(notes: app.notes))
            .environment(presenter)
            .modifier(CopilotPresentation())
            // A link to a folder, or a search asked for from outside: from
            // the top of Files (its stack opens it). A file (the system's
            // search, Open Recent File) opens over Files, where a file
            // that is gone is told; the scan and the upload
            // pickers over what is shown. A
            // link to the Library: its row.
            .onChange(of: app.route, initial: true) {
                switch app.route {
                case .folder?, .search?: select.wrappedValue = .place(.myFiles)
                case .file?:
                    select.wrappedValue = .place(.myFiles)
                    openSystemRoute(app: app, files: files, presenter: presenter)
                case .scan?, .upload?: openSystemRoute(app: app, files: files, presenter: presenter)
                case .library?:
                    select.wrappedValue = .app(Navigation.library)
                    app.routeOpened()
                default: break
                }
            }
            .sheet(isPresented: $settingsShown) {
                NavigationStack { SettingsView(account: account, core: app.core) }
                #if os(macOS)
                    .frame(minWidth: 420, minHeight: 360)
                #endif
            }
            // A note asked for (New, a shortcut, a control): to Notes,
            // which opens it.
            .onChange(of: NoteRequests.shared.asked, initial: true) {
                if NoteRequests.shared.takeShow(), notesScope == nil { select.wrappedValue = .notes(.all) }
            }
            // A tag renamed while its pages show: its new name's row.
            .onChange(of: notesTagNow) {
                if let now = notesTagNow, now != notesScope { select.wrappedValue = .notes(now) }
            }
            // A diary just made, a tag opened from a note: shown.
            .onChange(of: app.notes?.toShow) {
                guard let scope = app.notes?.toShow else { return }
                app.notes?.toShow = nil
                select.wrappedValue = .notes(scope)
            }
            .task {
                if Navigation.hasNotes(account) {
                    presenter.newNote = openNewNote
                    presenter.notes = app.notes
                }
                presenter.officeFormat = officeFormat(account)
                await prewarm(places, account: account, core: app.core)
            }
        }
    }

    /// The Notes folder shown, when Notes is.
    private var notesScope: NotesScope? {
        if case .notes(let scope) = selection { scope } else { nil }
    }

    /// The tag shown, by the name it has now.
    private var notesTagNow: NotesScope? {
        guard case .tag? = notesScope, let scope = notesScope else { return nil }
        return app.notes?.current(scope)
    }

    /// The sidebar's selection, set with the detail's path emptied in the
    /// same change.
    private var select: Binding<SidebarItem?> {
        Binding(get: { selection }, set: { item in
            detailPath = []
            selection = item
        })
    }

    /// The selection's screen, the root of the detail column's stack.
    @ViewBuilder private func detail(_ files: FilesModel) -> some View {
        switch selection ?? .home {
        case .home:
            HomeView(account: account, files: files, presenter: presenter,
                     seeAll: { select.wrappedValue = .place(.recent) }, seeFavourites: { select.wrappedValue = .place(.favourites) })
                .toolbar { HomeToolbar(files: files, presenter: presenter, settingsShown: $settingsShown, account: account) }
                .navigationDestination(for: String.self) {
                    FolderView(folder: files.folder($0), files: files, presenter: presenter)
                }
        case .place(let p):
            FilesStack(files: files, place: p, root: "/", settingsShown: $settingsShown, account: account,
                       switcher: nil, presenter: presenter, presents: false, path: $detailPath)
        case .folder(let path):
            FilesStack(files: files, place: .myFiles, root: path, settingsShown: $settingsShown, account: account,
                       switcher: nil, presenter: presenter, presents: false, path: $detailPath)
        case .app(let id):
            if id == Navigation.library, let library = app.library {
                LibraryScreen(library: library, account: AccountButton(account: account, shown: $settingsShown))
            } else if let item = Navigation.webPlaces(account).first(where: { $0.id == id }), case .web(let path) = item.destination {
                AppWebScreen(key: "app.\(id)", path: path, title: item.name, places: places)
                    .toolbar { CopilotToolbarButton() }
            }
        case .notes(let scope):
            if let notes = app.notes {
                NotesSplit(notes: notes, scope: scope, account: AccountButton(account: account, shown: $settingsShown))
            }
        case .settings:
            SettingsView(account: account, core: app.core)
        }
    }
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
    /// Whose avatar the Settings button shows (phones).
    let account: Account
    /// Phones: the places switched in the top folder's bar.
    let switcher: Binding<Place>?
    /// The folders open above the top: the stack's own on phones; in the
    /// split view the shell's detail stack's (`path`), since one stack
    /// lives in the detail column for every selection (a stack of its own
    /// per selection, replaced while folders were open in it, crashed
    /// SwiftUI's split view in NavigationColumnState.boundPathChange).
    @State private var opened: [String]
    let path: Binding<[String]>?
    /// What the stack has open: the shell's, so a split view can present
    /// from above its columns.
    let presenter: Presenter
    /// The stack presents its own sheets and alerts (phones). On iPad and
    /// the Mac the split view does: an alert asked for from a folder pushed
    /// in the detail column did not appear.
    let presents: Bool
    @State private var query = ""
    /// The top's search field is open (a search asked for from outside
    /// opens it).
    @State private var searching = false

    init(files: FilesModel, place: Place, root: String, settingsShown: Binding<Bool>, account: Account,
         switcher: Binding<Place>?, presenter: Presenter, presents: Bool, path: Binding<[String]>? = nil) {
        self.files = files
        self.path = path
        self.presenter = presenter
        self.presents = presents
        self.place = place
        self.root = root
        self.account = account
        self.switcher = switcher
        _settingsShown = settingsShown
        _opened = State(initialValue: [])
    }

    /// The open folders, wherever they are kept.
    private var stackPath: Binding<[String]> { path ?? $opened }

    var body: some View {
        Group {
            if path != nil {
                content
            } else {
                NavigationStack(path: $opened) { content }
            }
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
        // A link to a folder opens it here, with the folders above it; a
        // link to a file (a Copilot card's Open, as Hearth's web reads
        // it) opens the file over its folder; a search asked for from
        // outside (Search Hearth) shows its results over the top, the
        // phrase in the field.
        .onChange(of: app.route, initial: true) {
            guard root == "/" else { return }
            switch app.route {
            case .folder(let path)?:
                app.routeOpened()
                Task {
                    guard let file = await files.fileAtLink(path) else {
                        stackPath.wrappedValue = LinkRoute.chain(path)
                        return
                    }
                    stackPath.wrappedValue = LinkRoute.chain(file.parent)
                    await openEntry(file, files: files, presenter: presenter, app: app)
                }
            case .search(let phrase)?:
                stackPath.wrappedValue = []
                app.routeOpened()
                // The field is opened first and takes the phrase on the
                // main actor's next turn: on the Mac a phrase set in the
                // same turn as the stack's appearing was lost (the field
                // stayed empty, build 15's first Mac run).
                searching = true
                Task { @MainActor in
                    query = phrase
                    files.search.search(phrase)
                }
            default:
                break
            }
        }
        .task {
            // Test builds: open a folder once the start has settled, as a
            // tap would (the budget of a folder's first rows).
            guard root == "/", let path = LaunchSettings.testOpenPath else { return }
            try? await Task.sleep(for: .seconds(1))
            stackPath.wrappedValue = [path]
        }
    }

    /// The top and the folders pushed over it.
    private var content: some View {
        top
            .modifier(Searching(query: $query, files: files, presented: $searching))
            .navigationDestination(for: String.self) { folder($0) }
    }

    /// The stack's first screen: the search's results while searching,
    /// else the place.
    @ViewBuilder private var top: some View {
        Group {
            if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                SearchResults(search: files.search, files: files, presenter: presenter)
            } else if place == .myFiles {
                FolderView(folder: files.folder(root), files: files, presenter: presenter, ownToolbar: false)
            } else {
                PlaceView(model: files.place(place), files: files, presenter: presenter, ownToolbar: false)
            }
        }

        // Phones: the places in a menu at the bar's start (PlacesMenu).
        .toolbar {
            if let switcher {
                ToolbarItem(placement: Self.placesPlacement) { PlacesMenu(selection: switcher) }
            }
            CopilotToolbarButton()
        }
        .toolbar {
            FilesToolbar(files: files, presenter: presenter, dir: place == .myFiles ? root : nil, place: place,
                         settingsShown: $settingsShown, account: account)
        }
    }

    /// Where the places' menu sits: the bar's start (phones only; tablets
    /// and the Mac have the sidebar).
    static var placesPlacement: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .navigation
        #endif
    }

    /// A folder opened in the stack. It has its own search field, empty
    /// when it opens: a folder opened from the top's results shows the
    /// folder, not the same results again (they stacked one copy per tap),
    /// and Back returns to the results as they were.
    private func folder(_ path: String) -> some View {
        PushedFolder(path: path, files: files, presenter: presenter,
                     settingsShown: $settingsShown, account: account)
    }

}

/// The person may have read access to an approved library with no Files
/// mount. Open Spaces over the current folder using the account's session.
private struct SpacesButton: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        if let account = app.account, Navigation.hasSpaces(account) {
            Button { app.follow(.webScreen("/spaces")) } label: {
                Label { Text("Spaces") } icon: { Image("ic_people") }
            }
            .accessibilityIdentifier("place.spaces")
        }
    }
}

/// Phones' places, as a menu at the bar's start (the open place's icon;
/// a tap lists My files, Recent, Favourites, Shared with you, Shared by
/// you, Links and Offline, the open one checked), as Apple's own apps put
/// a list's sources in a menu, not a row of chips under the bar. The
/// place's name is the bar's title.
struct PlacesMenu: View {
    @Binding var selection: Place

    var body: some View {
        Menu {
            // Toggles, not a picker: each item keeps its identifier in the
            // menu (the UI tests choose by it), and the open one its check.
            ForEach(Place.allCases, id: \.self) { p in
                Toggle(isOn: Binding(get: { selection == p }, set: { if $0 { selection = p } })) {
                    Label { Text(p.title) } icon: { Image(p.icon) }
                }
                .accessibilityIdentifier("place.chip.\(p.rawValue)")
            }
            SpacesButton()
        } label: {
            Label { Text("Places") } icon: { Image(selection.icon) }
        }
        .accessibilityIdentifier("place.menu")
    }
}

/// Settings on a phone or iPad (the Mac has its own Settings window).
struct SettingsButton: ToolbarContent {
    @Binding var shown: Bool
    let account: Account

    var body: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            Button { shown = true } label: {
                Avatar(name: account.displayName.isEmpty ? account.username : account.displayName, size: 30)
            }
            .accessibilityLabel("Settings")
            .accessibilityIdentifier("settings.open")
        }
    }
}

/// The search field: names on the device as typed, Hearth asked on
/// submit (and after a pause, by the model).
struct Searching: ViewModifier {
    @Binding var query: String
    let files: FilesModel
    /// Whether the field is open, where the screen opens it itself
    /// (Files' top, for Search Hearth); nil leaves that to the system.
    var presented: Binding<Bool>?

    func body(content: Content) -> some View {
        field(content)
            .onChange(of: query) { files.search.search(query) }
            .onSubmit(of: .search) { Task { await files.search.askHearth(query) } }
    }
}

extension Searching {
    /// The content with its search field.
    @ViewBuilder private func field(_ content: Content) -> some View {
        if let presented {
            content.searchable(text: $query, isPresented: presented, prompt: "Search")
        } else {
            content.searchable(text: $query, prompt: "Search")
        }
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

/// Home's bar: the Copilot at its start; New ("+", into one's top folder), then the account
/// (phones and iPad; the Mac's Settings is its own window).
struct HomeToolbar: ToolbarContent {
    let files: FilesModel
    let presenter: Presenter
    @Binding var settingsShown: Bool
    let account: Account

    var body: some ToolbarContent {
        CopilotToolbarButton()
        BellButton(presenter: presenter)
        ToolbarItem(placement: .primaryAction) {
            NewMenu(dir: "/", files: files, presenter: presenter, mayCreate: true)
        }
        #if os(iOS)
        SettingsButton(shown: $settingsShown, account: account)
        #endif
    }
}

/// Hearth's notifications (the web's bell): the unread count as its mark;
/// a tap shows the list.
struct BellButton: ToolbarContent {
    let presenter: Presenter
    @Environment(AppModel.self) private var app

    var body: some ToolbarContent {
        if let bell = app.bell {
            ToolbarItem(placement: .primaryAction) {
                Button { presenter.notificationsShown = true } label: {
                    Label { Text("Notifications") } icon: { Image("ic_notifications") }
                }
                .badge(Int(bell.unread))
                .accessibilityIdentifier("bell.open")
            }
        }
    }
}

/// Notes' New in the bar (the compose glyph, Notes' own), in the spot
/// Home's and Files' "+" take: the last before the account (NotesList's
/// bar).
struct NewNoteButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Label { Text("New note") } icon: { Image("ic_compose") }
        }
        .accessibilityIdentifier("notes.new")
    }
}

/// Notes' Quick capture: its sheet (words or a link, photos, the camera,
/// a voice note), saved as a page in Quick Notes. In Notes' bar beside
/// New note (also in Files' New menu).
struct QuickCaptureButton: View {
    let notes: NotesModel
    @State private var capturing = false

    var body: some View {
        Button { capturing = true } label: {
            Label { Text("Quick capture") } icon: { Image("ic_note_quick") }
        }
        .accessibilityIdentifier("notes.capture")
        .sheet(isPresented: $capturing) {
            CaptureView(full: true, save: { draft in
                notes.capture(draft)
                capturing = false
            }, cancel: { capturing = false })
        }
    }
}

/// Files' bar, in one order: Transfers while there are any, the "⋯" sort
/// menu, New ("+", where things can be made) and the account last, so New
/// stands in the same spot on Home, Files and Notes (phones and iPad).
struct FilesToolbar: ToolbarContent {
    let files: FilesModel
    let presenter: Presenter
    /// The folder New makes things in; nil for a place (Recent, Shared...).
    let dir: String?
    /// Whose sort the menu changes.
    let place: Place
    @Binding var settingsShown: Bool
    let account: Account

    var body: some ToolbarContent {
        TransfersButton(model: files.transfers, presenter: presenter)
        // The trash has Hearth's order (newest first): its "⋯" holds Empty
        // Trash instead, while there is something in it.
        if place != .trash {
            ToolbarItem(placement: .primaryAction) { SortMenu(files: files, place: place) }
        } else if !files.trash.items.isEmpty {
            ToolbarItem(placement: .primaryAction) { TrashMenu(trash: files.trash) }
        }
        if let dir {
            ToolbarItem(placement: .primaryAction) {
                NewMenu(dir: dir, files: files, presenter: presenter, mayCreate: dir == "/" || files.mayCreate(in: dir))
            }
        }
        #if os(iOS)
        SettingsButton(shown: $settingsShown, account: account)
        #endif
    }
}

/// Transfers, with a mark while something needs the person.
/// The presenter is handed in: toolbar items are drawn by the window's
/// toolbar on the Mac, outside the stack's environment.
struct TransfersButton: ToolbarContent {
    let model: TransfersModel
    let presenter: Presenter

    var body: some ToolbarContent {
        // Only once something has been sent or fetched this session: an
        // arrows button on every bar, with nothing behind it, was noise.
        if !model.items.isEmpty {
            ToolbarItem(placement: .primaryAction) { button }
        }
    }

    private var button: some View {
        Button { presenter.transfersShown = true } label: {
            Label("Transfers", systemImage: model.needsAttention ? "exclamationmark.arrow.triangle.2.circlepath"
                : "arrow.up.arrow.down")
        }
        .badge(model.active)
        .accessibilityIdentifier("transfers.open")
    }
}

/// A folder pushed over the Files stack, searchable on its own: its query
/// starts empty, so opening a folder from search results shows that folder.
struct PushedFolder: View {
    let path: String
    let files: FilesModel
    let presenter: Presenter
    @Binding var settingsShown: Bool
    let account: Account
    @Environment(\.colours) private var colours
    @State private var query = ""

    var body: some View {
        FolderView(folder: files.folder(path), files: files, presenter: presenter, ownToolbar: false)
            .overlay {
                if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    SearchResults(search: files.search, files: files, presenter: presenter)
                        .background(Color(colours.page))
                }
            }
            .modifier(Searching(query: $query, files: files))
            .toolbar {
                FilesToolbar(files: files, presenter: presenter, dir: path, place: .myFiles,
                             settingsShown: $settingsShown, account: account)
            }
    }
}
