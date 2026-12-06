package com.danvics.hearth.notes

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.core.content.IntentCompat
import com.danvics.hearth.R
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.MainActivity
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.ui.HearthTheme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

/**
 * Capture from Android's share sheet into Notes (plan section 4): words,
 * links and pictures another app shares become a page in Quick Notes, not
 * a file in Files (the share target that imported files went, Maintainer,
 * 2026-12-03). Quick capture's sheet opens over the app that shared,
 * filled with what came; Save files it and goes back. Signed out, Hearth
 * opens to sign in.
 */
class CaptureActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val services = (application as HearthApplication).current()
        if (services == null || !services.signedIn()) {
            startActivity(Intent(this, MainActivity::class.java))
            finish()
            return
        }
        val core = services.hearth
        setContent {
            HearthTheme(primary = core.account()?.primary.orEmpty()) {
                var draft by remember { mutableStateOf<CaptureDraft?>(null) }
                LaunchedEffect(Unit) { draft = Shared.draft(this@CaptureActivity, intent) }
                draft?.let { d ->
                    CaptureSheet(d, voice = false, onSave = { save(core, it) }, onDismiss = { finish() })
                }
            }
        }
    }

    /** Files the capture on the process's own scope (the sheet and this
     *  activity close at once), says so, and goes back. */
    private fun save(core: HearthInterface, draft: CaptureDraft) {
        val app = applicationContext
        background.launch {
            try {
                Captures.save(core, draft)
                launch(Dispatchers.Main) { Toast.makeText(app, R.string.added_to_quick_notes, Toast.LENGTH_SHORT).show() }
            } catch (e: CoreException) {
                launch(Dispatchers.Main) { Toast.makeText(app, e.words(), Toast.LENGTH_LONG).show() }
            }
        }
        finish()
    }

    private companion object {
        /** Captures from the share sheet outlive the activity. */
        val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    }
}

/** What a share intent carries, as a capture's draft. */
internal object Shared {
    /** The words, the links among them, and the pictures (copied into the
     *  capture's folder: the sender's grant ends with this activity). */
    suspend fun draft(context: Context, intent: Intent): CaptureDraft {
        val words = listOfNotNull(
            intent.getStringExtra(Intent.EXTRA_SUBJECT),
            intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
        ).map { it.trim() }.filter { it.isNotEmpty() }.distinct()
        val (links, text) = words.partition(::isAddress)
        val pictures = streams(intent).mapNotNull { Captures.keep(context, it) }
        return CaptureDraft(text = text.joinToString("\n"), links = links, pictures = pictures)
    }

    /** Whether [s] is a web address alone (the core takes such a line as
     *  a link too; here it shows as one in the sheet). */
    fun isAddress(s: String): Boolean =
        (s.startsWith("https://") || s.startsWith("http://")) && s.none(Char::isWhitespace)

    /** The pictures an ACTION_SEND or ACTION_SEND_MULTIPLE carries. */
    private fun streams(i: Intent): List<Uri> = when (i.action) {
        Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(i, Intent.EXTRA_STREAM, Uri::class.java))
        Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(i, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
        else -> emptyList()
    }
}
