package com.danvics.hearth.app

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteType
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.Arrangement
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.R
import com.danvics.hearth.apps.AppDestination
import com.danvics.hearth.apps.AppsScreen
import com.danvics.hearth.core.Account
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.FilesScreen
import com.danvics.hearth.links.LinkModel
import com.danvics.hearth.links.LinkRoute
import com.danvics.hearth.links.ShareScreen
import com.danvics.hearth.links.WebScreen
import com.danvics.hearth.links.forgetWebSession
import com.danvics.hearth.platform.PasskeyPrompt
import com.danvics.hearth.settings.ConnectModel
import com.danvics.hearth.settings.SettingsScreen
import com.danvics.hearth.signin.SignInModel
import com.danvics.hearth.signin.SignInScreen
import com.danvics.hearth.ui.HearthTheme

/** The areas of the navigation bar (phones) or rail (tablets). */
private enum class Area { Files, Apps }

/** Width from which the app uses a navigation rail and list-detail panes. */
private val WIDE = 600.dp

/** The app: sign-in, the update screen, or the signed-in shell. */
@Composable
fun HearthRoot(services: CoreServices, passkeys: PasskeyPrompt, links: LinkModel) {
    val session: SessionModel = viewModel { SessionModel(services.hearth, services.events) }
    val state by session.session.collectAsState()
    val link by links.route.collectAsState()
    val signedIn = state as? SessionState.SignedIn
    HearthTheme(primary = signedIn?.account?.primary.orEmpty()) {
        // A share's page needs no account: it opens over whatever is shown.
        (link as? LinkRoute.Share)?.let { share ->
            ShareScreen(share.url, onClose = { links.done(share) })
            return@HearthTheme
        }
        when (val s = state) {
            SessionState.SignedOut -> {
                val model: SignInModel = viewModel { SignInModel(services.hearth, session) }
                // A mailed sign-in link is followed here.
                LaunchedEffect(link) {
                    val l = link as? LinkRoute.SignIn ?: return@LaunchedEffect
                    model.openLink(l.url)
                    links.done(l)
                }
                // The web screens' session goes with the app's.
                LaunchedEffect(Unit) { forgetWebSession() }
                SignInScreen(model, passkeys)
            }
            SessionState.UpdateRequired -> UpdateRequired()
            is SessionState.SignedIn -> {
                // Already signed in: a mailed sign-in link has nothing to do.
                LaunchedEffect(link) { (link as? LinkRoute.SignIn)?.let(links::done) }
                Shell(s, services, session, links)
            }
        }
    }
}

@Composable
private fun Shell(s: SessionState.SignedIn, services: CoreServices, session: SessionModel, links: LinkModel) {
    val context = androidx.compose.ui.platform.LocalContext.current.applicationContext
    val files: FilesModel = viewModel(key = "files-${s.epoch}") {
        FilesModel(services.hearth, services.events, platform = com.danvics.hearth.files.AndroidFilesPlatform(context, services.hearth))
    }
    val transfers: com.danvics.hearth.files.TransfersModel = viewModel(key = "transfers-${s.epoch}") {
        com.danvics.hearth.files.TransfersModel(services.hearth, services.events) { com.danvics.hearth.transfers.Work.transfers(context) }
    }
    val connect: ConnectModel = viewModel(key = "connect-${s.epoch}") { ConnectModel(services.hearth) }
    // The sign-in's keyboard does not follow into the app (a quick tap can
    // send the step before the keyboard has finished opening).
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(s.epoch) { keyboard?.hide() }
    var area by rememberSaveable { mutableStateOf(Area.Files) }
    var settings by rememberSaveable { mutableStateOf(false) }
    // An area not native yet, open as its web screen (its web path).
    var web by rememberSaveable { mutableStateOf<String?>(null) }
    // A link, opened now or before signing in, is followed here.
    val link by links.route.collectAsState()
    LaunchedEffect(link) {
        when (val l = link) {
            is LinkRoute.Files -> {
                settings = false
                web = null
                area = Area.Files
                files.openPath(l.path)
                links.done(l)
            }
            is LinkRoute.Web -> {
                settings = false
                web = l.next
                links.done(l)
            }
            else -> Unit
        }
    }
    web?.let { next ->
        WebScreen(services.hearth, services.origin, next, webTitle(s.account, next), onClose = { web = null })
        return
    }
    if (settings) {
        SettingsScreen(s.account, connect, onSignOut = session::signOut, onBack = { settings = false })
        return
    }
    val accountButton = @Composable { AccountButton(s.account) { settings = true } }
    // The window's width, read directly: no subcomposition in the first frame.
    val wide = LocalConfiguration.current.screenWidthDp.dp >= WIDE
    NavigationSuiteScaffold(
        layoutType = if (wide) NavigationSuiteType.NavigationRail else NavigationSuiteType.NavigationBar,
        navigationSuiteItems = {
            item(
                selected = area == Area.Files, onClick = { area = Area.Files },
                icon = { Icon(painterResource(R.drawable.ic_app_files), null) },
                label = { Text(stringResource(R.string.files)) },
                modifier = Modifier.testTag("nav:files"),
            )
            item(
                selected = area == Area.Apps, onClick = { area = Area.Apps },
                icon = { Icon(painterResource(R.drawable.ic_apps), null) },
                label = { Text(stringResource(R.string.apps)) },
                modifier = Modifier.testTag("nav:apps"),
            )
        },
    ) {
        when (area) {
            Area.Files -> FilesScreen(files, transfers, wide, accountButton, onWeb = { web = it })
            Area.Apps -> AppsScreen(
                s.account.apps,
                onOpen = { d ->
                    when (d) {
                        AppDestination.Files -> area = Area.Files
                        is AppDestination.Web -> web = d.path
                    }
                },
                accountButton = accountButton,
            )
        }
    }
}

/** A web screen's title: the launcher's name of the app whose path [next]
 *  is in, else the instance's name. */
private fun webTitle(account: Account, next: String): String {
    val path = next.substringBefore('?')
    return account.apps.firstOrNull { path == it.path || path.startsWith(it.path + "/") }?.name ?: account.instanceName
}

/** The top bars' way to Settings. */
@Composable
private fun AccountButton(account: Account, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = Modifier.testTag("account")) {
        Icon(painterResource(R.drawable.ic_account), stringResource(R.string.settings) + ": " + account.displayName)
    }
}

/** Hearth needs a newer app. */
@Composable
private fun UpdateRequired() {
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
            Text(stringResource(R.string.update_hearth), style = MaterialTheme.typography.headlineSmall)
        }
    }
}
