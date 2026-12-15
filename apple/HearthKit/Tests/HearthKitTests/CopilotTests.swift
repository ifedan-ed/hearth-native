// The Copilot's measurements as the logs carry them (ci/apple reads them).

import Foundation
import Testing
@testable import HearthKit

struct CopilotTests {
    @Test func budgetLinesNameOnlyWhatWasMeasured() {
        #expect(BudgetMeasurement.copilotList(chats: 200, .milliseconds(3)).line == "budget copilot-list chats=200 ms=3.0")
        #expect(BudgetMeasurement.copilotUpdate(.microseconds(1500)).line == "budget copilot-update ms=1.5")
    }

    @MainActor @Test func theDefaultsBeforeTheDeviceHasSettings() {
        #expect(CopilotModel.noPrefs.steps == .summary)
        #expect(!CopilotModel.noPrefs.available)
        #expect(CopilotModel.noPrefs.models.isEmpty)
    }
}

/// The card's page loads only its own string, once; everything after it
/// stays in the card.
struct CopilotPagePolicyTests {
    @Test func onlyThePagesOwnStringLoadsAndOnlyFirst() {
        #expect(CopilotPagePolicy.allows(URL(string: "about:blank"), first: true))
        #expect(!CopilotPagePolicy.allows(URL(string: "about:blank"), first: false))
        #expect(!CopilotPagePolicy.allows(nil, first: true))
        let refused = [
            "about:blank#x", "about:blank?x", "about:srcdoc",
            "https://example.org/", "http://127.0.0.1/", "file:///etc/passwd", "ftp://x/", "wss://x/",
            "hearth://files/all/Welcome.txt", "hearthtalk://room/1", "tel:123", "mailto:a@b.c",
            "sms:123", "itms-services://?action=download-manifest", "javascript:alert(1)",
            "data:text/html,<p>x</p>", "blob:https://x/1",
        ]
        for u in refused {
            #expect(!CopilotPagePolicy.allows(URL(string: u), first: true), "\(u) must stay out")
            #expect(!CopilotPagePolicy.allows(URL(string: u), first: false), "\(u) must stay out")
        }
    }
}
