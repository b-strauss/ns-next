package io.github.bstrauss.newspeak

import com.intellij.codeInsight.highlighting.BraceMatchingUtil
import com.intellij.openapi.actionSystem.IdeActions
import com.intellij.openapi.fileTypes.FileTypeManager
import com.intellij.psi.search.PsiTodoSearchHelper
import com.intellij.spellchecker.tokenizer.LanguageSpellchecking
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.editor.NewspeakSpellcheckingStrategy

class NewspeakEditorTest : BasePlatformTestCase() {
    fun testNsFilesAreNewspeak() {
        assertSame(NewspeakFileType, FileTypeManager.getInstance().getFileTypeByFileName("Module.ns"))
    }

    fun testTheFileParsesIntoANewspeakFile() {
        val file = myFixture.configureByText("Module.ns", "class M = Object new () ()")
        assertInstanceOf(file, NewspeakFile::class.java)
    }

    fun testParenthesesMatch() {
        myFixture.configureByText("Module.ns", "f = <caret>( ^[ 1 ] )")
        val editor = myFixture.editor
        val offset = editor.caretModel.offset
        val iterator = (editor as com.intellij.openapi.editor.ex.EditorEx).highlighter.createIterator(offset)
        assertTrue(BraceMatchingUtil.matchBrace(editor.document.charsSequence, myFixture.file.fileType, iterator, true))
        assertEquals(editor.document.text.lastIndexOf(')'), iterator.start)
    }

    fun testBracesMatchInANewspeakNextBody() {
        myFixture.configureByText("Module.ns", "NewspeakNext\nclass M {} {\n  method run <caret>{\n    return {:x | x}\n  }\n}")
        val editor = myFixture.editor
        val iterator = (editor as com.intellij.openapi.editor.ex.EditorEx).highlighter.createIterator(editor.caretModel.offset)
        assertTrue(BraceMatchingUtil.matchBrace(editor.document.charsSequence, myFixture.file.fileType, iterator, true))
        assertEquals(editor.document.text.indexOf("}\n}"), iterator.start)
    }

    private val nextMethod = "NewspeakNext\nclass M {} {\n  method run {\n    return <caret>\n  }\n}"

    fun testTypingAQuoteInNewspeakNextClosesTheString() {
        myFixture.configureByText("Module.ns", nextMethod)
        myFixture.type('"')
        myFixture.checkResult(nextMethod.replace("<caret>", "\"<caret>\""))
        myFixture.type("hi\"")
        myFixture.checkResult(nextMethod.replace("<caret>", "\"hi\"<caret>"))
    }

    /** Three quotes open a multi-line string, whose closing `"""` stands on a line of its own. */
    fun testTypingThreeQuotesInNewspeakNextOpensAMultiLineString() {
        myFixture.configureByText("Module.ns", nextMethod)
        myFixture.type("\"\"\"")
        myFixture.checkResult(nextMethod.replace("<caret>", "\"\"\"<caret>"))
        val iterator = (myFixture.editor as com.intellij.openapi.editor.ex.EditorEx).highlighter
            .createIterator(myFixture.editor.document.text.indexOf("\"\"\""))
        assertEquals("a multi-line string runs on past its line", true, iterator.end > myFixture.editor.caretModel.offset + 1)
    }

    fun testTypingAQuoteAfterARawStringsPrefixClosesIt() {
        myFixture.configureByText("Module.ns", nextMethod)
        myFixture.type("r'")
        myFixture.checkResult(nextMethod.replace("<caret>", "r'<caret>'"))
        myFixture.type("a'")
        myFixture.checkResult(nextMethod.replace("<caret>", "r'a'<caret>"))
    }

    fun testTypingASingleQuoteInNewspeakNextClosesTheString() {
        myFixture.configureByText("Module.ns", nextMethod)
        myFixture.type('\'')
        myFixture.checkResult(nextMethod.replace("<caret>", "'<caret>'"))
        myFixture.type("a'")
        myFixture.checkResult(nextMethod.replace("<caret>", "'a'<caret>"))
    }

    fun testTypingAMultiLineRawStringsQuotesLeavesThem() {
        myFixture.configureByText("Module.ns", nextMethod)
        myFixture.type("r\"\"\"")
        myFixture.checkResult(nextMethod.replace("<caret>", "r\"\"\"<caret>"))
    }

    /** Whether the quote handler finds a string left open on the line of the first string of [source]. */
    private fun leftOpen(source: String): Boolean {
        myFixture.configureByText("Module.ns", source)
        val editor = myFixture.editor as com.intellij.openapi.editor.ex.EditorEx
        val offset = source.indexOfFirst { character -> character == '"' || character == '\'' }
        val iterator = editor.highlighter.createIterator(offset)
        return io.github.bstrauss.newspeak.editor.NewspeakQuoteHandler().hasNonClosedLiteral(editor, iterator, offset)
    }

    /** A NewspeakNext string is closed only by its own delimiter that no `\` escapes. */
    fun testAStringIsLeftOpenUntilItsOwnDelimiterClosesIt() {
        assertTrue(leftOpen("NewspeakNext\nx: \"\"\""))
        assertTrue(leftOpen("NewspeakNext\nx: 'a\\'"))
        assertTrue(leftOpen("NewspeakNext\nx: 'a\\(b)\""))
        assertTrue(leftOpen("NewspeakNext\nx: r#\"a\""))
        assertFalse(leftOpen("NewspeakNext\nx: 'a\\(b)'"))
        assertFalse(leftOpen("NewspeakNext\nx: \"a\\(b , 'c\\(d)')\"."))
        assertFalse(leftOpen("NewspeakNext\nx: r#\"a\"#"))
        assertFalse(leftOpen("NewspeakNext\nx: \"\"\"\n  a\n  \"\"\""))
    }

    fun testTypingTheClosingQuoteOfAnInterpolatedStringStepsOverIt() {
        myFixture.configureByText("Module.ns", nextMethod.replace("<caret>", "'a\\(x)<caret>'"))
        myFixture.type('\'')
        myFixture.checkResult(nextMethod.replace("<caret>", "'a\\(x)'<caret>"))
    }

    /** Newspeak3 keeps its own strings: a quote typed in one is doubled, `'it''s'`. */
    fun testTypingAQuoteInNewspeak3ClosesTheString() {
        myFixture.configureByText("Module.ns", "x:: <caret>")
        myFixture.type('\'')
        myFixture.checkResult("x:: '<caret>'")
    }

    /**
     * The selection sits inside a line, not spanning it: `CommentByBlockCommentHandler`
     * (`commentRange`) special-cases a selection whose start and end each sit at a line
     * boundary -- true here for `<selection>x</selection>` alone, which fills the whole,
     * newline-less buffer -- by wrapping it as an indented, multi-line block instead of
     * inline, for every language. That is the platform's own behaviour, not this plugin's.
     */
    fun testBlockCommentWrapsTheSelection() {
        myFixture.configureByText("Module.ns", "x <selection>y</selection> z")
        myFixture.performEditorAction(IdeActions.ACTION_COMMENT_BLOCK)
        myFixture.checkResult("x (*y*) z")
    }

    /** The comment-line action writes ns-next's `///`. */
    fun testLineCommentPrefixesTheLine() {
        myFixture.configureByText("Module.ns", "<caret>x\ny")
        myFixture.performEditorAction(IdeActions.ACTION_COMMENT_LINE)
        myFixture.checkResult("///x\ny")
    }

    fun testTodoInALineCommentIsFound() {
        myFixture.configureByText("Module.ns", "/// TODO: finish\nx")
        assertEquals(1, PsiTodoSearchHelper.getInstance(project).findTodoItems(myFixture.file).size)
    }

    /** The TODO index reads the highlighter's tokens, in which a doc comment is one token of its own. */
    fun testTodoInADocCommentIsFound() {
        myFixture.configureByText("Module.ns", "/// Counts.\n/// TODO: finish\nx")
        val search = PsiTodoSearchHelper.getInstance(project)
        assertEquals(1, search.findTodoItems(myFixture.file).size)
        assertEquals(1, search.getTodoItemsCount(myFixture.file))
    }

    fun testTodoInACommentIsFound() {
        myFixture.configureByText("Module.ns", "(* TODO: finish *) x")
        assertEquals(1, PsiTodoSearchHelper.getInstance(project).findTodoItems(myFixture.file).size)
    }

    /**
     * Pins the registration itself, not just the strategy's own logic: the
     * `spellchecker.support` entry moved into the optional `newspeak-spellchecker.xml`
     * (see `plugin.xml`'s `<depends optional="true" ...>`), and only a test against the
     * live extension point catches that move silently dropping it.
     */
    fun testSpellCheckingIsRegisteredForNewspeak() {
        val strategies = LanguageSpellchecking.INSTANCE.allForLanguage(NewspeakLanguage)
        assertTrue(strategies.any { strategy -> strategy is NewspeakSpellcheckingStrategy })
    }
}
