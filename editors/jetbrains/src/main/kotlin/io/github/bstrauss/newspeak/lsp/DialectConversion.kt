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
import com.intellij.openapi.progress.ProgressIndicator
import com.intellij.openapi.progress.Task
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.text.StringUtil
import com.intellij.openapi.vfs.VfsUtilCore
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.openapi.vfs.VirtualFileVisitor
import com.intellij.notification.NotificationGroupManager
import com.intellij.notification.NotificationType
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
    /** Answers in place of the server, for a document and the dialect asked for. Tests set it. */
    @Volatile
    internal var server: ((Document, NewspeakDialect) -> ConversionAnswer?)? = null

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
        val answer = ask(document, target, sendText = false) ?: return Outcome.Unanswered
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

    private fun ask(document: Document, target: NewspeakDialect, sendText: Boolean): ConversionAnswer? {
        val fake = server
        return if (fake != null) fake(document, target) else askServer(document, target, sendText)
    }

    /**
     * [files] converted into [target], asked off the event dispatch thread
     * one after another, each from the text the platform holds of it -- its
     * document, read whether an editor shows it or not, and sent with the
     * command, since the server holds only the files open in editors. A
     * file already in [target] is skipped; nothing is applied yet
     * ([applyFiles]).
     */
    fun convertFiles(files: List<VirtualFile>, target: NewspeakDialect, indicator: ProgressIndicator?): FilesOutcome {
        val outcome = FilesOutcome()
        for ((index, file) in files.withIndex()) {
            indicator?.checkCanceled()
            indicator?.fraction = index.toDouble() / files.size
            indicator?.text2 = file.presentableUrl
            val read = ReadAction.compute<Pair<Document, Long>?, RuntimeException> {
                FileDocumentManager.getInstance().getDocument(file)?.let { document -> document to document.modificationStamp }
            }
            if (read == null) {
                outcome.unanswered += file
                continue
            }
            val (document, stamp) = read
            val text = ReadAction.compute<CharSequence, RuntimeException> { document.immutableCharSequence }
            if (dialectOf(text) == target) {
                outcome.skipped += file
                continue
            }
            val answer = ask(document, target, sendText = true)
            if (answer == null) {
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
     * dispatch thread; a document changed since its text was asked about is
     * left as it is, counted unanswered.
     */
    fun applyFiles(outcome: FilesOutcome) {
        ApplicationManager.getApplication().assertIsDispatchThread()
        WriteCommandAction.writeCommandAction(project)
            .withName(NewspeakBundle.message("convert.dialect.files.command"))
            .withGlobalUndo()
            .run<RuntimeException> {
                for (pending in outcome.pending) {
                    if (pending.document.modificationStamp != pending.stamp || !apply(pending.document, pending.edits)) {
                        outcome.unanswered += pending.file
                    } else {
                        outcome.converted += pending.file
                    }
                }
            }
    }

    /** Null with no client yet -- one is started -- no answer in time, or one for another version than the client holds. */
    private fun askServer(document: Document, target: NewspeakDialect, sendText: Boolean): ConversionAnswer? {
        val file = FileDocumentManager.getInstance().getFile(document) ?: return null
        val client = LspClientManager.getInstance(project)
            .getClients(NewspeakLspIntegrationProvider::class.java)
            .firstOrNull()
        if (client == null) {
            NewspeakLspIntegrationProvider.registered()?.startClient(project)
            return null
        }
        val expectedVersion = if (sendText) null else client.getDocumentVersion(document)
        val uri = client.getDocumentIdentifier(file).uri
        val arguments = if (sendText) {
            listOf(uri, target.languageId, ReadAction.compute<String, RuntimeException> { document.text })
        } else {
            listOf(uri, target.languageId)
        }
        val parameters = ExecuteCommandParams(CONVERT_DIALECT, arguments)
        val result = client.sendRequestSync(REQUEST_TIMEOUT_MILLISECONDS) { server ->
            server.workspaceService.executeCommand(parameters)
        } ?: return null
        val answer = answerOf(result)
        if (expectedVersion != null && answer.version != expectedVersion) return null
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
 * shown, so that it never stands empty beside another language's file.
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
        val editor = event.getData(CommonDataKeys.EDITOR)
        event.presentation.isEnabledAndVisible = event.project != null && if (editor != null) {
            event.getData(CommonDataKeys.VIRTUAL_FILE)?.fileType == NewspeakFileType &&
                dialectOf(editor.document.immutableCharSequence) != target
        } else {
            // Only the selection itself is looked at: a folder's files are walked once the action runs.
            event.getData(CommonDataKeys.VIRTUAL_FILE_ARRAY).orEmpty()
                .any { file -> file.isDirectory || file.fileType == NewspeakFileType }
        }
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
                val files = ReadAction.compute<List<VirtualFile>, RuntimeException> { newspeakFilesOf(selection) }
                outcome = conversion.convertFiles(files, target, indicator)
            }

            override fun onSuccess() {
                val done = outcome ?: return
                conversion.applyFiles(done)
                report(project, done)
            }
        }.queue()
    }
}

/**
 * The `.ns` files [selection] names and those under its folders, each
 * once, in the order of their paths; ignored files and folders
 * (*Settings | Editor | File Types | Ignored*) are passed over.
 */
internal fun newspeakFilesOf(selection: List<VirtualFile>): List<VirtualFile> {
    val files = linkedSetOf<VirtualFile>()
    val ignored = FileTypeManager.getInstance()
    for (selected in selection) {
        VfsUtilCore.visitChildrenRecursively(
            selected,
            object : VirtualFileVisitor<Unit>() {
                override fun visitFile(file: VirtualFile): Boolean {
                    if (file != selected && ignored.isFileIgnored(file)) return false
                    if (!file.isDirectory && file.fileType == NewspeakFileType) files += file
                    return true
                }
            },
        )
    }
    return files.sortedBy { file -> file.path }
}

/**
 * One notification for a conversion of files: how many were converted,
 * then each refusal with its file, line, message and rule, and each file
 * the server gave no answer for; nothing where every file was already in
 * the dialect asked for.
 */
internal fun reportText(outcome: DialectConversion.FilesOutcome): Pair<String, String>? {
    val notConverted = outcome.refused.size + outcome.unanswered.size
    if (outcome.converted.isEmpty() && notConverted == 0) return null
    val title = if (notConverted == 0) {
        NewspeakBundle.message("convert.dialect.files.title.done", outcome.converted.size)
    } else {
        NewspeakBundle.message("convert.dialect.files.title.partly", outcome.converted.size, notConverted)
    }
    val lines = outcome.refusals +
        outcome.unanswered.map { file -> NewspeakBundle.message("convert.dialect.files.unanswered", file.presentableUrl) }
    return title to lines.joinToString("<br>") { line -> StringUtil.escapeXmlEntities(line) }
}

private fun report(project: Project, outcome: DialectConversion.FilesOutcome) {
    val (title, content) = reportText(outcome) ?: return
    val type = if (outcome.refused.isEmpty() && outcome.unanswered.isEmpty()) NotificationType.INFORMATION else NotificationType.WARNING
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
