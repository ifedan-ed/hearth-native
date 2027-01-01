// Talk's small shared pieces: a chat's round picture (or initials), the
// ticks, a voice note's waveform, the unread badge, a picture read from a
// file. Each is drawn as direction B draws it (docs/design.md).

import HearthKit
import ImageIO
import SwiftUI
import TalkKit
#if os(iOS)
import UIKit
#endif

/// A chat's round picture: its photo when it has one, else its initials on
/// the tone its id picks.
struct ChatAvatar: View {
    let chat: Chat
    let size: CGFloat
    @Environment(TalkAppModel.self) private var app
    @State private var picture: URL?

    var body: some View {
        ZStack {
            if let picture {
                FileImage(url: picture, fill: true)
            } else {
                Initial(name: chat.name, tone: Initials.tone(id: chat.id), size: size)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .accessibilityHidden(true)
        // Read again when the picture's version changes.
        .task(id: chat.picture) {
            guard chat.picture != 0, let talk = app.talk else { picture = nil; return }
            picture = await talk.picture(roomId: chat.id)
        }
    }
}

/// A name's initials on its tone.
struct Initial: View {
    let name: String
    let tone: Int
    let size: CGFloat

    var body: some View {
        let (back, letters) = TalkTheme.tone(tone)
        Text(Initials.of(name))
            .font(.system(size: size * 0.36, weight: .semibold))
            .foregroundStyle(letters)
            .frame(width: size, height: size)
            .background(back)
    }
}

/// A picture from a file on the device, decoded off the main thread. A
/// picture of several frames (an animated sticker's WebP, a GIF) plays,
/// while it is on the screen (a UIImageView animates only in a window).
struct FileImage: View {
    let url: URL
    /// Told when the file is no picture this device can draw.
    var undrawn: () -> Void = {}
    /// Fill the frame (cropped) rather than fit inside it.
    var fill = false
    @State private var loaded: Loaded?

    /// A still picture, or the frames of a moving one.
    enum Loaded {
        case still(Image)
        case moving(UIImage)
    }

    var body: some View {
        Group {
            switch loaded {
            case .still(let image): image.resizable().aspectRatio(contentMode: fill ? .fill : .fit)
            case .moving(let frames):
                // Never the touch's target: the UIKit view took a tap meant
                // for the button or message round it (a moving GIF in the
                // picker did not send).
                MovingImage(image: frames, fill: fill)
                    .allowsHitTesting(false)
                    .accessibilityValue("Animated")
            case nil: Color.secondary.opacity(0.12)
            }
        }
        .task(id: url) {
            loaded = await Self.load(url)
            if loaded == nil, !Task.isCancelled { undrawn() }
        }
    }

    private static func load(_ url: URL) async -> Loaded? {
        await Task.detached(priority: .userInitiated) {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
            let count = CGImageSourceGetCount(source)
            if count > 1, let moving = frames(source, count) { return .moving(moving) }
            guard let data = try? Data(contentsOf: url), let ui = UIImage(data: data)?.preparingForDisplay() else { return nil }
            return .still(Image(uiImage: ui))
        }.value
    }

    /// The frames and their total time (each frame's delay, as WebP and GIF
    /// keep it; 0.1 s where none is given).
    nonisolated private static func frames(_ source: CGImageSource, _ count: Int) -> UIImage? {
        var images: [UIImage] = []
        var total = 0.0
        for i in 0..<count {
            guard let cg = CGImageSourceCreateImageAtIndex(source, i, nil) else { continue }
            images.append(UIImage(cgImage: cg))
            let props = CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any]
            let webp = props?[kCGImagePropertyWebPDictionary] as? [CFString: Any]
            let gif = props?[kCGImagePropertyGIFDictionary] as? [CFString: Any]
            let delay = (webp?[kCGImagePropertyWebPUnclampedDelayTime] ?? webp?[kCGImagePropertyWebPDelayTime]
                ?? gif?[kCGImagePropertyGIFUnclampedDelayTime] ?? gif?[kCGImagePropertyGIFDelayTime]) as? Double
            total += (delay ?? 0) > 0.01 ? delay! : 0.1
        }
        return images.isEmpty ? nil : UIImage.animatedImage(with: images, duration: total)
    }
}

/// A picture of a chat (a photo, a sticker, a GIF, a link card's), fetched
/// by the core and kept on the device: its ground until it is here, asked
/// for again while it is on the screen (PictureLoad).
struct FetchedImage: View {
    /// What it is the picture of.
    let item: String
    /// Its message is on Hearth (one's own, only once it is sent).
    var sent = true
    /// Told when the file is no picture this device can draw.
    var undrawn: () -> Void = {}
    /// Fill the frame (cropped) rather than fit inside it.
    var fill = false
    /// How strong the grey is where the picture will be.
    var ground = 0.12
    let fetch: @MainActor (any TalkService) async throws -> URL
    @Environment(TalkAppModel.self) private var app
    @State private var load = PictureLoad()

    /// What starts the asking anew: another picture, its message sent, the
    /// connection back.
    private struct Asking: Hashable {
        let item: String
        let sent: Bool
        let streams: Int
    }

    var body: some View {
        Group {
            if let file = load.file(of: item) {
                FileImage(url: file, undrawn: undrawn, fill: fill)
            } else {
                Color.secondary.opacity(ground)
            }
        }
        .task(id: Asking(item: item, sent: sent, streams: app.streams)) {
            guard let talk = app.talk else { return }
            await load.run(item, sent: sent) { try await fetch(talk) }
        }
    }
}

/// The messages whose picture this device could not draw, by key: each is
/// shown as a file from then on, wherever it stands.
@MainActor
@Observable
final class UndrawnPictures {
    static let shared = UndrawnPictures()
    var keys: Set<String> = []

    /// Whether the message is a file to open rather than a picture.
    func opensAsFile(_ message: ChatMessage) -> Bool {
        message.body.opensAsFile(undrawn: keys.contains(message.key))
    }
}

/// A moving picture: UIKit's image view, which plays the frames.
struct MovingImage: UIViewRepresentable {
    let image: UIImage
    let fill: Bool

    func makeUIView(context: Context) -> UIImageView {
        let v = UIImageView()
        v.clipsToBounds = true
        v.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        v.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        v.setContentHuggingPriority(.defaultLow, for: .horizontal)
        v.setContentHuggingPriority(.defaultLow, for: .vertical)
        return v
    }

    func updateUIView(_ v: UIImageView, context: Context) {
        v.contentMode = fill ? .scaleAspectFill : .scaleAspectFit
        if v.image !== image {
            v.image = image
            v.startAnimating()
        }
    }
}

/// The ticks of one's own message: one for sent, two for read (Hearth has
/// no "delivered"), a clock while sending, a mark when it failed. Drawn as
/// the mockups draw them: Fluent has no double tick.
struct Ticks: View {
    let status: MessageStatus
    /// The colour of sent (and of read where read takes no colour of its own).
    let colour: Color
    /// Read's colour (white in a bubble, the accent in the list).
    let read: Color
    var height: CGFloat = 11

    var body: some View {
        // What the drawing means, for VoiceOver (a drawn tick says nothing).
        mark.accessibilityElement().accessibilityLabel(said)
    }

    private var said: String {
        switch status {
        case .sending: "Sending"
        case .failed: "Not sent"
        case .sent: "Sent"
        case .read: "Read"
        }
    }

    @ViewBuilder private var mark: some View {
        switch status {
        case .sending:
            HearthIcon(name: "ic_clock", size: height + 2).foregroundStyle(colour)
        case .failed:
            HearthIcon(name: "ic_error", size: height + 3).foregroundStyle(.red)
        case .sent:
            TickShape(double: false)
                .stroke(colour, style: StrokeStyle(lineWidth: 1.45 * height / 11, lineCap: .round, lineJoin: .round))
                .frame(width: height * 11.5 / 11, height: height)
        case .read:
            TickShape(double: true)
                .stroke(read, style: StrokeStyle(lineWidth: 1.45 * height / 11, lineCap: .round, lineJoin: .round))
                .frame(width: height * 16 / 11, height: height)
        }
    }
}

/// One check, or two overlapping (the mockups' paths on a 16 x 11 grid).
struct TickShape: Shape {
    let double: Bool

    func path(in rect: CGRect) -> Path {
        let w: CGFloat = double ? 16 : 11.5
        let sx = rect.width / w, sy = rect.height / 11
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * sx, y: rect.minY + y * sy) }
        var path = Path()
        path.move(to: p(1, 6.2))
        path.addLine(to: p(4, 9.2))
        path.addLine(to: p(10.5, 1.8))
        if double {
            path.move(to: p(7.4, 8.6))
            path.addLine(to: p(8.1, 9.2))
            path.addLine(to: p(14.6, 1.8))
        }
        return path
    }
}

/// A voice note's bars: the played part in `played`, the rest in `rest`.
struct Waveform: View {
    let bars: [UInt8]
    /// How much has played, 0 to 1.
    let progress: Double
    let played: Color
    let rest: Color

    var body: some View {
        Canvas { context, size in
            guard !bars.isEmpty else { return }
            let gap: CGFloat = 2
            let width = max(1.5, (size.width - gap * CGFloat(bars.count - 1)) / CGFloat(bars.count))
            for (i, v) in bars.enumerated() {
                let h = max(3, size.height * CGFloat(v) / 255)
                let x = CGFloat(i) * (width + gap)
                let rect = CGRect(x: x, y: (size.height - h) / 2, width: width, height: h)
                let on = Double(i) / Double(bars.count) < progress
                context.fill(Path(roundedRect: rect, cornerRadius: width / 2), with: .color(on ? played : rest))
            }
        }
        .accessibilityHidden(true)
    }
}

/// An unread count in a pill: the accent, or grey for a muted chat.
struct UnreadBadge: View {
    let count: UInt32
    let muted: Bool
    var ring: Color? = nil
    @ScaledMetric private var height: CGFloat = 22

    var body: some View {
        Text("\(count)")
            .font(.subheadline.weight(.semibold).monospacedDigit())
            .foregroundStyle(.white)
            .padding(.horizontal, 7)
            .frame(minWidth: height, minHeight: height)
            .background(muted ? AnyShapeStyle(TalkTheme.mutedBadge) : AnyShapeStyle(TintShapeStyle.tint), in: Capsule())
            .overlay { if let ring { Capsule().stroke(ring, lineWidth: 3) } }
            .accessibilityLabel("\(count) unread")
    }
}

/// A Standard room's mark (an open lock, read out as "Standard"): beside
/// the name in the chat list and the chat's header. An Encrypted room has
/// none (encrypted is what a chat is unless marked), except in the list
/// beside a Standard chat with the same person (EncryptedMark).
struct StandardMark: View {
    var size: CGFloat = 14

    var body: some View {
        Image("ic_lock_open")
            .renderingMode(.template)
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .foregroundStyle(.secondary)
            .accessibilityLabel("Standard")
    }
}

/// An Encrypted room's mark, a closed lock: shown only where it tells a
/// direct chat from the Standard one with the same person.
struct EncryptedMark: View {
    var size: CGFloat = 14

    var body: some View {
        Image("ic_lock")
            .renderingMode(.template)
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
            .foregroundStyle(.secondary)
            .accessibilityLabel("Encrypted")
    }
}

/// The mark of a chat's kind where chats are listed: a Standard room's
/// always; an Encrypted one's when the person also has a Standard chat with
/// one (two rows of one name, told apart as on the web).
struct KindMark: View {
    let chat: Chat

    var body: some View {
        if chat.standard {
            StandardMark()
        } else if chat.twin {
            EncryptedMark()
        }
    }
}

/// The name over a message no member wrote, at its run's start: a bot's
/// (with a small bot mark) or a guest's (with "Guest"), or an imported
/// writer's name.
struct WriterLine: View {
    let message: ChatMessage

    var body: some View {
        HStack(spacing: 4) {
            if message.bot {
                Image("ic_bot")
                    .renderingMode(.template)
                    .resizable()
                    .scaledToFit()
                    .frame(width: 14, height: 14)
                    .accessibilityLabel("Bot")
            }
            Text(message.senderName).font(.caption.weight(.semibold))
            if message.guest {
                Text("Guest").font(.caption)
            }
        }
        .foregroundStyle(.secondary)
        .padding(.horizontal, 14)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("writer.\(message.key)")
    }
}

/// A poll in its bubble: the question, then each answer as a button that
/// votes (the answer's emoji given as a reaction, taken back on a second
/// tap) with its count; the person's own vote ticked.
struct PollView: View {
    let question: String
    let options: [PollOption]
    let vote: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(question).font(.body.weight(.semibold))
            ForEach(Array(options.enumerated()), id: \.offset) { i, option in
                Button { vote(option.emoji) } label: {
                    HStack(spacing: 8) {
                        Image(option.mine ? "ic_selected" : "ic_unselected")
                            .renderingMode(.template)
                            .resizable()
                            .scaledToFit()
                            .frame(width: 20, height: 20)
                            .foregroundStyle(option.mine ? Color(colours.accent) : .secondary)
                        Text(option.text).frame(maxWidth: .infinity, alignment: .leading)
                        Text("\(option.votes)").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                // Past the tenth answer there is no emoji to vote with.
                .disabled(option.emoji.isEmpty)
                .accessibilityLabel("\(option.text), \(option.votes)")
                .accessibilityAddTraits(option.mine ? .isSelected : [])
                .accessibilityIdentifier("poll.option.\(i)")
            }
        }
        .frame(minWidth: 200, alignment: .leading)
    }
}
