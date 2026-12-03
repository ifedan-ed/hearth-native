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
    /// VoIP push (nil in a test build's sample chats).
    let push: VoipPush?
    @Environment(TalkAppModel.self) private var app
    @Environment(\.openURL) private var openURL

    var body: some View {
        let colours = HearthColours(primary: app.session.account?.primary ?? "")
        Group {
            if app.session.account == nil {
                SignInView(model: app.session.signIn, origin: origin, title: "Hearth Talk", handoff: handoffOffer)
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
        // Hearth's app returned the handoff's code (AppHandoff).
        .onOpenURL { url in
            #if HEARTH_TEST_SEAMS
            // A test hands a VoIP push's payload in (the simulator gets no
            // PushKit pushes): read as PushKit's would be.
            if url.scheme == AppHandoff.talkScheme, url.host == "test-push",
               let payload = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems?.first(where: { $0.name == "payload" })?.value {
                push?.handle(payload: payload)
                return
            }
            #endif
            guard let code = AppHandoff.code(in: url), app.session.account == nil else { return }
            Task { await app.session.signIn.handoff(code: code) }
        }
    }
}

extension TalkRootView {
    /// "Continue as <name>" when Hearth's app is installed and signed in
    /// here (its name in the App Group; never its token).
    fileprivate var handoffOffer: HandoffOffer? {
        guard let name = GroupStore.get(AppHandoff.nameKey), !name.isEmpty,
              UIApplication.shared.canOpenURL(AppHandoff.request) else { return nil }
        return HandoffOffer(name: name) { openURL(AppHandoff.request) }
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
    @Environment(\.horizontalSizeClass) private var width
    @State private var tab: Place = .chats
    /// The open chat (iPhone: pushed; iPad: the detail).
    @State private var open: Int64?
    @State private var starting = false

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
        .sheet(isPresented: $starting) {
            NewChatSheet { id in
                starting = false
                open = id
            }
        }
    }

    /// The list and the open chat: pushed on a phone, side by side on iPad.
    @ViewBuilder private var chats: some View {
        if width == .regular {
            NavigationSplitView {
                ChatListView(list: list, selection: $open)
                    .navigationTitle("Chats")
                    .toolbar { listToolbar }
            } detail: {
                if let open {
                    NavigationStack { ChatScreen(roomId: open).id(open) }
                } else {
                    // No chat open: the chat's ground with the muted mark.
                    HearthIcon(name: "ic_chats", size: 48)
                        .foregroundStyle(.tertiary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(TalkTheme.ground.ignoresSafeArea())
                }
            }
        } else {
            NavigationStack {
                ChatListView(list: list, selection: Binding(get: { nil }, set: { open = $0 }))
                    .navigationTitle("Chats")
                    .toolbar { listToolbar }
                    .navigationDestination(item: $open) { id in ChatScreen(roomId: id) }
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

/// A chat opened by its id: its model is made once the screen appears
/// (the app model keeps the open chat for the live stream).
struct ChatScreen: View {
    let roomId: Int64
    @Environment(TalkAppModel.self) private var app
    @State private var model: ChatModel?

    var body: some View {
        Group {
            if let model { ChatView(chat: model) } else { TalkTheme.page }
        }
        .onAppear { if model == nil { model = app.open(chat: roomId) } }
    }
}
