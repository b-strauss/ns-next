package io.github.bstrauss.newspeak.editor

import com.intellij.codeInsight.editorActions.SimpleTokenSetQuoteHandler
import com.intellij.openapi.editor.highlighter.HighlighterIterator
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * Pairs and steps over the quotes of a string: Newspeak3's `'…'` and
 * `"…"`, and NewspeakNext's strings of either quote, raw ones
 * (`r'…'`, `r#"…"#`) and interpolated ones (`lex.next.string`).
 *
 * An interpolated string is a head, the expression's own tokens and a tail,
 * a middle between two: the head opens the string at its quote, the tail
 * closes it, and neither the head nor a middle, which end at an
 * interpolation's `\(`, is a string left open. A raw string's quote stands
 * after its `r` and `#`s, and its closing quote before as many `#`s.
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
            closingQuote > iterator.start + rawPrefixLength(iterator) - 1 && offset == closingQuote
        }
        else -> false
    }

    override fun isNonClosedLiteral(iterator: HighlighterIterator, chars: CharSequence): Boolean = when (iterator.tokenType) {
        // A head or a middle ends at an interpolation's `\(`; the tail after it says whether the string is closed.
        Types.STRING_HEAD, Types.STRING_MIDDLE -> false
        else -> {
            val prefix = rawPrefixLength(iterator)
            if (prefix == 0) {
                super.isNonClosedLiteral(iterator, chars)
            } else {
                // A raw string is closed by its own quote and as many `#`s as its prefix holds.
                val closingQuote = iterator.end - 1 - rawHashes(iterator)
                closingQuote <= iterator.start + prefix ||
                    chars[closingQuote] != chars[iterator.start + prefix] ||
                    (closingQuote + 1 until iterator.end).any { index -> chars[index] != '#' }
            }
        }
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
