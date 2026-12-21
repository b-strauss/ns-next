package io.github.bstrauss.newspeak.highlighting

import com.intellij.lexer.Lexer
import com.intellij.lexer.LexerBase
import com.intellij.openapi.editor.colors.TextAttributesKey
import com.intellij.openapi.fileTypes.SyntaxHighlighter
import com.intellij.openapi.fileTypes.SyntaxHighlighterBase
import com.intellij.openapi.options.colors.AttributesDescriptor
import com.intellij.openapi.options.colors.ColorDescriptor
import com.intellij.openapi.options.colors.ColorSettingsPage
import io.github.bstrauss.newspeak.NewspeakBundle
import io.github.bstrauss.newspeak.NewspeakIcons
import io.github.bstrauss.newspeak.devtool.editor.LINKED_STATEMENT_COLORS
import io.github.bstrauss.newspeak.lexer.NewspeakHighlightingLexer
import com.intellij.psi.tree.IElementType
import javax.swing.Icon

class NewspeakColorSettingsPage : ColorSettingsPage {
    override fun getDisplayName(): String = NewspeakBundle.message("color.settings.display.name")
    override fun getIcon(): Icon = NewspeakIcons.FILE
    /** Newspeak's colours, over a demo text of two modules, each lexed in its own dialect ([TwoModulesLexer]). */
    override fun getHighlighter(): SyntaxHighlighter = object : SyntaxHighlighterBase() {
        private val colours = NewspeakSyntaxHighlighter()

        override fun getHighlightingLexer(): Lexer = TwoModulesLexer()

        override fun getTokenHighlights(tokenType: IElementType?): Array<TextAttributesKey> = colours.getTokenHighlights(tokenType)
    }
    override fun getColorDescriptors(): Array<ColorDescriptor> = ColorDescriptor.EMPTY_ARRAY

    override fun getAttributeDescriptors(): Array<AttributesDescriptor> = arrayOf(
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.keywords.keyword"), NewspeakColors.KEYWORD),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.keywords.reserved"), NewspeakColors.RESERVED_WORD),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.keywords.return"), NewspeakColors.RETURN),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.identifier"), NewspeakColors.IDENTIFIER),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.selectors.keyword"), NewspeakColors.KEYWORD_SELECTOR),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.selectors.setter"), NewspeakColors.SETTER_KEYWORD),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.selectors.binary"), NewspeakColors.BINARY_SELECTOR),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.selectors.angle.brackets"), NewspeakColors.ANGLE_BRACKET),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.operators.assignment"), NewspeakColors.ASSIGNMENT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.literals.number"), NewspeakColors.NUMBER),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.literals.string"), NewspeakColors.STRING),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.literals.string.interpolation"), NewspeakColors.STRING_INTERPOLATION),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.literals.symbol"), NewspeakColors.SYMBOL),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.comment"), NewspeakColors.COMMENT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.doc.comment"), NewspeakColors.DOC_COMMENT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.braces.parentheses"), NewspeakColors.PARENTHESES),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.braces.brackets"), NewspeakColors.BRACKETS),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.braces.braces"), NewspeakColors.BRACES),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.braces.slot.bars"), NewspeakColors.SLOT_BARS),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.punctuation.dot"), NewspeakColors.DOT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.punctuation.semicolon"), NewspeakColors.SEMICOLON),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.bad.character"), NewspeakColors.BAD_CHARACTER),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.parameter"), NewspeakColors.PARAMETER),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.local.variable"), NewspeakColors.LOCAL_VARIABLE),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.slot"), NewspeakColors.SLOT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.immutable.slot"), NewspeakColors.IMMUTABLE_SLOT),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.class"), NewspeakColors.CLASS_NAME),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.method.declaration"), NewspeakColors.METHOD_DECLARATION),
        AttributesDescriptor(NewspeakBundle.lazyMessage("color.settings.semantic.send"), NewspeakColors.SEND),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.1"), LINKED_STATEMENT_COLORS[0]),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.2"), LINKED_STATEMENT_COLORS[1]),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.3"), LINKED_STATEMENT_COLORS[2]),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.4"), LINKED_STATEMENT_COLORS[3]),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.5"), LINKED_STATEMENT_COLORS[4]),
        AttributesDescriptor(NewspeakBundle.lazyMessage("devtool.linked.6"), LINKED_STATEMENT_COLORS[5]),
    )

    override fun getAdditionalHighlightingTagToDescriptorMap(): Map<String, TextAttributesKey> = mapOf(
        "parameter" to NewspeakColors.PARAMETER,
        "local" to NewspeakColors.LOCAL_VARIABLE,
        "slot" to NewspeakColors.SLOT,
        "immutable" to NewspeakColors.IMMUTABLE_SLOT,
        "class" to NewspeakColors.CLASS_NAME,
        "declaration" to NewspeakColors.METHOD_DECLARATION,
        "send" to NewspeakColors.SEND,
        "lazy" to NewspeakColors.KEYWORD,
    )

    /**
     * A module in each dialect, so that every colour of each shows: a
     * Newspeak3 module with its `^`, brackets and parentheses, then, from
     * its line [NEXT_LANGUAGE_ID] on, a NewspeakNext one with its `return`,
     * braces and an interpolated string.
     */
    override fun getDemoText(): String = """
        /// Counts up to a limit.
        /// Reports each step.
        class <class>Counter</class> usingPlatform: <parameter>platform</parameter> = Object <send>new</send> (
          /// A counter. TODO: reset
          | private <slot>count</slot> ::= 0. private <immutable>limit</immutable> = 16rFF. |
        ) (
          public <declaration>increment:</declaration> <parameter>step</parameter> = (
            | <local>next</local> |
            <local>next::</local> <slot>count</slot> <send>+</send> <parameter>step</parameter>.
            <local>next</local> <send>></send> <immutable>limit</immutable> <send>ifTrue:</send> [^nil].
            <slot>count::</slot> <local>next</local>.
            ^self <send>report:</send> #counted <send>with:</send> 'done' <send>and:</send> "!"
          )
          <lazy>lazy</lazy> public <immutable>total</immutable> = <slot>count</slot> <send>*</send> 2.
          private <lazy>lazy</lazy> <slot>cache</slot> ::= <immutable>limit</immutable> <send>printString</send>.
          public <declaration>report:</declaration> <parameter>what</parameter> with: <parameter>text</parameter> and: <parameter>mark</parameter> = ( ^{ <parameter>what</parameter>. <parameter>text</parameter>. <parameter>mark</parameter> } )
        ) : ()

        NewspeakNext
        /// Greets as many times as asked.
        /// Each greeting on a line of its own.
        class <class>Greeter</class> usingPlatform: <parameter>platform</parameter> {
          | private <immutable>transcript</immutable> = <parameter>platform</parameter> <send>transcript</send>. |
        } {
          public method <declaration>greet:</declaration> <parameter>name</parameter> <declaration>times:</declaration> <parameter>count</parameter> {
            1 <send>to:</send> <parameter>count</parameter> <send>do:</send> {:<parameter>index</parameter> |
              <immutable>transcript</immutable> <send>show:</send> 'hello \(<parameter>name</parameter>), \(<parameter>index</parameter>) of \(<parameter>count</parameter>)'; <send>newLine</send>}.
            return [<parameter>name</parameter>. <parameter>count</parameter>]
          }
        } : {}
    """.trimIndent()
}

/** The line that begins the demo text's NewspeakNext module. */
internal const val NEXT_LANGUAGE_ID = "NewspeakNext"

/**
 * The demo text's lexer: the highlighting lexer over the text before the
 * line [NEXT_LANGUAGE_ID], in the dialect that text decides, and again over
 * the rest, from that line, in NewspeakNext. A lexer decides one dialect
 * for its whole buffer, so each module is lexed as a buffer of its own and
 * its tokens are placed in the whole text.
 */
internal class TwoModulesLexer : LexerBase() {
    private val lexer = NewspeakHighlightingLexer()
    private var buffer: CharSequence = ""
    private var bufferEnd = 0
    private var boundary = 0
    private var base = 0

    override fun start(buffer: CharSequence, startOffset: Int, endOffset: Int, initialState: Int) {
        this.buffer = buffer
        bufferEnd = endOffset
        boundary = boundaryOf(buffer, endOffset)
        if (startOffset < boundary) startModule(0, startOffset, initialState) else startModule(boundary, startOffset, initialState)
    }

    private fun startModule(start: Int, offset: Int, state: Int) {
        base = start
        val end = if (start == 0) boundary else bufferEnd
        lexer.start(buffer.subSequence(start, end), offset - start, end - start, state)
    }

    override fun advance() {
        lexer.advance()
        if (lexer.tokenType == null && base == 0 && boundary < bufferEnd) startModule(boundary, boundary, 0)
    }

    override fun getState(): Int = lexer.state
    override fun getTokenType(): IElementType? = lexer.tokenType
    override fun getTokenStart(): Int = base + lexer.tokenStart
    override fun getTokenEnd(): Int = base + lexer.tokenEnd
    override fun getBufferSequence(): CharSequence = buffer
    override fun getBufferEnd(): Int = bufferEnd

    private companion object {
        /** Where the line [NEXT_LANGUAGE_ID] begins, or [end] without one. */
        fun boundaryOf(buffer: CharSequence, end: Int): Int {
            val line = "\n$NEXT_LANGUAGE_ID\n"
            val index = buffer.subSequence(0, end).indexOf(line)
            return if (index < 0) end else index + 1
        }
    }
}
