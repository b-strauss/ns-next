package io.github.bstrauss.newspeak.lsp

import com.google.gson.Gson
import com.google.gson.JsonElement
import com.intellij.codeInsight.hint.HintManager
import com.intellij.openapi.actionSystem.ActionUpdateThread
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.CommonDataKeys
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.project.Project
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
        val fake = server
        val answer = (if (fake != null) fake(document, target) else askServer(document, target))
            ?: return Outcome.Unanswered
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

    /** Null with no client yet -- one is started -- no answer in time, or one for another version than the client holds. */
    private fun askServer(document: Document, target: NewspeakDialect): ConversionAnswer? {
        val file = FileDocumentManager.getInstance().getFile(document) ?: return null
        val client = LspClientManager.getInstance(project)
            .getClients(NewspeakLspIntegrationProvider::class.java)
            .firstOrNull()
        if (client == null) {
            NewspeakLspIntegrationProvider.registered()?.startClient(project)
            return null
        }
        val expectedVersion = client.getDocumentVersion(document)
        val parameters = ExecuteCommandParams(
            CONVERT_DIALECT,
            listOf(client.getDocumentIdentifier(file).uri, target.languageId),
        )
        val result = client.sendRequestSync(REQUEST_TIMEOUT_MILLISECONDS) { server ->
            server.workspaceService.executeCommand(parameters)
        } ?: return null
        val answer = answerOf(result)
        if (expectedVersion != null && answer.version != expectedVersion) return null
        return answer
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
 * Convert to NewspeakNext or to Newspeak3, in the editor's context menu
 * of a Newspeak source written in the other dialect.
 */
abstract class ConvertDialectAction(private val target: NewspeakDialect) :
    AnAction(),
    DumbAware {
    override fun getActionUpdateThread(): ActionUpdateThread = ActionUpdateThread.BGT

    override fun update(event: AnActionEvent) {
        val file = event.getData(CommonDataKeys.VIRTUAL_FILE)
        val editor = event.getData(CommonDataKeys.EDITOR)
        event.presentation.isEnabledAndVisible = event.project != null &&
            editor != null &&
            file?.fileType == NewspeakFileType &&
            dialectOf(editor.document.immutableCharSequence) != target
    }

    override fun actionPerformed(event: AnActionEvent) {
        val project = event.project ?: return
        val editor = event.getData(CommonDataKeys.EDITOR) ?: return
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
}

/** The dialect [text] is written in, as the lexer decides it before the first token. */
internal fun dialectOf(text: CharSequence): NewspeakDialect =
    NewspeakLexer().also { it.start(text, 0, text.length, 0) }.dialect

class ConvertToNewspeakNextAction : ConvertDialectAction(NewspeakDialect.NEWSPEAK_NEXT)

class ConvertToNewspeak3Action : ConvertDialectAction(NewspeakDialect.NEWSPEAK3)
