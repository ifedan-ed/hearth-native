// The bar follows the page's own title, read back to the name.

import Testing
@testable import HearthKit

struct PageTitleTests {
    @Test func theNameOfHearthsTitle() {
        #expect(PageTitle.shown("Illustrated Textbook.pdf - Hearth") == "Illustrated Textbook.pdf")
        #expect(PageTitle.shown("(3) Mail - Hearth") == "Mail")
        #expect(PageTitle.shown("Shopping - Notes - Hearth") == "Shopping - Notes")
        #expect(PageTitle.shown("Report.docx") == "Report.docx")
    }

    @Test func nothingOfItsOwnKeepsTheBar() {
        #expect(PageTitle.shown(nil) == nil)
        #expect(PageTitle.shown("") == nil)
        #expect(PageTitle.shown("Hearth") == nil)
        #expect(PageTitle.shown("  - Hearth") == nil)
    }
}
