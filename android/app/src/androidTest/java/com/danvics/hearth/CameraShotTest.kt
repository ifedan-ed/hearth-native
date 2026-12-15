package com.danvics.hearth

import androidx.activity.ComponentActivity
import androidx.compose.runtime.MutableState
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.danvics.hearth.platform.rememberCameraShot
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The file a photo is being taken into is still known after the activity
 * was recreated behind the camera (the screens that take photos all hold
 * it in rememberCameraShot): held in plain remember it was null again,
 * and the photo was dropped.
 */
@RunWith(AndroidJUnit4::class)
class CameraShotTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test
    fun theShotIsKeptThroughARecreatedActivity() {
        val restoration = StateRestorationTester(compose)
        var shot: MutableState<File?>? = null
        restoration.setContent { shot = rememberCameraShot() }
        val file = File(compose.activity.cacheDir, "camera/1.jpg")
        val before = shot!!
        compose.runOnIdle { before.value = file }
        restoration.emulateSavedInstanceStateRestore()
        compose.runOnIdle {
            assertNotSame("a new composition's state", before, shot)
            assertEquals(file, shot!!.value)
        }
    }
}
