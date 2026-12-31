// Signed out (Hearth's own sign-in, shared) or signed in: on iPhone the
// tab bar (Chats, Calls, Settings) with the search tab beside it, chats
// pushed over the list; on iPad the list beside the open chat. A call
// covers everything.

import HearthKit
import SwiftUI
import TalkKit
import UIKit

struct TalkRootView: View {
    /// The server the core was made with (the Server field's first value).
    let origin: URL
    /// The handoff request "Continue with Hearth" makes (TalkApp takes
    /// its answer).
    let handoffWait: HandoffWait
    @Environment(TalkAppModel.self) private var app
    @Environment(\.openURL) private var openURL

    var body: some View {
        let colours = HearthColours(primary: app.session.account?.primary ?? "")
        Group {
            if app.session.account == nil {
                SignInView(model: app.session.signIn, origin: origin, title: "Hearth Talk", offersPasskeys: false,
                           handoff: HandoffOffer.whenHearthIsHere(wait: handoffWait) { openURL($0) })
            } else if app.keyState == .needsPasskey {
                UnlockView()
            } else if let list = app.list {
                MainView(list: list)
            }
        }
        .tint(Color(colours.accent))
        .environment(\.colours, colours)
        .fullScreenCover(item: Binding(get: { app.call.map { CallBox(call: $0) } }, set: { _ in })) { box in
            CallView(call: box.call)
                .environment(app)
                .environment(\.colours, colours)
        }
        .overlay(alignment: .bottom) {
            if let notice = app.notice {
                Text(notice)
                    .padding(12)
                    .glass(Capsule())
                    .padding(.bottom, 90)
                    .accessibilityIdentifier("notice")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        app.noticeSeen()
                    }
            }
        }
        .task(id: app.session.account?.userId) { await app.openTalk() }
        #if HEARTH_TEST_SEAMS
        // CallKit's last answer, for the UI tests (not drawn).
        .overlay(alignment: .topLeading) {
            if let outcome = CallKitOutcome.shared.last {
                Color.clear.frame(width: 1, height: 1)
                    .accessibilityElement()
                    .accessibilityLabel(outcome)
                    .accessibilityIdentifier("test.callkit")
            }
        }
        #endif
    }
}

/// The call as an item for the full-screen cover.
private struct CallBox: Identifiable {
    let call: CallModel
    var id: ObjectIdentifier { ObjectIdentifier(call) }
}

/// The places: Chats, Calls, Settings, and search.
struct MainView: View {
    let list: ChatListModel
    @Environment(TalkAppModel.self) private var app
    @Environment(\.calls) private var calls
    @Environment(\.horizontalSizeClass) private var width
    @State private var tab: Place = .chats
    /// The open chat (iPhone: pushed; iPad: the detail).
    @State private var open: Int64?
    /// What the open chat's screen holds, above the two frames.
    @State private var places = ChatPlaces()
    @State private var starting = false
    #if HEARTH_TEST_SEAMS
    /// The width a UI test asked for (TestTurn).
    @State private var testWide: Bool?
    #endif

    /// Whether the screen has room for the list beside the chat.
    private var wide: Bool {
        #if HEARTH_TEST_SEAMS
        if let testWide { return testWide }
        #endif
        return width == .regular
    }

    enum Place: Hashable { case chats, calls, settings, search }

    var body: some View {
        TabView(selection: $tab) {
            Tab(value: Place.chats) {
                chats
            } label: {
                Label { Text("Chats") } icon: { Image(tab == .chats ? "ic_chats_on" : "ic_chats") }
            }
            Tab(value: Place.calls) {
                NavigationStack { CallsView() }
            } label: {
                Label { Text("Calls") } icon: { Image(tab == .calls ? "ic_calls_on" : "ic_calls") }
            }
            Tab(value: Place.settings) {
                NavigationStack { SettingsView() }
            } label: {
                Label { Text("Settings") } icon: { Image(tab == .settings ? "ic_settings_on" : "ic_settings") }
            }
            Tab(value: Place.search, role: .search) {
                NavigationStack {
                    SearchView(list: list, selection: Binding(get: { nil }, set: { id in
                        open = id
                        tab = .chats
                    }))
                }
            }
        }
        .tabBarMinimizeBehavior(.never)
        // The two frames are two views, tabs and all (as Hearth's shells):
        // with only the chats changed inside their tab, the new stack often
        // dropped the open chat as the phone closed.
        .id(wide)
        .modifier(ChatSheets(places: places) { open = nil })
        .onChange(of: open) { places.opened(open) }
        #if HEARTH_TEST_SEAMS
        .task {
            guard LaunchSettings.testTurns else { return }
            for await _ in TestTurn.signals() { testWide = !wide }
        }
        #endif
        .accessibilityHidden(app.shares.waiting != nil)
        // Something shared from another app: its chat is chosen first. Laid
        // over the places, not a sheet: a sheet waits for those open below.
        .overlay {
            if let share = app.shares.waiting {
                SendToView(share: share)
                    .id(share.id)
                    .transition(.move(edge: .bottom))
            }
        }
        .animation(.default, value: app.shares.waiting?.id)
        .onAppear { app.shares.look() }
        .onChange(of: app.shares.waiting?.id) { if app.shares.waiting != nil { starting = false } }
        .task { await calls?.askForMicrophone() }
        // A notification's tap: its chat.
        .onChange(of: app.askedChat, initial: true) {
            guard let id = app.askedChat else { return }
            app.askedChat = nil
            tab = .chats
            open = id
        }
        // New chat from the Home Screen's menu.
        .onChange(of: app.asksNewChat, initial: true) {
            guard app.asksNewChat else { return }
            app.asksNewChat = false
            tab = .chats
            starting = true
        }
        .sheet(isPresented: $starting) {
            NewChatSheet { id in
                starting = false
                open = id
            }
        }
    }

    /// The list and the open chat: pushed on a phone, side by side on iPad.
    @ViewBuilder private var chats: some View {
        if wide {
            NavigationSplitView {
                ChatListView(list: list, selection: $open)
                    .navigationTitle("Chats")
                    .toolbar { listToolbar }
            } detail: {
                if let open {
                    NavigationStack { ChatScreen(roomId: open, places: places).id(open) }
                } else {
                    // No chat open: the chat's ground with the muted mark.
                    HearthIcon(name: "ic_chats", size: 48)
                        .foregroundStyle(.tertiary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(TalkTheme.ground.ignoresSafeArea())
                }
            }
        } else {
            ChatsStack(open: $open, places: places) {
                ChatListView(list: list, selection: Binding(get: { nil }, set: { open = $0 }))
                    .navigationTitle("Chats")
                    .toolbar { listToolbar }
            }
        }
    }

    @ToolbarContentBuilder private var listToolbar: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Menu {
                Button { Task { await list.markAllRead() } } label: { Label("Read all", image: "ic_mark_read") }
                    .accessibilityIdentifier("chats.readall")
            } label: {
                Label("More", image: "ic_more")
            }
            .accessibilityIdentifier("chats.more")
        }
        ToolbarItem(placement: .topBarTrailing) {
            Button { starting = true } label: { Label("New chat", image: "ic_compose") }
                .accessibilityIdentifier("chats.new")
        }
    }
}

/// A phone's chats: the list with the open chat pushed over it.
private struct ChatsStack<List: View>: View {
    @Binding var open: Int64?
    let places: ChatPlaces
    @ViewBuilder let list: () -> List

    var body: some View {
        NavigationStack(path: Binding(get: { open.map { [$0] } ?? [] }, set: { open = $0.last })) {
            list()
                // B's chat has no tab bar: the composer is the foot.
                .navigationDestination(for: Int64.self) { id in
                    ChatScreen(roomId: id, places: places).id(id).toolbar(.hidden, for: .tabBar)
                }
        }
    }
}

/// A chat opened by its id: its model is made once the screen appears
/// (the app model keeps the open chat for the live stream).
struct ChatScreen: View {
    let roomId: Int64
    let places: ChatPlaces
    @Environment(TalkAppModel.self) private var app
    @State private var place: ChatPlace?

    var body: some View {
        Group {
            if let place, let model = place.model { ChatView(chat: model, place: place) } else { TalkTheme.page }
        }
        .onAppear {
            let place = place ?? places.place(roomId)
            place.model = app.open(chat: roomId, resuming: place.model)
            // A microphone still held as the frame changed has lost its
            // finger: the recording goes on locked.
            if self.place == nil, place.recorder.recording { place.locked = true }
            self.place = place
        }
    }
}

extension HandoffOffer {
    /// "Continue with Hearth" when Hearth's app is on this device (it
    /// answers its URL scheme): the tap asks it for the sign-in with a new
    /// request, whose answer `wait` then takes (TalkApp's onOpenURL).
    @MainActor
    static func whenHearthIsHere(wait: HandoffWait, open: @escaping (URL) -> Void) -> HandoffOffer? {
        guard let hearth = URL(string: "\(AppHandoff.hearthScheme):///"), UIApplication.shared.canOpenURL(hearth) else { return nil }
        return HandoffOffer { open(wait.ask()) }
    }
}
