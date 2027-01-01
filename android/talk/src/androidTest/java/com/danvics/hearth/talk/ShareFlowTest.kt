package com.danvics.hearth.talk

import android.app.Activity
import android.app.Instrumentation
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performImeAction
import androidx.compose.ui.test.performTextInput
import androidx.core.content.FileProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.danvics.hearth.signin.ServerChoice
import com.danvics.hearth.talk.app.TalkActivity
import com.danvics.hearth.talk.platform.Shared
import java.io.File
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Talk in the share sheet against the stand-in: what an intent carries
 * and what is refused of it; a link shared from a cold start while signed
 * out, waiting through the sign-in for its chat and then in the field;
 * photos and a file shared with Talk open, into an Encrypted and a
 * Standard chat. The share sheet itself is not opened: the intents are
 * those it fires.
 */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
class ShareFlowTest {
    private companion object {
        const val LINK = "https://example.com/bread"

        /** A picture of the device's shell: Talk may read it only by the
         *  right that comes with the share. */
        const val SHELL_PICTURE = "/sdcard/Pictures/talk-share.png"

        val ORANGE = Color.rgb(210, 110, 40)
        val GREEN = Color.rgb(60, 120, 80)
    }

    @get:Rule val compose = createEmptyComposeRule()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val ctx get() = instrumentation.targetContext

    /** What this test put into the device's media. */
    private val made = ArrayList<Uri>()

    @Before fun clean() {
        Shots.signedOut()
        ServerChoice.choose(ctx, Shots.origin)
    }

    @After fun leave() {
        made.forEach { ctx.contentResolver.delete(it, null, null) }
        shell("rm -f $SHELL_PICTURE")
        Shots.post("/standin/reset", "{}")
        Shots.signedOut()
        ctx.getSharedPreferences("server", Context.MODE_PRIVATE).edit().clear().commit()
    }

    @Test
    fun whatAnIntentCarries() {
        val a = Uri.parse("content://media/external/images/media/1")
        val b = Uri.parse("content://media/external/video/media/2")
        val path = Uri.fromFile(File(ctx.noBackupFilesDir, "secrets.bin"))
        val own = FileProvider.getUriForFile(ctx, "${ctx.packageName}.camera", File(ctx.cacheDir, "camera/1.jpg"))
        val ownAsUser = Uri.parse(own.toString().replace("content://", "content://0@"))

        assertEquals(Shared(LINK, emptyList()), of(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_TEXT, LINK).putExtra(Intent.EXTRA_SUBJECT, "Bread")))
        assertEquals(Shared("Two", listOf(a)), of(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, a).putExtra(Intent.EXTRA_TEXT, "Two")))
        assertEquals(Shared("", listOf(a, b)), of(several(a, b)))
        // A path and Talk's own files: left out, and said.
        assertEquals(Shared("", listOf(b), refused = true), of(several(path, own, ownAsUser, b)))
        assertTrue(of(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, path))!!.isEmpty)
        // No share, and an old one come back from the recent apps.
        assertNull(of(Intent(Intent.ACTION_MAIN).putExtra(Intent.EXTRA_TEXT, LINK)))
        assertNull(of(Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_TEXT, LINK).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)))
    }

    /** The system offers one Hearth Talk for words, photos and files. */
    @Test
    fun oneHearthTalkInTheShareSheet() {
        for (action in listOf(Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE)) for (type in listOf("text/plain", "image/png", "application/pdf")) {
            val found = ctx.packageManager.queryIntentActivities(Intent(action).setType(type).setPackage(ctx.packageName), 0)
            assertEquals("$action $type", listOf(TalkActivity::class.java.name), found.map { it.activityInfo.name })
            assertEquals("Hearth Talk", found[0].loadLabel(ctx.packageManager).toString())
        }
    }

    @Test
    fun aLinkSharedWhileSignedOut() {
        val share = Intent(ctx, TalkActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, LINK)
        ActivityScenario.launch<TalkActivity>(share).use { scenario -> Shots.guard("share-link") {
            signIn()
            compose.until("choose:Ben Okafor")
            compose.until("choose:Weekend trip")
            Shots.shot("share-choose")
            // The activity made anew (a rotation) keeps it.
            scenario.recreate()
            compose.until("choose:Ben Okafor")
            compose.onNodeWithTag("choose-search").performTextInput("ben")
            compose.waitUntilDoesNotExist(hasTestTag("choose:Weekend trip"), 10_000)
            compose.onNodeWithTag("choose:Ben Okafor").performClick()
            compose.until("chat")
            compose.until("send")
            compose.onNodeWithTag("field").assertTextEquals(LINK)
            Shots.shot("share-link-in-field")
            Shots.send(compose)
            compose.waitUntilAtLeastOneExists(hasText("Got it: $LINK"), 30_000)
            // Chosen once: the activity made anew asks for nothing.
            scenario.recreate()
            compose.until("chat")
            assertEquals(0, compose.onAllNodesWithTag("choose-chat").fetchSemanticsNodes().size)
        } }
    }

    @Test
    fun photosAndAFileSharedWithTalkOpen() {
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { scenario ->
            lateinit var started: Intent
            scenario.onActivity { started = it.intent }
            try {
                Shots.guard("share-files") {
                    signIn()
                    compose.until("row:Ben Okafor")
                    // A Standard chat beside the Encrypted one with Ben.
                    compose.onNodeWithTag("new-chat-button").performClick()
                    compose.until("new-chat")
                    compose.onNodeWithTag("kind:standard").performClick()
                    compose.onNodeWithTag("people-search").performTextInput("gra")
                    compose.until("person:Grace Hopper")
                    compose.onNodeWithTag("person:Grace Hopper").performClick()
                    compose.until("standard-mark")

                    // From another app (the device's shell), whose picture
                    // Talk has no right to but the share's.
                    val picture = shellPicture()
                    assertTrue("Talk could read it anyway", runCatching { ctx.contentResolver.openInputStream(picture)!!.close() }.isFailure)
                    val said = shell(
                        "am start -W -a ${Intent.ACTION_SEND} -t image/png -d $picture --eu ${Intent.EXTRA_STREAM} $picture " +
                            "--grant-read-uri-permission -n ${ctx.packageName}/${TalkActivity::class.java.name}",
                    )
                    assertTrue(said, "Error" !in said)
                    compose.until("choose:Ben Okafor:encrypted")
                    compose.until("choose:Ben Okafor")
                    Shots.shot("share-choose-kinds")
                    // A wrong tap sends nothing: asked first, Cancel is back
                    // at the list, and a turned screen keeps the question.
                    compose.onNodeWithTag("choose:Ben Okafor").performClick()
                    compose.until("send-confirm")
                    compose.onNodeWithTag("send-cancel").performClick()
                    compose.waitUntilDoesNotExist(hasTestTag("send-confirm"), 5_000)
                    compose.onNodeWithTag("choose:Ben Okafor:encrypted").performClick()
                    compose.waitUntilAtLeastOneExists(hasText("Send to Ben Okafor?"), 5_000)
                    Shots.shot("share-asks")
                    // Made anew by the activity itself: ActivityScenario
                    // follows it by the intent it began with, and did not
                    // hear it come back with the share's.
                    scenario.onActivity {
                        it.intent = started
                        it.recreate()
                    }
                    instrumentation.waitForIdleSync()
                    compose.until("send-confirm")
                    compose.onNodeWithTag("send-confirm").performClick()
                    compose.until("chat")
                    // Ben's answer alone: the cancelled chat got nothing.
                    compose.waitUntilAtLeastOneExists(hasText("Got it"), 60_000)
                    drawn(ORANGE)
                    Shots.shot("share-photo-encrypted")

                    // Several, a photo and a file with words, to the Standard one.
                    val several = several(photo(GREEN), file("Plan.txt", "Bring the cool box"))
                        .setClass(ctx, TalkActivity::class.java).setType("*/*").putExtra(Intent.EXTRA_TEXT, "For Saturday")
                    scenario.onActivity { it.startActivity(several) }
                    compose.until("choose:Ben Okafor")
                    compose.onNodeWithTag("choose:Ben Okafor").performClick()
                    compose.waitUntilAtLeastOneExists(hasText("Send 2 files to Ben Okafor?"), 5_000)
                    Shots.shot("share-asks-files")
                    compose.onNodeWithTag("send-confirm").performClick()
                    compose.until("standard-mark")
                    drawn(GREEN)
                    compose.waitUntilAtLeastOneExists(hasText("Plan.txt", substring = true), 30_000)
                    compose.onNodeWithTag("field").assertTextEquals("For Saturday")
                    Shots.shot("share-files-standard")
                }
            } finally {
                scenario.onActivity { it.intent = started }
            }
        }
    }

    /** A photo picked inside Talk (the attach sheet's Photo library, the
     *  system's picker answered for) is drawn once it is sent, in the chat
     *  it was sent from, as a shared one is. */
    @Test
    fun aPhotoPickedInTalkIsDrawn() {
        val picked = photo(ORANGE)
        val picker = object : Instrumentation.ActivityMonitor() {
            override fun onStartActivity(intent: Intent): Instrumentation.ActivityResult? =
                if (intent.component == null) Instrumentation.ActivityResult(Activity.RESULT_OK, Intent().setData(picked)) else null
        }
        ActivityScenario.launch<TalkActivity>(Intent(ctx, TalkActivity::class.java)).use { Shots.guard("picked-photo") {
            signIn()
            compose.until("row:Ben Okafor")
            compose.onNodeWithTag("row:Ben Okafor").performClick()
            compose.until("attach")
            instrumentation.addMonitor(picker)
            try {
                compose.onNodeWithTag("attach").performClick()
                compose.until("attach-library")
                compose.onNodeWithTag("attach-library").performClick()
                compose.waitUntilAtLeastOneExists(hasText("Got it"), 60_000)
            } finally {
                instrumentation.removeMonitor(picker)
            }
            drawn(ORANGE)
            Shots.shot("picked-photo")
        } }
    }

    private fun of(intent: Intent) = Shared.of(ctx, intent)

    private fun several(vararg uris: Uri): Intent = Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(*uris))

    private fun signIn() {
        compose.until("login")
        compose.onNodeWithTag("login").performTextInput("demo")
        compose.onNodeWithTag("password").performTextInput("demo")
        compose.onNodeWithTag("password").performImeAction()
    }

    /** Waits until the chat's one picture is drawn: [colour] at its
     *  middle, not the plain box that stands there until then. */
    private fun drawn(colour: Int) {
        val picture = SemanticsMatcher("a picture") { it.config.getOrElse(SemanticsProperties.TestTag) { "" }.startsWith("picture:") }
        var seen = 0
        val there = runCatching {
            compose.waitUntil(20_000) {
                val image = runCatching { compose.onNode(picture, useUnmergedTree = true).captureToImage().asAndroidBitmap() }.getOrNull()
                seen = image?.getPixel(image.width / 2, image.height / 2) ?: 0
                listOf(Color.red(seen) - Color.red(colour), Color.green(seen) - Color.green(colour), Color.blue(seen) - Color.blue(colour)).all { kotlin.math.abs(it) < 24 }
            }
        }
        if (there.isFailure) throw AssertionError("the photo is not drawn (its middle is #${Integer.toHexString(seen)})")
    }

    /** A picture of the shell's that the media store lists. */
    private fun shellPicture(): Uri {
        val mine = File(ctx.getExternalFilesDir(null), "talk-share.png")
        mine.outputStream().use { grain(ORANGE).compress(Bitmap.CompressFormat.PNG, 100, it) }
        shell("mkdir -p /sdcard/Pictures")
        shell("cp ${mine.path} $SHELL_PICTURE")
        mine.delete()
        shell("content call --uri content://media --method scan_file --arg $SHELL_PICTURE")
        val images = "content://media/external/images/media"
        val listed = shell("content query --uri $images --projection _id:_display_name")
        val id = listed.lines().firstOrNull { it.trim().endsWith("_display_name=talk-share.png") }
            ?.substringAfter("_id=")?.substringBefore(',') ?: error("not listed: $listed")
        return Uri.parse("$images/$id")
    }

    private fun photo(colour: Int): Uri = media(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, "hills.png", "image/png") { out ->
        grain(colour).compress(Bitmap.CompressFormat.PNG, 100, out)
    }

    /** A photo's worth of [colour]: with a grain, so that it is megabytes
     *  and takes its time to send, as a camera's does. */
    private fun grain(colour: Int): Bitmap {
        val random = java.util.Random(1)
        val w = 2000
        val h = 1500
        val pixels = IntArray(w * h) {
            val n = random.nextInt()
            Color.rgb(Color.red(colour) + (n and 15) - 8, Color.green(colour) + (n shr 4 and 15) - 8, Color.blue(colour) + (n shr 8 and 15) - 8)
        }
        return Bitmap.createBitmap(pixels, w, h, Bitmap.Config.ARGB_8888)
    }

    private fun file(name: String, words: String): Uri =
        media(MediaStore.Downloads.EXTERNAL_CONTENT_URI, name, "text/plain") { it.write(words.toByteArray()) }

    private fun media(into: Uri, name: String, mime: String, write: (java.io.OutputStream) -> Unit): Uri {
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
        }
        val uri = ctx.contentResolver.insert(into, values) ?: error("no place for $name")
        made += uri
        ctx.contentResolver.openOutputStream(uri)!!.use(write)
        return uri
    }

    /** A command by the device's shell; what it said. */
    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command)).use { it.readBytes().decodeToString() }
}
