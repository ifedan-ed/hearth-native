package com.danvics.hearth.app

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.R
import com.danvics.hearth.apps.AppDestinations
import com.danvics.hearth.apps.MoreScreen
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.files.CollectOpenings
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.FilesScreen
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.files.NewSheet
import com.danvics.hearth.files.Place
import com.danvics.hearth.files.rememberNewActions
import com.danvics.hearth.home.HomeScreen
import com.danvics.hearth.links.LinkModel
import com.danvics.hearth.links.LinkRoute
import com.danvics.hearth.links.ShareScreen
import com.danvics.hearth.links.WebScreen
import com.danvics.hearth.links.WebViews
import com.danvics.hearth.links.forgetWebSession
import com.danvics.hearth.links.openPlace
import com.danvics.hearth.platform.PasskeyPrompt
import com.danvics.hearth.provider.SystemFiles
import com.danvics.hearth.settings.ConnectModel
import com.danvics.hearth.settings.SettingsScreen
import com.danvics.hearth.accounts.ContactsCalendarCard
import com.danvics.hearth.accounts.ContactsCalendarRow
import com.danvics.hearth.accounts.ContactsCalendarScreen
import com.danvics.hearth.accounts.SystemAccount
import com.danvics.hearth.accounts.SystemAccountModel
import com.danvics.hearth.tasks.TasksModel
import com.danvics.hearth.tasks.TasksScreen
import com.danvics.hearth.signin.SignInModel
import com.danvics.hearth.signin.SignInScreen
import com.danvics.hearth.ui.Avatar
import com.danvics.hearth.ui.FloatingSearch
import com.danvics.hearth.ui.HearthTheme
import com.danvics.hearth.ui.NavItem
import com.danvics.hearth.ui.PillBar
import com.danvics.hearth.ui.PlusButton
import com.danvics.hearth.ui.Sidebar
import java.net.URI
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Width from which the app uses the sidebar and list-detail panes. */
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
                // The web screens' session goes with the app's, and Hearth's
                // root leaves the system's Files app.
                val app = LocalContext.current.applicationContext
                LaunchedEffect(Unit) {
                    forgetWebSession()
                    SystemFiles.announce(app)
                    // Signed out (by the person, or by Hearth): Hearth's
                    // contacts and calendars leave the device too.
                    SystemAccount.find(app)?.let { SystemAccount.remove(app, it) }
                }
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

/** The phones' and tablets' fixed places: keys of [Shell]'s place state;
 *  an app's place is "app:<id>". */
private object Places {
    const val HOME = "home"
    const val FILES = "files"
    const val MORE = "more"
    const val SETTINGS = "settings"
    /** Settings, Contacts and Calendar. */
    const val CONTACTS_CALENDAR = "contacts-calendar"
    /** The Tasks screen (also the account's Tasks app, "app:tasks"). */
    const val TASKS = "tasks"
    fun app(id: String) = "app:$id"
}

/**
 * The signed-in app (docs/design.md, "Navigation"). Phones: the place
 * shown, and at its foot the search field, the pill of main places (Home,
 * Files, Mail, More) and the round New button; an app opened from More
 * covers the screen with its own bar and back. Tablets: a sidebar with
 * every place beside the one shown. Web places keep their views
 * ([WebViews]) for the whole session, so coming back to one is instant.
 */
@Composable
private fun Shell(s: SessionState.SignedIn, services: CoreServices, session: SessionModel, links: LinkModel) {
    val context = LocalContext.current
    val app = context.applicationContext
    val files: FilesModel = viewModel(key = "files-${s.epoch}") {
        FilesModel(services.hearth, services.events, platform = com.danvics.hearth.files.AndroidFilesPlatform(app, services.hearth))
    }
    val transfers: com.danvics.hearth.files.TransfersModel = viewModel(key = "transfers-${s.epoch}") {
        com.danvics.hearth.files.TransfersModel(services.hearth, services.events) { com.danvics.hearth.transfers.Work.transfers(app) }
    }
    val connect: ConnectModel = viewModel(key = "connect-${s.epoch}") { ConnectModel(services.hearth) }
    val accounts: SystemAccountModel = viewModel(key = "accounts-${s.epoch}") {
        SystemAccountModel(app as android.app.Application, services.hearth, s.account, services.origin)
    }
    // Home's one-time offer of Hearth's contacts and calendars on the device.
    var contactsCard by remember(s.epoch) { mutableStateOf(accounts.offerDue()) }
    val views = remember(s.epoch) { WebViews(context, URI(services.origin).host) }
    DisposableEffect(views) { onDispose { views.forget() } }
    val snackbar = remember { SnackbarHostState() }
    val prefs = remember { app.getSharedPreferences("shell", Context.MODE_PRIVATE) }
    var filesAppCard by remember { mutableStateOf(!prefs.getBoolean(FILES_APP_SEEN, false)) }
    val noFilesApp = stringResource(R.string.no_app)
    val scope = rememberCoroutineScope()
    val openFilesApp: () -> Unit = { if (!SystemFiles.open(context)) scope.launch { snackbar.showSnackbar(noFilesApp) } }
    // The sign-in's keyboard does not follow into the app (a quick tap can
    // send the step before the keyboard has finished opening). Hearth's
    // root appears in the system's Files app and pickers at once.
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(s.epoch) {
        keyboard?.hide()
        SystemFiles.announce(app)
    }

    val apps = s.account.apps
    val wide = LocalConfiguration.current.screenWidthDp.dp >= WIDE
    val mainApps = remember(apps) { AppDestinations.main(apps) }
    val phoneMain = remember(mainApps) { mainApps.take(AppDestinations.MAIN_ON_PHONES) }
    var place by rememberSaveable { mutableStateOf(Places.HOME) }
    // Phones: a place opened over the shell (an app from More, Settings).
    var pushed by rememberSaveable { mutableStateOf<String?>(null) }
    // A Hearth web link opened from outside, shown over everything.
    var web by rememberSaveable { mutableStateOf<String?>(null) }
    var newSheet by remember { mutableStateOf(false) }
    var newFolderIn by remember { mutableStateOf<String?>(null) }
    val newActions = rememberNewActions(
        files,
        // In Files' own folder when it shows one (and may add there), else the top.
        into = { if (place == Places.FILES && files.place == Place.MyFiles && files.query == null) files.current else FilesModel.ROOT },
        onFolder = { newFolderIn = it },
    )
    CollectOpenings(files, snackbar, onWeb = { web = it })

    // A link, opened now or before signing in, is followed here.
    val link by links.route.collectAsState()
    LaunchedEffect(link) {
        when (val l = link) {
            is LinkRoute.Files -> {
                pushed = null
                web = null
                place = Places.FILES
                files.openPath(l.path)
                links.done(l)
            }
            is LinkRoute.Web -> {
                pushed = null
                web = l.next
                links.done(l)
            }
            else -> Unit
        }
    }
    // The main web places load ahead, once the first screen is up, so the
    // first visit shows a page, not a loading one.
    LaunchedEffect(views) {
        delay(PREWARM_AFTER_MS)
        for (a in mainApps) runCatching { openPlace(services.hearth, views, Places.app(a.id), a.path) }
    }

    web?.let { next ->
        val key = "link:$next"
        WebScreen(services.hearth, views, key, next, webTitle(s.account, next), onBack = { views.drop(key); web = null })
        return
    }

    val openSettings = { if (wide) place = Places.SETTINGS else pushed = Places.SETTINGS }
    // A place below Settings: in the detail on tablets, over the shell on phones.
    val open = { key: String -> if (wide) place = key else pushed = key }
    val accountButton = @Composable {
        IconButton(onClick = openSettings, modifier = Modifier.testTag("account")) {
            Avatar(s.account.displayName.ifEmpty { s.account.username })
        }
    }
    val openEntry: (FileEntry) -> Unit = { e ->
        if (e.isDir) {
            place = Places.FILES
            files.showFolder(e.path)
        } else {
            files.openFile(e)
        }
    }

    @Composable
    fun Content(key: String, onBack: (() -> Unit)?) {
        when {
            key == Places.HOME -> HomeScreen(
                files, newActions,
                filesAppCard = filesAppCard,
                onFilesApp = openFilesApp,
                onDismissFilesApp = {
                    filesAppCard = false
                    prefs.edit().putBoolean(FILES_APP_SEEN, true).apply()
                },
                onOpen = openEntry,
                onSeeAll = { place = Places.FILES; files.show(Place.Recent) },
                headActions = accountButton,
                offer = if (contactsCard) ({
                    ContactsCalendarCard(accounts, onDone = { contactsCard = false }, onDenied = { open(Places.CONTACTS_CALENDAR) })
                }) else null,
            )
            key == Places.FILES -> FilesScreen(files, transfers, wide, snackbar, newActions, accountButton)
            key == Places.MORE -> MoreScreen(
                s.account, AppDestinations.rest(apps, phoneMain),
                onOpen = { a -> pushed = Places.app(a.id) },
                onSettings = openSettings,
            )
            key == Places.SETTINGS -> SettingsScreen(
                s.account, connect,
                onSignOut = { scope.launch { accounts.leave(); session.signOut() } },
                onFilesApp = openFilesApp, onBack = onBack,
            ) { ContactsCalendarRow(accounts) { open(Places.CONTACTS_CALENDAR) } }
            key == Places.CONTACTS_CALENDAR -> ContactsCalendarScreen(
                accounts,
                onTasks = { open(Places.TASKS) },
                // Back is Settings, where it lives (also when Home's offer opened it).
                onBack = { open(Places.SETTINGS) },
            )
            key == Places.TASKS || key == Places.app("tasks") -> {
                val tasks: TasksModel = viewModel(key = "tasks-${s.epoch}") { TasksModel(services.hearth) }
                // Opened from Contacts and Calendar, back goes there; as the
                // account's Tasks app, as any app.
                TasksScreen(tasks, onBack = if (key == Places.TASKS) ({ open(Places.CONTACTS_CALENDAR) }) else onBack)
            }
            else -> {
                val a = apps.firstOrNull { Places.app(it.id) == key }
                if (a == null) {
                    // The account lost the app while it was open.
                    LaunchedEffect(key) { place = Places.HOME; pushed = null }
                    return
                }
                val compose = if (a.id == "mail") ({ pushed = null; place = key; composeMail(views, services.origin, key) }) else null
                WebScreen(services.hearth, views, key, a.path, a.name, onBack = onBack) {
                    if (wide && compose != null) {
                        IconButton(onClick = compose, modifier = Modifier.testTag("compose")) { Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.compose)) }
                    }
                }
            }
        }
    }

    // A Surface, not a plain box: it gives everything inside the theme's
    // text colour (onBackground), light and dark.
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { Box(Modifier.fillMaxSize()) {
        if (wide) {
            val item = { key: String, label: String, icon: Int, on: Int -> NavItem(key, label, icon, on, "nav:" + key.removePrefix("app:")) }
            Row(Modifier.fillMaxSize()) {
                Sidebar(
                    title = s.account.instanceName,
                    main = listOf(
                        item(Places.HOME, stringResource(R.string.home), R.drawable.ic_app_home, R.drawable.ic_app_home_on),
                        item(Places.FILES, stringResource(R.string.files), R.drawable.ic_app_files, R.drawable.ic_app_files_on),
                    ) + mainApps.map { item(Places.app(it.id), it.name, AppDestinations.icon(it), AppDestinations.iconOn(it)) },
                    apps = AppDestinations.rest(apps, mainApps).map { item(Places.app(it.id), it.name, AppDestinations.icon(it), AppDestinations.iconOn(it)) },
                    appsLabel = stringResource(R.string.apps),
                    footer = listOf(item(Places.SETTINGS, stringResource(R.string.settings), R.drawable.ic_settings, R.drawable.ic_settings)),
                    selected = place,
                    onSelect = { Timings.start(Timings.tab(it.key)); place = it.key },
                )
                VerticalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                Box(Modifier.weight(1f).fillMaxSize().drawWithContent { drawContent(); Timings.end(Timings.tab(place)) }) { Content(place, onBack = null) }
            }
        } else {
            val p = pushed
            if (p != null) {
                BackHandler { pushed = null }
                Content(p, onBack = { pushed = null })
            } else {
                // Back from another main place goes Home first, as Android's own apps do.
                BackHandler(enabled = place != Places.HOME) { place = Places.HOME }
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.weight(1f).drawWithContent { drawContent(); Timings.end(Timings.tab(place)) }) { Content(place, onBack = null) }
                    PhoneFoot(
                        items = listOf(
                            NavItem(Places.HOME, stringResource(R.string.home), R.drawable.ic_app_home, R.drawable.ic_app_home_on, "nav:home"),
                            NavItem(Places.FILES, stringResource(R.string.files), R.drawable.ic_app_files, R.drawable.ic_app_files_on, "nav:files"),
                        ) + phoneMain.map { NavItem(Places.app(it.id), it.name, AppDestinations.icon(it), AppDestinations.iconOn(it), "nav:${it.id}") } +
                            NavItem(Places.MORE, stringResource(R.string.more), R.drawable.ic_more_horizontal, R.drawable.ic_more_horizontal_on, "nav:more"),
                        selected = place,
                        onSelect = { Timings.start(Timings.tab(it.key)); place = it.key },
                        search = (place == Places.HOME || (place == Places.FILES && files.query == null)),
                        onSearch = { place = Places.FILES; files.search("") },
                        plus = when {
                            place == Places.HOME || place == Places.FILES -> ({ newSheet = true })
                            place == Places.app("mail") -> ({ composeMail(views, services.origin, place) })
                            else -> null
                        },
                    )
                }
            }
        }
        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (wide) 16.dp else 140.dp))
    } }

    if (newSheet) NewSheet(newActions, onDismiss = { newSheet = false })
    newFolderIn?.let { into ->
        NameDialog(R.string.new_folder, R.string.create, "", onDone = { files.newFolder(it, into); newFolderIn = null }, onDismiss = { newFolderIn = null })
    }
}

/** The phones' foot: the search field (where there is something to
 *  search), the pill of main places and the round New button (where
 *  something can be made). Hidden while the keyboard is up. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PhoneFoot(
    items: List<NavItem>,
    selected: String,
    onSelect: (NavItem) -> Unit,
    search: Boolean,
    onSearch: () -> Unit,
    plus: (() -> Unit)?,
) {
    if (WindowInsets.isImeVisible) return
    Column(Modifier.fillMaxWidth().navigationBarsPadding().padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 8.dp)) {
        if (search) {
            FloatingSearch(onSearch)
            Spacer(Modifier.height(10.dp))
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            PillBar(items, selected, onSelect, Modifier.weight(1f))
            if (plus != null) {
                Spacer(Modifier.width(12.dp))
                PlusButton(stringResource(R.string.new_), "plus", plus)
            }
        }
    }
}

/** Mail's New: its web place goes to Hearth's composer. */
private fun composeMail(views: WebViews, origin: String, key: String) {
    if (views.has(key)) views.place(key).view.loadUrl(origin.trimEnd('/') + "/mail/compose")
}

/** Home's card about the Files app was dismissed (SharedPreferences "shell"). */
private const val FILES_APP_SEEN = "files-app-seen"

/** How long after the shell's first screen the main web places start loading. */
private const val PREWARM_AFTER_MS = 1500L

/** A web screen's title: the name of the app whose path [next] is in,
 *  else the instance's name. */
private fun webTitle(account: Account, next: String): String {
    val path = next.substringBefore('?')
    return account.apps.firstOrNull { path == it.path || path.startsWith(it.path + "/") }?.name ?: account.instanceName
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
