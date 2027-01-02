package com.danvics.hearth.talk.chat

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.model.Message
import com.danvics.hearth.talk.model.TalkEvent
import com.danvics.hearth.talk.model.TalkService
import com.danvics.hearth.talk.model.Times
import com.danvics.hearth.talk.model.said
import com.danvics.hearth.talk.ui.talkColours
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A thread's state: its root first, then the replies, and the field.
 *  [gone]: its own message was deleted, and the thread with it. [problem]:
 *  why a reply was not sent, said once ("": no reason known). */
data class ThreadUi(val items: List<ChatItem> = emptyList(), val draft: String = "", val gone: Boolean = false, val problem: String? = null)

/**
 * One message's thread (the web's thread panel): its root and replies from
 * the store at once, then from Hearth; replies sent optimistically like a
 * chat's messages, shown in the thread alone. Opening it marks it read.
 */
class ThreadModel(
    private val talk: TalkService,
    private val times: Times,
    private val roomId: Long,
    private val rootKey: String,
) : ViewModel() {
    private val state = MutableStateFlow(ThreadUi())
    val ui: StateFlow<ThreadUi> = state.asStateFlow()

    init {
        reload()
        viewModelScope.launch {
            talk.events.collect { e -> if (e is TalkEvent.RoomChanged && e.roomId == roomId) reload() }
        }
        viewModelScope.launch {
            runCatching { talk.syncThread(roomId, rootKey) }
            runCatching { talk.markThreadRead(roomId, rootKey) }
        }
    }

    /** The person changed the field: the chat's others are told, as from
     *  the chat's own field. */
    fun setDraft(text: String) {
        val was = state.value.draft
        state.update { it.copy(draft = text) }
        if (text != was && text.isNotEmpty()) talk.typing(roomId)
    }

    fun send() {
        val text = state.value.draft.trim()
        if (text.isEmpty()) return
        try {
            talk.sendThreadReply(roomId, rootKey, text)
        } catch (e: Exception) {
            // The words stay in the field, to send again.
            state.update { it.copy(problem = e.said()) }
            return
        }
        state.update { it.copy(draft = "") }
        reload()
    }

    fun said() = state.update { it.copy(problem = null) }

    private fun reload() {
        val messages = talk.thread(roomId, rootKey)
        val group = talk.room(roomId)?.kind == com.danvics.hearth.talk.model.RoomKind.Group
        state.update { it.copy(items = ChatModel.fold(messages, times, group), gone = messages.isEmpty()) }
    }
}

/** A thread over the chat: back, "Thread" and the chat's name, the root and
 *  its replies, and a field to reply in. */
@Composable
fun ThreadScreen(
    model: ThreadModel,
    roomName: String,
    actions: BubbleActions,
    times: Times,
    onClose: () -> Unit,
) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    val list = rememberLazyListState()
    BackHandler(onBack = onClose)
    LaunchedEffect(ui.gone) { if (ui.gone) onClose() }
    val context = LocalContext.current
    val notSent = stringResource(R.string.not_sent)
    LaunchedEffect(ui.problem) {
        val said = ui.problem ?: return@LaunchedEffect
        android.widget.Toast.makeText(context, said.ifEmpty { notSent }, android.widget.Toast.LENGTH_LONG).show()
        model.said()
    }
    LaunchedEffect(ui.items.size) { if (ui.items.isNotEmpty()) list.scrollToItem(ui.items.size - 1) }
    Column(Modifier.fillMaxSize().background(c.ground).statusBarsPadding().navigationBarsPadding().imePadding().testTag("thread")) {
        Row(Modifier.fillMaxWidth().height(64.dp).background(c.header).padding(start = 4.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose, modifier = Modifier.testTag("thread-back")) {
                Icon(painterResource(R.drawable.ic_arrow_back), stringResource(com.danvics.hearth.shared.R.string.back), tint = c.text)
            }
            Column(Modifier.weight(1f).padding(start = 8.dp)) {
                Text(stringResource(R.string.thread), fontSize = 18.sp, fontWeight = FontWeight.Medium, color = c.text)
                Text(roomName, fontSize = 13.5.sp, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("thread-messages"), state = list, contentPadding = PaddingValues(bottom = 12.dp)) {
            items(ui.items, key = { it.id }, contentType = { it::class }) { item ->
                when (item) {
                    is ChatItem.DayLine -> Spacer(Modifier.height(8.dp))
                    is ChatItem.Bubble -> BubbleItem(item, null, actions, times::clock)
                }
            }
        }
        Row(
            Modifier.padding(12.dp).fillMaxWidth().heightIn(min = 56.dp).background(c.high, RoundedCornerShape(28.dp))
                .padding(start = 18.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).padding(vertical = 8.dp), contentAlignment = Alignment.CenterStart) {
                if (ui.draft.isEmpty()) Text(stringResource(R.string.reply), fontSize = 17.sp, color = c.muted)
                BasicTextField(
                    ui.draft, model::setDraft, maxLines = 6,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text, fontSize = 17.sp),
                    cursorBrush = SolidColor(c.accent),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                    modifier = Modifier.fillMaxWidth().testTag("thread-field"),
                )
            }
            Box(
                Modifier.padding(start = 4.dp).size(44.dp).clip(CircleShape).background(c.accentFill)
                    .clickable(enabled = ui.draft.isNotBlank(), onClick = model::send).testTag("thread-send"),
                contentAlignment = Alignment.Center,
            ) {
                Icon(painterResource(R.drawable.ic_send), stringResource(R.string.send), Modifier.size(22.dp), tint = c.onAccentFill)
            }
        }
    }
}
