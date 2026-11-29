package com.danvics.hearth

import android.content.Context
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.Flows.WAIT
import com.danvics.hearth.Flows.password
import com.danvics.hearth.Flows.until
import com.danvics.hearth.accounts.SystemAccount
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Contacts and Calendar as the person meets it: Home's one-time offer
 * after sign-in, Add (the permissions are granted beforehand, as the
 * system's dialog would), Settings' row and screen, and Remove;
 * screenshots of each.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ContactsCalendarFlowTest {
    @get:Rule val compose = createEmptyComposeRule()
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext

    @Before fun clean() {
        DavDevice.grant()
        Device.resetStandin()
        SystemAccount.find(ctx)?.let { SystemAccount.remove(ctx, it) }
        // The offer shows once per account: as on a first sign-in.
        ctx.getSharedPreferences("accounts", Context.MODE_PRIVATE).edit().clear().commit()
        Device.signedOut()
    }

    @Test
    fun offerAddSettingsRemove() {
        Device.launch().use {
            compose.until("login")
            compose.password("demo", "demo")
            compose.until("contacts-calendar-card")
            Device.shot("contacts-offer")
            compose.onNodeWithTag("contacts-calendar-add").performClick()
            compose.waitUntilDoesNotExist(hasTestTag("contacts-calendar-card"), WAIT)
            assertNotNull("the system account is added", SystemAccount.find(ctx))
            Device.shot("contacts-added-home")

            compose.onNodeWithTag("account").performClick()
            compose.until("settings")
            compose.onNodeWithTag("contacts-calendar-row").performScrollTo()
            Device.shot("settings-contacts-calendar")
            compose.onNodeWithTag("contacts-calendar-row").performClick()
            compose.until("contacts-calendar")
            compose.until("accounts-remove")
            DavDevice.waitForSync(SystemAccount.find(ctx)!!)
            Device.shot("contacts-calendar-added")

            compose.until("accounts-remove")
            compose.onNodeWithTag("accounts-remove").performClick()
            compose.until("accounts-add")
            assertNull("removed from the device", SystemAccount.find(ctx))
            Device.shot("contacts-calendar-removed")
            Device.screencap("contacts-calendar")
        }
    }
}
