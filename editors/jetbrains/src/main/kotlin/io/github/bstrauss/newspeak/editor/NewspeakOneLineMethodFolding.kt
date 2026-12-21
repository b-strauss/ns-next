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
 * (`r[syntax.next.method]`): `public method size {` folds to
 * `public method size { return size_ }`. The word `method` is also a name,
 * so the braces are followed in one pass over the tokens ([methodBodies]):
 * a member begins with `method` only directly in a side of a class or of
 * an object literal, never in a method body, a closure or a class's
 * header, where a local named `method` stands.
 *
 * Every step is linear in the tokens: each token's lines are counted once
 * ([TokenLines]), and a body is the one line after its opening's, so no
 * line is read for two methods.
 */
class NewspeakOneLineMethodFolding : FoldingBuilderEx(), DumbAware {
    override fun buildFoldRegions(root: PsiElement, document: Document, quick: Boolean): Array<FoldingDescriptor> {
        val tokens = root.node.getChildren(null).filter { it.elementType != TokenType.WHITE_SPACE }
        val text = document.charsSequence
        if (!NewspeakSettings.getInstance().state.collapseOneLineMethods) return emptyArray()
        val lines = TokenLines(tokens, text)
        val methods = if (dialectOf(text) == NewspeakDialect.NEWSPEAK_NEXT) {
            methodBodies(tokens).mapNotNull { opening ->
                oneLineMethod(tokens, opening, text, lines, Types.RIGHT_BRACE, NEXT_BRACKETS)
            }
        } else {
            (0 until tokens.size - 1).mapNotNull { index ->
                if (tokens[index].elementType != Types.EQUALS || tokens[index + 1].elementType != Types.LEFT_PARENTHESIS) {
                    null
                } else {
                    oneLineMethod(tokens, index + 1, text, lines, Types.RIGHT_PARENTHESIS, NEWSPEAK3_BRACKETS)
                }
            }
        }
        val descriptors = mutableListOf<FoldingDescriptor>()
        for (method in methods) {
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
     * The line each token starts and ends on, counted in one walk over the
     * text: a document's line breaks are `\n`, whatever the file's are.
     */
    private class TokenLines(tokens: List<ASTNode>, text: CharSequence) {
        val start = IntArray(tokens.size)
        val end = IntArray(tokens.size)

        init {
            var line = 0
            var position = 0
            for ((index, token) in tokens.withIndex()) {
                while (position < token.startOffset) if (text[position++] == '\n') line++
                start[index] = line
                while (position < token.textRange.endOffset) if (text[position++] == '\n') line++
                end[index] = line
            }
        }
    }

    /** Where a NewspeakNext token stands: what its braces open, and so what a `method` there begins. */
    private enum class Context {
        /** Outside every brace, where the module's class is declared. */
        TOP,

        /** The instance or class side of a class or an object literal, whose members are directly in it. */
        SIDE,

        /** A method body, a closure, a class's header or a type in braces: statements and expressions, no member. */
        STATEMENTS,
    }

    /**
     * A class declaration or an object literal whose class body is being
     * read: the groups of its body opened so far -- the header, the
     * instance side, the class side after `:` -- and the parentheses open in
     * its clauses, inside which a `{` is a closure.
     */
    private class Declaration(
        /**
         * Whether the declaration is a member of a side, after which the
         * side's next member begins; an object literal is an expression.
         */
        val member: Boolean,
    ) {
        var groups = 0
        var parentheses = 0
        var classSide = false
    }

    /** An open brace, or the text outside every brace, as [methodBodies] reads it. */
    private class Frame(val context: Context, val methodBody: Boolean = false) {
        /**
         * Whether the member being read has had only access modifiers, or
         * nothing, so far: only there does `method` or `class` begin it. A
         * member begins at a side's start, after a member's `.` at the
         * side's own level, a method body's `}` or a nested class's body.
         */
        var memberStart = true

        /** The parentheses and brackets open in the member, inside which a `.` ends no member. */
        var openBrackets = 0

        /** The angle brackets open in a slot's type, before its `=` or `::=`. */
        var typeAngleDepth = 0

        /** Whether the member's initializer, past its `=` or `::=`, is being read, where `<` and `>` are sends. */
        var inInitializer = false

        /** Whether a member began with `method`, whose body is the next `{` outside the pattern's types. */
        var pendingMethod = false
        var patternTokens = 0
        var angleDepth = 0

        var declaration: Declaration? = null

        /** Begins the next member, at the side's own level. */
        fun beginMember() {
            memberStart = true
            openBrackets = 0
            typeAngleDepth = 0
            inInitializer = false
        }
    }

    /**
     * The indices of the `{` tokens that open a NewspeakNext method's body,
     * in one pass: a stack of the open braces, each of a [Context], and a
     * member read as beginning with `method` only directly in a side. A
     * side is opened by a class declaration's or an object literal's class
     * body -- `class`, or `object` before `{` or `extends`
     * (`r[syntax.next.object-literal]`), then the header, the instance side
     * and after `:` the class side. The pattern's types may hold braces, a
     * block type's, so the body is the first `{` outside its angle brackets.
     */
    private fun methodBodies(allTokens: List<ASTNode>): List<Int> {
        val bodies = mutableListOf<Int>()
        val stack = ArrayDeque<Frame>()
        stack.addLast(Frame(Context.TOP))
        val significant = allTokens.indices.filter { index -> allTokens[index].elementType !in COMMENTS }
        fun pop() {
            if (stack.size == 1) return
            val popped = stack.removeLast()
            val parent = stack.last()
            if (popped.methodBody) parent.beginMember()
            val declaration = parent.declaration
            if (declaration != null && declaration.groups == CLASS_BODY_GROUPS) {
                parent.declaration = null
                if (declaration.member) parent.beginMember()
            }
        }
        for ((position, index) in significant.withIndex()) {
            val token = allTokens[index]
            val type = token.elementType
            val frame = stack.last()
            val declaration = frame.declaration
            if (declaration != null) {
                if (declaration.groups == 2 && !declaration.classSide && type == Types.COLON) {
                    declaration.classSide = true
                    continue
                }
                // After the instance side only a `:` and the class side's `{` go on with the class body.
                val ended = declaration.groups == 2 && (!declaration.classSide || type != Types.LEFT_BRACE)
                if (!ended) {
                    when (type) {
                        Types.LEFT_PARENTHESIS -> declaration.parentheses++
                        Types.RIGHT_PARENTHESIS -> if (declaration.parentheses > 0) declaration.parentheses--
                        Types.LEFT_BRACE -> if (declaration.parentheses > 0) {
                            stack.addLast(Frame(Context.STATEMENTS))
                        } else {
                            declaration.groups++
                            stack.addLast(Frame(if (declaration.groups == 1) Context.STATEMENTS else Context.SIDE))
                        }
                        Types.RIGHT_BRACE -> pop()
                    }
                    continue
                }
                frame.declaration = null
                if (declaration.member) frame.beginMember()
            }
            if (type == Types.RIGHT_BRACE) {
                pop()
                continue
            }
            if (type == Types.LEFT_BRACE) {
                if (frame.pendingMethod && frame.angleDepth == 0) {
                    frame.pendingMethod = false
                    bodies += index
                    stack.addLast(Frame(Context.STATEMENTS, methodBody = true))
                } else {
                    stack.addLast(Frame(Context.STATEMENTS))
                }
                continue
            }
            if (frame.pendingMethod) {
                // The pattern's first token is its selector, which may be `<` or `>` itself.
                if (frame.patternTokens > 0) {
                    when {
                        type == Types.LESS_THAN -> frame.angleDepth++
                        type == Types.GREATER_THAN -> frame.angleDepth = maxOf(frame.angleDepth - 1, 0)
                        type == Types.BINARY_SELECTOR && token.text.all { character -> character == '>' } ->
                            frame.angleDepth = maxOf(frame.angleDepth - token.textLength, 0)
                    }
                }
                frame.patternTokens++
                continue
            }
            val nextToken = significant.getOrNull(position + 1)?.let { next -> allTokens[next] }
            if (type == Types.IDENTIFIER && token.text == OBJECT_WORD && nextToken != null &&
                (nextToken.elementType == Types.LEFT_BRACE || nextToken.elementType == Types.IDENTIFIER && nextToken.text == EXTENDS_WORD)
            ) {
                frame.declaration = Declaration(member = false)
                frame.memberStart = false
                continue
            }
            when (frame.context) {
                Context.TOP -> if (type == Types.CLASS) frame.declaration = Declaration(member = true)
                Context.SIDE -> readSideToken(frame, token)
                Context.STATEMENTS -> Unit
            }
        }
        return bodies
    }

    /**
     * A token directly in a side, outside a pending method's pattern and a
     * declaration's head: a member begins with `method` or `class` only
     * where nothing but access modifiers stands before it -- `lazy method`
     * is a lazy slot named `method` -- and ends at a `.` at the side's own
     * level, outside the parentheses and brackets of its initializer and the
     * angle brackets of its type.
     */
    private fun readSideToken(frame: Frame, token: ASTNode) {
        val type = token.elementType
        when (type) {
            Types.LEFT_PARENTHESIS, Types.LEFT_BRACKET -> frame.openBrackets++
            Types.RIGHT_PARENTHESIS, Types.RIGHT_BRACKET -> frame.openBrackets = maxOf(frame.openBrackets - 1, 0)
        }
        if (!frame.inInitializer && frame.openBrackets == 0) {
            when (type) {
                Types.LESS_THAN -> frame.typeAngleDepth++
                Types.GREATER_THAN -> frame.typeAngleDepth = maxOf(frame.typeAngleDepth - 1, 0)
                Types.BINARY_SELECTOR -> if (token.text.all { character -> character == '>' }) {
                    frame.typeAngleDepth = maxOf(frame.typeAngleDepth - token.textLength, 0)
                }
                Types.EQUALS, Types.COLON_COLON_EQUALS -> if (frame.typeAngleDepth == 0) frame.inInitializer = true
            }
        }
        when {
            type == Types.DOT -> if (frame.openBrackets == 0 && frame.typeAngleDepth == 0) frame.beginMember()
            !frame.memberStart -> Unit
            type in ACCESS_MODIFIERS -> Unit
            type == Types.CLASS -> {
                frame.declaration = Declaration(member = true)
                frame.memberStart = false
            }
            type == Types.IDENTIFIER && token.text == METHOD_WORD -> {
                frame.pendingMethod = true
                frame.patternTokens = 0
                frame.angleDepth = 0
                frame.memberStart = false
            }
            else -> frame.memberStart = false
        }
    }

    /**
     * The method whose body opens at `tokens[openingIndex]` and closes at a
     * [closingType], when that body is one line and fits folded.
     */
    private fun oneLineMethod(
        tokens: List<ASTNode>,
        openingIndex: Int,
        text: CharSequence,
        lines: TokenLines,
        closingType: IElementType,
        texts: FoldTexts,
    ): OneLineMethod? {
        val opening = tokens[openingIndex]
        val firstIndex = openingIndex + 1
        val first = tokens.getOrNull(firstIndex) ?: return null
        if (lines.start[firstIndex] - lines.end[openingIndex] != 1) return null
        // The body: every token that starts on the first one's line.
        var closingIndex = firstIndex
        while (closingIndex < tokens.size && lines.start[closingIndex] == lines.start[firstIndex]) closingIndex++
        val closing = tokens.getOrNull(closingIndex) ?: return null
        val lastIndex = closingIndex - 1
        val last = tokens[lastIndex]
        val body = tokens.subList(firstIndex, closingIndex)
        val next = closingIndex + 1
        val qualifies = closing.elementType == closingType &&
            lines.start[closingIndex] - lines.end[lastIndex] == 1 &&
            lines.end[lastIndex] == lines.start[firstIndex] &&
            // A `///` would swallow the `)` shown after it; a comment alone is no statement.
            body.none { it.elementType == Types.LINE_COMMENT } &&
            body.any { it.elementType != Types.COMMENT } &&
            balanced(body) &&
            (next >= tokens.size || lines.start[next] > lines.end[closingIndex])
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

        private val COMMENTS = setOf(Types.COMMENT, Types.LINE_COMMENT)

        /** A class body's groups: its header, its instance side and its class side (`r[syntax.next.class-body]`). */
        private const val CLASS_BODY_GROUPS = 3

        /** The word that begins every NewspeakNext method (`r[syntax.next.method]`). */
        private const val METHOD_WORD = "method"
        private const val OBJECT_WORD = "object"
        private const val EXTENDS_WORD = "extends"
    }
}
