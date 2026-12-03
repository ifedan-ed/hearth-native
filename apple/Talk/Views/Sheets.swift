// The smaller screens: forwarding a message to other chats, the Calls tab,
// search, Settings, and unlocking Talk with a passkey.

import HearthCore
import HearthKit
import SwiftUI
import TalkKit
import UIKit

/// Forward: the chats, several chosen, then Send.
struct ForwardSheet: View {
    let send: ([Int64]) -> Void
    @Environment(TalkAppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var chosen: Set<Int64> = []

    var body: some View {
        NavigationStack {
            List((try? app.talk?.rooms()) ?? [], selection: $chosen) { chat in
                HStack(spacing: 12) {
                    ChatAvatar(chat: chat, size: 40)
                    Text(chat.name).lineLimit(1)
                }
                .tag(chat.id)
                .accessibilityIdentifier("forward.\(chat.name)")
            }
            .environment(\.editMode, .constant(.active))
            .navigationTitle("Forward")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Send") { send(Array(chosen)) }
                        .disabled(chosen.isEmpty)
                        .accessibilityIdentifier("forward.send")
                }
            }
        }
    }
}

/// Calls: the chats with a call going on, each with Join. Hearth keeps no
/// call history the apps can read yet; the phone's own Recents list the
/// calls made and taken (CallKit).
struct CallsView: View {
    @Environment(TalkAppModel.self) private var app
    @Environment(\.calls) private var calls

    var body: some View {
        let live = ((try? app.talk?.rooms()) ?? []).filter { $0.call?.active == true }
        List(live) { chat in
            HStack(spacing: 14) {
                ChatAvatar(chat: chat, size: 50)
                Text(chat.name).font(.body.weight(.semibold)).lineLimit(1)
                Spacer()
                Button { calls?.start(roomId: chat.id, title: chat.name, video: chat.call?.video ?? false) } label: {
                    HearthIcon(name: chat.call?.video == true ? "ic_video" : "ic_call", size: 22)
                }
                .accessibilityLabel("Join")
            }
            .listRowSeparator(.hidden)
        }
        .listStyle(.plain)
        .overlay {
            if live.isEmpty {
                VStack(spacing: 12) {
                    HearthIcon(name: "ic_calls", size: 48).foregroundStyle(.secondary)
                    Text("No calls").foregroundStyle(.secondary)
                }
            }
        }
        .navigationTitle("Calls")
        .accessibilityIdentifier("calls")
    }
}

/// Search: the tab bar's search tab, over the chats' names and messages.
struct SearchView: View {
    let list: ChatListModel
    @Binding var selection: Int64?
    @State private var query = ""

    var body: some View {
        List {
            ForEach(query.isEmpty ? [] : list.rows) { row in
                Button { selection = row.id } label: { ChatRowView(row: row) }
                    .buttonStyle(.plain)
                    .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .navigationTitle("Search")
        .searchable(text: $query, prompt: "Search")
        .onChange(of: query) { list.query = query }
        .onDisappear { list.query = "" }
        .accessibilityIdentifier("search")
    }
}

/// Settings: the account, notifications, Hearth (the other app), sign out.
struct SettingsView: View {
    @Environment(TalkAppModel.self) private var app
    @Environment(\.openURL) private var openURL
    @Environment(\.colours) private var colours
    @State private var confirming = false

    var body: some View {
        Form {
            if let account = app.session.account {
                Section {
                    HStack(spacing: 14) {
                        Initial(name: account.displayName, tone: Initials.tone(id: account.userId), size: 56)
                            .clipShape(Circle())
                        VStack(alignment: .leading, spacing: 2) {
                            Text(account.displayName).font(.headline)
                            Text(account.username).font(.subheadline).foregroundStyle(.secondary)
                        }
                    }
                    .padding(.vertical, 4)
                    .accessibilityIdentifier("settings.account")
                }
            }
            Section {
                Button { openNotifications() } label: {
                    Label { Text("Notifications").foregroundStyle(.primary) } icon: { HearthIcon(name: "ic_notifications") }
                }
                .accessibilityIdentifier("settings.notifications")
                Button { openHearth() } label: {
                    Label { Text("Hearth").foregroundStyle(.primary) } icon: { HearthIcon(name: "ic_open") }
                }
                .accessibilityIdentifier("settings.hearth")
            }
            Section {
                Button(role: .destructive) { confirming = true } label: {
                    Label { Text("Sign out") } icon: { HearthIcon(name: "ic_logout") }
                }
                .foregroundStyle(Color(colours.danger))
                .accessibilityIdentifier("settings.signout")
            }
        }
        .navigationTitle("Settings")
        .confirmationDialog("Sign out of Hearth and Hearth Talk?", isPresented: $confirming, titleVisibility: .visible) {
            Button("Sign out", role: .destructive) { Task { await app.session.signOut() } }
                .accessibilityIdentifier("settings.signout.confirm")
        }
        .accessibilityIdentifier("settings")
    }

    /// The system's notification settings for this app.
    private func openNotifications() {
        if let url = URL(string: UIApplication.openNotificationSettingsURLString) { openURL(url) }
    }

    /// Hearth itself, or its App Store page when it is not installed.
    private func openHearth() {
        guard let app = URL(string: "hearth:///"), let store = URL(string: "https://apps.apple.com/app/id\(HearthStore.appleId)") else { return }
        openURL(app) { opened in
            if !opened { openURL(store) }
        }
    }
}

/// Hearth's App Store listing (the app opens it when Hearth is missing).
enum HearthStore {
    /// Hearth's Apple ID in App Store Connect (Info.plist, HearthStoreId).
    static var appleId: String { Bundle.main.object(forInfoDictionaryKey: "HearthStoreId") as? String ?? "" }
}

/// Talk's messages cannot be read on this device yet: the passkey that
/// holds the key unlocks them.
struct UnlockView: View {
    @Environment(TalkAppModel.self) private var app

    var body: some View {
        VStack(spacing: 16) {
            HearthIcon(name: "ic_key", size: 48).foregroundStyle(.secondary)
            Button("Unlock with passkey") { Task { await TalkPasskeys.unlock(app) } }
                .buttonStyle(.borderedProminent)
                .accessibilityIdentifier("unlock.passkey")
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .accessibilityIdentifier("unlock")
    }
}

/// New chat: people on this Hearth, searched by name; one opens the chat
/// with them (made when there is none).
struct NewChatSheet: View {
    let opened: (Int64) -> Void
    @Environment(TalkAppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var people: [Person] = []

    var body: some View {
        NavigationStack {
            List(people, id: \.userId) { person in
                Button { Task { await open(person) } } label: {
                    HStack(spacing: 12) {
                        Initial(name: person.name, tone: Initials.tone(id: person.userId), size: 40).clipShape(Circle())
                        VStack(alignment: .leading, spacing: 1) {
                            Text(person.name).foregroundStyle(.primary)
                            Text(person.username).font(.subheadline).foregroundStyle(.secondary)
                        }
                    }
                }
                .accessibilityIdentifier("person.\(person.username)")
            }
            .listStyle(.plain)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
            .navigationTitle("New chat")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            .task(id: query) {
                // A short pause so each letter does not ask Hearth.
                try? await Task.sleep(for: .milliseconds(250))
                people = (try? await app.talk?.people(query: query)) ?? []
            }
        }
        .accessibilityIdentifier("newchat")
    }

    private func open(_ person: Person) async {
        do {
            guard let id = try await app.talk?.openDirect(userId: person.userId) else { return }
            opened(id)
        } catch {
            app.failed(error)
        }
    }
}
