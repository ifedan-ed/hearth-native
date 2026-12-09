package com.danvics.hearth.talk.ui

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Message

/*
 * The two kinds of room (Hearth's docs/plans/talk-standard.md): Encrypted,
 * sealed on the members' devices, and Standard, which Hearth can read.
 * A Standard room carries a small open lock beside its name; an Encrypted
 * one carries nothing, since that is what a chat is unless marked, except
 * in the list beside a Standard chat with the same person (a closed lock).
 */

/** A Standard room's mark: an open lock, read out as "Standard". */
@Composable
fun StandardMark(size: Dp = 16.dp, modifier: Modifier = Modifier) {
    Icon(
        painterResource(R.drawable.ic_lock_open), stringResource(R.string.kind_standard),
        modifier.size(size), tint = talkColours.muted,
    )
}

/** An Encrypted room's mark, a closed lock: only where it tells a direct
 *  chat from the Standard one with the same person (the chat list). */
@Composable
fun EncryptedMark(size: Dp = 16.dp, modifier: Modifier = Modifier) {
    Icon(
        painterResource(R.drawable.ic_lock), stringResource(R.string.kind_encrypted),
        modifier.size(size), tint = talkColours.muted,
    )
}

/** The kind of a room being made, fixed once it is made. */
@Composable
fun KindPicker(standard: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier) {
    val kinds = listOf(
        Triple(false, R.string.kind_encrypted, R.drawable.ic_lock),
        Triple(true, R.string.kind_standard, R.drawable.ic_lock_open),
    )
    SingleChoiceSegmentedButtonRow(modifier.fillMaxWidth().testTag("kind")) {
        kinds.forEachIndexed { i, (value, label, icon) ->
            SegmentedButton(
                selected = standard == value,
                onClick = { onChange(value) },
                shape = SegmentedButtonDefaults.itemShape(i, kinds.size),
                icon = { Icon(painterResource(icon), null, Modifier.size(18.dp)) },
                modifier = Modifier.testTag(if (value) "kind:standard" else "kind:encrypted"),
            ) { Text(stringResource(label)) }
        }
    }
}

/**
 * The name over a message no member wrote, at its run's start: a bot's
 * with a small bot mark, a guest's with "Guest", an imported writer's.
 */
@Composable
fun WriterLine(m: Message, modifier: Modifier = Modifier) {
    val c = talkColours
    Row(modifier.testTag("writer:${m.key}"), verticalAlignment = Alignment.CenterVertically) {
        if (m.bot) {
            Icon(painterResource(R.drawable.ic_bot), stringResource(R.string.bot), Modifier.size(14.dp), tint = c.muted)
            Spacer(Modifier.width(4.dp))
        }
        Text(m.senderName, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = c.muted, maxLines = 1)
        if (m.guest) {
            Spacer(Modifier.width(4.dp))
            Text(stringResource(R.string.guest), fontSize = 13.sp, color = c.muted)
        }
    }
}
