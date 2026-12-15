package io.github.bstrauss.newspeak.lexer

import com.intellij.lexer.Lexer
import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.file.Files
import java.nio.file.Path

private data class LexedToken(val type: String, val start: Int, val end: Int, val state: Int)

private fun lexFrom(newLexer: () -> Lexer, text: String, start: Int, state: Int): List<LexedToken> {
    val lexer = newLexer()
    lexer.start(text, start, text.length, state)
    val tokens = mutableListOf<LexedToken>()
    while (true) {
        val type = lexer.tokenType ?: break
        tokens.add(LexedToken(type.toString(), lexer.tokenStart, lexer.tokenEnd, lexer.state))
        lexer.advance()
    }
    return tokens
}

/**
 * The editor re-lexes from any token boundary with the state it stored there;
 * doing so must answer exactly the tokens a full lex answers from that point.
 */
fun assertRestartsCorrectly(text: String, context: String, newLexer: () -> Lexer = ::NewspeakLexer) {
    val full = lexFrom(newLexer, text, 0, 0)
    for ((index, token) in full.withIndex()) {
        assertEquals(
            "$context, restarted at ${token.start}",
            full.subList(index, full.size),
            lexFrom(newLexer, text, token.start, token.state),
        )
    }
}

class LexerRestartTest {
    @Test fun restartsAroundTheNegativeLiteralRule() {
        assertRestartsCorrectly("a -1. a-1. (a) -1. 3 - -1. x (*c*)-42", "fixture")
    }

    /**
     * Inside an interpolation a token's state is not the initial one, and a
     * restart there finds the open interpolations again: the tokens after it
     * are a full lex's, a `)` inside them a tail where it closes one.
     */
    @Test fun restartsInsideInterpolations() {
        val text = "NewspeakNext\nx: 'a \\((b) c \\(\"d\\(e)\")'. y: \"\"\"\n  f \\(g\n  (h)) i\n  \"\"\""
        assertRestartsCorrectly(text, "fixture")
        assertRestartsCorrectly(text, "fixture", ::NewspeakHighlightingLexer)
        assertRestartsCorrectly("NewspeakNext\n'\\(x\n/// a\n/// b\n)' /// c\n/// d\n", "doc comments", ::NewspeakHighlightingLexer)
    }

    @Test fun restartsInsideEveryGolden() {
        val goldens = Path.of(System.getProperty("nsNext.repositoryRoot")).resolve("goldens")
        Files.walk(goldens).use { paths ->
            paths.filter { path -> path.toString().endsWith(".ns") }.forEach { path ->
                assertRestartsCorrectly(Files.readString(path), path.toString())
            }
        }
    }
}
