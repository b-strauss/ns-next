package io.github.bstrauss.newspeak.lsp

import com.google.gson.Gson
import com.google.gson.JsonElement
import com.intellij.codeInsight.hint.HintManager
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.actionSystem.DefaultActionGroup
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.application.ReadAction
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.fileTypes.FileTypeManager
import com.intellij.openapi.fileEditor.impl.LoadTextUtil
import com.intellij.openapi.progress.ProcessCanceledException
import com.intellij.openapi.progress.ProgressIndicator
import com.intellij.openapi.progress.ProgressManager
import com.intellij.openapi.progress.Task
import com.intellij.openapi.progress.runBlockingCancellable
import com.intellij.openapi.project.DumbService
import com.intellij.openapi.project.IndexNotReadyException
import com.intellij.openapi.roots.ProjectFileIndex
import com.intellij.openapi.vfs.ReadonlyStatusHandler
import com.intellij.psi.search.FileTypeIndex
import com.intellij.psi.search.GlobalSearchScope
import kotlinx.coroutines.withTimeoutOrNull
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.text.StringUtil
import com.intellij.openapi.vfs.VfsUtilCore
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.openapi.vfs.VirtualFileVisitor
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
import com.intellij.openapi.diagnostic.thisLogger
import com.intellij.platform.lsp.api.LspClient
import com.intellij.platform.lsp.api.LspClientManager
import io.github.bstrauss.newspeak.NewspeakBundle
import io.github.bstrauss.newspeak.NewspeakFileType
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import io.github.bstrauss.newspeak.lexer.NewspeakLexer
import org.eclipse.lsp4j.ExecuteCommandParams
import org.eclipse.lsp4j.Position
import org.eclipse.lsp4j.TextEdit

/**
 * A document converted into the other dialect by the language server's
 * `newspeak.convertDialect` (`r[syntax.next.conversion]`;
 * `docs/design/editor-support.md`, "Converting between the dialects"):
 * the plugin parses no Newspeak, so the server converts the text it holds
 * of the open document and answers the edit, or what has no form in the
 * other dialect, each with its place.
 */
@Service(Service.Level.PROJECT)
class DialectConversion(private val project: Project) {
    /**
     * The round trip to the server in place of the language client's, so
     * that everything around it -- the arguments, the wait, the version
     * check and the reading of the answer -- runs as it does with a server.
     * Tests set it.
     */
    @Volatile
    internal var server: ServerRoundTrip? = null

    /**
     * [document] converted into [target], asked off the event dispatch
     * thread: [Outcome.Converted] once the answered edit is applied as one
     * undoable command, [Outcome.Refused] with the first refusal's line,
     * message and rule, [Outcome.Unanswered] without an answer for the
     * text the editor holds -- no server yet, none in time, an answer for
     * an earlier version of the document, or a document changed while the
     * answer was on its way, whose new text the edit would overwrite.
     */
    fun convert(document: Document, target: NewspeakDialect): Outcome {
        val stamp = document.modificationStamp
        val answer = ask(document, target, text = null) ?: return Outcome.Unanswered
        val refusal = answer.refusals.orEmpty().firstOrNull()
        if (refusal != null) {
            val line = (refusal.range?.start?.line ?: 0) + 1
            return Outcome.Refused(
                NewspeakBundle.message("convert.dialect.refused", line.toString(), refusal.message.orEmpty(), refusal.rule.orEmpty()),
            )
        }
        val edits = answer.edit?.changes?.values?.flatten().orEmpty()
        var applied = false
        ApplicationManager.getApplication().invokeAndWait {
            // The answer is for the text as it was asked about: checked
            // again where nothing can change the document before the edit.
            if (document.modificationStamp != stamp) return@invokeAndWait
            WriteCommandAction.runWriteCommandAction(project, NewspeakBundle.message("convert.dialect.command"), null, {
                applied = apply(document, edits)
            })
        }
        return if (applied || edits.isEmpty()) Outcome.Converted else Outcome.Unanswered
    }

    private fun ask(document: Document, target: NewspeakDialect, text: String?): ConversionAnswer? = askServer(document, target, text)

    /** The client's round trip, or null with no client yet, one being started. */
    private fun clientRoundTrip(): ServerRoundTrip? {
        val client = LspClientManager.getInstance(project)
            .getClients(NewspeakLspIntegrationProvider::class.java)
            .firstOrNull()
        if (client == null) {
            NewspeakLspIntegrationProvider.registered()?.startClient(project)
            return null
        }
        return ClientRoundTrip(client)
    }

    /**
     * [files] converted into [target], asked off the event dispatch thread
     * one after another, each from the text the platform holds of it -- its
     * document, read whether an editor shows it or not, and sent with the
     * command, since the server holds only the files open in editors. A
     * file already in [target] is skipped, one without a document counted
     * unreadable; once the server leaves a file unanswered, the files after
     * it are not asked about, each counted unanswered, since a server that
     * does not answer would cost every file its wait. Nothing is applied
     * yet ([applyFiles]).
     */
    fun convertFiles(files: List<VirtualFile>, target: NewspeakDialect, indicator: ProgressIndicator?): FilesOutcome {
        val outcome = FilesOutcome()
        var serverAnswers = true
        for ((index, file) in files.withIndex()) {
            indicator?.checkCanceled()
            indicator?.fraction = index.toDouble() / files.size
            indicator?.text2 = file.presentableUrl
            val read = ReadAction.compute<Triple<Document, Long, String>?, RuntimeException> {
                FileDocumentManager.getInstance().getDocument(file)?.let { document ->
                    Triple(document, document.modificationStamp, document.text)
                }
            }
            if (read == null) {
                outcome.unreadable += file
                continue
            }
            val (document, stamp, text) = read
            if (dialectOf(text) == target) {
                outcome.skipped += file
                continue
            }
            val answer = if (serverAnswers) ask(document, target, text) else null
            if (answer == null) {
                serverAnswers = false
                outcome.unanswered += file
                continue
            }
            val refusals = answer.refusals.orEmpty()
            if (refusals.isNotEmpty()) {
                outcome.refused += file
                for (refusal in refusals) {
                    val line = (refusal.range?.start?.line ?: 0) + 1
                    outcome.refusals += NewspeakBundle.message(
                        "convert.dialect.files.refused",
                        file.presentableUrl,
                        line.toString(),
                        refusal.message.orEmpty(),
                        refusal.rule.orEmpty(),
                    )
                }
                continue
            }
            outcome.pending += PendingConversion(file, document, stamp, answer.edit?.changes?.values?.flatten().orEmpty())
        }
        return outcome
    }

    /**
     * Applies every conversion [outcome] holds as one command, undoable as
     * a whole from wherever the user stands (`withGlobalUndo`), on the event
     * dispatch thread. The files are made writable first, as the platform
     * asks (`ReadonlyStatusHandler`, a version control's checkout among
     * its ways); one that stays read-only is left as it is, counted not
     * writable, so that the batch never stops part-way and its report
     * still comes. A document changed since its text was asked about is
     * left as it is too, counted changed.
     */
    fun applyFiles(outcome: FilesOutcome) {
        ApplicationManager.getApplication().assertIsDispatchThread()
        if (outcome.pending.isEmpty()) return
        val readOnly = ReadonlyStatusHandler.getInstance(project)
            .ensureFilesWritable(outcome.pending.map { pending -> pending.file })
            .readonlyFiles.toSet()
        WriteCommandAction.writeCommandAction(project)
            .withName(NewspeakBundle.message("convert.dialect.files.command"))
            .withGlobalUndo()
            .run<RuntimeException> {
                for (pending in outcome.pending) {
                    when {
                        pending.file in readOnly || !pending.document.isWritable -> outcome.notWritable += pending.file
                        pending.document.modificationStamp != pending.stamp || !apply(pending.document, pending.edits) ->
                            outcome.changed += pending.file
                        else -> outcome.converted += pending.file
                    }
                }
            }
    }

    /**
     * Null with no client yet -- one is started -- no answer in time, or one
     * for another version than the client holds. With [text], the text a
     * file's conversion sends, the wait is cancellable through the progress
     * of the task that asks.
     */
    private fun askServer(document: Document, target: NewspeakDialect, text: String?): ConversionAnswer? {
        val file = FileDocumentManager.getInstance().getFile(document) ?: return null
        val roundTrip = server ?: clientRoundTrip() ?: return null
        val uri = roundTrip.uriOf(file)
        if (text != null) {
            val parameters = ExecuteCommandParams(CONVERT_DIALECT, listOf(uri, target.languageId, text))
            val result = try {
                runBlockingCancellable {
                    withTimeoutOrNull(REQUEST_TIMEOUT_MILLISECONDS.toLong()) { roundTrip.execute(parameters) }
                }
            } catch (cancelled: ProcessCanceledException) {
                throw cancelled
            } catch (failure: Exception) {
                // Reported to the user as no answer, to be tried again; the log keeps why.
                thisLogger().warn("$CONVERT_DIALECT failed for ${file.presentableUrl}", failure)
                null
            } ?: return null
            return answerOf(result)
        }
        val expectedVersion = roundTrip.versionOf(document)
        val parameters = ExecuteCommandParams(CONVERT_DIALECT, listOf(uri, target.languageId))
        val result = roundTrip.executeSync(parameters, REQUEST_TIMEOUT_MILLISECONDS) ?: return null
        val answer = answerOf(result)
        if (answer.version != expectedVersion) return null
        return answer
    }

    /** A converted file's edit, waiting to be applied with the others. */
    class PendingConversion(val file: VirtualFile, val document: Document, val stamp: Long, val edits: List<TextEdit>)

    /** The files of a conversion by what became of them, and each refusal as the report shows it. */
    class FilesOutcome {
        val pending = mutableListOf<PendingConversion>()
        val converted = mutableListOf<VirtualFile>()
        val skipped = mutableListOf<VirtualFile>()
        val refused = mutableListOf<VirtualFile>()
        val refusals = mutableListOf<String>()
        val unanswered = mutableListOf<VirtualFile>()
        val unreadable = mutableListOf<VirtualFile>()
        val notWritable = mutableListOf<VirtualFile>()
        val changed = mutableListOf<VirtualFile>()

        /** The files left as they were for a reason other than being in the dialect already. */
        val notConverted: Int get() = refused.size + unanswered.size + unreadable.size + notWritable.size + changed.size
    }

    /** The outcome of a conversion, which the action shows. */
    sealed interface Outcome {
        data object Converted : Outcome
        data class Refused(val message: String) : Outcome
        data object Unanswered : Outcome
    }

    companion object {
        /** The server's command (`server.rs`'s `CONVERT_DIALECT`). */
        const val CONVERT_DIALECT = "newspeak.convertDialect"

        /** A conversion of a large module takes a while; a user waits for it. */
        private const val REQUEST_TIMEOUT_MILLISECONDS = 10_000

        fun getInstance(project: Project): DialectConversion = project.service()

        /** The command's result, which lsp4j hands over as the JSON it read. */
        internal fun answerOf(result: Any): ConversionAnswer {
            val gson = Gson()
            val json = result as? JsonElement ?: gson.toJsonTree(result)
            return gson.fromJson(json, ConversionAnswer::class.java)
        }

        /**
         * Applies [edits] to [document], the last first so that each
         * range still names the text it was computed for; false where a
         * range lies outside the document.
         */
        internal fun apply(document: Document, edits: List<TextEdit>): Boolean {
            val placed = edits.map { edit ->
                val start = offsetOf(document, edit.range.start) ?: return false
                val end = offsetOf(document, edit.range.end) ?: return false
                Triple(start, end, edit.newText.replace("\r\n", "\n"))
            }
            for ((start, end, text) in placed.sortedByDescending { it.first }) {
                document.replaceString(start, end, text)
            }
            return true
        }

        /** The offset of an LSP position, a line and a column in UTF-16 units, as the document counts. */
        private fun offsetOf(document: Document, position: Position): Int? {
            if (position.line < 0 || position.line > document.lineCount) return null
            if (position.line == document.lineCount) return document.textLength.takeIf { position.character == 0 }
            val start = document.getLineStartOffset(position.line)
            val offset = start + position.character
            return offset.takeIf { it <= document.getLineEndOffset(position.line) }
        }
    }
}

/** The server's side of a conversion: how it names a document, and the command sent to it. */
internal interface ServerRoundTrip {
    /** The URI the server knows [file] by. */
    fun uriOf(file: VirtualFile): String

    /** The version of [document] the server holds, which an answer for an open document names. */
    fun versionOf(document: Document): Int?

    /** The command's result, or null without one within [timeoutMilliseconds]. */
    fun executeSync(parameters: ExecuteCommandParams, timeoutMilliseconds: Int): Any?

    /** The command's result, waited for as long as the caller lets it. */
    suspend fun execute(parameters: ExecuteCommandParams): Any?
}

/** The round trip through the plugin's language client. */
private class ClientRoundTrip(private val client: LspClient) : ServerRoundTrip {
    override fun uriOf(file: VirtualFile): String = client.getDocumentIdentifier(file).uri

    override fun versionOf(document: Document): Int? = client.getDocumentVersion(document)

    override fun executeSync(parameters: ExecuteCommandParams, timeoutMilliseconds: Int): Any? =
        client.sendRequestSync(timeoutMilliseconds) { server -> server.workspaceService.executeCommand(parameters) }

    override suspend fun execute(parameters: ExecuteCommandParams): Any? =
        client.sendRequest { server -> server.workspaceService.executeCommand(parameters) }
}

/**
 * The command's answer: the document's [version] it answered for, the
 * [edit] that converts it -- null where nothing changes or something is
 * refused -- and the [refusals]. Read by Gson, which sets the fields
 * whatever the server left out.
 */
class ConversionAnswer(
    val version: Int? = null,
    val edit: ConversionEdit? = null,
    val refusals: List<ConversionRefusal>? = null,
)

/** A workspace edit's changes, by document URI. */
class ConversionEdit(val changes: Map<String, List<TextEdit>>? = null)

/** What has no form in the other dialect: its [range], [message] and the book's [rule]. */
class ConversionRefusal(
    val range: org.eclipse.lsp4j.Range? = null,
    val message: String? = null,
    val rule: String? = null,
)

/**
 * The "Newspeak" submenu, in the main menu's *Code*, the editor's context
 * menu and the project view's: hidden where none of its actions is
 * shown -- beside another language's file, and on a folder of a project
 * that holds no Newspeak file.
 */
class NewspeakActionGroup : DefaultActionGroup() {
    init {
        templatePresentation.isHideGroupIfEmpty = true
    }

    override fun getActionUpdateThread(): ActionUpdateThread = ActionUpdateThread.BGT
}

/**
 * Convert to NewspeakNext or to Newspeak3, in the "Newspeak" submenu. In
 * an editor it converts the Newspeak source the editor shows, written in
 * the other dialect; elsewhere -- the project view -- every selected
 * `.ns` file and every `.ns` file under a selected folder, as one
 * undoable command, with the refusals reported together.
 */
abstract class ConvertDialectAction(private val target: NewspeakDialect) :
    AnAction(),
    DumbAware {
    override fun getActionUpdateThread(): ActionUpdateThread = ActionUpdateThread.BGT

    override fun update(event: AnActionEvent) {
        val project = event.project
        val editor = event.getData(CommonDataKeys.EDITOR)
        event.presentation.isEnabledAndVisible = project != null && if (editor != null) {
            event.getData(CommonDataKeys.VIRTUAL_FILE)?.fileType == NewspeakFileType &&
                dialectOf(editor.document.immutableCharSequence) != target
        } else {
            shownForSelection(project, event.getData(CommonDataKeys.VIRTUAL_FILE_ARRAY).orEmpty().toList())
        }
    }

    /**
     * Only the selection itself is looked at, a folder's files being walked
     * once the action runs: a `.ns` file, unless every selected one -- a
     * handful at most, whose starts are read -- is in [target] already, or
     * a folder of a project that holds a Newspeak file.
     */
    private fun shownForSelection(project: Project, selection: List<VirtualFile>): Boolean {
        val files = selection.filter { file -> !file.isDirectory && isNewspeakFile(file) }
        val folders = selection.any { file -> file.isDirectory }
        if (files.isEmpty()) return folders && holdsNewspeakFiles(project)
        if (folders || files.size > DIALECT_READ_LIMIT) return true
        return files.any { file -> dialectOfFile(file) != target }
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        val editor = event.getData(CommonDataKeys.EDITOR)
        if (editor == null) {
            convertSelection(project, event.getData(CommonDataKeys.VIRTUAL_FILE_ARRAY).orEmpty().toList())
            return
        }
        val document = editor.document
        // The answer waits on the server, which the event dispatch thread must not.
        ApplicationManager.getApplication().executeOnPooledThread {
            val outcome = DialectConversion.getInstance(project).convert(document, target)
            ApplicationManager.getApplication().invokeLater({
                when (outcome) {
                    DialectConversion.Outcome.Converted -> {}
                    is DialectConversion.Outcome.Refused ->
                        HintManager.getInstance().showErrorHint(editor, outcome.message)
                    DialectConversion.Outcome.Unanswered ->
                        HintManager.getInstance().showErrorHint(editor, NewspeakBundle.message("convert.dialect.unanswered"))
                }
            }, project.disposed)
        }
    }

    /** Converts the files [selection] holds and names, in the background with its progress, and reports them. */
    private fun convertSelection(project: Project, selection: List<VirtualFile>) {
        val conversion = DialectConversion.getInstance(project)
        object : Task.Backgroundable(project, NewspeakBundle.message("convert.dialect.files.progress"), true) {
            private var outcome: DialectConversion.FilesOutcome? = null

            override fun run(indicator: ProgressIndicator) {
                // A read action that a write action interrupts and restarts, so that walking a large folder stalls no typing.
                val files = ReadAction.nonBlocking<List<VirtualFile>> { newspeakFilesOf(project, selection) }
                    .wrapProgress(indicator)
                    .executeSynchronously()
                outcome = conversion.convertFiles(files, target, indicator)
            }

            override fun onSuccess() {
                val done = outcome ?: return
                conversion.applyFiles(done)
                report(project, done, target)
            }
        }.queue()
    }

    private companion object {
        /** How many selected files `update` reads the dialect of; past it the action is shown. */
        const val DIALECT_READ_LIMIT = 20
    }
}

/** Whether [file] is a Newspeak source, decided by its extension, so that no other file's content is sniffed. */
private fun isNewspeakFile(file: VirtualFile): Boolean = file.extension == NewspeakFileType.defaultExtension

/** Whether [project]'s content holds a Newspeak file; true while its index is not ready, which cannot say. */
private fun holdsNewspeakFiles(project: Project): Boolean {
    if (DumbService.isDumb(project)) return true
    return try {
        FileTypeIndex.containsFileOfType(NewspeakFileType, GlobalSearchScope.projectScope(project))
    } catch (_: IndexNotReadyException) {
        true
    }
}

/** The dialect of [file]'s text: its document's where one is loaded, otherwise read from disk. */
private fun dialectOfFile(file: VirtualFile): NewspeakDialect? {
    val text = FileDocumentManager.getInstance().getCachedDocument(file)?.immutableCharSequence
        ?: runCatching { LoadTextUtil.loadText(file) }.getOrNull()
        ?: return null
    return dialectOf(text)
}

/**
 * The `.ns` files [selection] names and those under its folders, each
 * once, in the order of their paths. A file is a Newspeak source by its
 * extension; ignored files and folders (*Settings | Editor | File Types |
 * Ignored*), excluded ones and those of a library -- the "Newspeak Core
 * Library", written by `ns-next`, among them -- are passed over, and no
 * symbolic link is followed, so that the walk stays in the selection and
 * reaches no file twice. The walk checks for cancellation at every file.
 */
internal fun newspeakFilesOf(project: Project, selection: List<VirtualFile>): List<VirtualFile> {
    val files = linkedSetOf<VirtualFile>()
    val ignored = FileTypeManager.getInstance()
    val index = ProjectFileIndex.getInstance(project)
    for (selected in selection) {
        VfsUtilCore.visitChildrenRecursively(
            selected,
            object : VirtualFileVisitor<Unit>(NO_FOLLOW_SYMLINKS) {
                override fun visitFile(file: VirtualFile): Boolean {
                    ProgressManager.checkCanceled()
                    if (file != selected && ignored.isFileIgnored(file)) return false
                    if (index.isExcluded(file) || index.isInLibrary(file)) return false
                    if (!file.isDirectory && isNewspeakFile(file)) files += file
                    return true
                }
            },
        )
    }
    return files.sortedBy { file -> file.path }
}

/** How many of a report's lines its notification shows; the rest are counted. */
private const val REPORT_LINE_LIMIT = 20

/**
 * One notification for a conversion of files: how many were converted,
 * then each refusal with its file, line, message and rule, and each file
 * left as it was for another reason, at most [REPORT_LINE_LIMIT] lines
 * and a count of the rest; where nothing was converted or left, that
 * there was nothing to convert.
 */
internal fun reportText(outcome: DialectConversion.FilesOutcome, target: NewspeakDialect): Pair<String, String> {
    val notConverted = outcome.notConverted
    if (outcome.converted.isEmpty() && notConverted == 0) {
        return NewspeakBundle.message("convert.dialect.files.title.nothing") to
            NewspeakBundle.message("convert.dialect.files.nothing", outcome.skipped.size, target.languageId)
    }
    val title = if (notConverted == 0) {
        NewspeakBundle.message("convert.dialect.files.title.done", outcome.converted.size)
    } else {
        NewspeakBundle.message("convert.dialect.files.title.partly", outcome.converted.size, notConverted)
    }
    fun each(key: String, files: List<VirtualFile>) = files.map { file -> NewspeakBundle.message(key, file.presentableUrl) }
    val lines = outcome.refusals +
        each("convert.dialect.files.unanswered", outcome.unanswered) +
        each("convert.dialect.files.unreadable", outcome.unreadable) +
        each("convert.dialect.files.not.writable", outcome.notWritable) +
        each("convert.dialect.files.changed", outcome.changed)
    val shown = lines.take(REPORT_LINE_LIMIT).map { line -> StringUtil.escapeXmlEntities(line) }
    val more = if (lines.size > REPORT_LINE_LIMIT) {
        listOf(NewspeakBundle.message("convert.dialect.files.more", lines.size - REPORT_LINE_LIMIT))
    } else {
        emptyList()
    }
    return title to (shown + more).joinToString("<br>")
}

private fun report(project: Project, outcome: DialectConversion.FilesOutcome, target: NewspeakDialect) {
    val (title, content) = reportText(outcome, target)
    val type = if (outcome.notConverted == 0) NotificationType.INFORMATION else NotificationType.WARNING
    NotificationGroupManager.getInstance()
        .getNotificationGroup("Newspeak")
        .createNotification(title, content, type)
        .notify(project)
}

/** The dialect [text] is written in, as the lexer decides it before the first token. */
internal fun dialectOf(text: CharSequence): NewspeakDialect =
    NewspeakLexer().also { it.start(text, 0, text.length, 0) }.dialect

class ConvertToNewspeakNextAction : ConvertDialectAction(NewspeakDialect.NEWSPEAK_NEXT)

class ConvertToNewspeak3Action : ConvertDialectAction(NewspeakDialect.NEWSPEAK3)
