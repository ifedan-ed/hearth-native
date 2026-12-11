// The call screen (direction B, FaceTime's way): the other person's video
// full screen (their photo, dimmed, while there is none), the name and the
// call's time at the top left, switch camera at the top right, one's own
// camera in a rounded tile, and one dark glass bar at the foot: mute
// (white while muted), speaker, video, end (red). With two or more others
// (a group's call), a grid of them in pages of four (CallGrid: whoever
// speaks is on the first page), swiped through.

import HearthKit
import SwiftUI
import TalkKit

struct CallView: View {
    let call: CallModel
    @Environment(TalkAppModel.self) private var app
    @Environment(\.calls) private var calls
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 62
    /// The round controls grow with the text up to 1.3 times: four still
    /// fit across a phone.
    private var button: CGFloat { min(scaled, 62 * 1.3) }

    var body: some View {
        // The name, the time and the controls inside the safe area; the
        // video and its shades full-bleed behind, never sizing the screen.
        VStack(alignment: .leading, spacing: 0) {
            top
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
    /// them when there are more.
    private var grid: some View {
        let pages = CallGrid.pages(call.people)
        return TabView {
            ForEach(Array(pages.enumerated()), id: \.offset) { _, page in
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)], spacing: 8) {
                    ForEach(page) { person in tile(person) }
                }
                .frame(maxHeight: .infinity, alignment: .top)
            }
        }
        .tabViewStyle(.page(indexDisplayMode: pages.count > 1 ? .always : .never))
        .accessibilityIdentifier("call.grid")
    }

    /// One of the others: their camera, or their initials; a white ring
    /// while they speak.
    private func tile(_ person: CallPerson) -> some View {
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        return ZStack(alignment: .bottomLeading) {
            Color(white: 0.15)
            if person.video, let video = calls?.stage?.video(for: person.id) {
                video
            } else {
                Initial(name: person.name, tone: Initials.tone(id: Int64(person.name.unicodeScalars.reduce(UInt32(0)) { $0 &+ $1.value })), size: 72)
                    .clipShape(Circle())
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            Text(person.name)
                .font(.footnote)
                .lineLimit(1)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(.black.opacity(0.45), in: RoundedRectangle(cornerRadius: 8))
                .padding(8)
        }
        .aspectRatio(0.8, contentMode: .fit)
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
                    Text(call.reconnecting ? "Reconnecting…" : call.elapsed(at: context.date) ?? phaseLabel)
                        .font(.subheadline.monospacedDigit())
                        .opacity(0.85)
                }
                .accessibilityIdentifier("call.time")
            }
            .shadow(color: .black.opacity(0.3), radius: 6, y: 1)
            Spacer()
            VStack(alignment: .trailing, spacing: 12) {
                if call.camera {
                    Button { Task { await call.switchCamera() } } label: {
                        HearthIcon(name: "ic_camera_switch", size: 24).frame(width: 44, height: 44)
                    }
                    .buttonStyle(.plain)
                    .glass(Circle())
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
