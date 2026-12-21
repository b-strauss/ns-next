package io.github.bstrauss.newspeak.lsp

import com.google.gson.JsonParser
import com.intellij.openapi.command.WriteCommandAction
import com.intellij.openapi.command.undo.UndoManager
import com.intellij.openapi.editor.Document
import com.intellij.openapi.fileEditor.impl.text.TextEditorProvider
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.NewspeakBundle
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import org.eclipse.lsp4j.Position
import org.eclipse.lsp4j.Range
import org.eclipse.lsp4j.TextEdit

class DialectConversionTest : BasePlatformTestCase() {
    private val conversion: DialectConversion get() = DialectConversion.getInstance(project)

    // The light project, and its services, outlive a test.
    override fun tearDown() {
        try {
            conversion.server = null
        } finally {
            super.tearDown()
        }
    }

    private fun document(text: String): Document {
        myFixture.configureByText("Module.ns", text)
        return myFixture.editor.document
    }

    private fun wholeText(document: Document, newText: String) = ConversionAnswer(
        version = 1,
        edit = ConversionEdit(
            mapOf("file:///Module.ns" to listOf(TextEdit(Range(Position(0, 0), Position(1, 0)), newText))),
        ),
        refusals = emptyList(),
    )

    fun testTheAnsweredEditIsAppliedAndUndoneAsOne() {
        val document = document("class Module = () ()\n")
        val next = "NewspeakNext\nclass Module {} {}\n"
        conversion.server = fakeServer { asked, target ->
            assertEquals(NewspeakDialect.NEWSPEAK_NEXT, target)
            wholeText(asked, next)
        }
        assertEquals(DialectConversion.Outcome.Converted, conversion.convert(document, NewspeakDialect.NEWSPEAK_NEXT))
        assertEquals(next, document.text)
        val undoManager = UndoManager.getInstance(project)
        val textEditor = TextEditorProvider.getInstance().getTextEditor(myFixture.editor)
        assertTrue(undoManager.isUndoAvailable(textEditor))
        undoManager.undo(textEditor)
        assertEquals("class Module = () ()\n", document.text)
    }

    fun testAnAnswerForTextChangedMeanwhileIsNotApplied() {
        val document = document("class Module = () ()\n")
        val typed = "class Module = () ( x = () )\n"
        conversion.server = fakeServer { asked, _ ->
            WriteCommandAction.runWriteCommandAction(project) { asked.setText(typed) }
            wholeText(asked, "NewspeakNext\nclass Module {} {}\n")
        }
        assertEquals(DialectConversion.Outcome.Unanswered, conversion.convert(document, NewspeakDialect.NEWSPEAK_NEXT))
        assertEquals(typed, document.text)
    }

    fun testARefusalIsShownWithItsLineAndLeavesTheTextAsItIs() {
        val text = "NewspeakNext\nclass Module {} { method run { return '\\r'. } }\n"
        val document = document(text)
        conversion.server = fakeServer { _, _ ->
            ConversionAnswer(
                version = 1,
                refusals = listOf(ConversionRefusal(Range(Position(1, 38), Position(1, 42)), "a string holding U+000D", "syntax.next.conversion")),
            )
        }
        assertEquals(
            DialectConversion.Outcome.Refused(
                NewspeakBundle.message("convert.dialect.refused", "2", "a string holding U+000D", "syntax.next.conversion"),
            ),
            conversion.convert(document, NewspeakDialect.NEWSPEAK3),
        )
        assertEquals(text, document.text)
    }

    /** An answer for another version of the document than the client holds is not applied. */
    fun testAnAnswerForAnotherVersionIsNotApplied() {
        val document = document("class Module = () ()\n")
        conversion.server = fakeServer { asked, _ ->
            ConversionAnswer(version = 2, edit = wholeText(asked, "NewspeakNext\nclass Module {} {}\n").edit, refusals = emptyList())
        }
        assertEquals(DialectConversion.Outcome.Unanswered, conversion.convert(document, NewspeakDialect.NEWSPEAK_NEXT))
        assertEquals("class Module = () ()\n", document.text)
    }

    fun testNoAnswerLeavesTheTextAsItIs() {
        val document = document("class Module = () ()\n")
        conversion.server = fakeServer { _, _ -> null }
        assertEquals(DialectConversion.Outcome.Unanswered, conversion.convert(document, NewspeakDialect.NEWSPEAK_NEXT))
        assertEquals("class Module = () ()\n", document.text)
    }

    fun testTheServersAnswerIsRead() {
        val answer = DialectConversion.answerOf(
            JsonParser.parseString(
                """{"version":3,"edit":{"changes":{"file:///Module.ns":[{"range":{"start":{"line":0,"character":0},""" +
                    """"end":{"line":0,"character":5}},"newText":"x"}]}},"refusals":[]}""",
            ),
        )
        assertEquals(3, answer.version)
        val edit = answer.edit!!.changes!!.getValue("file:///Module.ns").single()
        assertEquals("x", edit.newText)
        assertEquals(Position(0, 5), edit.range.end)
        val refused = DialectConversion.answerOf(
            JsonParser.parseString(
                """{"version":1,"edit":null,"refusals":[{"range":{"start":{"line":1,"character":2},""" +
                    """"end":{"line":1,"character":6}},"message":"no form","rule":"syntax.next.conversion"}]}""",
            ),
        )
        assertNull(refused.edit)
        assertEquals("syntax.next.conversion", refused.refusals!!.single().rule)
    }

    fun testTheDialectIsTheLexers() {
        assertEquals(NewspeakDialect.NEWSPEAK3, dialectOf("class Module = () ()"))
        assertEquals(NewspeakDialect.NEWSPEAK_NEXT, dialectOf("/// A module.\nNewspeakNext class Module {} {}"))
    }
}
