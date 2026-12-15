package com.danvics.hearth.talk.call

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.danvics.hearth.talk.R
import com.danvics.hearth.talk.ui.Avatar

/**
 * A call ringing while the lock screen is up (the call notification's
 * full-screen intent brought the app there): the caller's name, the kind
 * of call, Decline and Answer, on the call screen's ground. Nothing else
 * of the account shows until the person unlocks.
 */
@Composable
fun RingingScreen(name: String, video: Boolean, onAnswer: () -> Unit, onDecline: () -> Unit) {
    Box(Modifier.fillMaxSize().background(Color(0xFF101214)).testTag("ring")) {
        Column(Modifier.statusBarsPadding().padding(start = 20.dp, top = 16.dp)) {
            Text(name, color = Color.White, fontSize = 24.sp, modifier = Modifier.testTag("ring-name"))
            Text(
                stringResource(if (video) R.string.incoming_video_call else R.string.incoming_call),
                color = Color.White.copy(alpha = 0.85f), fontSize = 15.sp, letterSpacing = 0.3.sp,
                modifier = Modifier.padding(top = 4.dp),
            )
        }
        Avatar(name, 160.dp, null, { null }, Modifier.align(Alignment.Center))
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().navigationBarsPadding().padding(start = 48.dp, end = 48.dp, bottom = 40.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Round(Color(0xFFE5372C), R.drawable.ic_call_end, R.string.decline, "ring-decline", onDecline)
            Round(Color(0xFF1E8E3E), R.drawable.ic_call, R.string.answer, "ring-answer", onAnswer)
        }
    }
}

/** One round button of the ringing screen. */
@Composable
private fun Round(colour: Color, icon: Int, label: Int, tag: String, onClick: () -> Unit) {
    Box(
        Modifier.size(72.dp).clip(CircleShape).background(colour).clickable(onClick = onClick).testTag(tag).semantics { role = Role.Button },
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), stringResource(label), Modifier.size(30.dp), tint = Color.White)
    }
}
