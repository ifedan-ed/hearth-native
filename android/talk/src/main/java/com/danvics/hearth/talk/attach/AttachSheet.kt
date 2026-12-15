package com.danvics.hearth.talk.attach

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.talkColours

/**
 * The attach sheet (Maintainer, 2026-12-02: Camera, Photo library and Files,
 * nothing else): the three choices as large soft buttons. Photo library
 * opens the system's photo picker and Files the system's file picker
 * (where Hearth is one of the places, its DocumentsProvider), so Talk
 * needs no permission to the device's photos (Google Play's photo and
 * video policy) and never lists them itself.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AttachSheet(
    onDismiss: () -> Unit,
    onCamera: () -> Unit,
    onLibrary: () -> Unit,
    onFiles: () -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = talkColours.low,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
    ) {
        Row(
            Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 8.dp, bottom = 24.dp).testTag("attach-sheet"),
            horizontalArrangement = Arrangement.SpaceAround,
        ) {
            Choice(R.drawable.ic_camera, R.string.camera, "attach-camera", onCamera)
            Choice(R.drawable.ic_image, R.string.photo_library, "attach-library", onLibrary)
            Choice(R.drawable.ic_folder, R.string.files, "attach-files", onFiles)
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
        // Centred: a long label wraps under its button at large text sizes.
        Text(stringResource(label), fontSize = 14.sp, fontWeight = FontWeight.Medium, color = c.text, textAlign = TextAlign.Center)
    }
}
