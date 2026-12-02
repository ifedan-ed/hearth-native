// Settings' Report a problem (Maintainer, 2026-12-01: one tap, no share sheet
// that "only exports as copy or sharing txt file"): the report goes to the
// Hearth the app is signed in to, which keeps it 30 days for its
// administrators. With no network the app offers the share sheet instead.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class ProblemReporter {
    public enum State: Equatable, Sendable {
        case idle
        case sending
        /// Hearth has it.
        case sent
        /// Hearth cannot be reached: the share sheet is offered.
        case offline
        /// Hearth refused it, in its words.
        case failed(String)
    }

    public private(set) var state: State = .idle
    @ObservationIgnored private let core: any HearthProtocol

    public init(core: any HearthProtocol) {
        self.core = core
    }

    /// Sends `text` (Diagnostics' report) from a device of this kind.
    public func send(device: String, text: String) async {
        guard state != .sending else { return }
        state = .sending
        do {
            _ = try await core.sendReport(device: device, text: text)
            state = .sent
        } catch CoreError.Offline {
            state = .offline
        } catch {
            state = .failed(CoreErrors.message(error))
        }
    }
}
