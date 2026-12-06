// Formatting, colours and the passkey JSON.

import Foundation
import Testing
@testable import HearthKit

struct ValueTests {
    let formats: Formats = {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "UTC")!
        return Formats(locale: Locale(identifier: "en_GB"), calendar: cal)
    }()
    let now = Date(timeIntervalSince1970: 1_795_000_000) // 2026-11-18 (UTC)

    @Test func sizes() {
        // The words for nothing differ by platform ("Zero KB", "Zero kB").
        #expect(formats.size(0).hasPrefix("Zero"))
        #expect(formats.size(4_200_000) == "4.2 MB")
        #expect(formats.size(1_024).hasPrefix("1 "))
    }

    @Test func datesByDistance() {
        let ms = { (d: Date) in Int64(d.timeIntervalSince1970 * 1000) }
        #expect(formats.date(ms: ms(now.addingTimeInterval(-3600)), now: now).contains(":"))
        let earlier = formats.date(ms: ms(now.addingTimeInterval(-86_400 * 30)), now: now)
        #expect(earlier.contains("Oct") && !earlier.contains("2026"))
        #expect(formats.date(ms: ms(now.addingTimeInterval(-86_400 * 400)), now: now).contains("2025"))
    }

    @Test func colours() {
        #expect(RGB(hex: "#ff8000") == RGB(0xff8000))
        #expect(RGB(hex: "") == nil && RGB(hex: "#12345") == nil)
        #expect(RGB(0xff8000).green > 0.5 && RGB(0xff8000).green < 0.51)
        // The core's palette: an accent for both themes, also for no primary.
        #expect(HearthColours(primary: "#0f6cbd").accent.light != HearthColours(primary: "#0f6cbd").accent.dark)
        _ = HearthColours(primary: "")
    }

    @Test func passkeyOptionsAndAnswer() throws {
        let c = try PasskeyChallenge(json: #"{"challenge":"AAEC_w","rpId":"hearth.test","allowCredentials":[{"id":"BAU","type":"public-key"}],"userVerification":"required"}"#)
        #expect(c.challenge == Data([0, 1, 2, 255]) && c.relyingParty == "hearth.test")
        #expect(c.allowedCredentials == [Data([4, 5])] && c.userVerification == "required")
        #expect(throws: PasskeyError.malformed("rpId")) { try PasskeyChallenge(json: #"{"challenge":"AA"}"#) }

        let a = PasskeyAssertion(credentialID: Data([251, 255]), clientDataJSON: Data("{}".utf8),
                                 authenticatorData: Data([1]), signature: Data([2]), userHandle: nil)
        #expect(a.json() == #"{"authenticatorAttachment":"platform","clientExtensionResults":{},"id":"-_8","rawId":"-_8","response":{"authenticatorData":"AQ","clientDataJSON":"e30","signature":"Ag"},"type":"public-key"}"#)
    }

    @Test func budgetLines() {
        #expect(BudgetMeasurement.coldStartToFiles(.milliseconds(312), sinceMain: .milliseconds(90)).line
            == "budget cold-start-files ms=312.0 main-ms=90.0")
        #expect(BudgetMeasurement.folderFirstRows(entries: 10_000, .microseconds(12_500), toView: .milliseconds(9),
                                                  pagesRead: 1).line
            == "budget folder-first-rows entries=10000 ms=12.5 view-ms=9.0 pages=1")
        #expect(BudgetMeasurement.floor(.milliseconds(250)).line == "budget floor ms=250.0")
        // The transfer lines ci/apple/ui-tests.sh reads: a measurement, and
        // the step a run stopped at when it has none.
        #expect(BudgetMeasurement.transfer(upload: false, bytes: 64 << 20, .milliseconds(500)).line
            == "budget transfer down bytes=67108864 ms=500.0 mbs=134.2")
        #expect(BudgetMeasurement.transferStopped(at: "list").line == "budget transfer-stopped at=list")
    }
}
