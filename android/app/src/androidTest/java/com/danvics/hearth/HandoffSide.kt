package com.danvics.hearth

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Hearth's part in Hearth Talk's handoff flow (talk/.../HandoffFlowTest),
 * run by the lane around it, by class: [signIn] leaves Hearth signed in
 * as demo on the stand-in (the provider then answers Talk); [signOut]
 * signs Hearth out, which ends Talk's handed-off session on Hearth.
 * Left out of Hearth's own suite (`-e notClass`).
 */
@RunWith(AndroidJUnit4::class)
class HandoffSide {
    @Test fun signIn() {
        Device.signedInDemo()
    }

    @Test fun signOut() {
        Device.signedOut()
    }
}
