package io.github.bstrauss.newspeak.lexer

import com.intellij.psi.TokenType
import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.DOC_COMMENT
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.INTERPOLATION_CLOSING
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.INTERPOLATION_OPENING
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.LINE_COMMENT
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.RESERVED_WORD
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.RETURN
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.STRING_HEAD
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.STRING_MIDDLE
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes.STRING_TAIL
import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.file.Files
import java.nio.file.Path

/** Every token the highlighting lexer answers for [text] as (type, text), whitespace included. */
private fun highlightingTokens(text: String): List<Pair<IElementType, String>> {
    val lexer = NewspeakHighlightingLexer()
    lexer.start(text, 0, text.length, 0)
    val tokens = mutableListOf<Pair<IElementType, String>>()
    while (true) {
        val type = lexer.tokenType ?: break
        tokens.add(type to text.substring(lexer.tokenStart, lexer.tokenEnd))
        lexer.advance()
    }
    return tokens
}

/** The comment tokens of [text], as (type, text). */
private fun comments(text: String): List<Pair<IElementType, String>> =
    highlightingTokens(text).filter { (type, _) -> type == DOC_COMMENT || type == LINE_COMMENT }

/**
 * [tokens] with every interpolation's `\\(` joined to the head or middle
 * before it and every `)` to the middle or tail after it, as the parsing
 * lexer answers them: a `)` before a `\\(` is a middle without text, and
 * one before neither a middle nor a tail a tail without text.
 */
private fun joinedInterpolations(tokens: List<Pair<IElementType, String>>): List<Pair<IElementType, String>> {
    val joined = mutableListOf<Pair<IElementType, String>>()
    var closing: String? = null
    for ((type, text) in tokens) {
        val before = closing
        closing = null
        when {
            type == INTERPOLATION_CLOSING -> {
                if (before != null) joined += STRING_TAIL to before
                closing = text
            }
            type == INTERPOLATION_OPENING && before != null -> joined += STRING_MIDDLE to before + text
            type == INTERPOLATION_OPENING -> {
                val (lastType, lastText) = joined.removeLast()
                assertEquals("a `\\(` follows a head or a middle", true, lastType == STRING_HEAD || lastType == STRING_MIDDLE)
                joined += lastType to lastText + text
            }
            before != null && (type == STRING_MIDDLE || type == STRING_TAIL) -> joined += type to before + text
            else -> {
                if (before != null) joined += STRING_TAIL to before
                joined += type to text
            }
        }
    }
    closing?.let { text -> joined += STRING_TAIL to text }
    return joined
}

class NewspeakHighlightingLexerTest {
    /** An interpolation's delimiters are tokens of their own, the string's text left in its head, middle and tail. */
    @Test fun anInterpolationsDelimitersAreSplitOff() {
        assertEquals(
            listOf(
                STRING_HEAD to "'a",
                INTERPOLATION_OPENING to "\\(",
                NewspeakTokenTypes.IDENTIFIER to "b",
                INTERPOLATION_CLOSING to ")",
                STRING_MIDDLE to " c ",
                INTERPOLATION_OPENING to "\\(",
                NewspeakTokenTypes.IDENTIFIER to "d",
                INTERPOLATION_CLOSING to ")",
                INTERPOLATION_OPENING to "\\(",
                NewspeakTokenTypes.IDENTIFIER to "e",
                INTERPOLATION_CLOSING to ")",
                STRING_TAIL to "'",
            ),
            highlightingTokens("NewspeakNext\n'a\\(b) c \\(d)\\(e)'").drop(2),
        )
    }

    /** Joined again, the pieces are the parsing lexer's tokens, a tail or a middle without text among them. */
    @Test fun thePiecesJoinAsTheParsingLexersTokens() {
        for (text in listOf("NewspeakNext\n'a\\(b)\\(c)'", "NewspeakNext\n\"\\(x)", "NewspeakNext\n'\\(x)\\(", "NewspeakNext\nr'\\(x)'")) {
            assertEquals(text, lexAll(text), joinedInterpolations(highlightingTokens(text)))
        }
    }

    /** Every piece restarts, and none but a string's first piece in a state the editor relexes from. */
    @Test fun restartsAtEveryPiece() {
        val text = "NewspeakNext\n'a\\(b) c \\(\"\\(d)\")\\(e)' x\n'\\(1)'"
        assertRestartsCorrectly(text, "fixture", ::NewspeakHighlightingLexer)
        val lexer = NewspeakHighlightingLexer()
        lexer.start(text, 0, text.length, 0)
        while (lexer.tokenType != null) {
            if (lexer.tokenType == INTERPOLATION_OPENING || lexer.tokenType == INTERPOLATION_CLOSING) {
                assertEquals(true, lexer.state > NewspeakHighlightingLexer.MID_LINE)
            }
            lexer.advance()
        }
    }

    /** `return` is reserved only in NewspeakNext, where it begins a return statement. */
    @Test fun newspeakNextsReturnIsAReturn() {
        assertEquals(listOf(RETURN to "return"), highlightingTokens("NewspeakNext\nreturn").filter { (type, _) -> type == RETURN })
        assertEquals(emptyList<Pair<IElementType, String>>(), highlightingTokens("return").filter { (type, _) -> type == RETURN })
    }

    @Test fun aBlockOfTwoLinesIsOneDocComment() {
        assertEquals(
            listOf(DOC_COMMENT to "/// one\n  /// two"),
            comments("class M = () (\n  /// one\n  /// two\n  run = ( ^1 )\n)"),
        )
    }

    @Test fun aBlockOfThreeLinesIsOneDocComment() {
        assertEquals(listOf(DOC_COMMENT to "/// one\n/// two\n///   three"), comments("/// one\n/// two\n///   three\nx"))
    }

    @Test fun aSingleLineStaysALineComment() {
        assertEquals(listOf(LINE_COMMENT to "/// one"), comments("class M = () (\n  /// one\n  run = ( ^1 )\n)"))
    }

    @Test fun aBlankLineOrCodeSplitsABlock() {
        assertEquals(
            listOf(LINE_COMMENT to "/// one", LINE_COMMENT to "/// two"),
            comments("class M = () (\n  /// one\n\n  /// two\n  run = ( ^1 )\n)"),
        )
        assertEquals(
            listOf(LINE_COMMENT to "/// one", LINE_COMMENT to "/// two"),
            comments("class M = () (\n  /// one\n  run = ( ^1 )\n  /// two\n)"),
        )
    }

    @Test fun aTrailingCommentJoinsNoBlock() {
        assertEquals(
            listOf(LINE_COMMENT to "/// remark", DOC_COMMENT to "/// one\n  /// two"),
            comments("class M = () (\n  run = ( ^1 ) /// remark\n  /// one\n  /// two\n  stop = ( ^2 )\n)"),
        )
        assertEquals(
            listOf(LINE_COMMENT to "/// remark", LINE_COMMENT to "/// one"),
            comments("class M = () (\n  run = ( ^1 ) /// remark\n  /// one\n  stop = ( ^2 )\n)"),
        )
    }

    @Test fun aBlockAtTheStartOfTheFileIsOne() {
        assertEquals(listOf(DOC_COMMENT to "/// one\n/// two"), comments("/// one\n/// two\nclass M = () ()"))
    }

    @Test fun aBlockCommentBesideALineIsNone() {
        assertEquals(listOf(LINE_COMMENT to "/// two"), comments("class M = () (\n  (* one *)\n  /// two\n  run = ( ^1 )\n)"))
    }

    @Test fun aBlockAtTheEndOfTheTextEndsWithIt() {
        assertEquals(listOf(DOC_COMMENT to "/// one\r\n/// two"), comments("x\r\n/// one\r\n/// two"))
    }

    /** Where the editor may relex from: only a token with nothing but whitespace before it on its line. */
    @Test fun theStateSaysWhetherATokenStartsItsLine() {
        val text = "  x /// a\n  /// b\ny"
        val lexer = NewspeakHighlightingLexer()
        lexer.start(text, 0, text.length, 0)
        val states = mutableListOf<Pair<String, Int>>()
        while (lexer.tokenType != null) {
            states += text.substring(lexer.tokenStart, lexer.tokenEnd) to lexer.state
            lexer.advance()
        }
        val initial = NewspeakHighlightingLexer.INITIAL
        val midLine = NewspeakHighlightingLexer.MID_LINE
        assertEquals(
            listOf("  " to initial, "x" to initial, " " to midLine, "/// a" to midLine, "\n  " to midLine, "/// b" to initial, "\n" to midLine, "y" to initial),
            states,
        )
    }

    @Test fun restartsAroundBlocks() {
        val text = "/// a\n/// b\nx /// c\n/// d\n\n/// e\n  /// f\n  /// g\ny"
        assertRestartsCorrectly(text, "fixture", ::NewspeakHighlightingLexer)
    }

    /**
     * Over every source of the repository: the tokens restart correctly, and
     * a doc comment, lexed again by the parsing lexer, is its lines and the
     * whitespace between them, NewspeakNext's `return` the parsing
     * lexer's reserved word and an interpolation's delimiters, joined
     * again, the parsing lexer's string tokens -- every other token is the
     * parsing lexer's.
     */
    @Test fun agreesWithTheParsingLexerOverEverySource() {
        val root = Path.of(System.getProperty("nsNext.repositoryRoot"))
        var blocks = 0
        var returns = 0
        var interpolations = 0
        for (directory in listOf("goldens", "crates/ns-runtime/core-library", "benchmarks")) {
            Files.walk(root.resolve(directory)).use { paths ->
                paths.filter { path -> path.toString().endsWith(".ns") }.forEach { path ->
                    val text = Files.readString(path)
                    val highlighted = highlightingTokens(text)
                    interpolations += highlighted.count { (type, _) -> type == INTERPOLATION_OPENING }
                    val expanded = joinedInterpolations(highlighted).flatMap { (type, tokenText) ->
                        if (type == RETURN) {
                            returns += 1
                            return@flatMap listOf(RESERVED_WORD to tokenText)
                        }
                        if (type != DOC_COMMENT) return@flatMap listOf(type to tokenText)
                        blocks += 1
                        val lines = lexAll(tokenText)
                        assertEquals(
                            "$path: a doc comment is `///` lines and one line break between",
                            lines.indices.map { index -> if (index % 2 == 0) LINE_COMMENT else TokenType.WHITE_SPACE },
                            lines.map { (lineType, _) -> lineType },
                        )
                        for ((lineType, lineText) in lines) {
                            if (lineType == TokenType.WHITE_SPACE) assertEquals("$path", 1, lineText.count { it == '\n' })
                        }
                        lines
                    }
                    assertEquals("$path", lexAll(text), expanded)
                }
            }
        }
        assertEquals("the sources hold doc comments", true, blocks > 100)
        assertEquals("the sources hold NewspeakNext's returns", true, returns > 0)
        assertEquals("the sources hold interpolations", true, interpolations > 0)
    }

    /** A restart from every token is quadratic in a file's tokens, so only the goldens, as `LexerRestartTest`. */
    @Test fun restartsInsideEveryGolden() {
        val goldens = Path.of(System.getProperty("nsNext.repositoryRoot")).resolve("goldens")
        Files.walk(goldens).use { paths ->
            paths.filter { path -> path.toString().endsWith(".ns") }.forEach { path ->
                assertRestartsCorrectly(Files.readString(path), path.toString(), ::NewspeakHighlightingLexer)
            }
        }
    }
}
