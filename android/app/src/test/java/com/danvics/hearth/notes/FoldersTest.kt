package com.danvics.hearth.notes

import com.danvics.hearth.core.NoteBookInfo
import com.danvics.hearth.core.NoteFolderKind
import com.danvics.hearth.core.NoteScopeArg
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

    /** A diary takes no sections and leads the notebooks, so it has no
     *  place among them. */
    @Test
    fun aDiaryLeadsTheNotebooksAndTakesNoSections() {
        val diary = NoteBookInfo(3, "Diary", "", false, true, listOf(NoteSectionInfo(31, "Days", "", false)), false, true)
        val shared = diary.copy(id = 4, name = "Ship's log", shared = true, sections = listOf(NoteSectionInfo(41, "Days", "", false)))
        val all = books + shared + diary
        assertEquals(listOf(3L, 1L, 2L, 4L), Folders.ordered(all).map { it.id })
        assertEquals(FolderActions(rename = true, delete = true), Folders.actions(all, NoteFolder(NoteFolderKind.NOTEBOOK, 3, "Diary")))
        assertEquals(FolderActions(delete = true, leave = true), Folders.actions(all, NoteFolder(NoteFolderKind.NOTEBOOK, 4, "Ship's log")))
        assertEquals(listOf(0L, 1L), Folders.places(all, NoteFolder(NoteFolderKind.NOTEBOOK, 2, "Work")).map { it.after })
        assertEquals("Diary", Folders.diaryOf(all, NoteScopeArg.Section(31))?.name)
        assertEquals(null, Folders.diaryOf(all, NoteScopeArg.Section(21)))
    }
}
