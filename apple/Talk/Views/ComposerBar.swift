// The chat's bottom bar (the Telegram-style look, docs/design.md): a solid
// bar with attach, the field (the sticker button at its end) and the
// microphone that becomes Send while there is text. Over it, what is
// being written about: the message being edited or answered, and the
// preview of the draft's link. Holding the microphone records a voice
// note: slide left to throw it away, slide up to lock it, after which a
// locked panel holds the clock and the live waveform, Discard, pause and
// Send. `/xkcd` and words sent opens the picker's comics. As a safe-area
// inset of the chat it rides on the keyboard.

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
    @State private var recorder = VoiceRecorder()
    /// Where the held microphone's finger went.
    @State private var slide: VoiceSlide = .holding
    /// The microphone is held (the recording may still be starting).
    @State private var pressing = false
    /// Slid up: the recording goes on without the finger.
    @State private var locked = false
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 40
    /// The bar's round buttons grow with the text up to 1.4 times.
    private var side: CGFloat { min(scaled, 40 * 1.4) }
    private var accent: Color { Color(colours.accent) }

    var body: some View {
        VStack(spacing: 0) {
            Rectangle().fill(TalkTheme.hair).frame(height: 0.5)
            if let editing = chat.editing { editBar(editing) }
            if let reply = chat.replyingTo { replyBar(reply) }
            if let card = chat.linkPreview { previewBar(card) }
            Group {
                if locked && recorder.recording {
                    lockedPanel
                } else {
                    row
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
        }
        .background(TalkTheme.bar.ignoresSafeArea(edges: .bottom))
    }

    // MARK: The row

    private var row: some View {
        HStack(alignment: .bottom, spacing: 8) {
            if recorder.recording {
                recordingLine
            } else {
                Button(action: attach) {
                    HearthIcon(name: "ic_attach", size: 26).foregroundStyle(.secondary)
                        .frame(width: side, height: side).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Attach")
                .accessibilityIdentifier("composer.attach")
                field
            }
            action
        }
    }

    private var field: some View {
        HStack(alignment: .bottom, spacing: 6) {
            ComposerField(text: $chat.draft, format: { mark, sel in chat.format(mark, selection: sel) })
                .frame(minHeight: side - 2)
            Button { pick(.stickers, "") } label: {
                HearthIcon(name: "ic_sticker", size: 24).foregroundStyle(.secondary)
                    .frame(width: 34, height: side - 2).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Stickers and GIFs")
            .accessibilityIdentifier("composer.stickers")
            if chat.draft.isEmpty {
                Button(action: camera) {
                    HearthIcon(name: "ic_camera", size: 23).foregroundStyle(.secondary)
                        .frame(width: 30, height: side - 2).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Camera")
                .accessibilityIdentifier("composer.camera")
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 6)
        .background(TalkTheme.field, in: RoundedRectangle(cornerRadius: 19, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 19, style: .continuous).stroke(TalkTheme.fieldEdge, lineWidth: 0.7))
    }

    // MARK: Recording

    /// Held: the clock and the slide's hint in the field's place.
    private var recordingLine: some View {
        HStack(spacing: 8) {
            RecordingDot()
            clock.accessibilityIdentifier("composer.recording")
            Spacer(minLength: 4)
            HStack(spacing: 4) {
                HearthIcon(name: "ic_chevron_back", size: 16)
                Text("Slide left to cancel").lineLimit(1)
            }
            .font(.subheadline)
            .foregroundStyle(slide == .discarding ? TalkTheme.danger : .secondary)
            .offset(x: slide == .discarding ? -12 : 0)
            Spacer(minLength: 4)
        }
        .frame(minHeight: side)
        .padding(.leading, 6)
    }

    /// The recording's time to the hundredth, as the mockups.
    private var clock: some View {
        TimelineView(.periodic(from: .now, by: 0.05)) { _ in
            Text(Self.clock(recorder.elapsed)).font(.body.monospacedDigit())
        }
    }

    static func clock(_ t: TimeInterval) -> String {
        let s = Int(t), cs = Int((t - Double(s)) * 100)
        return String(format: "%d:%02d,%02d", s / 60, s % 60, cs)
    }

    /// Locked: the clock and the live waveform over Discard, pause and Send.
    private var lockedPanel: some View {
        VStack(spacing: 10) {
            HStack(spacing: 10) {
                RecordingDot(still: recorder.paused)
                clock
                Spacer(minLength: 8)
                LiveWave(levels: recorder.recent, colour: accent)
            }
            .padding(.horizontal, 14)
            .frame(minHeight: side)
            .background(TalkTheme.field.opacity(0.6), in: Capsule())
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("composer.locked")
            HStack {
                Button { _ = recorder.stop(discard: true); unlock() } label: {
                    Label { Text("Discard") } icon: { HearthIcon(name: "ic_delete", size: 22) }
                        .foregroundStyle(TalkTheme.danger)
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("composer.discard")
                Spacer()
                Button { recorder.togglePause() } label: {
                    HearthIcon(name: recorder.paused ? "ic_mic" : "ic_pause", size: 20)
                        .foregroundStyle(TalkTheme.danger)
                        .frame(width: side, height: side)
                        .overlay(Circle().stroke(TalkTheme.danger, lineWidth: 2))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(recorder.paused ? "Go on recording" : "Pause")
                .accessibilityIdentifier("composer.pause")
                Spacer()
                Button { sendRecording() } label: {
                    HearthIcon(name: "ic_send", size: 20).foregroundStyle(.white)
                        .frame(width: side, height: side).background(accent, in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Send")
                .accessibilityIdentifier("composer.sendVoice")
            }
        }
    }

    /// The locked panel is done: the microphone's next press starts afresh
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

    @ViewBuilder private var action: some View {
        if chat.canSend && !recorder.recording {
            Button { send() } label: {
                HearthIcon(name: "ic_send", size: 20).foregroundStyle(.white)
                    .frame(width: side, height: side).background(accent, in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send")
            .accessibilityIdentifier("composer.send")
            // Touch and hold: Send later.
            .contextMenu { if chat.editing == nil { laterMenu } }
        } else {
            HearthIcon(name: recorder.recording ? "ic_mic_on" : "ic_mic", size: 24)
                .foregroundStyle(recorder.recording ? Color.white : Color.secondary)
                .frame(width: side, height: side)
                .background {
                    if recorder.recording {
                        Circle().fill(accent).frame(width: side * 2, height: side * 2)
                            .background(Circle().fill(accent.opacity(0.25)).frame(width: side * 2.8, height: side * 2.8))
                    }
                }
                .overlay(alignment: .bottom) {
                    if recorder.recording { lockHint.offset(y: -side * 1.4) }
                }
                .contentShape(Circle())
                .gesture(hold)
                .accessibilityLabel("Voice note")
                .accessibilityIdentifier("composer.mic")
        }
    }

    /// Above the held microphone: slide up to lock.
    private var lockHint: some View {
        VStack(spacing: 6) {
            HearthIcon(name: slide == .locked ? "ic_lock" : "ic_lock_open", size: 20)
            HearthIcon(name: "ic_chevron_up", size: 16)
        }
        .foregroundStyle(.secondary)
        .padding(.vertical, 10)
        .frame(width: 40)
        .background(TalkTheme.bar, in: Capsule())
        .shadow(color: .black.opacity(0.12), radius: 4, y: 1)
        .accessibilityIdentifier("composer.lockHint")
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

    // MARK: Over the row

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

    /// A strip over the row: an icon, a title and a line, and its close.
    private func strip(icon: String, title: String, line: String, close: String, id: String,
                       _ dismiss: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            HearthIcon(name: icon, size: 20).foregroundStyle(accent)
            Rectangle().fill(accent).frame(width: 2, height: 34)
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(accent).lineLimit(1)
                Text(line).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer()
            Button(action: dismiss) { HearthIcon(name: "ic_close", size: 18).frame(width: 32, height: 32).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .foregroundStyle(.secondary)
                .accessibilityLabel(close)
                .accessibilityIdentifier(id)
        }
        .padding(.horizontal, 14)
        .padding(.top, 8)
    }

    private func editBar(_ message: ChatMessage) -> some View {
        strip(icon: "ic_edit", title: "Edit message", line: message.summary, close: "Cancel edit", id: "composer.edit.cancel") {
            chat.cancelEdit()
        }
    }

    private func replyBar(_ message: ChatMessage) -> some View {
        strip(icon: "ic_reply", title: message.senderName, line: message.summary, close: "Cancel reply",
              id: "composer.reply.cancel") { chat.cancelReply() }
    }

    private func previewBar(_ card: LinkPreviewDraft) -> some View {
        strip(icon: "ic_link", title: card.site.isEmpty ? card.title : card.site, line: card.title, close: "No preview",
              id: "composer.preview.close") { chat.dismissPreview() }
    }
}

/// The recording's red dot, breathing while it records.
struct RecordingDot: View {
    var still = false
    @State private var dim = false

    var body: some View {
        Circle().fill(TalkTheme.danger).frame(width: 10, height: 10)
            .opacity(dim && !still ? 0.3 : 1)
            .onAppear { withAnimation(.easeInOut(duration: 0.7).repeatForever()) { dim = true } }
            .accessibilityHidden(true)
    }
}

/// The locked recording's waveform: the latest levels as bars.
struct LiveWave: View {
    let levels: [Double]
    let colour: Color

    var body: some View {
        HStack(alignment: .center, spacing: 2) {
            ForEach(Array(levels.suffix(32).enumerated()), id: \.offset) { _, v in
                Capsule().fill(colour).frame(width: 2.5, height: 4 + 18 * v)
            }
        }
        .frame(height: 24)
        .accessibilityHidden(true)
    }
}
