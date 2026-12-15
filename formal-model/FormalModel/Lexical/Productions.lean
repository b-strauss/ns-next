import FormalModel.Lexical.Positions
import FormalModel.Lexical.Characters

/-!
# The lexical productions as data

The lexical chapter's productions (`docs/spec/language/lexical-structure.md`)
as values of one type, `CharacterExpression`, the chapter's notation as
data, with its meaning, `Matches`: a parsing expression grammar over the
characters of a text, as Ford reads one -- an ordered choice, a greedy
repetition, an optional part taken whenever it matches and the
predicates `!x` and `&x`. The chapter prints them from here
(`Differential/GenerateGrammar.lean`; `docs/design/formal-model.md`,
"The book", decision 45), and `ProductionsEquivalence.lean` proves each
equal to the relation of `Segmentation.lean` that the lexer is proved
against, so that what the book prints is what the proofs are about.
-/

namespace FormalModel.Lexical

/-! ## Expressions -/

/-- The names of the lexical chapter's productions, in the book's
order. -/
inductive LexicalName where
  | blockComment | lineComment | lineBreak | metadataText | tag | payload
  | identifier | letter | digit | keyword | setterKeyword
  | binarySelector | symbolSelector | decimalNumber | exponent
  | radixNumber | extendedDigit | singleQuotedString | doubleQuotedString | symbol
  | nextDecimalNumber | nextExponent | digits | nextRadixNumber | extendedDigits
  | prefixedNumber | hexadecimalDigits | hexadecimalDigit | octalDigits | octalDigit
  | binaryDigits | binaryDigit | nextBinarySelector
  | nextString | escape | escapeCharacter | scalarDigits | surrogate | escapeDigit
  | multiLineString | multiLineLine | indentation | lineEnding | continuation
  | rawString | rawMultiLineString | nextSymbol
  | stringHead | singleQuotedPart | doubleQuotedPart | linePart | multiLinePart
  | singleQuotedEnd | doubleQuotedEnd | multiLineEnd
  deriving DecidableEq, Repr

/-- The lexical chapter's parsing expressions over characters: a
literal spelling, `"(*"`; a range, `"a" - "z"`; any one character; a
class of characters the chapter's prose defines, printed by its name,
`whitespace`; a production, by its name; a sequence; an ordered choice;
the repetitions `x*` and `x+`; an optional part `x?`; the predicates
`!x` and `&x`; and a capture, `name:x` and what follows it, `body`, in
which `name`, a reference, reads the characters `x` read again. A
reference stands only in the body of the capture that names it, in
the production that writes them both: it is no production's name. -/
inductive CharacterExpression where
  | literal (spelling : List Char)
  | range (low high : Char)
  | any
  | characterClass (name : String) (holds : Char → Bool)
  | rule (name : LexicalName)
  | sequence (items : List CharacterExpression)
  | choice (alternatives : List CharacterExpression)
  | star (inner : CharacterExpression)
  | plus (inner : CharacterExpression)
  | optional (inner : CharacterExpression)
  | notFollowedBy (inner : CharacterExpression)
  | followedBy (inner : CharacterExpression)
  | capture (name : String) (captured body : CharacterExpression)
  | reference (name : String)

/-- Whether `character` lies in the range from `low` to `high`. -/
def inRange (low high character : Char) : Bool :=
  low ≤ character && character ≤ high

/-- The number of bytes a spelling takes in UTF-8. -/
def byteLength (spelling : List Char) : Nat :=
  (spelling.map Char.utf8Size).sum

/-! ## The productions -/

/-- The book's whitespace (`lex.whitespace`), a class the chapter's
prose defines. -/
@[reducible] def whitespaceClass : CharacterExpression :=
  .characterClass "whitespace" isWhitespace

/-- The book's special characters (`lex.special-characters`), a class
its table defines. -/
@[reducible] def specialCharacterClass : CharacterExpression :=
  .characterClass "specialCharacter" isSpecialCharacter

namespace LexicalName

/-- Every production's name, in the book's order. -/
def all : List LexicalName :=
  [blockComment, lineComment, lineBreak, metadataText, tag, payload, identifier, letter, digit,
    keyword, setterKeyword, binarySelector, symbolSelector, decimalNumber, exponent,
    radixNumber, extendedDigit, singleQuotedString, doubleQuotedString, symbol,
    nextDecimalNumber, nextExponent, digits, nextRadixNumber, extendedDigits, prefixedNumber,
    hexadecimalDigits, hexadecimalDigit, octalDigits, octalDigit, binaryDigits, binaryDigit,
    nextBinarySelector, nextString, escape, escapeCharacter, scalarDigits, surrogate, escapeDigit,
    multiLineString, multiLineLine, indentation, lineEnding, continuation, rawString,
    rawMultiLineString, nextSymbol, stringHead, singleQuotedPart, doubleQuotedPart, linePart,
    multiLinePart, singleQuotedEnd, doubleQuotedEnd, multiLineEnd]

/-- Every name is among them. -/
theorem mem_all (name : LexicalName) : name ∈ all := by
  cases name <;> decide

/-- Each once. -/
theorem all_nodup : all.Nodup := by decide

/-- The name the book writes. -/
def spelling : LexicalName → String
  | blockComment => "blockComment"
  | lineComment => "lineComment"
  | lineBreak => "lineBreak"
  | metadataText => "metadataText"
  | tag => "tag"
  | payload => "payload"
  | identifier => "identifier"
  | letter => "letter"
  | digit => "digit"
  | keyword => "keyword"
  | setterKeyword => "setterKeyword"
  | binarySelector => "binarySelector"
  | symbolSelector => "symbolSelector"
  | decimalNumber => "decimalNumber"
  | exponent => "exponent"
  | radixNumber => "radixNumber"
  | extendedDigit => "extendedDigit"
  | singleQuotedString => "singleQuotedString"
  | doubleQuotedString => "doubleQuotedString"
  | symbol => "symbol"
  | nextDecimalNumber => "nextDecimalNumber"
  | nextExponent => "nextExponent"
  | digits => "digits"
  | nextRadixNumber => "nextRadixNumber"
  | extendedDigits => "extendedDigits"
  | prefixedNumber => "prefixedNumber"
  | hexadecimalDigits => "hexadecimalDigits"
  | hexadecimalDigit => "hexadecimalDigit"
  | octalDigits => "octalDigits"
  | octalDigit => "octalDigit"
  | binaryDigits => "binaryDigits"
  | binaryDigit => "binaryDigit"
  | nextBinarySelector => "nextBinarySelector"
  | nextString => "nextString"
  | escape => "escape"
  | escapeCharacter => "escapeCharacter"
  | scalarDigits => "scalarDigits"
  | surrogate => "surrogate"
  | escapeDigit => "escapeDigit"
  | multiLineString => "multiLineString"
  | multiLineLine => "multiLineLine"
  | indentation => "indentation"
  | lineEnding => "lineEnding"
  | continuation => "continuation"
  | rawString => "rawString"
  | rawMultiLineString => "rawMultiLineString"
  | nextSymbol => "nextSymbol"
  | stringHead => "stringHead"
  | singleQuotedPart => "singleQuotedPart"
  | doubleQuotedPart => "doubleQuotedPart"
  | linePart => "linePart"
  | multiLinePart => "multiLinePart"
  | singleQuotedEnd => "singleQuotedEnd"
  | doubleQuotedEnd => "doubleQuotedEnd"
  | multiLineEnd => "multiLineEnd"

/-- The rule of the book whose block prints the production. -/
def bookRule : LexicalName → String
  | blockComment => "lex.comment.block"
  | lineComment | lineBreak => "lex.comment.line"
  | metadataText | tag | payload => "lex.comment.metadata"
  | identifier | letter | digit => "lex.identifier"
  | keyword | setterKeyword => "lex.setter-keyword"
  | binarySelector | symbolSelector => "lex.binary-selector"
  | decimalNumber | exponent => "lex.number"
  | radixNumber | extendedDigit => "lex.number.radix"
  | singleQuotedString => "lex.string.single-quoted"
  | doubleQuotedString => "lex.string.one-character"
  | symbol => "lex.symbol"
  | nextDecimalNumber | nextExponent | digits | nextRadixNumber | extendedDigits =>
    "lex.next.number.separator"
  | prefixedNumber | hexadecimalDigits | hexadecimalDigit | octalDigits | octalDigit
  | binaryDigits | binaryDigit => "lex.next.number.prefix"
  | nextBinarySelector => "lex.next.binary-selector"
  | nextString => "lex.next.string"
  | escape | escapeCharacter | scalarDigits | surrogate | escapeDigit => "lex.next.string.escape"
  | multiLineString | multiLineLine => "lex.next.string.multi-line"
  | indentation => "lex.next.string.indentation"
  | lineEnding => "lex.next.string.line-ending"
  | continuation => "lex.next.string.continuation"
  | rawString => "lex.next.string.raw"
  | rawMultiLineString => "lex.next.string.raw.multi-line"
  | nextSymbol => "lex.next.symbol.quoted"
  | stringHead | singleQuotedPart | doubleQuotedPart | linePart | multiLinePart
  | singleQuotedEnd | doubleQuotedEnd | multiLineEnd => "lex.next.string.interpolation"

end LexicalName

/-- A NewspeakNext string between two `quote`s, on one line, its
escapes taken: `quote (escape | !(quote | "\\" | lineBreak) any)* quote`. -/
def quotedOnOneLine (quote : Char) : CharacterExpression :=
  .sequence [.literal [quote],
    .star (.choice [.rule .escape,
      .sequence [.notFollowedBy (.choice [.literal [quote], .literal ['\\'], .rule .lineBreak]),
        .any]]),
    .literal [quote]]

/-- A NewspeakNext one-line string's text between `quote`s, its escapes
taken, up to `ending`, a closing quote or the `\(` of an interpolation:
`(escape | !(quote | "\\" | lineBreak) any)* ending`. -/
def quotedText (quote : Char) (ending : List Char) : CharacterExpression :=
  .sequence [
    .star (.choice [.rule .escape,
      .sequence [.notFollowedBy (.choice [.literal [quote], .literal ['\\'], .rule .lineBreak]),
        .any]]),
    .literal ending]

/-- The quotes that open and close a NewspeakNext multi-line string. -/
def tripleQuote : List Char := ['"', '"', '"']

/-- A NewspeakNext string between two `"`, on one line: never three
`"` together, which begin a multi-line string
(`r[lex.next.string.multi-line]`). -/
def doubleQuotedOnOneLine : CharacterExpression :=
  .sequence [.notFollowedBy (.literal tripleQuote), quotedOnOneLine '"']

/-- The name a raw string's `#`s are captured by, so that its closing
delimiter has as many (`r[lex.next.string.raw]`). -/
def hashesName : String := "hashes"

/-- A raw string's `#`s, captured as `hashes`, then `body`. -/
def capturedHashes (body : CharacterExpression) : CharacterExpression :=
  .capture hashesName (.star (.literal ['#'])) body

/-- What follows a capture's name in its body: the characters it read. -/
def hashesReference : CharacterExpression := .reference hashesName

/-- A multi-line raw string's closing delimiter, `"\"\"\"" hashes`. -/
def rawClosingExpression : CharacterExpression :=
  .sequence [.literal tripleQuote, hashesReference]

/-- What an escape reads after its `\`: one of the escaped characters,
or `u{`, the digits of a Unicode scalar value and `}`. -/
def escapeBody : CharacterExpression :=
  .choice [.rule .escapeCharacter,
    .sequence [.literal ['u', '{'], .notFollowedBy (.rule .surrogate), .rule .scalarDigits,
      .literal ['}']]]

/-- A run of the digits `digit` reads with a `_` between two of them,
one at a time, `digit ("_"? digit)*`: NewspeakNext's digits. -/
def separatedDigits (digit : CharacterExpression) : CharacterExpression :=
  .sequence [digit, .star (.sequence [.optional (.literal ['_']), digit])]

open LexicalName in
/-- The lexical chapter's productions. A metadata comment's production
is read against the comment's text between `(*` and `*)`
(`r[lex.comment.metadata]`), so that it says only what the text holds,
the comment's extent being `blockComment`'s. -/
-- spec: lex.comment.block
-- spec: lex.comment.line
-- spec: lex.comment.metadata
-- spec: lex.identifier
-- spec: lex.keyword
-- spec: lex.setter-keyword
-- spec: lex.binary-selector
-- spec: lex.number
-- spec: lex.number.radix
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.string.one-character
-- spec: lex.symbol
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
-- spec: lex.next.binary-selector
-- spec: lex.next.string
-- spec: lex.next.string.escape
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
-- spec: lex.next.string.line-ending
-- spec: lex.next.string.continuation
-- spec: lex.next.string.raw
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.symbol.quoted
-- spec: lex.next.string.interpolation
def production : LexicalName → CharacterExpression
  | blockComment =>
    .sequence [.literal ['(', '*'],
      .star (.choice [.rule blockComment,
        .sequence [.notFollowedBy (.choice [.literal ['*', ')'], .literal ['(', '*']]), .any]]),
      .literal ['*', ')']]
  | lineComment =>
    .sequence [.literal ['/', '/', '/'],
      .star (.sequence [.notFollowedBy (.rule lineBreak), .any])]
  | lineBreak => .choice [.literal ['\n'], .literal ['\r']]
  | metadataText =>
    .sequence [.star whitespaceClass, .literal [':'], .rule tag, .literal [':'], .rule payload]
  | tag => .plus (.sequence [.notFollowedBy (.choice [whitespaceClass, .literal [':']]), .any])
  | payload => .star .any
  | identifier =>
    .sequence [.choice [.rule letter, .literal ['_']],
      .star (.choice [.rule letter, .rule digit, .literal ['_']])]
  | letter => .choice [.range 'a' 'z', .range 'A' 'Z']
  | digit => .range '0' '9'
  | keyword =>
    .sequence [.rule identifier, .literal [':'],
      .notFollowedBy (.choice [.literal [':'], .literal ['=']])]
  | setterKeyword =>
    .sequence [.rule identifier, .literal [':', ':'], .notFollowedBy (.literal ['='])]
  | binarySelector => .sequence [.notFollowedBy (.literal ['|', '|']), .rule symbolSelector]
  | symbolSelector =>
    .sequence [.notFollowedBy (.literal ['/', '/', '/']),
      .choice [.literal ['-'], specialCharacterClass],
      .star (.sequence [.notFollowedBy (.literal ['/', '/', '/']), specialCharacterClass])]
  | decimalNumber =>
    .sequence [.optional (.literal ['-']), .plus (.rule digit),
      .optional (.sequence [.literal ['.'], .plus (.rule digit)]), .optional (.rule exponent)]
  | exponent => .sequence [.literal ['e'], .optional (.literal ['-']), .plus (.rule digit)]
  | radixNumber =>
    .sequence [.plus (.rule digit), .literal ['r'], .optional (.literal ['-']),
      .plus (.rule extendedDigit),
      .optional (.sequence [.literal ['.'], .plus (.rule extendedDigit)]),
      .optional (.rule exponent)]
  | extendedDigit => .choice [.rule digit, .range 'A' 'Z']
  | singleQuotedString =>
    .sequence [.literal ['\''],
      .star (.choice [.literal ['\'', '\''], .sequence [.notFollowedBy (.literal ['\'']), .any]]),
      .literal ['\'']]
  | doubleQuotedString =>
    .choice [.sequence [.literal ['"'], .any, .literal ['"']],
      .sequence [.literal ['"'], .star (.sequence [.notFollowedBy (.literal ['"']), .any]),
        .literal ['"']]]
  | symbol =>
    .sequence [.literal ['#'],
      .choice [.rule singleQuotedString, .plus (.rule keyword), .rule identifier,
        .rule symbolSelector]]
  | nextDecimalNumber =>
    .sequence [.optional (.literal ['-']), .rule digits,
      .optional (.sequence [.literal ['.'], .rule digits]), .optional (.rule nextExponent)]
  | nextExponent => .sequence [.literal ['e'], .optional (.literal ['-']), .rule digits]
  | digits => separatedDigits (.rule digit)
  | nextRadixNumber =>
    .sequence [.rule digits, .literal ['r'], .optional (.literal ['-']), .rule extendedDigits,
      .optional (.sequence [.literal ['.'], .rule extendedDigits]),
      .optional (.rule nextExponent)]
  | extendedDigits => separatedDigits (.rule extendedDigit)
  | prefixedNumber =>
    .sequence [.optional (.literal ['-']), .literal ['0'],
      .choice [.sequence [.literal ['x'], .rule hexadecimalDigits],
        .sequence [.literal ['o'], .rule octalDigits],
        .sequence [.literal ['b'], .rule binaryDigits]]]
  | hexadecimalDigits => separatedDigits (.rule hexadecimalDigit)
  | hexadecimalDigit => .choice [.rule digit, .range 'A' 'F']
  | octalDigits => separatedDigits (.rule octalDigit)
  | octalDigit => .range '0' '7'
  | binaryDigits => separatedDigits (.rule binaryDigit)
  | binaryDigit => .choice [.literal ['0'], .literal ['1']]
  | nextBinarySelector => .rule symbolSelector
  | nextString => .choice [quotedOnOneLine '\'', doubleQuotedOnOneLine]
  | escape => .sequence [.literal ['\\'], escapeBody]
  | escapeCharacter =>
    .choice [.literal ['n'], .literal ['t'], .literal ['r'], .literal ['0'], .literal ['\\'],
      .literal ['\''], .literal ['"']]
  | scalarDigits =>
    .choice [
      .sequence [.choice [.sequence [.literal ['0'], .rule escapeDigit], .literal ['1', '0']],
        .rule escapeDigit, .rule escapeDigit, .rule escapeDigit, .rule escapeDigit],
      .sequence [.rule escapeDigit, .optional (.rule escapeDigit), .optional (.rule escapeDigit),
        .optional (.rule escapeDigit), .optional (.rule escapeDigit)]]
  | surrogate =>
    .sequence [.optional (.literal ['0']), .optional (.literal ['0']),
      .choice [.literal ['D'], .literal ['d']],
      .choice [.range '8' '9', .range 'A' 'F', .range 'a' 'f'],
      .rule escapeDigit, .rule escapeDigit, .literal ['}']]
  | escapeDigit => .choice [.rule digit, .range 'A' 'F', .range 'a' 'f']
  | multiLineString =>
    .sequence [.literal tripleQuote, .rule lineEnding, .star (.rule multiLineLine),
      .rule indentation, .literal tripleQuote]
  | multiLineLine =>
    .sequence [.notFollowedBy (.sequence [.rule indentation, .literal tripleQuote]),
      .star (.choice [.rule escape,
        .sequence [.notFollowedBy (.choice [.literal tripleQuote, .literal ['\\'], .rule lineBreak]),
          .any]]),
      .choice [.sequence [.rule continuation,
          .notFollowedBy (.sequence [.rule indentation, .literal tripleQuote])],
        .rule lineEnding]]
  | indentation => .star (.choice [.literal [' '], .literal ['\t']])
  | lineEnding => .choice [.literal ['\r', '\n'], .literal ['\n'], .literal ['\r']]
  | continuation => .sequence [.literal ['\\'], .rule indentation, .rule lineEnding]
  | rawString =>
    .sequence [.literal ['r'],
      .choice [
        .sequence [.literal ['\''],
          .star (.sequence [.notFollowedBy (.choice [.literal ['\''], .rule lineBreak]), .any]),
          .literal ['\'']],
        capturedHashes (.sequence [.notFollowedBy (.literal tripleQuote), .literal ['"'],
          .star (.sequence [
            .notFollowedBy (.choice [.sequence [.literal ['"'], hashesReference], .rule lineBreak]),
            .any]),
          .literal ['"'], hashesReference])]]
  | rawMultiLineString =>
    .sequence [.literal ['r'],
      capturedHashes (.sequence [.literal tripleQuote, .rule lineEnding,
        .star (.sequence [
          .notFollowedBy (.sequence [.rule indentation, rawClosingExpression]),
          .star (.sequence [.notFollowedBy (.choice [rawClosingExpression, .rule lineBreak]),
            .any]),
          .rule lineEnding]),
        .rule indentation, rawClosingExpression])]
  | nextSymbol =>
    .sequence [.literal ['#'],
      .choice [.rule nextString, .plus (.rule keyword), .rule identifier, .rule symbolSelector]]
  | stringHead =>
    .choice [.sequence [.literal ['\''], .rule singleQuotedPart],
      .sequence [.notFollowedBy (.literal tripleQuote), .literal ['"'], .rule doubleQuotedPart],
      .sequence [.literal tripleQuote, .rule lineEnding, .rule multiLinePart]]
  | singleQuotedPart => quotedText '\'' ['\\', '(']
  | doubleQuotedPart => quotedText '"' ['\\', '(']
  | linePart =>
    .sequence [
      .star (.choice [.rule escape,
        .sequence [.notFollowedBy (.choice [.literal tripleQuote, .literal ['\\'], .rule lineBreak]),
          .any]]),
      .literal ['\\', '(']]
  | multiLinePart => .sequence [.star (.rule multiLineLine), .rule linePart]
  | singleQuotedEnd => quotedText '\'' ['\'']
  | doubleQuotedEnd => quotedText '"' ['"']
  | multiLineEnd => .sequence [.plus (.rule multiLineLine), .rule indentation, .literal tripleQuote]

/-! ## Their meaning -/

mutual

/-- `expression` with each reference to `name` read as `spelling`, the
characters its capture read; a capture of `name` inside names its own
characters, so that its body keeps its references. -/
def CharacterExpression.substitute (name : String) (spelling : List Char) :
    CharacterExpression → CharacterExpression
  | .reference other => if other == name then .literal spelling else .reference other
  | .sequence items => .sequence (CharacterExpression.substituteAll name spelling items)
  | .choice alternatives => .choice (CharacterExpression.substituteAll name spelling alternatives)
  | .star inner => .star (inner.substitute name spelling)
  | .plus inner => .plus (inner.substitute name spelling)
  | .optional inner => .optional (inner.substitute name spelling)
  | .notFollowedBy inner => .notFollowedBy (inner.substitute name spelling)
  | .followedBy inner => .followedBy (inner.substitute name spelling)
  | .capture other captured body =>
    .capture other (captured.substitute name spelling)
      (if other == name then body else body.substitute name spelling)
  | other => other

/-- Each of `expressions` with each reference to `name` read as
`spelling`. -/
def CharacterExpression.substituteAll (name : String) (spelling : List Char) :
    List CharacterExpression → List CharacterExpression
  | [] => []
  | expression :: expressions =>
    expression.substitute name spelling :: CharacterExpression.substituteAll name spelling expressions

end

/-- What an expression reads in `text` from the byte offset `position`:
`some stop` where it succeeds and leaves the text at `stop`, `none`
where it fails. A sequence reads its items one after another, a choice
answers its first alternative that succeeds, a repetition reads its
inner expression for as long as it succeeds, an optional part is taken
whenever it succeeds, and `!x` and `&x` read nothing, succeeding where
`x` fails and where it succeeds. A capture reads `x`, then its body with
each reference to its name read as a literal of the characters `x`
read; a reference outside the body of its capture reads nothing, and
fails. An expression without a capture reads by the other constructors
alone, as it did before captures were part of the notation: its
substitution leaves it as it is (`substitute_of_not_mentions`), and
where it is capture-free through every production it reaches no
derivation of it takes a capture's or a reference's constructor
(`Matches.toPlainMatches`, `matches_iff_plainMatches`), which holds of
every production but the raw strings' (`withoutCaptures_closed`,
`production_matches_iff_plainMatches`). -/
inductive Matches (text : String) : Nat → CharacterExpression → Option Nat → Prop
  | literalStands (stands : standsAt text position spelling = true) :
      Matches text position (.literal spelling) (some (position + byteLength spelling))
  | literalAbsent (absent : standsAt text position spelling = false) :
      Matches text position (.literal spelling) none
  | rangeTaken (first : characterAt text position = some character)
      (within : inRange low high character = true) :
      Matches text position (.range low high) (some (position + character.utf8Size))
  | rangeAbsent (absent : characterIs text position (inRange low high) = false) :
      Matches text position (.range low high) none
  | anyTaken (first : characterAt text position = some character) :
      Matches text position .any (some (position + character.utf8Size))
  | anyAbsent (ends : characterAt text position = none) : Matches text position .any none
  | classTaken (first : characterAt text position = some character)
      (holding : holds character = true) :
      Matches text position (.characterClass name holds) (some (position + character.utf8Size))
  | classAbsent (absent : characterIs text position holds = false) :
      Matches text position (.characterClass name holds) none
  | rule (inner : Matches text position (production name) result) :
      Matches text position (.rule name) result
  | sequenceEmpty : Matches text position (.sequence []) (some position)
  | sequenceFails (first : Matches text position item none) :
      Matches text position (.sequence (item :: items)) none
  | sequenceStep (first : Matches text position item (some middle))
      (rest : Matches text middle (.sequence items) result) :
      Matches text position (.sequence (item :: items)) result
  | choiceEmpty : Matches text position (.choice []) none
  | choiceFirst (first : Matches text position alternative (some stop)) :
      Matches text position (.choice (alternative :: alternatives)) (some stop)
  | choiceNext (first : Matches text position alternative none)
      (rest : Matches text position (.choice alternatives) result) :
      Matches text position (.choice (alternative :: alternatives)) result
  | starStop (inner : Matches text position expression none) :
      Matches text position (.star expression) (some position)
  | starStep (inner : Matches text position expression (some middle))
      (rest : Matches text middle (.star expression) result) :
      Matches text position (.star expression) result
  | plusFails (inner : Matches text position expression none) :
      Matches text position (.plus expression) none
  | plusStep (inner : Matches text position expression (some middle))
      (rest : Matches text middle (.star expression) result) :
      Matches text position (.plus expression) result
  | optionalTaken (inner : Matches text position expression (some stop)) :
      Matches text position (.optional expression) (some stop)
  | optionalAbsent (inner : Matches text position expression none) :
      Matches text position (.optional expression) (some position)
  | notSucceeds (inner : Matches text position expression none) :
      Matches text position (.notFollowedBy expression) (some position)
  | notFails (inner : Matches text position expression (some stop)) :
      Matches text position (.notFollowedBy expression) none
  | andSucceeds (inner : Matches text position expression (some stop)) :
      Matches text position (.followedBy expression) (some position)
  | andFails (inner : Matches text position expression none) :
      Matches text position (.followedBy expression) none
  | captureTaken (inner : Matches text position captured (some middle))
      (rest : Matches text middle (body.substitute name (charactersBetween text position middle))
        result) :
      Matches text position (.capture name captured body) result
  | captureFails (inner : Matches text position captured none) :
      Matches text position (.capture name captured body) none
  | referenceUnbound : Matches text position (.reference name) none

/-! ## One outcome -/

/-- An expression has one outcome at a position: the grammar is a
parsing expression grammar, each choice ordered and each repetition
greedy. -/
-- spec: lex.longest-token
theorem Matches.deterministic {text : String} {position : Nat} {expression : CharacterExpression}
    {result : Option Nat} (matched : Matches text position expression result) :
    ∀ {other : Option Nat}, Matches text position expression other → result = other := by
  induction matched with
  | literalStands stands =>
    intro other second
    cases second with
    | literalStands => rfl
    | literalAbsent absent => rw [stands] at absent; cases absent
  | literalAbsent absent =>
    intro other second
    cases second with
    | literalStands stands => rw [stands] at absent; cases absent
    | literalAbsent => rfl
  | rangeTaken first within =>
    intro other second
    cases second with
    | rangeTaken first' => rw [same_character first first']
    | rangeAbsent absent => rw [characterIs_of first, within] at absent; cases absent
  | rangeAbsent absent =>
    intro other second
    cases second with
    | rangeTaken first within => rw [characterIs_of first, within] at absent; cases absent
    | rangeAbsent => rfl
  | anyTaken first =>
    intro other second
    cases second with
    | anyTaken first' => rw [same_character first first']
    | anyAbsent ends => rw [first] at ends; cases ends
  | anyAbsent ends =>
    intro other second
    cases second with
    | anyTaken first => rw [first] at ends; cases ends
    | anyAbsent => rfl
  | classTaken first holding =>
    intro other second
    cases second with
    | classTaken first' => rw [same_character first first']
    | classAbsent absent => rw [characterIs_of first, holding] at absent; cases absent
  | classAbsent absent =>
    intro other second
    cases second with
    | classTaken first holding => rw [characterIs_of first, holding] at absent; cases absent
    | classAbsent => rfl
  | rule _ innerIh =>
    intro other second
    cases second with
    | rule inner => exact innerIh inner
  | sequenceEmpty =>
    intro other second
    cases second
    rfl
  | sequenceFails _ firstIh =>
    intro other second
    cases second with
    | sequenceFails => rfl
    | sequenceStep first' => cases firstIh first'
  | sequenceStep _ _ firstIh restIh =>
    intro other second
    cases second with
    | sequenceFails first' => cases firstIh first'
    | sequenceStep first' rest' =>
      cases firstIh first'
      exact restIh rest'
  | choiceEmpty =>
    intro other second
    cases second
    rfl
  | choiceFirst _ firstIh =>
    intro other second
    cases second with
    | choiceFirst first' => exact firstIh first'
    | choiceNext first' => cases firstIh first'
  | choiceNext _ _ firstIh restIh =>
    intro other second
    cases second with
    | choiceFirst first' => cases firstIh first'
    | choiceNext _ rest' => exact restIh rest'
  | starStop _ innerIh =>
    intro other second
    cases second with
    | starStop => rfl
    | starStep inner' => cases innerIh inner'
  | starStep _ _ innerIh restIh =>
    intro other second
    cases second with
    | starStop inner' => cases innerIh inner'
    | starStep inner' rest' =>
      cases innerIh inner'
      exact restIh rest'
  | plusFails _ innerIh =>
    intro other second
    cases second with
    | plusFails => rfl
    | plusStep inner' => cases innerIh inner'
  | plusStep _ _ innerIh restIh =>
    intro other second
    cases second with
    | plusFails inner' => cases innerIh inner'
    | plusStep inner' rest' =>
      cases innerIh inner'
      exact restIh rest'
  | optionalTaken _ innerIh =>
    intro other second
    cases second with
    | optionalTaken inner' => exact innerIh inner'
    | optionalAbsent inner' => cases innerIh inner'
  | optionalAbsent _ innerIh =>
    intro other second
    cases second with
    | optionalTaken inner' => cases innerIh inner'
    | optionalAbsent => rfl
  | notSucceeds _ innerIh =>
    intro other second
    cases second with
    | notSucceeds => rfl
    | notFails inner' => cases innerIh inner'
  | notFails _ innerIh =>
    intro other second
    cases second with
    | notSucceeds inner' => cases innerIh inner'
    | notFails => rfl
  | andSucceeds _ innerIh =>
    intro other second
    cases second with
    | andSucceeds => rfl
    | andFails inner' => cases innerIh inner'
  | andFails _ innerIh =>
    intro other second
    cases second with
    | andSucceeds inner' => cases innerIh inner'
    | andFails => rfl
  | captureTaken _ _ innerIh restIh =>
    intro other second
    cases second with
    | captureTaken inner' rest' =>
      cases innerIh inner'
      exact restIh rest'
    | captureFails inner' => cases innerIh inner'
  | captureFails _ innerIh =>
    intro other second
    cases second with
    | captureTaken inner' => cases innerIh inner'
    | captureFails => rfl
  | referenceUnbound =>
    intro other second
    cases second
    rfl

/-- What an expression reads it reads forward. -/
theorem Matches.le {text : String} {position : Nat} {expression : CharacterExpression}
    {result : Option Nat} (matched : Matches text position expression result) :
    ∀ {stop : Nat}, result = some stop → position ≤ stop := by
  induction matched with
  | sequenceStep _ _ firstIh restIh =>
    intro stop same
    exact Nat.le_trans (firstIh rfl) (restIh same)
  | starStep _ _ innerIh restIh =>
    intro stop same
    exact Nat.le_trans (innerIh rfl) (restIh same)
  | plusStep _ _ innerIh restIh =>
    intro stop same
    exact Nat.le_trans (innerIh rfl) (restIh same)
  | rule _ innerIh => exact innerIh
  | choiceFirst _ firstIh => exact firstIh
  | choiceNext _ _ _ restIh => exact restIh
  | optionalTaken _ innerIh => exact innerIh
  | captureTaken _ _ innerIh restIh =>
    intro stop same
    exact Nat.le_trans (innerIh rfl) (restIh same)
  | _ =>
    intro stop same
    cases same
    all_goals omega

/-! ## Productions without captures

A capture and its reference are the notation's newest constructors,
which only the raw strings' productions use. An expression that holds
no reference to a name is what its substitution leaves it
(`substitute_of_not_mentions`), and an expression capture-free through
every production it reaches reads by the other constructors alone
(`matches_iff_plainMatches`): `PlainMatches`, `Matches` without
`captureTaken`, `captureFails` and `referenceUnbound`, is its relation,
so that every production but the raw strings' reads as it did before
captures were part of the notation (`production_matches_iff_plainMatches`). -/

mutual

/-- Whether `expression` holds a reference to `name` that a capture of
it inside does not bind. -/
def CharacterExpression.mentions (name : String) : CharacterExpression → Bool
  | .reference other => other == name
  | .sequence items => CharacterExpression.mentionsAny name items
  | .choice alternatives => CharacterExpression.mentionsAny name alternatives
  | .star inner | .plus inner | .optional inner | .notFollowedBy inner | .followedBy inner =>
    inner.mentions name
  | .capture other captured body =>
    captured.mentions name || (other != name && body.mentions name)
  | _ => false

/-- Whether one of `expressions` mentions `name`. -/
def CharacterExpression.mentionsAny (name : String) : List CharacterExpression → Bool
  | [] => false
  | expression :: expressions =>
    expression.mentions name || CharacterExpression.mentionsAny name expressions

end

mutual

/-- An expression's substitution of `name` leaves it as it is where it
holds no reference to `name`. -/
theorem CharacterExpression.substitute_of_not_mentions (name : String) (spelling : List Char) :
    (expression : CharacterExpression) → expression.mentions name = false →
      expression.substitute name spelling = expression
  | .literal _, _ | .range _ _, _ | .any, _ | .characterClass _ _, _ | .rule _, _ => by
    simp [CharacterExpression.substitute]
  | .reference other, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute, absent]
  | .sequence items, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substituteAll_of_not_mentions name spelling items absent]
  | .choice alternatives, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substituteAll_of_not_mentions name spelling alternatives absent]
  | .star inner, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substitute_of_not_mentions name spelling inner absent]
  | .plus inner, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substitute_of_not_mentions name spelling inner absent]
  | .optional inner, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substitute_of_not_mentions name spelling inner absent]
  | .notFollowedBy inner, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substitute_of_not_mentions name spelling inner absent]
  | .followedBy inner, absent => by
    simp only [CharacterExpression.mentions] at absent
    simp [CharacterExpression.substitute,
      CharacterExpression.substitute_of_not_mentions name spelling inner absent]
  | .capture other captured body, absent => by
    simp only [CharacterExpression.mentions, Bool.or_eq_false_iff] at absent
    obtain ⟨capturedAbsent, bodyAbsent⟩ := absent
    have capturedSame := CharacterExpression.substitute_of_not_mentions name spelling captured
      capturedAbsent
    by_cases same : other = name
    · simp [CharacterExpression.substitute, same, capturedSame]
    · have bodyMentions : body.mentions name = false := by simpa [same] using bodyAbsent
      simp [CharacterExpression.substitute, same, capturedSame,
        CharacterExpression.substitute_of_not_mentions name spelling body bodyMentions]

/-- Each of `expressions` that holds no reference to `name` is left as
it is. -/
theorem CharacterExpression.substituteAll_of_not_mentions (name : String)
    (spelling : List Char) :
    (expressions : List CharacterExpression) → CharacterExpression.mentionsAny name expressions = false →
      CharacterExpression.substituteAll name spelling expressions = expressions
  | [], _ => by simp [CharacterExpression.substituteAll]
  | expression :: expressions, absent => by
    simp only [CharacterExpression.mentionsAny, Bool.or_eq_false_iff] at absent
    simp [CharacterExpression.substituteAll,
      CharacterExpression.substitute_of_not_mentions name spelling expression absent.1,
      CharacterExpression.substituteAll_of_not_mentions name spelling expressions absent.2]

end

mutual

/-- Whether `expression` holds no capture and no reference, and names
only productions `allowed` admits. -/
def CharacterExpression.captureFree (allowed : LexicalName → Bool) :
    CharacterExpression → Bool
  | .rule name => allowed name
  | .sequence items => CharacterExpression.captureFreeAll allowed items
  | .choice alternatives => CharacterExpression.captureFreeAll allowed alternatives
  | .star inner | .plus inner | .optional inner | .notFollowedBy inner | .followedBy inner =>
    inner.captureFree allowed
  | .capture _ _ _ | .reference _ => false
  | _ => true

/-- Whether each of `expressions` is capture-free. -/
def CharacterExpression.captureFreeAll (allowed : LexicalName → Bool) :
    List CharacterExpression → Bool
  | [] => true
  | expression :: expressions =>
    expression.captureFree allowed && CharacterExpression.captureFreeAll allowed expressions

end

/-- `Matches` without a capture and a reference: what an expression
reads by the notation's other constructors alone. -/
inductive PlainMatches (text : String) : Nat → CharacterExpression → Option Nat → Prop
  | literalStands (stands : standsAt text position spelling = true) :
      PlainMatches text position (.literal spelling) (some (position + byteLength spelling))
  | literalAbsent (absent : standsAt text position spelling = false) :
      PlainMatches text position (.literal spelling) none
  | rangeTaken (first : characterAt text position = some character)
      (within : inRange low high character = true) :
      PlainMatches text position (.range low high) (some (position + character.utf8Size))
  | rangeAbsent (absent : characterIs text position (inRange low high) = false) :
      PlainMatches text position (.range low high) none
  | anyTaken (first : characterAt text position = some character) :
      PlainMatches text position .any (some (position + character.utf8Size))
  | anyAbsent (ends : characterAt text position = none) : PlainMatches text position .any none
  | classTaken (first : characterAt text position = some character)
      (holding : holds character = true) :
      PlainMatches text position (.characterClass name holds)
        (some (position + character.utf8Size))
  | classAbsent (absent : characterIs text position holds = false) :
      PlainMatches text position (.characterClass name holds) none
  | rule (inner : PlainMatches text position (production name) result) :
      PlainMatches text position (.rule name) result
  | sequenceEmpty : PlainMatches text position (.sequence []) (some position)
  | sequenceFails (first : PlainMatches text position item none) :
      PlainMatches text position (.sequence (item :: items)) none
  | sequenceStep (first : PlainMatches text position item (some middle))
      (rest : PlainMatches text middle (.sequence items) result) :
      PlainMatches text position (.sequence (item :: items)) result
  | choiceEmpty : PlainMatches text position (.choice []) none
  | choiceFirst (first : PlainMatches text position alternative (some stop)) :
      PlainMatches text position (.choice (alternative :: alternatives)) (some stop)
  | choiceNext (first : PlainMatches text position alternative none)
      (rest : PlainMatches text position (.choice alternatives) result) :
      PlainMatches text position (.choice (alternative :: alternatives)) result
  | starStop (inner : PlainMatches text position expression none) :
      PlainMatches text position (.star expression) (some position)
  | starStep (inner : PlainMatches text position expression (some middle))
      (rest : PlainMatches text middle (.star expression) result) :
      PlainMatches text position (.star expression) result
  | plusFails (inner : PlainMatches text position expression none) :
      PlainMatches text position (.plus expression) none
  | plusStep (inner : PlainMatches text position expression (some middle))
      (rest : PlainMatches text middle (.star expression) result) :
      PlainMatches text position (.plus expression) result
  | optionalTaken (inner : PlainMatches text position expression (some stop)) :
      PlainMatches text position (.optional expression) (some stop)
  | optionalAbsent (inner : PlainMatches text position expression none) :
      PlainMatches text position (.optional expression) (some position)
  | notSucceeds (inner : PlainMatches text position expression none) :
      PlainMatches text position (.notFollowedBy expression) (some position)
  | notFails (inner : PlainMatches text position expression (some stop)) :
      PlainMatches text position (.notFollowedBy expression) none
  | andSucceeds (inner : PlainMatches text position expression (some stop)) :
      PlainMatches text position (.followedBy expression) (some position)
  | andFails (inner : PlainMatches text position expression none) :
      PlainMatches text position (.followedBy expression) none

/-- What an expression reads by the constructors other than a capture's
and a reference's, `Matches` reads too. -/
theorem PlainMatches.toMatches {text : String} {position : Nat}
    {expression : CharacterExpression} {result : Option Nat}
    (matched : PlainMatches text position expression result) :
    Matches text position expression result := by
  induction matched with
  | literalStands stands => exact .literalStands stands
  | literalAbsent absent => exact .literalAbsent absent
  | rangeTaken first within => exact .rangeTaken first within
  | rangeAbsent absent => exact .rangeAbsent absent
  | anyTaken first => exact .anyTaken first
  | anyAbsent ends => exact .anyAbsent ends
  | classTaken first holding => exact .classTaken first holding
  | classAbsent absent => exact .classAbsent absent
  | rule _ innerIh => exact .rule innerIh
  | sequenceEmpty => exact .sequenceEmpty
  | sequenceFails _ firstIh => exact .sequenceFails firstIh
  | sequenceStep _ _ firstIh restIh => exact .sequenceStep firstIh restIh
  | choiceEmpty => exact .choiceEmpty
  | choiceFirst _ firstIh => exact .choiceFirst firstIh
  | choiceNext _ _ firstIh restIh => exact .choiceNext firstIh restIh
  | starStop _ innerIh => exact .starStop innerIh
  | starStep _ _ innerIh restIh => exact .starStep innerIh restIh
  | plusFails _ innerIh => exact .plusFails innerIh
  | plusStep _ _ innerIh restIh => exact .plusStep innerIh restIh
  | optionalTaken _ innerIh => exact .optionalTaken innerIh
  | optionalAbsent _ innerIh => exact .optionalAbsent innerIh
  | notSucceeds _ innerIh => exact .notSucceeds innerIh
  | notFails _ innerIh => exact .notFails innerIh
  | andSucceeds _ innerIh => exact .andSucceeds innerIh
  | andFails _ innerIh => exact .andFails innerIh

/-- Where every production `allowed` admits is capture-free through the
productions `allowed` admits (`closed`), an expression capture-free so
reads by `Matches` only what it reads without a capture's and a
reference's constructors: no derivation of it takes `captureTaken`,
`captureFails` or `referenceUnbound`. -/
theorem Matches.toPlainMatches {allowed : LexicalName → Bool}
    (closed : ∀ name, allowed name = true → (production name).captureFree allowed = true)
    {text : String} {position : Nat} {expression : CharacterExpression}
    {result : Option Nat} (matched : Matches text position expression result) :
    expression.captureFree allowed = true → PlainMatches text position expression result := by
  induction matched with
  | literalStands stands => exact fun _ => .literalStands stands
  | literalAbsent absent => exact fun _ => .literalAbsent absent
  | rangeTaken first within => exact fun _ => .rangeTaken first within
  | rangeAbsent absent => exact fun _ => .rangeAbsent absent
  | anyTaken first => exact fun _ => .anyTaken first
  | anyAbsent ends => exact fun _ => .anyAbsent ends
  | classTaken first holding => exact fun _ => .classTaken first holding
  | classAbsent absent => exact fun _ => .classAbsent absent
  | @rule _ name _ _ innerIh =>
    intro free
    simp only [CharacterExpression.captureFree] at free
    exact .rule (innerIh (closed name free))
  | sequenceEmpty => exact fun _ => .sequenceEmpty
  | sequenceFails _ firstIh =>
    intro free
    simp only [CharacterExpression.captureFree, CharacterExpression.captureFreeAll,
      Bool.and_eq_true] at free
    exact .sequenceFails (firstIh free.1)
  | sequenceStep _ _ firstIh restIh =>
    intro free
    simp only [CharacterExpression.captureFree, CharacterExpression.captureFreeAll,
      Bool.and_eq_true] at free
    exact .sequenceStep (firstIh free.1) (restIh free.2)
  | choiceEmpty => exact fun _ => .choiceEmpty
  | choiceFirst _ firstIh =>
    intro free
    simp only [CharacterExpression.captureFree, CharacterExpression.captureFreeAll,
      Bool.and_eq_true] at free
    exact .choiceFirst (firstIh free.1)
  | choiceNext _ _ firstIh restIh =>
    intro free
    simp only [CharacterExpression.captureFree, CharacterExpression.captureFreeAll,
      Bool.and_eq_true] at free
    exact .choiceNext (firstIh free.1) (restIh free.2)
  | starStop _ innerIh => exact fun free => .starStop (innerIh free)
  | starStep _ _ innerIh restIh => exact fun free => .starStep (innerIh free) (restIh free)
  | plusFails _ innerIh => exact fun free => .plusFails (innerIh free)
  | plusStep _ _ innerIh restIh => exact fun free => .plusStep (innerIh free) (restIh free)
  | optionalTaken _ innerIh => exact fun free => .optionalTaken (innerIh free)
  | optionalAbsent _ innerIh => exact fun free => .optionalAbsent (innerIh free)
  | notSucceeds _ innerIh => exact fun free => .notSucceeds (innerIh free)
  | notFails _ innerIh => exact fun free => .notFails (innerIh free)
  | andSucceeds _ innerIh => exact fun free => .andSucceeds (innerIh free)
  | andFails _ innerIh => exact fun free => .andFails (innerIh free)
  | captureTaken => intro free; simp [CharacterExpression.captureFree] at free
  | captureFails => intro free; simp [CharacterExpression.captureFree] at free
  | referenceUnbound => intro free; simp [CharacterExpression.captureFree] at free

/-- An expression capture-free through every production it reaches
reads by `Matches` as by `PlainMatches`. -/
theorem matches_iff_plainMatches {allowed : LexicalName → Bool}
    (closed : ∀ name, allowed name = true → (production name).captureFree allowed = true)
    {text : String} {position : Nat} {expression : CharacterExpression}
    {result : Option Nat} (free : expression.captureFree allowed = true) :
    Matches text position expression result ↔ PlainMatches text position expression result :=
  ⟨fun matched => matched.toPlainMatches closed free, PlainMatches.toMatches⟩

/-- The productions that hold no capture: every one but the raw
strings'. -/
def withoutCaptures (name : LexicalName) : Bool :=
  !(name == .rawString || name == .rawMultiLineString)

/-- Every production but the raw strings' is capture-free through every
production it reaches. -/
theorem withoutCaptures_closed :
    ∀ name, withoutCaptures name = true →
      (production name).captureFree withoutCaptures = true := by
  intro name
  cases name <;> decide

/-- Every production but the raw strings' reads as it did before
captures were part of the notation: by `PlainMatches`. -/
theorem production_matches_iff_plainMatches {name : LexicalName}
    (plain : withoutCaptures name = true) {text : String} {position : Nat}
    {result : Option Nat} :
    Matches text position (production name) result ↔
      PlainMatches text position (production name) result :=
  matches_iff_plainMatches withoutCaptures_closed (withoutCaptures_closed name plain)

end FormalModel.Lexical
