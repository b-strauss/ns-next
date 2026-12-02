package io.github.bstrauss.newspeak.debugger

import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.application.ReadAction
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.diagnostic.logger
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.progress.ProcessCanceledException
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.TextRange
import com.intellij.platform.lsp.api.LspClientManager
import com.intellij.xdebugger.XSourcePosition
import com.intellij.xdebugger.evaluation.ExpressionInfo
import io.github.bstrauss.newspeak.lsp.ExpressionAtAnswer
import io.github.bstrauss.newspeak.lsp.ExpressionAtParameters
import io.github.bstrauss.newspeak.lsp.NewspeakLanguageServer
import io.github.bstrauss.newspeak.lsp.NewspeakLspIntegrationProvider
import org.eclipse.lsp4j.Position
import org.eclipse.lsp4j.Range
import org.jetbrains.concurrency.AsyncPromise
import org.jetbrains.concurrency.Promise
import org.jetbrains.concurrency.resolvedPromise

/**
 * The expression the editor's value hint evaluates at an offset, as the
 * language server's `newspeak/expressionAt` answers it from its parse of
 * the document (`docs/design/editor-support.md`, "The hover's
 * expression"): a selector's send with its receiver, a name read, a
 * cascade's later message with the cascade's receiver. The plugin parses
 * no Newspeak, and the text under the pointer alone does not say what the
 * code computes there. Without the server's answer -- no server running
 * yet, no answer in time, an answer for another version of the document
 * -- there is no hint: a guess from the text would evaluate a selector
 * without its receiver, or a word in a comment. Nor is there one where
 * the frame evaluating it does not stand in the answer's scope, or stands
 * in one of its shadows: there the names it reads are other variables,
 * or members of another receiver.
 */
@Service(Service.Level.PROJECT)
class HoverExpressions(private val project: Project) {
    /** Answers in place of the server, for a document and a position in it. Tests set it. */
    @Volatile
    internal var server: ((Document, Position) -> ExpressionAtAnswer?)? = null

    /**
     * The expression at [offset] of [document] for a frame standing at
     * [frame], in [frameColumn] of its line, counted from 0, asked off the
     * calling thread, which may be the event dispatch thread; none for a
     * frame placed nowhere or in another file.
     */
    fun at(document: Document, offset: Int, frame: XSourcePosition?, frameColumn: Int): Promise<ExpressionInfo?> {
        val asked = ReadAction.compute<Asked?, RuntimeException> {
            if (frame == null || offset < 0 || offset > document.textLength) return@compute null
            if (FileDocumentManager.getInstance().getFile(document) != frame.file) return@compute null
            if (frame.line < 0 || frame.line >= document.lineCount) return@compute null
            // A position made of a line and a column need not carry its offset.
            val frameOffset = minOf(document.getLineStartOffset(frame.line) + frameColumn, document.getLineEndOffset(frame.line))
            val line = document.getLineNumber(offset)
            Asked(Position(line, offset - document.getLineStartOffset(line)), document.modificationStamp, frameOffset)
        } ?: return resolvedPromise(null)
        val answered = AsyncPromise<ExpressionInfo?>()
        ApplicationManager.getApplication().executeOnPooledThread {
            try {
                answered.setResult(info(document, asked))
            } catch (cancelled: ProcessCanceledException) {
                answered.setResult(null)
            } catch (failure: RuntimeException) {
                // A hint is never worth an error: a server that failed to answer shows none.
                LOG.debug("newspeak/expressionAt failed", failure)
                answered.setResult(null)
            }
        }
        return answered
    }

    private fun info(document: Document, asked: Asked): ExpressionInfo? {
        val fake = server
        val answer = if (fake != null) fake(document, asked.position) else askServer(document, asked.position)
        answer ?: return null
        return ReadAction.computeBlocking<ExpressionInfo?, RuntimeException> {
            // An edit since the question makes the answer's range name other text.
            if (document.modificationStamp != asked.stamp) return@computeBlocking null
            if (!seenFrom(document, answer, asked.frameOffset)) return@computeBlocking null
            infoOf(document, answer)
        }
    }

    /** Null with no client yet -- one is started, as `DocumentSymbolCache` does -- no answer in time, or one for another version than the client holds. */
    private fun askServer(document: Document, position: Position): ExpressionAtAnswer? {
        val file = FileDocumentManager.getInstance().getFile(document) ?: return null
        val client = LspClientManager.getInstance(project)
            .getClients(NewspeakLspIntegrationProvider::class.java)
            .firstOrNull()
        if (client == null) {
            NewspeakLspIntegrationProvider.registered()?.startClient(project)
            return null
        }
        val expectedVersion = client.getDocumentVersion(document)
        val parameters = ExpressionAtParameters(client.getDocumentIdentifier(file), position)
        val answer = client.sendRequestSync(REQUEST_TIMEOUT_MILLISECONDS) { server ->
            (server as NewspeakLanguageServer).expressionAt(parameters)
        } ?: return null
        // The server not yet told of an edit answers for the text before
        // it; one that read the file from disk, a version of no edit.
        if (expectedVersion != null && answer.version != expectedVersion) return null
        return answer
    }

    /** A question: the position asked, the document's stamp when it was asked and the frame's offset in it. */
    private class Asked(val position: Position, val stamp: Long, val frameOffset: Int)

    companion object {
        private val LOG = logger<HoverExpressions>()

        /** A hint that takes longer than this is no longer wanted. */
        private const val REQUEST_TIMEOUT_MILLISECONDS = 2_000

        fun getInstance(project: Project): HoverExpressions = project.service()

        /**
         * The server's answer as the platform's [ExpressionInfo]: its range,
         * and the expression evaluated where it is not the range's own text
         * -- a cascade's later message, written after its receiver. Null for
         * a range outside [document] or an answer without an expression.
         */
        internal fun infoOf(document: Document, answer: ExpressionAtAnswer): ExpressionInfo? {
            val expression = answer.expression ?: return null
            val range = answer.range ?: return null
            val startOffset = offsetOf(document, range.start) ?: return null
            val endOffset = offsetOf(document, range.end) ?: return null
            if (startOffset >= endOffset) return null
            val textRange = TextRange(startOffset, endOffset)
            return if (textRange.subSequence(document.charsSequence).toString() == expression) {
                ExpressionInfo(textRange)
            } else {
                ExpressionInfo(textRange, expression, expression)
            }
        }

        /**
         * Whether a frame at [frameOffset] of [document] reads the names of
         * [answer]'s expression as its text does: it stands in the
         * answer's scope and in none of its shadows. An answer without a
         * scope, or one outside the document, is seen from nowhere.
         */
        internal fun seenFrom(document: Document, answer: ExpressionAtAnswer, frameOffset: Int): Boolean {
            val scope = answer.scope ?: return false
            val shadows = answer.shadows ?: return false
            fun holds(range: Range): Boolean? {
                val start = offsetOf(document, range.start) ?: return null
                val end = offsetOf(document, range.end) ?: return null
                return frameOffset in start until end
            }
            if (holds(scope) != true) return false
            return shadows.all { shadow -> holds(shadow) == false }
        }

        /** An LSP position's offset: its line's start plus its UTF-16 code units, which are the document's characters. */
        private fun offsetOf(document: Document, position: Position?): Int? {
            position ?: return null
            if (position.line < 0 || position.line >= document.lineCount || position.character < 0) return null
            val offset = document.getLineStartOffset(position.line) + position.character
            return offset.takeIf { offset <= document.getLineEndOffset(position.line) }
        }
    }
}
