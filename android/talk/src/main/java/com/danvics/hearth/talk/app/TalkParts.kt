package com.danvics.hearth.talk.app

import com.danvics.hearth.talk.call.CallEngine
import com.danvics.hearth.talk.call.CallVideo
import com.danvics.hearth.talk.model.TalkService

/**
 * What the signed-in screens run on: Talk itself, the account's name
 * (and photo, where there is one: Hearth has none of people, the samples
 * do), and a call engine made for each call (LiveKit; stills for the sample calls).
 */
class TalkParts(
    val talk: TalkService,
    val accountName: String,
    val accountPicture: (suspend () -> String?)?,
    val newCall: () -> Pair<CallEngine, CallVideo>,
    /** An initials avatar's tone for a name (LocalTone); null: the name's hash. */
    val tone: ((String) -> Int)? = null,
    /** Voice notes' words on this device (the samples' fixed words in test builds). */
    val recognizer: com.danvics.hearth.talk.chat.VoiceRecognizer? = null,
)
