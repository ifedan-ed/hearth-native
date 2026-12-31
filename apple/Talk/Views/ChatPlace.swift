// What an open chat's screen has of its own beside the chat's model: a
// voice note being recorded, the sheets over it, how far it is scrolled,
// the keyboard. Kept above the two frames Talk is drawn in (MainView: a
// phone's stack, the wide screen's list beside the chat), so that a
// foldable iPhone opened or closed goes on with all of it: the one
// frame's screen of the chat goes and the other's comes.

import Foundation
import HearthKit
import SwiftUI
import TalkKit
import UIKit

@MainActor
@Observable
final class ChatPlace {
    let roomId: Int64
    /// The chat's model, once its screen appeared.
    var model: ChatModel?
    /// The screen that shows the chat: the last that appeared. One that
    /// goes after the other came closes nothing.
    @ObservationIgnored var screen: UUID?

    // A voice note (ComposerBar).
    let recorder = VoiceRecorder()
    /// Where the held microphone's finger went.
    var slide = VoiceSlide.holding
    /// The microphone is held (the recording may still be starting).
    var pressing = false
    /// Slid up: the recording goes on without the finger.
    var locked = false
    /// The chat's one voice player: notes play one after another.
    let player = VoicePlayer()

    // What is open over the chat (ChatSheets).
    var attaching = false
    var camera = false
    var shown: ChatMessage?
    /// A file of the chat open in the system's viewer.
    var opened: URL?
    var forwarding: ChatMessage?
    var forwardingSelected = false
    var showingDetails = false
    /// Details' Scheduled messages: the list opens once details closed.
    @ObservationIgnored var listAfterDetails = false
    /// A message's web link open in the browser inside Talk.
    var browsing: BrowsedLink?
    /// The picker sheet over the composer, at a tab and with words.
    var picking: PickerModel?

    /// The line at the top of the messages when they are scrolled up from
    /// their foot (MessageColumn).
    @ObservationIgnored let column = ColumnPlace()
    /// The composer's keyboard (ComposerField).
    @ObservationIgnored let keyboard = KeyboardPlace()

    init(roomId: Int64) { self.roomId = roomId }

    /// Something lies over the messages.
    var covered: Bool {
        attaching || camera || shown != nil || opened != nil || forwarding != nil || forwardingSelected ||
            showingDetails || browsing != nil || picking != nil
    }

    /// The person went from the chat: what was being recorded is dropped.
    func left() {
        if recorder.recording { _ = recorder.stop(discard: true) }
        player.pause()
    }
}

/// The open chat's place.
@MainActor
@Observable
final class ChatPlaces {
    private(set) var current: ChatPlace?

    /// The place of the chat `roomId`, whose screen appears; the one before
    /// it is left.
    func place(_ roomId: Int64) -> ChatPlace {
        if let current, current.roomId == roomId { return current }
        current?.left()
        let place = ChatPlace(roomId: roomId)
        current = place
        return place
    }

    /// The chat open now (nil: none): another's place is left.
    func opened(_ roomId: Int64?) {
        guard let current, current.roomId != roomId else { return }
        current.left()
        self.current = nil
    }
}

/// Where the messages are scrolled to; nil at their foot.
final class ColumnPlace {
    var held: ColumnView.Held?
}

/// Whether the composer had the keyboard, and where its caret was, as its
/// field went: the other frame's field goes on with it. That field may come
/// before the old one has gone (closing the phone) or after (opening it),
/// so whichever happens last passes the keyboard on.
@MainActor
final class KeyboardPlace {
    private var ended: (at: ContinuousClock.Instant, caret: NSRange)?
    /// The field that came last into the window.
    private weak var newest: UITextView?

    /// A field came into the window.
    func comes(_ field: UITextView) {
        newest = field
        pass()
    }

    /// The keyboard left `field`: taken down with it, or put away.
    func ends(_ field: UITextView) {
        ended = (.now, field.selectedRange)
        if field !== newest { pass() }
    }

    /// Gives the newest field the keyboard, unless it was put away before.
    private func pass() {
        guard let field = newest, let ended, ended.at.duration(to: .now) < .seconds(3) else { return }
        self.ended = nil
        // Once the change of frames is done with.
        DispatchQueue.main.async { [weak field] in
            guard let field, field.becomeFirstResponder() else { return }
            field.selectedRange = NSRange(location: min(ended.caret.location, (field.text as NSString).length), length: 0)
        }
    }
}

/// The sheets and covers of the open chat, over either frame.
struct ChatSheets: ViewModifier {
    let places: ChatPlaces
    /// The chat is to be closed (its group was left).
    let close: () -> Void

    func body(content: Content) -> some View {
        // From a view of their own behind the frames: the frames are the
        // same views whether a chat is open or not.
        content.background {
            if let place = places.current, let chat = place.model {
                OpenChatSheets(place: place, chat: chat, close: close).id(ObjectIdentifier(place))
            }
        }
    }
}

private struct OpenChatSheets: View {
    @Bindable var place: ChatPlace
    let chat: ChatModel
    let close: () -> Void
    @Environment(TalkAppModel.self) private var app
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        Color.clear
            .accessibilityHidden(true)
            .opensMessageLinks($place.browsing)
            .sheet(isPresented: $place.showingDetails, onDismiss: {
                if place.listAfterDetails { place.listAfterDetails = false; chat.laterSheet = .list }
            }) {
                if let talk = app.talk {
                    DetailsView(model: DetailsModel(talk: talk, roomId: chat.roomId), left: { close() },
                                scheduled: { place.listAfterDetails = true; place.showingDetails = false })
                }
            }
            .sheet(item: Bindable(chat).laterSheet) { sheet in
                switch sheet {
                case .custom: LaterTimeSheet(zone: chat.zone) { at in Task { await chat.schedule(at: at) } }
                case .list:
                    if let talk = app.talk { ScheduledSheet(model: LaterModel(talk: talk, roomId: chat.roomId), zone: chat.zone) }
                }
            }
            .sheet(item: $place.picking) { model in
                PickerSheet(model: model) { place.picking = nil }
                    .presentationDetents(typeSize.isAccessibilitySize ? [.large] : [.medium, .large])
                    .presentationDragIndicator(.visible)
            }
            .sheet(isPresented: $place.attaching) {
                AttachSheet(chat: chat, camera: { place.attaching = false; place.camera = true })
            }
            .fullScreenCover(isPresented: $place.camera) {
                CameraPicker { file in chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height) }
                    .ignoresSafeArea()
            }
            .fullScreenCover(item: $place.shown) { message in
                MediaViewer(roomId: chat.roomId, message: message) { place.shown = nil }
            }
            .quickLookPreview($place.opened)
            .sheet(item: $place.forwarding) { message in
                ForwardSheet { rooms in
                    place.forwarding = nil
                    Task { await chat.forward(message, to: rooms) }
                }
            }
            .sheet(isPresented: $place.forwardingSelected) {
                ForwardSheet { rooms in
                    place.forwardingSelected = false
                    Task { await chat.forwardSelected(to: rooms) }
                }
            }
            .sheet(item: Bindable(chat).thread) { root in
                if let model = app.thread(roomId: chat.roomId, rootKey: root.key) {
                    ThreadView(model: model, chatName: chat.chat?.name ?? "")
                        .presentationDragIndicator(.visible)
                }
            }
    }
}
