package io.github.bstrauss.newspeak.highlighting

import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.editor.ex.EditorEx
import com.intellij.openapi.editor.highlighter.EditorHighlighter
import com.intellij.openapi.editor.highlighter.EditorHighlighterFactory
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.NewspeakFileType

/**
 * The editor's own highlighter after an edit of the language id: its
 * tokens are those of a highlighter that lexed the edited text afresh, in
 * the dialect the edit gave the text (`NewspeakEditorHighlighter`).
 */
class NewspeakEditorHighlighterTest : BasePlatformTestCase() {
    private fun tokens(highlighter: EditorHighlighter): List<Triple<String, Int, Int>> {
        val iterator = highlighter.createIterator(0)
        val tokens = mutableListOf<Triple<String, Int, Int>>()
        while (!iterator.atEnd()) {
            tokens.add(Triple(iterator.tokenType.toString(), iterator.start, iterator.end))
            iterator.advance()
        }
        return tokens
    }

    private fun freshTokens(text: CharSequence): List<Triple<String, Int, Int>> {
        val highlighter = EditorHighlighterFactory.getInstance().createEditorHighlighter(project, NewspeakFileType)
        highlighter.setText(text)
        return tokens(highlighter)
    }

    private fun replaceFirstLine(firstLine: String) {
        val document = myFixture.editor.document
        WriteCommandAction.runWriteCommandAction(project) {
            document.replaceString(0, document.getLineEndOffset(0), firstLine)
        }
    }

    fun testAnEditOfTheLanguageIdRelexesTheTextInItsDialect() {
        myFixture.configureByText(
            "Module.ns",
            "Newspeak3\nclass A = (\n  | x = 'a \\(b) c'. y = 0x1F. z ||| w |\n) (\n  f = ( ^x )\n)\n",
        )
        val highlighter = (myFixture.editor as EditorEx).highlighter
        assertTrue(highlighter is NewspeakEditorHighlighter)
        for (firstLine in listOf("NewspeakNext", "NewspeakNex", "NewspeakNext", "Newspeak3", "Newspeak4")) {
            replaceFirstLine(firstLine)
            assertEquals(firstLine, freshTokens(myFixture.editor.document.immutableCharSequence), tokens(highlighter))
        }
    }
}
