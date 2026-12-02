// Report a problem: sent to Hearth with one tap; offline, the share sheet.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

@MainActor
struct ProblemReporterTests {
    @Test func aReportGoesToHearthAndSaysSent() async {
        let core = FakeCore()
        let r = ProblemReporter(core: core)
        await r.send(device: "iPhone", text: "files enumerate: core Offline")
        #expect(r.state == .sent)
        #expect(core.calls.last == "report iPhone files enumerate: core Offline")
    }

    @Test func offlineOffersTheShareSheetAndARefusalShowsHearthsWords() async {
        let core = FakeCore()
        core.reportAnswer = .failure(.Offline)
        let r = ProblemReporter(core: core)
        await r.send(device: "iPad", text: "x")
        #expect(r.state == .offline)
        core.reportAnswer = .failure(.Refused(status: 413, code: "too_large", message: "Too large"))
        await r.send(device: "iPad", text: "x")
        #expect(r.state == .failed("Too large"))
    }
}
