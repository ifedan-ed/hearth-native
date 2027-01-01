// One message in the chat's column (docs/design.md, Hearth Talk,
// "Bubbles"): one's own at the trailing side in a tint of the accent,
// others' at the leading side on the surface colour; as wide as its words
// need, up to four fifths of the column; the last bubble of a run with a
// small tail; the time and one's ticks inside, at the end of the last
// line, which wraps around them. In a group a member's name stands at the
// head of their run and their picture beside its last bubble. The words
// are drawn from the core's Markdown blocks (MessageMarkdown). A photo
// stands alone with its caption as a bubble under it; a voice note has
// its waveform; a sticker or GIF stands on its own (a tap opens it full
// screen); a reply's quote sits at the bubble's top; a link to something
// in Hearth is a card; a call is a compact bubble; the reactions are a
// chip over the bubble's foot. A message no member wrote (a bot's, a
// guest's) has its writer's name over its run; a poll is a bubble of
// answers to vote on; a bot's refusal reads in italics.
//
// An Encrypted room's messages and a Standard room's are the same
// ChatMessage by the time they are here: one set of views draws both.

import HearthKit
import SwiftUI
import TalkKit

extension EnvironmentValues {
    /// The widest a bubble grows: four fifths of the column (the chat
    /// sets it from its own width).
    @Entry var bubbleMax: CGFloat = 300
}

struct MessageView: View {
    let item: MessageItem
    let roomId: Int64
    /// The quoted message, when it is among those loaded (for a photo's
    /// thumbnail in the quote).
    let quoted: ChatMessage?
    /// A sticker, GIF or photo was tapped: shown full screen.
    let openMedia: (ChatMessage) -> Void
    /// An emoji given (or taken back) on this message: a poll's vote.
    let react: (String) -> Void
    /// Transcribe, where this device recognises speech on the device.
    var transcribe: (() -> Void)? = nil
    /// The chat the message is in (a voice note plays in its queue).
    var chat: ChatModel? = nil
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.colorScheme) private var scheme
    @Environment(\.layoutDirection) private var direction
    @Environment(\.bubbleMax) private var bubbleMax
    @ScaledMetric(relativeTo: .body) private var photoScaled: CGFloat = 236
    @ScaledMetric(relativeTo: .body) private var stickerScaled: CGFloat = 176
    @ScaledMetric(relativeTo: .subheadline) private var avatarScaled: CGFloat = 30
    /// Pictures grow a little with the text (1.25 times at most): the
    /// column keeps room for the bubbles beside them.
    private var photoSide: CGFloat { min(photoScaled, 236 * 1.25, bubbleMax) }
    private var stickerSide: CGFloat { min(stickerScaled, 176 * 1.2) }
    /// A sender's picture beside their run (1.4 times at most).
    private var avatar: CGFloat { min(avatarScaled, 30 * 1.4) }
    @ScaledMetric(relativeTo: .caption2) private var ticksScaled: CGFloat = 10
    /// The ticks beside the time, growing with it (as far as it grows).
    private var ticks: CGFloat { min(ticksScaled, 10 * 1.3) }

    private var message: ChatMessage { item.message }
    private var own: Bool { message.own }
    private var accent: Color { Color(colours.accent) }

    var body: some View {
        HStack(alignment: .bottom, spacing: 6) {
            if item.inGroup && !own {
                // The senders' pictures' column: a picture beside the last
                // bubble of each run, room kept beside the others.
                Group {
                    if item.showsAvatar {
                        Initial(name: message.senderName, tone: Initials.tone(id: message.senderId), size: avatar)
                            .clipShape(Circle())
                    } else {
                        Color.clear
                    }
                }
                .frame(width: avatar, height: item.showsAvatar ? avatar : 0)
                .accessibilityHidden(true)
            }
            VStack(alignment: own ? .trailing : .leading, spacing: 3) {
                // No member wrote it: whose it is (the server's, a guest's).
                if item.startsRun && !own && message.senderId <= 0 && !message.senderName.isEmpty {
                    WriterLine(message: message)
                }
                content
                if !message.reactions.isEmpty {
                    ReactionChip(reactions: message.reactions)
                        .padding(own ? .trailing : .leading, 14)
                        .padding(.top, -9)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: own ? .trailing : .leading)
        // A bubble reads as one element; one with something to press or
        // scroll inside (a picture, Copy code, a card, a table) keeps its
        // parts.
        .accessibilityElement(children: holdsControls ? .contain : .combine)
        .accessibilityIdentifier("message.\(message.key)")
    }

    /// The message holds something pressed by itself.
    private var holdsControls: Bool {
        switch message.body {
        case .photo, .sticker, .gif, .xkcd, .card: !UndrawnPictures.shared.opensAsFile(message)
        // A table scrolls sideways (a scroll view cannot be merged into
        // one element: its cells would go unread), code has Copy code.
        default: item.blocks.contains { $0.kind == .code || $0.kind == .table }
        }
    }

    @ViewBuilder private var content: some View {
        if UndrawnPictures.shared.opensAsFile(message) {
            // The file's name, then the words sent with it; a tap opens it.
            bubble { words(Self.plain(message.body.fileName) + item.blocks) }
                .contentShape(Rectangle())
                .onTapGesture { openMedia(message) }
                .accessibilityAddTraits(.isButton)
        } else {
            drawn
        }
    }

    /// What is not a file.
    @ViewBuilder private var drawn: some View {
        switch message.body {
        case .photo(_, let caption):
            photo
            if !caption.isEmpty { bubble { words(item.blocks) } }
        case .sticker, .gif, .xkcd:
            sticker
        case .voice(_, let duration, let waveform):
            bubble(padding: EdgeInsets(top: 7, leading: 7, bottom: 7, trailing: 12)) {
                VoiceNote(roomId: roomId, key: message.key, duration: duration, waveform: waveform, own: own,
                          transcribe: transcribe, transcribing: item.transcribing, message: message, chat: chat) { meta }
                if let heard = item.transcript {
                    Rectangle().fill(own ? TalkTheme.ownMeta.opacity(0.4) : TalkTheme.line).frame(height: 0.5).fillsColumn()
                    Text(heard.isEmpty ? "No words heard" : heard)
                        .font(.body)
                        .italic(heard.isEmpty)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("transcript.\(message.key)")
                }
            }
        case .notice(let text):
            Text(text)
                .font(.footnote)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity)
        case .deleted, .waiting, .unreadable:
            bubble { words(Self.plain(message.summary), italic: true) }
        case .poll(let question, let options):
            bubble { PollView(question: question, options: options, vote: react) }
        case .card(let kind, let title, let sub, let url):
            bubble(padding: EdgeInsets(top: 6, leading: 6, bottom: 6, trailing: 6)) {
                CardView(kind: kind, title: title, sub: sub, url: url, own: own).fillsColumn()
                meta.frame(maxWidth: .infinity, alignment: .trailing).padding(.horizontal, 6).fillsColumn()
            }
        case .call(let video):
            bubble(padding: EdgeInsets(top: 7, leading: 8, bottom: 7, trailing: 12)) {
                CallLine(video: video, own: own) { meta }
            }
        case .text:
            bubble {
                words(item.blocks, italic: message.refused)
                if let card = message.preview {
                    LinkCardView(card: card, roomId: roomId, key: message.key, own: own).fillsColumn()
                }
            }
        default:
            bubble { words(Self.plain(message.summary)) }
        }
    }

    /// Words that are not a person's (a kind's name): one plain paragraph.
    private static func plain(_ text: String) -> [MessageBlock] { [MessageBlock(spans: [MessageSpan(text: text)])] }

    // MARK: Bubbles

    /// The bubble: its tint, the tail at the run's foot, in a group the
    /// sender's name at the run's head, the quote of a reply at its top.
    private func bubble<C: View>(padding: EdgeInsets = EdgeInsets(top: 7, leading: 12, bottom: 7, trailing: 12),
                                 @ViewBuilder _ inner: () -> C) -> some View {
        WidestColumn(spacing: 5) {
            if item.showsName {
                Text(message.senderName)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(TalkTheme.tone(Initials.tone(id: message.senderId)).1)
                    .lineLimit(1)
                    .accessibilityIdentifier("sender.\(message.key)")
            }
            if let from = message.forwardedFrom {
                (Text("Forwarded from ") + Text(from).fontWeight(.semibold))
                    .font(.subheadline)
                    .foregroundStyle(own ? TalkTheme.ownMark(accent, scheme) : accent)
                    .lineLimit(1)
                    .accessibilityIdentifier("forwarded.\(message.key)")
            }
            if let quote = message.replyTo {
                QuoteView(quote: quote, quoted: quoted, roomId: roomId, own: own).fillsColumn()
            }
            inner()
        }
        .padding(padding)
        .foregroundStyle(own ? TalkTheme.ownText : TalkTheme.otherText)
        .background(own ? TalkTheme.own(accent, scheme) : TalkTheme.other, in: BubbleShape(tail: tail))
        // The tail's gutter, kept by every bubble of the side.
        .padding(own ? .trailing : .leading, BubbleShape.tailWidth)
        .frame(maxWidth: bubbleMax, alignment: own ? .trailing : .leading)
    }

    /// The tail's side: the sender's, by the reading direction.
    private var tail: BubbleShape.Tail {
        guard item.hasTail else { return .none }
        return own != (direction == .rightToLeft) ? .right : .left
    }

    /// The message's words with the time and ticks at their end.
    private func words(_ blocks: [MessageBlock], italic: Bool = false) -> some View {
        MessageBlocks(blocks: blocks, own: own, italic: italic, reserve: metaReserve) { meta }
    }

    /// The time and one's ticks in a bubble.
    private var meta: some View {
        HStack(spacing: 3) {
            Text(item.time).font(.caption2.monospacedDigit())
            if own { Ticks(status: message.status, colour: TalkTheme.ownMeta, read: TalkTheme.ownMark(accent, scheme), height: ticks) }
        }
        .foregroundStyle(own ? TalkTheme.ownMeta : TalkTheme.otherMeta)
        .lineLimit(1)
        .fixedSize()
        // The time grows with the text only to the largest ordinary size:
        // at the accessibility sizes it took a line of its own as large as
        // the words and dwarfed the ticks.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// Room kept for the meta: the time and, for one's own, the ticks.
    private var metaReserve: String { item.time + (own ? "  ✓✓" : "") }

    // MARK: Media

    private var photo: some View {
        Button { openMedia(message) } label: {
            AttachmentImage(roomId: roomId, message: message, fill: true)
                .frame(width: photoSide, height: photoSide)
                .clipShape(RoundedRectangle(cornerRadius: BubbleShape.radius, style: .continuous))
                .overlay(alignment: .bottomTrailing) {
                    if case .photo(_, let caption) = message.body, caption.isEmpty {
                        meta
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(.black.opacity(0.32), in: Capsule())
                            .padding(8)
                    }
                }
        }
        .buttonStyle(.plain)
        .padding(own ? .trailing : .leading, BubbleShape.tailWidth)
        .accessibilityLabel("Photo")
        .accessibilityIdentifier("photo.\(message.key)")
    }

    private var sticker: some View {
        Button { openMedia(message) } label: {
            AttachmentImage(roomId: roomId, message: message, fill: false)
                .frame(width: stickerSide, height: stickerSide)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(message.body.kind == .gif ? "GIF" : "Sticker")
        .accessibilityIdentifier("sticker.\(message.key)")
    }
}

/// A column as wide as its widest child, at most the width offered: a
/// bubble is as wide as its words need. A child marked ``fillsColumn()``
/// (a reply's quote, a card, a rule) is then given the whole of that
/// width, so it never widens the bubble past its own ideal and never
/// stands narrower than the words under it.
struct WidestColumn: Layout {
    var spacing: CGFloat = 0

    struct Fills: LayoutValueKey {
        static let defaultValue = false
    }

    /// The column's width under `proposal`.
    private func width(_ proposal: ProposedViewSize, _ subviews: Subviews) -> CGFloat {
        let limit = proposal.width ?? .infinity
        var widest: CGFloat = 0
        for view in subviews {
            let asked = view[Fills.self] ? ProposedViewSize.unspecified : ProposedViewSize(width: proposal.width, height: nil)
            widest = max(widest, min(view.sizeThatFits(asked).width, limit))
        }
        // Rounded up to the whole point: words laid out again at exactly
        // their own fractional width could wrap one word sooner (the time
        // took a line the measured row had not kept room for).
        return min(widest.rounded(.up), limit)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = width(proposal, subviews)
        let heights = subviews.map { $0.sizeThatFits(ProposedViewSize(width: width, height: nil)).height }
        return CGSize(width: width, height: heights.reduce(0, +) + spacing * CGFloat(max(0, subviews.count - 1)))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for view in subviews {
            let size = view.sizeThatFits(ProposedViewSize(width: bounds.width, height: nil))
            let width = view[Fills.self] ? bounds.width : size.width
            view.place(at: CGPoint(x: bounds.minX, y: y), anchor: .topLeading, proposal: ProposedViewSize(width: width, height: size.height))
            y += size.height + spacing
        }
    }
}

extension View {
    /// In a ``WidestColumn``: as wide as the column, whatever its own width.
    func fillsColumn() -> some View {
        frame(maxWidth: .infinity, alignment: .leading).layoutValue(key: WidestColumn.Fills.self, value: true)
    }
}

/// An attachment's picture (a photo, a sticker), fetched by the core and
/// kept on the device.
struct AttachmentImage: View {
    let roomId: Int64
    let message: ChatMessage
    let fill: Bool
    @Environment(TalkAppModel.self) private var app
    @State private var url: URL?
    private var key: String { message.key }

    var body: some View {
        Group {
            if let url {
                FileImage(url: url, undrawn: { UndrawnPictures.shared.keys.insert(key) }, fill: fill)
            } else {
                Color.secondary.opacity(0.12)
            }
        }
        // One's own just sent is read from Hearth, which has it only once
        // it is sent: asked for again then (the same address changes nothing).
        .task(id: "\(key) \(message.seq > 0)") {
            url = try? await app.talk?.attachment(roomId: roomId, key: key)
        }
    }
}

/// A reply's quote at the top of a bubble: a bar in the accent at its
/// leading edge, the name, one line of the quoted words, and the photo's
/// thumbnail when the quoted message is a photo.
struct QuoteView: View {
    let quote: Quote
    let quoted: ChatMessage?
    let roomId: Int64
    let own: Bool
    @Environment(\.colours) private var colours
    @Environment(\.colorScheme) private var scheme

    private var mark: Color { own ? TalkTheme.ownMark(Color(colours.accent), scheme) : Color(colours.accent) }

    var body: some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 1) {
                Text(quote.senderName).font(.subheadline.weight(.semibold)).foregroundStyle(mark).lineLimit(1)
                Text(quote.text).font(.subheadline).lineLimit(1).opacity(0.78)
            }
            if let quoted, case .photo = quoted.body, !UndrawnPictures.shared.opensAsFile(quoted) {
                Spacer(minLength: 0)
                AttachmentImage(roomId: roomId, message: quoted, fill: true)
                    .frame(width: 36, height: 36)
                    .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, 8)
        .padding(.vertical, 5)
        .frame(maxWidth: .infinity, alignment: .leading)
        // A wash of the bar's own colour, so the quote reads as part of the bubble.
        .background(mark.opacity(0.12))
        .overlay(alignment: .leading) { Rectangle().fill(mark).frame(width: 3) }
        .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("quote")
    }
}

/// A link to something in Hearth (a file, a note, a document), drawn as a
/// preview card inside the bubble: what it is in the accent, its title,
/// a line or two more, and its kind's picture at the trailing end. A tap
/// opens it (the chat's openURL: Hearth's app when it is installed).
struct CardView: View {
    let kind: String
    let title: String
    let sub: String
    /// A path of Hearth's own (`/files/…`).
    let url: String
    let own: Bool
    @Environment(\.colours) private var colours
    @Environment(\.colorScheme) private var scheme
    @Environment(\.openURL) private var openURL
    @ScaledMetric(relativeTo: .subheadline) private var thumb: CGFloat = 44

    private var mark: Color { own ? TalkTheme.ownMark(Color(colours.accent), scheme) : Color(colours.accent) }

    var body: some View {
        Button {
            if let link = URL(string: url) { openURL(link) }
        } label: {
            HStack(alignment: .top, spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(Self.name(kind)).font(.caption.weight(.semibold)).foregroundStyle(mark).lineLimit(1)
                    Text(title).font(.subheadline.weight(.semibold)).lineLimit(2)
                    if !sub.isEmpty { Text(sub).font(.subheadline).lineLimit(2).opacity(0.78) }
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                HearthIcon(name: Self.icon(kind), size: thumb * 0.5)
                    .foregroundStyle(mark)
                    .frame(width: thumb, height: thumb)
                    .background(mark.opacity(0.12), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            }
            .padding(.leading, 11)
            .padding(.trailing, 8)
            .padding(.vertical, 7)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(mark.opacity(0.12))
            .overlay(alignment: .leading) { Rectangle().fill(mark).frame(width: 3) }
            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("card")
    }

    /// What the card is, as Hearth names its places.
    static func name(_ kind: String) -> String {
        switch kind {
        case "file": "File"
        case "folder": "Folder"
        case "note": "Note"
        case "document": "Document"
        default: "Hearth"
        }
    }

    static func icon(_ kind: String) -> String {
        switch kind {
        case "folder": "ic_folder"
        case "file", "document", "note": "ic_document"
        default: "ic_link"
        }
    }
}

/// A call's line as a compact bubble: a phone or a camera in a round of
/// the accent, the kind of call, and the time under it.
struct CallLine<Meta: View>: View {
    let video: Bool
    let own: Bool
    @ViewBuilder let meta: () -> Meta
    @Environment(\.colours) private var colours
    @ScaledMetric(relativeTo: .subheadline) private var round: CGFloat = 36

    var body: some View {
        HStack(spacing: 10) {
            HearthIcon(name: video ? "ic_video" : "ic_call", size: round * 0.5)
                .foregroundStyle(.white)
                .frame(width: round, height: round)
                .background(Color(colours.accent), in: Circle())
            VStack(alignment: .leading, spacing: 1) {
                Text(video ? "Video call" : "Call").font(.body.weight(.semibold))
                meta()
            }
        }
        .accessibilityIdentifier("call.line")
    }
}

/// The reactions over a bubble's foot.
struct ReactionChip: View {
    let reactions: [Reaction]

    var body: some View {
        HStack(spacing: 4) {
            ForEach(reactions, id: \.emoji) { r in
                Text(r.emoji + (r.count > 1 ? " \(r.count)" : "")).font(.subheadline)
            }
        }
        .padding(.horizontal, 8)
        .frame(minWidth: 34, minHeight: 28)
        .background(TalkTheme.reaction, in: Capsule())
        .overlay(Capsule().stroke(TalkTheme.reactionRing, lineWidth: 2))
        .shadow(color: .black.opacity(0.15), radius: 1, y: 1)
        .accessibilityIdentifier("reactions")
    }
}

/// A voice note: play, the waveform filling as it plays, the length, and
/// the time and ticks.
struct VoiceNote<Meta: View>: View {
    let roomId: Int64
    let key: String
    let duration: Int64
    let waveform: [UInt8]
    let own: Bool
    /// Transcribe (on this device), where it is offered.
    let transcribe: (() -> Void)?
    let transcribing: Bool
    /// The voice note's message and its chat (the queue follows on from it).
    let message: ChatMessage
    let chat: ChatModel?
    @ViewBuilder let meta: () -> Meta
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.colorScheme) private var scheme
    @Environment(\.voicePlayer) private var shared
    @State private var standalone = VoicePlayer()
    /// The chat's player; a note drawn outside a chat (a thread) its own.
    private var player: VoicePlayer { shared ?? standalone }
    private var mine: Bool { player.key == key }

    var body: some View {
        // One line where it fits. Where it does not (a Transcribe button and
        // the larger text sizes), the length, the marks and the time take a
        // line of their own under the waveform, never past the bubble's
        // edge: a row wider than the bubble drew its time outside it.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) {
                playing
                details
            }
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 10) { playing }
                HStack(spacing: 10) { details }
            }
        }
    }

    /// Play or pause, and the waveform filling as it plays.
    @ViewBuilder private var playing: some View {
        Button { Task { await toggle() } } label: {
            HearthIcon(name: mine && player.playing ? "ic_pause" : "ic_play", size: 18)
                .foregroundStyle(.white)
                .frame(width: 36, height: 36)
                .background(Color(colours.accent), in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(mine && player.playing ? "Pause" : "Play")
        .accessibilityIdentifier("voice.play")
        // Every second bar of Hearth's 48: 24 are drawn.
        Waveform(bars: stride(from: 0, to: waveform.count, by: 2).map { waveform[$0] }, progress: mine ? player.progress : 0,
                 played: own ? TalkTheme.ownMark(Color(colours.accent), scheme) : Color(colours.accent),
                 rest: own ? TalkTheme.waveOwn : TalkTheme.waveOther)
            .frame(minWidth: 80, maxWidth: 150)
            .frame(height: 26)
    }

    /// The length, the unplayed dot, Transcribe, and the time and ticks.
    @ViewBuilder private var details: some View {
        Text(Durations.clock(ms: duration)).font(.footnote.monospacedDigit())
            .lineLimit(1)
            .fixedSize()
            .foregroundStyle(own ? TalkTheme.ownMeta : TalkTheme.otherMeta)
        // Not played yet on this device: the accent's dot.
        if let chat, !chat.played(message) {
            Circle().fill(Color(colours.accent)).frame(width: 7, height: 7)
                .accessibilityLabel("Not played")
                .accessibilityIdentifier("voice.unplayed.\(key)")
        }
        if transcribing {
            ProgressView().controlSize(.small).accessibilityIdentifier("voice.transcribing")
        } else if let transcribe {
            Button(action: transcribe) {
                HearthIcon(name: "ic_text_words", size: 18)
                    .frame(width: 30, height: 30)
                    .background((own ? Color.white : Color(colours.accent)).opacity(0.16), in: RoundedRectangle(cornerRadius: 8))
            }
            .buttonStyle(.plain)
            .foregroundStyle(own ? .white : Color(colours.accent))
            .accessibilityLabel("Transcribe")
            .accessibilityIdentifier("voice.transcribe")
        }
        meta().padding(.leading, 4)
    }

    private func toggle() async {
        guard let chat else { return }
        await player.toggle(message, in: chat, app: app)
    }
}

/// A link's card inside its bubble (the Telegram-style look): a bar in
/// the accent, the site's name, the title, the description and the
/// page's picture, as the sender's device read them. A tap opens the
/// link the chat's way.
struct LinkCardView: View {
    let card: LinkCard
    let roomId: Int64
    let key: String
    let own: Bool
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @Environment(\.openURL) private var openURL
    @State private var picture: URL?

    var body: some View {
        Button { if let u = URL(string: card.url) { openURL(u) } } label: {
            HStack(spacing: 0) {
                Rectangle().fill(own ? Color.white : Color(colours.accent)).frame(width: 3)
                VStack(alignment: .leading, spacing: 2) {
                    if !card.site.isEmpty {
                        Text(card.site).font(.subheadline.weight(.semibold)).foregroundStyle(own ? .white : Color(colours.accent))
                    }
                    if !card.title.isEmpty { Text(card.title).font(.subheadline.weight(.semibold)).lineLimit(2) }
                    if !card.text.isEmpty { Text(card.text).font(.subheadline).lineLimit(3) }
                    if card.hasPicture {
                        Group {
                            if let picture { FileImage(url: picture, fill: true) } else { Color.secondary.opacity(0.12) }
                        }
                        .frame(height: 130)
                        .frame(maxWidth: .infinity)
                        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .padding(.top, 4)
                    }
                }
                .multilineTextAlignment(.leading)
                .padding(8)
                Spacer(minLength: 0)
            }
            .background(own ? TalkTheme.quoteOwn : Color(colours.accent).opacity(0.08))
            .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("linkcard.\(key)")
        .task(id: key) {
            guard card.hasPicture else { return }
            picture = try? await app.talk?.previewPicture(roomId: roomId, key: key)
        }
    }
}
