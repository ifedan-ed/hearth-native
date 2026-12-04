package com.danvics.hearth.talk

import com.danvics.hearth.talk.platform.AnswerToken
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** An Answer intent counts only with the ringing call's own token. */
class AnswerTokenTest {
    @Test fun the_ringing_calls_token_answers() = assertTrue(AnswerToken.matches("t-1", "t-1"))

    @Test fun another_token_does_not() = assertFalse(AnswerToken.matches("t-2", "t-1"))

    @Test fun no_token_does_not() {
        assertFalse(AnswerToken.matches(null, "t-1"))
        assertFalse(AnswerToken.matches("", "t-1"))
    }

    @Test fun nothing_ringing_takes_no_answer() {
        assertFalse(AnswerToken.matches("t-1", null))
        assertFalse(AnswerToken.matches("", ""))
    }
}
