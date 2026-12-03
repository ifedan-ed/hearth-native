package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth's part in Hearth Talk's handoff flow (talk/.../HandoffFlowTest),
 * run by the lane around it, by class: [signIn] leaves Hearth signed in
 * as demo on the stand-in (the provider then answers Talk), [signInLive]
 * as the live run's temporary account; [signOut]
 * signs Hearth out, which ends Talk's handed-off session on Hearth.
 * Left out of Hearth's own suite (`-e notClass`).
 */
@RunWith(AndroidJUnit4::class)
class HandoffSide {
    @Test fun signIn() {
        Device.signedInDemo()
    }

    /** Signed in as the live run's temporary account (its username and
     *  password in /data/local/tmp/hearth-live, as LiveFlow reads them). */
    @Test fun signInLive() {
        val (user, password) = Device.readShell("cat /data/local/tmp/hearth-live").lines()
        val h = Device.services().hearth
        kotlinx.coroutines.runBlocking {
            Device.signedOut()
            h.signIn(user, password)
        }
    }

    @Test fun signOut() {
        Device.signedOut()
    }
}
