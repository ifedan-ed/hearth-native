// What an open chat's screen has of its own beside the chat's model: a
// voice note being recorded, the sheets over it, how far it is scrolled,
// the keyboard. Kept above the two frames Talk is drawn in (MainView: a
// phone's stack, the wide screen's list beside the chat), so that a
// foldable iPhone opened or closed goes on with all of it: the one
// frame's screen of the chat goes and the other's comes.

import Foundation
import HearthKit
import OSLog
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

    /// Closes what lies over the messages.
    func closeAll() {
        attaching = false
        camera = false
        shown = nil
        opened = nil
        forwarding = nil
        forwardingSelected = false
        listAfterDetails = false
        showingDetails = false
        browsing = nil
        picking = nil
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

/// The composer's keyboard as the app's frame changes: the field of the
/// frame that goes had it, the one of the frame that comes goes on with it.
/// The new field may come before the old one has gone or after, and iOS may
/// make several, some of them never shown: the one that came last of those
/// in the window gets it.
@MainActor
final class KeyboardPlace {
    private struct Field { weak var view: UITextView? }

    /// The fields in the window, the newest last.
    private var fields: [Field] = []
    /// When a field lost the keyboard, and where its caret was.
    private var ended: (at: ContinuousClock.Instant, caret: Int)?
    private var passing: Task<Void, Never>?

    /// A field came into the window.
    func comes(_ field: UITextView) {
        fields.removeAll { $0.view == nil || $0.view === field }
        fields.append(Field(view: field))
        note("comes")
        pass()
    }

    /// A field went from the window.
    func goes(_ field: UITextView) {
        fields.removeAll { $0.view == nil || $0.view === field }
        note("goes")
    }

    /// The keyboard left a field: taken down with it, or put away.
    func ends(_ field: UITextView) {
        ended = (.now, field.selectedRange.location)
        note("ends")
        if fields.contains(where: { $0.view != nil && $0.view !== field }) { pass() }
    }

    /// Gives the newest field the keyboard, unless it was put away before.
    /// For a second, as iOS takes it back while the new frame settles.
    private func pass() {
        guard let ended, ended.at.duration(to: .now) < .seconds(3) else { return }
        passing?.cancel()
        passing = Task { [weak self] in
            for _ in 0..<10 {
                try? await Task.sleep(for: .milliseconds(100))
                guard let self, !Task.isCancelled else { return }
                guard let field = self.fields.last(where: { $0.view != nil })?.view, !field.isFirstResponder else { continue }
                let took = field.becomeFirstResponder()
                self.note("asked, \(took)")
                if took {
                    field.selectedRange = NSRange(location: min(ended.caret, (field.text as NSString).length), length: 0)
                }
            }
            self?.ended = nil
        }
    }

    /// For the UI tests' log (ci/apple/talk-tests.sh: logs/turn-*).
    private func note(_ what: String) {
        #if HEARTH_TEST_SEAMS
        Logger(subsystem: "com.danvics.hearth.test", category: "turn")
            .notice("keyboard \(what, privacy: .public), fields \(self.fields.count, privacy: .public)")
        #endif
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
