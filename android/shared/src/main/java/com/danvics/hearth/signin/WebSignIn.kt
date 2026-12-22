package com.danvics.hearth.signin

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.browser.customtabs.CustomTabsIntent
import java.net.HttpURLConnection
import java.net.URI
import java.security.MessageDigest
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * What a server's own sign-in page offers the apps (`webSignin` of its
 * answer to GET /api/v1/apps/native; null for a server from before it).
 */
data class WebSignIn(
    /** The page can ask for a passkey (https and a host name). */
    val passkeys: Boolean,
    /** The organisation's sign-in there: its name; null when it is off. */
    val sso: String?,
)

/**
 * How this server's passkeys can be asked for: by the app itself ([native]:
 * the server's assetlinks.json names this app and its key), on the server's
 * own page in the browser ([web]), or both. With neither there is no
 * passkey button.
 */
data class PasskeyWays(val native: Boolean, val web: WebSignIn?) {
    val offered: Boolean get() = native || web?.passkeys == true
}

/** Opens a page in the system's browser; false when there is no browser. */
fun interface PageOpener {
    fun open(url: String): Boolean
}

/** No browser on the device to open the sign-in page in. */
class NoBrowser : Exception()

/**
 * The system's browser over the app (a Custom Tab, or the browser itself
 * where it has none), never a web view: the person's passkeys and saved
 * passwords are there, and the app sees nothing of what is typed.
 */
class SystemBrowser(private val activity: Activity) : PageOpener {
    override fun open(url: String): Boolean {
        played?.let { return it.open(url) }
        return try {
            CustomTabsIntent.Builder().setShowTitle(true).build().launchUrl(activity, Uri.parse(url))
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }

    companion object {
        /** The UI tests' browser (the emulator's is not one a test can
         *  drive reliably); null otherwise. */
        @Volatile var played: PageOpener? = null
    }
}

/**
 * The address the browser came back to after signing in on the server's
 * page (`hearth://signin?...`, `hearthtalk://signin?...`; the manifests'
 * filters), from the activity to the sign-in screen. Any app can send one,
 * so it is only a hint to look: the core takes it when it answers the
 * sign-in this app began, and does nothing for any other.
 */
object SignInReturn {
    private val state = MutableStateFlow<String?>(null)

    /** The address waiting to be read. */
    val waiting: StateFlow<String?> = state.asStateFlow()

    /** Keeps [intent]'s address when it is one; true when it was. */
    fun offer(intent: Intent, scheme: String): Boolean {
        val data = intent.data ?: return false
        if (intent.action != Intent.ACTION_VIEW || data.scheme != scheme || data.host != "signin") return false
        state.value = data.toString()
        return true
    }

    /** Read. */
    fun taken() {
        state.value = null
    }
}

/**
 * Whether a server's Digital Asset Links let this app, as it is signed,
 * ask for the server's passkeys itself. Android checks the same file; read
 * here first, so that a server whose proxy keeps `/.well-known` to itself
 * goes to the page at once instead of through an error.
 */
object AssetLinks {
    /** Asks the server at [origin]. Blocking: called off the main thread. */
    fun letsIn(context: Context, origin: String): Boolean {
        val at = fileFor(origin) ?: return false
        return try {
            val c = URI(at).toURL().openConnection() as HttpURLConnection
            try {
                // As Google's own reader: no redirect is followed.
                c.instanceFollowRedirects = false
                c.connectTimeout = 10_000
                c.readTimeout = 10_000
                c.responseCode == 200 &&
                    names(c.inputStream.use { it.readBytes().decodeToString() }, context.packageName, certificates(context))
            } finally {
                c.disconnect()
            }
        } catch (e: Exception) {
            false
        }
    }

    /**
     * Where a server's file is, or null when its passkeys cannot be asked
     * for in an app at all: passkeys belong to a host name reached by https,
     * and the file is looked for on the host's port 443 whatever port the
     * server is on.
     */
    fun fileFor(origin: String): String? {
        val uri = try { URI(origin) } catch (e: java.net.URISyntaxException) { return null }
        val host = uri.host ?: return null
        val address = host.startsWith("[") || Regex("""\d+(\.\d+){3}""").matches(host)
        return if (uri.scheme != "https" || address) null else "https://$host/.well-known/assetlinks.json"
    }

    /** Whether the statements in [file] let [app], signed with one of
     *  [certs] (SHA-256, as Android prints them), use the site's passkeys. */
    fun names(file: String, app: String, certs: Set<String>): Boolean = try {
        val statements = org.json.JSONArray(file)
        (0 until statements.length()).map(statements::getJSONObject).any { s ->
            val relations = s.getJSONArray("relation")
            val target = s.getJSONObject("target")
            val keys = target.optJSONArray("sha256_cert_fingerprints")
            (0 until relations.length()).any { relations.getString(it) == "delegate_permission/common.get_login_creds" } &&
                target.optString("package_name") == app && keys != null &&
                (0 until keys.length()).any { keys.getString(it).uppercase() in certs }
        }
    } catch (e: org.json.JSONException) {
        false
    }

    /** The certificates this app is signed with. */
    private fun certificates(context: Context): Set<String> {
        val info = context.packageManager.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
        return info.signingInfo?.apkContentsSigners.orEmpty().mapTo(mutableSetOf()) { s ->
            MessageDigest.getInstance("SHA-256").digest(s.toByteArray()).joinToString(":") { "%02X".format(it) }
        }
    }
}
