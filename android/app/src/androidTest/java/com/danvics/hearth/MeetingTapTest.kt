package com.danvics.hearth

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.app.LaunchOrigin
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.push.Notifications
import java.util.concurrent.CopyOnWriteArrayList
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** A tapped notification about somebody waiting at a meeting: the
 *  meeting's page is asked of Hearth Talk, never nothing. */
@RunWith(AndroidJUnit4::class)
class MeetingTapTest {
    @Test
    fun aTappedMeetingIsHandedToTalk() {
        val ins = InstrumentationRegistry.getInstrumentation()
        val asked = CopyOnWriteArrayList<Intent>()
        val monitor = object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult? {
                if (intent.action != Intent.ACTION_VIEW) return null
                asked += intent
                return Instrumentation.ActivityResult(Activity.RESULT_OK, null)
            }
        }
        ins.addMonitor(monitor)
        try {
            // With a Hearth: without one the app stops at its Server screen.
            val tap = Intent(ins.targetContext, MainActivity::class.java)
                .putExtra(LaunchOrigin.EXTRA, Device.origin)
                .putExtra(Notifications.LINK, "/meet/StandinMeetingToken_01")
            ActivityScenario.launch<MainActivity>(tap).use {
                assertEquals("$asked", 1, asked.size)
                assertTrue("${asked[0].data}", asked[0].dataString!!.endsWith("/meet/StandinMeetingToken_01"))
                assertEquals("com.danvics.hearth.talk", asked[0].`package`)
            }
        } finally {
            ins.removeMonitor(monitor)
        }
    }
}
