package com.danvics.hearth.talk.call;

import io.livekit.android.room.track.LocalVideoTrack;

/**
 * The place a shared screen had in the call's connection. LiveKit frees it as
 * the share ends, and when an offer is under way at that moment every later one
 * is refused: nothing shared or turned on after it reaches anyone (its issue
 * 1050, open in 2.32.0). Kept, it stays idle until the call ends. In Java, as
 * LiveKit's setter is internal to its Kotlin.
 */
final class ScreenSlot {
    private ScreenSlot() {}

    /** Before the track is unpublished. */
    static void keep(LocalVideoTrack track) {
        track.setTransceiver$livekit_android_sdk_release(null);
    }
}
