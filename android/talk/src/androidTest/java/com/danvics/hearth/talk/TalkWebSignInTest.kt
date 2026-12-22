package com.danvics.hearth.talk

import android.content.Intent
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.signin.PageOpener
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.signin.SystemBrowser
import com.danvics.hearth.talk.app.TalkActivity
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth Talk signed in with a passkey on a server that is not built into
 * it (the stand-in), on that server's own page, as Hearth is
 * (WebSignInFlowTest): the page's link names Talk's package and its scheme.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class TalkWebSignInTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val opened = LinkedBlockingQueue<String>()

    @Before fun clean() {
        Shots.signedOut()
        SystemBrowser.played = PageOpener { opened.add(it) }
    }

    @After fun done() {
        SystemBrowser.played = null
    }

    @Test
    fun aPasskeyOnTheServersOwnPage() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        ServerChoice.choose(ctx, Shots.origin)
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { scenario ->
            // ActivityScenario knows the activity by the intent it was
            // started with: put back before it closes.
            lateinit var started: Intent
            scenario.onActivity { started = it.intent }
            try {
                Shots.guard("web-sign-in") {
                    compose.until("passkey")
                    Shots.shot("web-sign-in")
                    compose.onNodeWithTag("passkey").performScrollTo().performClick()
                    val page = checkNotNull(opened.poll(20, TimeUnit.SECONDS)) { "no page was opened" }
                    val href = java.net.URL(page).readText().substringAfter("<a id=allow href=\"").substringBefore('"').replace("&amp;", "&")
                    val intent = Intent.parseUri(href, Intent.URI_INTENT_SCHEME).addCategory(Intent.CATEGORY_BROWSABLE)
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    assertEquals("com.danvics.hearth.talk", intent.`package`)
                    ctx.startActivity(intent)
                    compose.until("row:Ben Okafor")
                }
            } finally {
                scenario.onActivity { it.intent = started }
            }
        }
        Shots.signedOut()
    }
}
