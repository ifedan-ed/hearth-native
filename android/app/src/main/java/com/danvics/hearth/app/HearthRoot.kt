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
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import com.danvics.hearth.core.TaskViewArg
import com.danvics.hearth.tasks.TasksEntry
import com.danvics.hearth.tasks.TasksModel
import com.danvics.hearth.tasks.TasksPlace
import androidx.lifecycle.viewmodel.compose.viewModel
import com.danvics.hearth.R
import com.danvics.hearth.core.Account
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.files.CollectOpenings
import com.danvics.hearth.pdf.PdfHolder
import com.danvics.hearth.pdf.PdfScreen
import com.danvics.hearth.transfers.Work
import com.danvics.hearth.files.FilesModel
import com.danvics.hearth.files.FilesScreen
import com.danvics.hearth.files.NameDialog
import com.danvics.hearth.files.NewSheet
import com.danvics.hearth.files.canCreate
import com.danvics.hearth.files.Place
import com.danvics.hearth.files.rememberNewActions
import com.danvics.hearth.home.HomeScreen
import com.danvics.hearth.notes.NotesModel
import com.danvics.hearth.library.BookOpening
import com.danvics.hearth.library.LibraryModel
import com.danvics.hearth.library.LibraryPlace
import com.danvics.hearth.library.PdfOpening
import com.danvics.hearth.reader.ReaderActivity
import com.danvics.hearth.notes.NotesPlace
import com.danvics.hearth.links.LinkModel
import com.danvics.hearth.links.LinkRoute
import com.danvics.hearth.links.NoTalkSheet
import com.danvics.hearth.links.OutsideLinks
import com.danvics.hearth.links.TalkHandoff
import com.danvics.hearth.links.ShareScreen
import com.danvics.hearth.links.WebScreen
import com.danvics.hearth.links.WebViews
import com.danvics.hearth.links.KeptOffice
import com.danvics.hearth.links.leaveAsk
import com.danvics.hearth.links.mayHostOffice
import com.danvics.hearth.platform.PasskeyPrompt
import com.danvics.hearth.provider.SystemFiles
import com.danvics.hearth.settings.ConnectModel
import com.danvics.hearth.shortcuts.RecentShortcuts
import com.danvics.hearth.copilot.AttachPicker
import com.danvics.hearth.copilot.CopilotButton
import com.danvics.hearth.copilot.CopilotModel
import com.danvics.hearth.copilot.CopilotPlace
import com.danvics.hearth.copilot.CopilotSettings
import com.danvics.hearth.links.LinkRouter
import com.danvics.hearth.ui.LocalLeadButton
import androidx.compose.runtime.CompositionLocalProvider
import com.danvics.hearth.settings.SettingsScreen
import com.danvics.hearth.accounts.ContactsCalendarCard
import com.danvics.hearth.accounts.ContactsCalendarRow
import com.danvics.hearth.accounts.ContactsCalendarScreen
import com.danvics.hearth.accounts.SystemAccount
import com.danvics.hearth.accounts.SystemAccountModel
import com.danvics.hearth.signin.SignInModel
import com.danvics.hearth.signin.SignInScreen
import com.danvics.hearth.ui.Avatar
import com.danvics.hearth.ui.HearthTheme
import com.danvics.hearth.ui.NavItem
import com.danvics.hearth.ui.BottomBar
import com.danvics.hearth.ui.NewButton
import com.danvics.hearth.ui.Sidebar
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import com.danvics.hearth.BuildConfig

/** Width from which the app uses the sidebar. */
private val WIDE = 600.dp

/** Width from which the sidebar has its labels; narrower, it is a rail. */
private val SIDEBAR_LABELS = 1000.dp

/** Room beside the sidebar from which a place puts two panes side by
 *  side (a list and what is open), and from which Files adds a file's
 *  details as a third. With less, a tablet's places are laid out as a
 *  phone's: on a screen 600 dp wide three columns left Files' list a few
 *  letters (Play's 7-inch screenshots, 2026-12-03). */
private val TWO_PANES = 700.dp
private val THREE_PANES = 900.dp

/** The app: sign-in, the update screen, or the signed-in shell. */
@Composable
fun HearthRoot(services: CoreServices, passkeys: PasskeyPrompt, links: LinkModel) {
    // Keyed by the server: another chosen at sign-in recreates the
    // activity over a new core, and kept models would hold the old one.
    val session: SessionModel = viewModel(key = "session-${services.origin}") { SessionModel(services.hearth, services.events) }
    val state by session.session.collectAsState()
    val link by links.route.collectAsState()
    val signedIn = state as? SessionState.SignedIn
    // The account's one live connection to Hearth: open while the app is
    // started (on screen), closed behind; each opening reads again what is
    // on screen (the core's live.rs). Said signed in or not: the core
    // opens it for the account that signs in.
    LifecycleStartEffect(services) {
        services.hearth.liveFront(true)
        onStopOrDispose { services.hearth.liveFront(false) }
    }
    HearthTheme(primary = signedIn?.account?.primary.orEmpty()) {
        // A share's page needs no account: it opens over whatever is shown.
        (link as? LinkRoute.Share)?.let { share ->
            HoldDocumentLinks(links, session)
            ShareScreen(share.url, links.leaveAsk(), onClose = { links.done(share) })
            return@HearthTheme
        }
        when (val s = state) {
            SessionState.SignedOut -> {
                val model: SignInModel = viewModel(key = "signin-${services.origin}") { SignInModel(services.hearth, session) }
                // A mailed sign-in link is followed here.
                LaunchedEffect(link) {
                    val l = link as? LinkRoute.SignIn ?: return@LaunchedEffect
                    model.openLink(l.url)
                    links.done(l)
                }
                // The web screens' session and stored data and the app's
                // caches go with the app's session (AppData), and Hearth's
                // root leaves the system's Files app.
                val app = LocalContext.current.applicationContext
                LaunchedEffect(Unit) {
                    SystemFiles.announce(app)
                    withContext(Dispatchers.IO) {
                        com.danvics.hearth.platform.AppData.webSession()
                        com.danvics.hearth.platform.AppData.sessionEnded(app)
                        com.danvics.hearth.platform.SessionEnd.run(app)
                        // Signed out (by the person, or by Hearth): Hearth's
                        // contacts and calendars leave the device too. Off
                        // the main thread: a removal may wait for a sync
                        // to let go.
                        SystemAccount.find(app)?.let { SystemAccount.remove(app, it) }
                        // The launcher's shortcuts to the account's recent files too.
                        RecentShortcuts.clear(app)
                    }
                }
                val activity = androidx.activity.compose.LocalActivity.current
                SignInScreen(
                    com.danvics.hearth.ui.AppIconLayers(R.drawable.ic_launcher_background, R.drawable.ic_launcher_foreground), model, passkeys,
                    server = services.origin,
                    // Another Hearth kept: the activity is made again over
                    // a core for it (HearthApplication.services).
                    onServerKept = { activity?.recreate() },
                    // Passkeys work for the Hearth the app's assetlinks name.
                    passkeysOffered = services.origin == BuildConfig.HEARTH_ORIGIN || services.origin == BuildConfig.HEARTH_PUBLIC_ORIGIN,
                    // Hearth is where a handoff comes from, never where it goes.
                    continueAs = null, onContinue = {},
                )
            }
            SessionState.UpdateRequired -> UpdateRequired()
            is SessionState.SignedIn -> {
                // Already signed in: a mailed sign-in link has nothing to do.
                LaunchedEffect(link) { (link as? LinkRoute.SignIn)?.let(links::done) }
                // This session's end clears the app's caches (AppData).
                val app = LocalContext.current.applicationContext
                LaunchedEffect(s.epoch) { withContext(Dispatchers.IO) { com.danvics.hearth.platform.AppData.sessionBegan(app) } }
                Shell(s, services, session, links)
            }
        }
    }
}

/** An external intent must not tear down the page that owns an edit
 *  or its save prompt. The page saves and closes for it (LeaveAsk); the
 *  newest intent goes ahead once it has. */
@Composable
private fun HoldDocumentLinks(links: LinkModel, session: SessionModel) {
    DisposableEffect(links, session) {
        val epoch = (session.session.value as? SessionState.SignedIn)?.epoch
        val owner = links.holdDocument()
        onDispose {
            val current = (session.session.value as? SessionState.SignedIn)?.epoch
            links.releaseDocument(owner, epoch == current)
        }
    }
}

/** The phones' and tablets' fixed places: keys of [Shell]'s place state;
 *  an app's place is "app:<id>". */
private object Places {
    const val HOME = "home"
    const val FILES = "files"
    const val LIBRARY = "library"
    const val NOTES = "notes"
    /** Tasks: over the shell on phones (from Home), in the sidebar on tablets. */
    const val TASKS = "tasks"
    const val SETTINGS = "settings"
    /** Settings, Contacts and Calendar. */
    const val CONTACTS_CALENDAR = "contacts-calendar"
    /** The Copilot (copilot/), opened from the main places' bars. */
    const val COPILOT = "copilot"
}

/** Notes is native (notes/NotesPlace.kt): shown when the account has it. */
private const val NOTES_APP = "notes"

/** The Copilot is native (copilot/): its button shows when the account has it. */
private const val COPILOT_APP = "copilot"
/** Tasks is native (tasks/TasksScreen.kt): shown when the account has it. */
private const val TASKS_APP = "tasks"
/** The Library comes with Files: everyone with files has it, and Hearth
 *  lists no app of its own for it (library/LibraryPlace.kt, native). */
private const val FILES_APP = "files"

/**
 * What a phone is for (Maintainer, 2026-11-29: "App must not have everything.
 * Just things people need to be on mobile"; 2026-11-30: "No notes? It's
 * important."; 2026-12-01: Mail is the phone's own app over ActiveSync,
 * the Library a main place; 2026-12-03: Talk is Hearth Talk, an app of
 * its own): files, Notes and the reader's Library (with Files), each when
 * the account has the app. A Talk link goes to Hearth Talk (TalkHandoff).
 * Office documents, PDFs and books open from Files full screen; contacts,
 * calendars and tasks sync into the phone's own apps. The rest of Hearth
 * stays in the browser.
 *
 * The signed-in app (docs/design.md, "Navigation"). Phones: the place
 * shown, and at its foot the search field, the pill (Home, Files, Notes,
 * Library: native, each when the account has it) and the round New
 * button; Settings opens over it from the account's button. Tablets: a
 * sidebar with the same places and Settings.
 * A file opened in Office or the PDF app covers everything with its own
 * bar (web screens, their views kept for the session in [WebViews]); a
 * book opens in the native reader (reader/ReaderActivity.kt).
 */
@Composable
private fun Shell(s: SessionState.SignedIn, services: CoreServices, session: SessionModel, links: LinkModel) {
    val context = LocalContext.current
    val app = context.applicationContext
    val files: FilesModel = viewModel(key = "files-${services.origin}-${s.epoch}") {
        FilesModel(services.hearth, services.events, platform = com.danvics.hearth.files.AndroidFilesPlatform(app, services.hearth))
    }
    val transfers: com.danvics.hearth.files.TransfersModel = viewModel(key = "transfers-${services.origin}-${s.epoch}") {
        com.danvics.hearth.files.TransfersModel(services.hearth, services.events) { com.danvics.hearth.transfers.Work.transfers(app) }
    }
    val connect: ConnectModel = viewModel(key = "connect-${services.origin}-${s.epoch}") { ConnectModel(services.hearth) }
    val reporter: com.danvics.hearth.settings.ProblemReporter =
        viewModel(key = "report-${services.origin}-${s.epoch}") { com.danvics.hearth.settings.ProblemReporter(services.hearth) }
    val accounts: SystemAccountModel = viewModel(key = "accounts-${services.origin}-${s.epoch}") {
        SystemAccountModel(app as android.app.Application, services.hearth, s.account, services.origin)
    }
    // Hearth's notifications (the bell on Home's bar). The core keeps them
    // in step with Hearth while the app is in front: the list read at
    // once (so what was read or deleted elsewhere meanwhile shows at
    // every return), then live, and changes made here sent as made. The
    // shade follows for the whole process (HearthApplication).
    val bell: com.danvics.hearth.bell.BellModel = viewModel(key = "bell-${services.origin}-${s.epoch}") {
        com.danvics.hearth.bell.BellModel(services.hearth, services.bell.changed)
    }
    var bellShown by rememberSaveable(s.epoch) { mutableStateOf(false) }
    LifecycleResumeEffect(bell) {
        val run = services.bell.work.launch {
            try {
                services.hearth.bellRun()
            } catch (e: com.danvics.hearth.core.CoreException) {
                // Signed out or wiped: the session's own events end the shell.
            }
        }
        onPauseOrDispose {
            services.hearth.bellStop()
            run.cancel()
        }
    }
    // Home's one-time offer of Hearth's contacts and calendars on the device.
    var contactsCard by remember(s.epoch) { mutableStateOf(accounts.offerDue()) }
    val views = remember(s.epoch) { WebViews(context, services.origin) }
    DisposableEffect(views) { onDispose { views.forget() } }
    // The page kept for opening office documents (and PDFs and books):
    // readied for what Files shows, dropped when Android wants memory.
    val kept = remember(views) { KeptOffice(app, services.hearth, views) }
    DisposableEffect(kept) {
        files.officeShown = kept::prepare
        app.registerComponentCallbacks(kept.memory)
        onDispose {
            files.officeShown = {}
            app.unregisterComponentCallbacks(kept.memory)
        }
    }
    val snackbar = remember { SnackbarHostState() }
    val prefs = remember { app.getSharedPreferences("shell", Context.MODE_PRIVATE) }
    // The Files app's tip shows on one Home only: marked seen as it
    // shows, so the next start has a plain Home (it stays for this one
    // until closed).
    var filesAppCard by remember { mutableStateOf(!prefs.getBoolean(FILES_APP_SEEN, false)) }
    LaunchedEffect(Unit) { if (filesAppCard) prefs.edit().putBoolean(FILES_APP_SEEN, true).apply() }
    val noApp = stringResource(R.string.no_app)
    val cannotOpenBook = stringResource(R.string.cannot_open_book)
    val scope = rememberCoroutineScope()
    val openFilesApp: () -> Unit = { if (!SystemFiles.open(context)) scope.launch { snackbar.showSnackbar(noApp) } }
    // The sign-in's keyboard does not follow into the app (a quick tap can
    // send the step before the keyboard has finished opening). Hearth's
    // root appears in the system's Files app and pickers at once.
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(s.epoch) {
        keyboard?.hide()
        SystemFiles.announce(app)
    }
    // Push: this device's token goes to Hearth after the sign-in and
    // whenever Firebase hands out a new one (push/PushService), so
    // Hearth's notifications reach the phone with the app closed. A
    // build without push has no token.
    LaunchedEffect(s.epoch) {
        launch { com.danvics.hearth.platform.Push.token(app)?.let { com.danvics.hearth.push.Notifications.tokens.value = it } }
        com.danvics.hearth.push.Notifications.tokens.collect { t ->
            if (t != null) {
                try {
                    services.hearth.registerPush(t, null)
                } catch (e: com.danvics.hearth.core.CoreException) {
                    com.danvics.hearth.platform.Diagnostics.record(app, "push", "register", e)
                }
            }
        }
    }
    // Notifications (uploads going on, Hearth's own): asked for once, by
    // the system.
    com.danvics.hearth.platform.NotificationsAsk(LaunchOrigin.ASKS)

    val screen = LocalConfiguration.current.screenWidthDp.dp
    val wide = screen >= WIDE
    val rail = wide && screen < SIDEBAR_LABELS
    // The room the open place has beside the sidebar, and what fits in it.
    val room = if (wide) screen - (if (rail) com.danvics.hearth.ui.RailWidth else com.danvics.hearth.ui.SidebarWidth) else screen
    val panes = wide && room >= TWO_PANES
    val filesLayout = com.danvics.hearth.files.FilesLayout(ownNew = wide, placesColumn = panes, detailsPane = wide && room >= THREE_PANES)
    // The Library, native: its shelf's model for the session, when the
    // account has Files.
    val hasLibrary = s.account.apps.any { it.id == FILES_APP }
    val library: LibraryModel? = if (hasLibrary) viewModel(key = "library-${services.origin}-${s.epoch}") { LibraryModel(services.hearth) } else null
    // Notes, native: its lists' model for the session, when the account has Notes.
    val hasNotes = s.account.apps.any { it.id == NOTES_APP }
    val notes: NotesModel? = if (hasNotes) viewModel(key = "notes-${services.origin}-${s.epoch}") { NotesModel(services.hearth, services.notes) } else null
    // The Copilot, native, when the account has it on. The core answers
    // SignedOut in the one frame a sign-out or wipe still draws the shell:
    // then no Copilot (the next session's epoch asks again).
    val copilotCore = remember(services.origin, s.epoch) {
        try {
            services.hearth.copilot()
        } catch (e: com.danvics.hearth.core.CoreException) {
            null
        }
    }
    val copilot: CopilotModel? = if (copilotCore != null && s.account.apps.any { it.id == COPILOT_APP }) {
        viewModel(key = "copilot-${services.origin}-${s.epoch}") {
            CopilotModel(copilotCore, onTaken = { Timings.start(CopilotModel.DRAWN_SPAN) })
        }
    } else {
        null
    }
    // Attach's picker, open for the Copilot's field.
    var attachTo by remember { mutableStateOf<((com.danvics.hearth.core.FileEntry) -> Unit)?>(null) }
    // Tasks, native: its model for the session, when the account has Tasks.
    // The phone's bar stays Home, Files, Notes, Library (Maintainer,
    // 2026-12-03): Tasks opens from Home on phones and from the sidebar on
    // tablets, and from the launcher's New task.
    val hasTasks = s.account.apps.any { it.id == TASKS_APP }
    val tasks: TasksModel? = if (hasTasks) viewModel(key = "tasks-${services.origin}-${s.epoch}") { TasksModel(services.hearth, services.tasks) } else null
    // The core keeps Tasks in step with Hearth while the app is in front:
    // changes sent as made, others' brought in live.
    if (tasks != null) {
        LifecycleResumeEffect(tasks) {
            val run = services.tasks.work.launch {
                try {
                    services.hearth.tasksRun()
                } catch (e: com.danvics.hearth.core.CoreException) {
                    // Signed out or wiped: the session's own events end the shell.
                }
            }
            onPauseOrDispose {
                services.hearth.tasksStop()
                run.cancel()
            }
        }
    }
    // Grows when the New task shortcut asks for quick add.
    var quickTask by remember { mutableIntStateOf(0) }
    var place by rememberSaveable { mutableStateOf(Places.HOME) }
    // Phones: Settings, opened over the shell.
    var pushed by rememberSaveable { mutableStateOf<String?>(null) }
    // A file opened in Hearth's web (Office, PDF, a book) or a Hearth link
    // from outside: its web path and its title, shown over everything.
    var web by rememberSaveable { mutableStateOf<String?>(null) }
    var webName by rememberSaveable { mutableStateOf<String?>(null) }
    // The open went to the kept page (KeptOffice), not a page of its own.
    var webKept by rememberSaveable { mutableStateOf(false) }
    // A PDF open on the PDF screen, by path (kept when the activity is made again).
    var pdfPath by rememberSaveable { mutableStateOf<String?>(null) }
    // The PDF was opened to read (from the Library, or Read): its editing
    // tools wait behind Edit, at Hearth's reading place (PdfScreen).
    var pdfReading by rememberSaveable { mutableStateOf(false) }
    val pdfs: PdfHolder = viewModel(key = "pdf-${services.origin}-${s.epoch}") {
        PdfHolder(services.hearth, app.cacheDir) { Work.transfers(app) }
    }
    var newSheet by remember { mutableStateOf(false) }
    var newFolderIn by remember { mutableStateOf<String?>(null) }
    // New's document asked for: its kind and the folder it goes into.
    var newDocument by remember { mutableStateOf<Pair<com.danvics.hearth.core.OfficeKind, String>?>(null) }
    // New Typst document asked for: the folder it goes into.
    var newTypstIn by remember { mutableStateOf<String?>(null) }
    // An office document another app handed over, waiting for its folder.
    var handedOver by remember { mutableStateOf<LinkRoute.HandedOver?>(null) }
    // A scan made, waiting for its name and folder (the save dialog).
    var scanned by remember { mutableStateOf<Pair<com.danvics.hearth.files.Scan, String>?>(null) }
    // Tasks shown, its view read from the device as it opens (the list's
    // budget: the first rows drawn within 100 ms).
    val openTasks: () -> Unit = {
        if (tasks != null) {
            Timings.start(TasksModel.LIST_SPAN)
            tasks.reload()
            if (wide) place = Places.TASKS else pushed = Places.TASKS
        }
    }
    // New note: Notes shown with a new note open in the native editor.
    val newNote: (() -> Unit)? = notes?.let { n ->
        {
            pushed = null
            place = Places.NOTES
            n.newNote()
        }
    }
    // Quick capture's sheet (New's and Notes' Quick capture). Kept with
    // its words (CaptureSheet) while the activity is made anew (dark mode
    // coming on): closed then, it gave them back at its next opening.
    var capturing by rememberSaveable(s.epoch) { mutableStateOf(false) }
    val newActions = rememberNewActions(
        files,
        // In Files' own folder when it shows one (and may add there), else the top.
        into = { if (place == Places.FILES && files.place == Place.MyFiles && files.query == null && canCreate(files)) files.current else FilesModel.ROOT },
        onFolder = { newFolderIn = it },
        onScan = { scan, into -> scanned = scan to into },
        onScanFailed = { m -> if (m.isNotEmpty()) scope.launch { snackbar.showSnackbar(m) } },
        onNote = newNote,
        onCapture = notes?.let { { capturing = true } },
        onOffice = if (s.account.office.enabled) ({ kind, into -> newDocument = kind to into }) else null,
        onTypst = { newTypstIn = it },
    )
    // PDFs open through one seam (library/PdfOpening.kt), from Files,
    // the Library and /reader links alike: the native PDF screen.
    val pdf = remember { PdfOpening { _, path, _ -> pdfReading = false; pdfPath = path } }
    // A file of the Library (or one added to it, or a /reader link):
    // books in the native reader, PDFs through the seam; either way it is
    // on the shelf after (opening puts it there).
    // Read on a PDF (its file menu, the PDF screen's menu): into the
    // Library, as the web's Read does; only with the Library.
    val reading = library?.let { shelf ->
        com.danvics.hearth.library.Reading(
            held = { id -> shelf.items.any { it.fileId == id } },
            read = { e ->
                scope.launch {
                    runCatching { withContext(Dispatchers.IO) { services.hearth.readerOpen(e.id) } }
                    shelf.opened()
                }
                pdf.open(e.id, e.path, e.name)
                pdfReading = true
            },
            add = { e ->
                scope.launch {
                    runCatching { withContext(Dispatchers.IO) { services.hearth.readerOpen(e.id) } }
                    shelf.opened()
                }
            },
        )
    }
    val openBook: (Long, String, String, Boolean) -> Unit = { id, path, title, isPdf ->
        if (isPdf) {
            scope.launch {
                runCatching { withContext(Dispatchers.IO) { services.hearth.readerOpen(id) } }
                library?.opened()
                // A book's folder may never have been opened in Files: read
                // from Hearth, so the PDF opens on the native screen.
                if (runCatching { services.hearth.fileEntry(path) }.getOrNull() == null) {
                    runCatching { withContext(Dispatchers.IO) { services.hearth.refreshFolder(path.substringBeforeLast('/').ifEmpty { "/" }) } }
                }
                if (runCatching { services.hearth.fileEntry(path) }.getOrNull() == null) {
                    snackbar.showSnackbar(cannotOpenBook)
                    return@launch
                }
                // To read, as the web's Library opens it.
                pdf.open(id, path, title)
                pdfReading = true
            }
        } else {
            ReaderActivity.open(context, id, title)
        }
    }
    // Hearth's web screen at a path, in the app's web view.
    val openWeb: suspend (String, String?) -> Unit = { next, name ->
        webKept = kept.open(next)
        web = next
        webName = name
    }
    CollectOpenings(
        files, snackbar, pdf,
        onBook = { e -> openBook(e.id, e.path, e.name.substringBeforeLast('.'), false) },
        onWeb = { next, name -> openWeb(next, name) },
    )
    // The launcher's shortcuts to the recent files follow Recent: once the
    // first screen has settled, and whenever the list is read again from
    // Hearth. Off the main thread, and never part of the start.
    LaunchedEffect(files) {
        delay(SHORTCUTS_AFTER_MS)
        files.recentRead.collect { withContext(Dispatchers.IO) { RecentShortcuts.publish(app, services.hearth, services.origin) } }
    }
    val fileNotFound = stringResource(R.string.file_not_found)

    // A link, opened now or before signing in, is followed here.
    val link by links.route.collectAsState()
    var noTalk: String? by remember { mutableStateOf(null) }
    LaunchedEffect(link) {
        // A link leaves an open in the kept page: it goes back to waiting.
        if (link is LinkRoute.Files || link is LinkRoute.Item || link is LinkRoute.Web) {
            if (webKept) kept.close()
            webKept = false
        }
        when (val l = link) {
            is LinkRoute.Files -> {
                pushed = null
                web = null
                place = Places.FILES
                files.openPath(l.path)
                links.done(l)
            }
            is LinkRoute.Item -> {
                pushed = null
                web = null
                place = Places.FILES
                files.openId(l.id, fileNotFound)
                links.done(l)
            }
            is LinkRoute.NewNote -> {
                // The launcher's shortcuts and Notes' pinned ones (AppShortcuts).
                if (notes != null) {
                    pushed = null
                    web = null
                    place = Places.NOTES
                    notes.newNote(quick = l.quick)
                }
                links.done(l)
            }
            is LinkRoute.NewTask -> {
                // The launcher's New task: the Inbox, ready to type in.
                if (tasks != null) {
                    web = null
                    tasks.nav.inbox?.let { tasks.show(TaskViewArg.List(it.id)) }
                    openTasks()
                    quickTask++
                }
                links.done(l)
            }
            is LinkRoute.Web -> {
                pushed = null
                // A link to a place the app keeps opens that place; any
                // other page of Hearth opens over everything.
                val pdfId = PDF_LINK.matchEntire(l.next.substringBefore('?'))?.groupValues?.get(1)?.toLongOrNull()
                val pdfEntry = pdfId?.let { runCatching { services.hearth.fileEntryById(it) }.getOrNull() }
                if (notes != null && l.next.substringBefore('?') == NOTES_PATH) {
                    place = Places.NOTES
                } else if (pdfEntry != null) {
                    // A PDF this device knows opens on the PDF screen.
                    pdfPath = pdfEntry.path
                } else if (tasks != null && l.next.substringBefore('?') == TASKS_PATH) {
                    openTasks()
                } else {
                    web = l.next
                    webName = null
                }
                links.done(l)
            }
            is LinkRoute.HandedOver -> {
                pushed = null
                handedOver = l
                links.done(l)
            }
            is LinkRoute.Library -> {
                pushed = null
                web = null
                if (library != null) place = Places.LIBRARY
                links.done(l)
            }
            is LinkRoute.Book -> {
                pushed = null
                web = null
                if (library != null) {
                    place = Places.LIBRARY
                    // Its kind from the shelf, else from Hearth's reader.
                    val id = l.fileId
                    scope.launch {
                        val known = library.items.firstOrNull { it.fileId == id }
                        val (path, title, kind) = if (known != null) {
                            Triple(known.path, known.title, known.kind)
                        } else {
                            val b = try {
                                withContext(Dispatchers.IO) { services.hearth.readerOpen(id) }
                            } catch (e: com.danvics.hearth.core.CoreException) {
                                snackbar.showSnackbar(cannotOpenBook)
                                return@launch
                            }
                            library.opened()
                            Triple(b.path, b.title, b.kind)
                        }
                        when (val o = BookOpening.of(kind, id)) {
                            BookOpening.Reader -> openBook(id, path, title, false)
                            BookOpening.Pdf -> openBook(id, path, title, true)
                            is BookOpening.Web -> openWeb(o.path, title)
                        }
                    }
                }
                links.done(l)
            }
            is LinkRoute.Talk -> {
                if (!TalkHandoff.open(app, services.origin, l.next)) noTalk = l.next
                links.done(l)
            }
            // The other quick actions (the launcher's shortcuts: AppShortcuts).
            is LinkRoute.Search -> {
                pushed = null
                web = null
                place = Places.FILES
                files.search("")
                links.done(l)
            }
            is LinkRoute.Scan -> {
                pushed = null
                web = null
                newActions.scan()
                links.done(l)
            }
            is LinkRoute.Upload -> {
                pushed = null
                web = null
                if (l.photos) newActions.media() else newActions.files()
                links.done(l)
            }
            is LinkRoute.OpenFile -> {
                pushed = null
                web = null
                Timings.start(Timings.OPEN_FILE)
                files.openFileAt(l.path, fileNotFound)
                links.done(l)
            }
            else -> Unit
        }
    }
    noTalk?.let { next -> NoTalkSheet(onOpen = { OutsideLinks.open(app, services.origin.trimEnd('/') + next) }, onDismiss = { noTalk = null }) }
    // The kept page loads ahead, once the first screen is up, so the first
    // Office document or PDF shows a page, not a loading one. Office and
    // the PDF app open from Files, so it comes with Files (Hearth lists
    // neither as an app).
    LaunchedEffect(views) {
        delay(PREWARM_AFTER_MS)
        if (s.account.apps.any { it.id == FILES_APP }) runCatching { kept.warm() }
    }

    pdfPath?.let { path ->
        val entry = remember(path) { runCatching { services.hearth.fileEntry(path) }.getOrNull() }
        if (entry == null) {
            pdfPath = null
        } else {
            HoldDocumentLinks(links, session)
            CompositionLocalProvider(com.danvics.hearth.library.LocalReading provides reading) {
            PdfScreen(pdfs.open(entry).also { it.reading = pdfReading }, services.hearth, links.leaveAsk(), onClose = { pdfs.closed(); pdfPath = null }, onWeb = { next ->
                // A form with scripts: saved and closed here, filled on Hearth's page.
                pdfs.closed()
                pdfPath = null
                webKept = false
                web = next
                webName = entry.name
            })
            }
            return
        }
    }

    web?.let { next ->
        val keptPage = webKept && views.has(KeptOffice.KEY)
        val key = if (keptPage) KeptOffice.KEY else "open:$next"
        if (mayHostOffice(next) || mayHostOffice(views.place(key).path)) {
            HoldDocumentLinks(links, session)
        }
        if (keptPage) {
            val close = { kept.close(); web = null; webName = null; webKept = false }
            WebScreen(services.hearth, views, KeptOffice.KEY, KeptOffice.IDLE, webName ?: webTitle(s.account, next), onBack = close, ask = links.leaveAsk(), pageHistory = false, followsPage = true)
            return
        }
        // A second link can replace a non-editor page without Back.
        // Reopening the link must fetch the current authorised document.
        DisposableEffect(views, key) { onDispose { views.drop(key) } }
        val close = { web = null; webName = null }
        WebScreen(services.hearth, views, key, next, webName ?: webTitle(s.account, next), onBack = close, ask = links.leaveAsk(), followsPage = true)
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
    // A Hearth link from the Copilot (a source, Show in Files): the app's
    // own place when it has one, else the browser.
    val router = remember(services.origin) { LinkRouter(services.origin) }
    val openLink: (String) -> Unit = { link ->
        val url = if (link.startsWith("/")) services.origin + link else link
        val route = router.route(url, fromApp = true)
        if (route != null) {
            links.offer(route)
        } else if (link.startsWith("/")) {
            com.danvics.hearth.links.OutsideLinks.open(context, url)
        } else {
            runCatching { context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))) }
        }
    }
    if (bellShown) {
        com.danvics.hearth.bell.BellSheet(bell, onOpen = { link -> bellShown = false; if (link.isNotEmpty()) openLink(link) }, onDismiss = { bellShown = false })
    }
    // The main places' bars lead with the Copilot (plan section 0).
    val copilotButton: (@Composable () -> Unit)? = if (copilot != null) {
        {
            CopilotButton {
                Timings.start(CopilotModel.LIST_SPAN)
                copilot.reload()
                open(Places.COPILOT)
            }
        }
    } else {
        null
    }
    val openEntry: (FileEntry) -> Unit = { e ->
        if (e.isDir) {
            place = Places.FILES
            files.showFolder(e.path)
        } else {
            Timings.start(Timings.OPEN_FILE)
            files.openFile(e)
        }
    }

    @Composable
    fun PlaceBody(key: String, onBack: (() -> Unit)?) {
        when (key) {
            Places.HOME -> HomeScreen(
                files,
                filesAppTip = filesAppCard,
                onFilesApp = openFilesApp,
                onDismissFilesApp = { filesAppCard = false },
                onOpen = openEntry,
                onSeeAll = { place = Places.FILES; files.show(Place.Recent) },
                onSeeFavourites = { place = Places.FILES; files.show(Place.Favourites) },
                onSearch = { place = Places.FILES; files.search("") },
                account = {
                    androidx.compose.foundation.layout.Row(verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                        com.danvics.hearth.bell.BellButton(bell) { bellShown = true }
                        accountButton()
                    }
                },
                tasks = tasks?.let { t -> { TasksEntry(t, openTasks) } },
                offer = if (contactsCard) ({
                    ContactsCalendarCard(accounts, onDone = { contactsCard = false }, onDenied = { open(Places.CONTACTS_CALENDAR) })
                }) else null,
            )
            Places.FILES -> FilesScreen(files, transfers, filesLayout, snackbar, newActions, accountButton,
                // Approval readers can have libraries with no Files mount.
                openSpaces = if (s.account.apps.any { it.id == "spaces" }) {
                    { links.offer(LinkRoute.Web("/spaces")) }
                } else null,
            )
            Places.SETTINGS -> SettingsScreen(
                s.account, connect.takeIf { wide },
                onSignOut = { scope.launch { accounts.leave(); session.signOut() } },
                onFilesApp = openFilesApp, onBack = onBack,
                report = { com.danvics.hearth.settings.ReportRow(reporter, (app as HearthApplication).deviceName()) },
                offline = { com.danvics.hearth.settings.OfflineSection(services.hearth) { com.danvics.hearth.transfers.Work.follow(app) } },
                copilot = if (copilot != null) ({ CopilotSettings(copilot) { m -> scope.launch { snackbar.showSnackbar(m) } } }) else null,
                reader = if (library != null) ({ com.danvics.hearth.aloud.ReaderSettings(services.hearth) }) else null,
            ) { ContactsCalendarRow(accounts) { open(Places.CONTACTS_CALENDAR) } }
            Places.NOTES -> if (notes != null) {
                NotesPlace(
                    notes, services.notes, wide = panes, ownNew = wide,
                    // Room for the phones' bar and New button.
                    bottom = if (wide) 0.dp else 88.dp,
                    account = if (wide) null else accountButton,
                    onProblem = { m -> scope.launch { snackbar.showSnackbar(m) } },
                    onCapture = { capturing = true },
                )
            } else {
                // The account lost Notes while it was open.
                LaunchedEffect(key) { place = Places.HOME; pushed = null }
            }
            Places.COPILOT -> if (copilot != null) {
                CopilotPlace(copilot, panes, onBack = onBack, onLink = openLink, pickFile = { attachTo = it })
            } else {
                // The account lost the Copilot while it was open.
                LaunchedEffect(key) { place = Places.HOME; pushed = null }
            }
            Places.TASKS -> if (tasks != null) {
                val appPasswords = stringResource(R.string.app_passwords)
                val access = com.danvics.hearth.tasks.TasksAccess(services.origin, s.account.username) {
                    scope.launch { openWeb("/settings/app-passwords", appPasswords) }
                }
                TasksPlace(tasks, access, panes, quickTask, onBack = onBack, onProblem = { m -> scope.launch { snackbar.showSnackbar(m) } })
            } else {
                // The account lost Tasks while it was open.
                LaunchedEffect(key) { place = Places.HOME; pushed = null }
            }
            Places.LIBRARY -> if (library != null) {
                LibraryPlace(
                    library, wide,
                    bottom = if (wide) 0.dp else 88.dp,
                    account = if (wide) null else accountButton,
                    onOpen = { b ->
                        when (val o = BookOpening.of(b)) {
                            BookOpening.Reader -> openBook(b.fileId, b.path, b.title, false)
                            BookOpening.Pdf -> openBook(b.fileId, b.path, b.title, true)
                            is BookOpening.Web -> scope.launch { openWeb(o.path, b.title) }
                        }
                    },
                    onShowInFiles = { b -> place = Places.FILES; files.showFolder(b.path) },
                    onProblem = { m -> scope.launch { snackbar.showSnackbar(m) } },
                )
            } else {
                // The account lost Files while it was open.
                LaunchedEffect(key) { place = Places.HOME; pushed = null }
            }
            Places.CONTACTS_CALENDAR -> ContactsCalendarScreen(
                accounts,
                // Back is Settings, where it lives (also when Home's offer opened it).
                onBack = { open(Places.SETTINGS) },
            )
            else -> {
                // A place the app no longer has (an older app's saved one).
                LaunchedEffect(key) { place = Places.HOME; pushed = null }
            }
        }
    }

    // A place's screen, its bar led by the Copilot's button on the main
    // places (below PlaceBody: a local function is seen only after it).
    @Composable
    fun Content(key: String, onBack: (() -> Unit)?) {
        val main = key == Places.HOME || key == Places.FILES || key == Places.NOTES || key == Places.LIBRARY
        CompositionLocalProvider(
            LocalLeadButton provides if (main) copilotButton else null,
            com.danvics.hearth.library.LocalReading provides reading,
        ) { PlaceBody(key, onBack) }
    }

    // Phones' pill holds five: Home, Files and the web places.
    val items = listOf(
        NavItem(Places.HOME, stringResource(R.string.home), R.drawable.ic_app_home, R.drawable.ic_app_home_on, "nav:home"),
        NavItem(Places.FILES, stringResource(R.string.files), R.drawable.ic_app_files, R.drawable.ic_app_files_on, "nav:files"),
    ) + listOfNotNull(
        notes?.let { NavItem(Places.NOTES, stringResource(R.string.notes), R.drawable.ic_app_notes, R.drawable.ic_app_notes_on, "nav:notes") },
        library?.let { NavItem(Places.LIBRARY, stringResource(R.string.library), R.drawable.ic_app_library, R.drawable.ic_app_library_on, "nav:library") },
    )
    val select: (NavItem) -> Unit = {
        Timings.start(Timings.tab(it.key))
        // Notes' list is read from the device as the tap is made (its
        // budget: the first rows drawn within 100 ms).
        if (it.key == Places.NOTES && notes != null) {
            Timings.start(NotesModel.LIST_SPAN)
            notes.reload()
        }
        if (it.key == Places.TASKS && tasks != null) {
            Timings.start(TasksModel.LIST_SPAN)
            tasks.reload()
        }
        // The shelf too (its budget: the first rows drawn within 100 ms).
        if (it.key == Places.LIBRARY && library != null) {
            Timings.start(LibraryModel.SHELF_SPAN)
            library.reload()
        }
        place = it.key
    }

    // A Surface, not a plain box: it gives everything inside the theme's
    // text colour (onBackground), light and dark.
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { Box(Modifier.fillMaxSize()) {
        if (wide) {
            Row(Modifier.fillMaxSize()) {
                Sidebar(
                    title = s.account.instanceName,
                    // Tablets have room: Tasks is a place of the sidebar.
                    main = items + listOfNotNull(
                        tasks?.let { NavItem(Places.TASKS, stringResource(R.string.tasks), R.drawable.ic_app_tasks, R.drawable.ic_app_tasks_on, "nav:tasks") },
                    ),
                    footer = listOf(NavItem(Places.SETTINGS, stringResource(R.string.settings), R.drawable.ic_settings, R.drawable.ic_settings, "nav:settings")),
                    selected = place,
                    rail = rail,
                    onSelect = select,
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
                val plus: (() -> Unit)? = when (place) {
                    Places.HOME -> ({ newSheet = true })
                    // Not in a folder one may only view, as on tablets.
                    Places.FILES -> if (files.place == Place.MyFiles && files.query == null && !canCreate(files)) null else ({ newSheet = true })
                    Places.NOTES -> newNote
                    else -> null
                }
                // New hides while the content scrolls on (towards its end) and
                // comes back as it scrolls back or when the scrolling stops
                // (the lists leave room under it at their end): it never sits
                // over a row or a heading while that is being scrolled to
                // (Gmail's and Drive's way).
                // An open note covers the screen, as Apple Notes' editor
                // does: no bar and no New button over it; New shows again
                // when the note closes.
                val noteOpen = place == Places.NOTES && notes?.open != null
                var newShown by remember(place, noteOpen) { mutableStateOf(true) }
                val hideOnScroll = remember(place) {
                    object : NestedScrollConnection {
                        override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
                            if (consumed.y < -1f) newShown = false
                            // Back up, at the end, or pulled at the top.
                            if (consumed.y > 1f || available.y < -1f || available.y > 1f) newShown = true
                            return Offset.Zero
                        }

                        // ...and when the scrolling stops, wherever the
                        // list rests: a list that came to rest exactly at
                        // its end (nothing left to pull against) kept New
                        // hidden, and a folder then had no way to make
                        // anything until it was scrolled back.
                        override suspend fun onPostFling(consumed: androidx.compose.ui.unit.Velocity, available: androidx.compose.ui.unit.Velocity): androidx.compose.ui.unit.Velocity {
                            newShown = true
                            return androidx.compose.ui.unit.Velocity.Zero
                        }
                    }
                }
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.weight(1f).nestedScroll(hideOnScroll).drawWithContent { drawContent(); Timings.end(Timings.tab(place)) }) {
                        Content(place, onBack = null)
                        if (plus != null && !noteOpen) PhoneNew(plus, newShown, Modifier.align(Alignment.BottomEnd))
                    }
                    if (!noteOpen) PhoneFoot(items = items, selected = place, onSelect = select)
                }
            }
        }
        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (wide) 16.dp else 88.dp))
    } }

    if (newSheet) NewSheet(newActions, onDismiss = { newSheet = false })
    if (capturing && notes != null) {
        com.danvics.hearth.notes.CaptureSheet(
            com.danvics.hearth.notes.CaptureDraft(), voice = true,
            onSave = { notes.capture(it); capturing = false },
            onDismiss = { capturing = false },
        )
    }
    attachTo?.let { pick ->
        AttachPicker(services.hearth, onPick = { f -> pick(f); attachTo = null }, onDismiss = { attachTo = null })
    }
    scanned?.let { (scan, into) ->
        com.danvics.hearth.files.ScanSaveDialog(files, scan, into, onDone = { scanned = null })
    }
    newDocument?.let { (kind, into) ->
        com.danvics.hearth.files.NewDocumentDialog(services.hearth, kind, into, s.account.office.format,
            onMade = { newDocument = null; files.openMade(it) }, onDismiss = { newDocument = null })
    }
    newTypstIn?.let { into ->
        com.danvics.hearth.files.NewTypstDialog(services.hearth, into,
            onMade = { newTypstIn = null; files.openMade(it) }, onDismiss = { newTypstIn = null })
    }
    handedOver?.let { h ->
        com.danvics.hearth.files.OfficeImportDialog(services.hearth, android.net.Uri.parse(h.uri),
            onMade = { handedOver = null; files.openMade(it) }, onDismiss = { handedOver = null })
    }
    newFolderIn?.let { into ->
        NameDialog(R.string.new_folder, R.string.create, "", onDone = { files.newFolder(it, into); newFolderIn = null }, onDismiss = { newFolderIn = null })
    }
}

/** The phones' foot: Material's bottom navigation bar with the main
 *  places. Hidden while the keyboard is up. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PhoneFoot(items: List<NavItem>, selected: String, onSelect: (NavItem) -> Unit) {
    if (WindowInsets.isImeVisible) return
    BottomBar(items, selected, onSelect)
}

/** The New button over the content's bottom end (where something can be
 *  made): slides away while [shown] is false (the content scrolling on),
 *  and is hidden with the keyboard as the bar is. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun PhoneNew(onClick: () -> Unit, shown: Boolean, modifier: Modifier) {
    if (WindowInsets.isImeVisible) return
    androidx.compose.animation.AnimatedVisibility(
        visible = shown,
        modifier = modifier,
        enter = androidx.compose.animation.scaleIn() + androidx.compose.animation.fadeIn(),
        exit = androidx.compose.animation.scaleOut() + androidx.compose.animation.fadeOut(),
    ) {
        NewButton(stringResource(R.string.new_), "plus", onClick, Modifier.padding(16.dp))
    }
}

/** Home's card about the Files app was dismissed (SharedPreferences "shell"). */
private const val FILES_APP_SEEN = "files-app-seen"

/** Notes' web path: a Hearth link to it opens the native place. */
private const val NOTES_PATH = "/notes"

/** How long after the shell's first screen the recent files' shortcuts
 *  are first published. */
private const val SHORTCUTS_AFTER_MS = 3000L
/** Hearth's web address of a file's PDF screen, `/pdf/<id>`. */
private val PDF_LINK = Regex("/pdf/(\\d+)")
/** Tasks' web path: a Hearth link to it opens the native place. */
private const val TASKS_PATH = "/tasks"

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
