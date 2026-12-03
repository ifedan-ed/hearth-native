package com.danvics.hearth.talk.attach

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.FilePicture
import com.danvics.hearth.talk.ui.talkColours

/**
 * The attach sheet (Maintainer, 2026-12-02: Camera, Photo library and Files,
 * nothing else): a strip of the device's newest photos, chosen with a tap
 * (numbered in the order they will be sent), then the three choices as
 * large soft buttons. Files opens the system's file picker, where Hearth
 * is one of the places (its DocumentsProvider).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AttachSheet(
    model: AttachModel,
    onDismiss: () -> Unit,
    onCamera: () -> Unit,
    onLibrary: () -> Unit,
    onFiles: () -> Unit,
    onSend: (List<String>) -> Unit,
) {
    val ui by model.ui.collectAsState()
    val c = talkColours
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = c.low,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
    ) {
        Column(Modifier.fillMaxWidth().padding(bottom = 24.dp).testTag("attach-sheet")) {
            if (ui.recent.isNotEmpty()) {
                LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    items(ui.recent, key = { it }) { photo -> Recent(photo, ui.number(photo)) { model.toggle(photo) } }
                }
            }
            Row(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 24.dp), horizontalArrangement = Arrangement.SpaceAround) {
                Choice(R.drawable.ic_camera, R.string.camera, "attach-camera", onCamera)
                Choice(R.drawable.ic_image, R.string.photo_library, "attach-library", onLibrary)
                Choice(R.drawable.ic_folder, R.string.files, "attach-files", onFiles)
            }
            if (ui.chosen.isNotEmpty()) {
                Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp), horizontalArrangement = Arrangement.End) {
                    Row(
                        Modifier.clip(RoundedCornerShape(24.dp)).background(c.accentFill).clickable { onSend(model.take()) }
                            .padding(horizontal = 20.dp, vertical = 12.dp).testTag("attach-send"),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(painterResource(R.drawable.ic_send), null, Modifier.size(20.dp), tint = c.onAccentFill)
                        Spacer(Modifier.width(8.dp))
                        Text("${stringResource(R.string.send)} ${ui.chosen.size}", color = c.onAccentFill, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }
    }
}

/** One recent photo: 124 dp, 20 dp corners, its check at the top right. */
@Composable
private fun Recent(photo: String, number: Int, onClick: () -> Unit) {
    val c = talkColours
    Box(Modifier.size(124.dp).clip(RoundedCornerShape(20.dp)).clickable(onClick = onClick).testTag("recent:${photo.substringAfterLast('/')}")) {
        FilePicture("recent-$photo", 124.dp, Modifier.size(124.dp), { photo }, placeholder = { Box(Modifier.size(124.dp).background(c.high)) })
        Box(
            Modifier.align(Alignment.TopEnd).padding(6.dp).size(22.dp).clip(CircleShape)
                .background(if (number > 0) c.accentFill else Color.Black.copy(alpha = 0.15f))
                .border(2.dp, Color.White, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (number > 0) Text(number.toString(), color = c.onAccentFill, fontSize = 11.5.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/** A choice: a 68 dp soft rounded square with its icon, the label under it. */
@Composable
private fun Choice(icon: Int, label: Int, tag: String, onClick: () -> Unit) {
    val c = talkColours
    Column(Modifier.width(100.dp).clickable(onClick = onClick).testTag(tag), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(68.dp).background(c.soft, RoundedCornerShape(22.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), null, Modifier.size(28.dp), tint = c.onSoft)
        }
        Spacer(Modifier.height(10.dp))
        Text(stringResource(label), fontSize = 14.sp, fontWeight = FontWeight.Medium, color = c.text)
    }
}
