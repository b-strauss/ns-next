package io.github.bstrauss.newspeak.lexer

import com.intellij.lexer.LexerBase
import com.intellij.psi.TokenType
import com.intellij.psi.tree.IElementType
import io.github.bstrauss.newspeak.lexer.NewspeakTokenTypes as Types

/** `ns_syntax::ast::Dialect`: the dialect a module is written in, by its language id. */
enum class NewspeakDialect(val languageId: String) {
    NEWSPEAK3("Newspeak3"),
    NEWSPEAK_NEXT("NewspeakNext"),
}

/**
 * `OpenInterpolation`: an interpolation whose `\(` has been read and whose
 * closing `)` has not (`lex.next.string.interpolation`) -- the quote of
 * its one-line string, null for a multi-line string, how many of the
 * expression's own `(` are open, so that only a `)` none of them takes
 * closes it, and the interpolation it is nested in, [outer].
 *
 * The open interpolations are this immutable list, the innermost first:
 * counting a parenthesis makes a new innermost frame sharing the outer
 * ones, so that keeping the interpolations open at a token, as the
 * highlighting lexer does where it reads ahead, takes one step at any
 * depth, never a copy of them.
 */
internal class OpenInterpolation(val quote: Char?, val parentheses: Int, val outer: OpenInterpolation?) {
    /**
     * The hash of this interpolation and every one it is nested in,
     * computed once from [outer]'s, so that the state takes one step
     * whatever the depth (`NewspeakLexer.stateOf`).
     */
    val hash: Int = 31 * (31 * (outer?.hash ?: 0) + (quote?.code ?: 0)) + parentheses

    /** This interpolation with [count] of its expression's `(` open. */
    fun withParentheses(count: Int) = OpenInterpolation(quote, count, outer)
}

/**
 * The Newspeak lexer, mirroring `crates/ns-syntax/src/lexer.rs` function by
 * function; read the two side by side. The differences, and why, are in
 * `docs/design/editor-support.md` and the plan that built this. The lexer
 * comparison test holds the two to the same tokens over every module in the
 * repository.
 */
class NewspeakLexer : LexerBase() {
    private var buffer: CharSequence = ""
    private var bufferEnd = 0
    private var tokenStart = 0
    private var tokenEnd = 0
    private var currentType: IElementType? = null
    private var position = 0

    /**
     * The innermost interpolation open at the cursor, the others reached
     * through it: a stack, not the call stack, as the Rust lexer's, so that
     * an interpolation nested as deep as the text likes costs no stack.
     */
    private var innermost: OpenInterpolation? = null

    /** The state at [tokenStart], [stateOf] the interpolations open there. */
    private var tokenState = INITIAL

    /** The dialect the buffer is lexed in, decided before its first token ([readDialect]). */
    var dialect = NewspeakDialect.NEWSPEAK3
        private set

    /** The buffer [dialect] was read from, and its length then. */
    private var dialectBuffer: CharSequence? = null
    private var dialectBufferLength = -1

    /**
     * A state other than [INITIAL] stands for interpolations open at
     * [startOffset], which no `Int` can hold whole, so they are found again
     * by lexing the buffer from its start up to [startOffset]. The editor
     * restarts at a token in the initial state wherever it can, so this
     * happens only where no such token stands before the offset it needs.
     */
    override fun start(buffer: CharSequence, startOffset: Int, endOffset: Int, initialState: Int) {
        readBuffer(buffer, endOffset)
        innermost = null
        tokenEnd = 0
        if (initialState != INITIAL) {
            while (tokenEnd < startOffset) {
                advance()
                if (currentType == null) break
            }
        }
        tokenEnd = startOffset
        advance()
    }

    /**
     * Restarts at [startOffset] with [saved] open there, as
     * [interpolationsSnapshot] answered them at a token that ends at
     * [startOffset]: the highlighting lexer's way back after it read ahead.
     */
    internal fun resume(buffer: CharSequence, startOffset: Int, endOffset: Int, saved: OpenInterpolation?) {
        readBuffer(buffer, endOffset)
        innermost = saved
        tokenEnd = startOffset
        advance()
    }

    /**
     * The interpolations open past the current token, for [resume]: the
     * frames are immutable, so the innermost stands for them all.
     */
    internal fun interpolationsSnapshot(): OpenInterpolation? = innermost

    private fun readBuffer(buffer: CharSequence, endOffset: Int) {
        this.buffer = buffer
        // The dialect is the whole buffer's, read from its offset 0 whatever
        // offset lexing restarts at, and read once a buffer: an editor
        // restarts the lexer at many offsets of one text, and leading
        // comments are scanned again at none of them. The platform hands
        // the lexer an immutable snapshot of a document, so a buffer of the
        // same identity and length is the same text.
        if (buffer !== dialectBuffer || buffer.length != dialectBufferLength) {
            bufferEnd = buffer.length
            dialect = readDialect()
            dialectBuffer = buffer
            dialectBufferLength = buffer.length
        }
        bufferEnd = endOffset
    }

    /**
     * `dialect_of`: NewspeakNext when the buffer's first token after
     * whitespace and comments is the identifier `NewspeakNext`, Newspeak3
     * otherwise (`r[lex.next.dialect]`).
     */
    private fun readDialect(): NewspeakDialect {
        position = 0
        while (position < bufferEnd) {
            val character = buffer[position]
            when {
                isAsciiWhitespace(character) -> position += 1
                character == '(' && peek(1) == '*' -> lexBlockComment()
                character == '/' && startsLineComment(0) -> lexLineComment()
                else -> break
            }
        }
        val character = peek() ?: return NewspeakDialect.NEWSPEAK3
        if (character != '_' && !isAsciiLetter(character)) return NewspeakDialect.NEWSPEAK3
        val start = position
        val isNewspeakNext =
            lexWord() == Types.IDENTIFIER && buffer.subSequence(start, position).toString() == "NewspeakNext"
        return if (isNewspeakNext) NewspeakDialect.NEWSPEAK_NEXT else NewspeakDialect.NEWSPEAK3
    }

    /**
     * [INITIAL] at a token outside every interpolation, where the editor may
     * restart; inside one, a number the interpolations open there decide
     * ([stateOf]), so that an edit's relex never stops at a token whose
     * interpolations it changed.
     */
    override fun getState(): Int = tokenState
    override fun getTokenType(): IElementType? = currentType
    override fun getTokenStart(): Int = tokenStart
    override fun getTokenEnd(): Int = tokenEnd
    override fun getBufferSequence(): CharSequence = buffer
    override fun getBufferEnd(): Int = bufferEnd

    override fun advance() {
        tokenStart = tokenEnd
        if (tokenStart >= bufferEnd) {
            currentType = null
            return
        }
        position = tokenStart
        tokenState = stateOf(innermost)
        val type = lexOne()
        currentType = type
        tokenEnd = position
    }

    private fun peek(offset: Int = 0): Char? {
        val index = position + offset
        return if (index < bufferEnd) buffer[index] else null
    }

    /** One code point's length in chars at [index], never reaching past the end. */
    private fun codePointLength(index: Int): Int =
        minOf(Character.charCount(Character.codePointAt(buffer, index)), bufferEnd - index)

    private fun single(type: IElementType): IElementType {
        position += 1
        return type
    }

    private fun lexOne(): IElementType {
        val character = buffer[position]
        // `skip_trivia`: whitespace and comments, which the Rust lexer drops.
        if (isAsciiWhitespace(character)) {
            while (peek()?.let { next -> isAsciiWhitespace(next) } == true) position += 1
            return TokenType.WHITE_SPACE
        }
        if (character == '(' && peek(1) == '*') {
            lexBlockComment()
            return Types.COMMENT
        }
        if (character == '/' && startsLineComment(0)) {
            lexLineComment()
            return Types.LINE_COMMENT
        }
        // `lex_one`, arm by arm.
        return when {
            // Inside an interpolation a `(` is counted, so that only the `)`
            // none takes closes it (`lex.next.string.interpolation`).
            character == '(' -> {
                innermost = innermost?.let { open -> open.withParentheses(open.parentheses + 1) }
                single(Types.LEFT_PARENTHESIS)
            }
            character == ')' -> {
                val open = innermost
                when {
                    open == null -> single(Types.RIGHT_PARENTHESIS)
                    open.parentheses == 0 -> lexStringAfterInterpolation(open)
                    else -> {
                        innermost = open.withParentheses(open.parentheses - 1)
                        single(Types.RIGHT_PARENTHESIS)
                    }
                }
            }
            character == '[' -> single(Types.LEFT_BRACKET)
            character == ']' -> single(Types.RIGHT_BRACKET)
            character == '{' -> single(Types.LEFT_BRACE)
            character == '}' -> single(Types.RIGHT_BRACE)
            // `lex.next.caret-refused`: NewspeakNext returns with `return`
            // and writes `-> <Type>`; the Rust lexer reports the `^` and
            // emits no token.
            character == '^' && dialect == NewspeakDialect.NEWSPEAK_NEXT ->
                single(TokenType.BAD_CHARACTER)
            character == '^' -> single(Types.CARET)
            character == '.' -> single(Types.DOT)
            character == ';' -> single(Types.SEMICOLON)
            // `#(`: the Rust lexer reports Smalltalk's literal array and steps
            // over the `#`, emitting no token.
            character == '#' && peek(1) == '(' -> single(TokenType.BAD_CHARACTER)
            character == '#' -> lexSymbol()
            // `lex.next.binary-selector`: in NewspeakNext the bar is read by
            // maximal munch, exactly `|` the bar, exactly `||` the double
            // bar, any longer run a binary selector.
            character == '|' && dialect == NewspeakDialect.NEWSPEAK_NEXT -> {
                var length = 1
                while (continuesBinarySelector(length)) length += 1
                when {
                    length == 1 -> single(Types.BAR)
                    length == 2 && peek(1) == '|' -> {
                        position += 2
                        Types.DOUBLE_BAR
                    }
                    else -> lexOperator()
                }
            }
            character == '|' -> when {
                peek(1) == '|' -> {
                    position += 2
                    Types.DOUBLE_BAR
                }
                continuesBinarySelector(1) -> lexOperator()
                else -> single(Types.BAR)
            }
            character == ':' -> when {
                peek(1) == ':' && peek(2) == '=' -> {
                    position += 3
                    Types.COLON_COLON_EQUALS
                }
                peek(1) == '=' -> {
                    // `:=`: the Rust lexer reports it and emits no token.
                    position += 2
                    TokenType.BAD_CHARACTER
                }
                else -> single(Types.COLON)
            }
            character == 'r' && dialect == NewspeakDialect.NEWSPEAK_NEXT && rawPrefixStands() -> {
                scanRawString()
                Types.STRING
            }
            character == '_' || isAsciiLetter(character) -> lexWord()
            isAsciiDigit(character) -> lexNumber()
            character == '"' && dialect == NewspeakDialect.NEWSPEAK_NEXT && standsAt(0, MULTI_LINE_QUOTES) ->
                if (scanMultiLineString()) openInterpolation(null) else Types.STRING
            (character == '\'' || character == '"') && dialect == NewspeakDialect.NEWSPEAK_NEXT -> {
                position += 1
                if (scanOneLineText(character, interpolates = true)) openInterpolation(character) else Types.STRING
            }
            character == '\'' -> lexString()
            character == '"' -> lexDoubleQuotedString()
            character == '-' && peek(1)?.let { next -> isAsciiDigit(next) } == true -> lexNumber()
            startsBinarySelector(character) -> lexOperator()
            else -> {
                // A character that starts no token: the Rust lexer reports it
                // and steps over one code point, emitting no token.
                position += codePointLength(position)
                TokenType.BAD_CHARACTER
            }
        }
    }

    private fun lexBlockComment() {
        position += 2
        var depth = 1
        while (depth > 0) {
            val current = peek() ?: return
            when {
                current == '(' && peek(1) == '*' -> {
                    position += 2
                    depth += 1
                }
                current == '*' && peek(1) == ')' -> {
                    position += 2
                    depth -= 1
                }
                else -> position += 1
            }
        }
    }

    /** `starts_line_comment`: ns-next's `///`, a deviation from §4.2's `binSel`. */
    private fun startsLineComment(offset: Int): Boolean =
        peek(offset) == '/' && peek(offset + 1) == '/' && peek(offset + 2) == '/'

    /** `keyword_colon_at`: a `:` that ends a keyword, no second `:` and no `=` after it. */
    private fun keywordColonAt(offset: Int): Boolean =
        peek(offset) == ':' && peek(offset + 1) != ':' && peek(offset + 1) != '='

    /** `continues_binary_selector`: a special character that starts no line comment. */
    private fun continuesBinarySelector(offset: Int): Boolean =
        peek(offset)?.let { next -> next in SPECIAL } == true && !startsLineComment(offset)

    /** `skip_line_comment`, one line per token: the plugin merges nothing. */
    private fun lexLineComment() {
        while (peek()?.let { next -> next != '\n' && next != '\r' } == true) position += 1
    }

    private fun lexWord(): IElementType {
        val start = position
        while (peek()?.let { next -> isWordCharacter(next) } == true) position += 1
        if (peek() == ':') {
            if (peek(1) == '=' || (peek(1) == ':' && peek(2) == '=')) {
                return wordKind(start, position)
            }
            if (peek(1) == ':') {
                position += 2
                return Types.SETTER_KEYWORD
            }
            position += 1
            return Types.KEYWORD
        }
        return wordKind(start, position)
    }

    // `lexWord` is only entered on a word character (see its one call site's
    // guard), so `start < end` always: there is no empty-word case to guard
    // against here.
    private fun wordKind(start: Int, end: Int): IElementType =
        when (buffer.subSequence(start, end).toString()) {
            "class" -> Types.CLASS
            "private" -> Types.PRIVATE
            "public" -> Types.PUBLIC
            "protected" -> Types.PROTECTED
            in Types.reservedWords(dialect) -> Types.RESERVED_WORD
            else -> Types.IDENTIFIER
        }

    private fun lexOperator(): IElementType {
        val character = buffer[position]
        val next = peek(1)
        // NewspeakNext has no mixin operator: there `<:` is `<` and `:`.
        if (character == '<' && next == ':' && dialect == NewspeakDialect.NEWSPEAK3) {
            position += 2
            return Types.MIXIN_OPERATOR
        }
        if (character == '<' && next == '-' && peek(2) == ':') {
            position += 3
            return Types.EVENTUAL_SEND_OPERATOR
        }
        val runOfTwoPlus = continuesBinarySelector(1)
        if (!runOfTwoPlus) {
            when (character) {
                '=' -> return single(Types.EQUALS)
                '<' -> return single(Types.LESS_THAN)
                '>' -> return single(Types.GREATER_THAN)
            }
        }
        position += 1
        while (continuesBinarySelector(0)) position += 1
        return Types.BINARY_SELECTOR
    }

    /**
     * `lex_number`: a decimal or radix number and, in NewspeakNext, `_`
     * between two digits and an integer after a base prefix
     * (`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`). A
     * number a misplaced separator follows is refused at its first digit:
     * its sign, where it has one, is a binary selector of its own, and the
     * number and the separator a bad character.
     */
    private fun lexNumber(): IElementType {
        val start = position
        val negative = peek() == '-'
        if (negative) position += 1
        val digitsStart = position
        val isBaseDigit = basePrefix()
        if (isBaseDigit != null) {
            position += 2
            eatDigitsOf(isBaseDigit)
        } else {
            lexRadixOrDecimalNumber(negative)
        }
        if (dialect == NewspeakDialect.NEWSPEAK_NEXT && separatorMisplaced(digitsStart)) {
            if (negative) {
                position = start + 1
                return Types.BINARY_SELECTOR
            }
            if (peek() == 'x' || peek() == 'o' || peek() == 'b') position += 1
            while (peek() == '_') position += 1
            return TokenType.BAD_CHARACTER
        }
        return Types.NUMBER
    }

    private fun lexRadixOrDecimalNumber(negative: Boolean) {
        eatDigitsOf(::isAsciiDigit)
        val radix = !negative && peek() == 'r' &&
            (isExtendedDigit(peek(1)) || (peek(1) == '-' && isExtendedDigit(peek(2))))
        if (radix) {
            position += 1
            if (peek() == '-') position += 1
            eatDigitsOf(::isExtendedDigit)
            if (peek() == '.' && isExtendedDigit(peek(1))) {
                position += 1
                eatDigitsOf(::isExtendedDigit)
            }
        } else if (peek() == '.' && peek(1)?.let { next -> isAsciiDigit(next) } == true) {
            position += 1
            eatDigitsOf(::isAsciiDigit)
        }
        if (peek() == 'e' && exponentFollows()) {
            position += 1
            if (peek() == '-') position += 1
            eatDigitsOf(::isAsciiDigit)
        }
    }

    /** `base_prefix`: NewspeakNext's `0x`, `0o` or `0b` that a digit of its base follows, as that digit's test. */
    private fun basePrefix(): ((Char) -> Boolean)? {
        if (dialect != NewspeakDialect.NEWSPEAK_NEXT || peek() != '0') return null
        val isBaseDigit: (Char) -> Boolean = when (peek(1)) {
            'x' -> ::isHexadecimalDigit
            'o' -> ::isOctalDigit
            'b' -> ::isBinaryDigit
            else -> return null
        }
        return if (peek(2)?.let(isBaseDigit) == true) isBaseDigit else null
    }

    /** `separator_misplaced`: `__` or `_.` after the number, or a prefix's letter and `_` after the number `0`. */
    private fun separatorMisplaced(digitsStart: Int): Boolean {
        val doubledOrBeforePoint = peek() == '_' && (peek(1) == '_' || peek(1) == '.')
        val afterBarePrefix = position == digitsStart + 1 && buffer[digitsStart] == '0' &&
            (peek() == 'x' || peek() == 'o' || peek() == 'b') && peek(1) == '_'
        return doubledOrBeforePoint || afterBarePrefix
    }

    private fun exponentFollows(): Boolean {
        var offset = 1
        if (peek(offset) == '-') offset += 1
        return peek(offset)?.let { next -> isAsciiDigit(next) } == true
    }

    /** `eat_digits_of`: digits [isDigitOf] holds of, and in NewspeakNext a `_` that such a digit follows. */
    private fun eatDigitsOf(isDigitOf: (Char) -> Boolean) {
        while (true) {
            val character = peek() ?: return
            if (isDigitOf(character)) {
                position += 1
            } else if (character == '_' && dialect == NewspeakDialect.NEWSPEAK_NEXT &&
                peek(1)?.let(isDigitOf) == true
            ) {
                position += 2
            } else {
                return
            }
        }
    }

    /** A single-quoted string, `''` inside it a quote; unterminated, it runs to the end. */
    private fun lexString(): IElementType {
        position += 1
        while (true) {
            when (peek()) {
                null -> break
                '\'' -> if (peek(1) == '\'') {
                    position += 2
                } else {
                    position += 1
                    break
                }
                else -> position += 1
            }
        }
        return Types.STRING
    }

    /**
     * `scan_one_line_text`: NewspeakNext's one-line string text from the
     * cursor, past its opening quote or the `)` that closed an
     * interpolation, `'` or `"` alike (`lex.next.string`), to past its
     * closing [quote] or, where it [interpolates], past the `\(` of an
     * interpolation, answered true then (`lex.next.string.interpolation`).
     * A `\` and the escape after it are taken together, and a `\` that
     * begins no escape alone -- a quoted symbol's `\(` among them; a line
     * break ends the string past it; unterminated, it runs to the end.
     */
    private fun scanOneLineText(quote: Char, interpolates: Boolean): Boolean {
        while (true) {
            when (peek()) {
                null -> return false
                quote -> {
                    position += 1
                    return false
                }
                '\\' -> if (interpolates && peek(1) == '(') {
                    position += 2
                    return true
                } else {
                    position += 1 + (escapeLength(position + 1) ?: 0)
                }
                '\n', '\r' -> {
                    position += 1
                    return false
                }
                else -> position += 1
            }
        }
    }

    /**
     * `open_interpolation`: the string's head, from its opening quote to
     * past its `\(`, and the interpolation it opens, of a one-line string
     * closed by [quote] or, null, a multi-line one.
     */
    private fun openInterpolation(quote: Char?): IElementType {
        innermost = OpenInterpolation(quote, 0, innermost)
        return Types.STRING_HEAD
    }

    /**
     * `lex_string_after_interpolation`: the string's text from the `)` at
     * the cursor, which closes the innermost interpolation, to past the next
     * interpolation's `\(`, a middle, or past the string's closing
     * delimiter, its tail (`lex.next.string.interpolation`). [open] is the
     * innermost interpolation, which a tail closes.
     */
    private fun lexStringAfterInterpolation(open: OpenInterpolation): IElementType {
        position += 1
        innermost = open.outer
        val quote = open.quote
        val interpolates = if (quote != null) {
            scanOneLineText(quote, interpolates = true)
        } else {
            scanMultiLineText(atLineStart = false, raw = false, hashes = 0)
        }
        if (!interpolates) return Types.STRING_TAIL
        innermost = open
        return Types.STRING_MIDDLE
    }

    /** `stands_at`: whether [expected] stands [offset] chars past the cursor. */
    private fun standsAt(offset: Int, expected: String): Boolean {
        val start = position + offset
        return start + expected.length <= bufferEnd &&
            expected.indices.all { index -> buffer[start + index] == expected[index] }
    }

    /**
     * `line_break_length`: the chars of the line break at [index], a carriage
     * return and a line feed together one, null where none stands
     * (`lex.next.string.line-ending`).
     */
    private fun lineBreakLength(index: Int): Int? = when {
        index >= bufferEnd -> null
        buffer[index] == '\r' && index + 1 < bufferEnd && buffer[index + 1] == '\n' -> 2
        buffer[index] == '\n' || buffer[index] == '\r' -> 1
        else -> null
    }

    /**
     * `scan_multi_line_string`: NewspeakNext's multi-line string from its
     * opening `"""` (`lex.next.string.multi-line`), one token across its
     * lines, which the editor restarts only before or after, at a token's
     * boundary. A `"""` no line break follows is the token alone; a line's
     * leading spaces and tabs are read first, so that a `"""` after them
     * closes the string; a `"""` after other text ends it too; a `\` before
     * spaces, tabs and a line break goes on at the next line
     * (`lex.next.string.continuation`);
     * unterminated, it runs to the end. A raw string's lines, [raw], close
     * at `"""` and its opening's [hashes] `#`s, and its `\` begins nothing
     * (`lex.next.string.raw.multi-line`). An ordinary string's text ends
     * past the `\(` of its first interpolation instead, answered true
     * (`lex.next.string.interpolation`). The Rust lexer refuses what the
     * book refuses; this one only finds the token's end the same way.
     */
    private fun scanMultiLineString(raw: Boolean = false, hashes: Int = 0): Boolean {
        position += MULTI_LINE_QUOTES.length
        position += lineBreakLength(position) ?: return false
        return scanMultiLineText(atLineStart = true, raw = raw, hashes = hashes)
    }

    /**
     * `scan_multi_line_text`: a multi-line string's text from the cursor, at
     * the start of a line where [atLineStart], otherwise just past the `)`
     * that closed an interpolation, to past the string's closing delimiter
     * or, answered true, the next interpolation's `\(`.
     */
    private fun scanMultiLineText(atLineStart: Boolean, raw: Boolean, hashes: Int): Boolean {
        val closingLength = MULTI_LINE_QUOTES.length + hashes
        var lineStart = atLineStart
        while (true) {
            if (lineStart) {
                while (peek() == ' ' || peek() == '\t') position += 1
                if (closingStands(hashes)) {
                    position += closingLength
                    return false
                }
                val blankLine = lineBreakLength(position)
                if (blankLine != null) {
                    position += blankLine
                    continue
                }
            }
            lineStart = true
            // The rest of the line, to past its line break.
            while (true) {
                when (peek()) {
                    null -> return false
                    '\n', '\r' -> {
                        position += lineBreakLength(position) ?: 1
                        break
                    }
                    '"' -> if (closingStands(hashes)) {
                        position += closingLength
                        return false
                    } else {
                        position += 1
                    }
                    '\\' -> if (raw) {
                        position += 1
                    } else if (peek(1) == '(') {
                        position += 2
                        return true
                    } else {
                        var lineBreak = position + 1
                        while (lineBreak < bufferEnd && (buffer[lineBreak] == ' ' || buffer[lineBreak] == '\t')) {
                            lineBreak += 1
                        }
                        val continuation = lineBreakLength(lineBreak)
                        if (continuation != null) {
                            position = lineBreak + continuation
                            break
                        }
                        position += 1 + (escapeLength(position + 1) ?: 0)
                    }
                    else -> position += 1
                }
            }
        }
    }

    /**
     * `closing_stands`: whether a multi-line string closes at the cursor,
     * `"""` and [hashes] `#`s.
     */
    private fun closingStands(hashes: Int): Boolean =
        standsAt(0, MULTI_LINE_QUOTES) && hashesStand(MULTI_LINE_QUOTES.length, hashes)

    /**
     * `hashes_stand`: whether [count] `#`s stand [offset] chars past the
     * cursor. It stops at the first char that is no `#` and builds no string,
     * so that a raw string of many `#`s and many quotes is read in linear
     * time.
     */
    private fun hashesStand(offset: Int, count: Int): Boolean {
        val start = position + offset
        if (start + count > bufferEnd) return false
        for (index in start until start + count) {
            if (buffer[index] != '#') return false
        }
        return true
    }

    /**
     * `raw_prefix_stands`: whether a NewspeakNext raw string's prefix stands
     * at the cursor, an `r` directly followed by a quote, or by `#`s and a
     * `"` (`lex.next.string.raw`).
     */
    private fun rawPrefixStands(): Boolean {
        val next = peek(1)
        if (next == '\'' || next == '"') return true
        if (next != '#') return false
        var offset = 1
        while (peek(offset) == '#') offset += 1
        return peek(offset) == '"'
    }

    /**
     * `scan_raw_string`: NewspeakNext's raw string from its `r`
     * (`lex.next.string.raw`): the `#`s, a quote, any characters but a line
     * break, and the quote again with as many `#`s; `"""` after the `#`s
     * opens a multi-line raw string. A line break ends the string past it;
     * unterminated, it runs to the end.
     */
    private fun scanRawString() {
        position += 1
        var hashes = 0
        while (peek() == '#') {
            position += 1
            hashes += 1
        }
        if (standsAt(0, MULTI_LINE_QUOTES)) {
            scanMultiLineString(raw = true, hashes = hashes)
            return
        }
        val quote = buffer[position]
        position += 1
        while (true) {
            when (peek()) {
                null -> return
                '\n', '\r' -> {
                    position += 1
                    return
                }
                quote -> if (hashesStand(1, hashes)) {
                    position += 1 + hashes
                    return
                } else {
                    position += 1
                }
                else -> position += 1
            }
        }
    }

    /**
     * `escape_at`: the chars the escape at [index], just after its `\`, takes,
     * null where none stands (`lex.next.string.escape`): `n`, `t`, `r`, `0`,
     * `\`, `'` or `"`, or `u{…}` of one to six hexadecimal digits of either
     * case naming a Unicode scalar value.
     */
    private fun escapeLength(index: Int): Int? {
        val letter = if (index < bufferEnd) buffer[index] else return null
        if (letter in "ntr0\\'\"") return 1
        if (letter != 'u' || index + 1 >= bufferEnd || buffer[index + 1] != '{') return null
        val digitsStart = index + 2
        var digitsEnd = digitsStart
        while (digitsEnd < bufferEnd && isEscapeDigit(buffer[digitsEnd])) digitsEnd += 1
        val count = digitsEnd - digitsStart
        if (count == 0 || count > MAXIMUM_ESCAPE_DIGITS || digitsEnd >= bufferEnd || buffer[digitsEnd] != '}') {
            return null
        }
        val value = buffer.subSequence(digitsStart, digitsEnd).toString().toInt(16)
        if (value > MAXIMUM_CODE_POINT || value in SURROGATES) return null
        return "u{".length + count + "}".length
    }

    private fun lexSymbol(): IElementType {
        position += 1
        val next = peek()
        when {
            // `lex.next.symbol.quoted`: `#` and a one-line string of either
            // quote; `"""` begins a multi-line string, so `#"""` is a `#` no
            // symbol's form follows.
            // A symbol does not interpolate: its `\(` is an unknown escape.
            (next == '\'' || next == '"') && dialect == NewspeakDialect.NEWSPEAK_NEXT &&
                !standsAt(0, MULTI_LINE_QUOTES) -> {
                position += 1
                scanOneLineText(next, interpolates = false)
            }
            next == '\'' -> lexString()
            next != null && (next == '_' || isAsciiLetter(next)) -> {
                eatWord()
                while (keywordColonAt(0)) {
                    position += 1
                    val afterColon = position
                    // `starts_identifier`: a further keyword begins with a letter or `_`.
                    if (peek()?.let { after -> after == '_' || isAsciiLetter(after) } != true) break
                    eatWord()
                    if (position == afterColon || !keywordColonAt(0)) {
                        position = afterColon
                        break
                    }
                }
            }
            next != null && startsBinarySelector(next) && !startsLineComment(0) -> {
                position += 1
                while (continuesBinarySelector(0)) position += 1
            }
            // A `#` followed by nothing a symbol can be: the Rust lexer reports
            // it and still emits the `#` as a symbol.
        }
        return Types.SYMBOL
    }

    /**
     * A double-quoted string (§5.1.5), which has no escape: any one character
     * between two quotes, `"` included, else everything up to the next `"`.
     */
    private fun lexDoubleQuotedString(): IElementType {
        position += 1
        if (position < bufferEnd) {
            val after = position + codePointLength(position)
            if (after < bufferEnd && buffer[after] == '"') {
                position = after + 1
                return Types.STRING
            }
        }
        while (position < bufferEnd && buffer[position] != '"') position += 1
        if (position < bufferEnd) position += 1
        return Types.STRING
    }

    private fun eatWord() {
        while (peek()?.let { next -> isWordCharacter(next) } == true) position += 1
    }

    companion object {
        const val INITIAL = 0

        /**
         * The state of a token inside the interpolations [innermost] and
         * those around it: [INITIAL] outside every one, otherwise a number
         * from 2 up, a hash of each open interpolation's string and
         * parentheses, so that it never equals the highlighting lexer's own
         * states, `0` and `1`. The innermost holds the hash of them all, so
         * that the state takes one step at any depth.
         */
        internal fun stateOf(innermost: OpenInterpolation?): Int =
            if (innermost == null) INITIAL else 2 + (innermost.hash and 0x3FFFFFFF)

        /** The Rust lexer's `SPECIAL`, §4.2's `specialCharacter`: `-` only starts a binary selector. */
        private const val SPECIAL = "+*/\\~<>=&|@%,?!"

        private fun startsBinarySelector(character: Char) = character == '-' || character in SPECIAL

        /** §4.2's `extendedDigits`: a digit or an uppercase letter. */
        private fun isExtendedDigit(character: Char?) =
            character != null && (isAsciiDigit(character) || character in 'A'..'Z')

        /** A digit after `0x`: a digit or `A` to `F` (`r[lex.next.number.prefix]`). */
        private fun isHexadecimalDigit(character: Char) = isAsciiDigit(character) || character in 'A'..'F'

        /** A digit of a `\u{…}` escape, of either case (`r[lex.next.string.escape]`). */
        private fun isEscapeDigit(character: Char) =
            isAsciiDigit(character) || character in 'A'..'F' || character in 'a'..'f'

        /** The most digits a `\u{…}` escape holds. */
        private const val MAXIMUM_ESCAPE_DIGITS = 6

        /** The quotes that open and close a NewspeakNext multi-line string. */
        private const val MULTI_LINE_QUOTES = "\"\"\""

        /** The largest Unicode scalar value. */
        private const val MAXIMUM_CODE_POINT = 0x10FFFF

        /** The surrogates, which are no Unicode scalar value. */
        private val SURROGATES = 0xD800..0xDFFF

        /** A digit after `0o`. */
        private fun isOctalDigit(character: Char) = character in '0'..'7'

        /** A digit after `0b`. */
        private fun isBinaryDigit(character: Char) = character == '0' || character == '1'

        /** Rust's `u8::is_ascii_whitespace`: no vertical tab, and nothing beyond ASCII. */
        private fun isAsciiWhitespace(character: Char) =
            character == ' ' || character == '\t' || character == '\n' || character == '\u000C' || character == '\r'

        private fun isAsciiLetter(character: Char) = character in 'a'..'z' || character in 'A'..'Z'
        private fun isAsciiDigit(character: Char) = character in '0'..'9'
        private fun isAsciiLetterOrDigit(character: Char) = isAsciiLetter(character) || isAsciiDigit(character)
        private fun isWordCharacter(character: Char) = character == '_' || isAsciiLetterOrDigit(character)
    }
}
