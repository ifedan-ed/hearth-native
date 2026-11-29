package com.danvics.hearth.links

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import com.danvics.hearth.R
import java.net.URI

/** A share link's public page: Hearth's web page in the app's frame (the
 *  native view of a share comes with Files later). It needs no account;
 *  its view is its own, dropped when the page closes. */
@Composable
fun ShareScreen(url: String, onClose: () -> Unit) {
    val context = LocalContext.current
    val views = remember(url) { WebViews(context, URI(url).host) }
    DisposableEffect(views) { onDispose { views.forget() } }
    val place = views.place("share")
    views.attach(place)
    place.start { it.loadUrl(url) }
    WebPage(stringResource(R.string.shared_link), views, place, onBack = onClose, tag = "share-page")
}
