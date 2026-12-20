package io.github.bstrauss.newspeak.lexer

import com.intellij.lexer.Lexer
import io.github.bstrauss.newspeak.highlighting.NewspeakEditorHighlighter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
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

/** A token as the platform's highlighter stores it: its type, bounds and whether it may restart there. */
private data class StoredToken(val type: String, val start: Int, val end: Int, val restartable: Boolean)

private fun storedTokens(text: String, start: Int = 0): List<StoredToken> =
    lexFrom(::NewspeakHighlightingLexer, text, start, 0).map { token ->
        StoredToken(token.type, token.start, token.end, token.state == NewspeakHighlightingLexer.INITIAL)
    }

/**
 * The platform's incremental relex of an edit that replaced [oldLength]
 * chars at [offset] of the text [before] was lexed from with
 * [newLength] chars, giving [after] (`LexerEditorHighlighter`'s
 * `incrementalUpdate` over a lexer that is not a `RestartableLexer`): it
 * restarts at the last restartable token at least two tokens before the
 * edit and stops at the first token past the edit whose type, bounds and
 * restartability, shifted by the edit, are a stored token's that may be
 * restarted at, keeping the stored tokens from there on.
 */
private fun relexIncrementally(before: List<StoredToken>, after: String, offset: Int, oldLength: Int, newLength: Int): List<StoredToken> {
    val shift = newLength - oldLength
    val containing = before.indexOfFirst { token -> token.end > offset }.let { index -> if (index < 0) before.size - 1 else index }
    var startIndex = maxOf(0, containing - 2)
    while (startIndex > 0 && !before[startIndex].restartable) startIndex -= 1
    val relexed = mutableListOf<StoredToken>()
    for (token in storedTokens(after, before[startIndex].start)) {
        if (token.start >= offset + newLength && token.restartable) {
            val kept = before.indexOfFirst { stored -> stored.copy(start = stored.start + shift, end = stored.end + shift) == token }
            if (kept >= 0) {
                return before.subList(0, startIndex) + relexed +
                    before.subList(kept, before.size).map { stored -> stored.copy(start = stored.start + shift, end = stored.end + shift) }
            }
        }
        relexed.add(token)
    }
    return before.subList(0, startIndex) + relexed
}

class LexerRestartTest {
    /**
     * An edit of the language id on the first line changes how the whole
     * text is lexed, which no token's stored state tells the platform's
     * incremental relex: it would stop at the line break after the id. The
     * editor's highlighter relexes the whole text when the dialect changes
     * (`NewspeakEditorHighlighter`), and otherwise as the platform does, so
     * that its tokens are a full lex's after every edit, from either dialect
     * into the other and by damaging or completing the id.
     */
    @Test fun relexesTheWholeTextWhenTheFirstLineChangesTheDialect() {
        val body = "\nclass A = (\n  | x = 'a \\(b) c'. y = 0x1F. z ||| w |\n) (\n  f = ( ^x ) g = \"\"\"\n  q \\(r)\n  \"\"\"\n)\n"
        val edits = listOf(
            "Newspeak3" to "NewspeakNext",
            "NewspeakNext" to "Newspeak3",
            "NewspeakNext" to "NewspeakNex",
            "NewspeakNex" to "NewspeakNext",
            "" to "NewspeakNext",
            "NewspeakNext" to "",
            "Newspeak3" to "Newspeak4",
        )
        for ((oldFirstLine, newFirstLine) in edits) {
            val before = oldFirstLine + body
            val after = newFirstLine + body
            val stored = storedTokens(before)
            val incremental = relexIncrementally(stored, after, 0, oldFirstLine.length, newFirstLine.length)
            val changesDialect = NewspeakEditorHighlighter.changesDialect(before, after)
            val relexed = if (changesDialect) storedTokens(after) else incremental
            val context = "'$oldFirstLine' edited to '$newFirstLine'"
            assertEquals(context, storedTokens(after), relexed)
            if (changesDialect) assertNotEquals("$context, relexed incrementally", storedTokens(after), incremental)
        }
    }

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
