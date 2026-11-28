package com.danvics.hearth.share

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.clickable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.core.content.IntentCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.transfers.Uploads
import com.danvics.hearth.ui.HearthTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Send to Hearth: Android's share sheet hands files (or text) here; the
 * person picks a folder and they are queued as uploads, which go on in
 * the background after this closes. Signed out, it offers sign-in.
 */
class ShareActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val services = (application as HearthApplication).current()
        if (services == null) {
            // A test build never launched: nowhere to send to yet.
            startActivity(Intent(this, MainActivity::class.java))
            finish()
            return
        }
        val signedIn = services.signedIn()
        val uris = streams(intent)
        val text = intent.getStringExtra(Intent.EXTRA_TEXT).takeIf { uris.isEmpty() }
        setContent {
            HearthTheme(primary = services.hearth.account()?.primary.orEmpty()) {
                Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    var sending by remember { mutableStateOf(false) }
                    val scope = rememberCoroutineScope()
                    when {
                        !signedIn -> Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                            Button(onClick = { startActivity(Intent(this@ShareActivity, MainActivity::class.java)); finish() }, modifier = Modifier.testTag("share-sign-in")) {
                                Text(stringResource(R.string.sign_in))
                            }
                        }
                        sending -> Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
                            CircularProgressIndicator()
                        }
                        else -> FolderScreen(services.hearth, onPick = { dir ->
                            android.util.Log.i("hearth.share", "send ${uris.size} to $dir")
                            sending = true
                            scope.launch {
                                withContext(Dispatchers.IO) {
                                    if (text != null) {
                                        val name = (intent.getStringExtra(Intent.EXTRA_SUBJECT)?.take(60)?.replace('/', '_') ?: "Note") + ".txt"
                                        val f = Uploads.stage(services.hearth, name).apply { writeText(text) }
                                        Uploads.queueStaged(this@ShareActivity, services.hearth, f, dir, name)
                                    } else {
                                        Uploads.queue(this@ShareActivity, services.hearth, uris, dir)
                                    }
                                }
                                android.util.Log.i("hearth.share", "queued")
                                finish()
                            }
                        }, onDismiss = { finish() })
                    }
                }
            }
        }
    }

    /** The files an ACTION_SEND or ACTION_SEND_MULTIPLE carries. */
    private fun streams(i: Intent): List<Uri> = when (i.action) {
        Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(i, Intent.EXTRA_STREAM, Uri::class.java))
        Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(i, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        else -> emptyList()
    }

}

/**
 * The folder to send to, as a screen of its own (the share sheet's target
 * is a whole activity): one's folders from the device's cache, listed
 * again from Hearth on the way down, and Upload here.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun FolderScreenBody(core: com.danvics.hearth.core.HearthInterface, onPick: (String) -> Unit, onClose: () -> Unit) {
    val stack = remember { androidx.compose.runtime.mutableStateListOf("/") }
    val here = stack.last()
    var rows by remember { mutableStateOf(com.danvics.hearth.files.folders(core, here)) }
    androidx.compose.runtime.LaunchedEffect(here) {
        rows = com.danvics.hearth.files.folders(core, here)
        try {
            withContext(Dispatchers.Default) { core.refreshFolder(here) }
        } catch (e: com.danvics.hearth.core.CoreException) {
            // Offline: the cache is what there is.
        }
        rows = com.danvics.hearth.files.folders(core, here)
    }
    androidx.activity.compose.BackHandler { if (stack.size > 1) stack.removeAt(stack.lastIndex) else onClose() }
    androidx.compose.material3.Scaffold(
        topBar = {
            androidx.compose.material3.TopAppBar(
                title = { Text(if (here == "/") stringResource(R.string.my_files) else here.substringAfterLast('/')) },
                navigationIcon = {
                    androidx.compose.material3.IconButton(
                        onClick = { if (stack.size > 1) stack.removeAt(stack.lastIndex) else onClose() },
                        modifier = Modifier.testTag("picker-up"),
                    ) {
                        androidx.compose.material3.Icon(
                            if (stack.size > 1) Icons.AutoMirrored.Filled.ArrowBack else Icons.Filled.Close,
                            stringResource(if (stack.size > 1) R.string.back else R.string.close),
                        )
                    }
                },
            )
        },
        bottomBar = {
            androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth().navigationBarsPadding().padding(16.dp)) {
                Button(onClick = { onPick(here) }, modifier = Modifier.fillMaxWidth().testTag("picker-ok")) { Text(stringResource(R.string.upload_here)) }
            }
        },
    ) { padding ->
        androidx.compose.foundation.lazy.LazyColumn(Modifier.padding(padding).fillMaxSize().testTag("folder-picker")) {
            items(rows.size) { i ->
                val f = rows[i]
                androidx.compose.material3.ListItem(
                    headlineContent = { Text(f.name) },
                    leadingContent = { androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(R.drawable.ic_folder), null) },
                    modifier = Modifier.clickable { stack.add(f.path) }.testTag("pick:${f.name}"),
                )
            }
        }
    }
}

@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
private fun FolderScreen(core: com.danvics.hearth.core.HearthInterface, onPick: (String) -> Unit, onDismiss: () -> Unit) =
    FolderScreenBody(core, onPick, onDismiss)
