/-!
# The character classes of the lexical structure

Each class is a `Char → Bool` over Unicode code points, stated from the
book's wording (`docs/spec/language/lexical-structure.md`) rather than
taken from Lean's core: `Char.isWhitespace` leaves out the form feed the
book counts as whitespace, and `Char.isAlpha` says nothing of the book's
intent. A predicate the book defines by a table is that table's
membership, so that "a character is in the class iff the table lists
it" holds by definition and each row is a theorem of its own.
-/

namespace FormalModel.Lexical

/-- Whether `character` is ASCII: every token is written in ASCII, so a
character outside it stands only in a comment, a string or a symbol
quoted as a string. -/
-- spec: lex.source
def isAscii (character : Char) : Bool :=
  character.toNat < 128

/-- The book's whitespace: a space, a horizontal tab, a line feed, a form
feed or a carriage return, and nothing else -- neither a vertical tab nor
a whitespace character outside ASCII. -/
-- spec: lex.whitespace
def isWhitespace (character : Char) : Bool :=
  character == ' ' || character == '\t' || character == '\n' ||
    character == '\x0c' || character == '\r'

/-- A line break, which ends a line comment: a line feed or a carriage
return. -/
-- spec: lex.comment.line
def isLineBreak (character : Char) : Bool :=
  character == '\n' || character == '\r'

/-- A letter: `a` to `z` and `A` to `Z`, so that no letter outside ASCII
begins or continues an identifier. -/
-- spec: lex.identifier
def isLetter (character : Char) : Bool :=
  ('a' ≤ character && character ≤ 'z') || ('A' ≤ character && character ≤ 'Z')

/-- A decimal digit, `0` to `9`. -/
-- spec: lex.identifier
-- spec: lex.number
def isDigit (character : Char) : Bool :=
  '0' ≤ character && character ≤ '9'

/-- A character an identifier may begin with: a letter or `_`. -/
-- spec: lex.identifier
def isIdentifierStart (character : Char) : Bool :=
  isLetter character || character == '_'

/-- A character that may continue an identifier: a letter, a digit or
`_`. -/
-- spec: lex.identifier
def isIdentifierPart (character : Char) : Bool :=
  isLetter character || isDigit character || character == '_'

/-- The book's table of special characters, in its order. `-` is not
among them: it may begin a binary selector and nothing more. -/
-- spec: lex.special-characters
def specialCharacters : List Char :=
  ['+', '*', '/', '\\', '~', '<', '>', '=', '&', '|', '@', '%', ',', '?', '!']

/-- Whether `character` is special: listed by the table. -/
-- spec: lex.special-characters
def isSpecialCharacter (character : Char) : Bool :=
  specialCharacters.contains character

/-- A character a binary selector may begin with: a special character
or `-`. -/
-- spec: lex.binary-selector
def startsBinarySelector (character : Char) : Bool :=
  character == '-' || isSpecialCharacter character

/-- An extended digit, which a radix number's digits are: a decimal
digit or an uppercase letter. Whether the radix allows it is a later
check (`isDigitOfRadix`), so that `16rZZ` is one token the grammar
refuses rather than `16` followed by an identifier. -/
-- spec: lex.number.radix
def isExtendedDigit (character : Char) : Bool :=
  isDigit character || ('A' ≤ character && character ≤ 'Z')

/-- A digit of a NewspeakNext number after `0x`: a decimal digit or an
uppercase letter from `A` to `F`, uppercase as a radix number's
extended digits are. -/
-- spec: lex.next.number.prefix
def isHexadecimalDigit (character : Char) : Bool :=
  isDigit character || ('A' ≤ character && character ≤ 'F')

/-- A digit of a NewspeakNext number after `0o`: `0` to `7`. -/
-- spec: lex.next.number.prefix
def isOctalDigit (character : Char) : Bool :=
  '0' ≤ character && character ≤ '7'

/-- A digit of a NewspeakNext number after `0b`: `0` or `1`. -/
-- spec: lex.next.number.prefix
def isBinaryDigit (character : Char) : Bool :=
  character == '0' || character == '1'

/-- The digits a NewspeakNext base prefix's letter after its `0` takes:
hexadecimal after `x`, octal after `o`, binary after `b`, and none after
any other character. -/
-- spec: lex.next.number.prefix
def baseDigits : Char → Option (Char → Bool)
  | 'x' => some isHexadecimalDigit
  | 'o' => some isOctalDigit
  | 'b' => some isBinaryDigit
  | _ => none

/-- A base prefix's letter is one byte and neither a digit, nor `_`, nor
`r`, so that no run of digits and no radix number goes on past it. -/
theorem baseDigits_letter {letter : Char} {isBaseDigit : Char → Bool}
    (prefixes : baseDigits letter = some isBaseDigit) :
    isDigit letter = false ∧ letter ≠ '_' ∧ letter ≠ 'r' ∧ letter.utf8Size = 1 := by
  unfold baseDigits at prefixes
  split at prefixes <;> first | (cases prefixes; done) | (refine ⟨rfl, ?_, ?_, rfl⟩ <;> decide)

/-- The radix a base prefix's letter spells: 16 after `x`, 8 after `o`,
2 after `b`. -/
-- spec: lex.next.number.prefix
def baseRadix : Char → Option Nat
  | 'x' => some 16
  | 'o' => some 8
  | 'b' => some 2
  | _ => none

/-- The value of an extended digit: `0` to `9` for the digits, `10` to
`35` for `A` to `Z`, and none for any other character. -/
-- spec: syntax.literal.number
def digitValue (character : Char) : Option Nat :=
  if isDigit character then
    some (character.toNat - '0'.toNat)
  else if 'A' ≤ character && character ≤ 'Z' then
    some (character.toNat - 'A'.toNat + 10)
  else
    none

/-- Whether `character` is a digit of `radix`: an extended digit whose
value is less than the radix. The radix itself is held between 2 and 36
apart from this. -/
-- spec: syntax.literal.number
def isDigitOfRadix (radix : Nat) (character : Char) : Bool :=
  match digitValue character with
  | some value => value < radix
  | none => false

/-- A character a metadata comment's tag may hold: anything but
whitespace and `:`, so that tags such as `baz-metadata` are tags. -/
-- spec: lex.comment.metadata
def isTagCharacter (character : Char) : Bool :=
  !isWhitespace character && character != ':'

/-! ## The table of special characters, row by row -/

-- spec: lex.special-characters
theorem plus_is_special : isSpecialCharacter '+' = true := by decide
-- spec: lex.special-characters
theorem asterisk_is_special : isSpecialCharacter '*' = true := by decide
-- spec: lex.special-characters
theorem slash_is_special : isSpecialCharacter '/' = true := by decide
-- spec: lex.special-characters
theorem backslash_is_special : isSpecialCharacter '\\' = true := by decide
-- spec: lex.special-characters
theorem tilde_is_special : isSpecialCharacter '~' = true := by decide
-- spec: lex.special-characters
theorem less_than_is_special : isSpecialCharacter '<' = true := by decide
-- spec: lex.special-characters
theorem greater_than_is_special : isSpecialCharacter '>' = true := by decide
-- spec: lex.special-characters
theorem equals_is_special : isSpecialCharacter '=' = true := by decide
-- spec: lex.special-characters
theorem ampersand_is_special : isSpecialCharacter '&' = true := by decide
-- spec: lex.special-characters
theorem bar_is_special : isSpecialCharacter '|' = true := by decide
-- spec: lex.special-characters
theorem at_sign_is_special : isSpecialCharacter '@' = true := by decide
-- spec: lex.special-characters
theorem percent_is_special : isSpecialCharacter '%' = true := by decide
-- spec: lex.special-characters
theorem comma_is_special : isSpecialCharacter ',' = true := by decide
-- spec: lex.special-characters
theorem question_mark_is_special : isSpecialCharacter '?' = true := by decide
-- spec: lex.special-characters
theorem exclamation_mark_is_special : isSpecialCharacter '!' = true := by decide

/-- The table has fifteen characters, none twice, so the rows above are
all of it. -/
-- spec: lex.special-characters
theorem special_characters_are_fifteen :
    specialCharacters.length = 15 ∧ specialCharacters.Nodup := by decide

/-- A character is special iff the table lists it. -/
-- spec: lex.special-characters
theorem special_iff_listed (character : Char) :
    isSpecialCharacter character = true ↔ character ∈ specialCharacters := by
  simp [isSpecialCharacter]

/-- `-` is not special, though it begins a binary selector. -/
-- spec: lex.special-characters
-- spec: lex.binary-selector
theorem minus_is_not_special :
    isSpecialCharacter '-' = false ∧ startsBinarySelector '-' = true := by decide

/-- No punctuation character that is not in the table is special. -/
-- spec: lex.special-characters
theorem other_punctuation_is_not_special :
    ['(', ')', '[', ']', '{', '}', '^', '.', ';', ':', '#', '\'', '"', '_', '$', '`'].all
      (fun character => !isSpecialCharacter character) = true := by decide

/-! ## The other classes, at their edges -/

-- spec: lex.whitespace
theorem whitespace_is_five_characters :
    [' ', '\t', '\n', '\x0c', '\r'].all isWhitespace = true := by decide

/-- A vertical tab and a no-break space are not whitespace. -/
-- spec: lex.whitespace
theorem vertical_tab_and_no_break_space_are_not_whitespace :
    isWhitespace '\x0b' = false ∧ isWhitespace '\u00a0' = false := by decide

-- spec: lex.identifier
theorem a_letter_outside_ascii_is_no_letter :
    isLetter 'é' = false ∧ isIdentifierStart 'é' = false ∧ isIdentifierPart 'é' = false := by
  decide

-- spec: lex.identifier
theorem an_identifier_begins_with_no_digit :
    isIdentifierStart '0' = false ∧ isIdentifierPart '0' = true ∧ isIdentifierStart '_' = true := by
  decide

-- spec: lex.number.radix
theorem a_lowercase_letter_is_no_extended_digit :
    isExtendedDigit 'f' = false ∧ isExtendedDigit 'F' = true ∧ isExtendedDigit 'Z' = true := by
  decide

-- spec: syntax.literal.number
theorem digits_by_radix :
    isDigitOfRadix 2 '1' = true ∧ isDigitOfRadix 2 '2' = false ∧
      isDigitOfRadix 16 'F' = true ∧ isDigitOfRadix 16 'G' = false ∧
      isDigitOfRadix 36 'Z' = true ∧ isDigitOfRadix 36 'f' = false := by
  decide

-- spec: lex.comment.metadata
theorem a_tag_holds_no_colon_and_no_whitespace :
    isTagCharacter ':' = false ∧ isTagCharacter ' ' = false ∧ isTagCharacter '-' = true := by
  decide

end FormalModel.Lexical
