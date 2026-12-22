package com.danvics.hearth.talk.list

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.talkColours

/**
 * Calls: the chats with a call under way first (Join), then every chat
 * with its call and video buttons. Hearth keeps no call history apart
 * from the chats' own call lines, so this is where a call starts. For a
 * moment after a call the buttons rest ([mayDial], OnCall).
 */
@Composable
fun CallsScreen(model: ChatListModel, pictures: Pictures, contentPadding: PaddingValues, mayDial: Boolean, onCall: (Room, Boolean) -> Unit, onJoin: (Room) -> Unit) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    // Dimmed while they take no press.
    val tint = if (mayDial) c.accent else c.muted.copy(alpha = 0.5f)
    val rooms = (ui.pinned + ui.rows).map { it.room }
    val (live, rest) = rooms.partition { it.call?.active == true }
    LazyColumn(
        Modifier.fillMaxSize().background(c.page).testTag("calls"),
        contentPadding = PaddingValues(bottom = contentPadding.calculateBottomPadding() + 16.dp),
    ) {
        item {
            Text(
                stringResource(R.string.calls), fontSize = 28.sp, color = c.text,
                modifier = Modifier.statusBarsPadding().padding(start = 24.dp, top = 24.dp, bottom = 12.dp),
            )
        }
        items(live + rest, key = { it.id }) { r ->
            Row(Modifier.fillMaxWidth().heightIn(min = 72.dp).padding(start = 20.dp, end = 8.dp).testTag("call-row:${r.name}"), verticalAlignment = Alignment.CenterVertically) {
                Avatar(r.name, 48.dp, pictureKey(r), { pictures.of(r) })
                Spacer(Modifier.width(16.dp))
                Text(r.name, fontSize = 17.sp, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (r.call?.active == true) {
                    Text(
                        stringResource(R.string.join), color = c.onAccentFill, style = MaterialTheme.typography.labelLarge,
                        modifier = Modifier.background(c.accentFill, RoundedCornerShape(18.dp)).clickable { onJoin(r) }
                            .padding(horizontal = 18.dp, vertical = 8.dp).testTag("join:${r.name}"),
                    )
                } else {
                    IconButton(onClick = { onCall(r, true) }) { Icon(painterResource(R.drawable.ic_video), stringResource(R.string.video_call), tint = tint) }
                    IconButton(onClick = { onCall(r, false) }, modifier = Modifier.testTag("voice-call:${r.name}")) { Icon(painterResource(R.drawable.ic_call), stringResource(R.string.voice_call), tint = tint) }
                }
            }
        }
    }
}
