package com.danvics.hearth.talk.list

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.EncryptedMark
import com.danvics.hearth.talk.ui.StandardMark
import com.danvics.hearth.talk.ui.talkColours

/** Send to: the chat for what another app shared, from the chat list and
 *  its search (left empty before and after). */
@Composable
fun ChooseChatScreen(list: ChatListModel, pictures: Pictures, onBack: () -> Unit, onPick: (Room) -> Unit) {
    val c = talkColours
    val ui by list.ui.collectAsState()
    DisposableEffect(list) {
        list.search("")
        onDispose { list.search("") }
    }
    Column(Modifier.fillMaxSize().background(c.page).statusBarsPadding().navigationBarsPadding().imePadding().testTag("choose-chat")) {
        SearchBar(ui.query, list::search, R.string.search_chats, "choose-search", onBack)
        LazyColumn(Modifier.fillMaxSize().testTag("choose-list")) {
            item { Text(stringResource(R.string.send_to), style = MaterialTheme.typography.titleMedium, color = c.text, modifier = Modifier.padding(16.dp)) }
            items(ui.pinned + ui.rows, key = { it.room.id }) { row -> RoomChoice(row.room, pictures, "choose") { onPick(row.room) } }
        }
    }
}

/** A chat to choose (here and in Forward): photo, name, and the kind's
 *  mark where the list shows it. Its tag is the list's with [tag] before. */
@Composable
fun RoomChoice(room: Room, pictures: Pictures, tag: String, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 8.dp).testTag("$tag:${rowTag(room).removePrefix("row:")}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(room.name, 40.dp, pictureKey(room), { pictures.of(room) })
        Spacer(Modifier.width(16.dp))
        Text(
            room.name, style = MaterialTheme.typography.bodyLarge, color = talkColours.text,
            maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
        )
        if (room.standard || room.twin) {
            Spacer(Modifier.width(6.dp))
            if (room.standard) StandardMark() else EncryptedMark()
        }
    }
}
