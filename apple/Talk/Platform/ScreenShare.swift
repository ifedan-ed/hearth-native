// This phone's screen in a call. The system's broadcast captures the whole
// screen, over any app, in Talk's extension (apple/TalkBroadcast); LiveKit
// brings the pictures here through the App Group, and they are published as
// the web publishes a shared screen, under the call's key.
//
// The person starts it on the system's own sheet and may end it on the
// system's own control; neither asks Talk. So what is shared is read from
// the room, never remembered, and a broadcast is taken only by a call that
// is joined: LiveKit would publish one into any room it has, a meeting's too.

import Combine
import Foundation
import LiveKit

@MainActor
final class ScreenShare {
    enum Change { case on, off, failed }
    /// Told as the screen is shared, no longer shared, or could not be.
    var changed: (Change) -> Void = { _ in }
    private var room: Room?
    private var publishing: Task<Void, Never>?
    private var on = false

    /// The call's whose broadcasts are taken, and the word of them.
    private static weak var taking: ScreenShare?
    private static var listening: AnyCancellable?

    /// At Talk's start: LiveKit publishes no broadcast by itself, and one
    /// that no call takes (hung up during the system's countdown) is ended.
    static func setUp() {
        BroadcastManager.shared.shouldPublishTrack = false
        listening = BroadcastManager.shared.isBroadcastingPublisher
            .dropFirst()
            .receive(on: DispatchQueue.main)
            .sink { started in
                if !started { taking?.unpublish() }
                else if let taking { taking.publish() }
                else { BroadcastManager.shared.requestStop() }
            }
    }

    /// Broadcasts started from now on go to this room; none that runs
    /// already, as it was not started for this call.
    func join(_ room: Room) {
        self.room = room
        Self.taking = self
    }

    /// The system's sheet: the person starts the broadcast there, or not.
    func ask() {
        BroadcastManager.shared.requestActivation()
    }

    func stop() {
        BroadcastManager.shared.requestStop()
        unpublish()
    }

    /// Out of the room.
    func leave() {
        if Self.taking === self { Self.taking = nil }
        stop()
        room = nil
    }

    /// LiveKit's room published or took back a track of this phone's. After
    /// mending the connection it publishes the screen anew: one stopped
    /// meanwhile is taken back.
    func look() {
        let now = !screens.isEmpty
        if now, !BroadcastManager.shared.isBroadcasting { return unpublish() }
        guard now != on else { return }
        on = now
        changed(now ? .on : .off)
    }

    /// The web's settings for a shared screen, in the screen's own shape.
    /// The extension on every iOS: iOS 27's own way has another sheet and
    /// needs a background mode of its own.
    static let options = ScreenShareCaptureOptions(dimensions: .h1080_169, fps: 15, useBroadcastExtension: true, useScreenCaptureKit: false)

    private var screens: [LocalTrackPublication] {
        room.map(Self.screens(in:)) ?? []
    }

    private static func screens(in room: Room) -> [LocalTrackPublication] {
        room.localParticipant.localVideoTracks.filter { $0.source == .screenShareVideo }
    }

    private func publish() {
        let before = publishing
        publishing = Task { [weak self] in
            await before?.value
            await self?.publishNow()
        }
    }

    private func publishNow() async {
        guard let room, screens.isEmpty, BroadcastManager.shared.isBroadcasting else { return }
        let track = await LocalVideoTrack.createBroadcastScreenCapturerTrack(options: Self.options)
        do {
            try await room.localParticipant.publish(videoTrack: track)
            // Ended, or the call over, while it was being published.
            guard self.room === room, BroadcastManager.shared.isBroadcasting else {
                for made in Self.screens(in: room) { try? await room.localParticipant.unpublish(publication: made) }
                return
            }
            look()
        } catch {
            guard self.room === room else { return }
            BroadcastManager.shared.requestStop()
            changed(.failed)
        }
    }

    private func unpublish() {
        if on {
            on = false
            changed(.off)
        }
        guard let room else { return }
        for screen in screens {
            Task { try? await room.localParticipant.unpublish(publication: screen) }
        }
    }
}
