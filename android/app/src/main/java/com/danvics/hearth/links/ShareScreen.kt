package com.danvics.hearth.links

import android.annotation.SuppressLint
import android.content.ActivityNotFoundException
import android.content.Intent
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
import java.net.URI

/**
 * A share link's public page, for now Hearth's web page in a web view (the
 * native view of a share comes with Files in N1). Pages of the same Hearth
 * stay in it; a link elsewhere opens in the browser. Back goes back in the
 * page, then closes it.
 */
@SuppressLint("SetJavaScriptEnabled") // Hearth's page is a web app; it is the app's own Hearth.
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareScreen(url: String, onClose: () -> Unit) {
    val host = remember(url) { URI(url).host }
    var web: WebView? = null
    BackHandler {
        val w = web
        if (w != null && w.canGoBack()) w.goBack() else onClose()
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.shared_link)) },
                navigationIcon = { IconButton(onClick = onClose) { Icon(Icons.Filled.Close, stringResource(R.string.close)) } },
            )
        },
    ) { padding ->
        AndroidView(
            modifier = Modifier.padding(padding).fillMaxSize().testTag("share-page"),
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
                    loadUrl(url)
                    web = this
                }
            },
        )
    }
}
