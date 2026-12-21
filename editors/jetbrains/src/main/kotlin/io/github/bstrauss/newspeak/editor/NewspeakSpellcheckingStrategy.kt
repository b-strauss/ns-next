package io.github.bstrauss.newspeak.editor

import com.intellij.openapi.util.TextRange
import com.intellij.psi.PsiComment
import com.intellij.psi.PsiElement
import com.intellij.psi.PsiFile
import com.intellij.psi.util.CachedValueProvider
import com.intellij.psi.util.CachedValuesManager
import com.intellij.spellchecker.inspections.PlainTextSplitter
import com.intellij.spellchecker.tokenizer.EscapeSequenceTokenizer
import com.intellij.spellchecker.tokenizer.SpellcheckingStrategy
import com.intellij.spellchecker.tokenizer.TokenConsumer
import com.intellij.spellchecker.tokenizer.Tokenizer
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import io.github.bstrauss.newspeak.lsp.dialectOf
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * Spell checking in comments and strings, and nowhere else: identifiers are
 * code. A Newspeak3 string is checked as it stands, having no escapes; a
 * NewspeakNext string ([NewspeakNextStringTokenizer]) -- its pieces around
 * an interpolation each on its own -- only between its delimiters, with its
 * escapes read, so that `'one\ntwo'` is the words `one` and `two`.
 */
class NewspeakSpellcheckingStrategy : SpellcheckingStrategy() {
    override fun getTokenizer(element: PsiElement): Tokenizer<*> {
        if (element is PsiComment) return SpellcheckingStrategy.TEXT_TOKENIZER
        val type = element.node?.elementType
        return when {
            type !in STRINGS -> SpellcheckingStrategy.EMPTY_TOKENIZER
            dialectOfFile(element.containingFile) == NewspeakDialect.NEWSPEAK_NEXT -> NewspeakNextStringTokenizer
            else -> SpellcheckingStrategy.TEXT_TOKENIZER
        }
    }

    private companion object {
        val STRINGS = setOf(Types.STRING, Types.STRING_HEAD, Types.STRING_MIDDLE, Types.STRING_TAIL)

        /** The file's dialect, read once per change of it: the inspection asks for every string. */
        fun dialectOfFile(file: PsiFile?): NewspeakDialect {
            if (file == null) return NewspeakDialect.NEWSPEAK3
            return CachedValuesManager.getCachedValue(file) {
                CachedValueProvider.Result.create(dialectOf(file.viewProvider.contents), file)
            }
        }
    }
}

/**
 * A NewspeakNext string's piece, its text between its delimiters
 * ([contentOf]), its escapes read (`lex.next.string.escape`), a
 * continuation (`lex.next.string.continuation`) dropped, and a raw string's
 * text as it stands (`lex.next.string.raw`).
 */
internal object NewspeakNextStringTokenizer : EscapeSequenceTokenizer<PsiElement>() {
    override fun tokenize(element: PsiElement, consumer: TokenConsumer) {
        val text = element.text
        val type = element.node.elementType
        val content = contentOf(element)
        if (content.isEmpty) return
        if (type == Types.STRING && text.startsWith(NewspeakNextStrings.RAW_PREFIX)) {
            consumer.consumeToken(element, text, false, 0, content, PlainTextSplitter.getInstance())
            return
        }
        val unescaped = StringBuilder()
        val offsets = IntArray(content.length + 1)
        var index = content.startOffset
        while (index < content.endOffset) {
            val unescapedStart = unescaped.length
            val length = escapeAt(text, index, content.endOffset, unescaped)
            if (length == 0) unescaped.append(text[index])
            // Every character read, both halves of a surrogate pair an escape names included, maps to where it was written.
            for (written in unescapedStart until unescaped.length) offsets[written] = index - content.startOffset
            index += maxOf(length, 1)
        }
        offsets[unescaped.length] = content.length
        processTextWithOffsets(element, consumer, unescaped, offsets, content.startOffset)
    }

    /**
     * The range of [element]'s text, a string token, between its delimiters
     * (`NewspeakNextStrings`): past its opening quote or quotes, or the `)`
     * that closed an interpolation, and before its closing delimiter -- a
     * tail's its head's -- or an interpolation's `\(`. A string left open
     * runs to its end.
     */
    fun contentOf(element: PsiElement): TextRange {
        val text = element.text
        val type = element.node.elementType
        val start: Int
        val end: Int
        when (type) {
            Types.STRING_HEAD, Types.STRING_MIDDLE -> {
                start = if (type == Types.STRING_HEAD) NewspeakNextStrings.openingOf(type, text).contentStart else 1
                val opening = NewspeakNextStrings.INTERPOLATION_OPENING
                end = text.length - (if (text.endsWith(opening)) opening.length else 0)
            }
            Types.STRING_TAIL -> {
                start = 1
                val before = generateSequence(element.prevSibling) { sibling -> sibling.prevSibling }
                    .map { sibling -> sibling.node.elementType to sibling }
                val closing = NewspeakNextStrings.headBefore(before)
                    ?.let { head -> NewspeakNextStrings.openingOf(Types.STRING_HEAD, head.text).closing }
                end = closing?.let { NewspeakNextStrings.closedEnd(text, start, it, raw = false) } ?: text.length
            }
            else -> {
                val delimiters = NewspeakNextStrings.openingOf(type, text)
                start = delimiters.contentStart
                end = NewspeakNextStrings.closedEnd(text, start, delimiters.closing, delimiters.raw) ?: text.length
            }
        }
        val clampedStart = minOf(start, text.length)
        return TextRange(clampedStart, maxOf(clampedStart, end))
    }

    /**
     * Reads the escape or continuation at [index] of [text] into [unescaped],
     * answering the characters it takes, 0 where none stands -- a `\` that
     * begins neither is a character as any other.
     */
    private fun escapeAt(text: String, index: Int, end: Int, unescaped: StringBuilder): Int {
        if (text[index] != '\\' || index + 1 >= end) return 0
        val letter = text[index + 1]
        SIMPLE_ESCAPES[letter]?.let { character ->
            unescaped.append(character)
            return 2
        }
        if (letter == 'u' && index + 2 < end && text[index + 2] == '{') {
            val closing = text.indexOf('}', index + 3)
            val digits = if (closing in (index + 3) until end) text.substring(index + 3, closing) else return 0
            // One to six hexadecimal digits and nothing else: no sign, as the lexer reads them.
            if (digits.isEmpty() || digits.length > MAXIMUM_ESCAPE_DIGITS || !digits.all { digit -> digit in HEXADECIMAL_DIGITS }) return 0
            val codePoint = digits.toInt(HEXADECIMAL)
            if (!Character.isValidCodePoint(codePoint)) return 0
            unescaped.appendCodePoint(codePoint)
            return closing + 1 - index
        }
        // A continuation: the `\`, spaces and tabs, and the line break the string goes on after.
        var lineBreak = index + 1
        while (lineBreak < end && (text[lineBreak] == ' ' || text[lineBreak] == '\t')) lineBreak++
        return when {
            lineBreak < end && text[lineBreak] == '\r' && lineBreak + 1 < end && text[lineBreak + 1] == '\n' -> lineBreak + 2 - index
            lineBreak < end && (text[lineBreak] == '\n' || text[lineBreak] == '\r') -> lineBreak + 1 - index
            else -> 0
        }
    }

    private const val HEXADECIMAL_DIGITS = "0123456789abcdefABCDEF"
    private const val HEXADECIMAL = 16
    private const val MAXIMUM_ESCAPE_DIGITS = 6
    private val SIMPLE_ESCAPES = mapOf('n' to '\n', 't' to '\t', 'r' to '\r', '0' to '\u0000', '\\' to '\\', '\'' to '\'', '"' to '"')
}
