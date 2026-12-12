package com.danvics.hearth.talk

import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.samples.SampleTalk
import java.io.File
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset

/** The sample chats for the tests: UTC, the clock at the mockups' 09:41. */
object Samples {
    val zone: ZoneId = ZoneOffset.UTC
    val now: Long = LocalDate.of(2026, 12, 3).atTime(LocalTime.of(9, 41)).toInstant(ZoneOffset.UTC).toEpochMilli()
    val times = Times(zone) { now }
    private val dir = File(System.getProperty("talk.samples") ?: "../../design/talk-samples")

    fun talk() = SampleTalk({ name -> File(dir, if ('.' in name) name else "$name.png").takeIf { it.exists() }?.path }, zone)
}
