package io.github.bstrauss.newspeak.editor

import com.intellij.codeInsight.editorActions.SimpleTokenSetQuoteHandler
import com.intellij.openapi.editor.highlighter.HighlighterIterator
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import io.github.bstrauss.newspeak.lsp.dialectOf
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * Pairs and steps over the quotes of a string: Newspeak3's `'…'` and
 * `"…"`, and NewspeakNext's strings of either quote, raw ones
 * (`r'…'`, `r#"…"#`) and interpolated ones (`lex.next.string`), whose
 * delimiters `NewspeakNextStrings` reads.
 *
 * An interpolated string is a head, the expression's own tokens and a tail,
 * a middle between two, the highlighter answering each interpolation's
 * `\(` and `)` as tokens of their own: the head opens the string at its
 * quote, the tail closes it with the head's closing delimiter, and neither
 * the head nor a middle, which end before an interpolation's `\(`, is a
 * string left open. A
 * raw string's quote stands after its `r` and `#`s, and its closing quote
 * before as many `#`s. A NewspeakNext string is closed only by its own
 * delimiter that no `\` escapes, so a lone `"""` is a string left open.
 *
 * Typing `"""` leaves the three quotes alone, opening a multi-line string:
 * the second `"` steps over the one the first paired, and the third pairs
 * nothing, since its string's quote stands two characters before it. A
 * closing `"""` in the same place would be refused, which needs its own
 * line (`lex.next.string.multi-line`).
 */
class NewspeakQuoteHandler : SimpleTokenSetQuoteHandler(Types.STRING, Types.STRING_HEAD, Types.STRING_MIDDLE, Types.STRING_TAIL) {
    override fun isOpeningQuote(iterator: HighlighterIterator, offset: Int): Boolean = when (iterator.tokenType) {
        Types.STRING, Types.STRING_HEAD -> offset == iterator.start + rawPrefixLength(iterator)
        else -> false
    }

    override fun isClosingQuote(iterator: HighlighterIterator, offset: Int): Boolean = when (iterator.tokenType) {
        Types.STRING, Types.STRING_TAIL -> {
            val closingQuote = iterator.end - 1 - rawHashes(iterator)
            closingQuote >= iterator.start + rawPrefixLength(iterator) && offset == closingQuote
        }
        else -> false
    }

    override fun isNonClosedLiteral(iterator: HighlighterIterator, chars: CharSequence): Boolean {
        val type = iterator.tokenType
        // A head or a middle ends at an interpolation's `\(`; the tail after it says whether the string is closed.
        if (type == Types.STRING_HEAD || type == Types.STRING_MIDDLE) return false
        if (dialectOf(chars) != NewspeakDialect.NEWSPEAK_NEXT) return super.isNonClosedLiteral(iterator, chars)
        val text = chars.subSequence(iterator.start, iterator.end)
        val delimiters = if (type == Types.STRING_TAIL) {
            val head = headOfTail(iterator) ?: return true
            val opening = NewspeakNextStrings.openingOf(Types.STRING_HEAD, head)
            // The highlighter answers the `)` that closed the interpolation
            // as a token of its own, so the tail's text begins at its start.
            NewspeakNextStrings.Delimiters(0, opening.closing, raw = false)
        } else {
            NewspeakNextStrings.openingOf(type, text)
        }
        return NewspeakNextStrings.closedEnd(text, delimiters.contentStart, delimiters.closing, delimiters.raw) == null
    }

    /**
     * The text of the head the tail at [iterator] closes, found by stepping
     * back over the string's tokens, and the iterator stepped forward again
     * to the tail, as [hasNonClosedLiteral] goes on from there.
     */
    private fun headOfTail(iterator: HighlighterIterator): CharSequence? {
        val chars = iterator.document.charsSequence
        var steps = 0
        val before = generateSequence {
            iterator.retreat()
            steps++
            if (iterator.atEnd()) null else iterator.tokenType to chars.subSequence(iterator.start, iterator.end)
        }
        val head = NewspeakNextStrings.headBefore(before)
        repeat(steps) { iterator.advance() }
        return head
    }

    /**
     * The `r` and `#`s before a raw string's quote, 0 for any other string:
     * only a NewspeakNext raw string's token begins with a letter.
     */
    private fun rawPrefixLength(iterator: HighlighterIterator): Int {
        if (iterator.tokenType != Types.STRING) return 0
        val chars = iterator.document.charsSequence
        if (chars[iterator.start] != 'r') return 0
        var index = iterator.start + 1
        while (index < iterator.end && chars[index] == '#') index++
        return index - iterator.start
    }

    /** The `#`s a raw string's prefix holds, which its closing quote is followed by. */
    private fun rawHashes(iterator: HighlighterIterator): Int = maxOf(rawPrefixLength(iterator) - 1, 0)
}
