// The chat's one bottom bar: attach (+) in a glass circle, the field in a
// glass capsule with the camera at its end, and the microphone (held to
// record a voice note) that becomes Send while there is text. A reply
// being written shows its quote above. As a safe-area inset of the chat it
// rides on the keyboard: the field is never hidden.

import HearthKit
import SwiftUI
import TalkKit

struct ComposerBar: View {
    @Bindable var chat: ChatModel
    let attach: () -> Void
    let camera: () -> Void
    @Environment(\.colours) private var colours
    @State private var recorder = VoiceRecorder()
    /// The press slid this far left: let go there, the recording goes.
    @State private var slid: CGFloat = 0
    /// The microphone is held (the recording may still be starting).
    @State private var pressing = false
    @FocusState private var focused: Bool
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 44
    /// The bar's round buttons grow with the text up to 1.5 times.
    private var side: CGFloat { min(scaled, 44 * 1.5) }

    var body: some View {
        VStack(spacing: 8) {
            if let editing = chat.editing { editBar(editing) }
            if let reply = chat.replyingTo { replyBar(reply) }
            HStack(alignment: .bottom, spacing: 10) {
                Button(action: attach) {
                    // The whole circle takes the tap: without a content
                    // shape, a tap on the icon's own centre did nothing
                    // on iPad (Expo a30d38b0), so the bar's icon buttons
                    // all name their shape.
                    HearthIcon(name: "ic_add", size: 22).frame(width: side, height: side).contentShape(Circle())
                }
                .buttonStyle(.plain)
                .glass(Circle())
                .accessibilityLabel("Attach")
                .accessibilityIdentifier("composer.attach")
                field
                action
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 6)
        .padding(.bottom, 8)
    }

    // MARK: The field

    @ViewBuilder private var field: some View {
        HStack(alignment: .bottom, spacing: 8) {
            if recorder.recording, let started = recorder.started {
                TimelineView(.periodic(from: started, by: 0.5)) { context in
                    HStack(spacing: 8) {
                        Circle().fill(.red).frame(width: 9, height: 9)
                        Text(Durations.clock(seconds: Int(context.date.timeIntervalSince(started))))
                            .font(.body.monospacedDigit())
                        Spacer()
                        // Slid left past the mark, letting go deletes.
                        HearthIcon(name: "ic_delete", size: 20)
                            .foregroundStyle(slid < -80 ? Color(colours.danger) : .secondary)
                    }
                }
                .frame(minHeight: side)
                .accessibilityIdentifier("composer.recording")
            } else {
                TextField("Message", text: $chat.draft, axis: .vertical)
                    .lineLimit(1...5)
                    .focused($focused)
                    .padding(.vertical, 11)
                    .accessibilityIdentifier("composer.field")
                if chat.draft.isEmpty {
                    Button(action: camera) {
                        HearthIcon(name: "ic_camera", size: 23).foregroundStyle(.secondary).frame(height: side).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Camera")
                    .accessibilityIdentifier("composer.camera")
                }
            }
        }
        .padding(.leading, 16)
        .padding(.trailing, 12)
        .frame(minHeight: side)
        // Plain glass: the interactive kind takes the touch the field needs.
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: side / 2, style: .continuous))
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
        if chat.canSend {
            Button { chat.send() } label: {
                HearthIcon(name: "ic_send", size: 20)
                    .foregroundStyle(.white)
                    .frame(width: side, height: side)
                    .background(Color(colours.accent), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Send")
            .accessibilityIdentifier("composer.send")
            // Touch and hold: Send later.
            .contextMenu { if chat.editing == nil { laterMenu } }
        } else {
            HearthIcon(name: recorder.recording ? "ic_mic_on" : "ic_mic", size: 22)
                .foregroundStyle(recorder.recording ? Color.white : Color.primary)
                .frame(width: side, height: side)
                .background(recorder.recording ? AnyShapeStyle(Color(colours.accent)) : AnyShapeStyle(Color.clear), in: Circle())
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

    /// Held: records; let go: sends; let go after sliding left: discards.
    private var hold: some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { value in
                slid = value.translation.width
                guard !pressing else { return }
                pressing = true
                Task {
                    _ = await recorder.start()
                    // Let go before the microphone was ready: nothing to send.
                    if !pressing { _ = recorder.stop(discard: true) }
                }
            }
            .onEnded { _ in
                pressing = false
                let discard = slid < -80
                slid = 0
                if let note = recorder.stop(discard: discard) {
                    chat.sendVoice(path: note.url.path, durationMs: note.durationMs, waveform: note.waveform)
                }
            }
    }

    /// Editing one's own message: what it said, and Cancel.
    private func editBar(_ message: ChatMessage) -> some View {
        HStack(spacing: 10) {
            HearthIcon(name: "ic_edit", size: 18).foregroundStyle(Color(colours.accent))
            VStack(alignment: .leading, spacing: 1) {
                Text("Edit message").font(.subheadline.weight(.semibold)).foregroundStyle(Color(colours.accent))
                Text(message.summary).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer()
            Button { chat.cancelEdit() } label: { HearthIcon(name: "ic_close", size: 18).frame(width: 32, height: 32).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("Cancel edit")
                .accessibilityIdentifier("composer.edit.cancel")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .glass(RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    private func replyBar(_ message: ChatMessage) -> some View {
        HStack(spacing: 10) {
            Capsule().fill(Color(colours.accent)).frame(width: 3, height: 34)
            VStack(alignment: .leading, spacing: 1) {
                Text(message.senderName).font(.subheadline.weight(.semibold)).foregroundStyle(Color(colours.accent))
                Text(message.summary).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer()
            Button { chat.cancelReply() } label: { HearthIcon(name: "ic_close", size: 18).frame(width: 32, height: 32).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("Cancel reply")
                .accessibilityIdentifier("composer.reply.cancel")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .glass(RoundedRectangle(cornerRadius: 18, style: .continuous))
    }
}
