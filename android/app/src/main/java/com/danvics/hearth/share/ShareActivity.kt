package com.danvics.hearth.share

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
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
import com.danvics.hearth.files.FolderPicker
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
                        else -> FolderPicker(services.hearth, R.string.upload_here, R.string.upload_here, exclude = null, onPick = { dir ->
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
