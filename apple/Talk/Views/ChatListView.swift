// The chat list (direction B): the large title "Chats", the pinned chats
// as a row of large round photos, then the other chats as roomy rows with
// no dividers. Swipes: pin (towards the end), mute and read (towards the
// start). The search is the tab bar's own search tab (SearchView).

import HearthKit
import SwiftUI
import TalkKit

struct ChatListView: View {
    let list: ChatListModel
    /// The chat chosen (pushed on iPhone, the detail on iPad).
    @Binding var selection: Int64?
    @Environment(\.colours) private var colours

    var body: some View {
        List(selection: $selection) {
            if !list.pinned.isEmpty {
                PinnedRow(rows: list.pinned) { selection = $0 }
                    .listRowInsets(EdgeInsets(top: 4, leading: 16, bottom: 12, trailing: 16))
                    .listRowSeparator(.hidden)
                    .listRowBackground(Color.clear)
            }
            ForEach(list.rows) { row in
                ChatRowView(row: row)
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
                        Button { list.toggleMuted(row.chat) } label: {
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
                    .accessibilityIdentifier("chat.\(row.chat.name)")
            }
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
}

/// The pinned chats: large round photos with the name under, the unread
/// count on the photo's shoulder.
struct PinnedRow: View {
    let rows: [ChatRow]
    let open: (Int64) -> Void
    @ScaledMetric(relativeTo: .body) private var size: CGFloat = 84

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            ForEach(rows) { row in
                Button { open(row.id) } label: {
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
                    .frame(maxWidth: .infinity)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("pinned.\(row.shortName)")
            }
        }
    }
}

/// One chat's row: the round photo, the name and time, the last message
/// and the unread badge or the muted mark.
struct ChatRowView: View {
    let row: ChatRow
    @ScaledMetric(relativeTo: .body) private var photo: CGFloat = 58
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(spacing: 14) {
            ChatAvatar(chat: row.chat, size: photo)
            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(row.chat.name)
                        .font(.body.weight(.semibold))
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    Text(row.time)
                        .font(.subheadline.monospacedDigit())
                        .foregroundStyle(row.chat.unread > 0 && !row.chat.muted ? Color(colours.accent) : .secondary)
                }
                HStack(spacing: 8) {
                    RowLineView(line: row.line)
                    Spacer(minLength: 0)
                    if row.chat.unread > 0 {
                        UnreadBadge(count: row.chat.unread, muted: row.chat.muted)
                    } else if row.chat.muted {
                        HearthIcon(name: "ic_mute", size: 18).foregroundStyle(.tertiary)
                    }
                }
            }
        }
        .padding(.vertical, 13)
        .contentShape(Rectangle())
    }
}

/// A row's second line: "typing…" in the accent, or the last message with
/// its sender (groups), its kind's icon and one's own ticks.
struct RowLineView: View {
    let line: RowLine
    @Environment(\.colours) private var colours

    var body: some View {
        switch line {
        case .typing(let words):
            Text(words)
                .font(.callout)
                .foregroundStyle(Color(colours.accent))
                .lineLimit(1)
        case .message(let sender, let kind, let text, let status):
            HStack(spacing: 4) {
                if let status {
                    Ticks(status: status, colour: .secondary, read: Color(colours.accent), height: 12)
                }
                if let icon = Self.icon(kind) {
                    HearthIcon(name: icon, size: 18).foregroundStyle(.secondary)
                }
                (sender.map { Text("\($0): ").foregroundStyle(.primary) } ?? Text(""))
                    + Text(text).foregroundStyle(.secondary)
            }
            .font(.callout)
            .lineLimit(1)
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
