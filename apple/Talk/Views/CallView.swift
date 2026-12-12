// The call screen (direction B, FaceTime's way): the other person's video
// full screen (their photo, dimmed, while there is none), the name and the
// call's time at the top left, switch camera at the top right, one's own
// camera in a rounded tile, and one dark glass bar at the foot: mute
// (white while muted), speaker, video, end (red). With two or more others
// (a group's call), a grid of them in pages of four (CallGrid: whoever
// speaks is on the first page), swiped through. In a call split into
// breakout rooms (by the host, on the web) the room and its time left
// stand under the call's time, a host's broadcast over the video, and
// the room's whiteboard, once someone opens it, between the top and the
// controls (in the grid's place while shown; hidden and shown again by
// its own button).

import HearthKit
import SwiftUI
import TalkKit

struct CallView: View {
    let call: CallModel
    /// The person hid the board (it shows again by its button).
    @State private var boardHidden = false
    @Environment(TalkAppModel.self) private var app
    @Environment(\.calls) private var calls
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 62
    /// The round controls grow with the text up to 1.3 times: four still
    /// fit across a phone.
    private var button: CGFloat { min(scaled, 62 * 1.3) }

    var body: some View {
        // The name, the time and the controls inside the safe area; the
        // video and its shades full-bleed behind, never sizing the screen.
        VStack(alignment: .leading, spacing: 12) {
            top
            if let said = call.said.last { saidBanner(said) }
            if let scene = call.board, scene.shown, !boardHidden {
                BoardView(scene: scene)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if call.people.count >= 2 {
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
        // The caller's ringback, while it rings (Ringback: in CallKit's
        // audio session once it is active).
        .onChange(of: call.ringing, initial: true) { _, on in Ringback.shared.set(ringing: on) }
        .onDisappear { Ringback.shared.set(ringing: false) }
        #if HEARTH_TEST_SEAMS
        // Whether the ringback plays, for the UI tests (not drawn).
        .overlay(alignment: .topTrailing) {
            Color.clear.frame(width: 1, height: 1)
                .accessibilityElement()
                .accessibilityLabel(Ringback.shared.playing ? "playing" : "stopped")
                .accessibilityIdentifier("test.ringback")
        }
        #endif
        .onChange(of: call.phase) { _, phase in
            if case .active = phase { calls?.answered() }
            if phase == .ended {
                calls?.ended()
                app.callClosed()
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
            // The Telegram-style call: a deep blue ground, the picture in
            // the middle with rings going out while it rings.
            LinearGradient(colors: [Color(red: 0.11, green: 0.47, blue: 0.70), Color(red: 0.05, green: 0.24, blue: 0.40)],
                           startPoint: .top, endPoint: .bottom)
                .overlay {
                    ZStack {
                        if call.ringing { RingWaves() }
                        ChatAvatar(chat: chat, size: 150).clipShape(Circle())
                    }
                    .offset(y: -60)
                }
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
                    Text(call.reconnecting ? "Reconnecting…" : call.elapsed(at: context.date) ?? phaseLabel)
                        .font(.subheadline.monospacedDigit())
                        .opacity(0.85)
                }
                .accessibilityIdentifier("call.time")
                if call.breakoutRoom > 0 { roomLine }
            }
            .shadow(color: .black.opacity(0.3), radius: 6, y: 1)
            Spacer()
            VStack(alignment: .trailing, spacing: 12) {
                if call.board?.shown == true {
                    Button { boardHidden.toggle() } label: {
                        HearthIcon(name: "ic_whiteboard", size: 24).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain)
                    .background(.white.opacity(0.18), in: Circle())
                    .accessibilityLabel(boardHidden ? "Show the whiteboard" : "Hide the whiteboard")
                    .accessibilityIdentifier("call.boardToggle")
                }
                if call.camera {
                    Button { Task { await call.switchCamera() } } label: {
                        HearthIcon(name: "ic_camera_switch", size: 24).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain)
                    .background(.white.opacity(0.18), in: Circle())
                    .accessibilityLabel("Switch camera")
                    .accessibilityIdentifier("call.switch")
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
        .background(.black.opacity(0.35), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("call.said")
    }

    private var phaseLabel: String {
        switch call.phase {
        case .connecting: "Connecting"
        case .calling: "Calling"
        case .active, .ended: ""
        }
    }

    private var controls: some View {
        HStack {
            // One rule for every control: on is filled white with a dark
            // glyph, off is glass with a white one; mute and video slash
            // their glyph when the sound or the camera is off.
            control(call.muted ? "ic_mic_off" : "ic_mic_on", "Mute", on: call.muted, id: "call.mute") { Task { await call.toggleMuted() } }
            Spacer()
            control("ic_speaker", "Speaker", on: call.speaker, id: "call.speaker") { call.toggleSpeaker() }
            Spacer()
            control(call.camera ? "ic_video_on" : "ic_video_off", "Video", on: call.camera, id: "call.video") { Task { await call.toggleCamera() } }
            Spacer()
            Button { calls?.end() } label: {
                HearthIcon(name: "ic_call_end", size: 30)
                    .frame(width: button, height: button)
                    .background(Color(red: 1, green: 0.23, blue: 0.19), in: Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("End")
            .accessibilityIdentifier("call.end")
        }
        .padding(.horizontal, 14)
        .frame(height: button + 26)
        // The system's glass: the video shows through, as B's bar.
        .background(.black.opacity(0.25), in: Capsule())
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

/// Rings going out from the caller's picture while the call rings.
struct RingWaves: View {
    @State private var out = false

    var body: some View {
        ZStack {
            ForEach(0..<3) { i in
                Circle()
                    .stroke(.white.opacity(0.35), lineWidth: 1.5)
                    .frame(width: 150, height: 150)
                    .scaleEffect(out ? 2.1 : 1)
                    .opacity(out ? 0 : 0.8)
                    .animation(.easeOut(duration: 2.4).repeatForever(autoreverses: false).delay(Double(i) * 0.8), value: out)
            }
        }
        .onAppear { out = true }
        .accessibilityHidden(true)
    }
}
