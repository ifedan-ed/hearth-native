package com.danvics.hearth.links

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.danvics.hearth.R
import java.net.URI

/** A share link's public page: Hearth's web page (the native view of a
 *  share comes with Files in N1). It needs no account. */
@Composable
fun ShareScreen(url: String, onClose: () -> Unit) {
    WebPage(stringResource(R.string.shared_link), URI(url).host, onClose, tag = "share-page") { it.loadUrl(url) }
}
