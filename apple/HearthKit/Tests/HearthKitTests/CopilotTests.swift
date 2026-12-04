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
