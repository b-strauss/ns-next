package io.github.bstrauss.newspeak.editor

import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * The delimiters of NewspeakNext's string tokens, which the quote handler
 * and spell checking read alike: a string of either quote, a multi-line
 * one in `"""` (`lex.next.string.multi-line`), a raw one after its `r` and
 * `#`s and closed by its quote and as many `#`s (`lex.next.string.raw`),
 * and an interpolated one's head, middles and tail
 * (`lex.next.string.interpolation`).
 */
internal object NewspeakNextStrings {
    /**
     * Where a string's text begins in its token, past the opening
     * delimiter, and what closes it; [raw] when no `\` escapes in it.
     */
    class Delimiters(val contentStart: Int, val closing: String, val raw: Boolean)

    /** The delimiters of a string token's or a head's [text], which begins with its opening. */
    fun openingOf(type: IElementType?, text: CharSequence): Delimiters {
        var prefix = 0
        val raw = type == Types.STRING && text.startsWith(RAW_PREFIX)
        if (raw) {
            prefix = RAW_PREFIX.length
            while (prefix < text.length && text[prefix] == '#') prefix++
        }
        val hashes = "#".repeat(maxOf(prefix - RAW_PREFIX.length, 0))
        val opening = when {
            text.startsWith(MULTI_LINE_QUOTES, prefix) -> MULTI_LINE_QUOTES
            prefix < text.length -> text[prefix].toString()
            else -> ""
        }
        return Delimiters(prefix + opening.length, opening + hashes, raw)
    }

    /**
     * Where the string's text ends in [text] when its [closing] delimiter
     * closes it, after [contentStart] and, unless [raw], not escaped by a
     * `\`; null for a string left open.
     */
    fun closedEnd(text: CharSequence, contentStart: Int, closing: String, raw: Boolean): Int? {
        val end = text.length - closing.length
        if (closing.isEmpty() || end < contentStart || !text.endsWith(closing)) return null
        if (!raw) {
            var backslashes = 0
            while (end - backslashes - 1 >= contentStart && text[end - backslashes - 1] == '\\') backslashes++
            if (backslashes % 2 == 1) return null
        }
        return end
    }

    /**
     * The head of the string whose tail stands after [typesBefore], the
     * tokens before the tail nearest first, or null where none does: the
     * strings interpolated inside it are stepped over, each tail closing
     * one more head.
     */
    fun <Token> headBefore(typesBefore: Sequence<Pair<IElementType?, Token>>): Token? {
        var depth = 0
        for ((type, token) in typesBefore) {
            when (type) {
                Types.STRING_TAIL -> depth++
                Types.STRING_HEAD -> if (depth == 0) return token else depth--
            }
        }
        return null
    }

    const val RAW_PREFIX = "r"
    const val MULTI_LINE_QUOTES = "\"\"\""
    const val INTERPOLATION_OPENING = "\\("
}
