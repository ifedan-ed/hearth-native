// A chat (direction B): the person's photo and a glass pill with the name
// and "online" at the top centre, video and call in one glass capsule,
// the messages on the soft ground, and one bottom bar that rides on the
// keyboard: attach, the field with the camera inside its end, and the
// microphone (held to record) or Send.

import HearthKit
import SwiftUI
import TalkKit
import UIKit

struct ChatView: View {
    let chat: ChatModel
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.calls) private var calls
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var attaching = false
    @State private var camera = false
    @State private var shown: ChatMessage?
    @State private var forwarding: ChatMessage?
    @State private var deleting: ChatMessage?

    var body: some View {
        column
            .background(TalkTheme.ground.ignoresSafeArea())
            // A soft wash of the ground under the floating top, so the photo,
            // the name and the buttons read over any message behind them.
            .overlay(alignment: .top) {
                LinearGradient(colors: [TalkTheme.edge, TalkTheme.edge.opacity(0)], startPoint: .init(x: 0.5, y: 0.55), endPoint: .bottom)
                    .frame(height: 150)
                    .ignoresSafeArea(edges: .top)
                    .allowsHitTesting(false)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                ComposerBar(chat: chat, attach: { attaching = true }, camera: { camera = true })
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbar }
            .task { await chat.opened() }
            .onDisappear { app.closed(chat: chat.roomId) }
            .sheet(isPresented: $attaching) {
                AttachSheet(chat: chat, camera: { attaching = false; camera = true })
                    // Its own height; the largest text sizes need the whole
                    // screen.
                    .presentationDetents(typeSize.isAccessibilitySize ? [.large] : [.height(330)])
                    .presentationDragIndicator(.visible)
            }
            .fullScreenCover(isPresented: $camera) {
                CameraPicker { file in chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height) }
                    .ignoresSafeArea()
            }
            .fullScreenCover(item: $shown) { message in
                MediaViewer(roomId: chat.roomId, message: message) { shown = nil }
            }
            .sheet(item: $forwarding) { message in
                ForwardSheet { rooms in
                    forwarding = nil
                    Task { await chat.forward(message, to: rooms) }
                }
            }
            .confirmationDialog("Delete", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                                presenting: deleting) { message in
                if message.canDeleteForEveryone {
                    Button("Delete for everyone", role: .destructive) { chat.delete(message, forEveryone: true) }
                }
                Button("Delete for me", role: .destructive) { chat.delete(message, forEveryone: false) }
            }
    }

    // MARK: The column

    /// The messages in a plain VStack, not a LazyVStack: at the largest
    /// text sizes a lazy stack under the bottom anchor never settled when
    /// the composer changed height (a reply's quote shown or cancelled):
    /// SwiftUI placed its rows, re-estimated their heights, moved the
    /// anchor and placed them again, for ever, with the main thread at
    /// 100% (sampled in Expo d15e1d79; any lazy stack froze in 8e6fc7d3,
    /// whatever its anchor roles, the plain stack never did). The column
    /// holds what the model has read, a page of 50 at first and one more
    /// page each time its top is scrolled into view.
    private var column: some View {
        ScrollView {
            VStack(spacing: 0) {
                if chat.hasOlder {
                    // Every row of a plain stack "appears" at once, so the
                    // next page waits until this mark is on the screen.
                    Color.clear.frame(height: 1).onScrollVisibilityChange { shown in
                        if shown { Task { await chat.loadOlder() } }
                    }
                }
                ForEach(chat.items) { item in
                    row(item)
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 8)
        }
        .defaultScrollAnchor(.bottom)
        .scrollDismissesKeyboard(.interactively)
    }

    @ViewBuilder private func row(_ item: ChatItem) -> some View {
        switch item {
        case .day(let label, _):
            Text(label)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(TalkTheme.day)
                .frame(maxWidth: .infinity)
                .padding(.top, 18)
                .padding(.bottom, 4)
        case .message(let m):
            SwipeToReply(own: m.message.own) { chat.reply(to: m.message) } content: {
                MessageView(item: m, roomId: chat.roomId, quoted: quoted(m.message), openMedia: { shown = $0 },
                            react: { chat.react(m.message, $0) })
            }
            .padding(.top, m.startsRun ? 12 : 3)
            .contextMenu { menu(m.message) }
        }
    }

    /// The message a reply quotes, when it is loaded.
    private func quoted(_ message: ChatMessage) -> ChatMessage? {
        guard let seq = message.replyTo?.seq else { return nil }
        for item in chat.items {
            if case .message(let m) = item, m.message.seq == seq { return m.message }
        }
        return nil
    }

    /// A long press: react (a row of emoji), reply, copy, forward, delete.
    @ViewBuilder private func menu(_ message: ChatMessage) -> some View {
        ControlGroup {
            ForEach(ChatModel.quickReactions, id: \.self) { emoji in
                Button(emoji) { chat.react(message, emoji) }
            }
        }
        .controlGroupStyle(.palette)
        Button { chat.reply(to: message) } label: { Label("Reply", image: "ic_reply") }
        if let text = message.body.copyText {
            Button { UIPasteboard.general.string = text } label: { Label("Copy", image: "ic_copy") }
        }
        Button { forwarding = message } label: { Label("Forward", image: "ic_forward") }
        if case .failed = message.status {
            Button { chat.retry(message) } label: { Label("Send again", image: "ic_send") }
        }
        Button(role: .destructive) { deleting = message } label: { Label("Delete", image: "ic_delete") }
    }

    // MARK: The top

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .principal) {
            ChatTitle(chat: chat)
        }
        .sharedBackgroundVisibility(.hidden)
        ToolbarItemGroup(placement: .topBarTrailing) {
            Button { call(video: true) } label: { Label("Video call", image: "ic_video") }
                .accessibilityIdentifier("chat.video")
            Button { call(video: false) } label: { Label("Call", image: "ic_call") }
                .accessibilityIdentifier("chat.call")
        }
    }

    private func call(video: Bool) {
        guard let name = chat.chat?.name else { return }
        calls?.start(roomId: chat.roomId, title: name, video: video)
    }
}

/// The top centre: the photo, and under it a glass pill with the name and
/// the status in the accent.
struct ChatTitle: View {
    let chat: ChatModel
    @Environment(\.colours) private var colours

    var body: some View {
        // The photo wholly above the name's capsule (B's order).
        VStack(spacing: 2) {
            if let c = chat.chat {
                ChatAvatar(chat: c, size: 44)
            }
            VStack(spacing: 0) {
                HStack(spacing: 4) {
                    Text(chat.chat?.name ?? "")
                        .font(.footnote.weight(.semibold))
                        .lineLimit(1)
                    if chat.chat?.standard == true { StandardMark(size: 12) }
                }
                if let status = chat.status {
                    Text(status)
                        .font(.caption2.weight(.medium))
                        .foregroundStyle(Color(colours.accent))
                        .lineLimit(1)
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 4)
            .glass(Capsule())
        }
        .padding(.top, 14)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat.title")
    }
}

/// A bubble that follows a sideways drag towards the middle, and asks for
/// a reply when let go past the threshold (with a tick of the haptics).
struct SwipeToReply<Content: View>: View {
    let own: Bool
    let reply: () -> Void
    @ViewBuilder let content: () -> Content
    @State private var offset: CGFloat = 0
    private let threshold: CGFloat = 56

    var body: some View {
        content()
            .offset(x: offset)
            // The reply mark shows in the room the bubble leaves behind.
            .overlay(alignment: own ? .trailing : .leading) {
                HearthIcon(name: "ic_reply", size: 20)
                    .foregroundStyle(.secondary)
                    .opacity(Double(min(1, offset.magnitude / threshold)))
            }
            .sensoryFeedback(.impact(weight: .light), trigger: abs(offset) >= threshold)
            .gesture(HorizontalPan(changed: follow, ended: ended))
    }

    /// Own bubbles move left, others' right; never the other way.
    private func follow(_ x: CGFloat) {
        let moved = own ? min(0, x) : max(0, x)
        offset = moved.magnitude > threshold ? (moved > 0 ? 1 : -1) * (threshold + (moved.magnitude - threshold) * 0.2) : moved
    }

    private func ended(_ x: CGFloat) {
        if offset.magnitude >= threshold { reply() }
        withAnimation(.spring(duration: 0.25)) { offset = 0 }
    }
}

/// A photo, sticker or GIF full screen; a tap anywhere closes it.
struct MediaViewer: View {
    let roomId: Int64
    let message: ChatMessage
    let close: () -> Void

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            AttachmentImage(roomId: roomId, key: message.key, fill: false)
                .padding(message.body.standsAlone ? 48 : 0)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: close)
        .accessibilityElement(children: .ignore)
        .accessibilityIdentifier("media.viewer")
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel("Close")
    }
}
