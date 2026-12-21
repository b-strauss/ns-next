package io.github.bstrauss.newspeak.lexer

import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.NewspeakLanguage

/**
 * A token of the Newspeak lexer. [rustKind] is the `ns_syntax::TokenKind`
 * variant this token corresponds to -- what the lexer comparison checks --
 * or null for a token the Rust lexer does not produce.
 */
class NewspeakTokenType(debugName: String, val rustKind: String?) : IElementType(debugName, NewspeakLanguage)

object NewspeakTokenTypes {
    private fun mirrored(kind: String) = NewspeakTokenType(kind, kind)

    @JvmField val IDENTIFIER = mirrored("Identifier")
    /** An identifier the specification reserves (§4.1); the Rust lexer calls it an `Identifier`. */
    @JvmField val RESERVED_WORD = NewspeakTokenType("ReservedWord", "Identifier")
    /**
     * NewspeakNext's `return` (`lex.next.reserved-words`), which the parsing
     * lexer answers as a [RESERVED_WORD]: only the highlighting lexer
     * (`NewspeakHighlightingLexer`) answers this, so that the word is
     * coloured as Newspeak3's `^` is, the statement it begins being the same.
     */
    @JvmField val RETURN = NewspeakTokenType("Return", "Identifier")
    @JvmField val KEYWORD = mirrored("Keyword")
    @JvmField val SETTER_KEYWORD = mirrored("SetterKeyword")
    @JvmField val BINARY_SELECTOR = mirrored("BinarySelector")
    @JvmField val CLASS = mirrored("Class")
    @JvmField val PRIVATE = mirrored("Private")
    @JvmField val PUBLIC = mirrored("Public")
    @JvmField val PROTECTED = mirrored("Protected")
    @JvmField val LEFT_PARENTHESIS = mirrored("LeftParenthesis")
    @JvmField val RIGHT_PARENTHESIS = mirrored("RightParenthesis")
    @JvmField val LEFT_BRACKET = mirrored("LeftBracket")
    @JvmField val RIGHT_BRACKET = mirrored("RightBracket")
    @JvmField val LEFT_BRACE = mirrored("LeftBrace")
    @JvmField val RIGHT_BRACE = mirrored("RightBrace")
    @JvmField val BAR = mirrored("Bar")
    @JvmField val DOUBLE_BAR = mirrored("DoubleBar")
    @JvmField val CARET = mirrored("Caret")
    @JvmField val DOT = mirrored("Dot")
    @JvmField val SEMICOLON = mirrored("Semicolon")
    @JvmField val COLON = mirrored("Colon")
    @JvmField val EQUALS = mirrored("Equals")
    @JvmField val COLON_COLON_EQUALS = mirrored("ColonColonEquals")
    @JvmField val LESS_THAN = mirrored("LessThan")
    @JvmField val GREATER_THAN = mirrored("GreaterThan")
    @JvmField val MIXIN_OPERATOR = mirrored("MixinOperator")
    @JvmField val EVENTUAL_SEND_OPERATOR = mirrored("EventualSendOperator")
    @JvmField val NUMBER = mirrored("Number")
    @JvmField val STRING = mirrored("String")
    /** A NewspeakNext string's opening quote through its first interpolation's `\(` (`lex.next.string.interpolation`). */
    @JvmField val STRING_HEAD = mirrored("StringHead")
    /** An interpolation's closing `)` through the next one's `\(`. */
    @JvmField val STRING_MIDDLE = mirrored("StringMiddle")
    /** The last interpolation's closing `)` through the string's closing quote. */
    @JvmField val STRING_TAIL = mirrored("StringTail")
    /**
     * An interpolation's `\(` in a NewspeakNext string, split off a
     * [STRING_HEAD] or a [STRING_MIDDLE], and its closing `)`, split off a
     * [STRING_MIDDLE] or a [STRING_TAIL]: only the highlighting lexer
     * (`NewspeakHighlightingLexer`) answers them, so that the delimiters
     * take a colour of their own; the parsing lexer keeps each in its
     * string's token, as the Rust lexer does.
     */
    @JvmField val INTERPOLATION_OPENING = NewspeakTokenType("InterpolationOpening", null)
    @JvmField val INTERPOLATION_CLOSING = NewspeakTokenType("InterpolationClosing", null)
    @JvmField val SYMBOL = mirrored("Symbol")
    /** A `(* ... *)` comment, nested ones included. The Rust lexer skips comments. */
    @JvmField val COMMENT = NewspeakTokenType("Comment", null)
    /** A `///` comment, one line of it; consecutive ones are separate tokens here. The Rust lexer skips comments. */
    @JvmField val LINE_COMMENT = NewspeakTokenType("LineComment", null)
    /**
     * A doc comment (`NewspeakDocComments`): a block of two or more `///`
     * lines, the whitespace between them included, as one token. Only the
     * highlighting lexer (`NewspeakHighlightingLexer`) answers it; the
     * parsing lexer answers its lines one by one.
     */
    @JvmField val DOC_COMMENT = NewspeakTokenType("DocComment", null)

    /** `newspeak-spec.pdf` §4.1, as `crates/ns-syntax/src/parser/mod.rs`'s `reserved_words`. */
    val RESERVED_WORDS: Set<String> = setOf("self", "super", "outer", "true", "false", "nil")

    /** NewspeakNext's, the six and `return` (`lex.next.reserved-words`). */
    private val NEXT_RESERVED_WORDS: Set<String> = RESERVED_WORDS + "return"

    /** The words reserved in [dialect], as `crates/ns-syntax/src/parser/mod.rs`'s `reserved_words`. */
    fun reservedWords(dialect: NewspeakDialect): Set<String> =
        if (dialect == NewspeakDialect.NEWSPEAK_NEXT) NEXT_RESERVED_WORDS else RESERVED_WORDS
}
