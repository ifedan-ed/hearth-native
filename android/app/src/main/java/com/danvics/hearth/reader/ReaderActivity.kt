package com.danvics.hearth.reader

import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.LinearLayout
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.graphics.ColorUtils
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.fragment.app.FragmentActivity
import androidx.fragment.app.FragmentContainerView
import androidx.fragment.app.commitNow
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.initializer
import androidx.lifecycle.viewmodel.viewModelFactory
import com.danvics.hearth.R
import com.danvics.hearth.aloud.Aloud
import com.danvics.hearth.aloud.AloudState
import com.danvics.hearth.app.HearthApplication
import com.danvics.hearth.app.Timings
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.library.LibraryModel
import com.danvics.hearth.ui.EmptyState
import com.danvics.hearth.ui.HearthTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.readium.r2.navigator.Decoration
import org.readium.r2.navigator.epub.EpubNavigatorFactory
import org.readium.r2.navigator.epub.EpubNavigatorFragment
import org.readium.r2.navigator.util.DirectionalNavigationAdapter
import org.readium.r2.shared.ExperimentalReadiumApi
import org.readium.r2.shared.publication.Locator

/**
 * The reader, native: an EPUB drawn by Readium's navigator at the place
 * Hearth keeps (so the web and the other apps continue each other), with
 * Hearth's bar over it (back, the title, Contents, Aa, Read aloud), the
 * highlights drawn as Readium decorations, and read aloud's controls and
 * highlight while it reads. A tap at a side turns the page; in the middle
 * it shows or hides the bar. Readium's navigator is a fragment: hence a
 * FragmentActivity of its own, apart from the app's one Compose activity.
 */
@OptIn(ExperimentalReadiumApi::class)
class ReaderActivity : FragmentActivity() {
    private lateinit var core: HearthInterface
    private val fileId by lazy { intent.getLongExtra(FILE_ID, 0L) }
    private val model: ReaderModel by viewModels {
        viewModelFactory { initializer { ReaderModel(application, core, fileId) } }
    }

    private var sheet by mutableStateOf(Sheet.None)
    private var look by mutableStateOf(ReaderLook(ReaderLook.AUTO))
    private val snackbar = SnackbarHostState()

    /** The chapter Contents asked for, until it shows (the jump's span). */
    private var jumpingTo: Locator? = null

    private enum class Sheet { None, Contents, Look }

    private val navigator: EpubNavigatorFragment?
        get() = supportFragmentManager.findFragmentByTag(NAVIGATOR) as? EpubNavigatorFragment

    override fun onCreate(savedInstanceState: Bundle?) {
        val services = (application as HearthApplication).current()
        if (services == null || fileId <= 0) {
            super.onCreate(null)
            finish()
            return
        }
        core = services.hearth
        // The navigator's factory before the fragment manager restores it
        // (a turned screen: the model, and the book, outlive the activity).
        // A process started again has no book yet: nothing is restored, the
        // book opens afresh at its saved place.
        val factory = model.factory
        if (factory != null) supportFragmentManager.fragmentFactory = factory
        enableEdgeToEdge()
        super.onCreate(if (factory != null) savedInstanceState else null)
        look = ReaderLook.of(this)

        // A column: the reader's bar, the pages, the reader's foot. The
        // pages end where the bars begin, so no line of the book is ever
        // under them (the bars keep clear of the system's own; the pages
        // of the cutout at the sides). The loading wheel and the messages
        // float over the pages.
        val primary = runCatching { core.account()?.primary }.getOrNull().orEmpty()
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        column.addView(
            ComposeView(this).apply { setContent { HearthTheme(primary) { Top() } } },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT),
        )
        val pages = FragmentContainerView(this).apply { id = R.id.reader_pages }
        column.addView(pages, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))
        ViewCompat.setOnApplyWindowInsetsListener(pages) { v, insets ->
            val sides = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            v.setPadding(sides.left, 0, sides.right, 0)
            insets
        }
        column.addView(
            ComposeView(this).apply { setContent { HearthTheme(primary) { Foot() } } },
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT),
        )
        val root = FrameLayout(this)
        root.addView(column, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        root.addView(
            ComposeView(this).apply { setContent { HearthTheme(primary) { Middle() } } },
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER),
        )
        root.addView(
            ComposeView(this).apply { setContent { HearthTheme(primary) { Messages() } } },
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM),
        )
        setContentView(root)
        paintBackground()
        Timings.step(LibraryModel.OPEN_SPAN, "activity-made")
        Loaded.shown = this
        // A jump left unfinished by an earlier reader ends nowhere.
        Timings.drop(LibraryModel.JUMP_SPAN)

        lifecycleScope.launch {
            // The book ready: the navigator, once (a turned screen has it).
            androidx.compose.runtime.snapshotFlow { model.ready }.collect { ready ->
                if (ready && navigator == null) show()
                if (ready) follow()
            }
        }
    }

    /** The navigator made and added for the book the model opened. */
    private fun show() {
        val pub = model.publication ?: return
        val factory = EpubNavigatorFactory(pub).createFragmentFactory(
            initialLocator = model.initial,
            initialPreferences = look.preferences(dark()),
            paginationListener = Loaded,
            // The pages keep clear of the bars by the layout: Readium adds
            // no inset padding of its own (it put the cutout's height again
            // above the text).
            configuration = EpubNavigatorFragment.Configuration(shouldApplyInsetsPadding = false),
        )
        model.factory = factory
        supportFragmentManager.fragmentFactory = factory
        supportFragmentManager.commitNow {
            add(R.id.reader_pages, EpubNavigatorFragment::class.java, Bundle(), NAVIGATOR)
        }
        Timings.step(LibraryModel.OPEN_SPAN, "navigator-added")
    }

    /** Everything that follows the navigator: its place, taps, the
     *  highlights, read aloud. Once per activity. */
    private var following = false

    private fun follow() {
        if (following) return
        val nav = navigator ?: return
        following = true
        // Sides turn the page.
        nav.addInputListener(DirectionalNavigationAdapter(nav, animatedTransition = true))
        // Readium's places: first the locator it was given (its state's
        // starting value), then, once the page is drawn, where it really
        // went (100 ms later: its debounce). Both are the opening, not a
        // move of the person's: nothing is saved for them.
        var settled = false
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                nav.currentLocator.collect { loc ->
                    val initial = !settled
                    if (pageShown && !settled) {
                        settled = true
                        Timings.end(LibraryModel.PLACED_SPAN)
                    }
                    model.located(loc, initial = initial) { nav.firstVisibleElementLocator()?.text?.highlight }
                    jumpingTo?.let { if (it.href == loc.href) { Timings.end(LibraryModel.JUMP_SPAN); jumpingTo = null } }
                }
            }
        }
        lifecycleScope.launch { model.jump.collect { nav.go(it, animated = false) } }
        lifecycleScope.launch {
            drawMarks(nav)
            model.marksChanged.collect { drawMarks(nav) }
        }
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                Aloud.state.collectLatest { s -> drawAloud(nav, s) }
            }
        }
    }

    /** Hearth's highlights as Readium's decorations. */
    private suspend fun drawMarks(nav: EpubNavigatorFragment) {
        val pub = model.publication ?: return
        val b = model.book ?: return
        val marks = withContext(Dispatchers.IO) { model.marks() }
        val decorations = marks.mapNotNull { (m, q) ->
            val page = BookPlaces.pageOf(b, m.chapter) ?: return@mapNotNull null
            val link = pub.readingOrder.getOrNull(page) ?: return@mapNotNull null
            val at = pub.locatorFromLink(link) ?: return@mapNotNull null
            val tint = MARK_COLOURS[m.color] ?: MARK_COLOURS.getValue("yellow")
            Decoration(
                id = "mark-${m.id}",
                locator = at.copy(text = Locator.Text(before = q.before, highlight = q.highlight, after = q.after)),
                style = if (m.style == "underline") Decoration.Style.Underline(tint) else Decoration.Style.Highlight(tint),
            )
        }
        nav.applyDecorations(decorations, "marks")
    }

    /**
     * Read aloud's piece highlighted, the page following it (to the next
     * page, the next chapter) as it reads on; nothing once it stops.
     */
    private suspend fun drawAloud(nav: EpubNavigatorFragment, s: AloudState?) {
        val pub = model.publication ?: return
        val p = s?.piece?.takeIf { s.fileId == fileId && !s.ended }
        if (p == null) {
            nav.applyDecorations(emptyList(), "aloud")
            return
        }
        val link = pub.readingOrder.getOrNull(p.readingIndex?.toInt() ?: return) ?: return
        val at = pub.locatorFromLink(link) ?: return
        val loc = at.copy(text = Locator.Text(before = p.quote.before, highlight = p.quote.highlight, after = p.quote.after))
        nav.applyDecorations(listOf(Decoration("aloud", loc, Decoration.Style.Highlight(ALOUD_TINT, isActive = true))), "aloud")
        // On the page shown already, going there leaves it as it is.
        nav.go(loc, animated = false)
    }

    /** The first block of text on screen (the flows' check that the book
     *  opened at its place). */
    suspend fun firstWordsOnScreen(): String? = withContext(Dispatchers.Main) {
        // Readium asks its web view, which answers only on the main thread.
        navigator?.firstVisibleElementLocator()?.text?.highlight?.trim()
    }

    /** Where the book opened (the page's file) and how many times
     *  Hearth's answer moved it after: the flows' check that a reopen
     *  draws at once at the place this device last sent. */
    fun openedAt(): Pair<String?, Int> = model.initial?.let { it.href.toString() } to model.movesToHearth

    /** Hearth's answer to the open was taken: [openedAt]'s count is final. */
    fun answered(): Boolean = model.answered

    /** Read aloud from the first words on screen. */
    private fun startAloud() {
        val nav = navigator ?: return
        val b = model.book ?: return
        lifecycleScope.launch {
            val loc = nav.firstVisibleElementLocator() ?: nav.currentLocator.value
            val ch = model.pageOf(loc)?.let { BookPlaces.chapterAt(b, it) } ?: return@launch
            model.chapterText(ch)
            // The core finds the words in the chapter's text (or, none
            // found, goes by how far into the chapter the page is).
            val words = loc.text.highlight?.trim().orEmpty()
            val offset = withContext(Dispatchers.IO) {
                try {
                    core.readerLocate(fileId, ch, loc.text.before.orEmpty(), words, loc.locations.progression ?: 0.0)
                } catch (e: CoreException) {
                    null
                }
            }
            Aloud.start(this@ReaderActivity, core, b, ch, offset ?: 0u) { e ->
                lifecycleScope.launch { snackbar.showSnackbar(getString(if (e is CoreException.Offline) R.string.needs_hearth else R.string.cannot_open_book)) }
            }
        }
    }

    @androidx.compose.runtime.Composable
    private fun Top() {
        val b = model.book
        ReaderBar(
            title = b?.title ?: intent.getStringExtra(TITLE).orEmpty(),
            onBack = { finish() },
            onContents = { sheet = Sheet.Contents },
            onLook = { sheet = Sheet.Look },
            onAloud = ::startAloud,
        )
        when (sheet) {
            Sheet.Contents -> if (b != null) {
                ContentsSheet(b.toc, model.chapter, onPick = { e ->
                    sheet = Sheet.None
                    model.locatorOfChapter(e.chapter, e.fragment)?.let { loc ->
                        Timings.start(LibraryModel.JUMP_SPAN)
                        jumpingTo = loc
                        model.chose(e.chapter, loc)
                        navigator?.go(loc, animated = false)
                        Timings.step(LibraryModel.JUMP_SPAN, "go-returned")
                        window.decorView.post { Timings.step(LibraryModel.JUMP_SPAN, "next-frame") }
                    }
                }, onDismiss = { sheet = Sheet.None })
            }
            Sheet.Look -> LookSheet(look, onLook = { l ->
                look = l
                l.save(this)
                navigator?.submitPreferences(l.preferences(dark()))
                paintBackground()
            }, onDismiss = { sheet = Sheet.None })
            Sheet.None -> Unit
        }
    }

    @androidx.compose.runtime.Composable
    private fun Foot() {
        val aloud by Aloud.state.collectAsState()
        val b = model.book
        val mine = aloud?.takeIf { it.fileId == fileId }
        Box {
            ReaderFoot(
                shown = model.ready,
                chapter = model.chapter?.let { c -> b?.toc?.lastOrNull { it.chapter <= c }?.title ?: b?.chapters?.getOrNull(c.toInt())?.title }.orEmpty(),
                percent = model.percent.toInt().coerceIn(0, 100),
                aloud = mine,
                onPrevious = { Aloud.current?.previous() },
                onToggle = { Aloud.current?.toggle() },
                onNext = { Aloud.current?.next() },
                onStop = { Aloud.stop() },
            )
        }
    }

    /** The reader's messages, over the pages above the foot. */
    @androidx.compose.runtime.Composable
    private fun Messages() {
        SnackbarHost(snackbar, Modifier.navigationBarsPadding().padding(bottom = 72.dp))
    }

    /** Opening (a spinner), or the book could not be opened. */
    @androidx.compose.runtime.Composable
    private fun Middle() {
        when {
            model.failed -> Surface(color = MaterialTheme.colorScheme.background) {
                EmptyState(R.drawable.ic_app_library, stringResource(R.string.cannot_open_book), modifier = Modifier.testTag("reader-failed"))
            }
            !model.ready -> CircularProgressIndicator(Modifier.testTag("reader-opening"))
            else -> Unit
        }
    }

    /** The window's ground in the page's colour, so the bars' strips and
     *  the margins match the page. */
    private fun paintBackground() {
        val theme = look.preferences(dark()).theme ?: return
        window.decorView.setBackgroundColor(theme.backgroundColor)
        val lightPage = ColorUtils.calculateLuminance(theme.backgroundColor) > 0.5
        androidx.core.view.WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = lightPage
            isAppearanceLightNavigationBars = lightPage
        }
    }

    private fun dark() = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES

    override fun onPause() {
        super.onPause()
        if (::core.isInitialized) model.flush()
    }

    override fun onDestroy() {
        // Leaving the book ends its read aloud (the screen turned off does not).
        if (isFinishing && ::core.isInitialized && Aloud.state.value?.fileId == fileId) Aloud.stop()
        if (Loaded.shown === this) Loaded.shown = null
        super.onDestroy()
    }

    /** A page drawn in this activity's navigator. */
    private var pageShown = false

    /** A page drawn: the first ends the book's opening span. An object,
     *  as the navigator's factory outlives a turned screen's activity:
     *  it tells the activity shown now ([shown]), never an old one. */
    private object Loaded : EpubNavigatorFragment.PaginationListener {
        var shown: ReaderActivity? = null

        override fun onPageLoaded() {
            shown?.pageShown = true
            Timings.end(LibraryModel.OPEN_SPAN)
            // A chapter not yet loaded by the pager drawn at its place.
            Timings.step(LibraryModel.JUMP_SPAN, "page-loaded")
        }
    }

    companion object {
        private const val FILE_ID = "file-id"
        private const val TITLE = "title"
        private const val NAVIGATOR = "navigator"

        /** Highlights' colours, as the web draws them (light enough to
         *  read through; Readium lays them under the text). */
        private val MARK_COLOURS = mapOf(
            "yellow" to 0xFFFFE066.toInt(),
            "green" to 0xFF8CE99A.toInt(),
            "blue" to 0xFF74C0FC.toInt(),
            "pink" to 0xFFFAA2C1.toInt(),
            "purple" to 0xFFB197FC.toInt(),
        )

        /** Read aloud's piece. */
        private const val ALOUD_TINT = 0xFF4DABF7.toInt()

        fun intent(context: Context, fileId: Long, title: String): Intent =
            Intent(context, ReaderActivity::class.java).putExtra(FILE_ID, fileId).putExtra(TITLE, title)

        /** Opens [fileId] in the reader (its open span started now). */
        fun open(context: Context, fileId: Long, title: String) {
            Timings.start(LibraryModel.OPEN_SPAN)
            Timings.start(LibraryModel.PLACED_SPAN)
            context.startActivity(intent(context, fileId, title))
        }
    }
}
