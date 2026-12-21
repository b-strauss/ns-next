package io.github.bstrauss.newspeak.lexer

import com.intellij.lexer.LexerBase
import com.intellij.psi.TokenType
import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * The lexer the editor colours with: [NewspeakLexer]'s tokens, but a doc
 * comment (`NewspeakDocComments`'s block of two or more `///` lines) as one
 * [Types.DOC_COMMENT] token, from its first line's `///` to the end of its
 * last line's text, NewspeakNext's `return` as a [Types.RETURN], and an
 * interpolation's `\(` and closing `)` split off its string's head, middle
 * or tail as a [Types.INTERPOLATION_OPENING] and a
 * [Types.INTERPOLATION_CLOSING], the string's text left in the head, the
 * middle or the tail.
 *
 * A line's colour depends on the lines around it, and the editor shows the
 * highlighter's colours before any daemon pass, so only a token spanning
 * the block colours it from the first paint. The parsing lexer stays one
 * token a line, since it mirrors the Rust lexer token for token.
 *
 * Whether a `///` starts its line is read from the buffer before it, never
 * from a token this lexer has seen, so a restart at any token answers what
 * a lex from the start does. But a token's type now depends on the text
 * around it, and the editor relexes an edit from a couple of tokens before
 * it, restarting and stopping only at a token in the initial state. So the
 * state says whether a token starts its line ([INITIAL]) or not
 * ([MID_LINE]): an edit just past a `///` line's line break -- the next
 * line's first `///` typed -- relexes from that `///` line, which starts
 * its line, not from the whitespace after it, which does not; and the
 * relex never stops in the middle of a line, whose start decides whether a
 * `///` further on is a remark or a doc comment's line. Inside an
 * interpolation the state is the delegate's own, from 2 up
 * (`NewspeakLexer.stateOf`), so that the relex neither starts nor stops
 * there. A piece split off a string token after its first is a token no
 * lexer can start at, so its state is never [INITIAL] or [MID_LINE]
 * either ([PIECE] outside every interpolation): a start in a state from 2
 * up lexes the buffer from its start up to the offset, as the delegate
 * does for its own such states, here through the pieces.
 */
class NewspeakHighlightingLexer : LexerBase() {
    private val delegate = NewspeakLexer()
    private var buffer: CharSequence = ""
    private var bufferEnd = 0
    private var tokenStart = 0
    private var tokenEnd = 0
    private var currentType: IElementType? = null
    private var state = INITIAL

    /** Whether the delegate has lexed past [tokenEnd], looking for a block's next line. */
    private var delegateAhead = false

    /**
     * The interpolations open at [tokenEnd] when the delegate read ahead:
     * the ones open past a doc comment's first line, which its whitespace
     * and further lines change nothing of.
     */
    private var interpolationsAtTokenEnd: OpenInterpolation? = null

    /** The pieces of the delegate's string token still to answer after the current one. */
    private val pieces = ArrayDeque<Piece>()

    private class Piece(val type: IElementType, val start: Int, val end: Int, val state: Int)

    /**
     * [INITIAL] and [MID_LINE] are ignored: the line's start is read from the
     * buffer, which is what they record. Any other state is the delegate's,
     * the interpolations open at [startOffset], or a [PIECE]'s: both are
     * found again by lexing from the buffer's start up to [startOffset].
     */
    override fun start(buffer: CharSequence, startOffset: Int, endOffset: Int, initialState: Int) {
        this.buffer = buffer
        bufferEnd = endOffset
        pieces.clear()
        if (initialState == INITIAL || initialState == MID_LINE) {
            delegate.start(buffer, startOffset, endOffset, NewspeakLexer.INITIAL)
            locate()
            return
        }
        delegate.start(buffer, 0, endOffset, NewspeakLexer.INITIAL)
        locate()
        while (currentType != null && tokenStart < startOffset) advance()
    }

    override fun getState(): Int = state
    override fun getTokenType(): IElementType? = currentType
    override fun getTokenStart(): Int = tokenStart
    override fun getTokenEnd(): Int = tokenEnd
    override fun getBufferSequence(): CharSequence = buffer
    override fun getBufferEnd(): Int = bufferEnd

    override fun advance() {
        val piece = pieces.removeFirstOrNull()
        if (piece != null) {
            currentType = piece.type
            tokenStart = piece.start
            tokenEnd = piece.end
            state = piece.state
            return
        }
        if (delegateAhead) {
            delegate.resume(buffer, tokenEnd, bufferEnd, interpolationsAtTokenEnd)
        } else {
            delegate.advance()
        }
        locate()
    }

    /** Takes the delegate's token, merged with the lines that follow it when it starts a doc comment. */
    private fun locate() {
        currentType = delegate.tokenType
        tokenStart = delegate.tokenStart
        tokenEnd = delegate.tokenEnd
        delegateAhead = false
        val startsItsLine = startsItsLine(tokenStart)
        state = when {
            delegate.state != NewspeakLexer.INITIAL -> delegate.state
            startsItsLine -> INITIAL
            else -> MID_LINE
        }
        if (currentType == Types.RESERVED_WORD && isReturn(tokenStart, tokenEnd)) currentType = Types.RETURN
        if (currentType == Types.STRING_HEAD || currentType == Types.STRING_MIDDLE || currentType == Types.STRING_TAIL) {
            splitInterpolationDelimiters()
            return
        }
        if (currentType != Types.LINE_COMMENT || !startsItsLine) return
        interpolationsAtTokenEnd = delegate.interpolationsSnapshot()
        delegateAhead = true
        var lines = 1
        while (true) {
            delegate.advance()
            if (delegate.tokenType != TokenType.WHITE_SPACE || lineBreaks(delegate.tokenStart, delegate.tokenEnd) != 1) break
            delegate.advance()
            if (delegate.tokenType != Types.LINE_COMMENT) break
            tokenEnd = delegate.tokenEnd
            lines += 1
        }
        if (lines > 1) currentType = Types.DOC_COMMENT
    }

    /**
     * Answers the string token's `)` that closes the interpolation before
     * it, if any, and queues the rest: the string's text and the `\(` that
     * opens the next interpolation, if any. A middle between `)` and `\(`
     * alone has no text left, and answers none.
     */
    private fun splitInterpolationDelimiters() {
        val type = currentType!!
        val start = tokenStart
        val end = tokenEnd
        val pieceState = if (state == INITIAL || state == MID_LINE) PIECE else state
        val closes = type != Types.STRING_HEAD && buffer[start] == ')'
        val opens = type != Types.STRING_TAIL && end - start >= 2 && buffer[end - 2] == '\\' && buffer[end - 1] == '('
        val textStart = if (closes) start + 1 else start
        val textEnd = if (opens) end - 2 else end
        if (textEnd > textStart) pieces.addLast(Piece(type, textStart, textEnd, pieceState))
        if (opens) pieces.addLast(Piece(Types.INTERPOLATION_OPENING, textEnd, end, pieceState))
        if (closes) {
            currentType = Types.INTERPOLATION_CLOSING
            tokenEnd = start + 1
            return
        }
        // A head answers its text first, in the state it starts in; a head
        // is never all `\(`, since its quote stands before it.
        val first = pieces.removeFirst()
        currentType = first.type
        tokenEnd = first.end
    }

    /** Whether only whitespace stands between the start of its line, or of the text, and [offset]. */
    private fun startsItsLine(offset: Int): Boolean {
        var index = offset - 1
        while (index >= 0) {
            when (buffer[index]) {
                '\n' -> return true
                ' ', '\t', '\r', '\u000C' -> index -= 1
                else -> return false
            }
        }
        return true
    }

    /**
     * Whether the reserved word between [start] and [end] is `return`, which
     * only NewspeakNext reserves, so that its text alone says it is
     * NewspeakNext's return.
     */
    private fun isReturn(start: Int, end: Int): Boolean =
        end - start == RETURN_WORD.length && RETURN_WORD.indices.all { index -> buffer[start + index] == RETURN_WORD[index] }

    private fun lineBreaks(start: Int, end: Int): Int = (start until end).count { index -> buffer[index] == '\n' }

    companion object {
        /** A token with only whitespace before it on its line, or at the text's start: where the editor may relex from. */
        const val INITIAL = 0

        /** A token after something else on its line. */
        const val MID_LINE = 1

        /**
         * A piece split off a string token after its first, outside every
         * interpolation: from 2 up, so that the editor neither restarts nor
         * stops its relex there, and a start in it lexes from the buffer's
         * start. `NewspeakLexer.stateOf` may answer it too, which is safe,
         * since a start in either state does the same.
         */
        const val PIECE = 2

        private const val RETURN_WORD = "return"
    }
}
