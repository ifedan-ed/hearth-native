package com.danvics.hearth.talk.list

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Person
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.said
import com.danvics.hearth.talk.model.sayNotDone
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.KindPicker
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * New chat: the kind (Encrypted unless Standard is picked), New group, and
 * Hearth's people searched; one opens the chat with them (the core opens
 * the direct chat, or finds the one there is, which keeps its kind).
 */
@Composable
fun NewChatScreen(talk: TalkService, onBack: () -> Unit, onOpened: (Long) -> Unit) {
    var grouping by remember { mutableStateOf(false) }
    if (grouping) {
        BackHandler { grouping = false }
        NewGroupScreen(talk, onBack = { grouping = false }, onOpened = onOpened)
        return
    }
    val c = talkColours
    var standard by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var opening by remember { mutableStateOf(false) }
    var failed by remember { mutableStateOf(false) }
    PeopleSearch(talk, "new-chat", onBack, action = null) { people ->
        item {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable(enabled = !opening) {
                    opening = true
                    failed = false
                    scope.launch {
                        try {
                            onOpened(talk.savedMessages())
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            failed = true
                        } finally {
                            opening = false
                        }
                    }
                }.padding(horizontal = 20.dp).testTag("saved-messages"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(48.dp).background(c.high, RoundedCornerShape(24.dp)), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_lock), null, tint = c.text)
                }
                Spacer(Modifier.width(16.dp))
                Text(stringResource(if (failed) R.string.saved_messages_failed else R.string.saved_messages), fontSize = 17.sp, color = c.text)
            }
        }
        item {
            KindPicker(standard, { standard = it }, Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
        }
        item {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 64.dp).clickable { grouping = true }.padding(horizontal = 20.dp).testTag("new-group"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(48.dp).background(c.high, RoundedCornerShape(24.dp)), contentAlignment = Alignment.Center) {
                    Icon(painterResource(R.drawable.ic_people_add), null, tint = c.text)
                }
                Spacer(Modifier.width(16.dp))
                Text(stringResource(R.string.new_group), fontSize = 17.sp, color = c.text)
            }
        }
        items(people, key = { it.userId }) { p ->
            PersonRow(p, Modifier.clickable { scope.launch { runCatching { talk.openDirect(p.userId, standard) }.onSuccess(onOpened).onFailure { e -> sayNotDone(context, e.said()) } } }.testTag("person:${p.name}"))
        }
    }
}

/**
 * New group: a name, the kind (Standard unless Encrypted is picked) and the
 * people, ticked from Hearth's people search; Create makes it and opens it.
 */
@Composable
private fun NewGroupScreen(talk: TalkService, onBack: () -> Unit, onOpened: (Long) -> Unit) {
    val c = talkColours
    var name by remember { mutableStateOf("") }
    var standard by remember { mutableStateOf(true) }
    var picked by remember { mutableStateOf(emptyList<Person>()) }
    var making by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val create = {
        making = true
        scope.launch {
            runCatching { talk.createGroup(name.trim(), picked.map { it.userId }, standard) }.onSuccess(onOpened).onFailure { e -> sayNotDone(context, e.said()) }
            making = false
        }
    }
    PeopleSearch(talk, "new-group", onBack, action = {
        TextButton(onClick = { create() }, enabled = picked.isNotEmpty() && !making, modifier = Modifier.testTag("group-create")) {
            Text(stringResource(R.string.create))
        }
    }) { found ->
        item {
            Column(Modifier.padding(horizontal = 20.dp, vertical = 8.dp)) {
                Box(Modifier.fillMaxWidth().height(52.dp).background(c.high, RoundedCornerShape(12.dp)).padding(horizontal = 16.dp), contentAlignment = Alignment.CenterStart) {
                    if (name.isEmpty()) Text(stringResource(R.string.group_name), color = c.muted, fontSize = 16.sp)
                    BasicTextField(
                        name, { name = it }, singleLine = true,
                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                        cursorBrush = SolidColor(c.accent),
                        modifier = Modifier.fillMaxWidth().testTag("group-name"),
                    )
                }
                Spacer(Modifier.height(12.dp))
                KindPicker(standard, { standard = it })
            }
        }
        // Those ticked stay at the top while the search changes.
        val shown = picked + found.filter { p -> picked.none { it.userId == p.userId } }
        items(shown, key = { it.userId }) { p ->
            val on = picked.any { it.userId == p.userId }
            PersonRow(
                p,
                Modifier.clickable { picked = if (on) picked.filter { it.userId != p.userId } else picked + p }.testTag("pick:${p.name}"),
            ) {
                Icon(
                    painterResource(if (on) R.drawable.ic_selected else R.drawable.ic_unselected), null,
                    Modifier.size(24.dp), tint = if (on) c.accent else c.muted,
                )
            }
        }
    }
}

/**
 * A page of Hearth's people: the bar with Back, the search field and
 * [action] at its end, then [content] with the people found,
 * asked once the typing pauses rather than at every letter.
 */
@Composable
private fun PeopleSearch(
    talk: TalkService,
    tag: String,
    onBack: () -> Unit,
    action: (@Composable () -> Unit)?,
    content: androidx.compose.foundation.lazy.LazyListScope.(List<Person>) -> Unit,
) {
    val c = talkColours
    var query by remember { mutableStateOf("") }
    var people by remember { mutableStateOf(emptyList<Person>()) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    LaunchedEffect(query) {
        delay(200)
        people = runCatching { talk.people(query) }.getOrDefault(emptyList())
    }
    Box(Modifier.fillMaxSize().background(c.page).statusBarsPadding().imePadding().testTag(tag)) {
        LazyColumn(Modifier.fillMaxSize()) {
            item {
                SearchBar(query, { query = it }, R.string.search_people, "people-search", onBack, focus, action)
            }
            content(people)
        }
    }
}

/** A page's top bar: Back, the search field ([focus]: asks for its focus,
 *  [tag]: its tag) with [hint] while empty, and [action] at the end. */
@Composable
internal fun SearchBar(
    query: String, onQuery: (String) -> Unit, hint: Int, tag: String, onBack: () -> Unit,
    focus: FocusRequester? = null, action: (@Composable () -> Unit)? = null,
) {
    val c = talkColours
    Row(Modifier.fillMaxWidth().padding(8.dp).height(56.dp).background(c.high, RoundedCornerShape(28.dp)), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack) {
            Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back), tint = c.text)
        }
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) Text(stringResource(hint), color = c.muted, fontSize = 16.sp)
            BasicTextField(
                query, onQuery, singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                cursorBrush = SolidColor(c.accent),
                modifier = Modifier.fillMaxWidth().then(if (focus != null) Modifier.focusRequester(focus) else Modifier).testTag(tag),
            )
        }
        action?.invoke()
    }
}

/** A person found: their initials, name and username, and [end] after. */
@Composable
private fun PersonRow(p: Person, modifier: Modifier, end: @Composable () -> Unit = {}) {
    val c = talkColours
    Row(modifier.fillMaxWidth().heightIn(min = 72.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
        Avatar(p.name, 48.dp, null, { null })
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(p.name, fontSize = 17.sp, color = c.text)
            Text("@${p.username}", fontSize = 14.sp, color = c.muted)
        }
        end()
    }
}
