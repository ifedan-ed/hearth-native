// Making Hearth Talk's core and app model once per process, over the
// settings Hearth's app reads too (Shared/LaunchSettings.swift), with
// Talk's own server, Keychain group and data folder ("Talk").
// Test builds may ask for the sample chats instead of the core's Talk
// (HEARTH_TEST_TALK=samples): the screenshots and flows of TalkUITests.

import Foundation
import HearthCore
import HearthKit
import ShareKit
import SwiftUI
import TalkKit
import UIKit
import UserNotifications

enum TalkStartup {
    /// What the app runs on once started.
    struct Ready {
        let app: TalkAppModel
        /// The core, for a meeting's link on this server (MeetingLink).
        let core: Hearth
        /// The server the core was made with.
        let origin: URL
        let calls: CallCenter
        let photos: any PhotoSource
        /// Kept for the app's life: VoIP push's registration.
        let push: VoipPush?
    }

    case ready(Ready)
    /// No server typed yet: the app asks for one (ServerView).
    case server
    case failed(String)

    @MainActor
    static func start() -> TalkStartup {
        do {
            let settings = try LaunchSettings.read()
            let events = CoreEvents()
            let core = try settings.makeCore(observer: events)
            let samples = Samples.asked
            let box = ShareBox.ofThisApp
            #if HEARTH_TEST_SEAMS
            if let box { TestShares.prepare(box) }
            #endif
            let shares = SharesModel(box: box) { PickedFile.measure($0) }
            let app = TalkAppModel(core: core, coreEvents: events.stream, shares: shares) { _ in
                if samples {
                    let talk = FakeTalk(long: Samples.long, sample: Samples.url)
                    talk.breakoutRoom = Samples.breakoutRoom
                    return (talk, talk.events)
                }
                let talk = try CoreTalk(core: core, emojiNames: EmojiNames.words)
                return (talk, talk.events)
            }
            // The badge, and the notifications of chats read since (ChatPushes).
            app.onUnread = { count in
                Badge.set(count)
                ChatPushes.tidy()
            }
            // The model was made with the count: the icon may hold an older
            // one, and is told though nothing changes.
            if !samples { Badge.set(app.unread) }
            if !samples { ChatPushes.app = app }
            ScreenShare.setUp()
            // The newest chats in the Home Screen's menu; told also when
            // there are none (a session that ended leaves none there).
            app.onNewestChats = NewestChatsMenu.set
            NewestChatsMenu.set(app.newestChats)
            HomeScreenMenu.picked.follow = { [weak app] item in
                guard let app else { return }
                switch TalkHomeMenu.ask(item) {
                case .newChat: app.asksNewChat = true
                case .chat(let id): if app.session.account != nil { app.askedChat = id }
                case nil: break
                }
            }
            // Voice notes' words on this device; the samples' fixed words
            // where simulators recognise nothing.
            app.recognizer = samples ? SampleRecognizer() : DeviceRecognizer()
            if samples { Ringback.shared.noCallKit() }
            // The session ended: what Talk holds outside the core goes
            // (TalkWipe; a wiped device loses everything).
            app.onSignedOut = { wiped in TalkWipe.sessionEnded(wiped: wiped) }
            let calls = CallCenter(app: app, useCallKit: !samples) { sound -> any CallMedia & CallStage in
                if samples {
                    return SampleMedia(sample: Samples.url, breakout: Samples.breakoutRoom > 0) { id in
                        (try? app.talk?.room(id: id))?.kind == .group
                    }
                }
                return LiveKitMedia(sound: sound)
            }
            if !samples { Badge.ask() }
            guard let origin = URL(string: settings.origin) else { throw LaunchSettings.Failure.badOrigin(settings.origin) }
            var photos: any PhotoSource = samples ? SamplePhotos() : LibraryPhotos()
            #if HEARTH_TEST_SEAMS
            if TestShares.givesPhoto { photos = TestPhoto() }
            #endif
            let push = samples ? nil : VoipPush(app: app, calls: calls)
            #if HEARTH_TEST_SEAMS
            // The simulator gets no VoIP token: a test gives one to register.
            if let token = ProcessInfo.processInfo.environment["HEARTH_TEST_PUSH_TOKEN"] {
                Task { await app.received(pushToken: token, environment: "development") }
            }
            // A VoIP push's payload, handled as PushKit's would be.
            if let payload = ProcessInfo.processInfo.environment["HEARTH_TEST_PUSH"], let push {
                Task { push.handle(payload: payload) }
            }
            #endif
            return .ready(Ready(app: app, core: core, origin: origin, calls: calls, photos: photos,
                                push: push))
        } catch LaunchSettings.Failure.noServer {
            return .server
        } catch {
            return .failed(CoreErrors.message(error))
        }
    }
}

/// The app's badge: Talk's unread count (chats not muted).
enum Badge {
    /// Asks once for notifications (the badge is one of them).
    static func ask() {
        Task { _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.badge, .alert, .sound]) }
    }

    static func set(_ count: UInt32) {
        Task { try? await UNUserNotificationCenter.current().setBadgeCount(Int(count)) }
    }
}

/// The sample chats' pictures (design/talk-samples), copied into test
/// builds alone (project.yml's "Talk samples" phase).
enum Samples {
    /// A test build started with HEARTH_TEST_TALK=samples.
    static var asked: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_TALK"] == "samples"
        #else
        false
        #endif
    }

    /// How many messages the samples' long chat holds
    /// (HEARTH_TEST_TALK_LONG, for the scrolling measurements); 0: none.
    static var long: Int {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_TALK_LONG"].flatMap(Int.init) ?? 0
        #else
        0
        #endif
    }

    /// The breakout room a sample call is placed in (HEARTH_TEST_BREAKOUT,
    /// TalkUITests.testBreakoutAndBoard); 0: none.
    static var breakoutRoom: UInt32 {
        #if HEARTH_TEST_SEAMS
        UInt32(ProcessInfo.processInfo.environment["HEARTH_TEST_BREAKOUT"] ?? "") ?? 0
        #else
        0
        #endif
    }

    /// What a sample call goes on without (HEARTH_TEST_TROUBLE: microphone,
    /// camera or sound), or "failed": it does not connect
    /// (TalkUITests.testCallNotices). Nil: all is well.
    static var trouble: String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_TROUBLE"]
        #else
        nil
        #endif
    }

    /// In the ringback test the sample peer waits for the caller's
    /// screen to be observed. All other sample calls answer immediately.
    static var manualAnswer: Bool {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment["HEARTH_TEST_MANUAL_ANSWER"] == "1"
        #else
        false
        #endif
    }

    /// A sample's file by its name; a PNG unless the name gives its type
    /// ("sticker_wave.webp", "voice_sample.wav").
    @Sendable static func url(_ name: String) -> URL? {
        let ext = (name as NSString).pathExtension
        return Bundle.main.url(forResource: ext.isEmpty ? name : (name as NSString).deletingPathExtension,
                               withExtension: ext.isEmpty ? "png" : ext, subdirectory: "TalkSamples")
    }
}

/// The attach sheet's recent photos in a test build: the mockups' strip.
struct SamplePhotos: PhotoSource {
    static let recent = ["sunset", "food", "mountains", "city", "flowers", "beach", "cake"]

    func recent(limit: Int) async -> [String] { Array(Self.recent.prefix(limit)) }

    func thumbnail(_ id: String, side: CGFloat) async -> Image? {
        guard let url = Samples.url("scene_\(id)"), let image = UIImage(contentsOfFile: url.path) else { return nil }
        return Image(uiImage: image)
    }

    func export(_ id: String) async -> PickedFile? {
        guard let url = Samples.url("scene_\(id)") else { return nil }
        return PickedFile.copy(url)
    }
}
