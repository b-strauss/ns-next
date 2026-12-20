package io.github.bstrauss.newspeak.editor

import com.intellij.openapi.util.TextRange
import com.intellij.psi.PsiElement
import com.intellij.psi.util.PsiTreeUtil
import com.intellij.spellchecker.inspections.Splitter
import com.intellij.spellchecker.tokenizer.TokenConsumer
import com.intellij.spellchecker.tokenizer.Tokenizer
import com.intellij.testFramework.fixtures.BasePlatformTestCase
import io.github.bstrauss.newspeak.parser.NewspeakParserDefinition

class NewspeakSpellcheckingStrategyTest : BasePlatformTestCase() {
    /** The texts the strategy hands the spell checker for the string tokens of [source], in order. */
    private fun checkedTexts(source: String): List<String> {
        val file = myFixture.configureByText("Module.ns", source)
        val strategy = NewspeakSpellcheckingStrategy()
        val texts = mutableListOf<String>()
        val consumer = object : TokenConsumer() {
            override fun consumeToken(
                element: PsiElement,
                text: String,
                useRename: Boolean,
                offset: Int,
                rangeToCheck: TextRange,
                splitter: Splitter,
            ) {
                texts += rangeToCheck.substring(text)
            }
        }
        val strings = PsiTreeUtil.collectElements(file) { element ->
            element.firstChild == null && element.node.elementType in NewspeakParserDefinition.STRINGS
        }
        for (element in strings) {
            @Suppress("UNCHECKED_CAST")
            (strategy.getTokenizer(element) as Tokenizer<PsiElement>).tokenize(element, consumer)
        }
        return texts
    }

    fun testANewspeakNextStringIsCheckedBetweenItsDelimitersWithItsEscapesRead() {
        val source = """
            NewspeakNext
            class M {} {
              method run {
                'one\ntwo'.
                "head \(a) middle \(b) tail".
                r#"raw\n"#.
                ""${'"'}
                  lines
                  ""${'"'}
              }
            }
        """.trimIndent()
        assertEquals(
            listOf("one\ntwo", "head ", " middle ", " tail", "raw\\n", "\n      lines\n      "),
            checkedTexts(source),
        )
    }

    /** An escape is read as the lexer reads it, and an unterminated tail's last quote, not its head's, is text. */
    fun testOnlyWhatTheLexerReadsAsAnEscapeOrAClosingIsOne() {
        // The tail is left open at the end of the text, so that no line break ends it.
        val source = "NewspeakNext\nclass M {} {\n  method run {\n    '\\u{+41}x'. \"a\\(b)c'"
        assertEquals(listOf("\\u{+41}x", "a", "c'"), checkedTexts(source))
    }

    fun testANewspeak3StringIsCheckedAsItStands() {
        assertEquals(listOf("'one\\ntwo'"), checkedTexts("class M = () (\n  run = ( ^'one\\ntwo' )\n)"))
    }
}
