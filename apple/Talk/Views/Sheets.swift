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
        // The list is read again at every change of a call, and with it
        // this: read from Talk alone, a call begun or over with the tab
        // open did not show.
        let live = app.list.map { ($0.pinned + $0.rows).map(\.chat).filter { $0.call?.active == true } } ?? []
        List(live) { chat in
            HStack(spacing: 14) {
                ChatAvatar(chat: chat, size: 50)
                Text(chat.name).font(.body.weight(.semibold)).lineLimit(1)
                Spacer()
                Button { calls?.start(roomId: chat.id, title: chat.name, video: chat.call?.video ?? false, joining: chat.call?.id) } label: {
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
                @Bindable var app = app
                Toggle("Link previews", isOn: $app.makesLinkPreviews)
                    .accessibilityIdentifier("settings.previews")
                if app.canTranscribe {
                    Toggle("Transcribe voice notes", isOn: $app.transcribesVoiceNotes)
                        .accessibilityIdentifier("settings.transcribe")
                }
            }
            // Which build this is, as Hearth Talk for Android says it.
            Section {
                LabeledContent("Version", value: "\(Device.version) (\(Device.build))")
                    .accessibilityIdentifier("settings.version")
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
/// holds the key unlocks them. Its secret comes only to an app the
/// passkey's domain is one of, and the browser never hands it on; on any
/// other server the person is told so, with Talk on the web, where the same
/// passkey opens it, and Sign out.
struct UnlockView: View {
    let origin: URL
    @Environment(TalkAppModel.self) private var app
    @Environment(\.openURL) private var openURL

    private var here: Bool {
        ServerAddress.origin(origin.absoluteString).map { LaunchSettings.passkeyServers.contains($0) } ?? false
    }

    var body: some View {
        VStack(spacing: 16) {
            HearthIcon(name: "ic_key", size: 48).foregroundStyle(.secondary)
            if here {
                Button("Unlock with passkey") { Task { await TalkPasskeys.unlock(app) } }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("unlock.passkey")
            } else {
                Text("On this server your passkey opens Talk only in the browser")
                    .multilineTextAlignment(.center)
                Button("Open in the browser") { openURL(origin.appending(path: "talk")) }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("unlock.browser")
            }
            Button("Sign out") { Task { await app.session.signOut() } }
                .accessibilityIdentifier("unlock.signout")
        }
        .padding()
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// New chat: the kind (Encrypted unless Standard is picked), New group,
/// and people on this Hearth searched by name; one opens the chat with
/// them (made when there is none; one that exists keeps its kind).
struct NewChatSheet: View {
    let opened: (Int64) -> Void
    @Environment(TalkAppModel.self) private var app
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var people: [Person] = []
    /// A one-to-one chat is Encrypted unless the person picks Standard.
    @State private var standard = false

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Button {
                        Task {
                            do {
                                if let id = try await app.talk?.savedMessages() { opened(id) }
                            } catch {
                                app.failed(error)
                            }
                        }
                    } label: {
                        Label { Text("Saved Messages") } icon: { HearthIcon(name: "ic_lock", size: 22) }
                    }
                    .accessibilityIdentifier("chat.savedMessages")
                    KindPicker(standard: $standard)
                        .listRowSeparator(.hidden)
                    NavigationLink {
                        NewGroupView(opened: opened)
                    } label: {
                        Label { Text("New group") } icon: { HearthIcon(name: "ic_people_add", size: 22) }
                    }
                    .accessibilityIdentifier("chat.newGroup")
                }
                Section {
                    ForEach(people, id: \.userId) { person in
                        Button { Task { await open(person) } } label: { PersonRow(person: person) }
                            .accessibilityIdentifier("person.\(person.username)")
                    }
                }
            }
            .listStyle(.plain)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
            .navigationTitle("New chat")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
            .task(id: query) { if let found = await PeopleSearch.find(query, in: app) { people = found } }
        }
    }

    private func open(_ person: Person) async {
        do {
            guard let id = try await app.talk?.openDirect(userId: person.userId, standard: standard) else { return }
            opened(id)
        } catch {
            app.failed(error)
        }
    }
}

/// New group: a name, the kind (Standard unless Encrypted is picked) and
/// the people, ticked from Hearth's people search; Create makes it.
struct NewGroupView: View {
    let opened: (Int64) -> Void
    @Environment(TalkAppModel.self) private var app
    @State private var name = ""
    @State private var query = ""
    @State private var found: [Person] = []
    @State private var picked: [Person] = []
    /// A group is Standard unless the person picks Encrypted.
    @State private var standard = true
    @State private var making = false

    var body: some View {
        List {
            Section {
                TextField("Group name", text: $name)
                    .accessibilityIdentifier("group.name")
                KindPicker(standard: $standard)
                    .listRowSeparator(.hidden)
            }
            Section {
                // Those ticked stay at the top while the search changes.
                ForEach(picked + found.filter { p in !picked.contains { $0.userId == p.userId } }, id: \.userId) { person in
                    let on = picked.contains { $0.userId == person.userId }
                    Button { toggle(person) } label: {
                        HStack(spacing: 12) {
                            PersonRow(person: person)
                            Spacer(minLength: 0)
                            HearthIcon(name: on ? "ic_selected" : "ic_unselected", size: 22)
                                .foregroundStyle(on ? AnyShapeStyle(TintShapeStyle.tint) : AnyShapeStyle(.secondary))
                        }
                    }
                    .accessibilityAddTraits(on ? .isSelected : [])
                    .accessibilityIdentifier("pick.\(person.username)")
                }
            }
        }
        .listStyle(.plain)
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
        // Create stays in view while people are searched: on iPhone the
        // search otherwise takes the bar, and Create showed only after
        // the search was closed.
        .searchPresentationToolbarBehavior(.avoidHidingContent)
        .navigationTitle("New group")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Create") { Task { await create() } }
                    .disabled(picked.isEmpty || making)
                    .accessibilityIdentifier("group.create")
            }
        }
        .task(id: query) { if let people = await PeopleSearch.find(query, in: app) { found = people } }
    }

    private func toggle(_ person: Person) {
        if let i = picked.firstIndex(where: { $0.userId == person.userId }) {
            picked.remove(at: i)
        } else {
            picked.append(person)
        }
    }

    private func create() async {
        making = true
        defer { making = false }
        do {
            let title = name.trimmingCharacters(in: .whitespacesAndNewlines)
            guard let id = try await app.talk?.createGroup(name: title, userIds: picked.map(\.userId), standard: standard)
            else { return }
            opened(id)
        } catch {
            app.failed(error)
        }
    }
}

/// The room's kind, chosen when it is made and fixed after: Encrypted
/// (sealed on the members' devices) or Standard (Hearth can read it).
struct KindPicker: View {
    @Binding var standard: Bool

    var body: some View {
        Picker("Kind", selection: $standard) {
            Label { Text("Encrypted") } icon: { Image("ic_lock").renderingMode(.template) }.tag(false)
            Label { Text("Standard") } icon: { Image("ic_lock_open").renderingMode(.template) }.tag(true)
        }
        .pickerStyle(.segmented)
        .labelsHidden()
        .accessibilityIdentifier("chat.kind")
    }
}

/// A person in the new chat's lists: their initials, name and username.
struct PersonRow: View {
    let person: Person

    var body: some View {
        HStack(spacing: 12) {
            Initial(name: person.name, tone: Initials.tone(id: person.userId), size: 40).clipShape(Circle())
            VStack(alignment: .leading, spacing: 1) {
                Text(person.name).foregroundStyle(.primary)
                Text(person.username).font(.subheadline).foregroundStyle(.secondary)
            }
        }
    }
}

/// Hearth's people search as the new chat's lists ask it: after a short
/// pause, so each letter does not ask Hearth; none found on an error, nil
/// when a newer search replaced this one (the list keeps what it shows).
enum PeopleSearch {
    @MainActor
    static func find(_ query: String, in app: TalkAppModel) async -> [Person]? {
        try? await Task.sleep(for: .milliseconds(250))
        guard !Task.isCancelled else { return nil }
        return (try? await app.talk?.people(query: query)) ?? []
    }
}
