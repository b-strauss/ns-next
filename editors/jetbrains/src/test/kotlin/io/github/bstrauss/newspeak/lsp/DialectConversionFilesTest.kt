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
import com.intellij.openapi.project.Project
import com.intellij.openapi.roots.AdditionalLibraryRootsProvider
import com.intellij.openapi.roots.ProjectFileIndex
import com.intellij.openapi.roots.SyntheticLibrary
import com.intellij.openapi.roots.ex.ProjectRootManagerEx
import com.intellij.openapi.util.Disposer
import com.intellij.openapi.util.EmptyRunnable
import com.intellij.openapi.util.io.FileUtil
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.openapi.vfs.newvfs.impl.VfsRootAccess
import com.intellij.testFramework.PsiTestUtil
import io.github.bstrauss.newspeak.library.NewspeakCoreLibraryRoots
import java.nio.file.Files
import java.nio.file.Path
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

    /** A real directory of the test's own, which the VFS may read, and its virtual file. */
    private fun localDirectory(name: String): Pair<Path, VirtualFile> {
        val directory = FileUtil.createTempDirectory(name, null, true).toPath()
        VfsRootAccess.allowRootAccess(testRootDisposable, directory.toString())
        return directory to LocalFileSystem.getInstance().refreshAndFindFileByNioFile(directory)!!
    }

    private fun refreshed(directory: VirtualFile): VirtualFile {
        directory.refresh(false, true)
        return directory
    }

    /**
     * A library's files are passed over: the "Newspeak Core Library", as
     * the plugin's provider shows it, here over a directory of the test's
     * own, its modules under no project content and never converted.
     */
    fun testALibrarysFilesArePassedOver() {
        val (path, _) = localDirectory("core-library")
        Files.writeString(path.resolve("Kernel.ns"), newspeak3)
        Files.createDirectories(path.resolve("platform"))
        Files.writeString(path.resolve("platform").resolve("TimeFactory.ns"), newspeak3)
        val root = refreshed(LocalFileSystem.getInstance().refreshAndFindFileByNioFile(path)!!)
        val shown = Disposer.newDisposable(testRootDisposable, "the core library shown")
        val provider = object : AdditionalLibraryRootsProvider() {
            override fun getAdditionalProjectLibraries(project: Project): Collection<SyntheticLibrary> = listOf(NewspeakCoreLibraryRoots(root))
        }
        AdditionalLibraryRootsProvider.EP_NAME.point.registerExtension(provider, shown)
        fun rootsChanged() = WriteAction.run<RuntimeException> {
            ProjectRootManagerEx.getInstanceEx(project).makeRootsChange(EmptyRunnable.getInstance(), com.intellij.openapi.project.RootsChangeRescanningInfo.TOTAL_RESCAN)
        }
        rootsChanged()
        try {
            val kernel = root.findChild("Kernel.ns")!!
            assertTrue("the library's module is in the library", ProjectFileIndex.getInstance(project).isInLibrary(kernel))
            assertEquals(emptyList<VirtualFile>(), newspeakFilesOf(project, listOf(root)))
            assertEquals(emptyList<VirtualFile>(), newspeakFilesOf(project, listOf(kernel)))
        } finally {
            Disposer.dispose(shown)
            rootsChanged()
        }
    }

    /**
     * A symbolic link is not followed: a folder linked into the selection
     * is reached through its own path only. Windows creates a link only
     * with the right to (Developer Mode or an administrator), so the test
     * ends early where the link cannot be made.
     */
    fun testASymbolicLinkIsNotFollowed() {
        val (path, _) = localDirectory("selection")
        val real = Files.createDirectories(path.resolve("real"))
        Files.writeString(real.resolve("Module.ns"), newspeak3)
        val outside = localDirectory("outside").first
        Files.writeString(outside.resolve("Outside.ns"), newspeak3)
        try {
            Files.createSymbolicLink(path.resolve("linked"), real)
            Files.createSymbolicLink(path.resolve("away"), outside)
        } catch (_: Exception) {
            println("testASymbolicLinkIsNotFollowed: no symbolic link can be made here, so the test checks nothing")
            return
        }
        val root = refreshed(LocalFileSystem.getInstance().refreshAndFindFileByNioFile(path)!!)
        assertTrue("the link is one to the VFS", root.findChild("linked")!!.`is`(com.intellij.openapi.vfs.VFileProperty.SYMLINK))
        assertEquals(listOf(root.findFileByRelativePath("real/Module.ns")), newspeakFilesOf(project, listOf(root)))
    }

    /**
     * A file conversion sends the text whose dialect it checked, as the
     * command's third argument, and a request that fails is an answer not
     * had, the files after it not asked about.
     */
    fun testAFilesTextIsSentAndAFailedRequestIsNoAnswer() {
        val first = myFixture.addFileToProject("First.ns", newspeak3).virtualFile
        val second = myFixture.addFileToProject("Second.ns", newspeak3).virtualFile
        val sent = mutableListOf<List<Any?>>()
        conversion.server = FakeConversionServer { document, target, parameters ->
            sent += parameters.arguments
            if (sent.size == 1) answering(document, target) else error("the server failed")
        }
        val outcome = conversion.convertFilesInBackground(listOf(first, second), NewspeakDialect.NEWSPEAK_NEXT)
        assertEquals(
            listOf(listOf(first.url, "NewspeakNext", newspeak3), listOf(second.url, "NewspeakNext", newspeak3)),
            sent,
        )
        assertEquals(listOf(second), outcome.unanswered)
        conversion.applyFiles(outcome)
        assertEquals(listOf(first), outcome.converted)
    }

    /** A file the platform holds no document of is reported as unreadable, unsent. */
    fun testAFileWithoutADocumentIsUnreadable() {
        val folder = myFixture.addFileToProject("folder/Module.ns", newspeak3).virtualFile.parent
        conversion.server = fakeServer { _, _ -> fail("a file without a document is not sent"); null }
        val outcome = conversion.convertFilesInBackground(listOf(folder), NewspeakDialect.NEWSPEAK_NEXT)
        assertEquals(listOf(folder), outcome.unreadable)
        assertEquals(
            NewspeakBundle.message("convert.dialect.files.unreadable", folder.presentableUrl),
            reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT).second,
        )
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
        conversion.server = fakeServer(::answering)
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
        conversion.server = fakeServer(::answering)
        val outcome = conversion.convertFilesInBackground(listOf(first, locked, last), NewspeakDialect.NEWSPEAK_NEXT)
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
        conversion.server = fakeServer(::answering)
        val outcome = conversion.convertFilesInBackground(listOf(module), NewspeakDialect.NEWSPEAK_NEXT)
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
        conversion.server = fakeServer { _, _ ->
            asked += 1
            null
        }
        val outcome = conversion.convertFilesInBackground(listOf(first, second), NewspeakDialect.NEWSPEAK_NEXT)
        conversion.applyFiles(outcome)
        assertEquals(1, asked)
        assertEquals(listOf(first, second), outcome.unanswered)
        assertEquals(NewspeakBundle.message("convert.dialect.files.title.partly", 0, 2), reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT).first)
    }

    /** The report shows at most twenty lines and counts the rest. */
    fun testALongReportIsCut() {
        val files = (1..25).map { index -> myFixture.addFileToProject("Refused$index.ns", refused).virtualFile }
        conversion.server = fakeServer(::answering)
        val outcome = conversion.convertFilesInBackground(files, NewspeakDialect.NEWSPEAK_NEXT)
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
        conversion.server = fakeServer(::answering)
        val outcome = conversion.convertFilesInBackground(files, NewspeakDialect.NEWSPEAK_NEXT)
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
        conversion.server = fakeServer(::answering)
        val outcome = conversion.convertFilesInBackground(newspeakFilesOf(project, listOf(first, second)), NewspeakDialect.NEWSPEAK_NEXT)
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
        conversion.server = fakeServer { _, _ -> fail("a file already in NewspeakNext is not sent"); null }
        val outcome = conversion.convertFilesInBackground(listOf(next), NewspeakDialect.NEWSPEAK_NEXT)
        conversion.applyFiles(outcome)
        assertEquals(listOf(next), outcome.skipped)
        assertEquals(
            NewspeakBundle.message("convert.dialect.files.title.nothing") to
                "The selected Newspeak file is already in NewspeakNext",
            reportText(outcome, NewspeakDialect.NEWSPEAK_NEXT),
        )
    }
}
