package com.danvics.hearth.talk.chat

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.FileProvider
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.list.Pictures
import com.danvics.hearth.talk.list.pictureKey
import com.danvics.hearth.talk.model.Body
import com.danvics.hearth.talk.model.MediaKind
import com.danvics.hearth.talk.model.Member
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.Person
import com.danvics.hearth.talk.model.Room
import com.danvics.hearth.talk.model.RoomKind
import com.danvics.hearth.talk.model.said
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.platform.Media
import com.danvics.hearth.talk.platform.OpenedFiles
import com.danvics.hearth.talk.ui.Avatar
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.io.File

/** A chat's details: the chat, its members, the media of the kind shown. */
data class DetailsUi(
    val room: Room? = null,
    val members: List<Member> = emptyList(),
    val kind: MediaKind = MediaKind.Media,
    val media: List<Message> = emptyList(),
    val error: String? = null,
)

/**
 * A chat's details (the web's Chat details): Mute (Hearth keeps it for the
 * person, on every device), a group's name, description and picture, its
 * members (Add people; Remove for its owner; Leave), and the photos and
 * videos, files and voice messages sent in it, from Hearth.
 */
class DetailsModel(private val talk: TalkService, val roomId: Long) : ViewModel() {
    /** The signed-in person (their own row is never offered Remove). */
    val me: Long = talk.me()
    private val state = MutableStateFlow(DetailsUi(room = talk.room(roomId)))
    val ui: StateFlow<DetailsUi> = state.asStateFlow()

    init {
        viewModelScope.launch {
            talk.events.collect { e -> if (e is TalkEvent.RoomsChanged) state.update { it.copy(room = talk.room(roomId)) } }
        }
        refresh()
    }

    private fun refresh() {
        viewModelScope.launch {
            attempt { state.update { it.copy(members = talk.members(roomId)) } }
            loadMedia(state.value.kind)
        }
    }

    /** Runs [work]; Hearth's refusal is shown in the details. */
    private suspend fun attempt(work: suspend () -> Unit) {
        runCatching { work() }.onFailure { e -> state.update { it.copy(error = e.said()) } }
    }

    fun show(kind: MediaKind) = loadMedia(kind)

    private fun loadMedia(kind: MediaKind) {
        state.update { it.copy(kind = kind, media = emptyList()) }
        viewModelScope.launch { attempt { state.update { it.copy(media = talk.media(roomId, kind, null)) } } }
    }

    fun setMuted(on: Boolean) {
        viewModelScope.launch { attempt { talk.setMuted(roomId, on) } }
    }

    fun setAbout(name: String, description: String) {
        viewModelScope.launch { attempt { talk.setAbout(roomId, name, description) } }
    }

    fun setPicture(path: String?, mime: String) {
        viewModelScope.launch { attempt { talk.setPicture(roomId, path, mime) } }
    }

    fun add(person: Person) {
        viewModelScope.launch { attempt { talk.addMembers(roomId, listOf(person.userId)); state.update { it.copy(members = talk.members(roomId)) } } }
    }

    fun remove(m: Member) {
        viewModelScope.launch { attempt { talk.removeMember(roomId, m.userId); state.update { it.copy(members = talk.members(roomId)) } } }
    }

    suspend fun people(query: String): List<Person> = runCatching { talk.people(query) }.getOrDefault(emptyList())

    suspend fun attachment(m: Message): String = talk.attachment(roomId, m.key)

    fun leave(done: () -> Unit) {
        viewModelScope.launch { attempt { talk.leave(roomId); done() } }
    }

    fun deleteChat(forEveryone: Boolean, done: () -> Unit) {
        viewModelScope.launch { attempt { talk.deleteChat(roomId, forEveryone); done() } }
    }
}

@Composable
fun DetailsScreen(
    model: DetailsModel, pictures: Pictures, onView: (Message) -> Unit, onLeft: () -> Unit, onClose: () -> Unit,
    onScheduled: () -> Unit = {},
) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    val room = ui.room ?: return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var adding by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    BackHandler(onBack = onClose)
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        uri?.let { Media.copy(context, it) }?.let { f -> model.setPicture(f.path, f.mime) }
    }
    val me = model.me
    val me0 = ui.members.firstOrNull { it.userId == me }
    if (deleting) {
        DeleteDialog(stringResource(R.string.delete_chat, room.name), everyone = room.owner, onDismiss = { deleting = false }) { all ->
            deleting = false
            model.deleteChat(all, onLeft)
        }
    }
    if (leaving) {
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { leaving = false },
            title = { Text(stringResource(R.string.leave_group, room.name)) },
            confirmButton = {
                TextButton(onClick = { leaving = false; model.leave(onLeft) }, modifier = Modifier.testTag("leave-confirm")) {
                    Text(stringResource(R.string.leave), color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { leaving = false }) { Text(stringResource(R.string.cancel)) } },
        )
    }
    LazyColumn(Modifier.fillMaxSize().background(c.page).statusBarsPadding().navigationBarsPadding().testTag("details")) {
        item {
            Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 12.dp).heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onClose, modifier = Modifier.testTag("details-back")) {
                    Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back), tint = c.text)
                }
                Text(stringResource(R.string.chat_details), fontSize = 20.sp, fontWeight = FontWeight.Medium, color = c.text)
            }
        }
        item {
            Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Avatar(room.name, 88.dp, pictureKey(room), { pictures.of(room) })
                Spacer(Modifier.heightIn(min = 8.dp))
                Text(room.name, fontSize = 22.sp, fontWeight = FontWeight.Medium, color = c.text, modifier = Modifier.testTag("details-name"))
                if (room.kind == RoomKind.Group) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(onClick = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }) { Text(stringResource(R.string.change_picture)) }
                        if (room.picture > 0) TextButton(onClick = { model.setPicture(null, "") }) { Text(stringResource(R.string.remove_picture)) }
                    }
                }
            }
        }
        item {
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.mute), color = c.text, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                Switch(room.muted, model::setMuted, modifier = Modifier.testTag("details-mute"))
            }
        }
        // The person's messages to send later here, when there are any.
        if (room.scheduled > 0) item {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = onScheduled).padding(horizontal = 16.dp).testTag("details-scheduled"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(R.string.scheduled_messages), color = c.text, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                Text(room.scheduled.toString(), color = c.muted)
            }
        }
        if (room.kind == RoomKind.Group) item { About(room, model) }
        ui.error?.let { e -> item { Text(e.ifEmpty { stringResource(com.danvics.hearth.shared.R.string.error_offline) }, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp)) } }
        if (room.kind != RoomKind.Own) {
            item { Header(stringResource(R.string.members_title)) }
            items(ui.members, key = { "m-${it.userId}" }) { m ->
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 16.dp).testTag("member:${m.name}"), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(m.name, 40.dp, null, { null })
                    Column(Modifier.weight(1f).padding(start = 12.dp)) {
                        Text(m.name, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (m.owner) Text(stringResource(R.string.owner), color = c.muted, fontSize = 13.sp)
                    }
                    if (room.kind == RoomKind.Group && me0?.owner == true && m.userId != me) {
                        TextButton(onClick = { model.remove(m) }, modifier = Modifier.testTag("remove:${m.name}")) { Text(stringResource(R.string.remove)) }
                    }
                }
            }
            if (room.kind == RoomKind.Group) {
                item {
                    Row(Modifier.fillMaxWidth().clickable { adding = true }.heightIn(min = 52.dp).padding(horizontal = 16.dp).testTag("add-people"), verticalAlignment = Alignment.CenterVertically) {
                        Icon(painterResource(R.drawable.ic_people_add), null, tint = c.accent)
                        Spacer(Modifier.width(16.dp))
                        Text(stringResource(R.string.add_people), color = c.accent)
                    }
                }
            }
        }
        item {
            val kinds = listOf(MediaKind.Media to R.string.photos_videos, MediaKind.File to R.string.files, MediaKind.Voice to R.string.voice_messages)
            TabRow(kinds.indexOfFirst { it.first == ui.kind }, modifier = Modifier.padding(top = 16.dp)) {
                for ((k, label) in kinds) Tab(ui.kind == k, { model.show(k) }, text = { Text(stringResource(label)) }, modifier = Modifier.testTag("media-tab:$k"))
            }
        }
        if (ui.media.isEmpty()) item { Text(stringResource(R.string.none), color = c.muted, modifier = Modifier.padding(16.dp)) }
        items(ui.media, key = { "x-${it.key}" }) { m ->
            Row(
                Modifier.fillMaxWidth().clickable {
                    if (m.body is Body.Photo && !opensAsFile(m)) onView(m) else scope.launch { runCatching { openFile(context, model.attachment(m), mediaOf(m)) } }
                }.heightIn(min = 52.dp).padding(horizontal = 16.dp).testTag("media:${m.key}"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(painterResource(if (m.body is Body.Photo) R.drawable.ic_image else R.drawable.ic_document), null, tint = c.muted)
                Spacer(Modifier.width(16.dp))
                Text(mediaName(m), color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (room.kind == RoomKind.Group) {
            item {
                // Asked first: one tap left the group for good (an owner's
                // too), where the list and the web ask.
                TextButton(onClick = { leaving = true }, modifier = Modifier.padding(16.dp).testTag("details-leave")) {
                    Text(stringResource(R.string.leave), color = MaterialTheme.colorScheme.error)
                }
            }
        }
        item {
            TextButton(onClick = { deleting = true }, modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 16.dp).testTag("details-delete")) {
                Text(stringResource(R.string.delete_chat_action), color = MaterialTheme.colorScheme.error)
            }
        }
    }
    if (adding) AddPeople(model, onDone = { adding = false })
}

@Composable
private fun Header(text: String) =
    Text(text, style = MaterialTheme.typography.titleSmall, color = talkColours.accent, modifier = Modifier.padding(start = 16.dp, top = 20.dp, bottom = 4.dp))

/** A group's name and description, saved together. */
@Composable
private fun About(room: Room, model: DetailsModel) {
    var name by remember(room.name) { mutableStateOf(room.name) }
    var description by remember { mutableStateOf("") }
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        OutlinedTextField(name, { name = it }, label = { Text(stringResource(R.string.name)) }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("details-name-field"))
        OutlinedTextField(description, { description = it }, label = { Text(stringResource(R.string.description)) }, maxLines = 3, modifier = Modifier.fillMaxWidth().padding(top = 8.dp))
        TextButton(onClick = { model.setAbout(name.trim(), description.trim()) }, enabled = name.isNotBlank() && name != room.name || description.isNotBlank(),
            modifier = Modifier.align(Alignment.End).testTag("details-save")) { Text(stringResource(R.string.save)) }
    }
}

/** Add people: Hearth's people found by name, one tap adds. */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun AddPeople(model: DetailsModel, onDone: () -> Unit) {
    var query by remember { mutableStateOf("") }
    var found by remember { mutableStateOf(emptyList<Person>()) }
    LaunchedEffect(query) { found = if (query.isBlank()) emptyList() else model.people(query) }
    androidx.compose.material3.ModalBottomSheet(onDismissRequest = onDone, containerColor = talkColours.low) {
        Column(Modifier.fillMaxWidth().padding(16.dp).testTag("add-sheet")) {
            OutlinedTextField(query, { query = it }, label = { Text(stringResource(R.string.search_people)) }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("add-search"))
            for (p in found) {
                Row(Modifier.fillMaxWidth().clickable { model.add(p); onDone() }.heightIn(min = 52.dp).testTag("add:${p.name}"), verticalAlignment = Alignment.CenterVertically) {
                    Avatar(p.name, 36.dp, null, { null })
                    Spacer(Modifier.width(12.dp))
                    Text(p.name, color = talkColours.text)
                }
            }
        }
    }
}

internal fun mediaOf(m: Message) = when (val b = m.body) {
    is Body.File -> b.media
    is Body.Voice -> b.media
    is Body.Video -> b.media
    is Body.Photo -> b.media
    else -> null
}

private fun mediaName(m: Message): String = when (val b = m.body) {
    is Body.File -> b.media.name
    is Body.Video -> b.caption.ifEmpty { b.media.name }
    is Body.Photo -> b.caption.ifEmpty { b.media.name }
    is Body.Voice -> b.media.name
    else -> ""
}

/** A chat's file opened by the app that views its kind: copied where the
 *  file provider hands it out (cache/opened), never the core's own copy.
 *  A page or an SVG drawing goes out as text (OpenedFiles.handedOut), so
 *  no browser runs or loads anything for it. */
internal fun openFile(context: android.content.Context, path: String, media: com.danvics.hearth.talk.model.Media?) {
    val src = File(path)
    val (name, mime) = OpenedFiles.handedOut(media?.name ?: "", media?.mime ?: "", src.name) {
        android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(it)
    }
    val out = OpenedFiles.place(context.cacheDir, name).also { it.parentFile?.mkdirs() }
    src.copyTo(out, overwrite = true)
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.camera", out)
    context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
}
