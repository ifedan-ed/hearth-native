// The call screen (direction B, FaceTime's way): the other person's video
// full screen (their photo, dimmed, while there is none), the name and the
// call's time at the top left, switch camera at the top right, one's own
// camera in a rounded tile, and one dark glass bar at the foot: mute
// (white while muted), speaker, video, end (red).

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
        ZStack {
            // The backdrop fills the screen without sizing it (a video or
            // a large picture would push the controls off the screen).
            Color.black
                .overlay { backdrop }
                .clipped()
                .ignoresSafeArea()
            LinearGradient(colors: [.black.opacity(0.42), .clear], startPoint: .top, endPoint: .center)
                .ignoresSafeArea()
            LinearGradient(colors: [.clear, .black.opacity(0.42)], startPoint: .center, endPoint: .bottom)
                .ignoresSafeArea()
            VStack(alignment: .leading, spacing: 0) {
                top
                Spacer()
                controls
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 12)
        }
        .foregroundStyle(.white)
        .environment(\.colorScheme, .dark)
        .onChange(of: call.phase) { _, phase in
            if phase == .ended {
                calls?.ended()
                app.callClosed()
            }
        }
    }

    // MARK: Parts

    /// The other side's video, else their picture dimmed and blurred.
    @ViewBuilder private var backdrop: some View {
        if call.remoteVideo, let video = calls?.stage?.remoteVideo {
            video.ignoresSafeArea()
        } else if let chat = try? app.talk?.room(id: call.roomId) {
            ChatAvatar(chat: chat, size: 600)
                .blur(radius: 40)
                .overlay(Color.black.opacity(0.35))
                .ignoresSafeArea()
                .overlay { ChatAvatar(chat: chat, size: 120) }
        } else {
            Color.black.ignoresSafeArea()
        }
    }

    private var top: some View {
        HStack(alignment: .top) {
            VStack(alignment: .leading, spacing: 2) {
                Text(call.title)
                    .font(.title2.weight(.semibold))
                    .lineLimit(1)
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    Text(call.elapsed(at: context.date) ?? phaseLabel)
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
            control("ic_mic_off", "Mute", on: call.muted, id: "call.mute") { Task { await call.toggleMuted() } }
            Spacer()
            control("ic_speaker", "Speaker", on: call.speaker, id: "call.speaker") { call.toggleSpeaker() }
            Spacer()
            control(call.camera ? "ic_video_on" : "ic_video_off", "Video", on: false, id: "call.video") { Task { await call.toggleCamera() } }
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
        .glassEffect(.regular.tint(.black.opacity(0.25)), in: Capsule())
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
