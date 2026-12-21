package io.github.bstrauss.newspeak.lsp

import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.application.ReadAction
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.progress.EmptyProgressIndicator
import com.intellij.openapi.progress.ProgressManager
import com.intellij.openapi.util.Computable
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.openapi.vfs.VirtualFileManager
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import org.eclipse.lsp4j.ExecuteCommandParams

/**
 * The server's round trip, answered by [answer] for the document the
 * command's URI names, the dialect it asks for and the command itself:
 * only the round trip is faked, so the arguments, the wait, the version
 * check and the reading of the answer run as they do with a server. The
 * server holds every open document at version 1.
 */
internal class FakeConversionServer(
    private val answer: (Document, NewspeakDialect, ExecuteCommandParams) -> Any?,
) : ServerRoundTrip {
    override fun uriOf(file: VirtualFile): String = file.url

    override fun versionOf(document: Document): Int = 1

    override fun executeSync(parameters: ExecuteCommandParams, timeoutMilliseconds: Int): Any? = respond(parameters)

    override suspend fun execute(parameters: ExecuteCommandParams): Any? = respond(parameters)

    private fun respond(parameters: ExecuteCommandParams): Any? {
        val file = VirtualFileManager.getInstance().findFileByUrl(parameters.arguments[0] as String)!!
        val target = NewspeakDialect.entries.single { dialect -> dialect.languageId == parameters.arguments[1] }
        val document = ReadAction.compute<Document, RuntimeException> { FileDocumentManager.getInstance().getDocument(file)!! }
        return answer(document, target, parameters)
    }
}

/** A fake server whose answer depends on the document and the dialect alone. */
internal fun fakeServer(answer: (Document, NewspeakDialect) -> ConversionAnswer?): FakeConversionServer =
    FakeConversionServer { document, target, _ -> answer(document, target) }

/**
 * [files] converted as the project view's task converts them: off the
 * event dispatch thread, under a progress indicator, which the cancellable
 * wait for each answer needs.
 */
internal fun DialectConversion.convertFilesInBackground(
    files: List<VirtualFile>,
    target: NewspeakDialect,
): DialectConversion.FilesOutcome =
    ApplicationManager.getApplication().executeOnPooledThread<DialectConversion.FilesOutcome> {
        ProgressManager.getInstance().runProcess(
            Computable { convertFiles(files, target, ProgressManager.getInstance().progressIndicator) },
            EmptyProgressIndicator(),
        )
    }.get()
