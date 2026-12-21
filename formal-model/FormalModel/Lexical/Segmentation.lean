import FormalModel.Dialect
import FormalModel.Lexical.Token
import FormalModel.Lexical.Productions

/-!
# The lexical structure as a declarative segmentation

The book's lexical rules (`docs/spec/language/lexical-structure.md`) as
relations over a text: each production of the chapter is an inductive
relation between two UTF-8 byte offsets, a token *candidate* is one the
productions derive at a position, a *lexeme* is the longest candidate
(`lex.longest-token`), and a text *segments* into its pieces read left to
right, ending at the first refusal or with the end-of-input token.

Each production is stated as the book reads it: "an optional or repeated
part is taken whenever it matches", so a repetition is greedy and an
optional part is taken exactly when it is complete; a lookahead `!x` is a
premise that `x` does not stand there. That makes every step of a
production forced by the text, so that a function can follow it and the
production is deterministic. The choice between productions -- which
token begins at a position -- is the longest candidate's, with the book's
exceptions stated as clauses of the candidates they exclude.

A lexeme needs the piece before it: a token's `joined` bit says whether
a token ends where it begins, and a radix number never follows the `-`
that is a number's sign. Neither is decided by the text at the position
alone -- the `)` before a token may close a comment, the `-` before a
digit may end the symbol `#-` -- so the relation takes the piece before.

The relations that choose among the productions -- the candidates, the
lexeme, the refusals and the segmentation -- take the dialect the text
is read in (`Dialect`), since the two dialects' lexical structures differ
(`docs/design/formal-model.md`, decision 33). A production is named by
its rule and reads no dialect: where the dialects differ inside a
production, it takes what differs as a parameter, as a number's digits
take whether a `_` may separate them (`separates`), and a rule of one
dialect alone is a constructor of the candidates, or of the refusals,
that names its dialect -- NewspeakNext's base prefixes and its refusal
of a separator no digit takes, each dialect's strings and their
refusals, and a symbol's string (`SymbolBody`), which takes the
dialect. NewspeakNext's strings read an escape by the book's production
itself, `Matches` of `escape` (`Productions.lean`), so that the
segmentation and the productions read it alike. A refusal needs the
piece before too: whether a number is refused depends on whether a radix
number may follow, which a sign before it decides.
-/

namespace FormalModel.Lexical

/-! ## Repetitions -/

/-- A greedy run of characters that `holds`, from `start` to the first
character that does not hold or the end (the book's `x*`, "taken
whenever it matches"). -/
inductive Run (text : String) (holds : Char → Bool) : Nat → Nat → Prop
  /-- The run ends where no character that holds begins. -/
  | stop (ends : characterIs text position holds = false) : Run text holds position position
  /-- The character at `position` holds, and the run goes on after it. -/
  | step (first : characterAt text position = some character) (holding : holds character = true)
      (rest : Run text holds (position + character.utf8Size) stop) :
      Run text holds position stop

/-- A greedy run of one or more characters that `holds` (the book's
`x+`). -/
inductive NonemptyRun (text : String) (holds : Char → Bool) : Nat → Nat → Prop
  | intro (first : characterAt text start = some character) (holding : holds character = true)
      (rest : Run text holds (start + character.utf8Size) stop) :
      NonemptyRun text holds start stop

/-! ## Comments -/

/-- The characters `(*`, which open a block comment. -/
def commentOpening : List Char := ['(', '*']

/-- The characters `*)`, which close a block comment. -/
def commentClosing : List Char := ['*', ')']

/-- The items of a block comment's text, from `start` to `stop`: nested
block comments and single characters. Every `(*` inside a comment opens
another, so a character item is neither the start of `(*` nor of `*)`,
and a `*)` ends the comment it stands in. -/
-- spec: lex.comment.block
inductive CommentItems (text : String) : Nat → Nat → Prop
  /-- No item. -/
  | empty : CommentItems text position position
  /-- A nested block comment, then further items. -/
  | nested (opens : standsAt text position commentOpening = true)
      (inner : CommentItems text (position + 2) middle)
      (closes : standsAt text middle commentClosing = true)
      (rest : CommentItems text (middle + 2) stop) :
      CommentItems text position stop
  /-- One character that opens and closes nothing, then further items. -/
  | character (first : characterAt text position = some character)
      (opensNothing : standsAt text position commentOpening = false)
      (closesNothing : standsAt text position commentClosing = false)
      (rest : CommentItems text (position + character.utf8Size) stop) :
      CommentItems text position stop

/-- A block comment from `start` to past its matching `*)`:
`blockComment ← "(*" (blockComment | !("*)" | "(*") any)* "*)"`. -/
-- spec: lex.comment.block
inductive BlockComment (text : String) : Nat → Nat → Prop
  | intro (opens : standsAt text start commentOpening = true)
      (items : CommentItems text (start + 2) middle)
      (closes : standsAt text middle commentClosing = true) :
      BlockComment text start (middle + 2)

/-- The items of a block comment from `position` reach the end of the
text before the comment closes: the comment is unclosed, or a comment
nested in it is. -/
-- spec: lex.comment.block
inductive CommentUnclosed (text : String) : Nat → Prop
  /-- The text ends inside the comment. -/
  | atEnd (ends : isEnd text position = true) : CommentUnclosed text position
  /-- A nested comment closes, and the items after it reach the end. -/
  | nestedClosed (opens : standsAt text position commentOpening = true)
      (inner : CommentItems text (position + 2) middle)
      (closes : standsAt text middle commentClosing = true)
      (rest : CommentUnclosed text (middle + 2)) :
      CommentUnclosed text position
  /-- A nested comment reaches the end unclosed. -/
  | nestedUnclosed (opens : standsAt text position commentOpening = true)
      (inner : CommentUnclosed text (position + 2)) :
      CommentUnclosed text position
  /-- A character, and the items after it reach the end. -/
  | character (first : characterAt text position = some character)
      (opensNothing : standsAt text position commentOpening = false)
      (closesNothing : standsAt text position commentClosing = false)
      (rest : CommentUnclosed text (position + character.utf8Size)) :
      CommentUnclosed text position

/-- The characters `///`, which begin a line comment. -/
def lineCommentOpening : List Char := ['/', '/', '/']

/-- A line comment: `///` and every character up to the next line feed
or carriage return or the end, `lineComment ← "///" (!lineBreak any)*`. -/
-- spec: lex.comment.line
inductive LineComment (text : String) : Nat → Nat → Prop
  | intro (opens : standsAt text start lineCommentOpening = true)
      (body : Run text (fun character => !isLineBreak character) (start + 3) stop) :
      LineComment text start stop

/-- Whether a block comment's text, between `(*` and `*)`, makes it a
metadata comment: past any whitespace, `:`, a tag of one or more
characters that are neither whitespace nor `:`, and a second `:`
(`metadataComment ← "(*" whitespace* ":" tag ":" payload "*)"`). The
whitespace is `lex.whitespace`'s five characters. -/
-- spec: lex.comment.metadata
def isMetadataText (characters : List Char) : Bool :=
  match characters.dropWhile isWhitespace with
  | ':' :: afterColon =>
    !(afterColon.takeWhile isTagCharacter).isEmpty &&
      (afterColon.dropWhile isTagCharacter).head? == some ':'
  | _ => false

/-- Whether the block comment from `start` to `stop` is a metadata
comment. -/
-- spec: lex.comment.metadata
def isMetadataComment (text : String) (start stop : Nat) : Bool :=
  isMetadataText (charactersBetween text (start + 2) (stop - 2))

/-! ## Names -/

/-- An identifier, `identifier ← (letter | "_") (letter | digit | "_")*`,
its repetition greedy. -/
-- spec: lex.identifier
inductive Identifier (text : String) : Nat → Nat → Prop
  | intro (first : characterAt text start = some character)
      (begins : isIdentifierStart character = true)
      (rest : Run text isIdentifierPart (start + character.utf8Size) stop) :
      Identifier text start stop

/-- Whether a character that follows a keyword's `:` makes it no
keyword: a second `:` or `=`. -/
-- spec: lex.keyword
def isColonOrEquals (character : Char) : Bool :=
  character == ':' || character == '='

/-- A keyword, `keyword ← identifier ":" !(":" | "=")`. -/
-- spec: lex.keyword
inductive Keyword (text : String) : Nat → Nat → Prop
  | intro (name : Identifier text start nameStop)
      (colon : characterAt text nameStop = some ':')
      (alone : characterIs text (nameStop + 1) isColonOrEquals = false) :
      Keyword text start (nameStop + 1)

/-- A setter keyword, `setterKeyword ← identifier "::" !"="`. -/
-- spec: lex.setter-keyword
inductive SetterKeyword (text : String) : Nat → Nat → Prop
  | intro (name : Identifier text start nameStop)
      (colons : standsAt text nameStop [':', ':'] = true)
      (noEquals : characterIs text (nameStop + 2) (· == '=') = false) :
      SetterKeyword text start (nameStop + 2)

/-- The kind of the token an identifier from `start` to `stop` is: the
word's own token for `class`, `public`, `protected` and `private`, an
identifier for every other word, the reserved words and `lazy`
included. -/
-- spec: lex.reserved-words
-- spec: lex.unreserved-words
def wordKind (text : String) (start stop : Nat) : TokenKind :=
  (wordToken (String.ofList (charactersBetween text start stop))).getD .identifier

/-! ## Operators -/

/-- Whether a binary selector goes on at `position`: a special character
stands there that does not begin `///`. -/
-- spec: lex.binary-selector
def continuesSelector (text : String) (position : Nat) : Bool :=
  characterIs text position isSpecialCharacter && !standsAt text position lineCommentOpening

/-- The rest of a binary selector, greedy:
`(!"///" specialCharacter)*`. -/
-- spec: lex.binary-selector
inductive SelectorRest (text : String) : Nat → Nat → Prop
  | stop (ends : continuesSelector text position = false) : SelectorRest text position position
  | step (goesOn : continuesSelector text position = true)
      (rest : SelectorRest text (position + 1) stop) :
      SelectorRest text position stop

/-- Whether a dialect reads the bar by maximal munch, as every other
special character: only NewspeakNext does. -/
-- spec: lex.next.binary-selector
def munchesBars (dialect : Dialect) : Bool :=
  dialect == .newspeakNext

/-- A binary selector outside a symbol. Newspeak3's,
`binarySelector ← !"||" symbolSelector`: two `|` are the token `||`,
which the grammar takes as a binary selector or as `doublevbar` by
where it stands. NewspeakNext's, where `munched`,
`nextBinarySelector ← symbolSelector`: the bar is read by maximal munch
(`lex.next.binary-selector`). In both a line comment begins wherever
`///` stands (`lex.comment.line`), so no binary selector contains
`///`, at its start or later. -/
-- spec: lex.binary-selector
-- spec: lex.next.binary-selector
-- spec: lex.comment.line
inductive BinarySelector (munched : Bool) (text : String) : Nat → Nat → Prop
  | intro (first : characterAt text start = some character)
      (begins : startsBinarySelector character = true)
      (noComment : standsAt text start lineCommentOpening = false)
      (noBars : (standsAt text start ['|', '|'] && !munched) = false)
      (rest : SelectorRest text (start + 1) stop) :
      BinarySelector munched text start stop

/-- A symbol's binary selector, §4.2's `binSel` but for `///`,
`symbolSelector ← !"///" ("-" | specialCharacter) (!"///" specialCharacter)*`:
no token `||` is read after a `#`, so the selector may begin with `||`
(`#||`, `#||>`), and it ends before `///` as every binary selector
does. -/
-- spec: lex.binary-selector
-- spec: lex.symbol
-- spec: lex.comment.line
inductive SymbolSelector (text : String) : Nat → Nat → Prop
  | intro (first : characterAt text start = some character)
      (begins : startsBinarySelector character = true)
      (noComment : standsAt text start lineCommentOpening = false)
      (rest : SelectorRest text (start + 1) stop) :
      SymbolSelector text start stop

/-- The characters a binary selector cannot be alone: where it would be
exactly `=`, `<`, `>` or `|`, the token is the punctuation of that
name. -/
-- spec: lex.binary-selector
def isPunctuationAlone (character : Char) : Bool :=
  character == '=' || character == '<' || character == '>' || character == '|'

/-- Whether a binary selector from `start` to `stop`, its first
character `character`, is punctuation instead: exactly `=`, `<`, `>` or
`|`, and where the bar is read by maximal munch, exactly `||`
(`lex.next.binary-selector`). -/
-- spec: lex.binary-selector
-- spec: lex.next.binary-selector
def selectorIsPunctuation (munched : Bool) (text : String) (start stop : Nat)
    (character : Char) : Bool :=
  (stop == start + 1 && isPunctuationAlone character) ||
    (standsAt text start ['|', '|'] && munched && stop == start + 2)

/-- The words `dialect` reserves: Newspeak3's six, and in NewspeakNext
`return` besides (`lex.next.reserved-words`). -/
-- spec: lex.reserved-words
-- spec: lex.next.reserved-words
def reservedWordsOf : Dialect → List String
  | .newspeak3 => reservedWords
  | .newspeakNext => reservedWords ++ nextReservedWords

/-- NewspeakNext reserves seven words, none twice. -/
-- spec: lex.next.reserved-words
theorem next_reserved_words_are_seven :
    (reservedWordsOf .newspeakNext).length = 7 ∧ (reservedWordsOf .newspeakNext).Nodup := by
  decide

/-- Whether the punctuation token `spelling` is one of `dialect`'s:
NewspeakNext has no mixin operator `<:` (`lex.next.binary-selector`)
and no `^` (`lex.next.caret-refused`). -/
-- spec: lex.punctuation
-- spec: lex.next.binary-selector
-- spec: lex.next.caret-refused
def isPunctuationOf (dialect : Dialect) (spelling : String) : Bool :=
  !((spelling == "<:" || spelling == "^") && munchesBars dialect)

/-- Whether the punctuation `spelling` gives way at `start` to another
reading the book states: `(` that `*` follows opens a block comment
(`lex.comment.block`), and `:` that `=` follows is the refused `:=`
(`lex.assignment-refused`). -/
-- spec: lex.comment.block
-- spec: lex.assignment-refused
def punctuationGivesWay (text : String) (start : Nat) (spelling : String) : Bool :=
  (spelling == "(" && standsAt text start commentOpening) ||
    (spelling == ":" && standsAt text start [':', '='])

/-- Every punctuation token is spelled in ASCII, so that its characters
are its bytes and a punctuation token ends its length in characters
after its start. -/
-- spec: lex.source
-- spec: lex.punctuation
theorem punctuation_is_ascii :
    punctuation.all (fun entry => entry.fst.toList.all isAscii) = true := by decide

/-! ## Numbers -/

/-- An optional `-`, taken whenever it stands. -/
-- spec: lex.number
-- spec: lex.number.radix
inductive OptionalMinus (text : String) : Nat → Nat → Prop
  | taken (minus : characterAt text position = some '-') : OptionalMinus text position (position + 1)
  | absent (noMinus : characterIs text position (· == '-') = false) :
      OptionalMinus text position position

/-- Whether a fraction of digits that `isDigitOf` holds for is complete
at `position`: `.` and a digit. A number's fraction is taken only when
it is complete. -/
-- spec: lex.number
def fractionFollows (text : String) (isDigitOf : Char → Bool) (position : Nat) : Bool :=
  characterIs text position (· == '.') && characterIs text (position + 1) isDigitOf

/-- Whether a dialect's numbers take a `_` between two digits: only
NewspeakNext's do. -/
-- spec: lex.next.number.separator
def separates (dialect : Dialect) : Bool :=
  dialect == .newspeakNext

/-- The rest of a run of digits that `isDigitOf` holds for, from
`position` to the first character that continues it not: a digit, or,
where `separated`, a `_` that such a digit follows. -/
-- spec: lex.number
-- spec: lex.next.number.separator
inductive DigitsRest (separated : Bool) (text : String) (isDigitOf : Char → Bool) :
    Nat → Nat → Prop
  /-- The run ends where neither a digit nor a separator a digit
  follows stands. -/
  | stop (noDigit : characterIs text position isDigitOf = false)
      (noSeparator : (separated && characterIs text position (· == '_') &&
        characterIs text (position + 1) isDigitOf) = false) :
      DigitsRest separated text isDigitOf position position
  /-- A digit, and the run goes on after it. -/
  | digit (first : characterAt text position = some character)
      (holding : isDigitOf character = true)
      (rest : DigitsRest separated text isDigitOf (position + character.utf8Size) stop) :
      DigitsRest separated text isDigitOf position stop
  /-- A separator a digit follows, and the run goes on at that digit. -/
  | separator (separating : separated = true) (underscore : characterAt text position = some '_')
      (digitAfter : characterIs text (position + 1) isDigitOf = true)
      (rest : DigitsRest separated text isDigitOf (position + 1) stop) :
      DigitsRest separated text isDigitOf position stop

/-- A greedy run of digits that `isDigitOf` holds for, one or more, and,
where `separated`, a `_` between two of them, one at a time: Newspeak3's
`digit+`, NewspeakNext's `digit ("_"? digit)*`. -/
-- spec: lex.number
-- spec: lex.next.number.separator
inductive Digits (separated : Bool) (text : String) (isDigitOf : Char → Bool) :
    Nat → Nat → Prop
  | intro (first : characterAt text start = some character) (holding : isDigitOf character = true)
      (rest : DigitsRest separated text isDigitOf (start + character.utf8Size) stop) :
      Digits separated text isDigitOf start stop

/-- An optional fraction, `("." digits)?`, taken only when it is
complete. -/
-- spec: lex.number
-- spec: lex.number.radix
inductive Fraction (separated : Bool) (text : String) (isDigitOf : Char → Bool) :
    Nat → Nat → Prop
  | taken (dot : characterAt text position = some '.')
      (digits : Digits separated text isDigitOf (position + 1) stop) :
      Fraction separated text isDigitOf position stop
  | absent (incomplete : fractionFollows text isDigitOf position = false) :
      Fraction separated text isDigitOf position position

/-- Whether an exponent is complete at `position`: `e`, an optional `-`
and a digit. A number's exponent is taken only when it is complete. -/
-- spec: lex.number
def exponentFollows (text : String) (position : Nat) : Bool :=
  characterIs text position (· == 'e') &&
    (characterIs text (position + 1) isDigit ||
      (characterIs text (position + 1) (· == '-') && characterIs text (position + 2) isDigit))

/-- An optional exponent, `exponent ← "e" "-"? digits`, taken only when
it is complete. -/
-- spec: lex.number
inductive Exponent (separated : Bool) (text : String) : Nat → Nat → Prop
  | taken (letter : characterAt text position = some 'e')
      (sign : OptionalMinus text (position + 1) digitsStart)
      (digits : Digits separated text isDigit digitsStart stop) :
      Exponent separated text position stop
  | absent (incomplete : exponentFollows text position = false) :
      Exponent separated text position position

/-- A decimal number without its sign,
`digits ("." digits)? exponent?`. -/
-- spec: lex.number
inductive DecimalNumber (separated : Bool) (text : String) : Nat → Nat → Prop
  | intro (digits : Digits separated text isDigit start integerStop)
      (fraction : Fraction separated text isDigit integerStop fractionStop)
      (exponent : Exponent separated text fractionStop stop) :
      DecimalNumber separated text start stop

/-- A radix number,
`digits "r" "-"? extendedDigits ("." extendedDigits)? exponent?`. Its
`r` and what follows are taken only when an extended digit follows the
`r` or its `-`; whether the radix and the digits are valid is the
grammar's (`syntax.literal.number`), so `16rZZ` is one token. -/
-- spec: lex.number.radix
inductive RadixNumber (separated : Bool) (text : String) : Nat → Nat → Prop
  | intro (radix : Digits separated text isDigit start radixStop)
      (letter : characterAt text radixStop = some 'r')
      (sign : OptionalMinus text (radixStop + 1) digitsStart)
      (digits : Digits separated text isExtendedDigit digitsStart integerStop)
      (fraction : Fraction separated text isExtendedDigit integerStop fractionStop)
      (exponent : Exponent separated text fractionStop stop) :
      RadixNumber separated text start stop

/-- A NewspeakNext integer after a base prefix, `"0" ("x"
hexadecimalDigits | "o" octalDigits | "b" binaryDigits)`, its digits
separated as every NewspeakNext number's are; taken only when a digit of
its base follows the letter, so `0x` is `0` and `x`. -/
-- spec: lex.next.number.prefix
inductive PrefixedNumber (text : String) : Nat → Nat → Prop
  | intro (zero : characterAt text start = some '0')
      (letter : characterAt text (start + 1) = some base)
      (prefixes : baseDigits base = some isBaseDigit)
      (digits : Digits true text isBaseDigit (start + 2) stop) :
      PrefixedNumber text start stop

/-- A NewspeakNext number's readings at `start`, a decimal number, a
radix number where no sign is before it (`afterSign`, as
`Candidate.radixNumber` excludes one) and a number after a base
prefix, each ending at `stop`. -/
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
inductive NumberReading (text : String) (afterSign : Bool) (start : Nat) : Nat → Prop
  | decimal (number : DecimalNumber true text start stop) : NumberReading text afterSign start stop
  | radix (number : RadixNumber true text start stop) (notAfterSign : afterSign = false) :
      NumberReading text afterSign start stop
  | prefixed (number : PrefixedNumber text start stop) : NumberReading text afterSign start stop

/-- Whether a separator no digit takes follows the number from `start`
to `stop`: `__` or `_.`, or, after the number `0`, a base prefix's
letter and `_`, as in `0x_FF`. -/
-- spec: lex.next.number.separator
def misplacedAfter (text : String) (start stop : Nat) : Bool :=
  standsAt text stop ['_', '_'] || standsAt text stop ['_', '.'] ||
    (stop == start + 1 && characterAt text start == some '0' &&
      (standsAt text stop ['x', '_'] || standsAt text stop ['o', '_'] ||
        standsAt text stop ['b', '_']))

/-- Whether the numbers at `start` stand as numbers in `dialect`: in
NewspeakNext no reading of them is followed by a separator no digit
takes, which refuses them instead; in Newspeak3 always. -/
-- spec: lex.next.number.separator
def NumberPlaced (dialect : Dialect) (text : String) (afterSign : Bool) (start : Nat) : Prop :=
  dialect = .newspeakNext →
    ∀ stop, NumberReading text afterSign start stop → misplacedAfter text start stop = false

/-! ## Strings -/

/-- The characters `''`, a quote written twice inside a single-quoted
string. -/
def doubledQuote : List Char := ['\'', '\'']

/-- A single-quoted string after its opening quote, to past its closing
one: `("''" | !"'" any)* "'"`. A doubled quote is taken whenever it
stands, so the string closes at a quote that no quote follows. -/
-- spec: lex.string.single-quoted
inductive SingleQuotedRest (text : String) : Nat → Nat → Prop
  | close (quote : characterAt text position = some '\'')
      (single : standsAt text position doubledQuote = false) :
      SingleQuotedRest text position (position + 1)
  | doubled (quotes : standsAt text position doubledQuote = true)
      (rest : SingleQuotedRest text (position + 2) stop) :
      SingleQuotedRest text position stop
  | character (first : characterAt text position = some character) (notQuote : character ≠ '\'')
      (rest : SingleQuotedRest text (position + character.utf8Size) stop) :
      SingleQuotedRest text position stop

/-- A single-quoted string after its opening quote reaches the end of
the text unclosed. -/
-- spec: lex.string.single-quoted
inductive SingleQuotedUnclosed (text : String) : Nat → Prop
  | atEnd (ends : isEnd text position = true) : SingleQuotedUnclosed text position
  | doubled (quotes : standsAt text position doubledQuote = true)
      (rest : SingleQuotedUnclosed text (position + 2)) :
      SingleQuotedUnclosed text position
  | character (first : characterAt text position = some character) (notQuote : character ≠ '\'')
      (rest : SingleQuotedUnclosed text (position + character.utf8Size)) :
      SingleQuotedUnclosed text position

/-- Whether the one-character form of a double-quoted string stands at
`start`, the opening `"` there: any one character, then `"`. -/
-- spec: lex.string.one-character
def oneCharacterStringAt (text : String) (start : Nat) : Bool :=
  match characterAt text (start + 1) with
  | some character => characterAt text (start + 1 + character.utf8Size) == some '"'
  | none => false

/-- A double-quoted string after its opening quote, in its general form:
any characters but `"`, and `"`. -/
-- spec: lex.string.double-quoted
inductive DoubleQuotedRest (text : String) : Nat → Nat → Prop
  | close (quote : characterAt text position = some '"') :
      DoubleQuotedRest text position (position + 1)
  | character (first : characterAt text position = some character) (notQuote : character ≠ '"')
      (rest : DoubleQuotedRest text (position + character.utf8Size) stop) :
      DoubleQuotedRest text position stop

/-- A double-quoted string's general form after its opening quote
reaches the end of the text unclosed. -/
-- spec: lex.string.double-quoted
inductive DoubleQuotedUnclosed (text : String) : Nat → Prop
  | atEnd (ends : isEnd text position = true) : DoubleQuotedUnclosed text position
  | character (first : characterAt text position = some character) (notQuote : character ≠ '"')
      (rest : DoubleQuotedUnclosed text (position + character.utf8Size)) :
      DoubleQuotedUnclosed text position

/-- A double-quoted string from its opening quote,
`doubleQuotedString ← "\"" any "\"" | "\"" (!"\"" any)* "\""`: the
one-character form first, whatever the character, `"` included; the
general form only where the first does not match. -/
-- spec: lex.string.double-quoted
-- spec: lex.string.one-character
inductive DoubleQuoted (text : String) : Nat → Nat → Prop
  | oneCharacter (opens : characterAt text start = some '"')
      (inner : characterAt text (start + 1) = some character)
      (closes : characterAt text (start + 1 + character.utf8Size) = some '"') :
      DoubleQuoted text start (start + 2 + character.utf8Size)
  | general (opens : characterAt text start = some '"')
      (notOneCharacter : oneCharacterStringAt text start = false)
      (rest : DoubleQuotedRest text (start + 1) stop) :
      DoubleQuoted text start stop

/-! ## NewspeakNext's strings -/

/-- A NewspeakNext string after its opening `quote`, to past its closing
one, on one line: `(escape | !(quote | "\\" | lineBreak) any)* quote`.
An escape, the book's production (`r[lex.next.string.escape]`), is taken
wherever it stands, so a quote never closes the string after a `\`
that escapes it. -/
-- spec: lex.next.string
-- spec: lex.next.string.escape
-- spec: lex.next.string.one-line
inductive NextStringRest (quote : Char) (text : String) : Nat → Nat → Prop
  | close (closes : characterAt text position = some quote) :
      NextStringRest quote text position (position + quote.utf8Size)
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : NextStringRest quote text next stop) :
      NextStringRest quote text position stop
  | character (first : characterAt text position = some character) (notQuote : character ≠ quote)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (rest : NextStringRest quote text (position + character.utf8Size) stop) :
      NextStringRest quote text position stop

/-- The `\(` that opens an interpolation in a NewspeakNext string
(`r[lex.next.string.interpolation]`). -/
-- spec: lex.next.string.interpolation
def interpolationOpening : List Char := ['\\', '(']

/-- A NewspeakNext string after its opening `quote`, or after the `)`
that closes an interpolation, to past the `\(` of its next
interpolation, on one line:
`(escape | !(quote | "\\" | lineBreak) any)* "\\("`. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.escape
inductive NextStringHead (quote : Char) (text : String) : Nat → Nat → Prop
  | opening (opens : standsAt text position interpolationOpening = true) :
      NextStringHead quote text position (position + 2)
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : NextStringHead quote text next stop) :
      NextStringHead quote text position stop
  | character (first : characterAt text position = some character) (notQuote : character ≠ quote)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (rest : NextStringHead quote text (position + character.utf8Size) stop) :
      NextStringHead quote text position stop

/-- A NewspeakNext string after its opening `quote`, opened at
`opening`, refused at the first problem met: the end of the text, which
`lex.next.string` refuses at its opening quote; a line break, which
`lex.next.string.one-line` refuses where it stands; and a `\` that
begins no escape, which `lex.next.string.escape.invalid` refuses there,
but the `\(` of an interpolation where the string `interpolates` --
a string does, a quoted symbol does not. -/
-- spec: lex.next.string
-- spec: lex.next.string.escape.invalid
-- spec: lex.next.string.one-line
-- spec: lex.next.string.interpolation
inductive NextStringFails (quote : Char) (interpolates : Bool) (text : String) (opening : Nat) :
    Nat → Refusal → Prop
  | atEnd (ends : isEnd text position = true) :
      NextStringFails quote interpolates text opening position ⟨.nextString, opening⟩
  | lineBreak (first : characterAt text position = some character)
      (breaks : isLineBreak character = true) :
      NextStringFails quote interpolates text opening position ⟨.nextStringOneLine, position⟩
  | invalidEscape (backslash : characterAt text position = some '\\')
      (invalid : Matches text position (.rule .escape) none)
      (notOpening : interpolates = false ∨ standsAt text position interpolationOpening = false) :
      NextStringFails quote interpolates text opening position
        ⟨.nextStringEscapeInvalid, position⟩
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : NextStringFails quote interpolates text opening next refused) :
      NextStringFails quote interpolates text opening position refused
  | character (first : characterAt text position = some character) (notQuote : character ≠ quote)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (rest :
        NextStringFails quote interpolates text opening (position + character.utf8Size) refused) :
      NextStringFails quote interpolates text opening position refused

/-! ## NewspeakNext's multi-line strings -/

/-- A space or a tab: what a multi-line string's indentation is made of
(`r[lex.next.string.indentation]`). -/
-- spec: lex.next.string.indentation
def isIndentation (character : Char) : Bool :=
  character == ' ' || character == '\t'

/-- A line break of a multi-line string, `"\r\n" | "\n" | "\r"`: a
carriage return and a line feed together one, either alone one. -/
-- spec: lex.next.string.line-ending
inductive LineEnding (text : String) : Nat → Nat → Prop
  | carriageReturnLineFeed (stands : standsAt text position ['\r', '\n'] = true) :
      LineEnding text position (position + 2)
  | lineFeed (first : characterAt text position = some '\n') :
      LineEnding text position (position + 1)
  | carriageReturn (first : characterAt text position = some '\r')
      (alone : standsAt text position ['\r', '\n'] = false) :
      LineEnding text position (position + 1)

/-- A continuation of a multi-line string's line,
`"\\" indentation lineEnding`: a `\`, spaces and tabs and a line break,
from the `\` at `position` to past the line break
(`r[lex.next.string.continuation]`). -/
-- spec: lex.next.string.continuation
inductive Continuation (text : String) : Nat → Nat → Prop
  | intro (backslash : characterAt text position = some '\\')
      (spaces : Run text isIndentation (position + 1) middle)
      (ending : LineEnding text middle next) : Continuation text position next

/-- Whether the line at `position` is a multi-line string's closing
line: spaces and tabs, then `"""`. -/
-- spec: lex.next.string.multi-line
def closesAt (text : String) (position : Nat) : Bool :=
  match restAt text position with
  | some rest => tripleQuote.isPrefixOf (rest.dropWhile isIndentation)
  | none => false

/-- A line of a multi-line string from `position` to past its line
break, the start of the next line: escapes and any characters but a
line break, a `\` and the first `"` of `"""`, then a line break, or a
continuation that the closing line does not follow, which joins the
line to the next (`r[lex.next.string.continuation]`). A `\` before
spaces, tabs and a line break begins no escape, since no escape
character is one of them. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.escape
-- spec: lex.next.string.continuation
inductive LineRest (text : String) : Nat → Nat → Prop
  | ending (ending : LineEnding text position next) : LineRest text position next
  | continuation (continued : Continuation text position next)
      (notLast : closesAt text next = false) : LineRest text position next
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : LineRest text next stop) : LineRest text position stop
  | character (first : characterAt text position = some character)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position tripleQuote = false)
      (rest : LineRest text (position + character.utf8Size) stop) :
      LineRest text position stop

/-- A line of a multi-line string opened at `opening`, from `position`
on, refused at the first problem met: the end of the text, which
`lex.next.string.multi-line` refuses at the opening `"""`; a `"""`
after other text on its line, which it refuses where it stands; a
`\` that begins no escape, no continuation and no interpolation, which
`lex.next.string.escape.invalid` refuses there; and a continuation
that the closing line follows, which `lex.next.string.continuation`
refuses at its `\`. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.escape.invalid
-- spec: lex.next.string.continuation
inductive LineRestFails (text : String) (opening : Nat) : Nat → Refusal → Prop
  | atEnd (ends : isEnd text position = true) :
      LineRestFails text opening position ⟨.nextStringMultiLine, opening⟩
  | closing (stands : standsAt text position tripleQuote = true) :
      LineRestFails text opening position ⟨.nextStringMultiLine, position⟩
  | invalidEscape (backslash : characterAt text position = some '\\')
      (notContinuation : ¬∃ next, Continuation text position next)
      (invalid : Matches text position (.rule .escape) none)
      (notOpening : standsAt text position interpolationOpening = false) :
      LineRestFails text opening position ⟨.nextStringEscapeInvalid, position⟩
  | lastContinuation (continued : Continuation text position next)
      (last : closesAt text next = true) :
      LineRestFails text opening position ⟨.nextStringContinuation, position⟩
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : LineRestFails text opening next refused) :
      LineRestFails text opening position refused
  | character (first : characterAt text position = some character)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position tripleQuote = false)
      (rest : LineRestFails text opening (position + character.utf8Size) refused) :
      LineRestFails text opening position refused

/-- A multi-line string's lines from the start of one to its closing
line: the start of each line, the closing line's indentation, its
spaces and tabs, and the closing line's start. A line that is no closing
line is read from its start, its indentation among its characters. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
inductive MultiLineLines (text : String) : Nat → List Nat → List Char → Nat → Prop
  | closing (indented : indentation.all isIndentation = true)
      (closes : standsAt text position (indentation ++ tripleQuote) = true) :
      MultiLineLines text position [] indentation position
  | line (notClosing : closesAt text position = false) (line : LineRest text position next)
      (rest : MultiLineLines text next lines indentation closingStart) :
      MultiLineLines text position (position :: lines) indentation closingStart

/-- A multi-line string's lines from the start of one, opened at
`opening`, refused at the first problem met in a line. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.escape.invalid
inductive MultiLineFails (text : String) (opening : Nat) : Nat → Refusal → Prop
  | line (notClosing : closesAt text position = false) (line : LineRest text position next)
      (rest : MultiLineFails text opening next refused) :
      MultiLineFails text opening position refused
  | lineFails (notClosing : closesAt text position = false)
      (fails : LineRestFails text opening position refused) :
      MultiLineFails text opening position refused

/-- Whether characters, a line's from its start on, hold nothing but
spaces and tabs before the line break or the end. -/
def blankRest : List Char → Bool
  | [] => true
  | character :: after =>
    if isLineBreak character then true else isIndentation character && blankRest after

/-- Whether the line at `line` is blank: nothing but spaces and tabs
before its line break (`r[lex.next.string.indentation]`). -/
-- spec: lex.next.string.indentation
def isBlankLine (text : String) (line : Nat) : Bool :=
  match restAt text line with
  | some rest => blankRest rest
  | none => false

/-- Whether the line at `line` begins with the closing line's
`indentation` or is blank (`r[lex.next.string.indentation]`). -/
-- spec: lex.next.string.indentation
def lineIndented (text : String) (indentation : List Char) (line : Nat) : Bool :=
  isBlankLine text line || standsAt text line indentation

/-- A NewspeakNext multi-line string from its opening `"""` to past its
closing one: `"""`, a line break, its lines and its closing line, each
line beginning with the closing line's indentation or blank. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
inductive MultiLineString (text : String) (start : Nat) : Nat → Prop
  | intro (opens : standsAt text start tripleQuote = true)
      (ending : LineEnding text (start + 3) first)
      (lines : MultiLineLines text first starts indentation closingStart)
      (indented : starts.all (lineIndented text indentation) = true) :
      MultiLineString text start (closingStart + byteLength (indentation ++ tripleQuote))

/-- A NewspeakNext multi-line string opened at `opening` refused: a
`"""` that no line break follows directly, at it; the first problem met
in a line; or, once its closing line is read, the first line that the
closing line's indentation does not begin and that is not blank, at
that line's start. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
inductive MultiLineRefused (text : String) (opening : Nat) : Refusal → Prop
  | noLineBreak (opens : standsAt text opening tripleQuote = true)
      (notBreak : characterIs text (opening + 3) isLineBreak = false) :
      MultiLineRefused text opening ⟨.nextStringMultiLine, opening⟩
  | fails (opens : standsAt text opening tripleQuote = true)
      (ending : LineEnding text (opening + 3) first)
      (fails : MultiLineFails text opening first refused) :
      MultiLineRefused text opening refused
  | unindented (opens : standsAt text opening tripleQuote = true)
      (ending : LineEnding text (opening + 3) first)
      (lines : MultiLineLines text first starts indentation closingStart)
      (unindented : starts.find? (fun line => !lineIndented text indentation line) = some line) :
      MultiLineRefused text opening ⟨.nextStringIndentation, line⟩

/-- A line of a multi-line string from `position`, its start or the
`)` that closed an interpolation, to past the `\(` of an interpolation
on it: escapes and any characters but a line break, a `\` and the first
`"` of `"""`, then `\(` (`r[lex.next.string.interpolation]`). -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.interpolation
inductive LineHeadRest (text : String) : Nat → Nat → Prop
  | opening (opens : standsAt text position interpolationOpening = true) :
      LineHeadRest text position (position + 2)
  | escape (escaped : Matches text position (.rule .escape) (some next))
      (rest : LineHeadRest text next stop) : LineHeadRest text position stop
  | character (first : characterAt text position = some character)
      (notBackslash : character ≠ '\\') (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position tripleQuote = false)
      (rest : LineHeadRest text (position + character.utf8Size) stop) :
      LineHeadRest text position stop

/-- A multi-line string's lines from the start of one to past the `\(`
of an interpolation: the start of each line, the line the
interpolation stands in last, which is no closing line. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.interpolation
inductive MultiLineHeadLines (text : String) : Nat → List Nat → Nat → Prop
  | head (notClosing : closesAt text position = false) (line : LineHeadRest text position stop) :
      MultiLineHeadLines text position [position] stop
  | line (notClosing : closesAt text position = false) (line : LineRest text position next)
      (rest : MultiLineHeadLines text next lines stop) :
      MultiLineHeadLines text position (position :: lines) stop

/-! ## NewspeakNext's interpolations -/

/-- The text an interpolation's string goes on in: a one-line string's,
closed by its quote, or a multi-line string's. -/
-- spec: lex.next.string.interpolation
inductive InterpolatedForm where
  | quoted (quote : Char)
  | multiLine
  deriving DecidableEq, Repr

/-- An interpolation open where the reading stands: the form of its
string, the string's opening quote, how many of the expression's own
`(` are open, and, of a multi-line string, the start of every line of
its text read so far, the latest first, so that a line read is added in
one step however many stand before it, which its closing line's
indentation is judged against (`r[lex.next.string.indentation]`). -/
-- spec: lex.next.string.interpolation
structure Interpolation where
  form : InterpolatedForm
  opening : Nat
  parentheses : Nat
  lines : List Nat
  deriving DecidableEq, Repr

/-- Whether the reading at `position` closes the innermost open
interpolation: a `)` that none of its expression's own `(` takes. -/
-- spec: lex.next.string.interpolation
def closesInterpolation (stack : List Interpolation) (text : String) (position : Nat) : Bool :=
  match stack with
  | frame :: _ => frame.parentheses == 0 && characterIs text position (· == ')')
  | [] => false

/-- The open interpolations after `piece` is read inside them: a `(`
counted in the innermost, a `)` that does not close it uncounted. -/
-- spec: lex.next.string.interpolation
def countParentheses : List Interpolation → Piece → List Interpolation
  | frame :: outer, .token token =>
    if token.kind == .leftParenthesis then
      { frame with parentheses := frame.parentheses + 1 } :: outer
    else if token.kind == .rightParenthesis then
      { frame with parentheses := frame.parentheses - 1 } :: outer
    else frame :: outer
  | stack, _ => stack

/-- Whether the innermost open interpolation is a one-line string's,
whose whole literal, the interpolation included, stands on one line
(`r[lex.next.string.one-line]`). -/
-- spec: lex.next.string.one-line
-- spec: lex.next.string.interpolation
def innermostOneLine : List Interpolation → Bool
  | ⟨.quoted _, _, _, _⟩ :: _ => true
  | _ => false

/-- The first line break among the characters `rest`, which stand from
byte `position`, before byte `stop`: a line feed or a carriage return. -/
def lineBreakIn : List Char → Nat → Nat → Option Nat
  | [], _, _ => none
  | character :: others, position, stop =>
    if stop ≤ position then none
    else if character == '\n' || character == '\r' then some position
    else lineBreakIn others (position + character.utf8Size) stop

/-- The first line break of `text` from byte `start` to before byte
`stop`. -/
-- spec: lex.next.string.one-line
def lineBreakBetween (text : String) (start stop : Nat) : Option Nat :=
  match restAt text start with
  | some rest => lineBreakIn rest start stop
  | none => none

/-- Outside every interpolation a piece leaves none open. -/
theorem countParentheses_nil (piece : Piece) : countParentheses [] piece = [] := by
  cases piece <;> rfl

/-- A NewspeakNext string's head at `start`, to past the `\(` of its
first interpolation, with the interpolation it opens: a one-line string
of either quote, or a multi-line string, its lines to the interpolation
recorded. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.multi-line
inductive InterpolationHead (text : String) (start : Nat) : Nat → Interpolation → Prop
  | single (quote : characterAt text start = some '\'')
      (rest : NextStringHead '\'' text (start + 1) stop) :
      InterpolationHead text start stop ⟨.quoted '\'', start, 0, []⟩
  | double (quote : characterAt text start = some '"')
      (notMultiLine : standsAt text start tripleQuote = false)
      (rest : NextStringHead '"' text (start + 1) stop) :
      InterpolationHead text start stop ⟨.quoted '"', start, 0, []⟩
  | multiLine (opens : standsAt text start tripleQuote = true)
      (ending : LineEnding text (start + 3) first)
      (lines : MultiLineHeadLines text first starts stop) :
      InterpolationHead text start stop ⟨.multiLine, start, 0, starts.reverse⟩

/-- A string's text after the `)` that closes the interpolation
`frame`, from `position`, just past the `)`, to `stop`: past the `\(`
of the next interpolation, which leaves the string's interpolation open
as `some` frame, its lines read so far extended, or past the string's
closing quote or `"""`, `none`, once its lines, every one read since its
opening, are each indented as its closing line is or blank. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
inductive SegmentRead (text : String) (frame : Interpolation) :
    Nat → Nat → Option Interpolation → Prop
  | quotedMiddle (form : frame.form = .quoted quote)
      (rest : NextStringHead quote text position stop) :
      SegmentRead text frame position stop (some frame)
  | quotedTail (form : frame.form = .quoted quote)
      (rest : NextStringRest quote text position stop) :
      SegmentRead text frame position stop none
  | inlineMiddle (form : frame.form = .multiLine) (line : LineHeadRest text position stop) :
      SegmentRead text frame position stop (some frame)
  | linesMiddle (form : frame.form = .multiLine) (line : LineRest text position next)
      (lines : MultiLineHeadLines text next starts stop) :
      SegmentRead text frame position stop
        (some { frame with lines := starts.reverse ++ frame.lines })
  | linesTail (form : frame.form = .multiLine) (line : LineRest text position next)
      (lines : MultiLineLines text next starts indentation closingStart)
      (indented : (frame.lines.reverse ++ starts).all (lineIndented text indentation) = true) :
      SegmentRead text frame position (closingStart + byteLength (indentation ++ tripleQuote))
        none

/-- A string's text after the `)` that closes the interpolation
`frame`, from `position`, refused at the first problem met, as the
string would be there; or, once a multi-line string's closing line is
read, at the first of its lines, every one read since its opening, that
its indentation does not begin and that is not blank. -/
-- spec: lex.next.string.interpolation
-- spec: lex.next.string
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
inductive SegmentRefused (text : String) (frame : Interpolation) : Nat → Refusal → Prop
  | quoted (form : frame.form = .quoted quote)
      (fails : NextStringFails quote true text frame.opening position refused) :
      SegmentRefused text frame position refused
  | lineFails (form : frame.form = .multiLine)
      (fails : LineRestFails text frame.opening position refused) :
      SegmentRefused text frame position refused
  | linesFail (form : frame.form = .multiLine) (line : LineRest text position next)
      (fails : MultiLineFails text frame.opening next refused) :
      SegmentRefused text frame position refused
  | unindented (form : frame.form = .multiLine) (first : LineRest text position next)
      (lines : MultiLineLines text next starts indentation closingStart)
      (unindented :
        (frame.lines.reverse ++ starts).find? (fun line => !lineIndented text indentation line) =
          some line) :
      SegmentRefused text frame position ⟨.nextStringIndentation, line⟩

/-- The kind of the token a string's text after an interpolation is: a
middle where an interpolation follows it, a tail where the string ends. -/
-- spec: lex.next.string.interpolation
def segmentKind : Option Interpolation → TokenKind
  | some _ => .stringMiddle
  | none => .stringTail

/-- The open interpolations after a string's text after the innermost
of them: that one again where an interpolation follows, the outer ones
where the string ends. -/
-- spec: lex.next.string.interpolation
def afterSegment (outer : List Interpolation) : Option Interpolation → List Interpolation
  | some frame => frame :: outer
  | none => outer

/-! ## NewspeakNext's raw strings -/

/-- `count` `#`s, the number a raw string's opening and closing
delimiters repeat (`r[lex.next.string.raw]`). -/
-- spec: lex.next.string.raw
def hashSigns (count : Nat) : List Char := List.replicate count '#'

/-- A raw string's opening between double quotes, `r`, `count` `#`s and
`"`. -/
-- spec: lex.next.string.raw
def rawOpening (count : Nat) : List Char := 'r' :: hashSigns count ++ ['"']

/-- A multi-line raw string's opening, `r`, `count` `#`s and `"""`. -/
-- spec: lex.next.string.raw.multi-line
def rawMultiLineOpening (count : Nat) : List Char := 'r' :: hashSigns count ++ tripleQuote

/-- A multi-line raw string's closing delimiter, `"""` and `count`
`#`s. -/
-- spec: lex.next.string.raw.multi-line
def rawClosing (count : Nat) : List Char := tripleQuote ++ hashSigns count

/-- Whether a raw string's prefix begins `characters`: `r` directly
followed by `'`, or by `#`s and `"`. -/
-- spec: lex.next.string.raw
def rawPrefixOf : List Char → Bool
  | 'r' :: after => after.head? == some '\'' || (after.dropWhile (· == '#')).head? == some '"'
  | _ => false

/-- Whether a raw string's prefix stands at `position`. -/
-- spec: lex.next.string.raw
def rawPrefixAt (text : String) (position : Nat) : Bool :=
  match restAt text position with
  | some rest => rawPrefixOf rest
  | none => false

/-- Whether a raw string's prefix stands at `position` in `dialect`:
only NewspeakNext has raw strings, so that there the `r` is no
identifier. -/
-- spec: lex.next.string.raw
def rawPrefixStands (dialect : Dialect) (text : String) (position : Nat) : Bool :=
  dialect == .newspeakNext && rawPrefixAt text position

/-- A one-line raw string's characters after its opening delimiter, to
past its closing delimiter `closing`: any characters but a line break,
the first `closing` ending it. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.one-line
inductive RawRest (closing : List Char) (text : String) : Nat → Nat → Prop
  | close (closes : standsAt text position closing = true) :
      RawRest closing text position (position + byteLength closing)
  | character (first : characterAt text position = some character)
      (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position closing = false)
      (rest : RawRest closing text (position + character.utf8Size) stop) :
      RawRest closing text position stop

/-- A one-line raw string opened at `opening`, from `position` on,
refused at the first problem met: the end of the text, which
`lex.next.string.raw` refuses at its `r`, and a line break, which
`lex.next.string.one-line` refuses where it stands. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.one-line
inductive RawFails (closing : List Char) (text : String) (opening : Nat) : Nat → Refusal → Prop
  | atEnd (ends : isEnd text position = true) :
      RawFails closing text opening position ⟨.nextStringRaw, opening⟩
  | lineBreak (first : characterAt text position = some character)
      (breaks : isLineBreak character = true) :
      RawFails closing text opening position ⟨.nextStringOneLine, position⟩
  | character (first : characterAt text position = some character)
      (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position closing = false)
      (rest : RawFails closing text opening (position + character.utf8Size) refused) :
      RawFails closing text opening position refused

/-- A one-line raw string from its `r` to past its closing delimiter:
`r'…'`, or `r`, `#`s, `"`, its characters, `"` and as many `#`s, where
the `"` is no multi-line raw string's `"""`. -/
-- spec: lex.next.string.raw
inductive RawString (text : String) (start : Nat) : Nat → Prop
  | single (opens : standsAt text start ['r', '\''] = true)
      (rest : RawRest ['\''] text (start + 2) stop) : RawString text start stop
  | double (opens : standsAt text start (rawOpening count) = true)
      (notMultiLine : standsAt text (start + 1 + count) tripleQuote = false)
      (rest : RawRest ('"' :: hashSigns count) text (start + 2 + count) stop) :
      RawString text start stop

/-- A line of a multi-line raw string from `position` to past its line
break: any characters but a line break and the string's closing
delimiter `closing`, then a line break. -/
-- spec: lex.next.string.raw.multi-line
inductive RawLineRest (closing : List Char) (text : String) : Nat → Nat → Prop
  | ending (ending : LineEnding text position next) : RawLineRest closing text position next
  | character (first : characterAt text position = some character)
      (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position closing = false)
      (rest : RawLineRest closing text (position + character.utf8Size) stop) :
      RawLineRest closing text position stop

/-- A line of a multi-line raw string opened at `opening`, from
`position` on, refused at the first problem met: the end of the text,
at the `r`, and the closing delimiter after other text on its line,
where it stands. -/
-- spec: lex.next.string.raw.multi-line
inductive RawLineRestFails (closing : List Char) (text : String) (opening : Nat) :
    Nat → Refusal → Prop
  | atEnd (ends : isEnd text position = true) :
      RawLineRestFails closing text opening position ⟨.nextStringRawMultiLine, opening⟩
  | closing (stands : standsAt text position closing = true) :
      RawLineRestFails closing text opening position ⟨.nextStringRawMultiLine, position⟩
  | character (first : characterAt text position = some character)
      (notLineBreak : isLineBreak character = false)
      (notClosing : standsAt text position closing = false)
      (rest : RawLineRestFails closing text opening (position + character.utf8Size) refused) :
      RawLineRestFails closing text opening position refused

/-- Whether the line at `position` is a multi-line raw string's closing
line: spaces and tabs, then its closing delimiter `closing`. -/
-- spec: lex.next.string.raw.multi-line
def rawClosesAt (closing : List Char) (text : String) (position : Nat) : Bool :=
  match restAt text position with
  | some rest => closing.isPrefixOf (rest.dropWhile isIndentation)
  | none => false

/-- A multi-line raw string's lines from the start of one to its closing
line, as `MultiLineLines` states an ordinary one's. -/
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.indentation
inductive RawLines (closing : List Char) (text : String) : Nat → List Nat → List Char → Nat → Prop
  | closing (indented : indentation.all isIndentation = true)
      (closes : standsAt text position (indentation ++ closing) = true) :
      RawLines closing text position [] indentation position
  | line (notClosing : rawClosesAt closing text position = false)
      (line : RawLineRest closing text position next)
      (rest : RawLines closing text next lines indentation closingStart) :
      RawLines closing text position (position :: lines) indentation closingStart

/-- A multi-line raw string's lines from the start of one, opened at
`opening`, refused at the first problem met in a line. -/
-- spec: lex.next.string.raw.multi-line
inductive RawLinesFail (closing : List Char) (text : String) (opening : Nat) :
    Nat → Refusal → Prop
  | line (notClosing : rawClosesAt closing text position = false)
      (line : RawLineRest closing text position next)
      (rest : RawLinesFail closing text opening next refused) :
      RawLinesFail closing text opening position refused
  | lineFails (notClosing : rawClosesAt closing text position = false)
      (fails : RawLineRestFails closing text opening position refused) :
      RawLinesFail closing text opening position refused

/-- A multi-line raw string from its `r` to past its closing delimiter:
`r`, `#`s and `"""`, a line break, its lines and its closing line, each
line beginning with the closing line's indentation or blank. -/
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
inductive RawMultiLineString (text : String) (start : Nat) : Nat → Prop
  | intro (opens : standsAt text start (rawMultiLineOpening count) = true)
      (ending : LineEnding text (start + 4 + count) first)
      (lines : RawLines (rawClosing count) text first starts indentation closingStart)
      (indented : starts.all (lineIndented text indentation) = true) :
      RawMultiLineString text start
        (closingStart + byteLength (indentation ++ rawClosing count))

/-- A raw string opened at its `r`, `opening`, refused: a one-line raw
string's first problem; a multi-line raw string's `"""` that no line
break follows directly, at the `r`; the first problem met in one of its
lines; or, once its closing line is read, the first line that the
closing line's indentation does not begin and that is not blank, at
that line's start. -/
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.indentation
inductive RawRefused (text : String) (opening : Nat) : Refusal → Prop
  | single (opens : standsAt text opening ['r', '\''] = true)
      (fails : RawFails ['\''] text opening (opening + 2) refused) :
      RawRefused text opening refused
  | double (opens : standsAt text opening (rawOpening count) = true)
      (notMultiLine : standsAt text (opening + 1 + count) tripleQuote = false)
      (fails : RawFails ('"' :: hashSigns count) text opening (opening + 2 + count) refused) :
      RawRefused text opening refused
  | noLineBreak (opens : standsAt text opening (rawMultiLineOpening count) = true)
      (notBreak : characterIs text (opening + 4 + count) isLineBreak = false) :
      RawRefused text opening ⟨.nextStringRawMultiLine, opening⟩
  | fails (opens : standsAt text opening (rawMultiLineOpening count) = true)
      (ending : LineEnding text (opening + 4 + count) first)
      (fails : RawLinesFail (rawClosing count) text opening first refused) :
      RawRefused text opening refused
  | unindented (opens : standsAt text opening (rawMultiLineOpening count) = true)
      (ending : LineEnding text (opening + 4 + count) first)
      (lines : RawLines (rawClosing count) text first starts indentation closingStart)
      (unindented : starts.find? (fun line => !lineIndented text indentation line) = some line) :
      RawRefused text opening ⟨.nextStringIndentation, line⟩

/-! ## Symbols -/

/-- One or more keywords, `keyword+`. -/
-- spec: lex.symbol
inductive Keywords (text : String) : Nat → Nat → Prop
  | one (keyword : Keyword text start stop) : Keywords text start stop
  | more (keyword : Keyword text start middle) (rest : Keywords text middle stop) :
      Keywords text start stop

/-- What follows a symbol's `#` in `dialect`:
`singleQuotedString | keyword+ | identifier | symbolSelector`, a
NewspeakNext string in NewspeakNext (`lex.next.symbol.quoted`). -/
-- spec: lex.symbol
-- spec: lex.next.symbol.quoted
inductive SymbolBody (dialect : Dialect) (text : String) : Nat → Nat → Prop
  | string (three : dialect = .newspeak3) (quote : characterAt text start = some '\'')
      (rest : SingleQuotedRest text (start + 1) stop) :
      SymbolBody dialect text start stop
  | nextSingleQuoted (next : dialect = .newspeakNext) (quote : characterAt text start = some '\'')
      (rest : NextStringRest '\'' text (start + 1) stop) :
      SymbolBody dialect text start stop
  | nextDoubleQuoted (next : dialect = .newspeakNext) (quote : characterAt text start = some '"')
      (notMultiLine : standsAt text start tripleQuote = false)
      (rest : NextStringRest '"' text (start + 1) stop) :
      SymbolBody dialect text start stop
  | keywords (keywords : Keywords text start stop) : SymbolBody dialect text start stop
  | identifier (name : Identifier text start stop) : SymbolBody dialect text start stop
  | selector (selector : SymbolSelector text start stop) : SymbolBody dialect text start stop

/-- Whether one of a symbol's forms can begin at `position` in
`dialect`, just after its `#`: a quote -- in NewspeakNext either quote,
but the `"""` that begins a multi-line string --, a character an
identifier begins with, or the start of a symbol's binary selector,
which `///` is not. -/
-- spec: lex.symbol
-- spec: lex.next.symbol.quoted
def symbolFormBegins (dialect : Dialect) (text : String) (position : Nat) : Bool :=
  characterIs text position (· == '\'') ||
    (dialect == .newspeakNext && characterIs text position (· == '"') &&
      !standsAt text position tripleQuote) ||
    characterIs text position isIdentifierStart ||
    (characterIs text position startsBinarySelector && !standsAt text position lineCommentOpening)

/-! ## Candidates and lexemes -/

/-- Whether the piece before a token is a token, so that the token is
joined to it. -/
-- spec: lex.longest-token
def joins : Option Piece → Bool
  | some (.token _) => true
  | _ => false

/-- Whether the piece before `position` is the `-` that is a number's
sign: the binary selector `-` alone, which a digit at `position` follows
(`lex.number.sign`). -/
-- spec: lex.number.sign
def isSignBefore (text : String) (previous : Option Piece) (position : Nat) : Bool :=
  match previous with
  | some (.token token) =>
    token.kind == .binarySelector && token.stop == position && token.start + 1 == position &&
      characterAt text token.start == some '-' && characterIs text position isDigit
  | _ => false

/-- A piece the book's productions derive at `start`, ending at `stop`,
before the longest is chosen. One constructor states one rule; the
book's exceptions to the longest token are clauses of the constructors
they exclude. -/
-- spec: lex.whitespace
-- spec: lex.comment.block
-- spec: lex.comment.line
-- spec: lex.comment.metadata
-- spec: lex.identifier
-- spec: lex.keyword
-- spec: lex.setter-keyword
-- spec: lex.reserved-words
-- spec: lex.unreserved-words
-- spec: lex.binary-selector
-- spec: lex.next.binary-selector
-- spec: lex.punctuation
-- spec: lex.assignment-refused
-- spec: lex.number
-- spec: lex.number.radix
-- spec: lex.number.sign
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.string.one-character
-- spec: lex.next.string
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.symbol
-- spec: lex.next.symbol.quoted
inductive Candidate (dialect : Dialect) (text : String) (previous : Option Piece) :
    Nat → Piece → Nat → Prop
  /-- `lex.whitespace`: a run of whitespace, kept whole. -/
  | whitespace (run : NonemptyRun text isWhitespace start stop) :
      Candidate dialect text previous start (.whitespace start stop) stop
  /-- `lex.comment.block` and `lex.comment.metadata`: a block comment,
  a metadata comment when its text says so. -/
  | blockComment (comment : BlockComment text start stop) :
      Candidate dialect text previous start
        (.comment start stop (isMetadataComment text start stop)) stop
  /-- `lex.comment.line`: a line comment. -/
  | lineComment (comment : LineComment text start stop) :
      Candidate dialect text previous start (.comment start stop false) stop
  /-- `lex.identifier`, `lex.reserved-words`, `lex.unreserved-words`: an
  identifier, or the word's own token, but in NewspeakNext the `r` of a
  raw string's prefix (`lex.next.string.raw`). -/
  | identifier (notRaw : rawPrefixStands dialect text start = false)
      (name : Identifier text start stop) :
      Candidate dialect text previous start
        (.token ⟨wordKind text start stop, start, stop, joins previous⟩) stop
  /-- `lex.keyword`. -/
  | keyword (keyword : Keyword text start stop) :
      Candidate dialect text previous start (.token ⟨.keyword, start, stop, joins previous⟩) stop
  /-- `lex.setter-keyword`. -/
  | setterKeyword (keyword : SetterKeyword text start stop) :
      Candidate dialect text previous start
        (.token ⟨.setterKeyword, start, stop, joins previous⟩) stop
  /-- `lex.binary-selector` and `lex.next.binary-selector`: a binary
  selector of the dialect, but where it would be exactly `=`, `<`, `>`
  or `|`, and in NewspeakNext `||`, which are punctuation. -/
  | binarySelector (selector : BinarySelector (munchesBars dialect) text start stop)
      (first : characterAt text start = some character)
      (notPunctuation :
        selectorIsPunctuation (munchesBars dialect) text start stop character = false) :
      Candidate dialect text previous start
        (.token ⟨.binarySelector, start, stop, joins previous⟩) stop
  /-- `lex.punctuation`: a punctuation token of the book's list, but `(`
  that opens a comment and `:` that begins the refused `:=`, and in
  NewspeakNext `<:` (`lex.next.binary-selector`). -/
  | punctuation (listed : (spelling, kind) ∈ punctuation)
      (stands : standsAt text start spelling.toList = true)
      (notGivingWay : punctuationGivesWay text start spelling = false)
      (ofDialect : isPunctuationOf dialect spelling = true) :
      Candidate dialect text previous start
        (.token ⟨kind, start, start + spelling.toList.length, joins previous⟩)
        (start + spelling.toList.length)
  /-- `lex.number`: a decimal number without its sign (`lex.number.sign`:
  the sign is the `-` before it), its digits separated in NewspeakNext
  (`lex.next.number.separator`). -/
  | decimalNumber (number : DecimalNumber (separates dialect) text start stop)
      (placed : NumberPlaced dialect text (isSignBefore text previous start) start) :
      Candidate dialect text previous start
        (.token ⟨.decimalNumber, start, stop, joins previous⟩) stop
  /-- `lex.number.radix`: a radix number, which never follows a number's
  sign: `-16rFF` is `-`, `16` and `rFF`. -/
  | radixNumber (number : RadixNumber (separates dialect) text start stop)
      (notAfterSign : isSignBefore text previous start = false)
      (placed : NumberPlaced dialect text (isSignBefore text previous start) start) :
      Candidate dialect text previous start
        (.token ⟨.radixNumber, start, stop, joins previous⟩) stop
  /-- `lex.next.number.prefix`: in NewspeakNext, an integer after a base
  prefix, a number that takes a sign as a decimal number does, so that
  its token is a decimal number's. -/
  | prefixedNumber (next : dialect = .newspeakNext) (number : PrefixedNumber text start stop)
      (placed : NumberPlaced dialect text (isSignBefore text previous start) start) :
      Candidate dialect text previous start
        (.token ⟨.decimalNumber, start, stop, joins previous⟩) stop
  /-- `lex.string.single-quoted`: in Newspeak3, a single-quoted
  string. -/
  | singleQuotedString (three : dialect = .newspeak3) (quote : characterAt text start = some '\'')
      (rest : SingleQuotedRest text (start + 1) stop) :
      Candidate dialect text previous start
        (.token ⟨.singleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.string.double-quoted` and `lex.string.one-character`: in
  Newspeak3, a double-quoted string. -/
  | doubleQuotedString (three : dialect = .newspeak3) (string : DoubleQuoted text start stop) :
      Candidate dialect text previous start
        (.token ⟨.doubleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.next.string`: in NewspeakNext, a string between single
  quotes. -/
  | nextSingleQuotedString (next : dialect = .newspeakNext)
      (quote : characterAt text start = some '\'')
      (rest : NextStringRest '\'' text (start + 1) stop) :
      Candidate dialect text previous start
        (.token ⟨.singleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.next.string`: in NewspeakNext, a string between double
  quotes, where no three of them begin a multi-line string. -/
  | nextDoubleQuotedString (next : dialect = .newspeakNext)
      (quote : characterAt text start = some '"')
      (notMultiLine : standsAt text start tripleQuote = false)
      (rest : NextStringRest '"' text (start + 1) stop) :
      Candidate dialect text previous start
        (.token ⟨.doubleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.next.string.multi-line`: in NewspeakNext, a multi-line
  string, a double-quoted string's token. -/
  | multiLineString (next : dialect = .newspeakNext) (string : MultiLineString text start stop) :
      Candidate dialect text previous start
        (.token ⟨.doubleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.next.string.raw`: in NewspeakNext, a one-line raw string, a
  double-quoted string's token. -/
  | rawString (next : dialect = .newspeakNext) (string : RawString text start stop) :
      Candidate dialect text previous start
        (.token ⟨.doubleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.next.string.raw.multi-line`: in NewspeakNext, a multi-line raw
  string, a double-quoted string's token. -/
  | rawMultiLineString (next : dialect = .newspeakNext)
      (string : RawMultiLineString text start stop) :
      Candidate dialect text previous start
        (.token ⟨.doubleQuotedString, start, stop, joins previous⟩) stop
  /-- `lex.symbol` and `lex.next.symbol.quoted`. -/
  | symbol (hash : characterAt text start = some '#')
      (body : SymbolBody dialect text (start + 1) stop) :
      Candidate dialect text previous start (.token ⟨.symbol, start, stop, joins previous⟩) stop

/-- The lexeme at `start`: the longest candidate, every other candidate
there ending at or before it. Tokens are read "each the longest token
that begins at its position", whitespace and comments among the
candidates so that `///` and `(*` begin comments wherever they stand. -/
-- spec: lex.longest-token
inductive Lexeme (dialect : Dialect) (text : String) (previous : Option Piece) :
    Nat → Piece → Nat → Prop
  | longest (candidate : Candidate dialect text previous start piece stop)
      (noLonger : ∀ other otherStop,
        Candidate dialect text previous start other otherStop → otherStop ≤ stop) :
      Lexeme dialect text previous start piece stop

/-! ## Refusals -/

/-- The most bytes a source may have, the largest offset a `u32` holds,
as `ns_syntax::source_too_long` bounds it. -/
-- spec: lex.source
def maximumSourceBytes : Nat := 4294967295

/-- Whether a character begins a token, whitespace or a comment, or a
refusal of its own: whitespace, a letter or `_`, a digit, a quote, `#`,
the start of a binary selector, or a punctuation character. Every other
character is unexpected. -/
-- spec: lex.source
def beginsSomething (character : Char) : Bool :=
  isWhitespace character || isIdentifierStart character || isDigit character ||
    startsBinarySelector character ||
    ['(', ')', '[', ']', '{', '}', '^', '.', ';', ':', '\'', '"', '#'].contains character

/-- The text at a position after `previous` is refused, the refusal
naming its rule and its position. -/
-- spec: lex.source
-- spec: lex.comment.block
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.assignment-refused
-- spec: lex.literal-array-refused
-- spec: lex.symbol
-- spec: lex.next.number.separator
-- spec: lex.next.string
-- spec: lex.next.string.escape.invalid
-- spec: lex.next.string.one-line
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.symbol.quoted
inductive LexicalRefusal (dialect : Dialect) (text : String) (previous : Option Piece) :
    Nat → Refusal → Prop
  /-- `lex.source`: a character that begins no token, no whitespace and
  no comment, ASCII or not. -/
  | unexpectedCharacter (first : characterAt text position = some character)
      (unexpected : beginsSomething character = false) :
      LexicalRefusal dialect text previous position ⟨.source, position⟩
  /-- `lex.comment.block`: a block comment that reaches the end
  unclosed. -/
  | unterminatedComment (opens : standsAt text position commentOpening = true)
      (unclosed : CommentUnclosed text (position + 2)) :
      LexicalRefusal dialect text previous position ⟨.blockComment, position⟩
  /-- `lex.string.single-quoted`: in Newspeak3, a single-quoted string
  that reaches the end unclosed. -/
  | unterminatedSingleQuoted (three : dialect = .newspeak3)
      (quote : characterAt text position = some '\'')
      (unclosed : SingleQuotedUnclosed text (position + 1)) :
      LexicalRefusal dialect text previous position ⟨.singleQuotedString, position⟩
  /-- `lex.symbol` and `lex.string.single-quoted`: in Newspeak3, a `#'`
  whose string reaches the end unclosed is refused as that string is. -/
  | unterminatedSymbolString (three : dialect = .newspeak3)
      (hash : characterAt text position = some '#')
      (quote : characterAt text (position + 1) = some '\'')
      (unclosed : SingleQuotedUnclosed text (position + 2)) :
      LexicalRefusal dialect text previous position ⟨.singleQuotedString, position + 1⟩
  /-- `lex.string.double-quoted`: in Newspeak3, a double-quoted string
  that reaches the end unclosed; the one-character form never does. -/
  | unterminatedDoubleQuoted (three : dialect = .newspeak3)
      (quote : characterAt text position = some '"')
      (notOneCharacter : oneCharacterStringAt text position = false)
      (unclosed : DoubleQuotedUnclosed text (position + 1)) :
      LexicalRefusal dialect text previous position ⟨.doubleQuotedString, position⟩
  /-- `lex.assignment-refused`: `:=`. -/
  | assignment (stands : standsAt text position [':', '='] = true) :
      LexicalRefusal dialect text previous position ⟨.assignment, position⟩
  /-- `lex.next.caret-refused`: in NewspeakNext, a `^`. -/
  | nextCaret (next : dialect = .newspeakNext) (caret : characterAt text position = some '^') :
      LexicalRefusal dialect text previous position ⟨.nextCaretRefused, position⟩
  /-- `lex.literal-array-refused`: `#(`, which the rule names rather than
  `lex.symbol`'s general refusal. -/
  | literalArray (stands : standsAt text position ['#', '('] = true) :
      LexicalRefusal dialect text previous position ⟨.literalArray, position⟩
  /-- `lex.symbol`: a `#` that no symbol's form follows, `(` aside. -/
  | symbolExpected (hash : characterAt text position = some '#')
      (noForm : symbolFormBegins dialect text (position + 1) = false)
      (noParenthesis : characterIs text (position + 1) (· == '(') = false) :
      LexicalRefusal dialect text previous position ⟨.symbol, position⟩
  /-- `lex.next.number.separator`: in NewspeakNext, a number a separator
  no digit takes follows, refused at its first digit, after its sign. -/
  | numberSeparator (next : dialect = .newspeakNext)
      (number : NumberReading text (isSignBefore text previous position) position stop)
      (misplaced : misplacedAfter text position stop = true) :
      LexicalRefusal dialect text previous position ⟨.numberSeparator, position⟩
  /-- `lex.next.string`, `lex.next.string.escape.invalid` and
  `lex.next.string.one-line`: in NewspeakNext, a string between single
  quotes refused at the first problem met. -/
  | nextSingleQuotedString (next : dialect = .newspeakNext)
      (quote : characterAt text position = some '\'')
      (fails : NextStringFails '\'' true text position (position + 1) refused) :
      LexicalRefusal dialect text previous position refused
  /-- The same of a string between double quotes. -/
  | nextDoubleQuotedString (next : dialect = .newspeakNext)
      (quote : characterAt text position = some '"')
      (fails : NextStringFails '"' true text position (position + 1) refused) :
      LexicalRefusal dialect text previous position refused
  /-- `lex.next.symbol.quoted`: in NewspeakNext, a `#'` whose string is
  refused is refused as that string is, from its quote. -/
  | nextSymbolSingleQuoted (next : dialect = .newspeakNext)
      (hash : characterAt text position = some '#')
      (quote : characterAt text (position + 1) = some '\'')
      (fails : NextStringFails '\'' false text (position + 1) (position + 2) refused) :
      LexicalRefusal dialect text previous position refused
  /-- The same of a `#"`. -/
  | nextSymbolDoubleQuoted (next : dialect = .newspeakNext)
      (hash : characterAt text position = some '#')
      (quote : characterAt text (position + 1) = some '"')
      (fails : NextStringFails '"' false text (position + 1) (position + 2) refused) :
      LexicalRefusal dialect text previous position refused
  /-- `lex.next.string.multi-line`, `lex.next.string.indentation` and
  `lex.next.string.escape.invalid`: in NewspeakNext, a multi-line string
  refused. -/
  | multiLineString (next : dialect = .newspeakNext) (quote : characterAt text position = some '"')
      (refusal : MultiLineRefused text position refused) :
      LexicalRefusal dialect text previous position refused
  /-- `lex.next.string.raw`, `lex.next.string.raw.multi-line`,
  `lex.next.string.one-line` and `lex.next.string.indentation`: in
  NewspeakNext, a raw string refused. -/
  | rawString (next : dialect = .newspeakNext) (prefixed : characterAt text position = some 'r')
      (refusal : RawRefused text position refused) :
      LexicalRefusal dialect text previous position refused

/-! ## The segmentation -/

/-- One step of the reading at `position`, after `previous`, with the
interpolations `stack` open: the piece read, where it stops and the
interpolations open after it. A lexeme, the longest piece there, where
the reading closes no interpolation and no string's head stands; in
NewspeakNext a string's head, which opens an interpolation; or at the
`)` that closes the innermost interpolation, the string's text after
it, a middle or a tail. -/
-- spec: lex.longest-token
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.one-line
inductive Step (dialect : Dialect) (text : String) (stack : List Interpolation)
    (previous : Option Piece) (position : Nat) : Piece → Nat → List Interpolation → Prop
  /-- `lex.longest-token`: a lexeme, `(` and `)` counted inside an
  interpolation, and inside a one-line string's interpolation holding
  no line break. -/
  | lexeme (notClosing : closesInterpolation stack text position = false)
      (noHead : dialect = .newspeakNext → ∀ stop frame, ¬InterpolationHead text position stop frame)
      (lexeme : Lexeme dialect text previous position piece next)
      (unbroken : innermostOneLine stack = true → lineBreakBetween text position next = none) :
      Step dialect text stack previous position piece next (countParentheses stack piece)
  /-- `lex.next.string.interpolation`: in NewspeakNext, a string's head,
  which opens an interpolation, inside a one-line string's
  interpolation holding no line break. -/
  | head (next : dialect = .newspeakNext)
      (notClosing : closesInterpolation stack text position = false)
      (opens : InterpolationHead text position stop frame)
      (unbroken : innermostOneLine stack = true → lineBreakBetween text position stop = none) :
      Step dialect text stack previous position (.token ⟨.stringHead, position, stop, joins previous⟩)
        stop (frame :: stack)
  /-- `lex.next.string.interpolation`: at the `)` that closes the
  innermost interpolation, the string's text after it. -/
  | segment (innermost : stack = frame :: outer) (closing : characterAt text position = some ')')
      (balanced : frame.parentheses = 0) (read : SegmentRead text frame (position + 1) stop after) :
      Step dialect text stack previous position
        (.token ⟨segmentKind after, position, stop, joins previous⟩) stop (afterSegment outer after)

/-- The refusal of the reading at `position`, after `previous`, with the
interpolations `stack` open: a lexical refusal where the reading closes
no interpolation and no string's head stands; inside a one-line
string's interpolation, a lexeme or a string's head that holds a line
break, at its first; at the `)` that closes the innermost
interpolation, the refusal of the string's text after it; or, at the
end of the text, the innermost interpolation still open, at its
string's opening quote. -/
-- spec: lex.longest-token
-- spec: lex.next.string.interpolation
-- spec: lex.next.string.one-line
inductive RefusedAt (dialect : Dialect) (text : String) (stack : List Interpolation)
    (previous : Option Piece) (position : Nat) : Refusal → Prop
  /-- A lexical refusal (`LexicalRefusal`). -/
  | lexical (notClosing : closesInterpolation stack text position = false)
      (noHead : dialect = .newspeakNext → ∀ stop frame, ¬InterpolationHead text position stop frame)
      (refusal : LexicalRefusal dialect text previous position refused) :
      RefusedAt dialect text stack previous position refused
  /-- `lex.next.string.one-line`: inside a one-line string's
  interpolation, a lexeme that holds a line break, refused at its first. -/
  | brokenLexeme (oneLine : innermostOneLine stack = true)
      (notClosing : closesInterpolation stack text position = false)
      (noHead : dialect = .newspeakNext → ∀ stop frame, ¬InterpolationHead text position stop frame)
      (lexeme : Lexeme dialect text previous position piece next)
      (broken : lineBreakBetween text position next = some lineBreak) :
      RefusedAt dialect text stack previous position ⟨.nextStringOneLine, lineBreak⟩
  /-- `lex.next.string.one-line`: inside a one-line string's
  interpolation, a string's head that holds a line break -- a
  multi-line string's -- refused at its first. -/
  | brokenHead (next : dialect = .newspeakNext) (oneLine : innermostOneLine stack = true)
      (notClosing : closesInterpolation stack text position = false)
      (opens : InterpolationHead text position stop frame)
      (broken : lineBreakBetween text position stop = some lineBreak) :
      RefusedAt dialect text stack previous position ⟨.nextStringOneLine, lineBreak⟩
  /-- `lex.next.string.interpolation` and the string's own rules: the
  string's text after the `)` that closes its interpolation refused. -/
  | segment (innermost : stack = frame :: outer) (closing : characterAt text position = some ')')
      (balanced : frame.parentheses = 0) (refusal : SegmentRefused text frame (position + 1) refused) :
      RefusedAt dialect text stack previous position refused
  /-- `lex.next.string.interpolation`: an interpolation the text ends
  in, refused at its string's opening quote. -/
  | unclosed (innermost : stack = frame :: outer) (ends : isEnd text position = true) :
      RefusedAt dialect text stack previous position ⟨.nextStringInterpolation, frame.opening⟩

/-- The pieces of `text` from `position` on, read left to right after
`previous` with the interpolations `stack` open: the steps, then the
end-of-input token at the end, or the first refusal. -/
-- spec: lex.longest-token
inductive SegmentsFrom (dialect : Dialect) (text : String) :
    List Interpolation → Nat → Option Piece → Except Refusal (List Piece) → Prop
  /-- `lex.longest-token`: the reading ends at the end of the text, no
  interpolation open, with an end-of-input token, joined when a token
  stands directly before it. -/
  | finish (ends : isEnd text position = true) :
      SegmentsFrom dialect text [] position previous
        (.ok [.token ⟨.endOfInput, position, position, joins previous⟩])
  /-- `lex.longest-token`: a step, then the pieces after it. -/
  | read (step : Step dialect text stack previous position piece next after)
      (rest : SegmentsFrom dialect text after next (some piece) (.ok pieces)) :
      SegmentsFrom dialect text stack position previous (.ok (piece :: pieces))
  /-- `lex.longest-token`: a step, then a refusal after it, which ends
  the reading. -/
  | readThenRefused (step : Step dialect text stack previous position piece next after)
      (rest : SegmentsFrom dialect text after next (some piece) (.error refused)) :
      SegmentsFrom dialect text stack position previous (.error refused)
  /-- A refusal, under the rule it names (`RefusedAt`), ends the
  reading. -/
  | refuse (refusal : RefusedAt dialect text stack previous position refused) :
      SegmentsFrom dialect text stack position previous (.error refused)

/-- The segmentation of a whole text read in `dialect`: refused at its
start when it is longer than a source may be, read from its start
otherwise. -/
-- spec: lex.source
-- spec: lex.longest-token
inductive Segments (dialect : Dialect) (text : String) : Except Refusal (List Piece) → Prop
  /-- `lex.source`: a text past `u32` offsets is refused whole, at its
  start. -/
  | tooLong (long : maximumSourceBytes < text.utf8ByteSize) :
      Segments dialect text (.error ⟨.source, 0⟩)
  /-- `lex.source` and `lex.longest-token`: a text within the bound is
  read from its start, no interpolation open. -/
  | read (within : text.utf8ByteSize ≤ maximumSourceBytes)
      (pieces : SegmentsFrom dialect text [] 0 none result) :
      Segments dialect text result

end FormalModel.Lexical
