// Settings' Report a problem (Maintainer, 2026-12-01: no share sheet that
// "only exports as copy or sharing txt file"; 2026-12-07: with a box for
// the person's own words): the report goes to the Hearth the app is signed
// in to, which keeps it 30 days for its administrators. With no network
// the app offers the share sheet instead.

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

    /// The last report made (the person's words and the log): what the
    /// share sheet offers when Hearth could not be reached.
    public private(set) var lastText: String?

    /// The report's text: the person's `words` first (left out when they
    /// wrote none), then the app's log.
    public static func report(words: String, diagnostics: String) -> String {
        let said = words.trimmingCharacters(in: .whitespacesAndNewlines)
        return said.isEmpty ? diagnostics : said + "\n\n" + diagnostics
    }

    /// Sends `text` (the person's words and Diagnostics' report, `report`)
    /// from a device of this kind.
    public func send(device: String, text: String) async {
        guard state != .sending else { return }
        lastText = text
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
