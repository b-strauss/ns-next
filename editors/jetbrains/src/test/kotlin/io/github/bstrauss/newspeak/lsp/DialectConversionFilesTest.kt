package io.github.bstrauss.newspeak.lsp

import com.intellij.openapi.actionSystem.ActionManager
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.actionSystem.DefaultActionGroup
import com.intellij.openapi.actionSystem.impl.SimpleDataContext
import com.intellij.openapi.command.undo.UndoManager
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.testFramework.TestActionEvent
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.NewspeakBundle
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import org.eclipse.lsp4j.Position
import org.eclipse.lsp4j.Range
import org.eclipse.lsp4j.TextEdit

/** The "Newspeak" submenu, and its conversion of the files and folders selected in the project view. */
class DialectConversionFilesTest : BasePlatformTestCase() {
    private val conversion: DialectConversion get() = DialectConversion.getInstance(project)

    // The light project, and its services, outlive a test.
    override fun tearDown() {
        try {
            conversion.server = null
        } finally {
            super.tearDown()
        }
    }

    private val newspeak3 = "class Module = () ()\n"
    private val converted = "NewspeakNext\nclass Module {} {}\n"
    private val refused = "class Refused = () (\n  run = ( ^'odd' )\n)\n"
    private val alreadyNext = "NewspeakNext\nclass Next {} {}\n"

    /** Answers as the server would: the whole text replaced, or the one refusal of [refused]. */
    private fun answering(document: Document, target: NewspeakDialect): ConversionAnswer {
        assertEquals(NewspeakDialect.NEWSPEAK_NEXT, target)
        if (document.text == refused) {
            return ConversionAnswer(
                refusals = listOf(ConversionRefusal(Range(Position(1, 10), Position(1, 15)), "no form", "syntax.next.conversion")),
            )
        }
        val end = Position(document.lineCount, 0)
        return ConversionAnswer(
            edit = ConversionEdit(mapOf("file:///Module.ns" to listOf(TextEdit(Range(Position(0, 0), end), converted)))),
            refusals = emptyList(),
        )
    }

    private fun textOf(file: VirtualFile): String = FileDocumentManager.getInstance().getDocument(file)!!.text

    private fun children(groupId: String): List<AnAction> =
        (ActionManager.getInstance().getAction(groupId) as DefaultActionGroup).getChildActionsOrStubs().toList()

    fun testTheSubmenuStandsUnderCodeInTheEditorsAndTheProjectViewsMenus() {
        val manager = ActionManager.getInstance()
        val submenu = manager.getAction("io.github.bstrauss.newspeak.NewspeakMenu") as DefaultActionGroup
        assertTrue(submenu.isPopup)
        assertEquals(NewspeakBundle.message("group.io.github.bstrauss.newspeak.NewspeakMenu.text"), submenu.templateText)
        assertEquals(
            listOf("io.github.bstrauss.newspeak.ConvertToNewspeakNext", "io.github.bstrauss.newspeak.ConvertToNewspeak3"),
            submenu.getChildActionsOrStubs().map { action -> manager.getId(action) },
        )
        for (group in listOf("CodeMenu", "EditorPopupMenu", "ProjectViewPopupMenu")) {
            val ids = children(group).map { action -> manager.getId(action) }
            assertTrue(group, "io.github.bstrauss.newspeak.NewspeakMenu" in ids)
            assertFalse(group, "io.github.bstrauss.newspeak.ConvertToNewspeakNext" in ids)
        }
    }

    fun testTheActionIsShownForANewspeakFileOrAFolderOnly() {
        val module = myFixture.addFileToProject("source/Module.ns", newspeak3).virtualFile
        val notes = myFixture.addFileToProject("source/notes.txt", "notes").virtualFile
        val action = ConvertToNewspeakNextAction()
        fun shownFor(vararg files: VirtualFile): Boolean {
            val context = SimpleDataContext.builder()
                .add(CommonDataKeys.PROJECT, project)
                .add(CommonDataKeys.VIRTUAL_FILE_ARRAY, arrayOf(*files))
                .build()
            val event = TestActionEvent.createTestEvent(action, context)
            action.update(event)
            return event.presentation.isEnabledAndVisible
        }
        assertTrue(shownFor(module))
        assertTrue(shownFor(module.parent))
        assertTrue(shownFor(notes, module))
        assertFalse(shownFor(notes))
        assertFalse(shownFor())
    }

    /**
     * A folder's `.ns` files, its subfolders' included: one converted, one
     * refused and left as it is, one already in NewspeakNext and skipped,
     * and the refusal reported with its file, line, message and rule.
     */
    fun testAFoldersFilesAreConvertedRefusedOrSkipped() {
        val module = myFixture.addFileToProject("source/Module.ns", newspeak3).virtualFile
        val next = myFixture.addFileToProject("source/Next.ns", alreadyNext).virtualFile
        val odd = myFixture.addFileToProject("source/nested/Refused.ns", refused).virtualFile
        myFixture.addFileToProject("source/notes.txt", "notes")
        val files = newspeakFilesOf(listOf(module.parent))
        assertEquals(listOf(module, next, odd), files)
        conversion.server = ::answering
        val outcome = conversion.convertFiles(files, NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(listOf(module), outcome.converted)
        assertEquals(listOf(next), outcome.skipped)
        assertEquals(listOf(odd), outcome.refused)
        assertEquals(converted, textOf(module))
        assertEquals(alreadyNext, textOf(next))
        assertEquals(refused, textOf(odd))
        val (title, content) = reportText(outcome)!!
        assertEquals(NewspeakBundle.message("convert.dialect.files.title.partly", 1, 1), title)
        assertEquals(
            NewspeakBundle.message("convert.dialect.files.refused", odd.presentableUrl, "2", "no form", "syntax.next.conversion"),
            content,
        )
    }

    /** Several selected files are converted as one command, which one undo takes back. */
    fun testSeveralFilesAreConvertedAndUndoneAsOne() {
        val first = myFixture.addFileToProject("First.ns", newspeak3).virtualFile
        val second = myFixture.addFileToProject("Second.ns", newspeak3).virtualFile
        conversion.server = ::answering
        val outcome = conversion.convertFiles(newspeakFilesOf(listOf(first, second)), NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(listOf(first, second), outcome.converted)
        assertEquals(converted, textOf(first))
        assertEquals(converted, textOf(second))
        assertEquals(NewspeakBundle.message("convert.dialect.files.title.done", 2) to "", reportText(outcome))
        val undoManager = UndoManager.getInstance(project)
        assertTrue(undoManager.isUndoAvailable(null))
        undoManager.undo(null)
        assertEquals(newspeak3, textOf(first))
        assertEquals(newspeak3, textOf(second))
    }

    /** Files already in the dialect asked for are skipped, and nothing is reported. */
    fun testFilesAlreadyInTheDialectAreSkippedSilently() {
        val next = myFixture.addFileToProject("Next.ns", alreadyNext).virtualFile
        conversion.server = { _, _ -> fail("a file already in NewspeakNext is not sent"); null }
        val outcome = conversion.convertFiles(listOf(next), NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(listOf(next), outcome.skipped)
        assertNull(reportText(outcome))
    }
}
