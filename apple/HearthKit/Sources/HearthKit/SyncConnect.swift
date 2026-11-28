// Connecting this device for sync: Hearth's device grant, approved by the
// person in the system browser, polled until it is decided.

import Foundation
import HearthCore
import Observation

/// Shows Hearth's approval page in the system's own browser sheet (never a
/// web view: passkeys and saved passwords live in the browser).
@MainActor
public protocol BrowserPresenter {
    func present(_ url: URL)
    func dismiss()
}

/// The Settings screen's sync section.
@MainActor
@Observable
public final class SyncConnectModel {
    public enum State: Equatable, Sendable {
        case notConnected
        /// Waiting for the person in the browser; `code` is shown when
        /// Hearth gave one (a code grant), empty for a browser grant.
        case waiting(code: String)
        case connected(deviceID: String)
        case denied
        case expired
        case failed(String)
    }

    public private(set) var state: State

    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let sleep: @Sendable (Duration) async throws -> Void
    @ObservationIgnored private var task: Task<Void, Never>?

    /// `sleep` waits between polls (tests pass a short one).
    public init(core: any HearthProtocol,
                sleep: @escaping @Sendable (Duration) async throws -> Void = { try await Task.sleep(for: $0) }) {
        self.core = core
        self.sleep = sleep
        state = core.syncDevice().map { .connected(deviceID: $0) } ?? .notConnected
    }

    /// Starts connecting; the browser shows Hearth's page meanwhile.
    public func connect(deviceName: String, browser: any BrowserPresenter) {
        guard task == nil else { return }
        task = Task {
            await run(deviceName: deviceName, browser: browser)
            task = nil
        }
    }

    /// Stops waiting.
    public func cancel() {
        task?.cancel()
    }

    /// Waits for a started connect to end (for tests).
    public func finished() async {
        await task?.value
    }

    private func run(deviceName: String, browser: any BrowserPresenter) async {
        do {
            let grant = try await core.connectDeviceBegin(name: deviceName)
            guard let url = URL(string: grant.verifyUrl) else {
                state = .failed("Hearth sent no address")
                return
            }
            state = .waiting(code: grant.code)
            browser.present(url)
            defer { browser.dismiss() }
            let deadline = ContinuousClock.now + .seconds(grant.expiresIn)
            while true {
                try await sleep(.seconds(grant.interval))
                switch try await core.connectDevicePoll() {
                case .pending where ContinuousClock.now >= deadline: state = .expired; return
                case .pending: continue
                case .connected(let id): state = .connected(deviceID: id); return
                case .denied: state = .denied; return
                case .expired: state = .expired; return
                }
            }
        } catch is CancellationError {
            state = .notConnected
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }
}
