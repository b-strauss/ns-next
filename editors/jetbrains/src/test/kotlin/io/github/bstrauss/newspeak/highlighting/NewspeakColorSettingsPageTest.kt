package io.github.bstrauss.newspeak.highlighting

import com.intellij.psi.TokenType
import io.github.bstrauss.newspeak.devtool.editor.LINKED_STATEMENT_COLORS
import com.intellij.openapi.editor.colors.TextAttributesKey
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import io.github.bstrauss.newspeak.lexer.assertRestartsCorrectly
import io.github.bstrauss.newspeak.lexer.lexAll
import io.github.bstrauss.newspeak.lsp.dialectOf
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NewspeakColorSettingsPageTest {
    private val page = NewspeakColorSettingsPage()

    private val untagged: String get() = page.getDemoText().replace(Regex("</?[a-z]+>"), "")

    /** The demo text's two modules, the Newspeak3 one and the NewspeakNext one. */
    private val modules: List<String> get() {
        val boundary = untagged.indexOf("\n$NEXT_LANGUAGE_ID\n") + 1
        return listOf(untagged.substring(0, boundary), untagged.substring(boundary))
    }

    /** Every token the page's lexer answers, as (keys, text). */
    private fun highlighted(): List<Pair<List<TextAttributesKey>, String>> {
        val text = untagged
        val lexer = page.highlighter.highlightingLexer
        lexer.start(text, 0, text.length, 0)
        val tokens = mutableListOf<Pair<List<TextAttributesKey>, String>>()
        while (true) {
            val type = lexer.tokenType ?: break
            tokens += page.highlighter.getTokenHighlights(type).toList() to text.substring(lexer.tokenStart, lexer.tokenEnd)
            lexer.advance()
        }
        return tokens
    }

    @Test fun theDemoTextHasNoBadCharacter() {
        for (module in modules) assertTrue(lexAll(module).none { (type, _) -> type == TokenType.BAD_CHARACTER })
    }

    /** One module in each dialect: Newspeak3's with its `^`, NewspeakNext's with its `return`. */
    @Test fun theDemoTextHasAModuleInEachDialect() {
        val (newspeak3, next) = modules
        assertEquals(NewspeakDialect.NEWSPEAK3, dialectOf(newspeak3))
        assertEquals(NewspeakDialect.NEWSPEAK_NEXT, dialectOf(next))
        val returns = highlighted().filter { (keys, _) -> NewspeakColors.RETURN in keys }.map { (_, text) -> text }
        assertEquals(listOf("^", "^", "^", "return"), returns)
    }

    /** The page's lexer answers each module's tokens as a lexer of that module alone does, placed in the whole text. */
    @Test fun eachModuleIsLexedInItsOwnDialect() {
        val (newspeak3, next) = modules
        fun alone(text: String): List<Pair<List<TextAttributesKey>, String>> {
            val lexer = NewspeakSyntaxHighlighter().highlightingLexer
            lexer.start(text, 0, text.length, 0)
            val tokens = mutableListOf<Pair<List<TextAttributesKey>, String>>()
            while (true) {
                val type = lexer.tokenType ?: break
                tokens += page.highlighter.getTokenHighlights(type).toList() to text.substring(lexer.tokenStart, lexer.tokenEnd)
                lexer.advance()
            }
            return tokens
        }
        assertEquals(alone(newspeak3) + alone(next), highlighted())
        assertRestartsCorrectly(untagged, "demo text", ::TwoModulesLexer)
    }

    /** Every colour shows in the demo text, but the bad character's, which it holds none of. */
    @Test fun everyColourShows() {
        val shown = highlighted().flatMap { (keys, _) -> keys }.toSet() + page.getAdditionalHighlightingTagToDescriptorMap().values
        assertEquals(NewspeakColors.ALL.toSet() - NewspeakColors.BAD_CHARACTER, shown)
    }

    @Test fun everyTagInTheDemoTextIsKnown() {
        val tags = Regex("<([a-z]+)>").findAll(page.getDemoText()).map { match -> match.groupValues[1] }.toSet()
        assertEquals(page.getAdditionalHighlightingTagToDescriptorMap().keys, tags)
    }

    /** The page shows a doc comment's colour only where its highlighter merges a block. */
    @Test fun theDemoTextHasADocComment() {
        val text = page.getDemoText().replace(Regex("</?[a-z]+>"), "")
        val lexer = page.highlighter.highlightingLexer
        lexer.start(text, 0, text.length, 0)
        var docComments = 0
        while (true) {
            val type = lexer.tokenType ?: break
            if (NewspeakColors.DOC_COMMENT in page.highlighter.getTokenHighlights(type)) docComments += 1
            lexer.advance()
        }
        assertEquals("one in each module", 2, docComments)
    }

    /** An interpolation's delimiters fall back on the valid escape colour, as `\(` begins with the escape character. */
    @Test fun theInterpolationsColourFallsBackOnTheEscapeColour() {
        assertEquals(
            com.intellij.openapi.editor.DefaultLanguageHighlighterColors.VALID_STRING_ESCAPE,
            NewspeakColors.STRING_INTERPOLATION.fallbackAttributeKey,
        )
    }

    /** The page shows the interpolation's colour only where its highlighter splits the delimiters off. */
    @Test fun theDemoTextHasAnInterpolation() {
        val text = page.getDemoText().replace(Regex("</?[a-z]+>"), "")
        val lexer = page.highlighter.highlightingLexer
        lexer.start(text, 0, text.length, 0)
        val delimiters = mutableListOf<String>()
        while (true) {
            val type = lexer.tokenType ?: break
            if (NewspeakColors.STRING_INTERPOLATION in page.highlighter.getTokenHighlights(type)) {
                delimiters += text.substring(lexer.tokenStart, lexer.tokenEnd)
            }
            lexer.advance()
        }
        assertEquals(listOf("\\(", ")", "\\(", ")", "\\(", ")"), delimiters)
    }

    @Test fun everyKeyHasADescriptor() {
        val described = page.getAttributeDescriptors().map { descriptor -> descriptor.key }.toSet()
        assertEquals((NewspeakColors.ALL + LINKED_STATEMENT_COLORS).toSet(), described)
    }
}
