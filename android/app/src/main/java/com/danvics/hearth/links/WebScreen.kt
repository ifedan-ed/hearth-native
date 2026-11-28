package com.danvics.hearth.links

import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.danvics.hearth.R
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.WebTicket
import java.net.URI

/**
 * An area not native yet, at [next] (a path of Hearth's web app): a
 * one-time web ticket from the core, posted as a form to its exchange in
 * a web view, which signs the web view in and lands on [next]. The bar
 * names the area ([title]).
 */
@Composable
fun WebScreen(core: HearthInterface, origin: String, next: String, title: String, onClose: () -> Unit) {
    var ticket by remember(next) { mutableStateOf<WebTicket?>(null) }
    var problem by remember(next) { mutableStateOf<String?>(null) }
    LaunchedEffect(next) {
        try {
            ticket = core.webTicket(next)
        } catch (e: CoreException.Offline) {
            problem = ""
        } catch (e: CoreException) {
            problem = e.words()
        }
    }
    val t = ticket
    when {
        t != null -> WebPage(title, URI(origin).host, onClose, tag = "web-page") { web ->
            val form = "ticket=" + Uri.encode(t.ticket) + "&next=" + Uri.encode(t.next)
            web.postUrl(t.exchangeUrl, form.toByteArray())
        }
        problem != null -> Column(
            Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Text(problem.orEmpty().ifEmpty { stringResource(R.string.error_offline) }, color = MaterialTheme.colorScheme.error)
            TextButton(onClick = onClose) { Text(stringResource(R.string.close)) }
        }
        else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
    }
}
