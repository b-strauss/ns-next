package io.github.bstrauss.newspeak.editor

import com.intellij.lang.ASTNode
import com.intellij.lang.folding.FoldingBuilderEx
import com.intellij.lang.folding.FoldingDescriptor
import com.intellij.openapi.editor.Document
import com.intellij.openapi.editor.FoldingGroup
import com.intellij.openapi.project.DumbAware
import com.intellij.openapi.util.TextRange
import com.intellij.psi.PsiElement
import com.intellij.psi.TokenType
import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.lexer.NewspeakDialect
import io.github.bstrauss.newspeak.lsp.dialectOf
import io.github.bstrauss.newspeak.settings.NewspeakSettings
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/**
 * Shows a method whose body is one line on the line of its header, as
 * IntelliJ's "One-line methods" does for Java: the formatter writes every
 * body on lines of its own (`docs/design/formatting.md`, rule 10), and
 *
 * ```
 *   public size = (
 *     ^size_.
 *   )
 * ```
 *
 * reads as `public size = ( ^size_. )`. Two folds, opened together, laid out
 * as Java's: the first from the spaces before the `(`, when the `(` follows
 * the header on its line, to the statement, shown as ` ( ` (`( ` without
 * them), the second from the statement to the `)` included, shown as ` )`,
 * so that each is as wide as the text it stands for and a click on either
 * bracket or the space beside it opens the method. They start collapsed,
 * and exist only while *Settings | Editor | General | Code Folding |
 * Newspeak | One-line methods* is on. The file is never changed.
 *
 * The platform refuses a fold that partly overlaps one already in the
 * editor, whichever came first -- one restored from the last session, or
 * one that outlived an edit. The server's fold of the method body starts
 * where the first fold does, at those spaces or the `(`, and ends at the
 * `)`, so it contains both folds, and they are never refused.
 *
 * The method is found in the tokens, since the plugin has no Newspeak parser
 * (`NewspeakParserDefinition`): `= (` ending a line, one line of body, and a
 * `)` alone on the next. A class header has the same shape, but its `)` is
 * followed by the instance side's `(`, and a parenthesised slot initializer
 * by its `.`, so a `)` that does not end its line is no method's.
 *
 * A NewspeakNext method has no `=` and its body is in braces
 * (`r[syntax.next.method]`), so there the `{` ending a line that begins
 * with the word `method`, after an access modifier or none, and a pattern
 * between the two, opens it, `public method size {` folding to
 * `public method size { return size_ }`. The lexer cannot tell the word
 * from a name, so a statement sending a keyword message to a local named
 * `method` with a closure of one line is folded too -- shown as its text
 * reads, as any fold is. A class's sides and a closure have no such line.
 */
class NewspeakOneLineMethodFolding : FoldingBuilderEx(), DumbAware {
    override fun buildFoldRegions(root: PsiElement, document: Document, quick: Boolean): Array<FoldingDescriptor> {
        val tokens = root.node.getChildren(null).filter { it.elementType != TokenType.WHITE_SPACE }
        val text = document.charsSequence
        if (!NewspeakSettings.getInstance().state.collapseOneLineMethods) return emptyArray()
        val next = dialectOf(text) == NewspeakDialect.NEWSPEAK_NEXT
        val descriptors = mutableListOf<FoldingDescriptor>()
        for (index in 0 until tokens.size - 1) {
            val method = if (next) {
                if (tokens[index + 1].elementType != Types.LEFT_BRACE || !headsAMethod(tokens, index + 1, text)) continue
                oneLineMethod(tokens, index + 1, text, Types.RIGHT_BRACE, NEXT_BRACKETS)
            } else {
                if (tokens[index].elementType != Types.EQUALS || tokens[index + 1].elementType != Types.LEFT_PARENTHESIS) continue
                oneLineMethod(tokens, index + 1, text, Types.RIGHT_PARENTHESIS, NEWSPEAK3_BRACKETS)
            } ?: continue
            val group = FoldingGroup.newGroup("one-line method")
            descriptors += FoldingDescriptor(method.opening, method.beforeBody, group, method.openingText, true, emptySet())
            descriptors += FoldingDescriptor(method.closing, method.afterBody, group, method.closingText, true, emptySet())
        }
        return descriptors.toTypedArray()
    }

    override fun getPlaceholderText(node: ASTNode): String = when (node.elementType) {
        Types.LEFT_PARENTHESIS -> NEWSPEAK3_BRACKETS.spacedOpening
        Types.LEFT_BRACE -> NEXT_BRACKETS.spacedOpening
        Types.RIGHT_BRACE -> NEXT_BRACKETS.closing
        else -> NEWSPEAK3_BRACKETS.closing
    }

    override fun isCollapsedByDefault(node: ASTNode): Boolean = true

    private class OneLineMethod(
        val opening: ASTNode,
        val closing: ASTNode,
        val beforeBody: TextRange,
        val afterBody: TextRange,
        val openingText: String,
        val closingText: String,
    )

    /** What a dialect's folds show for a body's brackets: [spacedOpening] after a space it hides, [opening] where none stood. */
    private class FoldTexts(bracket: Char, closingBracket: Char) {
        val spacedOpening = " $bracket "
        val opening = "$bracket "
        val closing = " $closingBracket"
    }

    /**
     * Whether the `{` at `tokens[openingIndex]` ends a NewspeakNext method's
     * header: its line begins with `method`, after an access modifier or
     * none, and something -- the pattern -- stands between that and the `{`.
     */
    private fun headsAMethod(tokens: List<ASTNode>, openingIndex: Int, text: CharSequence): Boolean {
        val opening = tokens[openingIndex]
        var first = openingIndex
        while (first > 0 && lineBreaks(text, tokens[first - 1].startOffset, opening.startOffset) == 0) first--
        if (tokens[first].elementType in ACCESS_MODIFIERS) first++
        val word = tokens[first]
        return word.elementType == Types.IDENTIFIER && word.text == METHOD_WORD && first + 1 < openingIndex
    }

    /**
     * The method whose body opens at `tokens[openingIndex]` and closes at a
     * [closingType], when that body is one line and fits folded.
     */
    private fun oneLineMethod(
        tokens: List<ASTNode>,
        openingIndex: Int,
        text: CharSequence,
        closingType: IElementType,
        texts: FoldTexts,
    ): OneLineMethod? {
        val opening = tokens[openingIndex]
        val first = tokens.getOrNull(openingIndex + 1) ?: return null
        if (lineBreaks(text, opening.textRange.endOffset, first.startOffset) != 1) return null
        // The body: every token that starts on the first one's line.
        var closingIndex = openingIndex + 1
        while (closingIndex < tokens.size && lineBreaks(text, first.startOffset, tokens[closingIndex].startOffset) == 0) {
            closingIndex++
        }
        val closing = tokens.getOrNull(closingIndex) ?: return null
        val last = tokens[closingIndex - 1]
        val body = tokens.subList(openingIndex + 1, closingIndex)
        val qualifies = closing.elementType == closingType &&
            lineBreaks(text, last.textRange.endOffset, closing.startOffset) == 1 &&
            lineBreaks(text, first.startOffset, last.textRange.endOffset) == 0 &&
            // A `///` would swallow the `)` shown after it; a comment alone is no statement.
            body.none { it.elementType == Types.LINE_COMMENT } &&
            body.any { it.elementType != Types.COMMENT } &&
            balanced(body) &&
            endsItsLine(tokens.getOrNull(closingIndex + 1), closing, text)
        if (!qualifies) return null
        val lineStart = lineStartOf(text, opening.startOffset)
        val header = text.subSequence(lineStart, opening.textRange.endOffset)
        val statement = text.subSequence(first.startOffset, last.textRange.endOffset)
        val width = columns(header) + 1 + columns(statement) + 2
        if (width > MAXIMUM_WIDTH) return null
        // The spaces between the header and the `(`, which the first fold hides with it -- never the
        // indentation of a `(` that starts its line. The server's fold of the body starts at the same offset.
        var openingStart = opening.startOffset
        while (openingStart > lineStart && (text[openingStart - 1] == ' ' || text[openingStart - 1] == '\t')) openingStart--
        if (openingStart == lineStart) openingStart = opening.startOffset
        return OneLineMethod(
            opening,
            closing,
            TextRange(openingStart, first.startOffset),
            TextRange(last.textRange.endOffset, closing.textRange.endOffset),
            if (openingStart < opening.startOffset) texts.spacedOpening else texts.opening,
            texts.closing,
        )
    }

    /** Whether every bracket the body opens it also closes, so the `)` after it is the method's. */
    private fun balanced(body: List<ASTNode>): Boolean {
        var depth = 0
        for (token in body) {
            when (token.elementType) {
                Types.LEFT_PARENTHESIS, Types.LEFT_BRACKET, Types.LEFT_BRACE -> depth++
                Types.RIGHT_PARENTHESIS, Types.RIGHT_BRACKET, Types.RIGHT_BRACE -> if (--depth < 0) return false
            }
        }
        return depth == 0
    }

    private fun endsItsLine(next: ASTNode?, closing: ASTNode, text: CharSequence): Boolean =
        next == null || lineBreaks(text, closing.textRange.endOffset, next.startOffset) > 0

    /** A document's line breaks are `\n`, whatever the file's are. */
    private fun lineBreaks(text: CharSequence, start: Int, end: Int): Int = (start until end).count { text[it] == '\n' }

    private fun lineStartOf(text: CharSequence, offset: Int): Int {
        var start = offset
        while (start > 0 && text[start - 1] != '\n') start--
        return start
    }

    /** Columns as the formatter counts them, one per code point. */
    private fun columns(text: CharSequence): Int = Character.codePointCount(text, 0, text.length)

    companion object {
        /** The formatter's width (`docs/design/formatting.md`, rule 1): a folded line never shows longer than it. */
        const val MAXIMUM_WIDTH = NewspeakCodeStyle.RIGHT_MARGIN

        private val NEWSPEAK3_BRACKETS = FoldTexts('(', ')')
        private val NEXT_BRACKETS = FoldTexts('{', '}')

        private val ACCESS_MODIFIERS = setOf(Types.PUBLIC, Types.PROTECTED, Types.PRIVATE)

        /** The word that begins every NewspeakNext method (`r[syntax.next.method]`). */
        private const val METHOD_WORD = "method"
    }
}
