import Plausible.Gen
import FormalModel.Lexical.Lexer

/-!
# Generated texts

The differential run (`Differential/Lexer.lean`) compares `ns-syntax`'s
lexer with `lex` over the repository's sources; this module writes the
texts no source has (`docs/design/formal-model.md`, "The differential
run"), in three families:

- random sequences of *atoms* -- a token, a run of whitespace or a
  comment, each spelled concretely -- printed one after another, drawn
  with Plausible's `Gen` from a catalogue that holds every kind of token
  the book names and the near ties between them;
- near-miss mutations of each such text: a character deleted, doubled or
  swapped at the boundary between two atoms, and a reserved word where a
  name stands, texts about which nothing is claimed;
- every text up to a length over a reduced alphabet, one character for
  each class the book's lexical rules distinguish.

A printed sequence reads back as the atoms it was printed from
(`GenerateProofs.lean`, `lex_print_arranged`), so a failed comparison of
one is never the generator's fault. Two atoms printed side by side can
fuse -- two identifiers become one, `a` and `:` a keyword, a `-` before
a radix number its sign -- so each atom states what may follow it
(`Boundary`), and `arrange` puts whitespace or a comment between two
atoms where nothing may.
-/

namespace FormalModel.Lexical

/-! ## Atoms -/

/-- What an atom is read as: a token of a kind, whitespace, or a comment
that is a metadata comment or not. -/
inductive AtomKind where
  | token (kind : TokenKind)
  | whitespace
  | comment (metadata : Bool)
  deriving DecidableEq, Repr

/-- What may directly follow an atom without changing how it is read,
by the first character of what follows: every scanner that could read
past the atom's end decides by that one character, so that the reading
of an atom depends on nothing after it once its boundary allows the
character there. -/
inductive Boundary where
  /-- Nothing that follows changes the atom: punctuation that no longer
  token extends, a closed comment, a closed string. -/
  | anything
  /-- An identifier, a word with a token of its own, or a symbol of one
  word: a character that continues an identifier extends it, and `:`
  makes it a keyword. -/
  | word
  /-- The identifier `r`: as a word, and a quote or a `#` may make it
  a raw string's prefix in NewspeakNext. -/
  | rawPrefix
  /-- A keyword: `:` makes it a setter keyword, `=` the refused `:=`. -/
  | keyword
  /-- A symbol of keywords: a further keyword joins it, and its last
  keyword is a keyword's. -/
  | keywordSymbol
  /-- A setter keyword: `=` makes it the identifier before `::=`. -/
  | setterKeyword
  /-- A binary selector, and `=`, `>` and `|`: a special character
  extends it, and `|` makes `|` the punctuation `||`. -/
  | selector
  /-- `<`: a special character extends it into a binary selector, `:`
  makes it `<:`, and `-` may begin `<-:`. -/
  | lessThan
  /-- `(`: `*` makes it a comment's opening. -/
  | leftParenthesis
  /-- `:`: `:` may begin `::=`, and `=` makes it the refused `:=`. -/
  | colon
  /-- A number: a digit or a letter extends it -- `e` begins an
  exponent, `r` a radix number's digits, an uppercase letter is an
  extended digit -- and `.` may begin a fraction. -/
  | number
  /-- A single-quoted string: `'` makes its closing quote a doubled
  one. -/
  | singleQuoted
  /-- The empty double-quoted string `""`, alone or a symbol's: `"` makes
  it Newspeak3's one-character string `"""`, NewspeakNext's opening of a
  multi-line string or the `#"""` that begins no symbol. -/
  | emptyDoubleQuoted
  /-- Whitespace: more whitespace joins the run. -/
  | whitespace
  /-- A line comment: it runs to a line feed or a carriage return, so
  only one of them may follow it. -/
  | lineComment
  deriving DecidableEq, Repr

/-- Whether `character` may begin what directly follows an atom with
this boundary. -/
def Boundary.allows : Boundary → Char → Bool
  | .anything, _ => true
  | .word, character => !isIdentifierPart character && character != ':'
  | .rawPrefix, character =>
    !isIdentifierPart character && character != ':' && character != '\'' &&
      character != '"' && character != '#'
  | .keyword, character => !isColonOrEquals character
  | .keywordSymbol, character => !isIdentifierPart character && !isColonOrEquals character
  | .setterKeyword, character => character != '='
  | .selector, character => !isSpecialCharacter character
  | .lessThan, character =>
    !isSpecialCharacter character && character != ':' && character != '-'
  | .leftParenthesis, character => character != '*'
  | .colon, character => !isColonOrEquals character
  | .number, character => !isIdentifierPart character && character != '.'
  | .singleQuoted, character => character != '\''
  | .emptyDoubleQuoted, character => character != '"'
  | .whitespace, character => !isWhitespace character
  | .lineComment, character => isLineBreak character

/-- A piece spelled concretely: what it is read as, its characters and
what may follow it. -/
structure Atom where
  kind : AtomKind
  spelling : List Char
  boundary : Boundary
  deriving DecidableEq, Repr

/-- A token's atom. -/
def tokenAtom (kind : TokenKind) (spelling : String) (boundary : Boundary) : Atom :=
  ⟨.token kind, spelling.toList, boundary⟩

/-- Whitespace's atom. -/
def whitespaceAtom (spelling : String) : Atom :=
  ⟨.whitespace, spelling.toList, .whitespace⟩

/-- A block comment's atom. -/
def commentAtom (metadata : Bool) (spelling : String) : Atom :=
  ⟨.comment metadata, spelling.toList, .anything⟩

/-- A line comment's atom. -/
def lineCommentAtom (spelling : String) : Atom :=
  ⟨.comment false, spelling.toList, .lineComment⟩

/-- Whether an atom is a radix number, which a number's sign before it
would read as a decimal number and an identifier (`lex.number.sign`). -/
def Atom.isRadix (atom : Atom) : Bool :=
  atom.kind == .token .radixNumber

/-- The piece an atom is read as when it begins at `position`, joined to
the token before when `joined`. -/
def Atom.pieceAt (atom : Atom) (position : Nat) (joined : Bool) : Piece :=
  match atom.kind with
  | .token kind => .token ⟨kind, position, position + bytesOf atom.spelling, joined⟩
  | .whitespace => .whitespace position (position + bytesOf atom.spelling)
  | .comment metadata => .comment position (position + bytesOf atom.spelling) metadata

/-! ## The catalogue

Every kind of token the book names, every punctuation token, the
reserved words and the words with tokens of their own, the words the
grammar reads by their text and the language ids of both dialects,
which the generated programs print (`Grammar/Generate.lean`), whitespace of
each of the book's five characters, and comments; the near ties the
book decides -- `x::`, `16rZZ`, `37r1`, `2r12`, `2r-101`, in Newspeak3
`|||` as `||` and `|`, `#||` as one symbol, `"""`, `'it''s'`, `(*)*)` -- and
characters outside ASCII where they may stand, in strings and
comments. -/

/-- Identifiers, words with tokens of their own, and symbols of one
word. -/
def wordAtoms : List Atom :=
  [tokenAtom .identifier "a" .word, tokenAtom .identifier "zA9_" .word,
    tokenAtom .identifier "_" .word, tokenAtom .identifier "self" .word,
    tokenAtom .identifier "super" .word, tokenAtom .identifier "nil" .word,
    tokenAtom .identifier "lazy" .word, tokenAtom .identifier "r" .rawPrefix,
    tokenAtom .identifier "e" .word, tokenAtom .identifier "rFF" .word,
    tokenAtom .identifier "e1" .word, tokenAtom .identifier "classy" .word,
    tokenAtom .identifier "outer" .word, tokenAtom .identifier "true" .word,
    tokenAtom .identifier "false" .word, tokenAtom .identifier "where" .word,
    tokenAtom .identifier "arg" .word, tokenAtom .identifier "of" .word,
    tokenAtom .identifier "message" .word, tokenAtom .identifier "receiverType" .word,
    tokenAtom .identifier "returnType" .word, tokenAtom .identifier "Newspeak3" .word,
    tokenAtom .identifier "NewspeakNext" .word, tokenAtom .identifier "extends" .word,
    tokenAtom .identifier "with" .word, tokenAtom .identifier "object" .word,
    tokenAtom .identifier "satisfies" .word, tokenAtom .identifier "method" .word,
    tokenAtom .identifier "return" .word,
    tokenAtom .classWord "class" .word, tokenAtom .publicWord "public" .word,
    tokenAtom .protectedWord "protected" .word, tokenAtom .privateWord "private" .word,
    tokenAtom .symbol "#a" .word, tokenAtom .symbol "#class" .word,
    tokenAtom .symbol "#Zz_9" .word]

/-- Keywords, setter keywords and symbols of keywords. -/
def keywordAtoms : List Atom :=
  [tokenAtom .keyword "a:" .keyword, tokenAtom .keyword "at:" .keyword,
    tokenAtom .keyword "x1:" .keyword, tokenAtom .setterKeyword "x::" .setterKeyword,
    tokenAtom .setterKeyword "value::" .setterKeyword, tokenAtom .symbol "#at:" .keywordSymbol,
    tokenAtom .symbol "#at:put:" .keywordSymbol]

/-- Binary selectors, and symbols of one. -/
def selectorAtoms : List Atom :=
  [tokenAtom .binarySelector "-" .selector, tokenAtom .binarySelector "+" .selector,
    tokenAtom .binarySelector "->" .selector, tokenAtom .binarySelector ">>" .selector,
    tokenAtom .binarySelector "<=" .selector, tokenAtom .binarySelector "==" .selector,
    tokenAtom .binarySelector "=>" .selector, tokenAtom .binarySelector "/" .selector,
    tokenAtom .binarySelector "//" .selector, tokenAtom .binarySelector "*" .selector,
    tokenAtom .binarySelector "," .selector, tokenAtom .binarySelector "@" .selector,
    tokenAtom .binarySelector "~~" .selector, tokenAtom .binarySelector "\\" .selector,
    tokenAtom .binarySelector "&" .selector, tokenAtom .binarySelector "%" .selector,
    tokenAtom .binarySelector "?!" .selector, tokenAtom .binarySelector "?" .selector,
    tokenAtom .binarySelector "|>" .selector,
    tokenAtom .symbol "#+" .selector, tokenAtom .symbol "#->" .selector,
    tokenAtom .symbol "#//" .selector, tokenAtom .symbol "#|" .selector,
    tokenAtom .symbol "#=" .selector, tokenAtom .symbol "#||" .selector,
    tokenAtom .symbol "#||>" .selector]

/-- Every punctuation token of the book's list but Newspeak3's `^`. -/
def punctuationAtoms : List Atom :=
  [tokenAtom .leftParenthesis "(" .leftParenthesis, tokenAtom .rightParenthesis ")" .anything,
    tokenAtom .leftBracket "[" .anything, tokenAtom .rightBracket "]" .anything,
    tokenAtom .leftBrace "{" .anything, tokenAtom .rightBrace "}" .anything,
    tokenAtom .dot "." .anything,
    tokenAtom .semicolon ";" .anything, tokenAtom .colon ":" .colon,
    tokenAtom .bar "|" .selector, tokenAtom .equals "=" .selector,
    tokenAtom .lessThan "<" .lessThan, tokenAtom .greaterThan ">" .selector,
    tokenAtom .colonColonEquals "::=" .anything, tokenAtom .eventualSendOperator "<-:" .anything]

/-- The tokens Newspeak3 reads where NewspeakNext reads others
(`r[lex.next.binary-selector]`, `r[lex.next.string]`): `||`, which
special characters may follow, `|||` being `||` and `|`, the mixin
operator `<:`, the `^`, which NewspeakNext refuses
(`r[lex.next.caret-refused]`), a string with a doubled quote, which
NewspeakNext reads as two strings, and the one-character string `"""`.
They are atoms of Newspeak3's catalogue alone (`catalogueOf`). -/
def newspeak3Atoms : List Atom :=
  [tokenAtom .doubleBar "||" .anything, tokenAtom .mixinOperator "<:" .anything,
    tokenAtom .caret "^" .anything,
    tokenAtom .singleQuotedString "'it''s'" .singleQuoted,
    tokenAtom .doubleQuotedString "\"\"\"" .anything]

/-- NewspeakNext's bars, read by maximal munch
(`r[lex.next.binary-selector]`): `||`, which a special character would
extend into a binary selector, and the binary selectors Newspeak3 reads
as `||` and what follows it. They are atoms of NewspeakNext's catalogue
alone (`catalogueOf`). -/
def nextBarAtoms : List Atom :=
  [tokenAtom .doubleBar "||" .selector, tokenAtom .binarySelector "|||" .selector,
    tokenAtom .binarySelector "||=" .selector, tokenAtom .binarySelector "||>" .selector]

/-- Decimal and radix numbers. -/
def numberAtoms : List Atom :=
  [tokenAtom .decimalNumber "0" .number, tokenAtom .decimalNumber "19" .number,
    tokenAtom .decimalNumber "007" .number, tokenAtom .decimalNumber "1.5" .number,
    tokenAtom .decimalNumber "2e10" .number, tokenAtom .decimalNumber "3e-1" .number,
    tokenAtom .decimalNumber "1.0e9" .number, tokenAtom .radixNumber "16r1F" .number,
    tokenAtom .radixNumber "2r-101" .number, tokenAtom .radixNumber "16rZZ" .number,
    tokenAtom .radixNumber "36rA.B" .number, tokenAtom .radixNumber "37r1" .number,
    tokenAtom .radixNumber "2r12" .number, tokenAtom .radixNumber "16r1Fe2" .number]

/-- NewspeakNext's numbers, which its texts alone hold
(`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`): digits
separated by `_` in every run a number has, and the base prefixes, a
prefixed number of the decimal number's kind. Newspeak3 reads each as
several tokens, so they are atoms of NewspeakNext's catalogue alone
(`catalogueOf`). -/
def nextNumberAtoms : List Atom :=
  [tokenAtom .decimalNumber "1_000" .number, tokenAtom .decimalNumber "0_7" .number,
    tokenAtom .decimalNumber "1_0.0_5" .number, tokenAtom .decimalNumber "2e1_0" .number,
    tokenAtom .decimalNumber "3_3e-1_1" .number, tokenAtom .radixNumber "1_6r1_F" .number,
    tokenAtom .radixNumber "2r-1_0.1_1e1_0" .number, tokenAtom .decimalNumber "0x1F" .number,
    tokenAtom .decimalNumber "0xA_B_C" .number, tokenAtom .decimalNumber "0o1_7" .number,
    tokenAtom .decimalNumber "0b1_0_1" .number, tokenAtom .decimalNumber "0x0" .number]

/-- Strings, and symbols of a string, that both dialects read alike: no
doubled quote, no `\` and no line break inside. -/
def stringAtoms : List Atom :=
  [tokenAtom .singleQuotedString "''" .singleQuoted,
    tokenAtom .singleQuotedString "'a'" .singleQuoted,
    tokenAtom .singleQuotedString "'é'" .singleQuoted,
    tokenAtom .singleQuotedString "'€'" .singleQuoted,
    tokenAtom .singleQuotedString "'𝔸é'" .singleQuoted,
    tokenAtom .singleQuotedString "'(* \" '" .singleQuoted,
    tokenAtom .doubleQuotedString "\"\"" .emptyDoubleQuoted,
    tokenAtom .doubleQuotedString "\"a\"" .anything,
    tokenAtom .doubleQuotedString "\"ab\"" .anything,
    tokenAtom .doubleQuotedString "\"é\"" .anything,
    tokenAtom .doubleQuotedString "\"€𝔸\"" .anything,
    tokenAtom .doubleQuotedString "\"'\"" .anything,
    tokenAtom .symbol "#'x y'" .singleQuoted, tokenAtom .symbol "#''" .singleQuoted,
    tokenAtom .symbol "#'€𝔸'" .singleQuoted]

/-- NewspeakNext's strings and symbols of a string, which its texts
alone hold (`r[lex.next.string]`, `r[lex.next.string.escape]`,
`r[lex.next.symbol.quoted]`): every escape, a scalar value's escape at
the ends of the ranges it allows and in either case, a quote escaped
in a string of either quote, the other quote unescaped, and a symbol of
a double-quoted string. Newspeak3 reads a `\` as itself and a `"` as
a comment's quote, so they are atoms of NewspeakNext's catalogue alone
(`catalogueOf`); a closed string is read the same whatever follows it. -/
def nextStringAtoms : List Atom :=
  [tokenAtom .singleQuotedString "'a\\nb'" .anything,
    tokenAtom .singleQuotedString "'\\t\\r\\0'" .anything,
    tokenAtom .singleQuotedString "'\\\\'" .anything,
    tokenAtom .singleQuotedString "'it\\'s'" .anything,
    tokenAtom .singleQuotedString "'\\\"\"'" .anything,
    tokenAtom .singleQuotedString "'\\u{41}'" .anything,
    tokenAtom .singleQuotedString "'\\u{0}'" .anything,
    tokenAtom .singleQuotedString "'\\u{d7ff}'" .anything,
    tokenAtom .singleQuotedString "'\\u{E000}'" .anything,
    tokenAtom .singleQuotedString "'\\u{10FFFF}'" .anything,
    tokenAtom .singleQuotedString "'\\u{00000a}'" .anything,
    tokenAtom .doubleQuotedString "\"\\\"\"" .anything,
    tokenAtom .doubleQuotedString "\"it's\"" .anything,
    tokenAtom .doubleQuotedString "\"é\\t€\"" .anything,
    tokenAtom .doubleQuotedString "\"\\u{1F600}\"" .anything,
    tokenAtom .symbol "#\"a b\"" .anything, tokenAtom .symbol "#\"\"" .emptyDoubleQuoted,
    tokenAtom .symbol "#'\\n'" .anything, tokenAtom .symbol "#\"\\u{41}\"" .anything]

/-- NewspeakNext's multi-line strings (`r[lex.next.string.multi-line]`,
`r[lex.next.string.indentation]`, `r[lex.next.string.line-ending]`,
`r[lex.next.string.continuation]`): a line feed, a carriage return and a
line feed together and a carriage return alone after the opening and
between lines, an indentation of spaces, of a tab and of none, no line
at all, a blank line, one of spaces and tabs the indentation does not
begin, a line indented further, a continuation, one with a space and a
tab before its line break, quotes and escapes
inside, and characters outside ASCII. Newspeak3 reads `"""` as a
string of one character, so they are atoms of NewspeakNext's catalogue
alone (`catalogueOf`); a string closed is read the same whatever follows
it. -/
def nextMultiLineAtoms : List Atom :=
  [tokenAtom .doubleQuotedString "\"\"\"\n  a\n  \"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\r\n\ta\r\n\t\"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\ra\r\"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\n\"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\n  a\n\n \t \n    b\n  \"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\n  a\\\n  b\n  \"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\r\n  a\\ \t\r\n  b\r\n  \"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\n \"a\" \\\"\"\"\n \"\"\"" .anything,
    tokenAtom .doubleQuotedString "\"\"\"\né€𝔸\\u{41}\\n\n\"\"\"" .anything]

/-- NewspeakNext's raw strings (`r[lex.next.string.raw]`,
`r[lex.next.string.raw.multi-line]`): of either quote, a `\` read as
itself, a quote inside a string the other quote or `#`s close, as many
`#`s at the end as at the start and fewer inside, the empty ones, and
multi-line ones with a line feed, a carriage return and a line feed
together and no line at all, a `\` and a `"""` inside. Newspeak3
reads `r` as an identifier, so they are atoms of NewspeakNext's
catalogue alone (`catalogueOf`); `r""` is followed by no `"`, which
would make its quotes a multi-line string's opening, and every other
string closed is read the same whatever follows it. -/
def nextRawAtoms : List Atom :=
  [tokenAtom .doubleQuotedString "r'a\\b'" .anything,
    tokenAtom .doubleQuotedString "r'\\'" .anything,
    tokenAtom .doubleQuotedString "r\"a'b\"" .anything,
    tokenAtom .doubleQuotedString "r\"\"" .emptyDoubleQuoted,
    tokenAtom .doubleQuotedString "r#\"a\"b\"#" .anything,
    tokenAtom .doubleQuotedString "r##\"\"#\"##" .anything,
    tokenAtom .doubleQuotedString "r#\"\"#" .anything,
    tokenAtom .doubleQuotedString "r\"\"\"\n  a\\n\n  \"\"\"" .anything,
    tokenAtom .doubleQuotedString "r#\"\"\"\r\n\ta \"\"\" b\r\n\t\"\"\"#" .anything,
    tokenAtom .doubleQuotedString "r\"\"\"\n\"\"\"" .anything]

/-- Whitespace of each of the book's five characters, a carriage return
and a line feed together among them. -/
def whitespaceAtoms : List Atom :=
  [whitespaceAtom " ", whitespaceAtom "\n", whitespaceAtom "   ", whitespaceAtom "\t",
    whitespaceAtom "\r\n", whitespaceAtom "\r", whitespaceAtom "\x0c", whitespaceAtom " \n\t "]

/-- Block comments, nested, metadata and not, and line comments. -/
def commentAtoms : List Atom :=
  [commentAtom false "(**)", commentAtom false "(* x *)", commentAtom false "(*(**)*)",
    commentAtom true "(* :tag: x *)", commentAtom true "(*:module: a*)",
    commentAtom false "(*é*)", commentAtom false "(* € *)", commentAtom false "(*𝔸*)",
    commentAtom false "(* ' \" *)", commentAtom false "(*)*)",
    commentAtom false "(* ** *)", lineCommentAtom "///", lineCommentAtom "/// x",
    lineCommentAtom "////", lineCommentAtom "/// é", lineCommentAtom "/// €𝔸",
    lineCommentAtom "///(*"]

/-- Every atom a generated sequence is drawn from. -/
def catalogue : List Atom :=
  wordAtoms ++ keywordAtoms ++ selectorAtoms ++ punctuationAtoms ++ numberAtoms ++ stringAtoms ++
    whitespaceAtoms ++ commentAtoms

set_option maxRecDepth 4096 in
/-- The catalogue's size, which `docs/design/formal-model.md` states
("The differential run"): an atom added or removed fails this line, so
that the document is corrected with it. -/
theorem catalogue_length : catalogue.length = 138 := rfl

/-- The atoms a generated sequence of `dialect` is drawn from: the
catalogue, read alike in both dialects, and each dialect's own besides:
Newspeak3's `||`, `<:`, `^` and strings, NewspeakNext's numbers, bars and
strings. -/
def catalogueOf : Dialect → List Atom
  | .newspeak3 => catalogue ++ newspeak3Atoms
  | .newspeakNext =>
    catalogue ++ nextNumberAtoms ++ nextBarAtoms ++ nextStringAtoms ++ nextMultiLineAtoms ++
      nextRawAtoms

/-- NewspeakNext's numbers' count, which `docs/design/formal-model.md`
states beside the catalogue's. -/
theorem nextNumberAtoms_length : nextNumberAtoms.length = 12 := rfl

/-- The counts of each dialect's own atoms besides, which
`docs/design/formal-model.md` states beside the catalogue's. -/
theorem own_atoms_length :
    newspeak3Atoms.length = 5 ∧ nextBarAtoms.length = 4 ∧ nextStringAtoms.length = 19 ∧
      nextMultiLineAtoms.length = 9 ∧ nextRawAtoms.length = 10 :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- The catalogue's atoms are atoms of every dialect's. -/
theorem catalogue_subset_catalogueOf (dialect : Dialect) :
    ∀ atom ∈ catalogue, atom ∈ catalogueOf dialect := by
  intro atom member
  cases dialect
  · exact List.mem_append_left _ member
  · exact List.mem_append_left _ (List.mem_append_left _
      (List.mem_append_left _ (List.mem_append_left _ (List.mem_append_left _ member))))

/-- The first characters of the catalogue's atoms, each once: whatever
follows an atom in a sequence begins with one of them. -/
def firstCharacters : List Char :=
  ['a', 'z', '_', 's', 'n', 'l', 'r', 'e', 'c', 'p', 'o', 't', 'f', 'w', 'm', 'N', '#', 'x', 'v',
    '-', '+', '<', '=', '/',
    '*', ',', '@', '~', '\\', '&', '%', '?', '|', '(', ')', '[', ']', '{', '}', '^', '.', ';',
    ':', '>', '0', '1', '2', '3', '\'', '"', ' ', '\n', '\t', '\r', '\x0c']

/-! ## Interpolated strings

A NewspeakNext one-line string's interpolation is read as a head, the
expression's own tokens and a middle or a tail
(`r[lex.next.string.interpolation]`): how a middle or a tail is read
depends on the interpolations open around it, so neither is an atom of
the catalogue, which an atom reads as itself wherever it stands.
The generated programs (`Grammar/Generate.lean`) print them in the
order an interpolation's expression gives them, which `interpolationStep`
follows: a head opens an interpolation, a middle stands only where the
innermost one's expression has no `(` open, a tail closes it, of the
string's own quote, and inside one no atom holds a line break, since
the string stands on one line. Their texts hold no `\`, quote or line
break, so that each is read to its `\(` or its quote whatever follows. -/

/-- The parts of an interpolated string a generated program prints: a
head of a quote, a middle, and a tail of a quote, each with its text. -/
inductive InterpolationShape where
  | head (quote : Char) (text : List Char)
  | middle (text : List Char)
  | tail (quote : Char) (text : List Char)
  deriving DecidableEq, Repr

/-- The characters an interpolated string's quote may be. -/
def interpolationQuotes : List Char := ['\'', '"']

/-- A text that no scanner of a one-line string stops in: no `\`, no
quote of either kind and no line break. -/
def isPlainText (text : List Char) : Bool :=
  text.all fun character =>
    character != '\\' && !interpolationQuotes.contains character && !isLineBreak character

/-- Whether a shape is one `lexFrom_spellingOf_interpolated` speaks of:
its quote one of a string's, its text plain. -/
def InterpolationShape.isWellFormed : InterpolationShape → Bool
  | .head quote text | .tail quote text => interpolationQuotes.contains quote && isPlainText text
  | .middle text => isPlainText text

/-- A shape's atom: a head is its quote, its text and `\(`; a middle `)`,
its text and `\(`; a tail `)`, its text and its quote. What follows any
of them leaves it as it is. -/
def InterpolationShape.atom : InterpolationShape → Atom
  | .head quote text => ⟨.token .stringHead, quote :: text ++ ['\\', '('], .anything⟩
  | .middle text => ⟨.token .stringMiddle, ')' :: text ++ ['\\', '('], .anything⟩
  | .tail quote text => ⟨.token .stringTail, ')' :: text ++ [quote], .anything⟩

/-- The interpolated strings' parts a generated program prints: heads
and tails of either quote, with an empty text, one character and one
outside ASCII, and middles alike. -/
def interpolationShapes : List InterpolationShape :=
  [.head '\'' [], .head '\'' ['a'], .head '"' [], .head '"' ['é', ' '],
    .middle [], .middle ['a', ' ', 'b'], .middle ['€'],
    .tail '\'' [], .tail '\'' ['a'], .tail '"' [], .tail '"' [' ', 'é']]

/-- Every shape is well formed. -/
theorem interpolationShapes_wellFormed :
    ∀ shape ∈ interpolationShapes, shape.isWellFormed = true := by
  decide

/-- The atoms of an interpolated string's parts. -/
def interpolationAtoms : List Atom :=
  interpolationShapes.map InterpolationShape.atom

/-- The interpolations open where a sequence stands, innermost first:
each one's quote and how many `(` its expression holds open. -/
abbrev OpenStrings := List (Char × Nat)

/-- The interpolations open after `atom`, or none where it may not stand:
a head opens one; a middle stands where the innermost has no `(` open;
a tail, of the innermost one's quote, closes it there; a `(` and a `)`
inside one are counted, a `)` that would close it standing for none;
and any other atom holds no line break inside one. -/
def interpolationStep (strings : OpenStrings) (atom : Atom) : Option OpenStrings :=
  if atom.kind == .token .stringHead then
    atom.spelling.head?.map fun quote => (quote, 0) :: strings
  else if atom.kind == .token .stringMiddle then
    match strings with
    | (quote, 0) :: outer => some ((quote, 0) :: outer)
    | _ => none
  else if atom.kind == .token .stringTail then
    match strings with
    | (quote, 0) :: outer => if atom.spelling.getLast? == some quote then some outer else none
    | _ => none
  else if atom.kind == .token .leftParenthesis then
    match strings with
    | (quote, count) :: outer => some ((quote, count + 1) :: outer)
    | [] => some []
  else if atom.kind == .token .rightParenthesis then
    match strings with
    | (quote, count + 1) :: outer => some ((quote, count) :: outer)
    | (_, 0) :: _ => none
    | [] => some []
  else
    match strings with
    | [] => some []
    | _ :: _ => if atom.spelling.any isLineBreak then none else some strings

/-- The interpolations open after a sequence, from `strings`. -/
def interpolationsAfter (strings : OpenStrings) : List Atom → Option OpenStrings
  | [] => some strings
  | atom :: rest => (interpolationStep strings atom).bind fun next => interpolationsAfter next rest

/-- Whether every interpolation a sequence opens it closes, in order. -/
def interpolationsClose (atoms : List Atom) : Bool :=
  interpolationsAfter [] atoms == some []

/-- The atoms a generated program of `dialect` prints: its catalogue's,
and in NewspeakNext, whose strings interpolate, an interpolated string's
parts besides (`Grammar/Generate.lean`). -/
def programAtomsOf : Dialect → List Atom
  | .newspeak3 => catalogueOf .newspeak3
  | .newspeakNext => catalogueOf .newspeakNext ++ interpolationAtoms

/-! ## Printing and reading -/

/-- The characters of a sequence of atoms, one after another. -/
def spellingOf (atoms : List Atom) : List Char :=
  atoms.flatMap Atom.spelling

/-- The text a sequence of atoms prints as. -/
def print (atoms : List Atom) : String :=
  String.ofList (spellingOf atoms)

/-- The pieces a sequence of atoms is read as from `position`, after the
piece `previous`: each atom's piece, then the end-of-input token. -/
def readingFrom : Option Piece → Nat → List Atom → List Piece
  | previous, position, [] => [.token ⟨.endOfInput, position, position, joins previous⟩]
  | previous, position, atom :: rest =>
    atom.pieceAt position (joins previous) ::
      readingFrom (some (atom.pieceAt position (joins previous)))
        (position + bytesOf atom.spelling) rest

/-- The pieces a printed sequence of atoms is read as. -/
def reading (atoms : List Atom) : List Piece :=
  readingFrom none 0 atoms

/-! ## Arranging a sequence so that it prints as itself -/

/-- Whether `atom` before `next` makes `next` a number after its sign:
the binary selector `-` alone before a radix number, which would read as
a decimal number and an identifier (`lex.number.sign`). -/
def signs (atom next : Atom) : Bool :=
  atom.kind == .token .binarySelector && bytesOf atom.spelling == 1 &&
    atom.spelling.head? == some '-' && next.isRadix

/-- Whether `next` may directly follow `atom`, each still read as
itself. -/
def joinable (atom next : Atom) : Bool :=
  match next.spelling with
  | first :: _ => atom.boundary.allows first && !signs atom next
  | [] => false

/-- Whether every atom of a sequence may directly follow the one
before. -/
def chainJoinable : List Atom → Bool
  | atom :: next :: rest => joinable atom next && chainJoinable (next :: rest)
  | _ => true

/-- A space, a line break and the empty comment: what `arrange` puts
between two atoms that may not touch. -/
def space : Atom := whitespaceAtom " "
def lineBreak : Atom := whitespaceAtom "\n"
def emptyComment : Atom := commentAtom false "(**)"

/-- The separators `arrange` tries, in order: a space; a line break, which
ends a line comment; the empty comment, between two runs of whitespace;
and a line break then the empty comment, between a line comment and
whitespace. -/
def separators : List (List Atom) :=
  [[space], [lineBreak], [emptyComment], [lineBreak, emptyComment]]

/-- What goes between `atom` and `next`: nothing where they may touch,
the first separator that lets each touch its neighbour otherwise. -/
def separatorBetween (atom next : Atom) : List Atom :=
  if joinable atom next then []
  else (separators.find? fun separator => chainJoinable (atom :: separator ++ [next])).getD []

/-- A sequence with a separator put between every two atoms that may not
touch, so that it prints as itself (`lex_print_arranged`). -/
def arrange : List Atom → List Atom
  | atom :: next :: rest => atom :: separatorBetween atom next ++ arrange (next :: rest)
  | other => other

/-! ## Random sequences -/

open Plausible

/-- The most atoms a random sequence holds: long enough for every pair
of atoms to meet, short enough that a mutation lands near a near tie. -/
def maximumAtoms : Nat := 40

set_option maxRecDepth 4096 in
/-- Atoms drawn from `dialect`'s catalogue, each carrying its
membership, so that every sequence the generator yields is one
`lex_print_arranged` speaks of. -/
def drawAtoms (dialect : Dialect) : Gen (List { atom // atom ∈ catalogueOf dialect }) := do
  let count ← Gen.chooseNatLt 1 (maximumAtoms + 1) (by decide)
  (List.range count.val).mapM fun _ => do
    let index ← Gen.chooseNatLt 0 (catalogueOf dialect).length
      (by cases dialect <;> decide)
    return ⟨(catalogueOf dialect)[index.val]'index.property.2, List.getElem_mem _⟩

/-- The atoms a text of `dialect` begins with, so that the dialect it is
read in (`r[lex.next.dialect]`) is `dialect`: none for Newspeak3, and for
NewspeakNext its language id and a line feed. Both are atoms of the
catalogue, so that a sequence they begin is one `lex_print_arranged`
speaks of. -/
def dialectHeader : Dialect → List Atom
  | .newspeak3 => []
  | .newspeakNext => [tokenAtom .identifier "NewspeakNext" .word, lineBreak]

set_option maxRecDepth 4096 in
/-- Every atom a dialect's header begins a text with is an atom of the
catalogue, so that a random sequence of either dialect reads back as
its pieces (`lex_print_arranged`). -/
theorem dialectHeader_catalogued (dialect : Dialect) :
    ∀ atom ∈ dialectHeader dialect, atom ∈ catalogueOf dialect := by
  cases dialect <;> decide +kernel

/-- A random sequence of `dialect`, its header first, arranged. -/
def randomSequence (dialect : Dialect) : Gen (List Atom) := do
  return arrange (dialectHeader dialect ++ (← drawAtoms dialect).map Subtype.val)

/-! ## Near-miss mutations -/

/-- The character offsets at which one atom of a sequence ends and the
next begins. -/
def boundaries (atoms : List Atom) : List Nat :=
  (atoms.dropLast.foldl (fun (offset, found) atom =>
      let next := offset + atom.spelling.length
      (next, next :: found)) (0, [])).2.reverse

/-- The characters with the one at `index` deleted. -/
def deleteAt (characters : List Char) (index : Nat) : List Char :=
  characters.eraseIdx index

/-- The characters with the one at `index` written twice. -/
def doubleAt (characters : List Char) (index : Nat) : List Char :=
  match characters[index]? with
  | some character => characters.insertIdx index character
  | none => characters

/-- The characters with `character` inserted before the one at `index`. -/
def insertAt (characters : List Char) (index : Nat) (character : Char) : List Char :=
  characters.insertIdx index character

/-- The characters with the ones at `index` and after it swapped. -/
def swapAt (characters : List Char) (index : Nat) : List Char :=
  match characters[index]?, characters[index + 1]? with
  | some first, some second => (characters.set index second).set (index + 1) first
  | _, _ => characters

/-- The atom with its name replaced by `word`: an identifier becomes the
word, a keyword or a setter keyword the word before its colons; any
other atom stays. -/
def withName (word : String) (atom : Atom) : Atom :=
  match atom.kind with
  | .token .identifier => { atom with spelling := word.toList }
  | .token .keyword => { atom with spelling := word.toList ++ [':'] }
  | .token .setterKeyword => { atom with spelling := word.toList ++ [':', ':'] }
  | _ => atom

/-- Whether an atom names something, so that a reserved word may stand in
its place. -/
def isName (atom : Atom) : Bool :=
  match atom.kind with
  | .token .identifier | .token .keyword | .token .setterKeyword => true
  | _ => false

/-- One near miss of a printed sequence, its file's suffix and its text:
a character deleted, doubled or swapped at a boundary between two atoms,
a reserved word in place of a name, a character no rule reads -- `$`
or a byte-order mark -- or a near miss of a NewspeakNext string
(`nearMissStrings`) inserted between two atoms. -/
structure Mutation where
  name : String
  text : List Char

/-- A boundary drawn among a sequence's, the character just before it or
just after it: the offset a mutation acts at. -/
def drawOffset (atoms : List Atom) : Gen Nat := do
  let total := (spellingOf atoms).length
  match boundaries atoms with
  | [] => return 0
  | first :: others =>
    let index ← Gen.chooseNatLt 0 (others.length + 1) (by omega)
    let boundary := (first :: others).getD index.val first
    let before ← Gen.chooseNatLt 0 2 (by decide)
    return if before.val == 1 && boundary > 0 then boundary - 1 else min boundary (total - 1)

/-- A boundary drawn among a sequence's, or the text's start where it has
none: the offset an insertion acts at. -/
def drawBoundary (atoms : List Atom) : Gen Nat := do
  match boundaries atoms with
  | [] => return 0
  | first :: others =>
    let index ← Gen.chooseNatLt 0 (others.length + 1) (by omega)
    return (first :: others).getD index.val first

/-- Strings NewspeakNext refuses, each near one it reads
(`r[lex.next.string]`, `r[lex.next.string.escape.invalid]`,
`r[lex.next.string.one-line]`, `r[lex.next.string.multi-line]`,
`r[lex.next.string.indentation]`, `r[lex.next.string.interpolation]`):
an unknown escape, a scalar
value's escape just past each end of its ranges, empty, of seven digits
or without its braces, a line break inside a string and a symbol, a
`\` before a line break in a one-line string, a string the text ends in
after its `\`; and a `"""` that no line break follows, directly or after
a space, a multi-line string the text ends in, one with a line indented
less than its closing line or by a tab where the closing line has
spaces, one whose closing `"""` follows other text, one with an unknown
escape, one whose last line ends in a continuation, alone or before a
space, a `\` before a space and a line break in a one-line string, and
a symbol of one; and a raw string the text ends in, of either quote and
with `#`s, one with fewer `#`s at its end than at its start, a line
break inside a one-line raw string, a raw `"""` that no line break
follows, a multi-line raw string with a line indented less than its
closing line, one whose closing delimiter follows other text, and the
refused `r#"""#`; and interpolations: one, two and nested ones a
string reads, one the text ends in, alone and inside another, a string
the text ends in after one, a line break after one in a one-line
string, a line break inside a one-line string's interpolation, in
whitespace, after a line comment and in a multi-line string, a
multi-line string's line after one indented less than its closing line,
a closing `"""` after one on its line, an unknown escape after one, and
a quoted symbol's `\(`, which is no interpolation; and a `^`, which
NewspeakNext refuses (`r[lex.next.caret-refused]`), beside one inside a
string, which it reads. A Newspeak3 text reads most of them as strings. -/
def nearMissStrings : List String :=
  ["'\\q'", "'\\(x)'", "'\\u{}'", "'\\u{1234567}'", "'\\u{110000}'", "'\\u{D800}'",
    "'\\u{dfff}'", "'\\u{41'", "'\\u41'", "\"a\nb\"", "'a\r\nb'", "#'\\x'", "#\"a\rb\"",
    "'a\\\nb'", "'\\", "\"\"\"a\"\"\"", "\"\"\" \n\"\"\"", "\"\"\"\n  a",
    "\"\"\"\n  a\n b\n  \"\"\"", "\"\"\"\n\ta\n  \"\"\"", "\"\"\"\n  a \"\"\"\n  \"\"\"",
    "\"\"\"\n  \\q\n  \"\"\"", "\"\"\"\n  a\\\n  \"\"\"", "\"\"\"\n  a\\ \n\"\"\"", "'a\\ \nb'",
    "#\"\"\"\n  a\n  \"\"\"", "r'a", "r#\"a\"", "r##\"a\"#", "r\"a\nb\"",
    "r\"\"\"a\"\"\"", "r\"\"\"\n  a\n b\n  \"\"\"", "r\"\"\"\n  a \"\"\"\n  \"\"\"", "r#\"\"\"#",
    "'a\\(b)c\\(d)e'", "\"\\((a) b)\"", "'\\(\"\\(x)\")'", "'\\(x", "'\\(\"\\(x", "'\\(x)",
    "'\\(x)\nb'", "'\\(\nx)'", "'\\(x /// c\n)'", "'\\(\"\"\"\n  a\n  \"\"\")'",
    "\"\"\"\n  \\(x)\n b\n  \"\"\"", "\"\"\"\n  \\(x)\"\"\"", "'\\(x)\\q'", "#'\\(x)'", "^",
    "'a^b'"]

/-- The near misses of one sequence, each drawn afresh. The inserted
characters are the ones the exhaustive alphabet leaves out: `$`, an
ASCII character outside every token, and the byte-order mark, three
bytes in UTF-8 that only a source's start could treat apart. -/
def mutations (dialect : Dialect) (atoms : List Atom) : Gen (List Mutation) := do
  let characters := spellingOf atoms
  let deleted ← drawOffset atoms
  let doubled ← drawOffset atoms
  let swapped ← drawOffset atoms
  let wordIndex ← Gen.chooseNatLt 0 (reservedWordsOf dialect).length (by cases dialect <;> decide)
  let word := (reservedWordsOf dialect).getD wordIndex.val "self"
  let reserved ← match atoms.zipIdx.filter (fun (atom, _) => isName atom) with
    | [] => pure characters
    | first :: others => do
      let chosen ← Gen.chooseNatLt 0 (others.length + 1) (by omega)
      let target := ((first :: others).getD chosen.val first).2
      pure (spellingOf (atoms.mapIdx fun index atom =>
        if index == target then withName word atom else atom))
  let dollar ← drawBoundary atoms
  let byteOrderMark ← drawBoundary atoms
  let stringBoundary ← drawBoundary atoms
  let stringIndex ← Gen.chooseNatLt 0 nearMissStrings.length (by decide)
  let string := (nearMissStrings.getD stringIndex.val "'\\q'").toList
  return [⟨"deleted", deleteAt characters deleted⟩, ⟨"doubled", doubleAt characters doubled⟩,
    ⟨"swapped", swapAt characters swapped⟩, ⟨"reserved", reserved⟩,
    ⟨"dollar", insertAt characters dollar '$'⟩,
    ⟨"byte-order-mark", insertAt characters byteOrderMark '\uFEFF'⟩,
    ⟨"string", characters.take stringBoundary ++ string ++ characters.drop stringBoundary⟩]

/-- A random text and its near misses: the printed sequence, then each
mutation. -/
structure RandomText where
  sequence : List Atom
  mutations : List Mutation

/-- `count` random texts of `dialect`, each with its near misses. -/
def randomTexts (dialect : Dialect) (count : Nat) : Gen (List RandomText) :=
  (List.range count).mapM fun _ => do
    let sequence ← randomSequence dialect
    return ⟨sequence, ← mutations dialect sequence⟩

/-- How many near misses `mutations` makes of each sequence. -/
def mutationsPerText : Nat := 7

/-- `count` random texts of `dialect` drawn from `seed`: the same on every platform
and run, so that a seed the log printed repeats a failing run. A
generator's failure is answered as the error it is, never as no texts,
so that a run whose draws failed compares nothing silently. -/
def randomTextsFrom (dialect : Dialect) (seed count : Nat) : Except String (List RandomText) :=
  match ReaderT.run (StateT.run (randomTexts dialect count) (ULift.up (mkStdGen seed)))
      ⟨maximumAtoms⟩ with
  | .ok (texts, _) => .ok texts
  | .error (.genError message) => .error message

/-! ## Every short text over a reduced alphabet -/

/-- The reduced alphabet: one character for each class the book's
lexical rules tell apart, so that every short text over it meets every
near tie a short text can hold. -/
def reducedAlphabet : List Char :=
  [ -- A lowercase letter, which begins and continues an identifier, and
    -- which no number reads.
    'a',
    -- The last lowercase letter, the end of the range `lex.identifier`
    -- reads as letters.
    'z',
    -- An uppercase letter: an identifier's letter, and an extended digit
    -- of a radix number (`lex.number.radix`).
    'A',
    -- A digit that is a digit of every radix, binary included.
    '1',
    -- The largest decimal digit: beyond the radix of `2r9`, and a radix
    -- of its own in `9r`.
    '9',
    -- Zero, a leading zero and a digit of every radix.
    '0',
    -- The radix letter of `lex.number.radix`.
    'r',
    -- The exponent letter of `lex.number`.
    'e',
    -- The one identifier character that is neither a letter nor a digit.
    '_',
    -- A keyword's and a setter keyword's colon, `:` alone, `::=`, `<:`,
    -- `<-:`, and the refused `:=` (`lex.assignment-refused`).
    ':',
    -- A special character that is the punctuation `=` alone, and the end
    -- of `::=` and `:=`.
    '=',
    -- The binary selector that is no special character: a number's sign,
    -- an exponent's and a radix number's sign, and the middle of `<-:`.
    '-',
    -- A special character with no other role.
    '+',
    -- A special character that is the punctuation `<` alone, and begins
    -- `<:` and `<-:`.
    '<',
    -- A special character that is the punctuation `>` alone.
    '>',
    -- A special character that is the punctuation `|` alone, and `||`.
    '|',
    -- A special character that begins a line comment, `///`.
    '/',
    -- A special character that opens and closes a block comment with
    -- `(` and `)`.
    '*',
    -- The punctuation `(`, a block comment's opening, and the refused
    -- literal array `#(` (`lex.literal-array-refused`).
    '(',
    -- The punctuation `)`, and a block comment's closing.
    ')',
    -- A single-quoted string's quote, doubled inside it, and a symbol's
    -- string.
    '\'',
    -- A double-quoted string's quote, and the one-character string.
    '"',
    -- A symbol's `#`, refused where no symbol's form follows
    -- (`lex.symbol`).
    '#',
    -- The punctuation `.`, and a fraction's point.
    '.',
    -- Whitespace that ends no line comment.
    ' ',
    -- Whitespace that ends a line comment.
    '\n',
    -- A character outside ASCII, of two bytes: refused outside a comment
    -- and a string (`lex.source`), and an offset that is no character
    -- count inside them.
    'é']

/-- The reduced alphabet of `dialect`'s texts: for NewspeakNext the
letters of its base prefixes besides (`r[lex.next.number.prefix]`),
`_` already the separator of `r[lex.next.number.separator]`, and the
`\` that begins an escape (`r[lex.next.string.escape]`), which the
alphabet's `r`, `0`, `b` and quotes make valid escapes and refused
ones of. -/
def reducedAlphabetOf : Dialect → List Char
  | .newspeak3 => reducedAlphabet
  | .newspeakNext => reducedAlphabet ++ ['x', 'o', 'b', '\\']

/-- How many texts of exactly `length` characters an alphabet spells. -/
def textCount (alphabet : List Char) (length : Nat) : Nat :=
  alphabet.length ^ length

/-- The text of exactly `length` characters numbered `index` among those
over `alphabet`: the index's digits in base `alphabet.length`, the first
character the most significant, so that the texts are numbered in the
alphabet's order and each is computed alone, without the others. -/
def exhaustiveText (alphabet : List Char) (length index : Nat) : List Char :=
  (List.range length).foldl
    (fun (rest, text) _ =>
      (rest / alphabet.length, alphabet.getD (rest % alphabet.length) ' ' :: text))
    (index, []) |>.2

end FormalModel.Lexical
