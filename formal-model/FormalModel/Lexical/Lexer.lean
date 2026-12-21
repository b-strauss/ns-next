import FormalModel.Lexical.Segmentation

/-!
# The lexer

`lex` reads a text into its pieces, or the refusal that ends them, in a
dialect, as the declarative segmentation (`Segmentation.lean`) states
them;
`LexerProofs.lean` proves that it computes the segmentation's one
solution.

It reads the text's characters as a list, one suffix at a time, the
suffix paired with the byte offset at which it begins: the offsets are
the relation's, and reading a suffix rather than looking a position up
in the text keeps each step proportional to what it reads, where the
relation's `characterAt` walks the text from its start. Every scanner
below follows one production of the relation and answers where it
stops and the characters from there on (`Scan`).

No function recurses through the native stack in proportion to its
input: every scanner and the main loop call themselves only in tail
position, which the compiler turns into a loop, and a nested comment's
depth is a counter (`commentEnd`), not a recursion. Each terminates
without fuel: a scanner by structural recursion on the suffix, the main
loop (`lexFrom`) and the run of a symbol's keywords (`keywordsEnd`) by a
well-founded measure on the bytes they have left to read, which every
step lowers by what it consumed.
-/

namespace FormalModel.Lexical

/-! ## Suffixes and what a step consumes -/

/-- The UTF-8 bytes `characters` take. -/
def bytesOf : List Char → Nat
  | [] => 0
  | character :: rest => character.utf8Size + bytesOf rest

theorem bytesOf_append (consumed after : List Char) :
    bytesOf (consumed ++ after) = bytesOf consumed + bytesOf after := by
  induction consumed with
  | nil => simp [bytesOf]
  | cons character rest inductionHypothesis =>
    simp only [List.cons_append, bytesOf, inductionHypothesis]
    omega

/-- Where a scanner stops, and the characters from there on. -/
abbrev Scan := Nat × List Char

/-- Reading from `position`, whose characters are `rest`, consumed a
prefix of `rest` and stopped at `stop`, its bytes past `position`, with
`after` left. -/
def Consumes (rest : List Char) (position stop : Nat) (after : List Char) : Prop :=
  ∃ consumed, rest = consumed ++ after ∧ stop = position + bytesOf consumed

/-- Reading consumed at least one character. -/
def Advances (rest : List Char) (position stop : Nat) (after : List Char) : Prop :=
  Consumes rest position stop after ∧ position < stop

theorem Consumes.refl (rest : List Char) (position : Nat) : Consumes rest position position rest :=
  ⟨[], by simp, by simp [bytesOf]⟩

theorem Consumes.step {character : Char} {after : List Char} {position stop : Nat}
    {left : List Char} (consumes : Consumes after (position + character.utf8Size) stop left) :
    Consumes (character :: after) position stop left := by
  obtain ⟨consumed, split, stops⟩ := consumes
  exact ⟨character :: consumed, by simp [split], by simp [bytesOf]; omega⟩

theorem Consumes.trans {rest middleRest after : List Char} {position middle stop : Nat}
    (first : Consumes rest position middle middleRest)
    (second : Consumes middleRest middle stop after) : Consumes rest position stop after := by
  obtain ⟨consumed, split, stops⟩ := first
  obtain ⟨otherConsumed, otherSplit, otherStops⟩ := second
  exact ⟨consumed ++ otherConsumed, by simp [split, otherSplit],
    by rw [bytesOf_append]; omega⟩

theorem Consumes.monotone {rest after : List Char} {position stop : Nat}
    (consumes : Consumes rest position stop after) : position ≤ stop := by
  obtain ⟨_, _, stops⟩ := consumes
  omega

theorem Advances.step {character : Char} {after : List Char} {position stop : Nat}
    {left : List Char} (consumes : Consumes after (position + character.utf8Size) stop left) :
    Advances (character :: after) position stop left :=
  ⟨consumes.step, by have := consumes.monotone; have := Char.utf8Size_pos character; omega⟩

/-- What an advancing step leaves has fewer bytes than what it read:
the measure the loops terminate by. -/
theorem Advances.fewer_bytes {rest after : List Char} {position stop : Nat}
    (advances : Advances rest position stop after) : bytesOf after < bytesOf rest := by
  obtain ⟨⟨consumed, split, stops⟩, longer⟩ := advances
  rw [split, bytesOf_append]
  omega

/-- An ASCII character is one byte. -/
theorem utf8Size_of_isAscii {character : Char} (ascii : isAscii character = true) :
    character.utf8Size = 1 := by
  simp only [isAscii, decide_eq_true_eq] at ascii
  have small : character.val ≤ 127 := by
    rw [UInt32.le_iff_toNat_le]
    exact Nat.le_of_lt_succ ascii
  simp [Char.utf8Size, small]

/-- ASCII characters are one byte each. -/
theorem bytesOf_of_ascii (characters : List Char) (ascii : characters.all isAscii = true) :
    bytesOf characters = characters.length := by
  induction characters with
  | nil => rfl
  | cons character rest inductionHypothesis =>
    simp only [List.all_cons, Bool.and_eq_true] at ascii
    simp [bytesOf, utf8Size_of_isAscii ascii.1, inductionHypothesis ascii.2]
    omega

/-- Every special character and `-` is one byte. -/
theorem utf8Size_of_startsBinarySelector {character : Char}
    (begins : startsBinarySelector character = true) : character.utf8Size = 1 := by
  simp only [startsBinarySelector, isSpecialCharacter, specialCharacters, Bool.or_eq_true,
    beq_iff_eq, List.contains_eq_mem, List.mem_cons, List.mem_nil_iff, or_false,
    decide_eq_true_eq] at begins
  rcases begins with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
    rfl | rfl | rfl | rfl <;> rfl

theorem utf8Size_of_isSpecialCharacter {character : Char}
    (special : isSpecialCharacter character = true) : character.utf8Size = 1 :=
  utf8Size_of_startsBinarySelector (by simp [startsBinarySelector, special])

/-! ## Repetitions -/

/-- The greedy run of characters that `holds` (`Run`). -/
def runEnd (holds : Char → Bool) : List Char → Nat → Scan
  | [], position => (position, [])
  | character :: after, position =>
    if holds character then runEnd holds after (position + character.utf8Size)
    else (position, character :: after)

theorem runEnd_consumes (holds : Char → Bool) (rest : List Char) (position : Nat) :
    Consumes rest position (runEnd holds rest position).1 (runEnd holds rest position).2 := by
  induction rest generalizing position with
  | nil => exact Consumes.refl _ _
  | cons character after inductionHypothesis =>
    simp only [runEnd]
    split
    · exact (inductionHypothesis _).step
    · exact Consumes.refl _ _

/-- A greedy run of one or more characters that `holds`
(`NonemptyRun`). -/
def nonemptyRunEnd (holds : Char → Bool) : List Char → Nat → Option Scan
  | character :: after, position =>
    if holds character then some (runEnd holds after (position + character.utf8Size)) else none
  | [], _ => none

theorem nonemptyRunEnd_advances {holds : Char → Bool} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : nonemptyRunEnd holds rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  cases rest with
  | nil => simp [nonemptyRunEnd] at scanned
  | cons character after =>
    simp only [nonemptyRunEnd] at scanned
    split at scanned
    · cases scanned
      exact Advances.step (runEnd_consumes _ _ _)
    · cases scanned

/-! ## Names -/

/-- An identifier (`Identifier`). -/
def identifierEnd : List Char → Nat → Option Scan
  | character :: after, position =>
    if isIdentifierStart character then
      some (runEnd isIdentifierPart after (position + character.utf8Size))
    else none
  | [], _ => none

theorem identifierEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : identifierEnd rest position = some scan) : Advances rest position scan.1 scan.2 := by
  cases rest with
  | nil => simp [identifierEnd] at scanned
  | cons character after =>
    simp only [identifierEnd] at scanned
    split at scanned
    · cases scanned
      exact Advances.step (runEnd_consumes _ _ _)
    · cases scanned

/-- A keyword (`Keyword`): an identifier, then `:` that neither `:` nor
`=` follows. -/
def keywordEnd (rest : List Char) (position : Nat) : Option Scan :=
  match identifierEnd rest position with
  | some (nameStop, ':' :: after) =>
    if after.head?.any isColonOrEquals then none else some (nameStop + 1, after)
  | _ => none

theorem keywordEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : keywordEnd rest position = some scan) : Advances rest position scan.1 scan.2 := by
  unfold keywordEnd at scanned
  split at scanned
  · rename_i nameStop after named
    split at scanned
    · cases scanned
    · cases scanned
      obtain ⟨name, longer⟩ := identifierEnd_advances named
      exact ⟨name.trans ((Consumes.refl after (nameStop + 1)).step (character := ':')),
        by simp at longer ⊢; omega⟩
  · cases scanned

/-- A setter keyword (`SetterKeyword`): an identifier, then `::` that `=`
does not follow. -/
def setterKeywordEnd (rest : List Char) (position : Nat) : Option Scan :=
  match identifierEnd rest position with
  | some (nameStop, ':' :: ':' :: after) =>
    if after.head?.any (· == '=') then none else some (nameStop + 2, after)
  | _ => none

theorem setterKeywordEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : setterKeywordEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold setterKeywordEnd at scanned
  split at scanned
  · rename_i nameStop after named
    split at scanned
    · cases scanned
    · cases scanned
      obtain ⟨name, longer⟩ := identifierEnd_advances named
      exact ⟨name.trans (((Consumes.refl after (nameStop + 1 + 1)).step (character := ':')).step
          (character := ':')), by simp at longer ⊢; omega⟩
  · cases scanned

-- The hypothesis `scanned` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- The keywords of a symbol after its first one, greedy: each keyword
read from where the one before stopped, until none follows (the rest of
`Keywords`). A loop, so that a long run of keywords needs no stack. -/
def keywordsEnd (rest : List Char) (position : Nat) : Scan :=
  match scanned : keywordEnd rest position with
  | some next => keywordsEnd next.2 next.1
  | none => (position, rest)
termination_by bytesOf rest
decreasing_by exact (keywordEnd_advances scanned).fewer_bytes

theorem keywordsEnd_consumes (rest : List Char) (position : Nat) :
    Consumes rest position (keywordsEnd rest position).1 (keywordsEnd rest position).2 := by
  induction rest, position using keywordsEnd.induct with
  | case1 rest position next scanned inductionHypothesis =>
    rw [keywordsEnd, scanned]
    exact (keywordEnd_advances scanned).1.trans inductionHypothesis
  | case2 rest position scanned =>
    rw [keywordsEnd, scanned]
    exact Consumes.refl _ _

/-! ## Operators -/

/-- The rest of a binary selector, greedy (`SelectorRest`). -/
def selectorRestEnd : List Char → Nat → Scan
  | [], position => (position, [])
  | character :: after, position =>
    if isSpecialCharacter character && !lineCommentOpening.isPrefixOf (character :: after) then
      selectorRestEnd after (position + 1)
    else (position, character :: after)

theorem selectorRestEnd_consumes (rest : List Char) (position : Nat) :
    Consumes rest position (selectorRestEnd rest position).1 (selectorRestEnd rest position).2 := by
  induction rest generalizing position with
  | nil => exact Consumes.refl _ _
  | cons character after inductionHypothesis =>
    simp only [selectorRestEnd]
    split
    · rename_i continues
      simp only [Bool.and_eq_true] at continues
      have single := utf8Size_of_isSpecialCharacter continues.1
      have consumes : Consumes after (position + character.utf8Size)
          (selectorRestEnd after (position + 1)).1 (selectorRestEnd after (position + 1)).2 := by
        rw [single]
        exact inductionHypothesis (position + 1)
      exact consumes.step
    · exact Consumes.refl _ _

/-- A binary selector (`BinarySelector`): no `///` where it begins, and
no `||` unless the bar is `munched`. -/
def binarySelectorEnd (munched : Bool) : List Char → Nat → Option Scan
  | character :: after, position =>
    if startsBinarySelector character && !lineCommentOpening.isPrefixOf (character :: after) &&
        !(['|', '|'].isPrefixOf (character :: after) && !munched) then
      some (selectorRestEnd after (position + 1))
    else none
  | [], _ => none

theorem binarySelectorEnd_advances {munched : Bool} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : binarySelectorEnd munched rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  cases rest with
  | nil => simp [binarySelectorEnd] at scanned
  | cons character after =>
    simp only [binarySelectorEnd] at scanned
    split at scanned
    · rename_i begins
      cases scanned
      simp only [Bool.and_eq_true] at begins
      have single := utf8Size_of_startsBinarySelector begins.1.1
      have consumes : Consumes after (position + character.utf8Size)
          (selectorRestEnd after (position + 1)).1 (selectorRestEnd after (position + 1)).2 := by
        rw [single]
        exact selectorRestEnd_consumes after (position + 1)
      exact Advances.step consumes
    · cases scanned

/-- A symbol's binary selector (`SymbolSelector`): no `///` where it
begins, and `||` may. -/
def symbolSelectorEnd : List Char → Nat → Option Scan
  | character :: after, position =>
    if startsBinarySelector character && !lineCommentOpening.isPrefixOf (character :: after) then
      some (selectorRestEnd after (position + 1))
    else none
  | [], _ => none

theorem symbolSelectorEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : symbolSelectorEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  cases rest with
  | nil => simp [symbolSelectorEnd] at scanned
  | cons character after =>
    simp only [symbolSelectorEnd] at scanned
    split at scanned
    · rename_i begins
      cases scanned
      simp only [Bool.and_eq_true] at begins
      have single := utf8Size_of_startsBinarySelector begins.1
      have consumes : Consumes after (position + character.utf8Size)
          (selectorRestEnd after (position + 1)).1 (selectorRestEnd after (position + 1)).2 := by
        rw [single]
        exact selectorRestEnd_consumes after (position + 1)
      exact Advances.step consumes
    · cases scanned

/-! ## Numbers -/

/-- An optional `-` (`OptionalMinus`). -/
def optionalMinusEnd (rest : List Char) (position : Nat) : Scan :=
  match rest with
  | '-' :: after => (position + 1, after)
  | _ => (position, rest)

theorem optionalMinusEnd_consumes (rest : List Char) (position : Nat) :
    Consumes rest position (optionalMinusEnd rest position).1 (optionalMinusEnd rest position).2 := by
  unfold optionalMinusEnd
  split
  · exact (Consumes.refl _ _).step (character := '-')
  · exact Consumes.refl _ _

/-- The rest of a run of digits (`DigitsRest`): a digit, or where
`separated` a `_` a digit follows, taken one at a time. -/
def digitsRestEnd (separated : Bool) (isDigitOf : Char → Bool) : List Char → Nat → Scan
  | [], position => (position, [])
  | character :: after, position =>
    if isDigitOf character then
      digitsRestEnd separated isDigitOf after (position + character.utf8Size)
    else if separated && character == '_' && after.head?.any isDigitOf then
      digitsRestEnd separated isDigitOf after (position + character.utf8Size)
    else (position, character :: after)

theorem digitsRestEnd_consumes (separated : Bool) (isDigitOf : Char → Bool) (rest : List Char)
    (position : Nat) :
    Consumes rest position (digitsRestEnd separated isDigitOf rest position).1
      (digitsRestEnd separated isDigitOf rest position).2 := by
  induction rest generalizing position with
  | nil => exact Consumes.refl _ _
  | cons character after inductionHypothesis =>
    simp only [digitsRestEnd]
    split
    · exact (inductionHypothesis _).step
    · split
      · exact (inductionHypothesis _).step
      · exact Consumes.refl _ _

/-- A run of one or more digits (`Digits`). -/
def digitsEnd (separated : Bool) (isDigitOf : Char → Bool) : List Char → Nat → Option Scan
  | character :: after, position =>
    if isDigitOf character then
      some (digitsRestEnd separated isDigitOf after (position + character.utf8Size))
    else none
  | [], _ => none

theorem digitsEnd_advances {separated : Bool} {isDigitOf : Char → Bool} {rest : List Char}
    {position : Nat} {scan : Scan}
    (scanned : digitsEnd separated isDigitOf rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  cases rest with
  | nil => simp [digitsEnd] at scanned
  | cons character after =>
    simp only [digitsEnd] at scanned
    split at scanned
    · cases scanned
      exact Advances.step (digitsRestEnd_consumes _ _ _ _)
    · cases scanned

/-- An optional fraction, taken only when complete (`Fraction`). -/
def fractionEnd (separated : Bool) (isDigitOf : Char → Bool) (rest : List Char)
    (position : Nat) : Scan :=
  match rest with
  | '.' :: after =>
    match digitsEnd separated isDigitOf after (position + 1) with
    | some scan => scan
    | none => (position, rest)
  | _ => (position, rest)

theorem fractionEnd_consumes (separated : Bool) (isDigitOf : Char → Bool) (rest : List Char)
    (position : Nat) :
    Consumes rest position (fractionEnd separated isDigitOf rest position).1
      (fractionEnd separated isDigitOf rest position).2 := by
  unfold fractionEnd
  split
  · split
    · rename_i scanned
      exact (digitsEnd_advances scanned).1.step (character := '.')
    · exact Consumes.refl _ _
  · exact Consumes.refl _ _

/-- An optional exponent, taken only when complete (`Exponent`). -/
def exponentEnd (separated : Bool) (rest : List Char) (position : Nat) : Scan :=
  match rest with
  | 'e' :: after =>
    match digitsEnd separated isDigit (optionalMinusEnd after (position + 1)).2
        (optionalMinusEnd after (position + 1)).1 with
    | some scan => scan
    | none => (position, rest)
  | _ => (position, rest)

theorem exponentEnd_consumes (separated : Bool) (rest : List Char) (position : Nat) :
    Consumes rest position (exponentEnd separated rest position).1
      (exponentEnd separated rest position).2 := by
  unfold exponentEnd
  split
  · rename_i after
    split
    · rename_i scanned
      exact ((optionalMinusEnd_consumes after (position + 1)).trans
        (digitsEnd_advances scanned).1).step (character := 'e')
    · exact Consumes.refl _ _
  · exact Consumes.refl _ _

/-- A decimal number (`DecimalNumber`). -/
def decimalNumberEnd (separated : Bool) (rest : List Char) (position : Nat) : Option Scan :=
  match digitsEnd separated isDigit rest position with
  | some integer =>
    some (exponentEnd separated (fractionEnd separated isDigit integer.2 integer.1).2
      (fractionEnd separated isDigit integer.2 integer.1).1)
  | none => none

theorem decimalNumberEnd_advances {separated : Bool} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : decimalNumberEnd separated rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold decimalNumberEnd at scanned
  split at scanned
  · rename_i integer integerScanned
    cases scanned
    obtain ⟨integerConsumes, longer⟩ := digitsEnd_advances integerScanned
    have fraction := fractionEnd_consumes separated isDigit integer.2 integer.1
    have exponent := exponentEnd_consumes separated
      (fractionEnd separated isDigit integer.2 integer.1).2
      (fractionEnd separated isDigit integer.2 integer.1).1
    exact ⟨integerConsumes.trans (fraction.trans exponent),
      by have := fraction.monotone; have := exponent.monotone; omega⟩
  · cases scanned

/-- A radix number (`RadixNumber`): its `r` and what follows taken only
when an extended digit follows the `r` or its `-`. -/
def radixNumberEnd (separated : Bool) (rest : List Char) (position : Nat) : Option Scan :=
  match digitsEnd separated isDigit rest position with
  | some (radixStop, 'r' :: afterLetter) =>
    match digitsEnd separated isExtendedDigit (optionalMinusEnd afterLetter (radixStop + 1)).2
        (optionalMinusEnd afterLetter (radixStop + 1)).1 with
    | some integer =>
      some (exponentEnd separated (fractionEnd separated isExtendedDigit integer.2 integer.1).2
        (fractionEnd separated isExtendedDigit integer.2 integer.1).1)
    | none => none
  | _ => none

theorem radixNumberEnd_advances {separated : Bool} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : radixNumberEnd separated rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold radixNumberEnd at scanned
  split at scanned
  · rename_i radixStop afterLetter radixScanned
    split at scanned
    · rename_i integer integerScanned
      cases scanned
      obtain ⟨radixConsumes, longer⟩ := digitsEnd_advances radixScanned
      have sign := optionalMinusEnd_consumes afterLetter (radixStop + 1)
      have integerConsumes := (digitsEnd_advances integerScanned).1
      have fraction := fractionEnd_consumes separated isExtendedDigit integer.2 integer.1
      have exponent := exponentEnd_consumes separated
        (fractionEnd separated isExtendedDigit integer.2 integer.1).2
        (fractionEnd separated isExtendedDigit integer.2 integer.1).1
      have letter : Consumes ('r' :: afterLetter) radixStop
          (exponentEnd separated (fractionEnd separated isExtendedDigit integer.2 integer.1).2
            (fractionEnd separated isExtendedDigit integer.2 integer.1).1).1
          (exponentEnd separated (fractionEnd separated isExtendedDigit integer.2 integer.1).2
            (fractionEnd separated isExtendedDigit integer.2 integer.1).1).2 :=
        (sign.trans (integerConsumes.trans (fraction.trans exponent))).step
      exact ⟨radixConsumes.trans letter, by have := letter.monotone; simp at longer; omega⟩
    · cases scanned
  · cases scanned

/-- A NewspeakNext number after a base prefix (`PrefixedNumber`): `0`,
the letter, and a separated run of the digits its letter takes. -/
def prefixedNumberEnd (rest : List Char) (position : Nat) : Option Scan :=
  match rest with
  | '0' :: letter :: after =>
    match baseDigits letter with
    | some isBaseDigit => digitsEnd true isBaseDigit after (position + 2)
    | none => none
  | _ => none

theorem prefixedNumberEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : prefixedNumberEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold prefixedNumberEnd at scanned
  split at scanned
  · rename_i letter after
    split at scanned
    · rename_i isBaseDigit prefixes
      have letterSize := (baseDigits_letter prefixes).2.2.2
      obtain ⟨consumes, _⟩ := digitsEnd_advances scanned
      have stepped : Consumes (letter :: after) (position + 1) scan.1 scan.2 :=
        Consumes.step (by rw [letterSize]; exact consumes)
      exact Advances.step stepped
    · cases scanned
  · cases scanned

/-- Whether a separator no digit takes follows a number from `position`
to `stop`, `after` the characters from `stop` on and `rest` those from
`position` on (`misplacedAfter`). -/
def misplacedRest (rest after : List Char) (position stop : Nat) : Bool :=
  ['_', '_'].isPrefixOf after || ['_', '.'].isPrefixOf after ||
    (stop == position + 1 && rest.head? == some '0' &&
      (['x', '_'].isPrefixOf after || ['o', '_'].isPrefixOf after ||
        ['b', '_'].isPrefixOf after))

/-! ## Strings -/

/-- A single-quoted string after its opening quote, to past its closing
one (`SingleQuotedRest`); none where it reaches the end unclosed. -/
def singleQuotedRestEnd : List Char → Nat → Option Scan
  | [], _ => none
  | '\'' :: '\'' :: afterDoubled, position => singleQuotedRestEnd afterDoubled (position + 2)
  | '\'' :: after, position => some (position + 1, after)
  | character :: after, position => singleQuotedRestEnd after (position + character.utf8Size)

theorem singleQuotedRestEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : singleQuotedRestEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position using singleQuotedRestEnd.induct with
  | case1 => simp [singleQuotedRestEnd] at scanned
  | case2 afterDoubled position inductionHypothesis =>
    simp only [singleQuotedRestEnd] at scanned
    obtain ⟨consumes, longer⟩ := inductionHypothesis scanned
    exact Advances.step ((consumes.step (character := '\'')))
  | case3 after position notDoubled =>
    rw [singleQuotedRestEnd.eq_3 _ _ notDoubled] at scanned
    cases scanned
    exact Advances.step (Consumes.refl _ _)
  | case4 character after position notDoubled notQuote inductionHypothesis =>
    rw [singleQuotedRestEnd.eq_4 _ _ _ notDoubled notQuote] at scanned
    exact Advances.step (inductionHypothesis scanned).1

/-- A double-quoted string after its opening quote, in its general form
(`DoubleQuotedRest`); none where it reaches the end unclosed. -/
def doubleQuotedRestEnd : List Char → Nat → Option Scan
  | [], _ => none
  | character :: after, position =>
    if character == '"' then some (position + 1, after)
    else doubleQuotedRestEnd after (position + character.utf8Size)

theorem doubleQuotedRestEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : doubleQuotedRestEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest generalizing position with
  | nil => simp [doubleQuotedRestEnd] at scanned
  | cons character after inductionHypothesis =>
    simp only [doubleQuotedRestEnd] at scanned
    split at scanned
    · rename_i quote
      cases scanned
      simp only [beq_iff_eq] at quote
      subst quote
      exact Advances.step (Consumes.refl _ _)
    · exact Advances.step (inductionHypothesis scanned).1

/-- A double-quoted string from its opening quote (`DoubleQuoted`): the
one-character form first, the general form where it does not stand. -/
def doubleQuotedEnd : List Char → Nat → Option Scan
  | '"' :: inner :: '"' :: after, position => some (position + 2 + inner.utf8Size, after)
  | '"' :: after, position => doubleQuotedRestEnd after (position + 1)
  | _, _ => none

theorem doubleQuotedEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : doubleQuotedEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold doubleQuotedEnd at scanned
  split at scanned
  · rename_i inner after
    cases scanned
    have consumes : Consumes ('"' :: inner :: '"' :: after) position
        (position + 2 + inner.utf8Size) after :=
      ⟨['"', inner, '"'], by simp, by
        have quote : '"'.utf8Size = 1 := rfl
        simp [bytesOf, quote]
        omega⟩
    exact ⟨consumes, by omega⟩
  · exact Advances.step (doubleQuotedRestEnd_advances scanned).1
  · cases scanned

/-! ## A production, read -/

/-- What `expression` reads of `rest`, the characters from `position`
on, as `Matches` states it, in at most `fuel` steps: `some (some scan)`
where it succeeds and stops where `scan` says, `some none` where it
fails, and `none` where the steps run out first. Each step reads one
constructor, so the recursion is on the steps alone; a capture reads
its body with its references read as the characters it captured
(`CharacterExpression.substitute`), and a reference left unread fails,
as `Matches` states. NewspeakNext's
escapes are read by it (`escapeEnd`), whose production repeats nothing
and so never runs out (`escapeFuel`). -/
def evaluateExpression : Nat → CharacterExpression → List Char → Nat → Option (Option Scan)
  | 0, _, _, _ => none
  | fuel + 1, expression, rest, position =>
    match expression with
    | .literal spelling =>
      if spelling.isPrefixOf rest then
        some (some (position + byteLength spelling, rest.drop spelling.length))
      else some none
    | .range low high =>
      match rest with
      | character :: after =>
        if inRange low high character then some (some (position + character.utf8Size, after))
        else some none
      | [] => some none
    | .any =>
      match rest with
      | character :: after => some (some (position + character.utf8Size, after))
      | [] => some none
    | .characterClass _ holds =>
      match rest with
      | character :: after =>
        if holds character then some (some (position + character.utf8Size, after))
        else some none
      | [] => some none
    | .rule name => evaluateExpression fuel (production name) rest position
    | .sequence [] => some (some (position, rest))
    | .sequence (item :: items) =>
      match evaluateExpression fuel item rest position with
      | some (some scan) => evaluateExpression fuel (.sequence items) scan.2 scan.1
      | some none => some none
      | none => none
    | .choice [] => some none
    | .choice (alternative :: alternatives) =>
      match evaluateExpression fuel alternative rest position with
      | some (some scan) => some (some scan)
      | some none => evaluateExpression fuel (.choice alternatives) rest position
      | none => none
    | .star inner =>
      match evaluateExpression fuel inner rest position with
      | some (some scan) => evaluateExpression fuel (.star inner) scan.2 scan.1
      | some none => some (some (position, rest))
      | none => none
    | .plus inner =>
      match evaluateExpression fuel inner rest position with
      | some (some scan) => evaluateExpression fuel (.star inner) scan.2 scan.1
      | some none => some none
      | none => none
    | .optional inner =>
      match evaluateExpression fuel inner rest position with
      | some (some scan) => some (some scan)
      | some none => some (some (position, rest))
      | none => none
    | .notFollowedBy inner =>
      match evaluateExpression fuel inner rest position with
      | some (some _) => some none
      | some none => some (some (position, rest))
      | none => none
    | .followedBy inner =>
      match evaluateExpression fuel inner rest position with
      | some (some _) => some (some (position, rest))
      | some none => some none
      | none => none
    | .capture name captured body =>
      match evaluateExpression fuel captured rest position with
      | some (some scan) =>
        evaluateExpression fuel (body.substitute name (takeBytes rest (scan.1 - position)))
          scan.2 scan.1
      | some none => some none
      | none => none
    | .reference _ => some none

/-- Whether `fuel` steps read `expression` to its outcome on every text:
it repeats nothing, captures nothing, and its productions unfold within
the steps. -/
def hasFuelFor : Nat → CharacterExpression → Bool
  | 0, _ => false
  | fuel + 1, expression =>
    match expression with
    | .literal _ | .range _ _ | .any | .characterClass _ _ => true
    | .rule name => hasFuelFor fuel (production name)
    | .sequence [] | .choice [] => true
    | .sequence (item :: items) => hasFuelFor fuel item && hasFuelFor fuel (.sequence items)
    | .choice (alternative :: alternatives) =>
      hasFuelFor fuel alternative && hasFuelFor fuel (.choice alternatives)
    | .star _ | .plus _ => false
    | .optional inner | .notFollowedBy inner | .followedBy inner => hasFuelFor fuel inner
    | .capture _ _ _ => false
    | .reference _ => true

theorem bytesOf_eq_byteLength (spelling : List Char) : bytesOf spelling = byteLength spelling := by
  induction spelling with
  | nil => rfl
  | cons character others inductionHypothesis =>
    simp [bytesOf, byteLength, inductionHypothesis] at *

theorem evaluateExpression_consumes : ∀ (fuel : Nat) (expression : CharacterExpression)
    (rest : List Char) (position : Nat) (scan : Scan),
    evaluateExpression fuel expression rest position = some (some scan) →
      Consumes rest position scan.1 scan.2
  | 0, _, _, _, _, evaluated => by simp [evaluateExpression] at evaluated
  | fuel + 1, expression, rest, position, scan, evaluated => by
    have inner := evaluateExpression_consumes fuel
    cases expression with
    | literal spelling =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i prefixed
        cases evaluated
        have whole := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp prefixed)
        exact ⟨spelling, whole.symm, by rw [bytesOf_eq_byteLength]⟩
      · cases evaluated
    | range low high =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · split at evaluated
        · cases evaluated
          exact (Consumes.refl _ _).step
        · cases evaluated
      · cases evaluated
    | any =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · cases evaluated
        exact (Consumes.refl _ _).step
      · cases evaluated
    | characterClass name holds =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · split at evaluated
        · cases evaluated
          exact (Consumes.refl _ _).step
        · cases evaluated
      · cases evaluated
    | rule name => exact inner _ _ _ _ evaluated
    | sequence items =>
      cases items with
      | nil =>
        simp only [evaluateExpression] at evaluated
        cases evaluated
        exact Consumes.refl _ _
      | cons item items =>
        simp only [evaluateExpression] at evaluated
        split at evaluated
        · rename_i middle first
          exact (inner _ _ _ _ first).trans (inner _ _ _ _ evaluated)
        · cases evaluated
        · cases evaluated
    | choice alternatives =>
      cases alternatives with
      | nil => simp [evaluateExpression] at evaluated
      | cons alternative alternatives =>
        simp only [evaluateExpression] at evaluated
        split at evaluated
        · rename_i taken first
          cases evaluated
          exact inner _ _ _ _ first
        · exact inner _ _ _ _ evaluated
        · cases evaluated
    | star expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i middle first
        exact (inner _ _ _ _ first).trans (inner _ _ _ _ evaluated)
      · cases evaluated
        exact Consumes.refl _ _
      · cases evaluated
    | plus expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i middle first
        exact (inner _ _ _ _ first).trans (inner _ _ _ _ evaluated)
      · cases evaluated
      · cases evaluated
    | optional expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i taken first
        cases evaluated
        exact inner _ _ _ _ first
      · cases evaluated
        exact Consumes.refl _ _
      · cases evaluated
    | notFollowedBy expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · cases evaluated
      · cases evaluated
        exact Consumes.refl _ _
      · cases evaluated
    | followedBy expression =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · cases evaluated
        exact Consumes.refl _ _
      · cases evaluated
      · cases evaluated
    | capture name captured body =>
      simp only [evaluateExpression] at evaluated
      split at evaluated
      · rename_i middle first
        exact (inner _ _ _ _ first).trans (inner _ _ _ _ evaluated)
      · cases evaluated
      · cases evaluated
    | reference name => simp [evaluateExpression] at evaluated

/-! ## NewspeakNext's strings -/

/-- The steps that read an escape after its `\` to its outcome
(`hasFuelFor_escapeBody`). -/
def escapeFuel : Nat := 24

/-- An escape from its `\` (`r[lex.next.string.escape]`), its production
read after the `\`; none where no escape stands. -/
def escapeEnd : List Char → Nat → Option Scan
  | '\\' :: after, position =>
    match evaluateExpression escapeFuel escapeBody after (position + 1) with
    | some (some scan) => some scan
    | _ => none
  | _, _ => none

theorem escapeEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : escapeEnd rest position = some scan) : Advances rest position scan.1 scan.2 := by
  unfold escapeEnd at scanned
  split at scanned
  · rename_i after
    split at scanned
    · rename_i read evaluated
      cases scanned
      exact Advances.step (evaluateExpression_consumes _ _ _ _ _ evaluated)
    · cases scanned
  · cases scanned

-- The hypothesis `escaped` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A NewspeakNext string after its opening `quote`, opened at
`opening`: past its closing quote (`NextStringRest`), or the refusal of
the first problem met (`NextStringFails`). -/
def nextStringRestEnd (quote : Char) (opening : Nat) (rest : List Char) (position : Nat) :
    Except Refusal Scan :=
  match rest with
  | [] => .error ⟨.nextString, opening⟩
  | character :: after =>
    if character == quote then .ok (position + character.utf8Size, after)
    else if isLineBreak character then .error ⟨.nextStringOneLine, position⟩
    else if character == '\\' then
      match escaped : escapeEnd (character :: after) position with
      | some scan => nextStringRestEnd quote opening scan.2 scan.1
      | none => .error ⟨.nextStringEscapeInvalid, position⟩
    else nextStringRestEnd quote opening after (position + character.utf8Size)
termination_by bytesOf rest
decreasing_by
  · exact (escapeEnd_advances escaped).fewer_bytes
  · simp only [bytesOf]
    have := Char.utf8Size_pos character
    omega

/-- The scan of a string that closes, none of one refused. -/
def closedScan : Except Refusal Scan → Option Scan
  | .ok scan => some scan
  | .error _ => none

/-- The refusal of a string refused; `otherwise` of one that closes. -/
def refusalOf (otherwise : Refusal) : Except Refusal Scan → Refusal
  | .ok _ => otherwise
  | .error refused => refused

theorem nextStringRestEnd_advances {quote : Char} {opening : Nat} {rest : List Char}
    {position : Nat} {scan : Scan} (scanned : nextStringRestEnd quote opening rest position = .ok scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position using nextStringRestEnd.induct quote with
  | case1 position => simp [nextStringRestEnd] at scanned
  | case2 position character after closes =>
    rw [nextStringRestEnd] at scanned
    simp only [closes, ↓reduceIte, Except.ok.injEq] at scanned
    subst scanned
    simp only [beq_iff_eq] at closes
    exact Advances.step (Consumes.refl _ _)
  | case3 position character after notQuote breaks =>
    rw [nextStringRestEnd] at scanned
    simp [notQuote, breaks] at scanned
  | case4 position character after notQuote notBreak backslash found escaped
      inductionHypothesis =>
    rw [nextStringRestEnd] at scanned
    simp only [notQuote, notBreak, backslash, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨consumes, longer⟩ := escapeEnd_advances escaped
      obtain ⟨more, _⟩ := inductionHypothesis scanned
      exact ⟨consumes.trans more, by have := more.monotone; omega⟩
    · rename_i none
      rw [escaped] at none
      cases none
  | case5 position character after notQuote notBreak backslash escaped =>
    rw [nextStringRestEnd] at scanned
    simp only [notQuote, notBreak, backslash, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i found same
      rw [escaped] at same
      cases same
    · cases scanned
  | case6 position character after notQuote notBreak notBackslash inductionHypothesis =>
    rw [nextStringRestEnd] at scanned
    simp only [notQuote, notBreak, notBackslash, ↓reduceIte, Bool.false_eq_true] at scanned
    exact Advances.step (inductionHypothesis scanned).1

/-! ## NewspeakNext's multi-line strings -/

/-- A line break from `position` (`LineEnding`): a carriage return and a
line feed together, either alone; none where no line break stands. -/
def lineEndingEnd (rest : List Char) (position : Nat) : Option Scan :=
  if ['\r', '\n'].isPrefixOf rest then some (position + 2, rest.drop 2)
  else
    match rest with
    | character :: after => if isLineBreak character then some (position + 1, after) else none
    | [] => none

theorem lineEndingEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : lineEndingEnd rest position = some scan) : Advances rest position scan.1 scan.2 := by
  unfold lineEndingEnd at scanned
  split at scanned
  · rename_i stands
    cases scanned
    have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp stands)
    exact ⟨⟨['\r', '\n'], split.symm, by simp [bytesOf]; rfl⟩, by omega⟩
  · split at scanned
    · split at scanned
      · cases scanned
        rename_i breaks
        have one : ∀ character, isLineBreak character = true → character.utf8Size = 1 := by
          intro character breaks
          simp only [isLineBreak, Bool.or_eq_true, beq_iff_eq] at breaks
          rcases breaks with rfl | rfl <;> rfl
        exact ⟨⟨[_], rfl, by simp [bytesOf, one _ breaks]⟩, by omega⟩
      · cases scanned
    · cases scanned

/-- The spaces and tabs, then the line break, after a continuation's
`\`, from `position`: past the line break (`Continuation`), none where
something else stands. Every space and tab is one byte. -/
def continuationEnd (rest : List Char) (position : Nat) : Option Scan :=
  lineEndingEnd (rest.dropWhile isIndentation) (position + (rest.takeWhile isIndentation).length)

theorem takeWhile_indentation_bytes : ∀ (rest : List Char),
    bytesOf (rest.takeWhile isIndentation) = (rest.takeWhile isIndentation).length
  | [] => rfl
  | character :: after => by
    simp only [List.takeWhile_cons]
    cases indented : isIndentation character
    · rfl
    · have single : character.utf8Size = 1 := by
        simp only [isIndentation, Bool.or_eq_true, beq_iff_eq] at indented
        rcases indented with rfl | rfl <;> rfl
      simp [bytesOf, single, takeWhile_indentation_bytes after]
      omega

theorem continuationEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : continuationEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold continuationEnd at scanned
  obtain ⟨⟨consumed, split, stops⟩, longer⟩ := lineEndingEnd_advances scanned
  refine ⟨⟨rest.takeWhile isIndentation ++ consumed, ?_, ?_⟩, by omega⟩
  · rw [List.append_assoc, ← split, List.takeWhile_append_dropWhile]
  · have counted := takeWhile_indentation_bytes rest
    rw [stops, bytesOf_append, counted]
    omega

-- The hypothesis `escaped` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A line of a multi-line string opened at `opening`, from `position`
to past its line break (`LineRest`), or the refusal of the first problem
met in it (`LineRestFails`). -/
def lineRestEnd (opening : Nat) (rest : List Char) (position : Nat) : Except Refusal Scan :=
  match rest with
  | [] => .error ⟨.nextStringMultiLine, opening⟩
  | character :: after =>
    match lineEndingEnd (character :: after) position with
    | some scan => .ok scan
    | none =>
      if tripleQuote.isPrefixOf (character :: after) then .error ⟨.nextStringMultiLine, position⟩
      else if character == '\\' then
        match continuationEnd after (position + 1) with
        | some scan =>
          if tripleQuote.isPrefixOf (scan.2.dropWhile isIndentation) then
            .error ⟨.nextStringContinuation, position⟩
          else .ok scan
        | none =>
          match escaped : escapeEnd (character :: after) position with
          | some scan => lineRestEnd opening scan.2 scan.1
          | none => .error ⟨.nextStringEscapeInvalid, position⟩
      else lineRestEnd opening after (position + character.utf8Size)
termination_by bytesOf rest
decreasing_by
  · exact (escapeEnd_advances escaped).fewer_bytes
  · simp only [bytesOf]
    have := Char.utf8Size_pos character
    omega

theorem lineRestEnd_advances {opening : Nat} {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : lineRestEnd opening rest position = .ok scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position using lineRestEnd.induct with
  | case1 position => simp [lineRestEnd] at scanned
  | case2 position character after found ending =>
    rw [lineRestEnd, ending] at scanned
    cases scanned
    exact lineEndingEnd_advances ending
  | case3 position character after noEnding closing =>
    rw [lineRestEnd, noEnding] at scanned
    simp [closing] at scanned
  | case4 position character after noEnding notClosing backslash found ending closes =>
    rw [lineRestEnd, noEnding] at scanned
    simp [notClosing, backslash, ending, closes] at scanned
  | case5 position character after noEnding notClosing backslash found ending notCloses =>
    rw [lineRestEnd, noEnding] at scanned
    simp only [notClosing, backslash, ending, notCloses, ↓reduceIte, Bool.false_eq_true,
      Except.ok.injEq] at scanned
    subst scanned
    simp only [beq_iff_eq] at backslash
    subst backslash
    exact Advances.step (continuationEnd_advances ending).1
  | case6 position character after noEnding notClosing backslash noContinuation found escaped
      inductionHypothesis =>
    rw [lineRestEnd, noEnding] at scanned
    simp only [notClosing, backslash, noContinuation, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨consumes, longer⟩ := escapeEnd_advances escaped
      obtain ⟨more, _⟩ := inductionHypothesis scanned
      exact ⟨consumes.trans more, by have := more.monotone; omega⟩
    · rename_i none
      rw [escaped] at none
      cases none
  | case7 position character after noEnding notClosing backslash noContinuation escaped =>
    rw [lineRestEnd, noEnding] at scanned
    simp only [notClosing, backslash, noContinuation, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i found same
      rw [escaped] at same
      cases same
    · cases scanned
  | case8 position character after noEnding notClosing notBackslash inductionHypothesis =>
    rw [lineRestEnd, noEnding] at scanned
    simp only [notClosing, notBackslash, ↓reduceIte, Bool.false_eq_true] at scanned
    exact Advances.step (inductionHypothesis scanned).1

/-- A multi-line string's lines read up to its closing line: each line's
start with its characters from there on, in order, the closing line's
indentation, start and stop, and the characters after it. -/
structure MultiLineScan where
  lines : List (Nat × List Char)
  indentation : List Char
  closingStart : Nat
  stop : Nat
  after : List Char

-- The hypothesis `scanned` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A multi-line string's lines opened at `opening`, from the start of
one at `position` to past the closing `"""` (`MultiLineLines`), `read`
holding the lines before in reverse, or the refusal of the first problem
met in a line (`MultiLineFails`). The call is in tail position, so a
string of many lines needs no stack. -/
def multiLineLinesEnd (opening : Nat) (read : List (Nat × List Char)) (rest : List Char)
    (position : Nat) : Except Refusal MultiLineScan :=
  if tripleQuote.isPrefixOf (rest.dropWhile isIndentation) then
    .ok ⟨read.reverse, rest.takeWhile isIndentation, position,
      position + byteLength (rest.takeWhile isIndentation ++ tripleQuote),
      (rest.dropWhile isIndentation).drop 3⟩
  else
    match scanned : lineRestEnd opening rest position with
    | .ok scan => multiLineLinesEnd opening ((position, rest) :: read) scan.2 scan.1
    | .error refused => .error refused
termination_by bytesOf rest
decreasing_by exact (lineRestEnd_advances scanned).fewer_bytes

/-- The first of `lines` that `indentation` does not begin and that is
not blank (`lineIndented`). -/
def firstUnindented (indentation : List Char) : List (Nat × List Char) → Option Nat
  | [] => none
  | (line, rest) :: others =>
    if blankRest rest || indentation.isPrefixOf rest then firstUnindented indentation others
    else some line

/-- A NewspeakNext multi-line string opened at `opening`, `after` the
characters past its `"""`: past its closing `"""` (`MultiLineString`),
or its refusal (`MultiLineRefused`). -/
def multiLineStringEnd (opening : Nat) (after : List Char) : Except Refusal Scan :=
  match lineEndingEnd after (opening + 3) with
  | none => .error ⟨.nextStringMultiLine, opening⟩
  | some first =>
    match multiLineLinesEnd opening [] first.2 first.1 with
    | .error refused => .error refused
    | .ok scan =>
      match firstUnindented scan.indentation scan.lines with
      | some line => .error ⟨.nextStringIndentation, line⟩
      | none => .ok (scan.stop, scan.after)

theorem takeWhile_dropWhile_closing {rest : List Char}
    (closes : tripleQuote.isPrefixOf (rest.dropWhile isIndentation) = true) :
    rest = (rest.takeWhile isIndentation ++ tripleQuote) ++ (rest.dropWhile isIndentation).drop 3 := by
  have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp closes)
  conv => lhs; rw [← List.takeWhile_append_dropWhile (p := isIndentation) (l := rest)]
  rw [List.append_assoc]
  congr 1
  exact split.symm

theorem multiLineLinesEnd_consumes {opening : Nat} {read : List (Nat × List Char)}
    {rest : List Char} {position : Nat} {scan : MultiLineScan}
    (scanned : multiLineLinesEnd opening read rest position = .ok scan) :
    Consumes rest position scan.stop scan.after := by
  induction read, rest, position using multiLineLinesEnd.induct opening with
  | case1 read rest position closes =>
    rw [multiLineLinesEnd] at scanned
    simp only [closes, ↓reduceIte, Except.ok.injEq] at scanned
    subst scanned
    exact ⟨_, takeWhile_dropWhile_closing closes, by simp [bytesOf_eq_byteLength]⟩
  | case2 read rest position notClosing scan found inductionHypothesis =>
    rw [multiLineLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte] at scanned
    split at scanned
    · rename_i other same
      rw [found] at same
      cases same
      exact (lineRestEnd_advances found).1.trans (inductionHypothesis scanned)
    · rename_i other same
      rw [found] at same
      cases same
  | case3 read rest position notClosing refused found =>
    rw [multiLineLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte] at scanned
    split at scanned
    · rename_i other same
      rw [found] at same
      cases same
    · cases scanned

theorem multiLineStringEnd_advances {opening : Nat} {after : List Char} {scan : Scan}
    (scanned : multiLineStringEnd opening after = .ok scan) :
    Advances ('"' :: '"' :: '"' :: after) opening scan.1 scan.2 := by
  unfold multiLineStringEnd at scanned
  split at scanned
  · cases scanned
  · rename_i first ending
    split at scanned
    · cases scanned
    · rename_i lines linesScanned
      split at scanned
      · cases scanned
      · cases scanned
        have consumes := (lineEndingEnd_advances ending).1.trans
          (multiLineLinesEnd_consumes linesScanned)
        have shift : opening + '"'.utf8Size + '"'.utf8Size + '"'.utf8Size = opening + 3 := rfl
        exact Advances.step (Consumes.step (Consumes.step (shift ▸ consumes)))

theorem multiLineStringEnd_advances_of {opening : Nat} {after : List Char} {scan : Scan}
    (triple : tripleQuote.isPrefixOf ('"' :: after) = true)
    (scanned : multiLineStringEnd opening (after.drop 2) = .ok scan) :
    Advances ('"' :: after) opening scan.1 scan.2 := by
  rcases after with _ | ⟨second, _ | ⟨third, more⟩⟩
  all_goals simp only [tripleQuote, List.isPrefixOf, beq_self_eq_true, Bool.true_and,
    Bool.false_eq_true, Bool.and_eq_true, beq_iff_eq, and_false] at triple
  obtain ⟨rfl, rfl, -⟩ := triple
  simp only [List.drop_succ_cons, List.drop_zero] at scanned
  exact multiLineStringEnd_advances scanned

/-! ## NewspeakNext's raw strings -/

/-- Whether a raw string's prefix begins `rest` in `dialect`
(`rawPrefixStands`). The characters are asked first, so that where they
begin no raw string the answer needs no dialect. -/
def rawPrefixHere (dialect : Dialect) (rest : List Char) : Bool :=
  rawPrefixOf rest && dialect == .newspeakNext

/-- A spelling's characters are consumed in as many bytes as
`byteLength` counts. -/
theorem consumes_prefix {spelling rest : List Char} {position : Nat}
    (prefixed : spelling.isPrefixOf rest = true) :
    Consumes rest position (position + byteLength spelling) (rest.drop spelling.length) := by
  have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp prefixed)
  exact ⟨spelling, by
    conv => lhs; rw [← split], by rw [bytesOf_eq_byteLength]⟩

/-- A one-line raw string's characters after its opening delimiter,
opened at `opening`, from `position` to past its closing delimiter
`closing` (`RawRest`), or the refusal of the first problem met
(`RawFails`). The call is in tail position. -/
def rawRestEnd (closing : List Char) (opening : Nat) : List Char → Nat → Except Refusal Scan
  | [], _ => .error ⟨.nextStringRaw, opening⟩
  | character :: after, position =>
    if closing.isPrefixOf (character :: after) then
      .ok (position + byteLength closing, (character :: after).drop closing.length)
    else if isLineBreak character then .error ⟨.nextStringOneLine, position⟩
    else rawRestEnd closing opening after (position + character.utf8Size)

theorem rawRestEnd_advances {quote : Char} {more : List Char} {opening : Nat} :
    ∀ {rest : List Char} {position : Nat} {scan : Scan},
      rawRestEnd (quote :: more) opening rest position = .ok scan →
      Advances rest position scan.1 scan.2
  | [], _, _, scanned => by simp [rawRestEnd] at scanned
  | character :: after, position, scan, scanned => by
    unfold rawRestEnd at scanned
    split at scanned
    · rename_i prefixed
      cases scanned
      refine ⟨consumes_prefix prefixed, ?_⟩
      have := Char.utf8Size_pos quote
      simp only [byteLength, List.map_cons, List.sum_cons]
      omega
    · split at scanned
      · cases scanned
      · exact Advances.step (rawRestEnd_advances scanned).1

-- The hypothesis `ending` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A line of a multi-line raw string opened at `opening`, from
`position` to past its line break (`RawLineRest`), or the refusal of
the first problem met in it (`RawLineRestFails`). -/
def rawLineRestEnd (closing : List Char) (opening : Nat) : List Char → Nat → Except Refusal Scan
  | [], _ => .error ⟨.nextStringRawMultiLine, opening⟩
  | character :: after, position =>
    match lineEndingEnd (character :: after) position with
    | some scan => .ok scan
    | none =>
      if closing.isPrefixOf (character :: after) then .error ⟨.nextStringRawMultiLine, position⟩
      else rawLineRestEnd closing opening after (position + character.utf8Size)

theorem rawLineRestEnd_advances {closing : List Char} {opening : Nat} :
    ∀ {rest : List Char} {position : Nat} {scan : Scan},
      rawLineRestEnd closing opening rest position = .ok scan →
      Advances rest position scan.1 scan.2
  | [], _, _, scanned => by simp [rawLineRestEnd] at scanned
  | character :: after, position, scan, scanned => by
    unfold rawLineRestEnd at scanned
    split at scanned
    · rename_i found ending
      cases scanned
      exact lineEndingEnd_advances ending
    · split at scanned
      · cases scanned
      · exact Advances.step (rawLineRestEnd_advances scanned).1

-- The hypothesis `scanned` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A multi-line raw string's lines opened at `opening`, from the start
of one at `position` to past its closing delimiter `closing`
(`RawLines`), `read` holding the lines before in reverse, or the refusal
of the first problem met in a line (`RawLinesFail`). The call is in tail
position, so a string of many lines needs no stack. -/
def rawLinesEnd (closing : List Char) (opening : Nat) (read : List (Nat × List Char))
    (rest : List Char) (position : Nat) : Except Refusal MultiLineScan :=
  if closing.isPrefixOf (rest.dropWhile isIndentation) then
    .ok ⟨read.reverse, rest.takeWhile isIndentation, position,
      position + byteLength (rest.takeWhile isIndentation ++ closing),
      (rest.dropWhile isIndentation).drop closing.length⟩
  else
    match scanned : rawLineRestEnd closing opening rest position with
    | .ok scan => rawLinesEnd closing opening ((position, rest) :: read) scan.2 scan.1
    | .error refused => .error refused
termination_by bytesOf rest
decreasing_by exact (rawLineRestEnd_advances scanned).fewer_bytes

theorem takeWhile_dropWhile_before {closing rest : List Char}
    (closes : closing.isPrefixOf (rest.dropWhile isIndentation) = true) :
    rest = (rest.takeWhile isIndentation ++ closing) ++
      (rest.dropWhile isIndentation).drop closing.length := by
  have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp closes)
  conv => lhs; rw [← List.takeWhile_append_dropWhile (p := isIndentation) (l := rest)]
  rw [List.append_assoc]
  congr 1
  conv => lhs; rw [← split]

theorem rawLinesEnd_consumes {closing : List Char} {opening : Nat}
    {read : List (Nat × List Char)} {rest : List Char} {position : Nat} {scan : MultiLineScan}
    (scanned : rawLinesEnd closing opening read rest position = .ok scan) :
    Consumes rest position scan.stop scan.after := by
  induction read, rest, position using rawLinesEnd.induct closing opening with
  | case1 read rest position closes =>
    rw [rawLinesEnd] at scanned
    simp only [closes, ↓reduceIte, Except.ok.injEq] at scanned
    subst scanned
    exact ⟨_, takeWhile_dropWhile_before closes, by simp [bytesOf_eq_byteLength]⟩
  | case2 read rest position notClosing scan found inductionHypothesis =>
    rw [rawLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte] at scanned
    split at scanned
    · rename_i other same
      rw [found] at same
      cases same
      exact (rawLineRestEnd_advances found).1.trans (inductionHypothesis scanned)
    · rename_i other same
      rw [found] at same
      cases same
  | case3 read rest position notClosing refused found =>
    rw [rawLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte] at scanned
    split at scanned
    · rename_i other same
      rw [found] at same
      cases same
    · cases scanned

/-- A multi-line raw string opened at its `r`, `opening`, with `count`
`#`s, `afterTriple` the characters past its `"""`: past its closing
delimiter (`RawMultiLineString`), or its refusal (`RawRefused`). -/
def rawMultiLineStringEnd (opening count : Nat) (afterTriple : List Char) :
    Except Refusal Scan :=
  match lineEndingEnd afterTriple (opening + 4 + count) with
  | none => .error ⟨.nextStringRawMultiLine, opening⟩
  | some first =>
    match rawLinesEnd (rawClosing count) opening [] first.2 first.1 with
    | .error refused => .error refused
    | .ok scan =>
      match firstUnindented scan.indentation scan.lines with
      | some line => .error ⟨.nextStringIndentation, line⟩
      | none => .ok (scan.stop, scan.after)

theorem rawMultiLineStringEnd_consumes {opening count : Nat} {afterTriple : List Char}
    {scan : Scan} (scanned : rawMultiLineStringEnd opening count afterTriple = .ok scan) :
    Consumes afterTriple (opening + 4 + count) scan.1 scan.2 := by
  unfold rawMultiLineStringEnd at scanned
  split at scanned
  · cases scanned
  · rename_i first ending
    split at scanned
    · cases scanned
    · rename_i lines linesScanned
      split at scanned
      · cases scanned
      · cases scanned
        exact (lineEndingEnd_advances ending).1.trans (rawLinesEnd_consumes linesScanned)

/-- A raw string opened at its `r`, `opening`, `after` the characters
past the `r`: past its closing delimiter (`RawString`,
`RawMultiLineString`), or its refusal (`RawRefused`). Where no raw
string's prefix stands, which the lexer never asks, it answers the
refusal of an unterminated raw string. -/
def rawStringEnd (opening : Nat) (after : List Char) : Except Refusal Scan :=
  match after with
  | '\'' :: more => rawRestEnd ['\''] opening more (opening + 2)
  | _ =>
    let count := (after.takeWhile (· == '#')).length
    let afterHashes := after.dropWhile (· == '#')
    if tripleQuote.isPrefixOf afterHashes then
      rawMultiLineStringEnd opening count (afterHashes.drop 3)
    else
      match afterHashes with
      | '"' :: more => rawRestEnd ('"' :: hashSigns count) opening more (opening + 2 + count)
      | _ => .error ⟨.nextStringRaw, opening⟩

theorem takeWhile_hash_bytes : ∀ (rest : List Char),
    bytesOf (rest.takeWhile (· == '#')) = (rest.takeWhile (· == '#')).length
  | [] => rfl
  | character :: after => by
    simp only [List.takeWhile_cons]
    by_cases hash : character = '#'
    · subst hash
      simp [bytesOf, takeWhile_hash_bytes after]
      have : '#'.utf8Size = 1 := rfl
      omega
    · simp [hash]
      rfl

/-- A raw string's `#`s are consumed, one byte each. -/
theorem consumes_hashes (after : List Char) (position : Nat) :
    Consumes after position (position + (after.takeWhile (· == '#')).length)
      (after.dropWhile (· == '#')) :=
  ⟨after.takeWhile (· == '#'), (List.takeWhile_append_dropWhile).symm,
    by rw [takeWhile_hash_bytes]⟩

theorem rawStringEnd_advances {opening : Nat} {after : List Char} {scan : Scan}
    (scanned : rawStringEnd opening after = .ok scan) :
    Advances ('r' :: after) opening scan.1 scan.2 := by
  unfold rawStringEnd at scanned
  split at scanned
  · rename_i more
    have rest := (rawRestEnd_advances scanned).1
    have shift : opening + 'r'.utf8Size + '\''.utf8Size = opening + 2 := rfl
    exact Advances.step (Consumes.step (shift ▸ rest))
  · have hashes := consumes_hashes after (opening + 1)
    have stepped {stop : Nat} {left : List Char}
        (consumes : Consumes after (opening + 1) stop left) :
        Advances ('r' :: after) opening stop left := Advances.step consumes
    simp only at scanned
    split at scanned
    · rename_i triple
      apply stepped
      refine hashes.trans ?_
      have rest := rawMultiLineStringEnd_consumes scanned
      generalize after.dropWhile (· == '#') = afterHashes at triple rest ⊢
      generalize (after.takeWhile (· == '#')).length = count at rest ⊢
      rcases afterHashes with _ | ⟨first, _ | ⟨second, _ | ⟨third, more⟩⟩⟩
      all_goals simp only [tripleQuote, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq,
        Bool.false_eq_true, and_false] at triple
      obtain ⟨rfl, rfl, rfl, -⟩ := triple
      simp only [List.drop_succ_cons, List.drop_zero] at rest
      have shift : opening + 1 + count + '"'.utf8Size + '"'.utf8Size + '"'.utf8Size =
          opening + 4 + count := by
        have : '"'.utf8Size = 1 := rfl
        omega
      exact Consumes.step (Consumes.step (Consumes.step (shift ▸ rest)))
    · split at scanned
      · rename_i more equation
        apply stepped
        refine hashes.trans ?_
        rw [equation]
        refine Consumes.step ?_
        have rest := (rawRestEnd_advances scanned).1
        have shift : opening + 1 + (after.takeWhile (· == '#')).length + '"'.utf8Size =
            opening + 2 + (after.takeWhile (· == '#')).length := by
          have : '"'.utf8Size = 1 := rfl
          omega
        rw [shift]
        exact rest
      · cases scanned

/-! ## NewspeakNext's interpolations -/

-- The hypothesis `escaped` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A NewspeakNext string's text between `quote`s from `position` to
past the `\(` of an interpolation (`NextStringHead`); none where its
quote, a line break, the end of the text or a `\` that begins neither an
escape nor an interpolation comes first. -/
def nextStringHeadEnd (quote : Char) (rest : List Char) (position : Nat) : Option Scan :=
  match rest with
  | [] => none
  | character :: after =>
    if character == '\\' then
      if after.head? == some '(' then some (position + 2, after.drop 1)
      else
        match escaped : escapeEnd (character :: after) position with
        | some scan => nextStringHeadEnd quote scan.2 scan.1
        | none => none
    else if character == quote || isLineBreak character then none
    else nextStringHeadEnd quote after (position + character.utf8Size)
termination_by bytesOf rest
decreasing_by
  · exact (escapeEnd_advances escaped).fewer_bytes
  · simp only [bytesOf]
    have := Char.utf8Size_pos character
    omega

theorem opening_advances {after : List Char} {position : Nat}
    (parenthesis : after.head? = some '(') :
    Advances ('\\' :: after) position (position + 2) (after.drop 1) := by
  rcases after with _ | ⟨second, more⟩
  · cases parenthesis
  · simp only [List.head?_cons, Option.some.injEq] at parenthesis
    subst parenthesis
    exact Advances.step (Consumes.step (Consumes.refl _ _))

theorem nextStringHeadEnd_advances {quote : Char} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : nextStringHeadEnd quote rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position using nextStringHeadEnd.induct quote with
  | case1 position => simp [nextStringHeadEnd] at scanned
  | case2 position character after backslash parenthesis =>
    rw [nextStringHeadEnd] at scanned
    simp only [backslash, parenthesis, ↓reduceIte, Option.some.injEq] at scanned
    subst scanned
    simp only [beq_iff_eq] at backslash parenthesis
    subst backslash
    exact opening_advances parenthesis
  | case3 position character after backslash notParenthesis found escaped inductionHypothesis =>
    rw [nextStringHeadEnd] at scanned
    simp only [backslash, notParenthesis, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨consumes, _⟩ := escapeEnd_advances escaped
      obtain ⟨more, _⟩ := inductionHypothesis scanned
      exact ⟨consumes.trans more, by have := more.monotone; have := (escapeEnd_advances escaped).2; omega⟩
    · cases scanned
  | case4 position character after backslash notParenthesis escaped =>
    rw [nextStringHeadEnd] at scanned
    simp only [backslash, notParenthesis, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
    · cases scanned
  | case5 position character after notBackslash ends =>
    rw [nextStringHeadEnd] at scanned
    simp [notBackslash, ends] at scanned
  | case6 position character after notBackslash notEnds inductionHypothesis =>
    rw [nextStringHeadEnd] at scanned
    simp only [notBackslash, notEnds, ↓reduceIte, Bool.false_eq_true] at scanned
    exact Advances.step (inductionHypothesis scanned).1

-- The hypothesis `escaped` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A multi-line string's line from `position` to past the `\(` of an
interpolation (`LineHeadRest`); none where its line break, a `"""`, the
end of the text or a `\` that begins neither an escape nor an
interpolation comes first. -/
def lineHeadRestEnd (rest : List Char) (position : Nat) : Option Scan :=
  match rest with
  | [] => none
  | character :: after =>
    if character == '\\' then
      if after.head? == some '(' then some (position + 2, after.drop 1)
      else
        match escaped : escapeEnd (character :: after) position with
        | some scan => lineHeadRestEnd scan.2 scan.1
        | none => none
    else if isLineBreak character || tripleQuote.isPrefixOf (character :: after) then none
    else lineHeadRestEnd after (position + character.utf8Size)
termination_by bytesOf rest
decreasing_by
  · exact (escapeEnd_advances escaped).fewer_bytes
  · simp only [bytesOf]
    have := Char.utf8Size_pos character
    omega

theorem lineHeadRestEnd_advances {rest : List Char} {position : Nat} {scan : Scan}
    (scanned : lineHeadRestEnd rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position using lineHeadRestEnd.induct with
  | case1 position => simp [lineHeadRestEnd] at scanned
  | case2 position character after backslash parenthesis =>
    rw [lineHeadRestEnd] at scanned
    simp only [backslash, parenthesis, ↓reduceIte, Option.some.injEq] at scanned
    subst scanned
    simp only [beq_iff_eq] at backslash parenthesis
    subst backslash
    exact opening_advances parenthesis
  | case3 position character after backslash notParenthesis found escaped inductionHypothesis =>
    rw [lineHeadRestEnd] at scanned
    simp only [backslash, notParenthesis, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
      obtain ⟨consumes, _⟩ := escapeEnd_advances escaped
      obtain ⟨more, _⟩ := inductionHypothesis scanned
      exact ⟨consumes.trans more, by have := more.monotone; have := (escapeEnd_advances escaped).2; omega⟩
    · cases scanned
  | case4 position character after backslash notParenthesis escaped =>
    rw [lineHeadRestEnd] at scanned
    simp only [backslash, notParenthesis, ↓reduceIte, Bool.false_eq_true] at scanned
    split at scanned
    · rename_i other same
      rw [escaped] at same
      cases same
    · cases scanned
  | case5 position character after notBackslash ends =>
    rw [lineHeadRestEnd] at scanned
    simp [notBackslash, ends] at scanned
  | case6 position character after notBackslash notEnds inductionHypothesis =>
    rw [lineHeadRestEnd] at scanned
    simp only [notBackslash, notEnds, ↓reduceIte, Bool.false_eq_true] at scanned
    exact Advances.step (inductionHypothesis scanned).1

-- The hypothesis `scanned` is read by `decreasing_by`, which the linter
-- for unused variables does not see.
set_option linter.unusedVariables false in
/-- A multi-line string's lines opened at `opening`, from the start of
one at `position` to past the `\(` of an interpolation
(`MultiLineHeadLines`), `read` holding the lines before in reverse: each
line's start with its characters from there on, and the scan past the
`\(`; none where its closing line or a refused line comes first. The
call is in tail position. -/
def multiLineHeadLinesEnd (opening : Nat) (read : List (Nat × List Char)) (rest : List Char)
    (position : Nat) : Option (List (Nat × List Char) × Scan) :=
  if tripleQuote.isPrefixOf (rest.dropWhile isIndentation) then none
  else
    match lineHeadRestEnd rest position with
    | some scan => some (((position, rest) :: read).reverse, scan)
    | none =>
      match scanned : lineRestEnd opening rest position with
      | .ok scan => multiLineHeadLinesEnd opening ((position, rest) :: read) scan.2 scan.1
      | .error _ => none
termination_by bytesOf rest
decreasing_by exact (lineRestEnd_advances scanned).fewer_bytes

theorem multiLineHeadLinesEnd_advances {opening : Nat} {read : List (Nat × List Char)}
    {rest : List Char} {position : Nat} {lines : List (Nat × List Char)} {scan : Scan}
    (scanned : multiLineHeadLinesEnd opening read rest position = some (lines, scan)) :
    Advances rest position scan.1 scan.2 := by
  induction read, rest, position using multiLineHeadLinesEnd.induct opening with
  | case1 read rest position closes =>
    rw [multiLineHeadLinesEnd] at scanned
    simp [closes] at scanned
  | case2 read rest position notClosing found head =>
    rw [multiLineHeadLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, head, Option.some.injEq,
      Prod.mk.injEq] at scanned
    obtain ⟨-, rfl⟩ := scanned
    exact lineHeadRestEnd_advances head
  | case3 read rest position notClosing noHead first line inductionHypothesis =>
    rw [multiLineHeadLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, noHead] at scanned
    split at scanned
    · rename_i other same
      rw [line] at same
      cases same
      obtain ⟨consumes, longer⟩ := lineRestEnd_advances line
      obtain ⟨more, _⟩ := inductionHypothesis scanned
      exact ⟨consumes.trans more, by have := more.monotone; omega⟩
    · rename_i other same
      rw [line] at same
      cases same
  | case4 read rest position notClosing noHead refused line =>
    rw [multiLineHeadLinesEnd] at scanned
    simp only [notClosing, Bool.false_eq_true, ↓reduceIte, noHead] at scanned
    split at scanned
    · rename_i other same
      rw [line] at same
      cases same
    · cases scanned

/-- An interpolation the lexer holds open: the interpolation, and, of a
multi-line string, each of its lines read so far with its characters
from its start on, the latest first, so that a line read is added in
one step and the lines are put in order once, at the string's closing
line, whose indentation they are judged against without walking the
text again. -/
abbrev OpenInterpolation := Interpolation × List (Nat × List Char)

/-- A NewspeakNext string's head at `position`, `rest` its characters
from there on (`InterpolationHead`): the interpolation it opens, and
the scan past its `\(`; none where no head stands. -/
def interpolationHeadEnd (rest : List Char) (position : Nat) : Option (OpenInterpolation × Scan) :=
  match rest with
  | '\'' :: after =>
    (nextStringHeadEnd '\'' after (position + 1)).map fun scan =>
      ((⟨.quoted '\'', position, 0, []⟩, []), scan)
  | '"' :: after =>
    if tripleQuote.isPrefixOf ('"' :: after) then
      match lineEndingEnd (after.drop 2) (position + 3) with
      | none => none
      | some first =>
        (multiLineHeadLinesEnd position [] first.2 first.1).map fun found =>
          ((⟨.multiLine, position, 0, found.1.reverse.map Prod.fst⟩, found.1.reverse), found.2)
    else
      (nextStringHeadEnd '"' after (position + 1)).map fun scan =>
        ((⟨.quoted '"', position, 0, []⟩, []), scan)
  | _ => none

theorem interpolationHeadEnd_advances {rest : List Char} {position : Nat}
    {opened : OpenInterpolation} {scan : Scan}
    (scanned : interpolationHeadEnd rest position = some (opened, scan)) :
    Advances rest position scan.1 scan.2 := by
  unfold interpolationHeadEnd at scanned
  split at scanned
  · rename_i after
    cases found : nextStringHeadEnd '\'' after (position + 1) with
    | none => simp [found] at scanned
    | some other =>
      simp only [found, Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
      obtain ⟨-, rfl⟩ := scanned
      exact Advances.step (nextStringHeadEnd_advances found).1
  · rename_i after
    split at scanned
    · rename_i triple
      split at scanned
      · cases scanned
      · rename_i first ending
        cases found : multiLineHeadLinesEnd position [] first.2 first.1 with
        | none => simp [found] at scanned
        | some other =>
          simp only [found, Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
          obtain ⟨-, rfl⟩ := scanned
          rcases after with _ | ⟨second, _ | ⟨third, more⟩⟩
          all_goals simp only [tripleQuote, List.isPrefixOf, beq_self_eq_true, Bool.true_and,
            Bool.false_eq_true, Bool.and_eq_true, beq_iff_eq, and_false] at triple
          obtain ⟨rfl, rfl, -⟩ := triple
          simp only [List.drop_succ_cons, List.drop_zero] at ending
          have consumes := (lineEndingEnd_advances ending).1.trans
            (multiLineHeadLinesEnd_advances found).1
          have shift : position + '"'.utf8Size + '"'.utf8Size + '"'.utf8Size = position + 3 := rfl
          exact Advances.step (Consumes.step (Consumes.step (shift ▸ consumes)))
    · cases found : nextStringHeadEnd '"' after (position + 1) with
      | none => simp [found] at scanned
      | some other =>
        simp only [found, Option.map_some, Option.some.injEq, Prod.mk.injEq] at scanned
        obtain ⟨-, rfl⟩ := scanned
        exact Advances.step (nextStringHeadEnd_advances found).1
  · cases scanned

/-- A string's text after the `)` that closes the interpolation `frame`,
from `position`, `rest` its characters from there on, `entries` the
lines of a multi-line string read so far (`SegmentRead`,
`SegmentRefused`): the interpolation it leaves open, if another follows,
and the scan past its `\(` or its closing quote, or its refusal. -/
def segmentEnd (frame : Interpolation) (entries : List (Nat × List Char)) (rest : List Char)
    (position : Nat) : Except Refusal (Option OpenInterpolation × Scan) :=
  match frame.form with
  | .quoted quote =>
    match nextStringHeadEnd quote rest position with
    | some scan => .ok (some (frame, entries), scan)
    | none =>
      match nextStringRestEnd quote frame.opening rest position with
      | .ok scan => .ok (none, scan)
      | .error refused => .error refused
  | .multiLine =>
    match lineHeadRestEnd rest position with
    | some scan => .ok (some (frame, entries), scan)
    | none =>
      match lineRestEnd frame.opening rest position with
      | .error refused => .error refused
      | .ok first =>
        match multiLineHeadLinesEnd frame.opening [] first.2 first.1 with
        | some found =>
          .ok (some ({ frame with lines := found.1.reverse.map Prod.fst ++ frame.lines },
            found.1.reverse ++ entries), found.2)
        | none =>
          match multiLineLinesEnd frame.opening [] first.2 first.1 with
          | .error refused => .error refused
          | .ok scan =>
            match firstUnindented scan.indentation (entries.reverse ++ scan.lines) with
            | some line => .error ⟨.nextStringIndentation, line⟩
            | none => .ok (none, (scan.stop, scan.after))

theorem segmentEnd_consumes {frame : Interpolation} {entries : List (Nat × List Char)}
    {rest : List Char} {position : Nat} {after : Option OpenInterpolation} {scan : Scan}
    (scanned : segmentEnd frame entries rest position = .ok (after, scan)) :
    Consumes rest position scan.1 scan.2 := by
  unfold segmentEnd at scanned
  split at scanned
  · split at scanned
    · rename_i found
      simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
      obtain ⟨-, rfl⟩ := scanned
      exact (nextStringHeadEnd_advances found).1
    · split at scanned
      · rename_i found
        simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
        obtain ⟨-, rfl⟩ := scanned
        exact (nextStringRestEnd_advances found).1
      · cases scanned
  · split at scanned
    · rename_i found
      simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
      obtain ⟨-, rfl⟩ := scanned
      exact (lineHeadRestEnd_advances found).1
    · split at scanned
      · cases scanned
      · rename_i first line
        split at scanned
        · rename_i found head
          simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
          obtain ⟨-, rfl⟩ := scanned
          exact (lineRestEnd_advances line).1.trans (multiLineHeadLinesEnd_advances head).1
        · split at scanned
          · cases scanned
          · rename_i lines linesScanned
            split at scanned
            · cases scanned
            · simp only [Except.ok.injEq, Prod.mk.injEq] at scanned
              obtain ⟨-, rfl⟩ := scanned
              exact (lineRestEnd_advances line).1.trans (multiLineLinesEnd_consumes linesScanned)

/-- At a `)` that closes the innermost open interpolation, the string's
text after it, read, and the interpolations outside it; none where the
reading closes no interpolation. -/
def closingSegment (stack : List OpenInterpolation) (rest : List Char) (position : Nat) :
    Option (Except Refusal (Option OpenInterpolation × Scan) × List OpenInterpolation) :=
  match stack, rest with
  | (frame, entries) :: outer, ')' :: after =>
    if frame.parentheses == 0 then some (segmentEnd frame entries after (position + 1), outer)
    else none
  | _, _ => none

theorem closingSegment_advances {stack outer : List OpenInterpolation} {rest : List Char}
    {position : Nat} {after : Option OpenInterpolation} {scan : Scan}
    (closing : closingSegment stack rest position = some (.ok (after, scan), outer)) :
    Advances rest position scan.1 scan.2 := by
  unfold closingSegment at closing
  split at closing
  · split at closing
    · simp only [Option.some.injEq, Prod.mk.injEq] at closing
      obtain ⟨scanned, -⟩ := closing
      exact Advances.step (segmentEnd_consumes scanned)
    · cases closing
  · cases closing

/-- The open interpolations after a string's text after the innermost
(`afterSegment`). -/
def afterSegmentOpen (outer : List OpenInterpolation) : Option OpenInterpolation →
    List OpenInterpolation
  | some opened => opened :: outer
  | none => outer

/-- The open interpolations after `piece` is read inside them
(`countParentheses`). -/
def countOpen : List OpenInterpolation → Piece → List OpenInterpolation
  | (frame, entries) :: outer, .token token =>
    if token.kind == .leftParenthesis then
      ({ frame with parentheses := frame.parentheses + 1 }, entries) :: outer
    else if token.kind == .rightParenthesis then
      ({ frame with parentheses := frame.parentheses - 1 }, entries) :: outer
    else (frame, entries) :: outer
  | stack, _ => stack

/-- Outside every interpolation a piece leaves none open. -/
theorem countOpen_nil (piece : Piece) : countOpen [] piece = [] := by
  cases piece <;> rfl

/-- The first line break of a piece read from `rest` at `position` to
`stop` where the innermost open interpolation is a one-line string's,
whose literal stands on one line (`lineBreakBetween`). -/
def brokenLine (stack : List OpenInterpolation) (rest : List Char) (position stop : Nat) :
    Option Nat :=
  if innermostOneLine (stack.map Prod.fst) then lineBreakIn rest position stop else none

/-- Outside every interpolation no piece is refused for its line break. -/
theorem brokenLine_nil (rest : List Char) (position stop : Nat) :
    brokenLine [] rest position stop = none := rfl

/-- A string's head where the reading in `dialect` stands: only
NewspeakNext's strings interpolate. -/
def headAt (dialect : Dialect) (rest : List Char) (position : Nat) :
    Option (OpenInterpolation × Scan) :=
  match dialect with
  | .newspeakNext => interpolationHeadEnd rest position
  | .newspeak3 => none

theorem headAt_advances {dialect : Dialect} {rest : List Char} {position : Nat}
    {opened : OpenInterpolation} {scan : Scan}
    (headed : headAt dialect rest position = some (opened, scan)) :
    Advances rest position scan.1 scan.2 := by
  cases dialect with
  | newspeak3 => cases headed
  | newspeakNext => exact interpolationHeadEnd_advances headed

/-! ## Comments -/

/-- The items of a block comment from `position` to past the `*)` that
closes the comment `depth` levels out (`CommentItems`, `BlockComment`);
none where the text ends first. Each `(*` raises the depth and each `*)`
lowers it, so a nested comment is a counter, never a recursion. -/
def commentEnd : List Char → Nat → Nat → Option Scan
  | [], _, _ => none
  | '*' :: ')' :: after, position, depth =>
    match depth with
    | 0 => some (position + 2, after)
    | enclosing + 1 => commentEnd after (position + 2) enclosing
  | '(' :: '*' :: after, position, depth => commentEnd after (position + 2) (depth + 1)
  | character :: after, position, depth =>
    commentEnd after (position + character.utf8Size) depth

theorem commentEnd_advances {rest : List Char} {position depth : Nat} {scan : Scan}
    (scanned : commentEnd rest position depth = some scan) :
    Advances rest position scan.1 scan.2 := by
  induction rest, position, depth using commentEnd.induct with
  | case1 => simp [commentEnd] at scanned
  | case2 position after =>
    simp only [commentEnd] at scanned
    cases scanned
    exact ⟨⟨['*', ')'], by simp, by simp [bytesOf]; rfl⟩, by omega⟩
  | case3 position after enclosing inductionHypothesis =>
    simp only [commentEnd] at scanned
    obtain ⟨consumes, longer⟩ := inductionHypothesis scanned
    exact ⟨(consumes.step (character := ')')).step (character := '*'), by omega⟩
  | case4 position after depth inductionHypothesis =>
    simp only [commentEnd] at scanned
    obtain ⟨consumes, longer⟩ := inductionHypothesis scanned
    exact ⟨(consumes.step (character := '*')).step (character := '('), by omega⟩
  | case5 character after position depth notClosing notOpening inductionHypothesis =>
    rw [commentEnd.eq_5 _ _ _ _ notClosing notOpening] at scanned
    exact Advances.step (inductionHypothesis scanned).1

/-! ## A word's and a comment's characters -/

/-- `takeBytes` with the characters taken so far, reversed, in `taken`:
the call in tail position, so that a word or a comment as long as the
text needs no stack. -/
def takeBytesOnto (taken : List Char) : List Char → Nat → List Char
  | [], _ => taken.reverse
  | character :: rest, bytes =>
    if bytes = 0 then taken.reverse
    else takeBytesOnto (character :: taken) rest (bytes - character.utf8Size)

/-- `takeBytes` as a loop. -/
def takeBytesLoop (characters : List Char) (bytes : Nat) : List Char :=
  takeBytesOnto [] characters bytes

theorem takeBytesOnto_eq (taken characters : List Char) (bytes : Nat) :
    takeBytesOnto taken characters bytes = taken.reverse ++ takeBytes characters bytes := by
  induction characters generalizing taken bytes with
  | nil => simp [takeBytesOnto, takeBytes]
  | cons character rest inductionHypothesis =>
    simp only [takeBytesOnto, takeBytes]
    split
    · simp
    · simp [inductionHypothesis]

/-- The compiled code takes a word's and a comment's characters by the
loop; the relation's `takeBytes` states what they are. -/
@[csimp]
theorem takeBytes_eq_takeBytesLoop : @takeBytes = @takeBytesLoop := by
  funext characters bytes
  simp [takeBytesLoop, takeBytesOnto_eq]

/-! ## Candidates -/

/-- A piece the productions derive at a position, where it stops and the
characters from there on. -/
structure Found where
  piece : Piece
  stop : Nat
  after : List Char

/-- The piece `make` builds from a scanner's answer, none where the
scanner found nothing. -/
def fromScan (scanned : Option Scan) (make : Scan → Found) : List Found :=
  match scanned with
  | some scan => [make scan]
  | none => []

/-- The kind of the word whose `count` bytes begin `rest` (`wordKind`). -/
def wordKindOf (rest : List Char) (count : Nat) : TokenKind :=
  (wordToken (String.ofList (takeBytes rest count))).getD .identifier

/-- Whether the piece before is the `-` that is a number's sign
(`isSignBefore`), its first character `previousFirst` read when it was
read, so that no lookup walks the text. -/
def signBefore (previous : Option Piece) (previousFirst : Option Char) (rest : List Char)
    (position : Nat) : Bool :=
  match previous with
  | some (.token token) =>
    token.kind == .binarySelector && token.stop == position && token.start + 1 == position &&
      previousFirst == some '-' && rest.head?.any isDigit
  | _ => false

/-- Whether the punctuation `spelling` gives way where `rest` stands
(`punctuationGivesWay`). -/
def givesWay (rest : List Char) (spelling : String) : Bool :=
  (spelling == "(" && commentOpening.isPrefixOf rest) ||
    (spelling == ":" && [':', '='].isPrefixOf rest)

/-- Whitespace (`Candidate.whitespace`). -/
def whitespaceCandidates (rest : List Char) (position : Nat) : List Found :=
  fromScan (nonemptyRunEnd isWhitespace rest position) fun scan =>
    ⟨.whitespace position scan.1, scan.1, scan.2⟩

/-- A block comment, a metadata comment when its text says so
(`Candidate.blockComment`). -/
def blockCommentCandidates (rest : List Char) (position : Nat) : List Found :=
  match rest with
  | '(' :: '*' :: after =>
    fromScan (commentEnd after (position + 2) 0) fun scan =>
      ⟨.comment position scan.1 (isMetadataText (takeBytes after (scan.1 - 2 - (position + 2)))),
        scan.1, scan.2⟩
  | _ => []

/-- A line comment (`Candidate.lineComment`). -/
def lineCommentCandidates (rest : List Char) (position : Nat) : List Found :=
  match rest with
  | '/' :: '/' :: '/' :: after =>
    let scan := runEnd (fun character => !isLineBreak character) after (position + 3)
    [⟨.comment position scan.1 false, scan.1, scan.2⟩]
  | _ => []

/-- A token of `kind` from `position` to where `scan` stops. -/
def tokenFound (kind : TokenKind) (position : Nat) (joined : Bool) (scan : Scan) : Found :=
  ⟨.token ⟨kind, position, scan.1, joined⟩, scan.1, scan.2⟩

/-- An identifier or a word's own token, a keyword and a setter keyword
(`Candidate.identifier`, `.keyword`, `.setterKeyword`). -/
def wordCandidates (joined : Bool) (rest : List Char) (position : Nat) : List Found :=
  fromScan (identifierEnd rest position)
      (fun scan => tokenFound (wordKindOf rest (scan.1 - position)) position joined scan) ++
    fromScan (keywordEnd rest position) (tokenFound .keyword position joined) ++
    fromScan (setterKeywordEnd rest position) (tokenFound .setterKeyword position joined)

/-- A binary selector of `dialect`, but where it would be exactly `=`,
`<`, `>` or `|`, or in NewspeakNext `||` (`Candidate.binarySelector`). -/
def selectorCandidates (dialect : Dialect) (joined : Bool) (rest : List Char) (position : Nat) :
    List Found :=
  match binarySelectorEnd (munchesBars dialect) rest position with
  | some scan =>
    if (scan.1 == position + 1 && rest.head?.any isPunctuationAlone) ||
        (['|', '|'].isPrefixOf rest && munchesBars dialect && scan.1 == position + 2) then []
    else [tokenFound .binarySelector position joined scan]
  | none => []

/-- The punctuation tokens of `dialect` that stand at `position` and do
not give way (`Candidate.punctuation`). -/
def punctuationCandidates (dialect : Dialect) (joined : Bool) (rest : List Char)
    (position : Nat) : List Found :=
  punctuation.filterMap fun entry =>
    if entry.1.toList.isPrefixOf rest && !givesWay rest entry.1 &&
        isPunctuationOf dialect entry.1 then
      some ⟨.token ⟨entry.2, position, position + entry.1.toList.length, joined⟩,
        position + entry.1.toList.length, rest.drop entry.1.toList.length⟩
    else none

/-- The numbers a dialect reads at `position` (`Candidate.decimalNumber`,
`.radixNumber`, `.prefixedNumber`): a decimal number, a radix number
that no sign precedes and, in NewspeakNext, a number after a base
prefix, each with its digits separated in NewspeakNext. -/
def numberReadings (dialect : Dialect) (joined sign : Bool) (rest : List Char) (position : Nat) :
    List Found :=
  fromScan (decimalNumberEnd (separates dialect) rest position)
      (tokenFound .decimalNumber position joined) ++
    (if sign then []
    else fromScan (radixNumberEnd (separates dialect) rest position)
      (tokenFound .radixNumber position joined)) ++
    if separates dialect then
      fromScan (prefixedNumberEnd rest position) (tokenFound .decimalNumber position joined)
    else []

/-- The numbers that stand at `position` (`NumberPlaced`): every reading,
but none in NewspeakNext where a separator no digit takes follows one of
them, which refuses them instead. -/
def numberCandidates (dialect : Dialect) (joined sign : Bool) (rest : List Char)
    (position : Nat) : List Found :=
  if separates dialect &&
      (numberReadings dialect joined sign rest position).any fun found =>
        misplacedRest rest found.after position found.stop then []
  else numberReadings dialect joined sign rest position

/-- A single-quoted and a double-quoted string of `dialect`
(`Candidate.singleQuotedString`, `.doubleQuotedString`, and in
NewspeakNext `.nextSingleQuotedString`, `.nextDoubleQuotedString`,
`.multiLineString`, and where a raw string's prefix stands
`.rawString` and `.rawMultiLineString`). -/
def stringCandidates (dialect : Dialect) (joined : Bool) (rest : List Char) (position : Nat) :
    List Found :=
  -- The first character before the dialect, so that a text whose first
  -- character opens no string has no candidate here in either dialect.
  match rest with
  | '\'' :: after =>
    match dialect with
    | .newspeak3 =>
      fromScan (singleQuotedRestEnd after (position + 1))
        (tokenFound .singleQuotedString position joined)
    | .newspeakNext =>
      fromScan (closedScan (nextStringRestEnd '\'' position after (position + 1)))
        (tokenFound .singleQuotedString position joined)
  | '"' :: after =>
    match dialect with
    | .newspeak3 =>
      fromScan (doubleQuotedEnd ('"' :: after) position)
        (tokenFound .doubleQuotedString position joined)
    | .newspeakNext =>
      if tripleQuote.isPrefixOf ('"' :: after) then
        fromScan (closedScan (multiLineStringEnd position (after.drop 2)))
          (tokenFound .doubleQuotedString position joined)
      else
        fromScan (closedScan (nextStringRestEnd '"' position after (position + 1)))
          (tokenFound .doubleQuotedString position joined)
  | 'r' :: after =>
    if rawPrefixHere dialect ('r' :: after) then
      fromScan (closedScan (rawStringEnd position after))
        (tokenFound .doubleQuotedString position joined)
    else []
  | _ => []

/-- A symbol's string in `dialect`, from its quote at `position`
(`SymbolBody.string`, `.nextSingleQuoted`, `.nextDoubleQuoted`). -/
def symbolStringEnd (dialect : Dialect) (rest : List Char) (position : Nat) : Option Scan :=
  match rest with
  | '\'' :: afterQuote =>
    match dialect with
    | .newspeak3 => singleQuotedRestEnd afterQuote (position + 1)
    | .newspeakNext => closedScan (nextStringRestEnd '\'' position afterQuote (position + 1))
  | '"' :: afterQuote =>
    match dialect with
    | .newspeak3 => none
    | .newspeakNext =>
      if tripleQuote.isPrefixOf ('"' :: afterQuote) then none
      else closedScan (nextStringRestEnd '"' position afterQuote (position + 1))
  | _ => none

/-- A symbol, by each of its body's forms in `dialect` (`Candidate.symbol`,
`SymbolBody`): a string, keywords, an identifier, a symbol's binary
selector. -/
def symbolCandidates (dialect : Dialect) (joined : Bool) (rest : List Char) (position : Nat) :
    List Found :=
  match rest with
  | '#' :: after =>
    fromScan (symbolStringEnd dialect after (position + 1)) (tokenFound .symbol position joined) ++
      fromScan ((keywordEnd after (position + 1)).map fun first => keywordsEnd first.2 first.1)
        (tokenFound .symbol position joined) ++
      fromScan (identifierEnd after (position + 1)) (tokenFound .symbol position joined) ++
      fromScan (symbolSelectorEnd after (position + 1)) (tokenFound .symbol position joined)
  | _ => []

/-- Every piece the productions derive at `position` in `dialect`,
`rest` the characters from there on (`Candidate`); of a symbol's
keywords, only the longest run, and no word where a raw string's prefix
stands. -/
def candidatesAt (dialect : Dialect) (previous : Option Piece) (previousFirst : Option Char)
    (rest : List Char) (position : Nat) : List Found :=
  whitespaceCandidates rest position ++ blockCommentCandidates rest position ++
    lineCommentCandidates rest position ++
    (if rawPrefixHere dialect rest then [] else wordCandidates (joins previous) rest position) ++
    selectorCandidates dialect (joins previous) rest position ++
    punctuationCandidates dialect (joins previous) rest position ++
    numberCandidates dialect (joins previous) (signBefore previous previousFirst rest position)
      rest position ++
    stringCandidates dialect (joins previous) rest position ++
    symbolCandidates dialect (joins previous) rest position

theorem closedScan_advances {quote : Char} {opening : Nat} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : closedScan (nextStringRestEnd quote opening rest position) = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold closedScan at scanned
  split at scanned
  · rename_i found same
    cases scanned
    exact nextStringRestEnd_advances same
  · cases scanned

theorem symbolStringEnd_advances {dialect : Dialect} {rest : List Char} {position : Nat}
    {scan : Scan} (scanned : symbolStringEnd dialect rest position = some scan) :
    Advances rest position scan.1 scan.2 := by
  unfold symbolStringEnd at scanned
  split at scanned
  all_goals (try split at scanned)
  · exact Advances.step (singleQuotedRestEnd_advances scanned).1
  · exact Advances.step (closedScan_advances scanned).1
  · cases scanned
  · split at scanned
    · cases scanned
    · exact Advances.step (closedScan_advances scanned).1
  · cases scanned

theorem mem_fromScan {found : Found} {scanned : Option Scan} {make : Scan → Found} :
    found ∈ fromScan scanned make ↔ ∃ scan, scanned = some scan ∧ found = make scan := by
  unfold fromScan
  split <;> simp_all

/-- A found piece advances when the scanner's answer does. -/
theorem fromScan_advances {rest : List Char} {position : Nat} {scanned : Option Scan}
    {make : Scan → Found} (makes : ∀ scan, (make scan).stop = scan.1 ∧ (make scan).after = scan.2)
    (advances : ∀ scan, scanned = some scan → Advances rest position scan.1 scan.2) :
    ∀ found ∈ fromScan scanned make, Advances rest position found.stop found.after := by
  intro found member
  obtain ⟨scan, scanned, rfl⟩ := mem_fromScan.mp member
  rw [(makes scan).1, (makes scan).2]
  exact advances scan scanned

/-- Every number the lexer lists consumes at least one character. -/
theorem numberCandidates_advance {dialect : Dialect} {joined sign : Bool} {rest : List Char}
    {position : Nat} :
    ∀ found ∈ numberCandidates dialect joined sign rest position,
      Advances rest position found.stop found.after := by
  intro found number
  unfold numberCandidates at number
  split at number
  · cases number
  · simp only [numberReadings, List.mem_append] at number
    rcases number with (decimal | radix) | prefixed
    · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => decimalNumberEnd_advances) _ decimal
    · split at radix
      · cases radix
      · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => radixNumberEnd_advances) _ radix
    · split at prefixed
      · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => prefixedNumberEnd_advances) _
          prefixed
      · cases prefixed

/-- Every candidate consumes at least one character. -/
theorem candidatesAt_advance {dialect : Dialect} {previous : Option Piece}
    {previousFirst : Option Char} {rest : List Char} {position : Nat} :
    ∀ found ∈ candidatesAt dialect previous previousFirst rest position,
      Advances rest position found.stop found.after := by
  intro found member
  simp only [candidatesAt, List.mem_append] at member
  rcases member with
    ((((((((whitespace | block) | line) | word) | selector) | punctuated) | number) | string) |
      symbol)
  · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => nonemptyRunEnd_advances) _ whitespace
  · unfold blockCommentCandidates at block
    split at block
    · rename_i after
      refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ block
      obtain ⟨consumes, longer⟩ := commentEnd_advances scanned
      exact ⟨(consumes.step (character := '*')).step (character := '('), by omega⟩
    · cases block
  · unfold lineCommentCandidates at line
    split at line
    · rename_i after
      simp only [List.mem_singleton] at line
      subst line
      have consumes := runEnd_consumes (fun character => !isLineBreak character) after
        (position + 3)
      exact ⟨((consumes.step (character := '/')).step (character := '/')).step (character := '/'),
        by have := consumes.monotone; simp; omega⟩
    · cases line
  · split at word
    · cases word
    simp only [wordCandidates, List.mem_append] at word
    rcases word with (name | keyword) | setter
    · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => identifierEnd_advances) _ name
    · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => keywordEnd_advances) _ keyword
    · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => setterKeywordEnd_advances) _ setter
  · unfold selectorCandidates at selector
    split at selector
    · rename_i scan scanned
      split at selector
      · cases selector
      · simp only [List.mem_singleton] at selector
        subst selector
        exact binarySelectorEnd_advances scanned
    · cases selector
  · simp only [punctuationCandidates, List.mem_filterMap] at punctuated
    obtain ⟨entry, listed, made⟩ := punctuated
    split at made
    · rename_i stands
      obtain ⟨spelling, kind⟩ := entry
      simp only [Option.some.injEq] at made
      subst made
      simp only [Bool.and_eq_true] at stands
      obtain ⟨⟨prefixed, _⟩, _⟩ := stands
      have ascii : spelling.toList.all isAscii = true := by
        have := List.all_eq_true.mp punctuation_is_ascii _ listed
        simpa using this
      have nonempty : 0 < spelling.toList.length := by
        simp only [punctuation, List.mem_cons, List.mem_nil_iff, or_false, Prod.mk.injEq] at listed
        rcases listed with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ |
          ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ |
          ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ |
          ⟨rfl, rfl⟩ <;> decide
      have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp prefixed)
      refine ⟨⟨spelling.toList, split.symm, ?_⟩, by simp only; omega⟩
      rw [bytesOf_of_ascii spelling.toList ascii]
    · cases made
  · exact numberCandidates_advance found number
  · unfold stringCandidates at string
    split at string
    all_goals (try split at string)
    · refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ string
      exact Advances.step (singleQuotedRestEnd_advances scanned).1
    · refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ string
      exact Advances.step (closedScan_advances scanned).1
    · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun _ => doubleQuotedEnd_advances) _ string
    · split at string
      · rename_i triple
        refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ string
        unfold closedScan at scanned
        split at scanned
        · rename_i found same
          cases scanned
          exact multiLineStringEnd_advances_of triple same
        · cases scanned
      · refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ string
        exact Advances.step (closedScan_advances scanned).1
    · refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ string
      unfold closedScan at scanned
      split at scanned
      · rename_i found same
        cases scanned
        exact rawStringEnd_advances same
      · cases scanned
    · cases string
    · cases string
  · unfold symbolCandidates at symbol
    split at symbol
    · rename_i after
      simp only [List.mem_append] at symbol
      have hash {stop : Nat} {left : List Char} (advances : Advances after (position + 1) stop left) :
          Advances ('#' :: after) position stop left :=
        Advances.step advances.1
      rcases symbol with ((string | keywords) | name) | selector
      · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩)
          (fun _ scanned => hash (symbolStringEnd_advances scanned)) _ string
      · refine fromScan_advances (fun _ => ⟨rfl, rfl⟩) (fun scan scanned => ?_) _ keywords
        obtain ⟨first, firstScanned, rfl⟩ := Option.map_eq_some_iff.mp scanned
        obtain ⟨consumes, longer⟩ := keywordEnd_advances firstScanned
        have more := keywordsEnd_consumes first.2 first.1
        exact hash ⟨consumes.trans more, by have := more.monotone; omega⟩
      · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩)
          (fun _ scanned => hash (identifierEnd_advances scanned)) _ name
      · exact fromScan_advances (fun _ => ⟨rfl, rfl⟩)
          (fun _ scanned => hash (symbolSelectorEnd_advances scanned)) _ selector
    · cases symbol

/-! ## The longest candidate -/

/-- The candidate that stops last, the first of those that stop
equally late. -/
def longest : List Found → Option Found
  | [] => none
  | first :: others =>
    some (others.foldl (fun best other => if best.stop < other.stop then other else best) first)

theorem foldl_longest_mem (others : List Found) (best : Found) :
    others.foldl (fun best other => if best.stop < other.stop then other else best) best = best ∨
      others.foldl (fun best other => if best.stop < other.stop then other else best) best ∈
        others := by
  induction others generalizing best with
  | nil => simp
  | cons other rest inductionHypothesis =>
    simp only [List.foldl_cons, List.mem_cons]
    split
    · rcases inductionHypothesis other with same | member
      · exact Or.inr (Or.inl same)
      · exact Or.inr (Or.inr member)
    · rcases inductionHypothesis best with same | member
      · exact Or.inl same
      · exact Or.inr (Or.inr member)

theorem foldl_longest_stops_last (others : List Found) (best : Found) :
    best.stop ≤
        (others.foldl (fun best other => if best.stop < other.stop then other else best)
          best).stop ∧
      ∀ other ∈ others, other.stop ≤
        (others.foldl (fun best other => if best.stop < other.stop then other else best)
          best).stop := by
  induction others generalizing best with
  | nil => simp
  | cons other rest inductionHypothesis =>
    simp only [List.foldl_cons, List.mem_cons, forall_eq_or_imp]
    split
    · rename_i shorter
      obtain ⟨first, others⟩ := inductionHypothesis other
      exact ⟨by omega, first, others⟩
    · rename_i notShorter
      obtain ⟨first, others⟩ := inductionHypothesis best
      exact ⟨first, by omega, others⟩

theorem longest_mem {candidates : List Found} {found : Found}
    (chosen : longest candidates = some found) : found ∈ candidates := by
  cases candidates with
  | nil => cases chosen
  | cons first others =>
    simp only [longest, Option.some.injEq] at chosen
    subst chosen
    rcases foldl_longest_mem others first with same | member
    · rw [same]; exact List.mem_cons_self
    · exact List.mem_cons_of_mem _ member

theorem longest_stops_last {candidates : List Found} {found : Found}
    (chosen : longest candidates = some found) : ∀ other ∈ candidates, other.stop ≤ found.stop := by
  cases candidates with
  | nil => cases chosen
  | cons first others =>
    simp only [longest, Option.some.injEq] at chosen
    subst chosen
    obtain ⟨firstShorter, othersShorter⟩ := foldl_longest_stops_last others first
    intro other member
    rcases List.mem_cons.mp member with rfl | member
    · exact firstShorter
    · exact othersShorter other member

theorem longest_none {candidates : List Found} (none : longest candidates = none) :
    candidates = [] := by
  cases candidates with
  | nil => rfl
  | cons => cases none

/-! ## The refusal -/

/-- The refusal in `dialect` at a position where no candidate stands, by
the character that stands there: in NewspeakNext a digit, which always
begins a decimal number, stands without a candidate only where a
separator no digit takes follows one of its numbers. -/
def refusalAt (dialect : Dialect) (rest : List Char) (position : Nat) : Refusal :=
  if separates dialect && rest.head?.any isDigit then ⟨.numberSeparator, position⟩
  else if rawPrefixHere dialect rest then
    refusalOf ⟨.source, position⟩ (rawStringEnd position rest.tail)
  else if commentOpening.isPrefixOf rest then ⟨.blockComment, position⟩
  else if dialect == .newspeakNext && rest.head? == some '\'' then
    refusalOf ⟨.source, position⟩ (nextStringRestEnd '\'' position rest.tail (position + 1))
  else if dialect == .newspeakNext && tripleQuote.isPrefixOf rest then
    refusalOf ⟨.source, position⟩ (multiLineStringEnd position (rest.drop 3))
  else if dialect == .newspeakNext && rest.head? == some '"' then
    refusalOf ⟨.source, position⟩ (nextStringRestEnd '"' position rest.tail (position + 1))
  else if dialect == .newspeakNext && ['#', '\''].isPrefixOf rest then
    refusalOf ⟨.source, position⟩
      (nextStringRestEnd '\'' (position + 1) (rest.drop 2) (position + 2))
  else if dialect == .newspeakNext && ('#' :: tripleQuote).isPrefixOf rest then ⟨.symbol, position⟩
  else if dialect == .newspeakNext && ['#', '"'].isPrefixOf rest then
    refusalOf ⟨.source, position⟩
      (nextStringRestEnd '"' (position + 1) (rest.drop 2) (position + 2))
  else if rest.head? == some '\'' then ⟨.singleQuotedString, position⟩
  else if rest.head? == some '"' then ⟨.doubleQuotedString, position⟩
  else if ['#', '\''].isPrefixOf rest then ⟨.singleQuotedString, position + 1⟩
  else if ['#', '('].isPrefixOf rest then ⟨.literalArray, position⟩
  else if rest.head? == some '#' then ⟨.symbol, position⟩
  else if [':', '='].isPrefixOf rest then ⟨.assignment, position⟩
  else if dialect == .newspeakNext && rest.head? == some '^' then ⟨.nextCaretRefused, position⟩
  else ⟨.source, position⟩

/-! ## The segmentation -/

-- The hypotheses `closing`, `headed` and `chosen` are read by
-- `decreasing_by`, which the linter for unused variables does not see.
set_option linter.unusedVariables false in
/-- The pieces in `dialect` of the text from `position`, whose characters
are `rest`, after `previous`, whose first character is `previousFirst`,
the interpolations `stack` open, `read` holding the pieces before in
reverse. Each step reads, at a `)` that closes the innermost
interpolation, the string's text after it; at a string's head, the head;
and otherwise the longest candidate; or ends at the text's end or at the
refusal. The open interpolations are a list the step carries, and the
call is in tail position, so a compiled run is a loop however deep the
interpolations nest. -/
def lexFrom (dialect : Dialect) (stack : List OpenInterpolation) (previous : Option Piece)
    (previousFirst : Option Char) (rest : List Char) (position : Nat) (read : List Piece) :
    Except Refusal (List Piece) :=
  match rest with
  | [] =>
    match stack with
    | [] => .ok (.token ⟨.endOfInput, position, position, joins previous⟩ :: read).reverse
    | (frame, _) :: _ => .error ⟨.nextStringInterpolation, frame.opening⟩
  | first :: others =>
    match closing : closingSegment stack (first :: others) position with
    | some (.ok (after, scan), outer) =>
      let piece : Piece := .token ⟨segmentKind (after.map Prod.fst), position, scan.1, joins previous⟩
      lexFrom dialect (afterSegmentOpen outer after) (some piece) (some first) scan.2 scan.1
        (piece :: read)
    | some (.error refused, _) => .error refused
    | none =>
      match headed : headAt dialect (first :: others) position with
      | some (opened, scan) =>
        match brokenLine stack (first :: others) position scan.1 with
        | some lineBreak => .error ⟨.nextStringOneLine, lineBreak⟩
        | none =>
          let piece : Piece := .token ⟨.stringHead, position, scan.1, joins previous⟩
          lexFrom dialect (opened :: stack) (some piece) (some first) scan.2 scan.1 (piece :: read)
      | none =>
        match chosen :
            longest (candidatesAt dialect previous previousFirst (first :: others) position) with
        | some found =>
          match brokenLine stack (first :: others) position found.stop with
          | some lineBreak => .error ⟨.nextStringOneLine, lineBreak⟩
          | none =>
            lexFrom dialect (countOpen stack found.piece) (some found.piece) (some first)
              found.after found.stop (found.piece :: read)
        | none => .error (refusalAt dialect (first :: others) position)
termination_by bytesOf rest
decreasing_by
  · exact (closingSegment_advances closing).fewer_bytes
  · exact (headAt_advances headed).fewer_bytes
  · exact (candidatesAt_advance found (longest_mem chosen)).fewer_bytes

/-- The segmentation of `text` in `dialect` (`Segments`): refused at its
start when it is longer than a source may be, read from its start
otherwise. -/
-- spec: lex.source
-- spec: lex.longest-token
def lex (dialect : Dialect) (text : String) : Except Refusal (List Piece) :=
  if maximumSourceBytes < text.utf8ByteSize then .error ⟨.source, 0⟩
  else lexFrom dialect [] none none text.toList 0 []

end FormalModel.Lexical
