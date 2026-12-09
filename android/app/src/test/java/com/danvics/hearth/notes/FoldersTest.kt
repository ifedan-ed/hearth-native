package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteBookInfo
import com.danvics.hearth.core.NoteFolderKind
import com.danvics.hearth.core.NoteSectionInfo
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The default folder, Notes, and the Notes notebook holding it are never
 * renamed or deleted (the core marks them fixed), as Apple Notes' Notes;
 * moving and new sections stay, and other folders keep every action.
 */
class FoldersTest {
    private val books = listOf(
        NoteBookInfo(
            1, "Notes", "", false, true,
            listOf(NoteSectionInfo(11, "Notes", "", true), NoteSectionInfo(12, "Travel", "", false)), true,
        ),
        NoteBookInfo(2, "Work", "", false, true, listOf(NoteSectionInfo(21, "Meetings", "", false)), false),
    )

    @Test
    fun theDefaultFolderIsNeverRenamedOrDeleted() {
        assertEquals(FolderActions(move = true), Folders.actions(books, NoteFolder(NoteFolderKind.SECTION, 11, "Notes")))
        assertEquals(FolderActions(newSection = true, move = true), Folders.actions(books, NoteFolder(NoteFolderKind.NOTEBOOK, 1, "Notes")))
    }

    @Test
    fun otherFoldersKeepEveryAction() {
        assertEquals(
            FolderActions(rename = true, move = true, delete = true),
            Folders.actions(books, NoteFolder(NoteFolderKind.SECTION, 12, "Travel")),
        )
        assertEquals(
            FolderActions(newSection = true, rename = true, move = true, delete = true),
            Folders.actions(books, NoteFolder(NoteFolderKind.NOTEBOOK, 2, "Work")),
        )
    }
}
