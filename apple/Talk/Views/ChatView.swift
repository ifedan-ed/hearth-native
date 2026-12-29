// A chat: the person's photo and a glass pill with the name and "online"
// at the top centre, video and call in one glass capsule, the pinned
// message as a slim bar under them, the messages on the plain ground (a
// lazy column, MessageColumn), and one bottom bar floating over them that
// rides on the keyboard: attach, the field, stickers, the camera,
// and the microphone (held to record) or Send.

import HearthKit
import QuickLook
import SwiftUI
import TalkKit
import UIKit

struct ChatView: View {
    let chat: ChatModel
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.calls) private var calls
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.scenePhase) private var phase
    @State private var onScreen = false
    @State private var attaching = false
    @State private var camera = false
    @State private var shown: ChatMessage?
    /// A file of the chat open in the system's viewer.
    @State private var opened: URL?
    @State private var forwarding: ChatMessage?
    @State private var deleting: ChatMessage?
    @State private var forwardingSelected = false
    @State private var showingDetails = false
    /// Details' Scheduled messages: the list opens once details closed.
    @State private var listAfterDetails = false
    @Environment(\.dismiss) private var close
    @State private var deletingSelected = false
    /// A message's web link open in the browser inside Talk.
    @State private var browsing: BrowsedLink?
    /// The picker sheet over the composer, at a tab and with words.
    @State private var picking: PickerModel?
    /// The chat's one voice player: notes play one after another.
    @State private var voicePlayer = VoicePlayer()
    @Environment(\.joinMeeting) private var joinMeeting
    @Environment(\.hearthOrigin) private var origin
    /// How far the title's photo and capsule hang below the bar (ChatTitle;
    /// fixed, as the title barely grows with the text).
    static let titleOverhang: CGFloat = 52

    var body: some View {
        column
            .opensMessageLinks($browsing)
            .background(TalkTheme.ground.ignoresSafeArea())
            // A soft wash of the ground under the floating top, so the photo,
            // the name and the buttons read over any message behind them.
            .overlay(alignment: .top) {
                LinearGradient(colors: [TalkTheme.edge, TalkTheme.edge.opacity(0)], startPoint: .init(x: 0.5, y: 0.55), endPoint: .bottom)
                    .frame(height: 150)
                    .ignoresSafeArea(edges: .top)
                    .allowsHitTesting(false)
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                VStack(spacing: 0) {
                    if let live { joinBar(live) }
                    if chat.finding != nil {
                        FindBar(chat: chat)
                    } else if !chat.pins.isEmpty {
                        PinnedBar(chat: chat)
                    } else if live == nil {
                        // The first message starts below the title's photo
                        // and capsule, not under them; scrolled, the
                        // column still passes beneath.
                        // (At the accessibility sizes the name's capsule
                        // is two taller lines.)
                        Color.clear.frame(height: Self.titleOverhang + (typeSize.isAccessibilitySize ? 34 : 0))
                            .allowsHitTesting(false)
                    }
                }
            }
            .sheet(isPresented: $showingDetails, onDismiss: {
                if listAfterDetails { listAfterDetails = false; chat.laterSheet = .list }
            }) {
                if let talk = app.talk {
                    DetailsView(model: DetailsModel(talk: talk, roomId: chat.roomId), left: { close() },
                                scheduled: { listAfterDetails = true; showingDetails = false })
                }
            }
            .sheet(item: Bindable(chat).laterSheet) { sheet in
                switch sheet {
                case .custom: LaterTimeSheet(zone: chat.zone) { at in Task { await chat.schedule(at: at) } }
                case .list:
                    if let talk = app.talk { ScheduledSheet(model: LaterModel(talk: talk, roomId: chat.roomId), zone: chat.zone) }
                }
            }
            // "Scheduled for ..." for a moment after Send later.
            .overlay(alignment: .top) {
                if let at = chat.scheduledFor {
                    Text("Scheduled for \(at.formatted(Date.FormatStyle(date: .abbreviated, time: .shortened, timeZone: chat.zone)))")
                        .font(.subheadline)
                        .padding(.horizontal, 14).padding(.vertical, 8)
                        .glassEffect(.regular, in: Capsule())
                        .padding(.top, 8)
                        .accessibilityIdentifier("later.scheduled")
                        .task(id: at) {
                            try? await Task.sleep(for: .seconds(3))
                            chat.scheduledFor = nil
                        }
                }
            }
            // What did not work, in Hearth's words, for a moment.
            .overlay(alignment: .bottom) {
                if let error = chat.error {
                    Text(error)
                        .font(.subheadline)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 14).padding(.vertical, 10)
                        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
                        .padding(.horizontal, 24).padding(.bottom, 12)
                        .onTapGesture { chat.errorSeen() }
                        .accessibilityIdentifier("chat.error")
                        .task(id: error) {
                            UIAccessibility.post(notification: .announcement, argument: error)
                            do { try await Task.sleep(for: .seconds(5)) } catch { return }
                            chat.errorSeen()
                        }
                }
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if chat.selected != nil {
                    SelectionBar(chat: chat, forward: { forwardingSelected = true }, delete: { deletingSelected = true })
                } else {
                    ComposerBar(chat: chat, attach: { attaching = true }, camera: { camera = true }) { tab, query in
                        if let talk = app.talk { picking = PickerModel(talk: talk, roomId: chat.roomId, tab: tab, query: query) }
                    }
                }
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbar }
            .task {
                // Its notifications go once it is on the screen.
                await ChatPushes.clear(room: chat.roomId)
                await chat.opened()
            }
            .onAppear { onScreen = true }
            .onChange(of: app.shares.waiting?.id) { if app.shares.waiting != nil { closeAll() } }
            .onDisappear {
                onScreen = false
                chat.showing(nil)
                voicePlayer.pause()
                app.closed(chat: chat)
            }
            .sheet(item: $picking) { model in
                PickerSheet(model: model) { picking = nil }
                    .presentationDetents(typeSize.isAccessibilitySize ? [.large] : [.medium, .large])
                    .presentationDragIndicator(.visible)
            }
            .sheet(isPresented: $attaching) {
                AttachSheet(chat: chat, camera: { attaching = false; camera = true })
            }
            .fullScreenCover(isPresented: $camera) {
                CameraPicker { file in chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height) }
                    .ignoresSafeArea()
            }
            .fullScreenCover(item: $shown) { message in
                MediaViewer(roomId: chat.roomId, message: message) { shown = nil }
            }
            .quickLookPreview($opened)
            .sheet(item: $forwarding) { message in
                ForwardSheet { rooms in
                    forwarding = nil
                    Task { await chat.forward(message, to: rooms) }
                }
            }
            .sheet(isPresented: $forwardingSelected) {
                ForwardSheet { rooms in
                    forwardingSelected = false
                    Task { await chat.forwardSelected(to: rooms) }
                }
            }
            .sheet(item: Bindable(chat).thread) { root in
                if let model = app.thread(roomId: chat.roomId, rootKey: root.key) {
                    ThreadView(model: model, chatName: chat.chat?.name ?? "")
                        .presentationDragIndicator(.visible)
                }
            }
            .confirmationDialog(chat.selectedMessages.count == 1 ? "Delete message?" : "Delete \(chat.selectedMessages.count) messages?",
                                isPresented: $deletingSelected, titleVisibility: .visible) {
                if chat.selectedMessages.allSatisfy(\.canDeleteForEveryone) {
                    Button("Delete for everyone", role: .destructive) { chat.deleteSelected(forEveryone: true) }
                }
                Button("Delete for me", role: .destructive) { chat.deleteSelected(forEveryone: false) }
            }
            .confirmationDialog("Delete message?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                                titleVisibility: .visible, presenting: deleting) { message in
                if message.canDeleteForEveryone {
                    Button("Delete for everyone", role: .destructive) { chat.delete(message, forEveryone: true) }
                }
                Button("Delete for me", role: .destructive) { chat.delete(message, forEveryone: false) }
            }
    }

    /// The call going on in this chat, unless this device is in it.
    private var live: CallInfo? {
        guard let call = chat.chat?.call, call.active, app.call?.callId != call.id, app.incoming?.callId != call.id,
              !app.hungUp.contains(call.id) else { return nil }
        return call
    }

    /// A call goes on here: into it. Below the title's photo and name.
    private func joinBar(_ call: CallInfo) -> some View {
        Button {
            guard let name = chat.chat?.name else { return }
            calls?.start(roomId: chat.roomId, title: name, video: call.video, joining: call.id)
        } label: {
            HStack(spacing: 10) {
                HearthIcon(name: call.video ? "ic_video" : "ic_call", size: 20)
                Text("Join the call").font(.subheadline.weight(.semibold))
            }
            .foregroundStyle(.white)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(Color(colours.accent), in: Capsule())
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 16)
        .padding(.top, Self.titleOverhang + (typeSize.isAccessibilitySize ? 34 : 0))
        .accessibilityIdentifier("chat.join")
    }

    /// A tap on a picture shows it full screen; on a file or a video,
    /// opens it in the system's viewer (a page or an SVG drawing as its
    /// text: the core keeps those under `.txt`).
    private func open(_ message: ChatMessage) {
        guard UndrawnPictures.shared.opensAsFile(message) else { return shown = message }
        Task { opened = try? await app.talk?.attachment(roomId: chat.roomId, key: message.key) }
    }

    /// What is open over the chat closes: something shared from another app
    /// waits for its chat (SendToView). What the chat's model holds open
    /// closes when the share comes to this chat (ChatModel.shared), but a
    /// sheet of it would stand over Send to, so it goes now.
    private func closeAll() {
        attaching = false
        camera = false
        shown = nil
        opened = nil
        forwarding = nil
        deleting = nil
        forwardingSelected = false
        deletingSelected = false
        listAfterDetails = false
        showingDetails = false
        browsing = nil
        picking = nil
        chat.thread = nil
        chat.laterSheet = nil
    }

    // MARK: The column

    private var reading: Bool {
        onScreen && phase == .active && !attaching && !camera && shown == nil && opened == nil &&
        forwarding == nil && deleting == nil && !forwardingSelected && !showingDetails &&
        !deletingSelected && browsing == nil && picking == nil && chat.thread == nil &&
        chat.finding == nil && chat.laterSheet == nil && app.shares.waiting == nil
    }

    /// The messages, lazily: only the rows on screen exist (MessageColumn
    /// says why it is a collection view and not SwiftUI's lazy stack). The
    /// column holds what the model has read, a page of 50 at first and one
    /// more page each time its top comes near. It reaches under the bars
    /// (the title, the composer), whose room it is told.
    private var column: some View {
        GeometryReader { geo in
            // A bubble is at most four fifths of the column (and no wider
            // than a comfortable line on an iPad).
            let bubbleMax = min(geo.size.width * 0.8, 560)
            let opener = MessageLinks.action(origin: origin, joinMeeting: joinMeeting) { browsing = BrowsedLink(url: $0) }
            MessageColumn(items: chat.items, room: geo.safeAreaInsets, epoch: RowEpoch(bubbleMax: bubbleMax, colours: colours, typeSize: typeSize, selecting: chat.selected != nil,
                                                                                        undrawn: UndrawnPictures.shared.keys),
                          hasOlder: chat.hasOlder, loadOlder: { Task { await chat.loadOlder() } },
                          reading: reading, showing: chat.showing, reveal: chat.playingVoice) { item in
                MessageRow(item: item, chat: chat, openMedia: open, forward: { forwarding = $0 }, delete: { deleting = $0 },
                        openLink: { opener($0) })
                    .environment(app)
                    .environment(\.colours, colours)
                    .environment(\.bubbleMax, bubbleMax)
                    .environment(\.openURL, opener)
                    .environment(\.voicePlayer, voicePlayer)
            }
            // Under the bars above and below (their room is the column's
            // inset), never beside it: on an iPad the chat list floats over
            // the chat's leading edge, and the others' bubbles stood under it.
            .ignoresSafeArea(.all, edges: .vertical)
        }
    }

    /// What every row is drawn with besides its message.
    private struct RowEpoch: Equatable {
        let bubbleMax: CGFloat
        let colours: HearthColours
        /// The rows' heights follow the text size and, while selecting,
        /// the marks beside them (the column measures its rows).
        let typeSize: DynamicTypeSize
        let selecting: Bool
        /// The pictures that became files: a name is lower than a picture.
        let undrawn: Set<String>
    }

    // MARK: The top

    @ToolbarContentBuilder private var toolbar: some ToolbarContent {
        if let selected = chat.selected {
            ToolbarItem(placement: .principal) {
                Text("\(selected.count) selected").font(.headline).accessibilityIdentifier("selection.count")
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button("Cancel") { chat.endSelecting() }.accessibilityIdentifier("selection.cancel")
            }
        } else {
            ToolbarItem(placement: .principal) {
                // The photo and name open the chat's details.
                // ChatTitle names itself (chat.title): an identifier here
                // would hide it.
                Button { showingDetails = true } label: { ChatTitle(chat: chat) }
                    .buttonStyle(.plain)
            }
            .sharedBackgroundVisibility(.hidden)
            // Find beside Back, so the title stays in the middle.
            ToolbarItem(placement: .topBarLeading) {
                Button { chat.finding = "" } label: {
                    // The centre of the magnifying glass also takes a tap.
                    Label("Find in chat", image: "ic_search")
                        .labelStyle(.iconOnly)
                        .contentShape(Rectangle())
                }
                .accessibilityIdentifier("chat.find")
            }
            if let room = chat.chat, room.kind != .own {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button { call(video: true) } label: { Label("Video call", image: "ic_video") }
                        .accessibilityIdentifier("chat.video")
                    Button { call(video: false) } label: { Label("Call", image: "ic_call") }
                        .accessibilityIdentifier("chat.call")
                }
            }
        }
    }

    private func call(video: Bool) {
        guard let name = chat.chat?.name else { return }
        calls?.start(roomId: chat.roomId, title: name, video: video)
    }
}

/// One line of the column: a day's pill, or a message with its gestures
/// (a swipe replies, touch and hold opens its menu, selecting chooses).
/// A view of its own, so that what it reads of the chat (the selection)
/// redraws it inside its cell.
struct MessageRow: View {
    let item: ChatItem
    let chat: ChatModel
    let openMedia: (ChatMessage) -> Void
    let forward: (ChatMessage) -> Void
    let delete: (ChatMessage) -> Void
    /// Opens a link the chat's way (a menu is drawn outside the chat's
    /// environment).
    let openLink: (URL) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        switch item {
        case .day(let label, _):
            DayPill(label: label)
        case .message(let m):
            Group {
                if let selected = chat.selected {
                    // Selecting: the whole line chooses, its mark at the start.
                    HStack(spacing: 10) {
                        HearthIcon(name: selected.contains(m.message.key) ? "ic_selected" : "ic_unselected", size: 22)
                            .foregroundStyle(selected.contains(m.message.key) ? Color(colours.accent) : .secondary)
                        MessageView(item: m, roomId: chat.roomId, quoted: chat.quoted(by: m.message), openMedia: { _ in }, react: { _ in })
                            .allowsHitTesting(false)
                    }
                    .contentShape(Rectangle())
                    .onTapGesture { chat.toggleSelected(m.message) }
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits(selected.contains(m.message.key) ? [.isButton, .isSelected] : .isButton)
                    .accessibilityIdentifier("select.\(m.message.key)")
                } else {
                    VStack(alignment: m.message.own ? .trailing : .leading, spacing: 4) {
                        SwipeToReply(own: m.message.own) { chat.reply(to: m.message) } content: {
                            MessageView(item: m, roomId: chat.roomId, quoted: chat.quoted(by: m.message), openMedia: openMedia,
                                        react: { chat.react(m.message, $0) },
                                        transcribe: chat.canTranscribe(m.message) ? { Task { await chat.transcribe(m.message) } } : nil,
                                        chat: chat)
                        }
                        .contextMenu { menu(m.message, links: m.links) }
                        if m.message.replies > 0 { ThreadChip(message: m.message) { chat.thread = m.message } }
                    }
                    .frame(maxWidth: .infinity, alignment: m.message.own ? .trailing : .leading)
                }
            }
            .padding(.top, m.startsRun ? MessageSpacing.betweenRuns : MessageSpacing.inRun)
            .padding(.horizontal, MessageSpacing.side)
        }
    }

    /// Touch and hold: react (a row of emoji), a link's Open, Copy and
    /// Share, Reply, Reply in thread, Copy, Edit (one's own words), Pin or
    /// Unpin, Forward, Select, Delete. A message still sending has only
    /// what needs no number.
    @ViewBuilder private func menu(_ message: ChatMessage, links: [MessageLink]) -> some View {
        let numbered = message.seq > 0 && message.body != .deleted
        ControlGroup {
            ForEach(ChatModel.quickReactions, id: \.self) { emoji in
                Button(emoji) { chat.react(message, emoji) }
            }
        }
        .controlGroupStyle(.palette)
        if !links.isEmpty {
            LinkActions(links: links, open: openLink)
        }
        Button { chat.reply(to: message) } label: { Label("Reply", image: "ic_reply") }
        if numbered && message.body.threadable {
            Button { chat.thread = message } label: { Label("Reply in thread", image: "ic_thread") }
        }
        if numbered, !message.own, case .text = message.body, chat.chat?.standard == true, chat.chat?.copilot == true {
            Button { Task { await chat.draft(message) } } label: { Label("Draft reply", image: "ic_compose") }
        }
        if chat.canTranscribe(message) {
            Button { Task { await chat.transcribe(message) } } label: { Label("Transcribe", image: "ic_text_words") }
        }
        if let text = message.body.copyText {
            Button { UIPasteboard.general.string = text } label: { Label("Copy", image: "ic_copy") }
        }
        if numbered && message.own, case .text = message.body {
            Button { chat.edit(message) } label: { Label("Edit", image: "ic_edit") }
        }
        if numbered {
            Button { Task { await chat.pin(message, !message.pinned) } } label: {
                Label(message.pinned ? "Unpin" : "Pin", image: message.pinned ? "ic_pin_off" : "ic_pin")
            }
        }
        Button { forward(message) } label: { Label("Forward", image: "ic_forward") }
        Button { chat.startSelecting(message) } label: { Label("Select", image: "ic_select") }
        if case .failed = message.status {
            Button { chat.retry(message) } label: { Label("Send again", image: "ic_send") }
        }
        Button(role: .destructive) { delete(message) } label: { Label("Delete", image: "ic_delete") }
    }

}

/// The gaps of the column (docs/design.md, Hearth Talk, "Bubbles").
enum MessageSpacing {
    /// Between two bubbles of one run: they sit tight.
    static let inRun: CGFloat = 2
    /// Above a run's first bubble.
    static let betweenRuns: CGFloat = 8
    /// From the screen's edge to a bubble's gutter.
    static let side: CGFloat = 8
}

/// A day's name between two days' messages: a small centred pill.
struct DayPill: View {
    let label: String

    var body: some View {
        Text(label)
            .font(.footnote.weight(.semibold))
            .foregroundStyle(TalkTheme.day)
            .padding(.horizontal, 10)
            .padding(.vertical, 4)
            .background(TalkTheme.dayFill, in: Capsule())
            .frame(maxWidth: .infinity)
            .padding(.top, 12)
            .padding(.bottom, 4)
            .accessibilityIdentifier("day")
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
            .gesture(HorizontalPan(changed: follow, ended: ended, simultaneous: true))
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
            AttachmentImage(roomId: roomId, message: message, fill: false)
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

/// The chat's pinned messages as a slim bar under its top: a bar in the
/// accent, "Pinned" (or "Pinned 2 of 3" when there are several) over the
/// shown one's first line, a pin at the end; a tap shows the next.
struct PinnedBar: View {
    let chat: ChatModel
    @Environment(\.colours) private var colours
    /// How far the title's photo and capsule reach below the bar. Fixed:
    /// the title's text barely grows (a scaled gap left the bar mid-screen
    /// at the largest size, EAS 6be379a2).
    private let titleOverhang = ChatView.titleOverhang

    var body: some View {
        if let pin = chat.pins[safe: chat.pinShown] {
            Button { chat.nextPin() } label: {
                HStack(spacing: 9) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(chat.pins.count > 1 ? "Pinned \(chat.pinShown + 1) of \(chat.pins.count)" : "Pinned")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(Color(colours.accent))
                        Text(pin.message.summary)
                            .font(.footnote)
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    HearthIcon(name: "ic_pin", size: 16).foregroundStyle(.secondary)
                }
                .padding(.leading, 12)
                .padding(.trailing, 12)
                .padding(.vertical, 5)
                .overlay(alignment: .leading) {
                    Capsule().fill(Color(colours.accent)).frame(width: 3).padding(.vertical, 6).padding(.leading, 3)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            // As the title above it: it grows to the largest ordinary size
            // only, so it never takes a third of the screen.
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .glass(RoundedRectangle(cornerRadius: 12, style: .continuous))
            .padding(.horizontal, 12)
            // Clear of the photo and the name's capsule, which hang below
            // the bar's own height (ChatTitle).
            .padding(.top, titleOverhang)
            .padding(.bottom, 4)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("chat.pinned")
        }
    }
}

/// Selecting: Copy, Forward and Delete for the messages chosen.
struct SelectionBar: View {
    let chat: ChatModel
    let forward: () -> Void
    let delete: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        // Keep the words together. Where even the titles alone would
        // wrap, the icons still have their full names for VoiceOver.
        ViewThatFits(in: .horizontal) {
            actions.labelStyle(.titleAndIcon)
            actions.labelStyle(.titleOnly)
            actions.labelStyle(.iconOnly)
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 2)
        .glass(Capsule())
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }

    private var actions: some View {
        HStack {
            Button { UIPasteboard.general.string = chat.selectedText; chat.endSelecting() } label: { action("Copy", "ic_copy") }
                .accessibilityIdentifier("selection.copy")
            Spacer()
            Button(action: forward) { action("Forward", "ic_forward") }
                .accessibilityIdentifier("selection.forward")
            Spacer()
            Button(role: .destructive, action: delete) { action("Delete", "ic_delete") }
                .foregroundStyle(Color(colours.danger))
                .accessibilityIdentifier("selection.delete")
        }
    }

    /// Keep a full touch target even when only an icon fits.
    private func action(_ title: LocalizedStringKey, _ image: String) -> some View {
        Label(title, image: image)
            .fixedSize(horizontal: true, vertical: false)
            .frame(minWidth: 44, minHeight: 44)
            .contentShape(Rectangle())
    }
}

/// Under a thread's root: its replies (and a dot while some are unread).
struct ThreadChip: View {
    let message: ChatMessage
    let open: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: open) {
            HStack(spacing: 6) {
                HearthIcon(name: "ic_thread", size: 16)
                Text(message.replies == 1 ? "1 reply" : "\(message.replies) replies").font(.footnote.weight(.semibold))
                if message.threadUnread > 0 { Circle().frame(width: 7, height: 7) }
            }
            .foregroundStyle(Color(colours.accent))
            .padding(.horizontal, 10)
            .padding(.vertical, 5)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("thread.\(message.key)")
    }
}

extension Array {
    /// The element at `i`, or nil past either end.
    subscript(safe i: Int) -> Element? { indices.contains(i) ? self[i] : nil }
}

/// Find in chat: the field, and the messages held that have its words;
/// a tap closes it (the chat's own column is where the message is).
struct FindBar: View {
    @Bindable var chat: ChatModel
    @Environment(\.dynamicTypeSize) private var typeSize
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                HearthIcon(name: "ic_search", size: 18).foregroundStyle(.secondary)
                TextField("Find in chat", text: Binding(get: { chat.finding ?? "" }, set: { chat.finding = $0 }))
                    .focused($focused)
                    .submitLabel(.search)
                    .accessibilityIdentifier("find.field")
                Button("Done") { chat.finding = nil }.accessibilityIdentifier("find.done")
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 10)
            .glass(Capsule())
            .padding(.horizontal, 12)
            // Keep the first match clear of the taller composer and the
            // keyboard at accessibility sizes. The title ends above Find.
            .padding(.top, typeSize.isAccessibilitySize ? 30 : ChatView.titleOverhang)
            if !chat.found.isEmpty {
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(chat.found) { m in
                            Button { chat.finding = nil } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(m.senderName).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                                    Text(m.summary).lineLimit(2)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.horizontal, 16)
                                .padding(.vertical, 8)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("find.found.\(m.key)")
                        }
                    }
                }
                // As tall as its matches, up to 320 points, then it scrolls.
                .scrollBounceBehavior(.basedOnSize)
                .frame(maxHeight: 320)
                .fixedSize(horizontal: false, vertical: true)
                .glass(RoundedRectangle(cornerRadius: 18))
                .padding(.horizontal, 12)
                .padding(.top, 6)
            }
        }
        .onAppear { focused = true }
    }
}
