package io.github.bstrauss.newspeak.lsp

import com.intellij.openapi.actionSystem.ActionManager
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.actionSystem.DefaultActionGroup
import com.intellij.openapi.actionSystem.impl.SimpleDataContext
import com.intellij.openapi.application.WriteAction
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.command.undo.UndoManager
import com.intellij.openapi.progress.EmptyProgressIndicator
import com.intellij.openapi.progress.ProcessCanceledException
import com.intellij.openapi.progress.ProgressManager
import com.intellij.testFramework.PsiTestUtil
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

    private fun shownFor(action: AnAction, vararg files: VirtualFile): Boolean {
        val context = SimpleDataContext.builder()
            .add(CommonDataKeys.PROJECT, project)
            .add(CommonDataKeys.VIRTUAL_FILE_ARRAY, arrayOf(*files))
            .build()
        val event = TestActionEvent.createTestEvent(action, context)
        action.update(event)
        return event.presentation.isEnabledAndVisible
    }

    fun testTheActionIsShownForANewspeakFileOrAFolderOnly() {
        val module = myFixture.addFileToProject("source/Module.ns", newspeak3).virtualFile
        val next = myFixture.addFileToProject("source/Next.ns", alreadyNext).virtualFile
        val notes = myFixture.addFileToProject("source/notes.txt", "notes").virtualFile
        val action = ConvertToNewspeakNextAction()
        assertTrue(shownFor(action, module))
        assertTrue(shownFor(action, module.parent))
        assertTrue(shownFor(action, notes, module))
        assertFalse(shownFor(action, notes))
        assertFalse(shownFor(action))
        // A file already in the dialect asked for has nothing to convert.
        assertFalse(shownFor(action, next))
        assertTrue(shownFor(action, next, module))
        assertTrue(shownFor(ConvertToNewspeak3Action(), next))
    }

    /** A folder shows the submenu only in a project that holds a Newspeak file. */
    fun testAFolderOfAProjectWithoutNewspeakShowsNoAction() {
        val notes = myFixture.addFileToProject("other/notes.txt", "notes").virtualFile
        assertFalse(shownFor(ConvertToNewspeakNextAction(), notes.parent))
    }

    /** In an editor the action is shown for a Newspeak source in the other dialect. */
    fun testInAnEditorTheActionFollowsTheEditorsDialect() {
        myFixture.configureByText("Module.ns", newspeak3)
        fun shownInEditor(action: AnAction): Boolean {
            val context = SimpleDataContext.builder()
                .add(CommonDataKeys.PROJECT, project)
                .add(CommonDataKeys.EDITOR, myFixture.editor)
                .add(CommonDataKeys.VIRTUAL_FILE, myFixture.file.virtualFile)
                .build()
            val event = TestActionEvent.createTestEvent(action, context)
            action.update(event)
            return event.presentation.isEnabledAndVisible
        }
        assertTrue(shownInEditor(ConvertToNewspeakNextAction()))
        assertFalse(shownInEditor(ConvertToNewspeak3Action()))
    }

    /** Ignored and excluded folders are passed over, and a file is a Newspeak source by its extension. */
    fun testIgnoredAndExcludedFoldersArePassedOver() {
        val module = myFixture.addFileToProject("source/Module.ns", newspeak3).virtualFile
        myFixture.addFileToProject("source/CVS/Ignored.ns", newspeak3)
        val excluded = myFixture.addFileToProject("source/excluded/Excluded.ns", newspeak3).virtualFile.parent
        myFixture.addFileToProject("source/Module.ns.txt", newspeak3)
        PsiTestUtil.addExcludedRoot(myFixture.module, excluded)
        try {
            assertEquals(listOf(module), newspeakFilesOf(project, listOf(module.parent)))
        } finally {
            PsiTestUtil.removeExcludedRoot(myFixture.module, excluded)
        }
    }

    /** The walk and the conversion stop once their progress is cancelled. */
    fun testACancelledConversionStops() {
        val module = myFixture.addFileToProject("source/Module.ns", newspeak3).virtualFile
        val walking = EmptyProgressIndicator()
        assertThrows(ProcessCanceledException::class.java) {
            // Cancelled once running, since starting an indicator clears its cancellation.
            ProgressManager.getInstance().runProcess({
                walking.cancel()
                newspeakFilesOf(project, listOf(module.parent))
            }, walking)
        }
        val cancelled = EmptyProgressIndicator().apply { cancel() }
        conversion.server = ::answering
        assertThrows(ProcessCanceledException::class.java) {
            conversion.convertFiles(listOf(module), NewspeakDialect.NEWSPEAK_NEXT, cancelled)
        }
        assertEquals(newspeak3, textOf(module))
    }

    /** A read-only file is left as it is and reported, and the rest of the batch is converted. */
    fun testAReadOnlyFileIsReportedAndTheRestConverted() {
        val first = myFixture.addFileToProject("First.ns", newspeak3).virtualFile
        val locked = myFixture.addFileToProject("Locked.ns", newspeak3).virtualFile
        val last = myFixture.addFileToProject("Last.ns", newspeak3).virtualFile
        conversion.server = ::answering
        val outcome = conversion.convertFiles(listOf(first, locked, last), NewspeakDialect.NEWSPEAK_NEXT, null)
        WriteAction.run<RuntimeException> { locked.isWritable = false }
        try {
            conversion.applyFiles(outcome)
        } finally {
            WriteAction.run<RuntimeException> { locked.isWritable = true }
        }
        assertEquals(listOf(first, last), outcome.converted)
        assertEquals(listOf(locked), outcome.notWritable)
        assertEquals(newspeak3, textOf(locked))
        assertEquals(
            NewspeakBundle.message("convert.dialect.files.not.writable", locked.presentableUrl),
            reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT).second,
        )
    }

    /** A file changed after its text was sent is left as it is and reported as changed. */
    fun testAFileChangedMeanwhileIsLeftAsItIs() {
        val module = myFixture.addFileToProject("Module.ns", newspeak3).virtualFile
        conversion.server = ::answering
        val outcome = conversion.convertFiles(listOf(module), NewspeakDialect.NEWSPEAK_NEXT, null)
        val typed = "class Module = () ( x = () )\n"
        WriteCommandAction.runWriteCommandAction(project) { FileDocumentManager.getInstance().getDocument(module)!!.setText(typed) }
        conversion.applyFiles(outcome)
        assertEquals(listOf(module), outcome.changed)
        assertEquals(typed, textOf(module))
    }

    /** Once the server leaves a file unanswered, the files after it are not asked about. */
    fun testAServerThatDoesNotAnswerIsNotAskedAgain() {
        val first = myFixture.addFileToProject("First.ns", newspeak3).virtualFile
        val second = myFixture.addFileToProject("Second.ns", newspeak3).virtualFile
        var asked = 0
        conversion.server = { _, _ ->
            asked += 1
            null
        }
        val outcome = conversion.convertFiles(listOf(first, second), NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(1, asked)
        assertEquals(listOf(first, second), outcome.unanswered)
        assertEquals(NewspeakBundle.message("convert.dialect.files.title.partly", 0, 2), reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT).first)
    }

    /** The report shows at most twenty lines and counts the rest. */
    fun testALongReportIsCut() {
        val files = (1..25).map { index -> myFixture.addFileToProject("Refused$index.ns", refused).virtualFile }
        conversion.server = ::answering
        val outcome = conversion.convertFiles(files, NewspeakDialect.NEWSPEAK_NEXT, null)
        val lines = reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT).second.split("<br>")
        assertEquals(21, lines.size)
        assertEquals(NewspeakBundle.message("convert.dialect.files.more", 5), lines.last())
        assertEquals("Converted 1 Newspeak file", NewspeakBundle.message("convert.dialect.files.title.done", 1))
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
        val files = newspeakFilesOf(project, listOf(module.parent))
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
        val (title, content) = reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT)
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
        val outcome = conversion.convertFiles(newspeakFilesOf(project, listOf(first, second)), NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(listOf(first, second), outcome.converted)
        assertEquals(converted, textOf(first))
        assertEquals(converted, textOf(second))
        assertEquals(NewspeakBundle.message("convert.dialect.files.title.done", 2) to "", reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT))
        val undoManager = UndoManager.getInstance(project)
        assertTrue(undoManager.isUndoAvailable(null))
        undoManager.undo(null)
        assertEquals(newspeak3, textOf(first))
        assertEquals(newspeak3, textOf(second))
    }

    /** Files already in the dialect asked for are skipped, and the report says there was nothing to convert. */
    fun testFilesAlreadyInTheDialectAreSkippedSilently() {
        val next = myFixture.addFileToProject("Next.ns", alreadyNext).virtualFile
        conversion.server = { _, _ -> fail("a file already in NewspeakNext is not sent"); null }
        val outcome = conversion.convertFiles(listOf(next), NewspeakDialect.NEWSPEAK_NEXT, null)
        conversion.applyFiles(outcome)
        assertEquals(listOf(next), outcome.skipped)
        assertEquals(
            NewspeakBundle.message("convert.dialect.files.title.nothing") to
                "The selected Newspeak file is already in NewspeakNext",
            reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT),
        )
    }
}
