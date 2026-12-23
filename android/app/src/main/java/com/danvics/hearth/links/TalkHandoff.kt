package com.danvics.hearth.links

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R

/**
 * Talk is Hearth Talk, an app of its own (Maintainer, 2026-12-03: no Talk
 * inside Hearth). A Talk link the app is given ([LinkRoute.Talk]) starts
 * Hearth Talk with the link, so it can open that chat; when Hearth Talk
 * is not installed, the shell offers the same place on the web
 * ([NoTalkSheet]). Never a page that hands out apps: the stores do that.
 */
object TalkHandoff {
    /** Hearth Talk's package (its applicationId); the manifest's
     *  <queries> lets this app see whether it is installed. */
    const val PACKAGE = "com.danvics.hearth.talk"

    /** Starts Hearth Talk at [next] (the Talk path, "/talk/r/12", as the
     *  intent's data on Hearth's address). False when it is not installed. */
    fun open(context: Context, origin: String, next: String): Boolean {
        val launch = context.packageManager.getLaunchIntentForPackage(PACKAGE) ?: return false
        launch.data = Uri.parse(origin.trimEnd('/') + next)
        launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return try {
            context.startActivity(launch)
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }
}

/** Hearth Talk is not installed: its icon and name, Open in browser and Not now. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NoTalkSheet(onOpen: () -> Unit, onDismiss: () -> Unit) {
    ModalBottomSheet(onDismissRequest = onDismiss, modifier = Modifier.testTag("talk-sheet")) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = 24.dp).padding(bottom = 24.dp).navigationBarsPadding(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(R.drawable.ic_app_talk), null, Modifier.size(48.dp), tint = MaterialTheme.colorScheme.primary)
            Text(stringResource(R.string.hearth_talk), style = MaterialTheme.typography.titleLarge)
            Button(onClick = { onOpen(); onDismiss() }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("talk-browser")) {
                Text(stringResource(R.string.open_in_browser))
            }
            TextButton(onClick = onDismiss, modifier = Modifier.testTag("talk-not-now")) { Text(stringResource(R.string.not_now)) }
        }
    }
}
