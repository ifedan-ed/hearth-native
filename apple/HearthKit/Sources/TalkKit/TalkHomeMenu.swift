// The menu of Hearth Talk's icon held on the Home Screen: New chat, always
// there (the app's Info.plist lists it), and the newest chats by name,
// put there by the running app and removed at sign-out and by the wipe.
// A chat shows its name and never its words, as the notifications of new
// messages do, and only while the phone lets notifications show theirs.
// The system's side is SharedUI/HomeScreenMenu.swift.

import Foundation
import HearthKit

public enum TalkHomeMenu {
    /// Info.plist's (TalkHomeMenuTests holds the two together).
    public static let newChat = "com.danvics.hearth.talk.new-chat"
    static let openChat = "com.danvics.hearth.talk.open-chat"

    /// How many chats: the system shows four items in all, New chat first.
    static let most = 3

    /// A chat in the menu.
    public struct Entry: Equatable, Sendable {
        public let id: Int64
        public let name: String
    }

    /// What a picked item asks for.
    public enum Ask: Equatable, Sendable {
        case newChat
        case chat(Int64)
    }

    /// The chats with the newest messages, newest first and pinned or
    /// not; one with no message yet is left out.
    public static func newest(_ chats: [Chat]) -> [Entry] {
        chats.filter { $0.lastAtMs > 0 && !$0.name.isEmpty }.sorted { $0.lastAtMs > $1.lastAtMs }.prefix(most)
            .map { Entry(id: $0.id, name: $0.name) }
    }

    /// The items for `entries`; none where the person has the phone hide
    /// what notifications say (`namesShown` false).
    public static func items(_ entries: [Entry], namesShown: Bool) -> [HomeMenuItem] {
        guard namesShown else { return [] }
        return entries.map { HomeMenuItem(type: openChat, title: $0.name, icon: "ic_chat", value: String($0.id)) }
    }

    public static func ask(_ item: HomeMenuItem) -> Ask? {
        switch item.type {
        case newChat: .newChat
        case openChat: item.value.flatMap(Int64.init).map(Ask.chat)
        default: nil
        }
    }
}
