// The chat's one bottom bar: attach (+) in a glass circle, the field in a
// glass capsule, the sticker button and camera beside the text, and
// the microphone (held to record a voice note) that becomes Send while
// there is text. A reply or edit being written shows its quote above, and
// the preview of the draft's link the same way. Selected words offer
// Format in the edit menu (ComposerField). Held, the microphone records:
// slide left to throw it away, slide up to lock it, after which a locked
// bar holds the time, Discard, pause and Send. `/xkcd` and words sent
// opens the picker's comics. As a safe-area inset of the chat it rides on
// the keyboard: the field is never hidden.

import HearthKit
import SwiftUI
import TalkKit

struct ComposerBar: View {
    @Bindable var chat: ChatModel
    let attach: () -> Void
    let camera: () -> Void
    /// Opens the picker at a tab, with words to look for.
    let pick: (PickerTab, String) -> Void
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.horizontalSizeClass) private var width
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @State private var recorder = VoiceRecorder()
    /// Where the held microphone's finger went.
    @State private var slide: VoiceSlide = .holding
    /// The microphone is held (the recording may still be starting).
    @State private var pressing = false
    /// Slid up: the recording goes on without the finger.
    @State private var locked = false
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 44
    /// At accessibility sizes on a phone, put the two shortcuts above
    /// Attach and Record so the whole middle is available for typing.
    /// The buttons stay in place as the camera gives way to a draft.
    private var paired: Bool { width == .compact && typeSize.isAccessibilitySize }
    private var side: CGFloat { min(scaled, 44 * 1.5) }
    private var buttonSide: CGFloat { paired ? 44 : side }
    private let pairSpacing: CGFloat = 4
    private var accent: Color { Color(colours.accent) }
    private var danger: Color { Color(colours.danger) }

    var body: some View {
        VStack(spacing: 8) {
            if let editing = chat.editing { editBar(editing) }
            if let reply = chat.replyingTo { replyBar(reply) }
            if let card = chat.linkPreview { previewBar(card) }
            if locked && recorder.recording {
                lockedBar
            } else {
                HStack(alignment: .bottom, spacing: 10) {
                    VStack(spacing: pairSpacing) {
                        if paired && !recorder.recording { stickersButton.glass(Circle()) }
                        attachButton
                    }
                    field
                    VStack(spacing: pairSpacing) {
                        if paired && !recorder.recording && chat.draft.isEmpty { cameraButton.glass(Circle()) }
                        action
                    }
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
        // The column leaves six points above the bar. Fade across that gap
        // and the top padding so only the ground shows through the glass.
        .background {
            TalkTheme.ground
                .ignoresSafeArea(edges: .bottom)
                .overlay(alignment: .top) {
                    if !reduceTransparency {
                        LinearGradient(colors: [TalkTheme.ground.opacity(0), TalkTheme.ground], startPoint: .top, endPoint: .bottom)
                            .frame(height: 12)
                            .offset(y: -12)
                    }
                }
                .allowsHitTesting(false)
        }
        .padding(.top, 6)
    }

    // MARK: Attach and shortcuts

    private var attachButton: some View {
        Button(action: attach) {
            // The whole circle takes the tap. On iPad a tap on the icon's
            // own centre missed without an explicit content shape.
            HearthIcon(name: "ic_add", size: 22).frame(width: buttonSide, height: buttonSide).contentShape(Circle())
        }
        .buttonStyle(.plain)
        .glass(Circle())
        .accessibilityLabel("Attach")
        .accessibilityIdentifier("composer.attach")
    }

    private var stickersButton: some View {
        Button { pick(.stickers, "") } label: { shortcut("ic_sticker") }
            .buttonStyle(.plain)
            .accessibilityLabel("Stickers and GIFs")
            .accessibilityIdentifier("composer.stickers")
    }

    private var cameraButton: some View {
        Button(action: camera) { shortcut("ic_camera") }
            .buttonStyle(.plain)
            .accessibilityLabel("Camera")
            .accessibilityIdentifier("composer.camera")
    }

    /// The shortcut has its own circle when it sits outside the field.
    private func shortcut(_ icon: String) -> some View {
        HearthIcon(name: icon, size: 23)
            .foregroundStyle(Color(colours.muted))
            .frame(width: paired ? buttonSide : 23, height: buttonSide)
            .contentShape(Rectangle())
    }

    // MARK: The field

    @ViewBuilder private var field: some View {
        HStack(alignment: .bottom, spacing: 8) {
            if recorder.recording {
                TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                    HStack(spacing: 8) {
                        Circle().fill(.red).frame(width: 9, height: 9)
                        Text(Durations.clock(seconds: Int(recorder.elapsed)))
                            .font(.body.monospacedDigit())
                        Spacer()
                        // Slid up, the recording locks; slid left past the
                        // mark, letting go deletes.
                        HearthIcon(name: "ic_lock_open", size: 18).foregroundStyle(.secondary)
                            .accessibilityIdentifier("composer.lockHint")
                        HearthIcon(name: "ic_delete", size: 20)
                            .foregroundStyle(slide == .discarding ? danger : .secondary)
                    }
                }
                .frame(minHeight: side)
                .accessibilityIdentifier("composer.recording")
            } else {
                ComposerField(text: Binding { chat.draft } set: { chat.write($0) }, format: { mark, sel in chat.format(mark, selection: sel) })
                    .frame(minHeight: side - 2)
                if !paired {
                    stickersButton
                    if chat.draft.isEmpty { cameraButton }
                }
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, 12)
        .frame(minHeight: paired && !recorder.recording ? 2 * buttonSide + pairSpacing : side)
        // Plain glass: the interactive kind takes the touch the field needs.
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: side / 2, style: .continuous))
    }

    // MARK: Locked recording

    /// Locked: Discard, the time with pause, and Send, in the bar's glass.
    private var lockedBar: some View {
        HStack(spacing: 10) {
            Button { _ = recorder.stop(discard: true); unlock() } label: {
                HearthIcon(name: "ic_delete", size: 22).foregroundStyle(danger).frame(width: side, height: side).contentShape(Circle())
            }
            .buttonStyle(.plain)
            .glass(Circle())
            .accessibilityLabel("Discard")
            .accessibilityIdentifier("composer.discard")
            HStack(spacing: 8) {
                Circle().fill(recorder.paused ? Color.secondary : .red).frame(width: 9, height: 9)
                TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                    Text(Durations.clock(seconds: Int(recorder.elapsed))).font(.body.monospacedDigit())
                }
                Spacer()
                Button { recorder.togglePause() } label: {
                    HearthIcon(name: recorder.paused ? "ic_mic" : "ic_pause", size: 20).frame(width: 36, height: side).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(recorder.paused ? "Go on recording" : "Pause")
                .accessibilityIdentifier("composer.pause")
            }
            .padding(.leading, 16)
            .padding(.trailing, 8)
            .frame(minHeight: side)
            .glassEffect(.regular, in: Capsule())
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("composer.locked")
            Button { sendRecording() } label: {
                HearthIcon(name: "ic_send", size: 20).foregroundStyle(.white)
                    .frame(width: side, height: side).background(accent, in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send")
            .accessibilityIdentifier("composer.sendVoice")
        }
    }

    /// The locked bar is done: the microphone's next press starts afresh
    /// (the press that locked ended with its view, never told).
    private func unlock() {
        locked = false
        pressing = false
        slide = .holding
    }

    private func sendRecording() {
        unlock()
        if let note = recorder.stop() {
            chat.sendVoice(path: note.url.path, durationMs: note.durationMs, waveform: note.waveform)
        }
    }

    // MARK: Send or record

    /// Send later: a few times, a custom one, the chat's scheduled messages.
    @ViewBuilder private var laterMenu: some View {
        Section("Send later") {
            ForEach(Array(LaterPreset.presets(now: .now, calendar: chat.laterCalendar).enumerated()), id: \.offset) { _, p in
                Button { Task { await chat.schedule(at: p.date) } } label: {
                    Label(Self.label(p, zone: chat.zone), image: "ic_clock")
                }
                .accessibilityIdentifier("later.preset")
            }
            Button { chat.laterSheet = .custom } label: { Label("Custom time", image: "ic_calendar") }
                .accessibilityIdentifier("later.custom")
        }
        if let n = chat.chat?.scheduled, n > 0 {
            Button { chat.laterSheet = .list } label: { Label("Scheduled messages (\(n))", image: "ic_clock") }
                .accessibilityIdentifier("later.list")
        }
    }

    /// A menu time in the person's zone.
    private static func label(_ p: LaterPreset, zone: TimeZone) -> String {
        let time = p.date.formatted(Date.FormatStyle(date: .omitted, time: .shortened, timeZone: zone))
        switch p {
        case .today: return "Later today, \(time)"
        case .tomorrow: return "Tomorrow, \(time)"
        case .monday: return "\(p.date.formatted(Date.FormatStyle(timeZone: zone).weekday(.wide))), \(time)"
        }
    }

    @ViewBuilder private var action: some View {
        if chat.canSend && !recorder.recording {
            Button { send() } label: {
                HearthIcon(name: "ic_send", size: 20)
                    .foregroundStyle(.white)
                    .frame(width: buttonSide, height: buttonSide)
                    .background(accent, in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send")
            .accessibilityIdentifier("composer.send")
            // Touch and hold: Send later.
            .contextMenu { if chat.editing == nil { laterMenu } }
        } else {
            HearthIcon(name: recorder.recording ? "ic_mic_on" : "ic_mic", size: 22)
                .foregroundStyle(recorder.recording ? Color.white : Color.primary)
                .frame(width: buttonSide, height: buttonSide)
                .background(recorder.recording ? AnyShapeStyle(accent) : AnyShapeStyle(Color.clear), in: Circle())
                .contentShape(Circle())
                .glass(Circle())
                .scaleEffect(recorder.recording ? 1.25 : 1)
                .animation(.spring(duration: 0.2), value: recorder.recording)
                .gesture(hold)
                .accessibilityLabel("Voice note")
                .accessibilityHint("Hold to record")
                .accessibilityIdentifier("composer.mic")
        }
    }

    /// Sends the draft, or for `/xkcd` and words opens the picker's comics.
    private func send() {
        if chat.editing == nil, let q = SlashXkcd.query(chat.draft) {
            chat.draft = ""
            pick(.xkcd, q)
            return
        }
        chat.send()
    }

    /// Held: records; up locks; let go sends; let go slid left discards.
    private var hold: some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { value in
                guard !locked else { return }
                slide = VoiceSlide.of(dx: value.translation.width, dy: value.translation.height)
                if slide == .locked, recorder.recording { locked = true }
                guard !pressing else { return }
                pressing = true
                Task {
                    _ = await recorder.start()
                    // Let go before the microphone was ready: nothing to send.
                    if !pressing && !locked { _ = recorder.stop(discard: true) }
                }
            }
            .onEnded { _ in
                pressing = false
                defer { slide = .holding }
                guard !locked else { return }
                if let note = recorder.stop(discard: slide == .discarding) {
                    chat.sendVoice(path: note.url.path, durationMs: note.durationMs, waveform: note.waveform)
                }
            }
    }

    // MARK: Over the bar

    /// A strip over the bar: an icon or the quote's mark, a title and a
    /// line, and its close.
    private func strip<Mark: View>(@ViewBuilder mark: () -> Mark, title: String, line: String, close: String, id: String,
                                   _ dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            mark()
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(accent).lineLimit(1)
                Text(line).font(.subheadline).foregroundStyle(Color(colours.muted)).lineLimit(1)
            }
            Spacer()
            Button(action: dismiss) { HearthIcon(name: "ic_close", size: 18).frame(width: 32, height: 32).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel(close)
                .accessibilityIdentifier(id)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .glass(RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    /// Editing one's own message: what it said, and Cancel.
    private func editBar(_ message: ChatMessage) -> some View {
        strip(mark: { HearthIcon(name: "ic_edit", size: 18).foregroundStyle(accent) }, title: "Edit message", line: message.summary,
              close: "Cancel edit", id: "composer.edit.cancel") { chat.cancelEdit() }
    }

    private func replyBar(_ message: ChatMessage) -> some View {
        strip(mark: { Capsule().fill(accent).frame(width: 3, height: 34) }, title: message.senderName, line: message.summary,
              close: "Cancel reply", id: "composer.reply.cancel") { chat.cancelReply() }
    }

    /// The preview of the draft's link, made by this device: sent with
    /// the words unless closed.
    private func previewBar(_ card: LinkPreviewDraft) -> some View {
        strip(mark: { HearthIcon(name: "ic_link", size: 18).foregroundStyle(accent) }, title: card.site.isEmpty ? card.title : card.site,
              line: card.title, close: "No preview", id: "composer.preview.close") { chat.dismissPreview() }
    }
}
