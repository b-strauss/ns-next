package io.github.bstrauss.newspeak.highlighting

import com.intellij.openapi.editor.colors.EditorColorsScheme
import com.intellij.openapi.editor.event.DocumentEvent
import com.intellij.openapi.editor.ex.util.LexerEditorHighlighter
import com.intellij.openapi.editor.highlighter.EditorHighlighter
import com.intellij.openapi.fileTypes.EditorHighlighterProvider
import com.intellij.openapi.fileTypes.FileType
import com.intellij.openapi.project.Project
import com.intellij.openapi.vfs.VirtualFile
import io.github.bstrauss.newspeak.lsp.dialectOf

/**
 * The editor's highlighter for Newspeak: the platform's incremental one,
 * but relexing the whole text whenever an edit changes the dialect the
 * text's start decides (`r[lex.next.dialect]`).
 *
 * The platform relexes an edit from a token before it and stops at the
 * first token past it whose type, bounds and restartability it had before.
 * It stores no lexer state but whether a token may be restarted at, so
 * nothing a token holds can tell it that the dialect changed: an edit to
 * the language id on the first line would stop at the line break after
 * it, and the rest of the text would keep the old dialect's tokens --
 * its strings, numbers, `^` and bars -- which the colours, the quote
 * handler and the brace matcher read.
 */
class NewspeakEditorHighlighter(scheme: EditorColorsScheme) :
    LexerEditorHighlighter(NewspeakSyntaxHighlighter(), scheme) {
    override fun documentChanged(event: DocumentEvent) {
        val document = event.document
        // `myText` is still the text the tokens were lexed from; in a bulk
        // update, and before the first lex, the platform relexes the whole
        // text itself.
        val previous = myText
        val current = document.immutableCharSequence
        if (!document.isInBulkUpdate && previous != null && changesDialect(previous, current)) {
            setText(current)
        } else {
            super.documentChanged(event)
        }
    }

    companion object {
        /** Whether [current] is written in another dialect than [previous], so that no token of [previous] survives into it. */
        fun changesDialect(previous: CharSequence, current: CharSequence): Boolean = dialectOf(previous) != dialectOf(current)
    }
}

class NewspeakEditorHighlighterProvider : EditorHighlighterProvider {
    override fun getEditorHighlighter(
        project: Project?,
        fileType: FileType,
        virtualFile: VirtualFile?,
        colors: EditorColorsScheme,
    ): EditorHighlighter = NewspeakEditorHighlighter(colors)
}
