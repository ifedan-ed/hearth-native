package com.danvics.hearth.links

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The bar follows the page's own title, read back to the name. */
class PageTitleTest {
    @Test fun theNameOfHearthsTitle() {
        assertEquals("Illustrated Textbook.pdf", PageTitle.shown("Illustrated Textbook.pdf - Hearth"))
        assertEquals("Mail", PageTitle.shown("(3) Mail - Hearth"))
        assertEquals("Shopping - Notes", PageTitle.shown("Shopping - Notes - Hearth"))
        assertEquals("Report.docx", PageTitle.shown("Report.docx"))
    }

    @Test fun nothingOfItsOwnKeepsTheBar() {
        assertNull(PageTitle.shown(null))
        assertNull(PageTitle.shown(""))
        assertNull(PageTitle.shown("Hearth"))
        assertNull(PageTitle.shown("  - Hearth"))
    }
}
