// Sign in to sync (docs/plans/desktop.md, section 3, screen 1): the server
// typed by the person (empty at first, then the last one offered again),
// the folder to sync, then the device grant carried out by the sync
// service (`connect --events`). Hearth's page opens in the system browser
// (passwords, second factors and passkeys stay there) and is shown as a QR
// code for a phone that is signed in.

import Foundation
import HearthDesktop
import Observation

@MainActor
@Observable
public final class SyncSignInModel {
    public enum Step: Equatable, Sendable {
        /// Server and folder, Continue.
        case form
        /// The service is starting the grant.
        case starting
        /// Hearth's page is open; `code` is shown when Hearth gave one.
        case waiting(page: String, code: String)
        /// Allowed: the account is kept and its service started.
        case connected
        /// Denied, expired or failed: shown with the form again.
        case ended(Ending)
    }

    public enum Ending: Equatable, Sendable {
        case denied
        case expired
        case failed(String)

        /// The words the sign-in shows.
        public var words: String {
            switch self {
            case .denied: "Denied on Hearth"
            case .expired: "Expired"
            case .failed(let text): text
            }
        }
    }

    /// The Server field: empty at first, the last server used after.
    public var server: String
    /// The folder to sync (a path).
    public var folder: String
    public private(set) var step: Step = .form
    /// What is wrong with the Server field, before anything is started.
    public private(set) var serverProblem: String?
    /// The page's QR code while waiting.
    public private(set) var qr: Qr?

    @ObservationIgnored private let desktop: any DesktopProtocol
    @ObservationIgnored private let deviceName: String
    @ObservationIgnored private let openPage: @MainActor (URL) -> Void
    @ObservationIgnored private let connected: @MainActor (String) -> Void
    @ObservationIgnored private var session: (any SignInProtocol)?
    @ObservationIgnored private var task: Task<Void, Never>?

    /// `openPage` opens a page in the system browser; `connected` is told
    /// the server that was signed in to (the app keeps it to offer again).
    public init(desktop: any DesktopProtocol, server: String, folder: String, deviceName: String,
                openPage: @escaping @MainActor (URL) -> Void, connected: @escaping @MainActor (String) -> Void) {
        self.desktop = desktop
        self.server = server
        self.folder = folder
        self.deviceName = deviceName
        self.openPage = openPage
        self.connected = connected
    }

    /// Whether Continue can be pressed.
    public var canContinue: Bool {
        switch step {
        case .form, .ended: !server.trimmingCharacters(in: .whitespaces).isEmpty && !folder.isEmpty
        case .starting, .waiting, .connected: false
        }
    }

    /// Continue: the server read as an origin, then the grant.
    public func start() {
        guard canContinue else { return }
        guard let origin = serverOrigin(typed: server) else {
            serverProblem = "Not a web address"
            return
        }
        serverProblem = nil
        step = .starting
        let (desktop, folder, name) = (desktop, folder, deviceName)
        task = Task {
            do {
                let session = try await Blocking.run {
                    try desktop.signIn(server: origin, folder: folder, deviceName: name)
                }
                // Cancelled before there was a session to end.
                guard step != .form else {
                    await Blocking.run { session.cancel() }
                    return
                }
                self.session = session
                try await follow(session, origin: origin)
            } catch {
                if step != .form { step = .ended(.failed(SyncWords.of(error))) }
            }
            self.session = nil
            task = nil
        }
    }

    /// Takes the service's events until a final one.
    private func follow(_ session: any SignInProtocol, origin: String) async throws {
        while true {
            let event = try await Blocking.run { try session.nextEvent() }
            // Cancelled meanwhile: what the service said last is not shown.
            guard step != .form else { return }
            switch event {
            case .grant(let page, let code, _):
                step = .waiting(page: page, code: code)
                // A code grant's page is for another device, so it is a QR
                // code; a browser grant's page is opened on this Mac only,
                // never handed on (sync-api.md 3.1).
                qr = code.isEmpty ? nil : qrCode(text: page)
                if let url = URL(string: page) { openPage(url) }
            case .connected:
                step = .connected
                connected(origin)
                return
            case .denied:
                step = .ended(.denied)
                return
            case .expired:
                step = .ended(.expired)
                return
            case .failed(let text):
                step = .ended(.failed(text))
                return
            }
        }
    }

    /// Open browser again: the grant's page once more.
    public func openPageAgain() {
        guard case .waiting(let page, _) = step, let url = URL(string: page) else { return }
        openPage(url)
    }

    /// Cancel, and the window closed: the service's grant ends, and the
    /// form shows again. One that is not under way is left as it is.
    public func cancel() {
        switch step {
        case .starting, .waiting: step = .form
        case .form, .ended, .connected: return
        }
        qr = nil
        guard let session else { return }
        Task { await Blocking.run { session.cancel() } }
    }

    /// Quit: the service's grant has ended when this returns, since the
    /// app's end leaves no time for more.
    public func cancelNow() {
        session?.cancel()
    }

    /// Waits for a started sign-in to end (for tests).
    public func finished() async {
        await task?.value
    }
}
