// Send to: the chat for what another app shared to Talk (SharesModel), a
// full page over the places. The chats with their search; words or a link
// alone go into the chosen chat's field, files are asked about once, as
// they go when the chat is chosen.

import HearthKit
import ShareKit
import SwiftUI
import TalkKit
import UIKit

struct SendToView: View {
    let share: WaitingShare
    @Environment(TalkAppModel.self) private var app
    @State private var query = ""
    /// The chat the question is about.
    @State private var asking: Chat?

    var body: some View {
        NavigationStack {
            List(chats) { chat in
                Button { choose(chat) } label: {
                    ChatChoice(chat: chat).frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .listRowSeparator(.hidden)
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier(ChatChoice.identifier(chat, in: "sendto"))
            }
            .listStyle(.plain)
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search chats")
            .navigationTitle("Send to")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { app.shares.cancel() }.accessibilityIdentifier("sendto.cancel")
                }
            }
            .alert(asking.map { share.question($0.name) } ?? "", isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }),
                   presenting: asking) { chat in
                Button("Cancel", role: .cancel) {}
                Button("Send") { send(chat) }
            }
        }
        .background(TalkTheme.page.ignoresSafeArea())
        // The keyboard of the chat underneath goes with it.
        .onAppear { UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil) }
    }

    /// The chats in the list's order, or those the search finds. Read from
    /// Talk, so the list's own search stays as it is; reading the list too
    /// draws them again as chats come in (a first sign-in).
    private var chats: [Chat] {
        _ = app.list.map { ($0.pinned, $0.rows) }
        let searching = !query.trimmingCharacters(in: .whitespaces).isEmpty
        let found = (try? searching ? app.talk?.searchRooms(query: query) : app.talk?.rooms()) ?? []
        return searching ? found : found.filter(\.pinned) + found.filter { !$0.pinned }
    }

    private func choose(_ chat: Chat) {
        if share.files.isEmpty { send(chat) } else { asking = chat }
    }

    private func send(_ chat: Chat) {
        Task { await app.sendShared(to: chat.id) }
    }
}

/// A chat to choose, here and in Forward: photo, name, and the kind's mark
/// where the chat list has it.
struct ChatChoice: View {
    let chat: Chat

    var body: some View {
        HStack(spacing: 12) {
            ChatAvatar(chat: chat, size: 40)
            Text(chat.name).lineLimit(1)
            KindMark(chat: chat)
        }
    }

    /// The row's name for tests and tools: the chat list's, with `place`
    /// for its "chat".
    static func identifier(_ chat: Chat, in place: String) -> String {
        place + ChatListView.identifier(chat).dropFirst("chat".count)
    }
}
