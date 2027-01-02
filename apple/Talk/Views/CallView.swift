// The call screen (direction B, FaceTime's way): the other person's video
// full screen (their photo, dimmed, while there is none), the name and the
// call's time at the top left, switch camera at the top right, one's own
// camera in a rounded tile, and one dark glass bar at the foot: mute
// (white while muted), speaker, video, share screen (white while shared),
// end (red). While this phone's screen is shared it says so under the
// call's time, with Stop sharing. With two or more others
// (a group's call), a grid of them in pages of four (CallGrid: whoever
// speaks is on the first page), swiped through. In a call split into
// breakout rooms (by the host, on the web) the room and its time left
// stand under the call's time, a host's broadcast over the video, and
// the room's whiteboard (BoardScreen) is a button away, and takes the
// whole screen when someone first opens it.

import HearthKit
import SwiftUI
import TalkKit

struct CallView: View {
    let call: CallModel
    /// The phone's own look, for the whiteboard: the call is always dark.
    @Environment(\.colorScheme) private var scheme
    @Environment(TalkAppModel.self) private var app
    @Environment(\.calls) private var calls
    @Environment(\.scenePhase) private var scene
    @Environment(\.openURL) private var openURL
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 62
    /// The width the controls' bar has.
    @State private var bar: CGFloat = 0
    /// The round controls grow with the text up to 1.3 times, as far as five
    /// fit across the phone.
    private var button: CGFloat { min(scaled, 62 * 1.3, max(44, (bar - 28 - 4 * 6) / 5)) }
    /// Held to the ear: the screen goes dark there, so a cheek mutes and
    /// ends nothing. Not on the loudspeaker, nor with a picture to look at.
    private var toEar: Bool {
        call.phase != .ended && !call.speaker && !call.camera && !call.sharing && !call.remoteVideo && call.people.count < 2 && !onBoard
    }
    private var onBoard: Bool { call.board.isOpen && call.phase != .ended }

    /// The call itself, or its whiteboard: then no video is drawn, and none
    /// is sent here.
    @ViewBuilder private var screen: some View {
        if onBoard {
            BoardScreen(call: call, scheme: scheme) { if let said = call.said.last { saidBanner(said).foregroundStyle(.white) } }
        } else {
            talking
        }
    }

    private var talking: some View {
        // The name, the time and the controls inside the safe area; the
        // video and its shades full-bleed behind, never sizing the screen.
        VStack(alignment: .leading, spacing: 12) {
            top
            if let said = call.said.last { saidBanner(said) }
            if call.people.count >= 2 {
                grid.padding(.vertical, 12)
            } else {
                Spacer()
            }
            controls
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            ZStack {
                Color.black.overlay { backdrop }.clipped()
                LinearGradient(colors: [.black.opacity(0.42), .clear], startPoint: .top, endPoint: .center)
                LinearGradient(colors: [.clear, .black.opacity(0.42)], startPoint: .center, endPoint: .bottom)
            }
            .ignoresSafeArea()
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
    }

    var body: some View {
        // One view to the modifiers below, whichever of the two shows.
        ZStack { screen }
        // The caller's ringback, while it rings (Ringback: in CallKit's
        // audio session once it is active).
        .onChange(of: call.ringing, initial: true) { _, on in Ringback.shared.set(ringing: on) }
        .alert(call.problem ?? "", isPresented: Binding(get: { call.problem != nil }, set: { if !$0 { call.problemSaid() } })) {}
        // A phone on the table stays lit through the call.
        .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        .onChange(of: toEar, initial: true) { _, on in UIDevice.current.isProximityMonitoringEnabled = on }
        .onDisappear {
            Ringback.shared.set(ringing: false)
            UIApplication.shared.isIdleTimerDisabled = false
            UIDevice.current.isProximityMonitoringEnabled = false
        }
        #if HEARTH_TEST_SEAMS
        // The test observes the real tone, then signals the sample
        // peer to join. Only the sample media accepts this signal.
        .overlay(alignment: .topTrailing) {
            if Samples.manualAnswer, let peer = calls?.stage as? SampleMedia {
                Button { peer.answer() } label: {
                    Color.clear.frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Ringback.shared.playing ? "playing" : "stopped")
                .accessibilityValue(call.elapsed(at: .now) == nil ? "waiting" : "answered")
                .accessibilityIdentifier("test.ringback")
            }
        }
        // How many shapes the sample's other side has on its whiteboard.
        .overlay(alignment: .bottomTrailing) {
            if onBoard, let peer = calls?.stage as? SampleMedia {
                Color.clear.frame(width: 1, height: 1).accessibilityElement()
                    .accessibilityLabel("\(peer.otherShapes)").accessibilityIdentifier("test.otherBoard")
            }
        }
        #endif
        // What could not be asked for behind the lock screen, or was
        // allowed in Settings meanwhile.
        .onChange(of: scene) { _, now in
            if now == .active { Task { await call.askAgain() } }
        }
        // Setup can already have failed by the time the cover appears.
        .onChange(of: call.phase, initial: true) { _, phase in
            guard app.call === call else { return }
            // One that failed stays, with Try again.
            if phase == .ended && !call.failed {
                // Ended by someone else (the other side hung up, a host
                // ended it, it rang out or failed): "Call ended" or why
                // stands a moment first. The person's own press closes it
                // at once.
                if call.endedHere && call.error == nil {
                    app.callClosed(call)
                } else {
                    Task { [call] in
                        try? await Task.sleep(for: .seconds(1.5))
                        // Not a call started in the meantime.
                        app.callClosed(call)
                    }
                }
            }
        }
    }

    // MARK: Parts

    /// The others in pages of four, two by two; the page's dots under
    /// them when there are more. Every tile is a quarter of the page,
    /// whatever its camera's picture or the text size: a page with fewer
    /// keeps the tiles' size (a tile sized by its content overlapped the
    /// next and ran under the controls).
    private var grid: some View {
        let pages = CallGrid.pages(call.people)
        let dots = pages.count > 1
        return TabView {
            ForEach(Array(pages.enumerated()), id: \.offset) { _, page in
                GeometryReader { box in
                    let gap: CGFloat = 8
                    let size = CGSize(width: (box.size.width - gap) / 2, height: (box.size.height - gap) / 2)
                    VStack(spacing: gap) {
                        ForEach(0..<2, id: \.self) { row in
                            HStack(spacing: gap) {
                                ForEach(0..<2, id: \.self) { column in
                                    let at = row * 2 + column
                                    if at < page.count {
                                        tile(page[at]).frame(width: size.width, height: size.height)
                                    } else {
                                        Color.clear.frame(width: size.width, height: size.height)
                                    }
                                }
                            }
                        }
                    }
                }
                // Room for the page's dots under the tiles.
                .padding(.bottom, dots ? 28 : 0)
            }
        }
        .tabViewStyle(.page(indexDisplayMode: dots ? .always : .never))
        .accessibilityIdentifier("call.grid")
    }

    /// One of the others: their camera, or their initials; a white ring
    /// while they speak. The ground sizes the tile; the camera and the
    /// name are laid over it, so neither can make it larger.
    private func tile(_ person: CallPerson) -> some View {
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        return Color(white: 0.15)
            .overlay {
                if person.video, let video = calls?.stage?.video(for: person.id) {
                    video
                } else {
                    Initial(name: person.name, tone: Initials.tone(id: Int64(person.name.unicodeScalars.reduce(UInt32(0)) { $0 &+ $1.value })), size: 72)
                        .clipShape(Circle())
                }
            }
            .overlay(alignment: .bottomLeading) {
                Text(person.name)
                    .font(.footnote)
                    .lineLimit(1)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(.black.opacity(0.45), in: RoundedRectangle(cornerRadius: 8))
                    .padding(8)
            }
            .clipShape(shape)
            .overlay { if person.speaking { shape.stroke(.white, lineWidth: 2) } }
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("call.tile.\(person.id)")
    }

    /// The other side's video, else their picture dimmed and blurred.
    @ViewBuilder private var backdrop: some View {
        if call.people.count >= 2 {
            Color.black
        } else if call.remoteVideo, let video = calls?.stage?.remoteVideo {
            video
        } else if let chat = try? app.talk?.room(id: call.roomId) {
            ChatAvatar(chat: chat, size: 600)
                .blur(radius: 40)
                .overlay(Color.black.opacity(0.35))
                .overlay { ChatAvatar(chat: chat, size: 120) }
        } else {
            Color.black
        }
    }

    private var top: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 2) {
                Text(call.title)
                    .font(.title2.weight(.semibold))
                    .lineLimit(1)
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    Text(call.onHold ? "On hold" : call.reconnecting ? "Reconnecting…" : call.elapsed(at: context.date) ?? phaseLabel)
                        .font(.subheadline.monospacedDigit())
                        .opacity(0.85)
                }
                .accessibilityIdentifier("call.time")
                if call.breakoutRoom > 0 { roomLine }
                if call.sharing {
                    Text("Sharing your screen")
                        .font(.subheadline.weight(.semibold))
                        .accessibilityIdentifier("call.sharing")
                    noticeButton("Stop sharing", id: "call.stopSharing") { call.toggleSharing() }
                }
                if call.failed {
                    noticeButton("Try again", id: "call.retry") { calls?.retry(call) }
                } else if call.onHold {
                    noticeButton("Resume", id: "call.resume") { calls?.resume() }
                } else if call.phase != .ended, let trouble = call.trouble {
                    notice(trouble)
                }
                if call.mayEndForEveryone && call.phase != .ended { endForEveryone }
            }
            .shadow(color: .black.opacity(0.3), radius: 6, y: 1)
            Spacer()
            VStack(alignment: .trailing, spacing: 12) {
                if case .active = call.phase {
                    Button { call.board.open() } label: {
                        HearthIcon(name: "ic_whiteboard", size: 24).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain)
                    .glass(Circle())
                    .accessibilityLabel("Show the whiteboard")
                    .accessibilityIdentifier("call.boardToggle")
                }
                if call.camera {
                    Button { Task { await call.switchCamera() } } label: {
                        HearthIcon(name: "ic_camera_switch", size: 24).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain)
                    .glass(Circle())
                    .accessibilityLabel("Switch camera")
                    .accessibilityIdentifier("call.switch")
                    if calls?.stage?.effects == true { VideoEffectsButton() }
                    if let own = calls?.stage?.localVideo {
                        own
                            .frame(width: 112, height: 164)
                            .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
                            .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(.white.opacity(0.3), lineWidth: 0.5))
                            .shadow(color: .black.opacity(0.35), radius: 12, y: 8)
                            .accessibilityIdentifier("call.self")
                    }
                }
            }
        }
        .padding(.top, 8)
    }

    /// A host's End for everyone: red words on glass, under the call's
    /// lines (the web's sits in the call's top bar).
    private var endForEveryone: some View {
        Button { Task { await call.endForEveryone() } } label: {
            Text("End for everyone")
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(Color(red: 1, green: 0.42, blue: 0.38))
                .padding(.horizontal, 16)
                .frame(minHeight: 44)
        }
        .buttonStyle(.plain)
        .glass(Capsule())
        .padding(.top, 10)
        .accessibilityIdentifier("call.endAll")
    }

    /// What the call goes on without, and the button that mends it.
    @ViewBuilder private func notice(_ trouble: CallTrouble) -> some View {
        let words = switch trouble {
        case .noSound: "This call has no sound"
        case .microphoneNotAllowed: "Your microphone is not allowed"
        case .cameraNotAllowed: "Your camera is not allowed"
        case .cameraUnavailable: "Your camera is not available"
        case .screenNotShared: "Your screen could not be shared"
        }
        Text(words)
            .font(.subheadline.weight(.semibold))
            .padding(.top, 8)
            .accessibilityIdentifier("call.trouble")
        switch trouble {
        case .noSound:
            noticeButton("Try again", id: "call.soundRetry") { calls?.retrySound() }
        case .microphoneNotAllowed, .cameraNotAllowed:
            noticeButton("Allow", id: "call.allow") {
                Task {
                    if await !call.askAgain(), let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
                }
            }
        case .cameraUnavailable, .screenNotShared:
            EmptyView()
        }
    }

    private func noticeButton(_ words: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(words)
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 16)
                .frame(minHeight: 44)
        }
        .buttonStyle(.plain)
        .glass(Capsule())
        .padding(.top, 6)
        .accessibilityIdentifier(id)
    }

    /// The breakout room this device is in, and the time left on the
    /// host's timer.
    private var roomLine: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let left = call.breakoutEnds.map { Durations.clock(seconds: max(0, Int($0.timeIntervalSince(context.date)))) }
            Text(["Room \(call.breakoutRoom)", left].compactMap { $0 }.joined(separator: " · "))
                .font(.subheadline.weight(.semibold).monospacedDigit())
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("call.room")
    }

    /// A host's broadcast to every room, until dismissed.
    private func saidBanner(_ text: String) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Text(text)
                .font(.body)
                // A line's height short of the button's 44: a single line
                // stands level with the close mark, more lines go down.
                .padding(.vertical, 11)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button { call.dismissSaid() } label: {
                HearthIcon(name: "ic_close", size: 18).frame(width: 44, height: 44)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Dismiss")
        }
        .padding(.leading, 16)
        .glass(RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("call.said")
    }

    private var phaseLabel: String {
        switch call.phase {
        case .connecting: "Connecting"
        case .calling: "Calling"
        case .active: ""
        case .ended: call.error ?? "Call ended"
        }
    }

    private var controls: some View {
        // The spaces between may close up: a width they kept for themselves
        // came on top of the one `button` leaves them, the bar outgrew the
        // phone, was measured again and grew on (at the largest text, until
        // End and the name were cut off at the screen's edges).
        HStack(spacing: 0) {
            // One rule for every control: on is filled white with a dark
            // glyph, off is glass with a white one; mute and video slash
            // their glyph when the sound or the camera is off.
            control(call.muted ? "ic_mic_off" : "ic_mic_on", "Mute", on: call.muted, id: "call.mute") { Task { await call.toggleMuted() } }
            Spacer(minLength: 0)
            control("ic_speaker", "Speaker", on: call.speaker, id: "call.speaker") { call.toggleSpeaker() }
            Spacer(minLength: 0)
            control(call.camera ? "ic_video_on" : "ic_video_off", "Video", on: call.camera, id: "call.video") { Task { await call.toggleCamera() } }
            Spacer(minLength: 0)
            control("ic_share_screen", call.sharing ? "Stop sharing" : "Share screen", on: call.sharing, id: "call.share") { call.toggleSharing() }
                .disabled(!call.mayShare)
                .opacity(call.mayShare ? 1 : 0.4)
            Spacer(minLength: 0)
            Button { if call.phase == .ended { app.callClosed(call) } else { calls?.end() } } label: {
                HearthIcon(name: "ic_call_end", size: 30)
                    .frame(width: button, height: button)
                    .background(Color(red: 1, green: 0.23, blue: 0.19), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("End")
            .accessibilityIdentifier("call.end")
        }
        .padding(.horizontal, 14)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { bar = $0 }
        .frame(height: button + 26)
        // The system's glass: the video shows through, as B's bar.
        .glassEffect(.regular, in: Capsule())
    }

    /// A round control: a soft white fill, or solid white with a dark icon
    /// while on (muted).
    private func control(_ icon: String, _ label: String, on: Bool, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HearthIcon(name: icon, size: 26)
                .foregroundStyle(on ? Color(white: 0.07) : .white)
                .frame(width: button, height: button)
                .background(on ? AnyShapeStyle(Color.white) : AnyShapeStyle(Color.white.opacity(0.18)), in: Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityAddTraits(on ? .isSelected : [])
        .accessibilityIdentifier(id)
    }
}
