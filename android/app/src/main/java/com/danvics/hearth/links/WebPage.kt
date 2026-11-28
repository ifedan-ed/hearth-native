package com.danvics.hearth.links

import android.annotation.SuppressLint
import android.content.ActivityNotFoundException
import android.content.Intent
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import com.danvics.hearth.R

/**
 * One of Hearth's web pages in the app: a bar with [title] and Close, and
 * a web view that [start] loads. Pages of [host] (this Hearth) stay in it;
 * a link elsewhere opens in the browser. Back goes back in the page, then
 * closes it. Used by share pages and by the areas not native yet.
 */
@SuppressLint("SetJavaScriptEnabled") // Hearth's pages are a web app, of the app's own Hearth.
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun WebPage(title: String, host: String, onClose: () -> Unit, tag: String, start: (WebView) -> Unit) {
    val holder = remember { arrayOfNulls<WebView>(1) }
    BackHandler {
        val w = holder[0]
        if (w != null && w.canGoBack()) w.goBack() else onClose()
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title) },
                navigationIcon = { IconButton(onClick = onClose) { Icon(Icons.Filled.Close, stringResource(R.string.close)) } },
            )
        },
    ) { padding ->
        AndroidView(
            modifier = Modifier.padding(padding).fillMaxSize().testTag(tag),
            factory = { context ->
                WebView(context).apply {
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                            if (request.url.host.equals(host, ignoreCase = true)) return false
                            try {
                                context.startActivity(Intent(Intent.ACTION_VIEW, request.url))
                            } catch (e: ActivityNotFoundException) {
                                // Nothing on the device opens it; the page stays.
                            }
                            return true
                        }
                    }
                    holder[0] = this
                    start(this)
                }
            },
        )
    }
}

/** Forgets the web screens' Hearth session (at sign-out: the web view's
 *  cookies are the signed-in person's). */
fun forgetWebSession() {
    CookieManager.getInstance().removeAllCookies(null)
}
