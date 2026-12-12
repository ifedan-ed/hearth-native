// The chat list (the Telegram-style look, approved 2026-12-12): the
// pinned chats first on a faintly shaded ground with a pin, then the
// others; each row the round photo (a green dot while the person is
// online), the name with a muted mark, the time with one's own ticks, two
// lines of the last message ("typing…" in the accent) and the unread
// badge (grey when muted); hairlines between rows from the name on. Swipes: pin (towards the end), mute and read (towards the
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

    var body: some View {
        List(selection: $selection) {
            ForEach(list.pinned + list.rows) { row in
                ChatRowView(row: row)
                    .tag(row.id)
                    .listRowInsets(EdgeInsets(top: 0, leading: 12, bottom: 0, trailing: 16))
                    .listRowSeparatorTint(TalkTheme.hair)
                    .alignmentGuide(.listRowSeparatorLeading) { d in d[.leading] + ChatRowView.textStart }
                    .listRowBackground(selection == row.id ? Color(colours.fill) : (row.chat.pinned ? TalkTheme.pinnedRow : Color.clear))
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
                    .contextMenu { ChatMenu(chat: row.chat, list: list, leaving: $leaving) }
            }
        }
        .confirmationDialog(leaving.map { "Leave \($0.name)?" } ?? "", isPresented: Binding(get: { leaving != nil }, set: { if !$0 { leaving = nil } }),
                            titleVisibility: .visible, presenting: leaving) { chat in
            Button("Leave", role: .destructive) { Task { await list.leave(chat) } }
                .accessibilityIdentifier("chat.leave.confirm")
        }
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

/// One chat's row (the Telegram-style look): the round photo with a green
/// dot while the person is online, the name with a muted mark, the time
/// with one's own ticks before it, two lines of the last message, and the
/// unread badge (grey when muted) or a pinned chat's pin. At the
/// accessibility text sizes it stacks: the photo, the name in full, the
/// time with the badge, then the last message on up to two lines.
struct ChatRowView: View {
    let row: ChatRow
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 60
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    /// Where the words start: the photo and its gap (the hairline's start).
    static let textStart: CGFloat = 60 + 12

    /// The photo grows with the text up to 1.5 times.
    private var photo: CGFloat { min(scaled, 60 * 1.5) }

    var body: some View {
        Group {
            if typeSize.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 6) {
                    avatar
                    name
                    HStack(spacing: 8) {
                        time
                        Spacer(minLength: 0)
                        marks
                    }
                    RowLineView(line: row.line, lines: 2, reserves: false)
                }
            } else {
                HStack(spacing: 12) {
                    avatar
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            name.lineLimit(1)
                            Spacer(minLength: 4)
                            time
                        }
                        // Two lines of the last message, always two lines'
                        // room, so every row is one height.
                        HStack(alignment: .center, spacing: 8) {
                            RowLineView(line: row.line, lines: 2, reserves: true)
                            Spacer(minLength: 0)
                            marks
                        }
                    }
                }
            }
        }
        .padding(.vertical, 8)
        .contentShape(Rectangle())
        .accessibilityValue(row.chat.pinned ? "Pinned" : "")
    }

    /// The photo, and the online dot on its shoulder.
    private var avatar: some View {
        ChatAvatar(chat: row.chat, size: photo)
            .overlay(alignment: .bottomTrailing) {
                if row.chat.kind == .direct && row.chat.online {
                    Circle().fill(TalkTheme.online)
                        .frame(width: photo * 0.22, height: photo * 0.22)
                        .overlay(Circle().stroke(TalkTheme.page, lineWidth: 2))
                        .accessibilityLabel("Online")
                }
            }
    }

    /// The name, the kind's mark after it (a Standard room's always; an
    /// Encrypted one's when the person also has a Standard chat with one),
    /// and the muted mark.
    private var name: some View {
        HStack(spacing: 5) {
            Text(row.chat.name).font(.body.weight(.semibold))
            if row.chat.standard {
                StandardMark()
            } else if row.chat.twin {
                EncryptedMark()
            }
            if row.chat.muted {
                HearthIcon(name: "ic_mute", size: 15).foregroundStyle(.tertiary).accessibilityLabel("Muted")
            }
        }
    }

    /// The time, one's own ticks before it; never wraps.
    private var time: some View {
        HStack(spacing: 3) {
            if case .message(_, _, _, let status?) = row.line {
                Ticks(status: status, colour: Color(colours.accent), read: Color(colours.accent), height: 11)
            }
            Text(row.time)
                .font(.subheadline.monospacedDigit())
                .foregroundStyle(.secondary)
        }
        .lineLimit(1)
        .fixedSize()
    }

    /// The unread badge, else a pinned chat's pin.
    @ViewBuilder private var marks: some View {
        if row.chat.unread > 0 {
            UnreadBadge(count: row.chat.unread, muted: row.chat.muted)
        } else if row.chat.pinned {
            HearthIcon(name: "ic_pin", size: 18).foregroundStyle(.tertiary).accessibilityLabel("Pinned")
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
        case .message(let sender, let kind, let text, _):
            HStack(alignment: .top, spacing: 4) {
                if let icon = Self.icon(kind) {
                    HearthIcon(name: icon, size: self.icon).foregroundStyle(.secondary)
                }
                (sender.map { Text("\($0): ").foregroundStyle(.primary) } ?? Text(""))
                    + Text(text).foregroundStyle(.secondary)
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
    }
}
