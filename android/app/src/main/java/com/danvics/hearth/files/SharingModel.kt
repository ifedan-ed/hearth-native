package com.danvics.hearth.files

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.danvics.hearth.app.words
import com.danvics.hearth.core.CoreException
import com.danvics.hearth.core.FileEntry
import com.danvics.hearth.core.HearthInterface
import com.danvics.hearth.core.LinkChange
import com.danvics.hearth.core.LinkRules
import com.danvics.hearth.core.ShareEntry
import com.danvics.hearth.core.ShareRecipient
import com.danvics.hearth.core.ShareRole
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The sharing screen of one item, over the core's sharing (Hearth's
 * roles, the web's rules): its links and people, a recipient search, and
 * the changes.
 */
class SharingModel(private val core: HearthInterface, val item: FileEntry) : ViewModel() {
    var shares by mutableStateOf<List<ShareEntry>?>(null)
        private set
    var found by mutableStateOf<List<ShareRecipient>>(emptyList())
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    var busy by mutableStateOf(false)
        private set

    /** The organisation's rules for links: whether they may be made, and
     *  whether each needs a password. Hearth's answer decides; until it
     *  comes, a link is offered as without rules. */
    var rules by mutableStateOf(LinkRules(allowed = true, password = false))
        private set
    private var finding: Job? = null

    val links: List<ShareEntry> get() = shares.orEmpty().filter { it.kind == "link" }
    val people: List<ShareEntry> get() = shares.orEmpty().filter { it.kind != "link" }

    /** May this person share the item at all (Hearth's share right). */
    val canShare: Boolean get() = item.perms and 16L != 0L

    /** Roles one may give: edit only with the right to change it. */
    fun roles(link: Boolean): List<ShareRole> = buildList {
        add(ShareRole.VIEW)
        if (item.perms and 2L != 0L) add(ShareRole.EDIT)
        if (link && item.isDir) add(ShareRole.UPLOAD)
    }

    init {
        reload()
    }

    fun reload() = run {
        rules = core.linkRules()
        shares = core.sharesOf(item.path)
    }

    fun find(q: String) {
        finding?.cancel()
        if (q.isBlank()) {
            found = emptyList()
            return
        }
        finding = viewModelScope.launch {
            delay(250)
            try {
                found = withContext(Dispatchers.Default) { core.shareRecipients(q) }
            } catch (e: CoreException) {
                found = emptyList()
            }
        }
    }

    /** A new link; [password] where the rules ask one of every link. */
    fun link(role: ShareRole, password: String? = null) = change { core.shareLink(item.path, role, password) }

    fun shareWith(to: ShareRecipient, role: ShareRole) = change {
        found = emptyList()
        core.shareWith(item.path, to, role)
    }

    fun setRole(s: ShareEntry, role: ShareRole) = change { core.setShareRole(item.path, s, role) }

    fun setReshare(s: ShareEntry, on: Boolean) = change { core.setShareReshare(s, on) }

    /** A link's options, those of [to] that are set. */
    fun setLinkOptions(s: ShareEntry, to: LinkChange) = change { core.setLinkOptions(s, to) }

    /** Hearth mails the link's address to [to]; [onSent] once it has. */
    fun mailLink(s: ShareEntry, to: String, onSent: () -> Unit) = run {
        core.mailLink(s, to)
        withContext(Dispatchers.Main) { onSent() }
    }

    fun unshare(s: ShareEntry) = change { core.unshare(s) }

    private fun change(block: suspend () -> Unit) = run {
        block()
        shares = core.sharesOf(item.path)
    }

    private fun run(block: suspend () -> Unit) {
        viewModelScope.launch {
            busy = true
            try {
                withContext(Dispatchers.Default) { block() }
                problem = null
            } catch (e: CoreException.Offline) {
                problem = ""
            } catch (e: CoreException) {
                Log.w("hearth.sharing", "share", e)
                problem = e.words()
            } finally {
                busy = false
            }
        }
    }
}
