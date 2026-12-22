package com.danvics.hearth

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.files
import com.danvics.hearth.Flows.row
import com.danvics.hearth.Flows.until
import com.danvics.hearth.signin.AssetLinks
import com.danvics.hearth.signin.SystemBrowser
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A passkey on a server that is not built into the app and does not let it
 * ask for passkeys itself (the stand-in: another host, no assetlinks.json):
 * the button is there, it opens the server's own page, and the page's link
 * back, sent as a browser sends it, signs in. The test plays the browser.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class WebSignInFlowTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val opened = java.util.concurrent.LinkedBlockingQueue<String>()

    @Before fun clean() {
        Device.resetStandin()
        Device.signedOut()
        SystemBrowser.played = com.danvics.hearth.signin.PageOpener { opened.add(it) }
    }

    @After fun done() {
        SystemBrowser.played = null
        Device.resetStandin()
    }

    /** Follows the page's link [id] as Chrome does: the intent address read,
     *  browsable, to the package it names and to no component. */
    private fun follow(id: String) {
        val page = checkNotNull(opened.poll(20, java.util.concurrent.TimeUnit.SECONDS)) { "no page was opened" }
        assertTrue(page, page.startsWith(Device.origin + "/connect/app/"))
        val href = java.net.URL(page).readText().substringAfter("<a id=$id href=\"").substringBefore('"').replace("&amp;", "&")
        val intent = Intent.parseUri(href, Intent.URI_INTENT_SCHEME).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        assertEquals("com.danvics.hearth", intent.`package`)
        InstrumentationRegistry.getInstrumentation().targetContext.startActivity(intent)
    }

    @Test
    fun aPasskeyOnTheServersOwnPage() = Device.withNewIntents {
        compose.until("passkey")
        Device.shot("web-sign-in")
        // Cancelled there: the form as it was.
        compose.onNodeWithTag("passkey").performScrollTo().performClick()
        follow("cancel")
        compose.until("passkey")
        assertTrue(compose.onAllNodes(hasTestTag("error")).fetchSemanticsNodes().isEmpty())
        compose.onNodeWithTag("passkey").performScrollTo().performClick()
        follow("allow")
        compose.files()
        compose.row("Documents")
        Device.screencap("web-sign-in")
    }

    /** The organisation's sign-in opens the same page; an older server has
     *  neither button. */
    @Test
    fun whatTheServerHasIsOffered() {
        Device.web("POST", "/standin/web-signin", """{"on":true,"sso":"Acme"}""")
        Device.withNewIntents {
            compose.until("sso")
            Device.shot("web-sign-in-sso")
            compose.onNodeWithTag("sso").performScrollTo().performClick()
            follow("allow")
            compose.files()
        }
        Device.signedOut()
        Device.web("POST", "/standin/web-signin", """{"on":false}""")
        Device.launch().use {
            compose.until("email-code")
            Thread.sleep(2_000)
            assertTrue(compose.onAllNodes(hasTestTag("passkey")).fetchSemanticsNodes().isEmpty())
            assertTrue(compose.onAllNodes(hasTestTag("sso")).fetchSemanticsNodes().isEmpty())
        }
    }

    /** Hearth's file read as Android reads it: this package, one of its
     *  keys, and the right to its passkeys, all three. */
    @Test
    fun theFileMustNameThisAppAndItsKey() {
        fun file(app: String, key: String, relation: String) =
            """[{"relation":["delegate_permission/common.handle_all_urls","delegate_permission/common.$relation"],
                "target":{"namespace":"android_app","package_name":"$app","sha256_cert_fingerprints":["00:11","$key"]}}]"""
        val good = file("com.danvics.hearth", "ab:cd", "get_login_creds")
        assertTrue(AssetLinks.names(good, "com.danvics.hearth", setOf("AB:CD")))
        assertFalse(AssetLinks.names(good, "com.danvics.hearth.talk", setOf("AB:CD")))
        assertFalse(AssetLinks.names(good, "com.danvics.hearth", setOf("EF:01")))
        assertFalse(AssetLinks.names(file("com.danvics.hearth", "AB:CD", "other"), "com.danvics.hearth", setOf("AB:CD")))
        for (none in listOf("[]", "{}", "<html>", "")) assertFalse(AssetLinks.names(none, "com.danvics.hearth", setOf("AB:CD")))
    }
}
