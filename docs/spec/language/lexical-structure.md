# Lexical structure

A module's source is read as a sequence of *tokens*. This chapter says
which characters form which token, what lies between tokens, and which
character sequences are refused. The grammar (the next chapter) is written
over these tokens, never over characters, so spacing has no meaning beyond
separating tokens.

The lexical rules are written as a parsing expression grammar over
characters, each production `nonterminal ← …`: `"x"` is the character
`x`, `"a" - "z"` a range, `|` an alternative, `*`, `+` and `?` repetition
and option, and `!x` a position where `x` does not follow. `name:x` reads
`x` and names the characters it read, and `name` in what follows it
reads those characters again, so that `hashes:"#"* "\"" … "\"" hashes`
ends with as many `#` as it began with. `name:` binds looser than `*`,
`+`, `?` and `!` and tighter than a sequence: `hashes:"#"*` names the
whole run of `#`, and what follows it is the rest of the sequence it
stands in. An optional or repeated part is
taken whenever it matches, and of alternatives the first that matches
wins. Throughout this book a production written `←`
is read so, as a parsing expression grammar reads it, and one written
`→` as a context-free grammar reads it, an optional part present or
absent, a repetition taken any number of times and any alternative: the
grammar's, beside which its parsing expression grammar is written `←`
([`syntax.peg`](grammar.md#r-syntax.peg)).

## Source text

r[lex.source]
A module's source is Unicode text, encoded as UTF-8. Every token is
written in ASCII characters; a character outside ASCII may stand only
inside a comment, a string literal or a symbol quoted as a string,
`#'é'`. Every character outside a comment and a string literal that
begins no token, no whitespace and no comment, ASCII or not, is refused,
one diagnostic per character, `unexpected character 'é'`: `é`, `$`, a
backtick, a vertical tab, and every other control character but the
whitespace of [`lex.whitespace`](#r-lex.whitespace). A source has at most
4,294,967,295 bytes, the largest offset 32 bits hold; a longer one is
refused whole, at its start and before any token is read; one byte
longer is refused `source too long: 4294967296 bytes, more than the
4294967295 a source may have`.

r[lex.whitespace]
Whitespace is a space, a horizontal tab, a line feed, a form feed or a
carriage return. Whitespace and comments separate tokens and have no other
meaning: two sources that differ only in the whitespace and comments
between their tokens are the same sequence of tokens.

r[lex.longest-token]
Tokens are read from the start of the source to its end, each the longest
token that begins at its position, except where a rule below says
otherwise. The sequence ends with an end-of-input token.

## Comments

r[lex.comment.block]
A block comment begins with `(*` and ends with the matching `*)`. Block
comments nest: every `(*` inside one opens another that must close before
the outer one does. Inside a block comment no other token is recognized,
`///` and quotes included. A block comment that reaches the end of the
source unclosed is refused, `unterminated comment`.

<!-- generated: lex.comment.block -->
```text
blockComment ← "(*" (blockComment | !("*)" | "(*") any)* "*)"
```
<!-- end generated -->

r[lex.comment.line]
A line comment begins with `///` wherever it stands outside a string
literal and a block comment, and runs to the next line feed or carriage
return, or to the end of the source. Inside a line comment `(*` opens
nothing. Since a line comment begins wherever `///` stands, no binary
selector contains `///` ([`lex.binary-selector`](#r-lex.binary-selector)).
Bracha's Newspeak has no line comment; see the appendix.

<!-- generated: lex.comment.line -->
```text
lineComment ← "///" (!lineBreak any)*
lineBreak ← "\n" | "\r"
```
<!-- end generated -->

r[lex.comment.metadata]
A block comment is a *metadata comment* when its text after `(*`, past any
whitespace, begins with `:`, a *tag* and a second `:`. The tag is one or
more characters, none of them whitespace or `:`; the *payload* is the
rest of the comment's text before `*)`, without the whitespace at either
end. The productions below read the comment's text between `(*` and the
`*)` that closes it, the comment's extent being `blockComment`'s: a
block comment is a metadata comment exactly where `metadataText` reads
that text. Lexically a metadata comment is a comment like any other. Where it
stands decides what it belongs to
([`syntax.metadata`](grammar.md#r-syntax.metadata)). Bracha §4.3 calls the
tag an identifier, yet writes tags such as `baz-metadata` in its own
examples; this book takes the examples.

<!-- generated: lex.comment.metadata -->
```text
metadataText ← whitespace* ":" tag ":" payload
tag ← (!(whitespace | ":") any)+
payload ← any*
```
<!-- end generated -->

## Names

r[lex.identifier]
An identifier is a letter or an underscore followed by letters, digits
and underscores, where a letter is one of `a` to `z` and `A` to `Z`.

<!-- generated: lex.identifier -->
```text
identifier ← (letter | "_") (letter | digit | "_")*
letter ← "a" - "z" | "A" - "Z"
digit ← "0" - "9"
```
<!-- end generated -->

r[lex.keyword]
A keyword is an identifier followed directly by one `:` that no second
`:` and no `=` follows: `at:` in `at: 1 put: 2`. A keyword names a part of
a keyword message.

r[lex.setter-keyword]
A setter keyword is an identifier followed directly by `::` that no `=`
follows: `count::` in `count:: count + 1`. An identifier followed by `::=`
is that identifier and the token `::=`
([`lex.punctuation`](#r-lex.punctuation)).

<!-- generated: lex.setter-keyword -->
```text
keyword ← identifier ":" !(":" | "=")
setterKeyword ← identifier "::" !"="
```
<!-- end generated -->

r[lex.reserved-words]
Six words are reserved: `self`, `super`, `outer`, `true`, `false` and
`nil` (Bracha §4.1). A reserved word is lexed as an identifier; the
grammar refuses one wherever it would name a slot, a temporary, a
parameter, a method or a class
([`syntax.reserved-word`](grammar.md#r-syntax.reserved-word)).
NewspeakNext reserves one word more
([`lex.next.reserved-words`](#r-lex.next.reserved-words)).

```spec-table reserved-words
self super outer true false nil
```

r[lex.unreserved-words]
Every other word is a name, the words that begin a declaration among
them: `class`, `public`, `protected`, `private` and `lazy` are
identifiers wherever the grammar takes an identifier. The first four are
lexed as tokens of their own, so that a declaration can be recognized by
its first token; the grammar accepts each of them wherever it accepts an
identifier. `lazy` is lexed as an identifier.

```spec-table words-with-tokens
class public protected private
```

## Operators and punctuation

r[lex.special-characters]
The special characters are the characters a binary selector is made of.
`-` is not one of them: it may begin a binary selector and nothing more
([`lex.binary-selector`](#r-lex.binary-selector)).

```spec-table special-characters
+ * / \ ~ < > = & | @ % , ? !
```

r[lex.binary-selector]
A binary selector is a special character or `-`, followed by as many
special characters as follow it, stopping before any `///`, which begins a
line comment instead ([`lex.comment.line`](#r-lex.comment.line)). So `+-`
is the selector `+` followed by `-`, `a +/// x` is `a +` followed by a
comment, and `//` is a binary selector. Where a binary selector would be
exactly `=`, `<` or `>`, the token is the punctuation of that name instead;
the grammar accepts each of them as a binary selector where a binary
message stands. Outside a symbol, two `|` are the token `||`, read before
any binary selector: `|||` is `||` followed by `|`, and `||=` is `||`
followed by `=`. The grammar takes that token as a binary selector or as
the delimiter of simultaneous slots by where it stands, and where it
expects a binary selector it reads `||` and the special characters
directly after it as one selector, `|||` and `||=` among them, as
Bracha's `binSel` does
([`syntax.double-bar-selector`](grammar.md#r-syntax.double-bar-selector)).
A single `|` begins a binary selector only when a special character
other than `|` follows it, and not the start of `///`: `|>` is a
selector; otherwise it is the punctuation `|`. None of these punctuation
readings applies directly after a `#`: there a symbol's binary selector
may be a lone `=`, `<`, `>` or `|`, so `#=` and `#|` are symbols, and
may begin with `||`, so `#||`, `#|||` and `#||>` are symbols
([`lex.symbol`](#r-lex.symbol)).

<!-- generated: lex.binary-selector -->
```text
binarySelector ← !"||" symbolSelector
symbolSelector ← !"///" ("-" | specialCharacter) (!"///" specialCharacter)*
```
<!-- end generated -->

r[lex.punctuation]
The punctuation tokens are `(`, `)`, `[`, `]`, `{`, `}`, `^` -- in
Newspeak3 alone ([`lex.next.caret-refused`](#r-lex.next.caret-refused))
--, `.`, `;`,
`:`, `|`, `||`, `=`, `<`, `>`, `::=`, `<:` -- the mixin application
operator -- and `<-:` -- the asynchronous send operator. `<:` is one token
although `<` is a special character, because `:` is not one, so no binary
selector is spelled `<:`; `<-:` likewise, since `-` cannot continue a
binary selector.

r[lex.assignment-refused]
`:=` is no token: it is refused where it stands, `` `:=` is not Newspeak
syntax; a setter send is written `name:: expression` ``. An identifier
directly followed by `:=` is that identifier, then the refusal.

## Literals

r[lex.number]
A decimal number is an optional `-`, digits, an optional fraction -- `.`
and digits -- and an optional exponent -- `e`, an optional `-`, and
digits. Each optional part is taken only when it is complete: `1.foo` is
the number `1` followed by `.` and `foo`, and `2e` is `2` followed by the
identifier `e`.

<!-- generated: lex.number -->
```text
decimalNumber ← "-"? digit+ ("." digit+)? exponent?
exponent ← "e" "-"? digit+
```
<!-- end generated -->

r[lex.number.radix]
A radix number is digits, `r`, an optional `-`, extended digits -- digits
and the uppercase letters `A` to `Z` -- an optional fraction of extended
digits, and an optional exponent. The `r` and what follows it are taken
only when an extended digit follows the `r` or its `-`: `16r` is `16`
followed by the identifier `r`. A radix number has no leading `-`:
`-16rFF` is the number `-16` followed by the identifier `rFF`.

<!-- generated: lex.number.radix -->
```text
radixNumber ← digit+ "r" "-"? extendedDigit+ ("." extendedDigit+)? exponent?
extendedDigit ← digit | "A" - "Z"
```
<!-- end generated -->

r[lex.number.sign]
A `-` directly followed by a digit is read as the sign of a number. Where
the grammar takes a binary message rather than a literal, the parser reads
that number as the binary selector `-` followed by the number without its
sign, so that `3 -4` subtracts four from three while `{3. -4}` holds a
negative number ([`syntax.literal.number`](grammar.md#r-syntax.literal.number)).

r[lex.string.single-quoted]
A single-quoted string literal is `'`, any characters, and `'`, a `'`
inside it written twice: `'it''s'`. It may span lines. One that reaches
the end of the source unclosed is refused, `unterminated string literal`.

<!-- generated: lex.string.single-quoted -->
```text
singleQuotedString ← "'" ("''" | !"'" any)* "'"
```
<!-- end generated -->

r[lex.string.double-quoted]
A double-quoted string literal is `"`, any characters but `"`, and `"`:
it has no escape, and ends at the next `"`. One that reaches the end of
the source unclosed is refused, `unterminated string literal`. Each kind
holds the other kind's quote freely: `'"'` and `"'"`.

r[lex.string.one-character]
The one exception to [`lex.string.double-quoted`](#r-lex.string.double-quoted)
is a single character between two `"`: whatever the character is, `"`
included, the three form a one-character string. So `"""` is the string
holding one `"`, and `""""` is that string followed by the start of
another. There are no character literals: `"a"` is a string of one
character (Bracha §5.1.4 announces that it does away with them; see the
appendix).

<!-- generated: lex.string.one-character -->
```text
doubleQuotedString ← "\"" any "\"" | "\"" (!"\"" any)* "\""
```
<!-- end generated -->

r[lex.symbol]
A symbol literal is `#` followed directly by one of: a single-quoted
string, `#'a symbol'`; an identifier, `#size`; one or more keywords,
`#at:put:`, where an identifier after the last keyword's `:` belongs to
the symbol only when its own `:` follows, so `#at:put` is `#at:` followed
by the identifier `put`; or a binary selector, `#+`, which may be a lone
`=`, `<`, `>` or `|` and may begin with `||`, since no punctuation token
is read after the `#`, and ends before `///` as every binary selector
does: `#=`, `#|` and `#||` are symbols, and `#||/// x` is the symbol
`#||` and a comment. A keyword's `:`
inside a symbol is one that [`lex.keyword`](#r-lex.keyword) allows, so
`#at:=` is the symbol `#at` and the refused `:=`. A `#` that none of
these follows is refused, `` expected symbol after `#` ``, a `#` before
`///` among them: `#/// x` is a refused `#` and a comment. A `#'` whose
string reaches the end of the source unclosed is refused as that string
is, `unterminated string literal`, under
[`lex.string.single-quoted`](#r-lex.string.single-quoted). A `#(` is
refused under [`lex.literal-array-refused`](#r-lex.literal-array-refused),
not as a `#` that no symbol follows.

<!-- generated: lex.symbol -->
```text
symbol ← "#" (singleQuotedString | keyword+ | identifier | symbolSelector)
```
<!-- end generated -->

r[lex.literal-array-refused]
`#(` is refused where it stands, `` `#( ... )` is not Newspeak syntax; a
tuple is written `{ element. element }` ``: Newspeak has no literal array.

## NewspeakNext

A module is written in one of two dialects, Newspeak3 or NewspeakNext
([`syntax.dialect`](grammar.md#r-syntax.dialect)). NewspeakNext's
lexical structure is Newspeak3's, every rule of this chapter above,
except where a rule of this section says otherwise; this section's
rules hold in NewspeakNext alone.

r[lex.next.dialect]
The dialect a source is lexed in is decided before its first token is
read: a source whose first token after whitespace and comments is the
identifier `NewspeakNext` is lexed as NewspeakNext, and every other
source as Newspeak3 -- one whose first token is `Newspeak3`, another
identifier such as `NewspeakNextX`, a keyword such as `NewspeakNext:`,
a string or a word other than an identifier, one that has no token, and
one longer than [`lex.source`](#r-lex.source) allows. The decision is
the one the language id makes
([`syntax.language-id`](grammar.md#r-syntax.language-id)), read from the
characters, so that the lexer knows the dialect before it reads the
tokens the parser decides from: `NewspeakNext class A = () ()` and
`(* c *) /// d` followed by `NewspeakNext class A = () ()` on the next
line are NewspeakNext, `Newspeak3 class A = () ()`, `class A = () ()`
and `'Cat' class A = () ()` Newspeak3. The lexer's decision is the
module's dialect, the one the grammar reads it in: on a source this
chapter accepts, the language id is its first token and the two
decisions are one; on a source it refuses, where a refused character
before the language id leaves no token, the language id is read and
checked as ever, and the dialect stays the lexer's, so that
`é NewspeakNext class A = () ()` is refused and read as Newspeak3. A
text that is no module, a code body the debugger evaluates, is lexed in
the dialect of the module it stands in.

r[lex.next.number.separator]
In NewspeakNext a `_` may stand between two digits of one number, one
at a time: in the digits before a decimal number's point and after it,
in its exponent's, in a radix number's radix and its extended digits,
and in the digits after a base prefix
([`lex.next.number.prefix`](#r-lex.next.number.prefix)). `1_000`,
`16rFF_FF`, `0xFF_FF`, `1_000.000_1` and `1e1_0` are one number each,
spelling the number its digits spell without the separators, so that
`1_6rF_F` is `16rFF` wherever its digits are checked
([`syntax.literal.number`](grammar.md#r-syntax.literal.number)) and
valued. A `_` that no digit of its run follows ends the number and is
not its own: `1_foo` is the number `1` and the identifier `_foo`, and
`1_` the number `1` and the identifier `_`. A number directly followed
by `__` or by `_.`, and the number `0` directly followed by `x_`, `o_`
or `b_`, is refused at its first digit, ``a `_` in a number stands
between two digits, one at a time``: `1__0`, `1_.5`, `1.5e1__0` and
`0x_FF`. A `-` before a refused number stays the binary selector it is
before any number ([`lex.number.sign`](#r-lex.number.sign)), so `-1__0`
is `-` and the refusal at the `1`, and a radix number still never
follows a sign: `-16rF__F` is the number `-16` and the identifier
`rF__F`.

<!-- generated: lex.next.number.separator -->
```text
nextDecimalNumber ← "-"? digits ("." digits)? nextExponent?
nextExponent ← "e" "-"? digits
digits ← digit ("_"? digit)*
nextRadixNumber ← digits "r" "-"? extendedDigits ("." extendedDigits)? nextExponent?
extendedDigits ← extendedDigit ("_"? extendedDigit)*
```
<!-- end generated -->

r[lex.next.number.prefix]
In NewspeakNext a number may be an integer after a base prefix: `0x`
and hexadecimal digits -- digits and the uppercase letters `A` to `F`,
as a radix number's extended digits are uppercase --, `0o` and octal
digits, `0` to `7`, or `0b` and binary digits, `0` and `1`. `0x1F`,
`0o17` and `0b1010` spell what `16r1F`, `8r17` and `2r1010` spell. Such
a number has no fraction and no exponent, and its prefix is taken only
when a digit of its base follows it: `0x` is the number `0` followed by
the identifier `x`, `0b2` is `0` and `b2`, `0xff` is `0` and `xff`, and
`0x1F.5` is the number `0x1F`, `.` and `5`. Its digits end at the first
character that is not one of its base's, so that `0o78` is `0o7` and
`8`. Unlike a radix number it may follow a number's sign: `-0x1F` is
the negative number `-16r1F`
([`lex.number.sign`](#r-lex.number.sign)).

<!-- generated: lex.next.number.prefix -->
```text
prefixedNumber ← "-"? "0" ("x" hexadecimalDigits | "o" octalDigits | "b" binaryDigits)
hexadecimalDigits ← hexadecimalDigit ("_"? hexadecimalDigit)*
hexadecimalDigit ← digit | "A" - "F"
octalDigits ← octalDigit ("_"? octalDigit)*
octalDigit ← "0" - "7"
binaryDigits ← binaryDigit ("_"? binaryDigit)*
binaryDigit ← "0" | "1"
```
<!-- end generated -->

r[lex.next.binary-selector]
In NewspeakNext a binary selector is read by maximal munch, `|` like
every other special character: a special character or `-`, followed by
as many special characters as follow it, stopping before any `///`
([`lex.comment.line`](#r-lex.comment.line)). Where it would be exactly
`=`, `<`, `>` or `|`, the token is the punctuation of that name, and
where it would be exactly `||`, the punctuation `||`; any longer run is
a binary selector, so that `|||`, `||=`, `|>` and `||>` are one binary
selector each, `| |` two bars, and `{:x |-1}` reads `|` before the
number `-1`. No token `||` is read before the binary selectors, so the
grammar meets no `||` that special characters touch. NewspeakNext has
no mixin operator: `<:` is `<` followed by `:`, and `<:=` is `<`
followed by the refused `:=`
([`lex.assignment-refused`](#r-lex.assignment-refused)). `<-:` stays the
asynchronous send operator
([`lex.punctuation`](#r-lex.punctuation)). `->` is a binary selector
as ever; the grammar reads it as the arrow before a return type where a
pattern ends
([`syntax.next.return-type`](grammar.md#r-syntax.next.return-type)), and
`-><` is one selector, no arrow.

<!-- generated: lex.next.binary-selector -->
```text
nextBinarySelector ← symbolSelector
```
<!-- end generated -->

r[lex.next.string]
In NewspeakNext a string literal is written between two `'` or between
two `"`, the two quotes alike: its quote, any characters but that
quote, `\` and a line break
([`lex.next.string.one-line`](#r-lex.next.string.one-line)), each `\`
beginning an escape
([`lex.next.string.escape`](#r-lex.next.string.escape)) or an
interpolation
([`lex.next.string.interpolation`](#r-lex.next.string.interpolation)),
and its quote again. The rule takes the place of
[`lex.string.single-quoted`](#r-lex.string.single-quoted),
[`lex.string.double-quoted`](#r-lex.string.double-quoted) and
[`lex.string.one-character`](#r-lex.string.one-character): a quote is
never doubled, so that `'it''s'` is the two strings `'it'` and `'s'`,
the quote is written with an escape, `'it\'s'`, and the other kind of
quote stands in a string freely, `"it's"` and `'say "hi"'`. Three
quotes `"""` together begin a multi-line string wherever they stand
([`lex.next.string.multi-line`](#r-lex.next.string.multi-line)), so
that `""` is the empty string where no third `"` follows it: `""x` is
the empty string and the identifier `x`, and `"""x` is a refused `"""`,
never the empty string before a `"`. A string is read from its opening
quote on, and the first of these that the reading
meets refuses it: an escape no rule takes
([`lex.next.string.escape.invalid`](#r-lex.next.string.escape.invalid)),
a line break
([`lex.next.string.one-line`](#r-lex.next.string.one-line)), or the end
of the source, where it is refused at its opening quote,
`unterminated string literal`: `'abc` and `"it\"s`.

<!-- generated: lex.next.string -->
```text
nextString ← "'" (escape | !("'" | "\\" | lineBreak) any)* "'" | !"\"\"\"" ("\"" (escape | !("\"" | "\\" | lineBreak) any)* "\"")
```
<!-- end generated -->

r[lex.next.string.escape]
An escape is `\` and one of `n`, `t`, `r`, `0`, `\`, `'` and `"`, which
stand for a line feed, a tab, a carriage return, the character 0, `\`,
`'` and `"`; or `\u{`, one to six hexadecimal digits -- `0` to `9`, `A`
to `F` and `a` to `f` -- and `}`, which stands for the character whose
code point the digits spell, if that code point is a Unicode scalar
value: at most `10FFFF`, and not one of the surrogates `D800` to
`DFFF`. `'\u{41}'`, `'\u{0041}'` and `'A'` are one string, and
`'\u{1F600}'` and `'\u{1f600}'` hold one character. A string's value is
its characters between its quotes with each escape read as the
character it stands for.

<!-- generated: lex.next.string.escape -->
```text
escape ← "\\" (escapeCharacter | "u{" !surrogate scalarDigits "}")
escapeCharacter ← "n" | "t" | "r" | "0" | "\\" | "'" | "\""
scalarDigits ← ("0" escapeDigit | "10") escapeDigit escapeDigit escapeDigit escapeDigit | escapeDigit escapeDigit? escapeDigit? escapeDigit? escapeDigit?
surrogate ← "0"? "0"? ("D" | "d") ("8" - "9" | "A" - "F" | "a" - "f") escapeDigit escapeDigit "}"
escapeDigit ← digit | "A" - "F" | "a" - "f"
```
<!-- end generated -->

r[lex.next.string.escape.invalid]
A `\` in a string that no escape of
[`lex.next.string.escape`](#r-lex.next.string.escape) follows, and that
begins no interpolation
([`lex.next.string.interpolation`](#r-lex.next.string.interpolation)),
is refused where it stands, `invalid escape`: `'\q'`, `'\x41'`, `'\u41'`,
`'\u{}'`, `'\u{G}'`, `'\u{41'`, seven digits `'\u{1234567}'`, a
surrogate `'\u{D800}'`, a code point past the last `'\u{110000}'`, a
`\` that the end of the source follows, and in a one-line string a `\`
that a line break follows, which in a multi-line string is a
continuation
([`lex.next.string.continuation`](#r-lex.next.string.continuation)).

r[lex.next.string.one-line]
A string ends on the line it begins on, a raw one
([`lex.next.string.raw`](#r-lex.next.string.raw)) as an ordinary one: a
line feed or a carriage return before its closing quote is refused where
it stands, `a line break ends a one-line string before its closing
quote`, so that a string broken by a carriage return and a line feed is
refused at the carriage return. The whole literal stands on that line,
its interpolations included
([`lex.next.string.interpolation`](#r-lex.next.string.interpolation)):
inside the interpolation of a one-line string, the innermost one open, a
lexeme or a string's head that holds a line break is refused at its
first, `a one-line string's interpolation holds no line break` -- a run
of whitespace that holds one, a block comment `(* … *)` that spans
lines, a multi-line string, whose opening needs one, raw or not, and a
string's head that opens one -- unless it is refused for its own reason
first. A block comment on the line stands there; a `///` comment cannot,
since it ends in a line break or at the end of the source:
`'a\(x (* note *) )b'` is read, `'a\(\n  x)b'` and `'a\(x /// note`
followed by a line break are refused at the line break.

r[lex.next.string.multi-line]
In NewspeakNext a string literal may span several lines: `"""`
followed directly by a line break
([`lex.next.string.line-ending`](#r-lex.next.string.line-ending)), its
*lines*, each ended by a line break, and a *closing line* that holds
nothing before its `"""` but spaces and tabs, its *indentation*
([`lex.next.string.indentation`](#r-lex.next.string.indentation)). A
line holds any characters but a line break and `"""`, a `\` beginning
an escape ([`lex.next.string.escape`](#r-lex.next.string.escape)), an
interpolation
([`lex.next.string.interpolation`](#r-lex.next.string.interpolation))
or, before a line break or spaces and tabs and a line break, a
continuation
([`lex.next.string.continuation`](#r-lex.next.string.continuation)),
so that `"`, `""` and an escaped quote before two more, `\"""`, stand
in a line freely, and only three quotes together that no `\` escapes
end the string. The string's value is its lines, each without the
closing line's indentation and with its escapes read, joined by line
feeds: the line break after the opening `"""` and the one before the
closing line are not the string's own, so that a string of the one
line `  a` before a closing line indented by two spaces is `'a'`, and a
string without lines, its closing line directly after its opening one,
is the empty string, as a string of one empty line is. The closing
`"""` ends the token, and what follows it on its line is read as
tokens are. A string is read from its opening `"""` on, and the first
of these that the reading meets refuses it: an escape no rule takes
([`lex.next.string.escape.invalid`](#r-lex.next.string.escape.invalid));
`"""` after other text than spaces and tabs on its line, refused where
it stands, ``a multi-line string's closing `"""` stands on a line of
its own``; a continuation that ends the line before the closing line
([`lex.next.string.continuation`](#r-lex.next.string.continuation));
the end of the source, refused at the opening `"""`,
`unterminated multi-line string literal`; and, once the closing line is
read, a line that its indentation does not begin
([`lex.next.string.indentation`](#r-lex.next.string.indentation)). A
`"""` that no line break follows directly -- another character, a
space or a tab included, or the end of the source -- is refused where
it stands, ``a multi-line string's opening `"""` is followed by a line
break``: `"""abc"""` is refused at its first `"`, and so is `"""` that
a space and then a line break follow.

<!-- generated: lex.next.string.multi-line -->
```text
multiLineString ← "\"\"\"" lineEnding multiLineLine* indentation "\"\"\""
multiLineLine ← !(indentation "\"\"\"") (escape | !("\"\"\"" | "\\" | lineBreak) any)* (continuation !(indentation "\"\"\"") | lineEnding)
```
<!-- end generated -->

r[lex.next.string.indentation]
A multi-line string's closing line's spaces and tabs before its `"""`
are its indentation, a raw one's
([`lex.next.string.raw.multi-line`](#r-lex.next.string.raw.multi-line))
as an ordinary one's, and every line of the string begins with that
indentation, character for character, but a *blank* line: one that
holds nothing but spaces and tabs, or nothing at all. The indentation
is left out of every line that begins with it, the blank lines among
them, and a blank line that it does not begin is read as an empty line,
so that the lines `····a`, `······b`, an empty line and `··` before a
closing line `····"""`, each `·` a space, are the string
`'a\n··b\n\n'`. A line that is not blank and that the indentation
does not begin -- one indented by fewer characters, or by others, a tab
where the closing line has a space -- is refused at its start, ``a line
of a multi-line string does not begin with the indentation of its
closing `"""` ``; of several such lines, the first. The lines a
continuation joins are lines all the same, each beginning with the
indentation.

<!-- generated: lex.next.string.indentation -->
```text
indentation ← (" " | "\t")*
```
<!-- end generated -->

r[lex.next.string.line-ending]
A line break in a multi-line string, raw or not, is a line feed, a carriage return
and a line feed together, or a carriage return alone, as a line comment
ends at either ([`lex.comment.line`](#r-lex.comment.line)), and every
line break between two lines of its value is a line feed, so that a
source written with carriage returns and line feeds gives each string
the value it has with line feeds alone. A carriage return in a value is
written with its escape, `\r`.

<!-- generated: lex.next.string.line-ending -->
```text
lineEnding ← "\r\n" | "\n" | "\r"
```
<!-- end generated -->

r[lex.next.string.continuation]
In a multi-line string a `\` before a line break, directly or with
spaces and tabs between them, joins its line to the next: the `\`, the
spaces and tabs after it and the line break are not the string's own,
and the next line, still a line of the string, loses the indentation
as every line does, so that the lines `··a·\` and `··b` before a
closing line `··"""` are the string `'a·b'`, and the lines `··a\·` and
`··b` the string `'ab'`. A continuation that the closing line follows
would join nothing, since the last line break is never the string's
own, and is refused at its `\`, ``a continuation ends a multi-line
string's last line``; one that a blank line follows joins that line. A
`\` before a line break in a one-line string stays refused
([`lex.next.string.escape.invalid`](#r-lex.next.string.escape.invalid)),
with spaces and tabs between them or without.

<!-- generated: lex.next.string.continuation -->
```text
continuation ← "\\" indentation lineEnding
```
<!-- end generated -->

r[lex.next.string.interpolation]
In NewspeakNext a string that is not raw may hold *interpolations*: in
its text, `\(`, the tokens of an expression, and the `)` that closes
them, a `(` among the tokens counted, so that only a `)` that matches
none of the expression's own `(` closes the interpolation:
`'\((a + b) * c)'`. Such a string is read as several tokens: its
*head*, from its opening quote or `"""` through the `\(` of its first
interpolation; the tokens of each interpolation, read as tokens are
anywhere -- whitespace and comments among them, but no line break in a
one-line string's interpolation
([`lex.next.string.one-line`](#r-lex.next.string.one-line)) -- a
string among them holding interpolations of its own, so that
interpolations nest; and after the
`)` that closes each interpolation, a *middle*, from that `)` through
the `\(` of the next interpolation, or the string's *tail*, from that
`)` through its closing quote or `"""`. `"x = \(x)!"` is the head
`"x = \(`, the identifier `x` and the tail `)!"`, and `'\(a) and \(b)'`
the head `'\(`, `a`, the middle `) and \(`, `b` and the tail `)'`. The
text of a head, a middle and a tail is read as the string's text is,
its escapes taken ([`lex.next.string.escape`](#r-lex.next.string.escape)):
in a one-line string on the line it stands on
([`lex.next.string.one-line`](#r-lex.next.string.one-line)), in a
multi-line string as its lines
([`lex.next.string.multi-line`](#r-lex.next.string.multi-line)). The
lines of a multi-line string are the lines its text spans, across its
interpolations, and its closing line's indentation judges every one of
them ([`lex.next.string.indentation`](#r-lex.next.string.indentation));
a multi-line string's interpolation may span lines. Only the lines
that begin in the string's text are judged by that indentation and
stripped of it in the string's value; a line that begins inside an
interpolation belongs to the expression and is neither judged nor
stripped. After an interpolation the string's text is refused as it
would be there, a string the end of the source reaches before its
closing quote at that quote and under its rule: `'\(b)c` under
[`lex.next.string`](#r-lex.next.string). An interpolation that the end
of the source reaches before its `)` is refused at its string's opening
quote or `"""`, ``an interpolation is not closed by a `)` before the
end of the text``; of several such, only the innermost string's head is
refused, as the reading stops at every refusal. A raw string
([`lex.next.string.raw`](#r-lex.next.string.raw)) and a symbol's string
([`lex.next.symbol.quoted`](#r-lex.next.symbol.quoted)) hold no
interpolation: in a raw string `\(` is two characters of its text, and
in a symbol's string a `\` that `(` follows begins no escape
([`lex.next.string.escape.invalid`](#r-lex.next.string.escape.invalid)).
Newspeak3 has no interpolation: there `'\(x)'` is a string of five
characters. A head is read where a string with an interpolation begins,
before the longest token
([`lex.longest-token`](#r-lex.longest-token)); each production below
reads one of the pieces, a middle and a tail from just past their `)`:
a one-line string's by its quote, a multi-line string's lines whole
before the line the next `\(` stands on.

<!-- generated: lex.next.string.interpolation -->
```text
stringHead ← "'" singleQuotedPart | !"\"\"\"" "\"" doubleQuotedPart | "\"\"\"" lineEnding multiLinePart
singleQuotedPart ← (escape | !("'" | "\\" | lineBreak) any)* "\\("
doubleQuotedPart ← (escape | !("\"" | "\\" | lineBreak) any)* "\\("
linePart ← (escape | !("\"\"\"" | "\\" | lineBreak) any)* "\\("
multiLinePart ← multiLineLine* linePart
singleQuotedEnd ← (escape | !("'" | "\\" | lineBreak) any)* "'"
doubleQuotedEnd ← (escape | !("\"" | "\\" | lineBreak) any)* "\""
multiLineEnd ← multiLineLine+ indentation "\"\"\""
```
<!-- end generated -->

r[lex.next.string.raw]
In NewspeakNext a string literal may be *raw*: `r` directly followed by
its opening delimiter -- a `'`, or as many `#` as its text needs, none
included, and a `"` --, any characters but a line break, and its closing
delimiter, the same quote followed by as many `#` as the opening has:
`r'…'`, `r"…"`, `r#"…"#`, `r##"…"##`. No `\` begins an escape in it,
so that its value is the characters between its delimiters as they
stand: `r'C:\temp'` is the string `'C:\\temp'`, `r'\(x)'` holds no
interpolation
([`lex.next.string.interpolation`](#r-lex.next.string.interpolation)),
and `r'\'` is the string of one `\`. The string ends at
the first `"` that the opening's number of `#` follow: `r#"say "hi""#`
is `'say "hi"'`, `r##"a"#b"##` is `'a"#b'`, and in `r#"a"##b` the
string is `r#"a"#` and `#b` the symbol after it. A `#` stands only
before a `"`, never before a `'`. An `r` is a raw string's prefix only
where a token begins with it and a `'`, or `#`s and a `"`, follow it
directly: `rx'a'` is the identifier `rx` and the string `'a'`, `16r'a'`
the number `16` and the raw string `r'a'`, `r#foo` the identifier `r`
and the symbol `#foo`, and `r#'a'` the identifier `r` and the symbol
`#'a'`. Where the prefix stands the `r` is never an identifier: the
raw string is read or refused. `"""` after the `r` and its `#`s opens a
multi-line raw string wherever it stands
([`lex.next.string.raw.multi-line`](#r-lex.next.string.raw.multi-line)),
so that `r""` is the empty string where no third `"` follows it. A raw
string ends on the line it begins on: a line break before its closing
delimiter is refused where it stands
([`lex.next.string.one-line`](#r-lex.next.string.one-line)). A raw
string that the end of the source reaches before its closing delimiter
is refused at its `r`, `unterminated raw string literal`: `r'abc`,
`r#"a"` and `r##"a"#`. Newspeak3 has no raw string: there `r'a'` is the
identifier `r` and the string `'a'`.

<!-- generated: lex.next.string.raw -->
```text
rawString ← "r" ("'" (!("'" | lineBreak) any)* "'" | hashes:"#"* !"\"\"\"" "\"" (!("\"" hashes | lineBreak) any)* "\"" hashes)
```
<!-- end generated -->

r[lex.next.string.raw.multi-line]
A raw string may span several lines: `r`, its `#`s, `"""` followed
directly by a line break
([`lex.next.string.line-ending`](#r-lex.next.string.line-ending)), its
lines, each ended by a line break, and a closing line that holds nothing
before its closing delimiter -- `"""` and as many `#` as the opening
has -- but spaces and tabs: `r"""` … `"""` and `r#"""` … `"""#`. A
line holds any characters but a line break and the closing delimiter,
so that `\` and a `"""` that the opening's `#`s do not follow stand in
it as they are: there is no escape and no continuation. Its value is
read as a multi-line string's
([`lex.next.string.multi-line`](#r-lex.next.string.multi-line)): its
lines, each without the closing line's indentation
([`lex.next.string.indentation`](#r-lex.next.string.indentation)) and
otherwise as they stand, joined by line feeds, the line break after the
opening `"""` and the one before the closing line not the string's own.
A string is read from its `r` on, and the first of these that the
reading meets refuses it: the closing delimiter after other text than
spaces and tabs on its line, refused where it stands, ``a multi-line
string's closing `"""` stands on a line of its own``; the end of the
source, refused at its `r`, `unterminated multi-line string literal`;
and, once the closing line is read, a line that its indentation does not
begin ([`lex.next.string.indentation`](#r-lex.next.string.indentation)).
An opening `"""` that no line break follows directly is refused at its
`r`, ``a multi-line string's opening `"""` is followed by a line
break``: `r"""a"""` and `r#"""#`.

<!-- generated: lex.next.string.raw.multi-line -->
```text
rawMultiLineString ← "r" (hashes:"#"* "\"\"\"" lineEnding (!(indentation ("\"\"\"" hashes)) (!("\"\"\"" hashes | lineBreak) any)* lineEnding)* indentation ("\"\"\"" hashes))
```
<!-- end generated -->

r[lex.next.symbol.quoted]
In NewspeakNext a symbol quoted as a string is `#` followed directly by
a string of either quote
([`lex.next.string`](#r-lex.next.string)), its escapes applying, and
the symbol's text is the string's value: `#'a b'` and `#"a b"` are one
symbol, and `#'it\'s'` is the symbol `it's`. The other forms of
[`lex.symbol`](#r-lex.symbol) stay. A symbol's string is a one-line
string, so that `#"""` is a `#` that no symbol's form follows, refused
under [`lex.symbol`](#r-lex.symbol), before the multi-line string
`"""` begins; `#""` before anything but a `"` is the empty symbol. A
`#` before a string that is refused is refused as that string is, at the string's quote and under
its rule: `#'a` at its `'`, under
[`lex.next.string`](#r-lex.next.string).

<!-- generated: lex.next.symbol.quoted -->
```text
nextSymbol ← "#" (nextString | keyword+ | identifier | symbolSelector)
```
<!-- end generated -->

r[lex.next.caret-refused]
In NewspeakNext `^` is no token: a return is written with the word
`return` ([`syntax.next.return`](grammar.md#r-syntax.next.return)) and
a return type after the arrow `->`
([`syntax.next.return-type`](grammar.md#r-syntax.next.return-type)),
so a `^` outside a string, a symbol's string and a comment is refused
where it stands, `` `^` is not NewspeakNext syntax; a return is written
`return expression` and a return type `-> <Type>` ``, and the lexer
reads on after it. Inside a string, an interpolation's text and a
comment it is a character like any other.

r[lex.next.reserved-words]
NewspeakNext reserves the six words of
[`lex.reserved-words`](#r-lex.reserved-words) and `return`, which is
lexed as an identifier as they are. The grammar refuses it wherever it
would name a slot, a temporary, a parameter, a class or a type
parameter, or be assigned, and reads it at a statement's start as a
return; where a selector stands it is a name, so that a method may be
named `return` and `e return` sends it
([`syntax.reserved-word`](grammar.md#r-syntax.reserved-word)).

```spec-table next-reserved-words
return
```
