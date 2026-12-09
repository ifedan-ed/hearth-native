// One message in the chat's column, as direction B draws it: text in a
// bubble (own on the accent's gradient, others' on the fill) with the time
// and ticks at the end of the last line; a photo alone with its caption as
// a bubble under it; a voice note with its waveform; a sticker or GIF on
// its own (a tap opens it full screen); the quote of a reply at the top;
// the reactions in a chip over the bubble's foot. A message no member wrote
// (a bot's, a guest's) has its writer's name over its run; a poll is a
// bubble of answers to vote on; a bot's refusal reads in italics.

import HearthKit
import SwiftUI
import TalkKit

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
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @ScaledMetric(relativeTo: .body) private var photoScaled: CGFloat = 236
    @ScaledMetric(relativeTo: .body) private var stickerScaled: CGFloat = 176
    /// Pictures grow a little with the text (1.25 times at most): the
    /// column keeps room for the bubbles beside them.
    private var photoSide: CGFloat { min(photoScaled, 236 * 1.25) }
    private var stickerSide: CGFloat { min(stickerScaled, 176 * 1.2) }

    private var message: ChatMessage { item.message }
    private var own: Bool { message.own }

    var body: some View {
        VStack(alignment: own ? .trailing : .leading, spacing: 3) {
            // No member wrote it: whose it is (the server's, a guest's).
            if item.startsRun && !own && message.senderId <= 0 && !message.senderName.isEmpty {
                WriterLine(message: message)
            }
            content
            if !message.reactions.isEmpty {
                ReactionChip(reactions: message.reactions)
                    .padding(own ? .trailing : .leading, 12)
                    .padding(.top, -11)
            }
        }
        .frame(maxWidth: .infinity, alignment: own ? .trailing : .leading)
        // A bubble reads as one element; a photo or sticker keeps its own
        // (a button that opens it full screen) inside the message.
        .accessibilityElement(children: opensMedia ? .contain : .combine)
        .accessibilityIdentifier("message.\(message.key)")
    }

    /// The message is a picture that opens full screen on a tap.
    private var opensMedia: Bool {
        switch message.body {
        case .photo, .video, .sticker, .gif, .xkcd: true
        default: false
        }
    }

    @ViewBuilder private var content: some View {
        switch message.body {
        case .photo(_, let caption), .video(_, let caption):
            photo
            if !caption.isEmpty { bubble { textBody(caption, linked: true) } }
        case .sticker, .gif, .xkcd:
            sticker
        case .voice(_, let duration, let waveform):
            bubble(padding: EdgeInsets(top: 8, leading: 8, bottom: 8, trailing: 14)) {
                VoiceNote(roomId: roomId, key: message.key, duration: duration, waveform: waveform, own: own, time: item.time,
                          status: own ? message.status : nil)
            }
        case .notice(let text):
            Text(text)
                .font(.footnote)
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity)
        case .deleted:
            bubble { textBody("Deleted", italic: true) }
        case .poll(let question, let options):
            bubble { PollView(question: question, options: options, vote: react) }
        case .text(let text):
            bubble { textBody(text, italic: message.refused, linked: true) }
        default:
            bubble { textBody(message.summary) }
        }
    }

    // MARK: Bubbles

    /// The bubble: B's corners (tight where the run continues), the own
    /// gradient or the others' fill, the quote of a reply at its top.
    private func bubble<C: View>(padding: EdgeInsets = EdgeInsets(top: 9, leading: 14, bottom: 9, trailing: 14),
                                 @ViewBuilder _ inner: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if let quote = message.replyTo {
                QuoteView(quote: quote, quoted: quoted, roomId: roomId, own: own)
            }
            inner()
        }
        .padding(padding)
        .foregroundStyle(own ? TalkTheme.ownText : TalkTheme.otherText)
        .background(own ? AnyShapeStyle(TalkTheme.own) : AnyShapeStyle(TalkTheme.other), in: shape)
        .frame(maxWidth: maxWidth, alignment: own ? .trailing : .leading)
    }

    /// Text with the time and ticks at the end of its last line: the meta
    /// is drawn over the corner, and the same words in clear reserve its
    /// room so the last line wraps around it. `linked`: the text is the
    /// message's own words, drawn with their links (item.parts). A word
    /// wider than the bubble (a long address, a key) breaks anywhere, as
    /// Text does when a line has no other place to break.
    private func textBody(_ text: String, italic: Bool = false, linked: Bool = false) -> some View {
        ZStack(alignment: .bottomTrailing) {
            (Text(linked ? words : AttributedString(text)).italic(italic)
                + Text(verbatim: "   " + metaReserve).font(.caption2).foregroundColor(.clear))
                .font(.body)
                // A link's colour is the text's tint: white (underlined) on
                // one's own blue, the accent on the others' grey, as the web.
                .tint(own ? TalkTheme.ownText : Color(colours.accent))
                .fixedSize(horizontal: false, vertical: true)
            meta.offset(y: 2)
        }
    }

    /// The message's words with each link a link: a tap opens it through
    /// the chat's openURL (MessageLinks); a long link reads shortened.
    private var words: AttributedString {
        var out = AttributedString()
        for part in item.parts {
            var run = AttributedString(Self.breakable(part.text))
            if let url = part.link?.url {
                run.link = url
                if own { run.underlineStyle = .single }
            }
            out += run
        }
        return out
    }

    /// A word longer than this may break after any of its letters.
    private static let longWord = 24

    /// `text` with a zero-width space after each letter of its long words
    /// (an address, a key), so a line breaks inside them where it ends.
    /// Text alone breaks such a word with a hyphen, which reads as part
    /// of an address. Only the drawing has them: copying takes the
    /// message's own text.
    private static func breakable(_ text: String) -> String {
        var out = ""
        for word in text.split(omittingEmptySubsequences: false, whereSeparator: \.isWhitespace) {
            let end = word.endIndex < text.endIndex ? String(text[word.endIndex]) : ""
            out += word.count > longWord ? word.map(String.init).joined(separator: "\u{200B}") : String(word)
            out += end
        }
        return out
    }

    /// The time and one's ticks in a bubble.
    private var meta: some View {
        HStack(spacing: 3) {
            Text(item.time).font(.caption2.monospacedDigit())
            if own { Ticks(status: message.status, colour: TalkTheme.ownMeta, read: .white, height: 10) }
        }
        .foregroundStyle(own ? TalkTheme.ownMeta : TalkTheme.otherMeta)
    }

    /// Room kept for the meta: the time and, for one's own, the ticks.
    private var metaReserve: String { item.time + (own ? "  ✓✓" : "") }

    /// B's corners: 20, and 6 where the run goes on (the side facing the
    /// sender's next or previous bubble).
    private var shape: UnevenRoundedRectangle {
        let top: CGFloat = item.startsRun ? 20 : 6
        let bottom: CGFloat = item.endsRun ? 20 : 6
        return own
            ? UnevenRoundedRectangle(topLeadingRadius: 20, bottomLeadingRadius: 20, bottomTrailingRadius: bottom,
                                     topTrailingRadius: top, style: .continuous)
            : UnevenRoundedRectangle(topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: 20,
                                     topTrailingRadius: 20, style: .continuous)
    }

    /// About three quarters of the column (286 pt on a 390 pt iPhone).
    private var maxWidth: CGFloat { 286 * max(1, photoSide / 236) }

    // MARK: Media

    private var photo: some View {
        Button { openMedia(message) } label: {
            AttachmentImage(roomId: roomId, key: message.key, fill: true)
                .frame(width: photoSide, height: photoSide)
                .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                .overlay(alignment: .bottomTrailing) {
                    if case .photo(_, let caption) = message.body, caption.isEmpty {
                        meta
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(.black.opacity(0.32), in: Capsule())
                            .padding(10)
                    }
                }
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Photo")
    }

    private var sticker: some View {
        Button { openMedia(message) } label: {
            AttachmentImage(roomId: roomId, key: message.key, fill: false)
                .frame(width: stickerSide, height: stickerSide)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel("Sticker")
        .accessibilityIdentifier("sticker.\(message.key)")
    }
}

/// An attachment's picture (a photo, a sticker), fetched by the core and
/// kept on the device.
struct AttachmentImage: View {
    let roomId: Int64
    let key: String
    let fill: Bool
    @Environment(TalkAppModel.self) private var app
    @State private var url: URL?

    var body: some View {
        Group {
            if let url { FileImage(url: url, fill: fill) } else { Color.secondary.opacity(0.12) }
        }
        .task(id: key) { url = try? await app.talk?.attachment(roomId: roomId, key: key) }
    }
}

/// A reply's quote at the top of a bubble: a bar, the name, one line, and
/// the photo's thumbnail when the quoted message is a photo.
struct QuoteView: View {
    let quote: Quote
    let quoted: ChatMessage?
    let roomId: Int64
    let own: Bool
    @Environment(\.colours) private var colours

    var body: some View {
        HStack(spacing: 8) {
            Capsule()
                .fill(own ? Color.white : Color(colours.accent))
                .frame(width: 3)
                .padding(.vertical, 6)
            VStack(alignment: .leading, spacing: 1) {
                Text(quote.senderName).font(.subheadline.weight(.semibold))
                    .foregroundStyle(own ? Color.white : Color(colours.accent))
                Text(quote.text).font(.subheadline).lineLimit(1).opacity(0.78)
            }
            Spacer(minLength: 0)
            if let quoted, case .photo = quoted.body {
                AttachmentImage(roomId: roomId, key: quoted.key, fill: true)
                    .frame(width: 44, height: 44)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .padding(4)
            }
        }
        .padding(.leading, 6)
        .frame(minHeight: 52)
        .background(own ? TalkTheme.quoteOwn : TalkTheme.quoteOther, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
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

/// A voice note: play, the waveform filling as it plays, the length.
struct VoiceNote: View {
    let roomId: Int64
    let key: String
    let duration: Int64
    let waveform: [UInt8]
    let own: Bool
    let time: String
    let status: MessageStatus?
    @Environment(TalkAppModel.self) private var app
    @Environment(\.colours) private var colours
    @State private var player = VoicePlayer()

    var body: some View {
        HStack(spacing: 10) {
            Button { Task { await toggle() } } label: {
                HearthIcon(name: player.playing ? "ic_pause" : "ic_play", size: 18)
                    .foregroundStyle(own ? Color(colours.accent) : .white)
                    .frame(width: 36, height: 36)
                    .background(own ? AnyShapeStyle(Color.white) : AnyShapeStyle(Color(colours.accent)), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(player.playing ? "Pause" : "Play")
            .accessibilityIdentifier("voice.play")
            // Every second bar of Hearth's 48: B draws 24.
            Waveform(bars: stride(from: 0, to: waveform.count, by: 2).map { waveform[$0] }, progress: player.progress,
                     played: own ? .white : Color(colours.accent), rest: own ? TalkTheme.waveOwn : TalkTheme.waveOther)
                .frame(minWidth: 80, maxWidth: 150)
                .frame(height: 26)
            Text(Durations.clock(ms: duration)).font(.footnote.monospacedDigit())
                .lineLimit(1)
                .fixedSize()
                .foregroundStyle(own ? TalkTheme.ownMeta : TalkTheme.otherMeta)
            HStack(spacing: 3) {
                Text(time).font(.caption2.monospacedDigit())
                if let status { Ticks(status: status, colour: TalkTheme.ownMeta, read: .white, height: 10) }
            }
            .foregroundStyle(own ? TalkTheme.ownMeta : TalkTheme.otherMeta)
            .lineLimit(1)
            .fixedSize()
            .padding(.leading, 6)
        }
    }

    private func toggle() async {
        if player.playing { player.pause(); return }
        guard let url = try? await app.talk?.attachment(roomId: roomId, key: key) else { return }
        player.play(url)
    }
}
