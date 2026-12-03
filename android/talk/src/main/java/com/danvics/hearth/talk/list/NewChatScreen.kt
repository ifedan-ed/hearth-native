package com.danvics.hearth.talk.list

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Person
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * New chat: search Hearth's people and open a chat with one (the core
 * opens the direct chat, or finds the one there is).
 */
@Composable
fun NewChatScreen(talk: TalkService, onBack: () -> Unit, onOpened: (Long) -> Unit) {
    val c = talkColours
    var query by remember { mutableStateOf("") }
    var people by remember { mutableStateOf(emptyList<Person>()) }
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    LaunchedEffect(query) {
        // Asked once the typing pauses, not at every letter.
        delay(200)
        people = runCatching { talk.people(query) }.getOrDefault(emptyList())
    }
    Box(Modifier.fillMaxSize().background(c.page).statusBarsPadding().imePadding().testTag("new-chat")) {
        LazyColumn(Modifier.fillMaxSize()) {
            item {
                Row(Modifier.fillMaxWidth().padding(8.dp).height(56.dp).background(c.high, RoundedCornerShape(28.dp)), verticalAlignment = Alignment.CenterVertically) {
                    IconButton(onClick = onBack) {
                        Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back), tint = c.text)
                    }
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (query.isEmpty()) Text(stringResource(R.string.search_people), color = c.muted, fontSize = 16.sp)
                        BasicTextField(
                            query, { query = it }, singleLine = true,
                            textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                            cursorBrush = SolidColor(c.accent),
                            modifier = Modifier.fillMaxWidth().focusRequester(focus).testTag("people-search"),
                        )
                    }
                }
            }
            items(people, key = { it.userId }) { p ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable { scope.launch { runCatching { talk.openDirect(p.userId) }.onSuccess(onOpened) } }
                        .padding(horizontal = 20.dp).testTag("person:${p.name}"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Avatar(p.name, 48.dp, null, { null })
                    Spacer(Modifier.width(16.dp))
                    androidx.compose.foundation.layout.Column {
                        Text(p.name, fontSize = 17.sp, color = c.text)
                        Text("@${p.username}", fontSize = 14.sp, color = c.muted)
                    }
                }
            }
        }
    }
}
