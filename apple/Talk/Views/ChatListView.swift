// The chat list (direction B): the large title "Chats", the pinned chats
// as a row of large round photos, then the other chats as roomy rows with
// no dividers. Swipes: pin (towards the end), mute and read (towards the
// start); touch and hold: Pin, Mute, Read, Leave. The search is the tab
// bar's own search tab (SearchView).

import HearthKit
import SwiftUI
import TalkKit

struct ChatListView: View {
    let list: ChatListModel
    /// The chat chosen (pushed on iPhone, the detail on iPad).
    @Binding var selection: Int64?
    @Environment(\.colours) private var colours
    /// The group whose Leave waits to be confirmed.
    @State private var leaving: Chat?
    /// The chat whose Delete waits to be confirmed.
    @State private var deleting: Chat?

    /// Deletes the chat, which closes when it is the one open.
    private func delete(_ chat: Chat, forEveryone: Bool) {
        Task {
            await list.delete(chat, forEveryone: forEveryone)
            if selection == chat.id && list.notDeleted == nil { selection = nil }
        }
    }

    var body: some View {
        // The list clears its choice as the wide frame is taken down (the
        // phone closed): the open chat stays.
        List(selection: Binding(get: { selection }, set: { if let id = $0 { selection = id } })) {
            if !list.pinned.isEmpty {
                PinnedRow(rows: list.pinned, list: list, leaving: $leaving, deleting: $deleting) { selection = $0 }
                    .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 12, trailing: 16))
                    .listRowSeparator(.hidden)
                    .listRowBackground(Color.clear)
            }
            ForEach(list.rows) { row in
                ChatRowView(row: row)
                    // The split view supplies white text for a selected
                    // row. Our own selection fill stays pale in light mode.
                    .foregroundStyle(Color(colours.text))
                    .tag(row.id)
                    .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 20))
                    .listRowSeparator(.hidden)
                    .listRowBackground(selection == row.id ? Color(colours.fill) : Color.clear)
                    .swipeActions(edge: .leading) {
                        Button { Task { await list.togglePinned(row.chat) } } label: {
                            Label(row.chat.pinned ? "Unpin" : "Pin", image: row.chat.pinned ? "ic_pin_off" : "ic_pin")
                        }
                        .tint(Color(colours.accent))
                    }
                    .swipeActions(edge: .trailing) {
                        Button { Task { await list.toggleMuted(row.chat) } } label: {
                            Label(row.chat.muted ? "Unmute" : "Mute", image: row.chat.muted ? "ic_unmute" : "ic_mute")
                        }
                        .tint(.gray)
                        if row.chat.unread > 0 {
                            Button { Task { await list.markRead(row.chat) } } label: { Label("Read", image: "ic_mark_read") }
                                .tint(Color(colours.accent))
                        }
                    }
                    // One element per row (an identifier on the row's
                    // container would name each of its parts instead).
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier(Self.identifier(row.chat))
                    .contextMenu { ChatMenu(chat: row.chat, list: list, leaving: $leaving, deleting: $deleting) }
            }
        }
        .confirmationDialog(leaving.map { "Leave \($0.name)?" } ?? "", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                            titleVisibility: .visible, presenting: leaving) { chat in
            Button("Leave", role: .destructive) { Task { await list.leave(chat) } }
                .accessibilityIdentifier("chat.leave.confirm")
        }
        .confirmationDialog(deleting.map { "Delete \($0.name)?" } ?? "", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                            titleVisibility: .visible, presenting: deleting) { chat in
            if chat.owner {
                Button("Delete for everyone", role: .destructive) { delete(chat, forEveryone: true) }
                    .accessibilityIdentifier("chat.delete.everyone")
            }
            Button("Delete for me", role: .destructive) { delete(chat, forEveryone: false) }
                .accessibilityIdentifier("chat.delete.me")
        }
        .alert(list.notDeleted ?? "", isPresented: Binding(get: { list.notDeleted != nil }, set: { if !$0 { list.notDeleted = nil } })) {}
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(TalkTheme.page)
        .refreshable { await list.refresh() }
        .overlay {
            if list.pinned.isEmpty && list.rows.isEmpty {
                VStack(spacing: 12) {
                    HearthIcon(name: "ic_chats", size: 48).foregroundStyle(.secondary)
                    Text("No chats").foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("chats.empty")
            }
        }
        .accessibilityIdentifier("chats")
    }

    /// A row's name for tests and tools: "chat.<name>"; of two direct chats
    /// with one person, the Encrypted one's is "chat.<name>.encrypted" (the
    /// Standard one keeps the plain name).
    static func identifier(_ chat: Chat) -> String {
        chat.twin && !chat.standard ? "chat.\(chat.name).encrypted" : "chat.\(chat.name)"
    }
}

/// The pinned chats: large round photos with the name under, the unread
/// count on the photo's shoulder. The photos grow with the text size up to
/// 1.4 times; when three no longer fit (the accessibility sizes) the row
/// scrolls sideways.
///
/// Each is a menu button (tap opens the chat, touch and hold its menu), not
/// a button with a context menu: the pins share one row of the list, and a
/// List opens a row's first context menu wherever the row is held, so every
/// pin showed, muted and left the first one's chat.
struct PinnedRow: View {
    let rows: [ChatRow]
    let list: ChatListModel
    @Binding var leaving: Chat?
    @Binding var deleting: Chat?
    let open: (Int64) -> Void
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 84
    @Environment(\.dynamicTypeSize) private var typeSize

    private var size: CGFloat { min(scaled, 84 * 1.4) }

    var body: some View {
        if typeSize.isAccessibilitySize {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(alignment: .top, spacing: 16) { pins(width: size + 16) }
            }
        } else {
            HStack(alignment: .top, spacing: 0) { pins(width: nil) }
        }
    }

    /// The pins: spread evenly, or `width` each in the scrolling row.
    private func pins(width: CGFloat?) -> some View {
        ForEach(rows) { row in
            Menu {
                ChatMenu(chat: row.chat, list: list, leaving: $leaving, deleting: $deleting)
            } label: {
                VStack(spacing: 8) {
                    ChatAvatar(chat: row.chat, size: size)
                        .overlay(alignment: .topTrailing) {
                            if row.chat.unread > 0 {
                                UnreadBadge(count: row.chat.unread, muted: row.chat.muted, ring: TalkTheme.page)
                                    .offset(x: 2, y: -2)
                            }
                        }
                    Text(row.shortName)
                        .font(.footnote.weight(.medium))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                }
                .frame(width: width)
                .frame(maxWidth: width == nil ? .infinity : nil)
                .contentShape(Rectangle())
            } primaryAction: {
                open(row.id)
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .menuOrder(.fixed)
            .buttonStyle(.plain)
            .accessibilityIdentifier("pinned.\(row.shortName)")
        }
    }
}

/// One chat's row: the round photo, the name and time, the last message
/// and the unread badge or the muted mark. At the accessibility text sizes
/// it stacks: the photo, the name in full, the time with the badge, then
/// the last message on up to two lines.
struct ChatRowView: View {
    let row: ChatRow
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 58
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    /// The photo grows with the text up to 1.5 times.
    private var photo: CGFloat { min(scaled, 58 * 1.5) }

    var body: some View {
        Group {
            if typeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    ChatAvatar(chat: row.chat, size: photo)
                    name
                    HStack(spacing: 8) {
                        time
                        Spacer(minLength: 0)
                        marks
                    }
                    RowLineView(line: row.line, lines: 2, reserves: false)
                }
            } else {
                HStack(spacing: 14) {
                    ChatAvatar(chat: row.chat, size: photo)
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            name.lineLimit(1)
                            Spacer(minLength: 4)
                            time
                        }
                        // Two muted lines of the last message, always two
                        // lines' room, so every row is one height.
                        HStack(alignment: .top, spacing: 8) {
                            RowLineView(line: row.line, lines: 2, reserves: true)
                            Spacer(minLength: 0)
                            marks
                        }
                    }
                }
            }
        }
        .padding(.vertical, 13)
        .contentShape(Rectangle())
    }

    /// The name, and the kind's mark after it: a Standard room's always;
    /// an Encrypted one's when the person also has a Standard chat with
    /// one (two rows of one name, told apart as on the web).
    private var name: some View {
        HStack(spacing: 5) {
            Text(row.chat.name).font(.body.weight(.semibold))
            if row.chat.standard {
                StandardMark()
            } else if row.chat.twin {
                EncryptedMark()
            }
        }
    }

    /// The time never wraps.
    private var time: some View {
        Text(row.time)
            .font(.subheadline.monospacedDigit())
            .foregroundStyle(row.chat.unread > 0 && !row.chat.muted ? Color(colours.accent) : Color(colours.muted))
            .lineLimit(1)
            .fixedSize()
    }

    /// The unread badge, or the muted mark.
    @ViewBuilder private var marks: some View {
        if row.chat.unread > 0 {
            UnreadBadge(count: row.chat.unread, muted: row.chat.muted)
        } else if row.chat.muted {
            HearthIcon(name: "ic_mute", size: 18).foregroundStyle(.tertiary)
        }
    }
}

/// A row's second line: "typing…" in the accent, or the last message with
/// its sender (groups), its kind's icon and one's own ticks.
struct RowLineView: View {
    let line: RowLine
    /// At most this many lines.
    let lines: Int
    /// Room for all of them is kept when the words take fewer.
    let reserves: Bool
    @Environment(\.colours) private var colours
    /// The kind's icon follows the text size (twice at most).
    @ScaledMetric(relativeTo: .callout) private var scaledIcon: CGFloat = 18
    private var icon: CGFloat { min(scaledIcon, 36) }

    var body: some View {
        switch line {
        case .typing(let words):
            Text(words)
                .font(.callout)
                .foregroundStyle(Color(colours.accent))
                .lineLimit(lines, reservesSpace: reserves)
        case .message(let sender, let kind, let text, let status):
            HStack(alignment: .top, spacing: 4) {
                if let status {
                    Ticks(status: status, colour: Color(colours.muted), read: Color(colours.accent), height: icon * 12 / 18)
                }
                if let icon = Self.icon(kind) {
                    HearthIcon(name: icon, size: self.icon).foregroundStyle(Color(colours.muted))
                }
                // A hierarchical secondary style can fade the text again
                // inside a selected row. Apply the muted colour directly.
                (sender.map { Text("\($0): ").foregroundStyle(Color(colours.text)) } ?? Text(""))
                    + Text(text).foregroundStyle(Color(colours.muted))
            }
            .font(.callout)
            .lineLimit(lines, reservesSpace: reserves)
        case .empty:
            EmptyView()
        }
    }

    /// The kind's icon before the words (voice, sticker, file, photo).
    static func icon(_ kind: MessageKind) -> String? {
        switch kind {
        case .voice: "ic_mic"
        case .sticker, .gif, .xkcd: "ic_sticker"
        case .file: "ic_document"
        case .photo, .video: "ic_image"
        case .call: "ic_call"
        default: nil
        }
    }
}

/// Touch and hold on a chat (Maintainer, 2026-12-08: "You can't touch-hold a
/// chat to delete, add to pin etc."): Pin or Unpin, Mute or Unmute, Read
/// when unread, and Leave for a group (a direct chat or Note to self
/// cannot be left: Hearth keeps them).
struct ChatMenu: View {
    let chat: Chat
    let list: ChatListModel
    @Binding var leaving: Chat?
    @Binding var deleting: Chat?

    var body: some View {
        Button { Task { await list.togglePinned(chat) } } label: {
            Label(chat.pinned ? "Unpin" : "Pin", image: chat.pinned ? "ic_pin_off" : "ic_pin")
        }
        Button { Task { await list.toggleMuted(chat) } } label: {
            Label(chat.muted ? "Unmute" : "Mute", image: chat.muted ? "ic_unmute" : "ic_mute")
        }
        if chat.unread > 0 {
            Button { Task { await list.markRead(chat) } } label: { Label("Read", image: "ic_mark_read") }
        }
        if chat.kind == .group {
            Button(role: .destructive) { leaving = chat } label: { Label("Leave", image: "ic_logout") }
        }
        Button(role: .destructive) { deleting = chat } label: { Label("Delete", image: "ic_delete") }
    }
}
