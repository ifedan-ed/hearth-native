// A meeting joined from its link (the web's meeting page, natively): the
// title and organiser, a name for a visitor not signed in, Join with video
// or audio only, the lobby's wait, then the call: the others' video, one's
// own in the corner, who waits (Admit, Deny, for those who let people in),
// "Let people in directly" for the organiser, the chat over the call, and
// the controls. A meeting held on an outside service has one Join, which
// opens it in the browser; this page stays, with who waits and the door.
// Label and control only.

import HearthCore
import HearthKit
import SwiftUI
import TalkKit

struct MeetingView: View {
    @State var model: MeetingModel
    let stage: any CallStage
    let close: () -> Void
    @Environment(\.colours) private var colours
    @State private var chatOpen = false
    @State private var ending = false
    /// An outside service's page, or the meeting's own on the web.
    @State private var browsing: BrowsedLink?
    @Environment(\.scenePhase) private var phase

    /// This page is what the person sees.
    private var inFront: Bool { phase == .active && browsing == nil }

    var body: some View {
        ZStack {
            switch model.stage {
            case .loading, .left:
                ProgressView()
            case .gone(let why):
                ended(why)
            case .turnedAway:
                ended("You were not let into this meeting")
            case .inCall:
                inCall
            default:
                beforeJoining
            }
        }
        .task { await model.load() }
        .onChange(of: inFront, initial: true) { _, now in model.visible = now }
        .task(id: inFront) { if inFront { await model.watch() } }
        .onChange(of: model.open) { _, address in
            guard let address else { return }
            model.opened()
            // Its app when it is installed (Zoom, Teams), else the browser,
            // which asks for the camera and the microphone itself.
            MessageLinks.open(address, origin: nil, joinMeeting: { _ in false }) { browsing = BrowsedLink(url: $0) }
        }
        .fullScreenCover(item: $browsing) { link in
            InAppBrowser(url: link.url) { browsing = nil }
                .ignoresSafeArea()
                .accessibilityIdentifier("meeting.browser")
        }
        .onChange(of: model.stage) { _, now in if now == .left { close() } }
        .sheet(isPresented: $chatOpen, onDismiss: { model.media.chatSeen(false) }) {
            MeetingChat(media: model.media)
                .onAppear { model.media.chatSeen(true) }
        }
        .confirmationDialog("End meeting", isPresented: $ending, titleVisibility: .visible) {
            Button("End for everyone", role: .destructive) { Task { await model.leave(endForEveryone: true) } }
                .accessibilityIdentifier("meeting.endAll")
            Button("Leave") { Task { await model.leave() } }
        }
    }

    private func ended(_ why: String) -> some View {
        VStack(spacing: 16) {
            Text(why).font(.title3).multilineTextAlignment(.center).accessibilityIdentifier("meeting.gone")
            Button("Close", action: close)
        }
        .padding(32)
    }

    // MARK: Before the call

    private var beforeJoining: some View {
        VStack(spacing: 14) {
            if let info = model.info {
                Text(info.title).font(.title2.weight(.semibold)).multilineTextAlignment(.center)
                    .accessibilityIdentifier("meeting.title")
                Text(info.organiser).foregroundStyle(.secondary)
                if info.callId != nil && info.inCall > 0 {
                    Text("\(info.inCall) in the call").font(.subheadline).foregroundStyle(Color(colours.accent))
                }
            }
            Spacer().frame(height: 12)
            if let service = model.info?.service, service.name == nil {
                // The browser is given the address itself: the system
                // would hand Talk's own link back to Talk.
                Button { browsing = model.page.map(BrowsedLink.init) } label: {
                    Label("Open in browser", image: "ic_open").frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .accessibilityIdentifier("meeting.openPage")
            } else if let service = model.info?.service, service.state != .ready {
                Text(Self.notice(service)).multilineTextAlignment(.center).accessibilityIdentifier("meeting.serviceState")
            } else if let info = model.info, info.service == nil, !info.calls {
                Text("Calls are not set up on this server").multilineTextAlignment(.center)
            } else {
                joining
            }
            if let error = model.error {
                Text(error).font(.footnote).foregroundStyle(Color(colours.danger)).multilineTextAlignment(.center)
            }
            // The service has no lobby of its own: Hearth's is kept here.
            if let info = model.info, info.service != nil {
                if info.admits, !info.waiting.isEmpty { lobby(info) }
                if info.organising { door(info) }
            }
            Button("Close", action: close).padding(.top, 8).accessibilityIdentifier("meeting.close")
        }
        .padding(24)
        .frame(maxWidth: 440)
    }

    /// Why an outside service's meeting cannot be joined now.
    private static func notice(_ service: MeetingService) -> String {
        let name = service.name ?? ""
        return switch service.state {
        case .preparing: "Preparing \(name)…"
        case .failed: "Could not be set up with \(name)"
        case .uncertain: "Not confirmed by \(name)"
        case .ready, .unavailable: "\(name) is not available now"
        }
    }

    /// "Let people in directly" (the organiser's).
    private func door(_ info: MeetingInfo) -> some View {
        Toggle("Let people in directly", isOn: Binding(get: { info.door }, set: { on in Task { await model.setDoor(on) } }))
            .accessibilityIdentifier("meeting.door")
    }

    /// The visitor's name, the lobby's wait, or Join.
    @ViewBuilder private var joining: some View {
        switch model.stage {
        case .name:
            TextField("Your name", text: $model.name)
                .textContentType(.name)
                .padding(14)
                .glass(RoundedRectangle(cornerRadius: 14))
                .accessibilityIdentifier("meeting.name")
            Button { Task { await model.continueAsGuest() } } label: { Text("Continue").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .disabled(model.name.trimmingCharacters(in: .whitespaces).isEmpty)
                .accessibilityIdentifier("meeting.continue")
        case .waiting:
            ProgressView()
            Text("Waiting to be let in").accessibilityIdentifier("meeting.waiting")
            Button("Cancel") { model.cancelWaiting() }
        default:
            if let service = model.info?.service {
                Button { Task { await model.join(video: true) } } label: {
                    Label("Join with \(service.name ?? "")", image: "ic_video").frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .accessibilityIdentifier("meeting.joinService")
            } else {
                joinHere
            }
        }
    }

    /// Talk's own call: with video, or audio only.
    @ViewBuilder private var joinHere: some View {
        Button { Task { await model.join(video: true) } } label: {
            Label("Join with video", image: "ic_video").frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .accessibilityIdentifier("meeting.joinVideo")
        Button { Task { await model.join(video: false) } } label: {
            Label("Join with audio only", image: "ic_mic").frame(maxWidth: .infinity)
        }
        .buttonStyle(.bordered)
        .controlSize(.large)
        .accessibilityIdentifier("meeting.joinAudio")
    }

    // MARK: The call

    private var inCall: some View {
        ZStack(alignment: .top) {
            Color.black.ignoresSafeArea()
            stage.remoteVideo?.ignoresSafeArea()
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .top) {
                    Text(model.info?.title ?? "").font(.headline).foregroundStyle(.white)
                        .accessibilityIdentifier("meeting.inCall")
                    Spacer()
                    if let mine = stage.localVideo {
                        mine.frame(width: 96, height: 128).clipShape(RoundedRectangle(cornerRadius: 16))
                    }
                }
                if let info = model.info, info.admits, !info.waiting.isEmpty { lobby(info) }
                if let info = model.info, info.organising { door(info).foregroundStyle(.white) }
                Spacer()
                controls
            }
            .padding(16)
        }
    }

    private func lobby(_ info: MeetingInfo) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Waiting to join").font(.subheadline.weight(.semibold))
                Spacer()
                if info.waiting.count > 1 { Button("Admit all") { Task { await model.admit([], true) } } }
            }
            ForEach(info.waiting, id: \.who) { w in
                HStack {
                    Text(w.name)
                    Spacer()
                    Button("Deny") { Task { await model.admit([w.who], false) } }.accessibilityIdentifier("meeting.deny.\(w.name)")
                    Button("Admit") { Task { await model.admit([w.who], true) } }.accessibilityIdentifier("meeting.admit.\(w.name)")
                }
            }
        }
        .foregroundStyle(.white)
        .padding(12)
        .background(Color.black.opacity(0.6), in: RoundedRectangle(cornerRadius: 16))
        .accessibilityIdentifier("meeting.lobby")
    }

    private var controls: some View {
        HStack(spacing: 18) {
            round(model.microphone ? "ic_mic_on" : "ic_mic_off", model.microphone ? "Mute" : "Unmute", off: !model.microphone, id: "meeting.mic") {
                Task { await model.toggleMicrophone() }
            }
            round(model.camera ? "ic_video_on" : "ic_video_off", model.camera ? "Turn camera off" : "Turn camera on", off: !model.camera, id: "meeting.camera") {
                Task { await model.toggleCamera() }
            }
            round("ic_chat", "Chat", off: false, id: "meeting.chat") { chatOpen = true }
                .overlay(alignment: .topTrailing) {
                    if model.media.unread > 0 {
                        Text("\(model.media.unread)").font(.caption2.bold()).foregroundStyle(.white)
                            .padding(5).background(Color(colours.accent), in: Circle())
                    }
                }
            round("ic_call_end", "Leave", off: false, end: true, id: "meeting.leave") {
                // Those who may let people in (the organiser and the event's
                // Hearth people) may also end the call for everyone.
                if model.info?.admits == true && !model.endRefused { ending = true } else { Task { await model.leave() } }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.bottom, 12)
    }

    private func round(_ icon: String, _ label: String, off: Bool, end: Bool = false, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HearthIcon(name: icon, size: 24)
                .foregroundStyle(off ? Color.black : Color.white)
                .frame(width: 60, height: 60)
                .background(end ? Color(colours.danger) : (off ? Color.white : Color.white.opacity(0.18)), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityIdentifier(id)
    }
}

/// The meeting's chat over the call: its lines and a field.
struct MeetingChat: View {
    let media: any MeetingMedia
    @State private var draft = ""
    @Environment(\.colours) private var colours

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 10) {
                    ForEach(media.chat) { line in
                        VStack(alignment: line.mine ? .trailing : .leading, spacing: 2) {
                            if !line.mine { Text(line.name).font(.caption.weight(.semibold)).foregroundStyle(Color(colours.accent)) }
                            Text(line.text)
                                .padding(.horizontal, 14)
                                .padding(.vertical, 9)
                                .foregroundStyle(line.mine ? Color.white : Color.primary)
                                .background(line.mine ? AnyShapeStyle(Color(colours.accent)) : AnyShapeStyle(Color(colours.fill)),
                                            in: RoundedRectangle(cornerRadius: 18))
                        }
                        .frame(maxWidth: .infinity, alignment: line.mine ? .trailing : .leading)
                    }
                }
                .padding(16)
            }
            .defaultScrollAnchor(.bottom)
            .safeAreaInset(edge: .bottom) {
                HStack(spacing: 10) {
                    TextField("Message", text: $draft, axis: .vertical)
                        .lineLimit(1...4)
                        .padding(12)
                        .glass(Capsule())
                        .accessibilityIdentifier("meeting.chat.field")
                    Button {
                        let text = draft
                        Task { if await media.say(text) { draft = "" } }
                    } label: {
                        HearthIcon(name: "ic_send", size: 20).foregroundStyle(.white)
                            .frame(width: 44, height: 44).background(Color(colours.accent), in: Circle())
                    }
                    .buttonStyle(.plain)
                    .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .accessibilityLabel("Send")
                    .accessibilityIdentifier("meeting.chat.send")
                }
                .padding(12)
            }
            .navigationTitle("Chat")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}
