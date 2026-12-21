import FormalModel.Lexical.Segmentation

/-!
# The segmentation is deterministic

Two lexemes at one position are one (`Lexeme.deterministic`), and a text
has one segmentation (`Segments.unique`). The lexemes' determinism rests
on the maximal munch premise, which makes their stops equal, and on the
clauses' disjointness, which makes two candidates over one span one
piece; each production's determinism, below, is an induction over its
forced steps.
-/

namespace FormalModel.Lexical

variable {dialect : Dialect} {separated : Bool} {interpolates : Bool}

/-! ## Productions -/

theorem Run.deterministic {text : String} {holds : Char → Bool} {position stop otherStop : Nat}
    (first : Run text holds position stop) (second : Run text holds position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | stop ends =>
    cases second with
    | stop => rfl
    | step atFirst holding _ => simp [characterIs_of atFirst, holding] at ends
  | step atFirst holding _ inductionHypothesis =>
    cases second with
    | stop ends => simp [characterIs_of atFirst, holding] at ends
    | step atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem Run.monotone {text : String} {holds : Char → Bool} {position stop : Nat}
    (run : Run text holds position stop) : position ≤ stop := by
  induction run with
  | stop => exact Nat.le_refl _
  | step _ _ _ inductionHypothesis => omega

theorem NonemptyRun.deterministic {text : String} {holds : Char → Bool} {start stop otherStop : Nat}
    (first : NonemptyRun text holds start stop) (second : NonemptyRun text holds start otherStop) :
    stop = otherStop := by
  cases first with
  | intro atFirst _ rest =>
    cases second with
    | intro atSecond _ otherRest =>
      cases same_character atFirst atSecond
      exact rest.deterministic otherRest

theorem NonemptyRun.first {text : String} {holds : Char → Bool} {start stop : Nat}
    (run : NonemptyRun text holds start stop) :
    ∃ character, characterAt text start = some character ∧ holds character = true := by
  cases run with
  | intro atFirst holding _ => exact ⟨_, atFirst, holding⟩

theorem NonemptyRun.longer {text : String} {holds : Char → Bool} {start stop : Nat}
    (run : NonemptyRun text holds start stop) : start < stop := by
  cases run with
  | intro _ _ rest =>
    have := rest.monotone
    have := Char.utf8Size_pos ‹Char›
    omega

/-- `_` is one byte, so a separator steps where a digit does. -/
theorem underscore_utf8Size : '_'.utf8Size = 1 := rfl

theorem DigitsRest.deterministic {text : String} {isDigitOf : Char → Bool}
    {position stop otherStop : Nat}
    (first : DigitsRest separated text isDigitOf position stop)
    (second : DigitsRest separated text isDigitOf position otherStop) : stop = otherStop := by
  induction first generalizing otherStop with
  | stop noDigit noSeparator =>
    cases second with
    | stop => rfl
    | digit atFirst holding _ => simp [characterIs_of atFirst, holding] at noDigit
    | separator separating underscore digitAfter _ =>
      simp [characterIs_of underscore, separating, digitAfter] at noSeparator
  | digit atFirst holding _ inductionHypothesis =>
    cases second with
    | stop noDigit _ => simp [characterIs_of atFirst, holding] at noDigit
    | digit atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest
    | separator _ underscore _ rest =>
      cases same_character atFirst underscore
      exact inductionHypothesis (by rw [underscore_utf8Size]; exact rest)
  | separator separating underscore digitAfter _ inductionHypothesis =>
    cases second with
    | stop _ noSeparator =>
      simp [characterIs_of underscore, separating, digitAfter] at noSeparator
    | digit atSecond _ rest =>
      cases same_character underscore atSecond
      exact inductionHypothesis (by rw [← underscore_utf8Size]; exact rest)
    | separator _ _ _ rest => exact inductionHypothesis rest

theorem DigitsRest.monotone {text : String} {isDigitOf : Char → Bool} {position stop : Nat}
    (rest : DigitsRest separated text isDigitOf position stop) : position ≤ stop := by
  induction rest with
  | stop => exact Nat.le_refl _
  | digit _ _ _ inductionHypothesis => omega
  | separator _ _ _ _ inductionHypothesis => omega

/-- A run of digits stops where a character stands that is neither a
digit nor a `_`. -/
theorem DigitsRest.stops_at {text : String} {isDigitOf : Char → Bool} {position stop : Nat}
    {character : Char} (rest : DigitsRest separated text isDigitOf position stop)
    (atPosition : characterAt text position = some character)
    (notDigit : isDigitOf character = false) (notUnderscore : character ≠ '_') :
    stop = position := by
  cases rest with
  | stop => rfl
  | digit atFirst holding _ =>
    cases same_character atPosition atFirst
    simp [notDigit] at holding
  | separator _ underscore _ _ =>
    cases same_character atPosition underscore
    exact (notUnderscore rfl).elim

theorem Digits.deterministic {text : String} {isDigitOf : Char → Bool}
    {start stop otherStop : Nat}
    (first : Digits separated text isDigitOf start stop)
    (second : Digits separated text isDigitOf start otherStop) : stop = otherStop := by
  cases first with
  | intro atFirst _ rest =>
    cases second with
    | intro atSecond _ otherRest =>
      cases same_character atFirst atSecond
      exact rest.deterministic otherRest

theorem Digits.first {text : String} {isDigitOf : Char → Bool} {start stop : Nat}
    (digits : Digits separated text isDigitOf start stop) :
    ∃ character, characterAt text start = some character ∧ isDigitOf character = true := by
  cases digits with
  | intro atFirst holding _ => exact ⟨_, atFirst, holding⟩

theorem Digits.longer {text : String} {isDigitOf : Char → Bool} {start stop : Nat}
    (digits : Digits separated text isDigitOf start stop) : start < stop := by
  cases digits with
  | intro _ _ rest =>
    have := rest.monotone
    have := Char.utf8Size_pos ‹Char›
    omega

theorem Identifier.deterministic {text : String} {start stop otherStop : Nat}
    (first : Identifier text start stop) (second : Identifier text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro atFirst _ rest =>
    cases second with
    | intro atSecond _ otherRest =>
      cases same_character atFirst atSecond
      exact rest.deterministic otherRest

theorem Identifier.first {text : String} {start stop : Nat} (name : Identifier text start stop) :
    ∃ character, characterAt text start = some character ∧ isIdentifierStart character = true := by
  cases name with
  | intro atFirst begins _ => exact ⟨_, atFirst, begins⟩

theorem SelectorRest.deterministic {text : String} {position stop otherStop : Nat}
    (first : SelectorRest text position stop) (second : SelectorRest text position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | stop ends =>
    cases second with
    | stop => rfl
    | step goesOn _ => simp [ends] at goesOn
  | step goesOn _ inductionHypothesis =>
    cases second with
    | stop ends => simp [ends] at goesOn
    | step _ rest => exact inductionHypothesis rest

theorem SelectorRest.monotone {text : String} {position stop : Nat}
    (rest : SelectorRest text position stop) : position ≤ stop := by
  induction rest with
  | stop => exact Nat.le_refl _
  | step _ _ inductionHypothesis => omega

theorem BinarySelector.deterministic {munched : Bool} {text : String} {start stop otherStop : Nat}
    (first : BinarySelector munched text start stop)
    (second : BinarySelector munched text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ _ _ _ rest =>
    cases second with
    | intro _ _ _ _ otherRest => exact rest.deterministic otherRest

theorem BinarySelector.first {munched : Bool} {text : String} {start stop : Nat}
    (selector : BinarySelector munched text start stop) :
    ∃ character, characterAt text start = some character ∧
      startsBinarySelector character = true := by
  cases selector with
  | intro atFirst begins _ _ _ => exact ⟨_, atFirst, begins⟩

theorem SymbolSelector.deterministic {text : String} {start stop otherStop : Nat}
    (first : SymbolSelector text start stop) (second : SymbolSelector text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ _ _ rest =>
    cases second with
    | intro _ _ _ otherRest => exact rest.deterministic otherRest

theorem SymbolSelector.first {text : String} {start stop : Nat}
    (selector : SymbolSelector text start stop) :
    ∃ character, characterAt text start = some character ∧
      startsBinarySelector character = true := by
  cases selector with
  | intro atFirst begins _ _ => exact ⟨_, atFirst, begins⟩

theorem OptionalMinus.deterministic {text : String} {position stop otherStop : Nat}
    (first : OptionalMinus text position stop) (second : OptionalMinus text position otherStop) :
    stop = otherStop := by
  cases first with
  | taken minus =>
    cases second with
    | taken => rfl
    | absent noMinus => simp [characterIs_of minus] at noMinus
  | absent noMinus =>
    cases second with
    | taken minus => simp [characterIs_of minus] at noMinus
    | absent => rfl

theorem Fraction.deterministic {text : String} {isDigitOf : Char → Bool}
    {position stop otherStop : Nat}
    (first : Fraction separated text isDigitOf position stop)
    (second : Fraction separated text isDigitOf position otherStop) : stop = otherStop := by
  cases first with
  | taken dot digits =>
    cases second with
    | taken _ otherDigits => exact digits.deterministic otherDigits
    | absent incomplete =>
      obtain ⟨_, atDigit, holding⟩ := digits.first
      simp [fractionFollows, characterIs_of dot, characterIs_of atDigit, holding] at incomplete
  | absent incomplete =>
    cases second with
    | taken dot digits =>
      obtain ⟨_, atDigit, holding⟩ := digits.first
      simp [fractionFollows, characterIs_of dot, characterIs_of atDigit, holding] at incomplete
    | absent => rfl

theorem Fraction.monotone {text : String} {isDigitOf : Char → Bool} {position stop : Nat}
    (fraction : Fraction separated text isDigitOf position stop) : position ≤ stop := by
  cases fraction with
  | taken _ digits => have := digits.longer; omega
  | absent => exact Nat.le_refl _

theorem Exponent.complete {text : String} {position digitsStart stop : Nat}
    (letter : characterAt text position = some 'e')
    (sign : OptionalMinus text (position + 1) digitsStart)
    (digits : Digits separated text isDigit digitsStart stop) :
    exponentFollows text position = true := by
  obtain ⟨_, atDigit, holding⟩ := digits.first
  cases sign with
  | taken minus =>
    simp [exponentFollows, characterIs_of letter, characterIs_of minus, characterIs_of atDigit,
      holding]
  | absent => simp [exponentFollows, characterIs_of letter, characterIs_of atDigit, holding]

theorem Exponent.deterministic {text : String} {position stop otherStop : Nat}
    (first : Exponent separated text position stop)
    (second : Exponent separated text position otherStop) :
    stop = otherStop := by
  cases first with
  | taken letter sign digits =>
    cases second with
    | taken _ otherSign otherDigits =>
      cases sign.deterministic otherSign
      exact digits.deterministic otherDigits
    | absent incomplete => simp [Exponent.complete letter sign digits] at incomplete
  | absent incomplete =>
    cases second with
    | taken letter sign digits => simp [Exponent.complete letter sign digits] at incomplete
    | absent => rfl

theorem Exponent.monotone {text : String} {position stop : Nat}
    (exponent : Exponent separated text position stop) : position ≤ stop := by
  cases exponent with
  | taken _ sign digits =>
    have := digits.longer
    cases sign <;> omega
  | absent => exact Nat.le_refl _

theorem DecimalNumber.deterministic {text : String} {start stop otherStop : Nat}
    (first : DecimalNumber separated text start stop)
    (second : DecimalNumber separated text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro digits fraction exponent =>
    cases second with
    | intro otherDigits otherFraction otherExponent =>
      cases digits.deterministic otherDigits
      cases fraction.deterministic otherFraction
      exact exponent.deterministic otherExponent

theorem RadixNumber.deterministic {text : String} {start stop otherStop : Nat}
    (first : RadixNumber separated text start stop)
    (second : RadixNumber separated text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro radix _ sign digits fraction exponent =>
    cases second with
    | intro otherRadix _ otherSign otherDigits otherFraction otherExponent =>
      cases radix.deterministic otherRadix
      cases sign.deterministic otherSign
      cases digits.deterministic otherDigits
      cases fraction.deterministic otherFraction
      exact exponent.deterministic otherExponent

/-- A decimal number and a radix number never span the same text: the
decimal number ends at its digits wherever an `r` follows them, and the
radix number goes past the `r`. -/
theorem DecimalNumber.not_radix {text : String} {start stop : Nat}
    (decimal : DecimalNumber separated text start stop)
    (radix : RadixNumber separated text start stop) : False := by
  cases decimal with
  | intro digits fraction exponent =>
    cases radix with
    | intro radixDigits letter sign extendedDigits radixFraction radixExponent =>
      cases digits.deterministic radixDigits
      cases fraction with
      | taken dot _ => rw [letter] at dot; cases dot
      | absent =>
        cases exponent with
        | taken otherLetter _ _ => rw [letter] at otherLetter; cases otherLetter
        | absent =>
          have := extendedDigits.longer
          have := radixFraction.monotone
          have := radixExponent.monotone
          cases sign <;> omega

theorem DecimalNumber.first {text : String} {start stop : Nat}
    (number : DecimalNumber separated text start stop) :
    ∃ character, characterAt text start = some character ∧ isDigit character = true := by
  cases number with
  | intro digits _ _ => exact digits.first

theorem RadixNumber.first {text : String} {start stop : Nat}
    (number : RadixNumber separated text start stop) :
    ∃ character, characterAt text start = some character ∧ isDigit character = true := by
  cases number with
  | intro radix _ _ _ _ _ => exact radix.first

theorem PrefixedNumber.deterministic {text : String} {start stop otherStop : Nat}
    (first : PrefixedNumber text start stop) (second : PrefixedNumber text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ letter prefixes digits =>
    cases second with
    | intro _ otherLetter otherPrefixes otherDigits =>
      cases same_character letter otherLetter
      rw [prefixes] at otherPrefixes
      cases otherPrefixes
      exact digits.deterministic otherDigits

theorem PrefixedNumber.first {text : String} {start stop : Nat}
    (number : PrefixedNumber text start stop) :
    ∃ character, characterAt text start = some character ∧ isDigit character = true := by
  cases number with
  | intro zero _ _ _ => exact ⟨'0', zero, rfl⟩

theorem PrefixedNumber.longer {text : String} {start stop : Nat}
    (number : PrefixedNumber text start stop) : start < stop := by
  cases number with
  | intro _ _ _ digits => have := digits.longer; omega

/-- A number after a base prefix is never a radix number: the radix
number's radix ends at the prefix's letter, which is no `r`. -/
theorem PrefixedNumber.not_radixNumber {text : String} {start stop otherStop : Nat}
    (prefixed : PrefixedNumber text start stop)
    (radix : RadixNumber separated text start otherStop) :
    False := by
  cases prefixed with
  | intro zero letter prefixes _ =>
    obtain ⟨notDigit, notUnderscore, notR, _⟩ := baseDigits_letter prefixes
    cases radix with
    | intro radixDigits radixLetter _ _ _ _ =>
      cases radixDigits with
      | intro atFirst _ rest =>
        cases same_character zero atFirst
        have stops := rest.stops_at letter notDigit notUnderscore
        rw [stops] at radixLetter
        cases same_character letter radixLetter
        exact notR rfl

theorem NumberReading.first {text : String} {afterSign : Bool} {start stop : Nat}
    (reading : NumberReading text afterSign start stop) :
    ∃ character, characterAt text start = some character ∧ isDigit character = true := by
  cases reading with
  | decimal number => exact number.first
  | radix number _ => exact number.first
  | prefixed number => exact number.first

theorem SingleQuotedRest.deterministic {text : String} {position stop otherStop : Nat}
    (first : SingleQuotedRest text position stop) (second : SingleQuotedRest text position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | close quote single =>
    cases second with
    | close => rfl
    | doubled quotes _ => simp [single] at quotes
    | character atFirst notQuote _ => cases same_character quote atFirst; exact absurd rfl notQuote
  | doubled quotes _ inductionHypothesis =>
    cases second with
    | close _ single => simp [single] at quotes
    | doubled _ rest => exact inductionHypothesis rest
    | character atFirst notQuote _ =>
      cases same_character (standsAt_head quotes) atFirst
      exact absurd rfl notQuote
  | character atFirst notQuote _ inductionHypothesis =>
    cases second with
    | close quote _ => cases same_character quote atFirst; exact absurd rfl notQuote
    | doubled quotes _ =>
      cases same_character (standsAt_head quotes) atFirst
      exact absurd rfl notQuote
    | character atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A single-quoted string either closes or reaches the end unclosed,
never both. -/
theorem SingleQuotedRest.not_unclosed {text : String} {position stop : Nat}
    (closed : SingleQuotedRest text position stop) (unclosed : SingleQuotedUnclosed text position) :
    False := by
  induction closed with
  | close quote single =>
    cases unclosed with
    | atEnd ends => rw [isEnd_no_character ends] at quote; cases quote
    | doubled quotes _ => simp [single] at quotes
    | character atFirst notQuote _ => cases same_character quote atFirst; exact notQuote rfl
  | doubled quotes _ inductionHypothesis =>
    cases unclosed with
    | atEnd ends => exact standsAt_not_end quotes ends
    | doubled _ rest => exact inductionHypothesis rest
    | character atFirst notQuote _ =>
      cases same_character (standsAt_head quotes) atFirst
      exact notQuote rfl
  | character atFirst notQuote _ inductionHypothesis =>
    cases unclosed with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | doubled quotes _ =>
      cases same_character (standsAt_head quotes) atFirst
      exact notQuote rfl
    | character atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem DoubleQuotedRest.deterministic {text : String} {position stop otherStop : Nat}
    (first : DoubleQuotedRest text position stop) (second : DoubleQuotedRest text position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | close quote =>
    cases second with
    | close => rfl
    | character atFirst notQuote _ => cases same_character quote atFirst; exact absurd rfl notQuote
  | character atFirst notQuote _ inductionHypothesis =>
    cases second with
    | close quote => cases same_character quote atFirst; exact absurd rfl notQuote
    | character atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem DoubleQuotedRest.not_unclosed {text : String} {position stop : Nat}
    (closed : DoubleQuotedRest text position stop) (unclosed : DoubleQuotedUnclosed text position) :
    False := by
  induction closed with
  | close quote =>
    cases unclosed with
    | atEnd ends => rw [isEnd_no_character ends] at quote; cases quote
    | character atFirst notQuote _ => cases same_character quote atFirst; exact notQuote rfl
  | character atFirst notQuote _ inductionHypothesis =>
    cases unclosed with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | character atSecond _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem DoubleQuoted.oneCharacter_stands {text : String} {start : Nat} {character : Char}
    (inner : characterAt text (start + 1) = some character)
    (closes : characterAt text (start + 1 + character.utf8Size) = some '"') :
    oneCharacterStringAt text start = true := by
  simp [oneCharacterStringAt, inner, closes]

theorem DoubleQuoted.deterministic {text : String} {start stop otherStop : Nat}
    (first : DoubleQuoted text start stop) (second : DoubleQuoted text start otherStop) :
    stop = otherStop := by
  cases first with
  | oneCharacter _ inner closes =>
    cases second with
    | oneCharacter _ otherInner _ => cases same_character inner otherInner; rfl
    | general _ notOneCharacter _ =>
      simp [DoubleQuoted.oneCharacter_stands inner closes] at notOneCharacter
  | general _ notOneCharacter rest =>
    cases second with
    | oneCharacter _ inner closes =>
      simp [DoubleQuoted.oneCharacter_stands inner closes] at notOneCharacter
    | general _ _ otherRest => exact rest.deterministic otherRest

/-- The opening and the closing of a block comment never stand at one
position. -/
theorem opening_not_closing {text : String} {position : Nat}
    (opens : standsAt text position commentOpening = true)
    (closes : standsAt text position commentClosing = true) : False := by
  cases same_character (standsAt_head opens) (standsAt_head closes)

/-- A comment's items that end at a `*)` end at the first one outside
the comments nested in them. -/
theorem CommentItems.deterministic {text : String} {position stop otherStop : Nat}
    (first : CommentItems text position stop) (closes : standsAt text stop commentClosing = true)
    (second : CommentItems text position otherStop)
    (otherCloses : standsAt text otherStop commentClosing = true) : stop = otherStop := by
  induction first generalizing otherStop with
  | empty =>
    cases second with
    | empty => rfl
    | nested opens _ _ _ => exact (opening_not_closing opens closes).elim
    | character _ _ closesNothing _ => simp [closes] at closesNothing
  | nested opens _ innerCloses _ innerHypothesis restHypothesis =>
    cases second with
    | empty => exact (opening_not_closing opens otherCloses).elim
    | nested _ otherInner otherInnerCloses otherRest =>
      cases innerHypothesis innerCloses otherInner otherInnerCloses
      exact restHypothesis closes otherRest otherCloses
    | character _ opensNothing _ _ => simp [opens] at opensNothing
  | character atFirst opensNothing closesNothing _ inductionHypothesis =>
    cases second with
    | empty => simp [otherCloses] at closesNothing
    | nested opens _ _ _ => simp [opens] at opensNothing
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis closes rest otherCloses

/-- A comment's items that end at a `*)` never also reach the end of the
text unclosed. -/
theorem CommentItems.not_unclosed {text : String} {position stop : Nat}
    (items : CommentItems text position stop) (closes : standsAt text stop commentClosing = true)
    (unclosed : CommentUnclosed text position) : False := by
  induction items with
  | empty =>
    cases unclosed with
    | atEnd ends => exact standsAt_not_end closes ends
    | nestedClosed opens _ _ _ => exact opening_not_closing opens closes
    | nestedUnclosed opens _ => exact opening_not_closing opens closes
    | character _ _ closesNothing _ => simp [closes] at closesNothing
  | nested opens inner innerCloses _ innerHypothesis restHypothesis =>
    cases unclosed with
    | atEnd ends => exact standsAt_not_end opens ends
    | nestedClosed _ otherInner otherInnerCloses otherRest =>
      cases inner.deterministic innerCloses otherInner otherInnerCloses
      exact restHypothesis closes otherRest
    | nestedUnclosed _ innerUnclosed => exact innerHypothesis innerCloses innerUnclosed
    | character _ opensNothing _ _ => simp [opens] at opensNothing
  | character atFirst opensNothing closesNothing _ inductionHypothesis =>
    cases unclosed with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | nestedClosed opens _ _ _ => simp [opens] at opensNothing
    | nestedUnclosed opens _ => simp [opens] at opensNothing
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis closes rest

theorem BlockComment.deterministic {text : String} {start stop otherStop : Nat}
    (first : BlockComment text start stop) (second : BlockComment text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ items closes =>
    cases second with
    | intro _ otherItems otherCloses => rw [items.deterministic closes otherItems otherCloses]

theorem BlockComment.not_unclosed {text : String} {start stop : Nat}
    (comment : BlockComment text start stop) (unclosed : CommentUnclosed text (start + 2)) :
    False := by
  cases comment with
  | intro _ items closes => exact items.not_unclosed closes unclosed

theorem LineComment.deterministic {text : String} {start stop otherStop : Nat}
    (first : LineComment text start stop) (second : LineComment text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ body =>
    cases second with
    | intro _ otherBody => exact body.deterministic otherBody

theorem Keyword.deterministic {text : String} {start stop otherStop : Nat}
    (first : Keyword text start stop) (second : Keyword text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro name _ _ =>
    cases second with
    | intro otherName _ _ => rw [name.deterministic otherName]

theorem Keywords.first {text : String} {start stop : Nat} (keywords : Keywords text start stop) :
    ∃ nameStop, Identifier text start nameStop := by
  cases keywords with
  | one keyword => cases keyword with | intro name _ _ => exact ⟨_, name⟩
  | more keyword _ => cases keyword with | intro name _ _ => exact ⟨_, name⟩

/-! ## NewspeakNext's strings -/

/-- No dialect is both. -/
theorem three_not_next (three : dialect = .newspeak3) (next : dialect = .newspeakNext) : False := by
  rw [three] at next
  cases next

theorem production_escape : production .escape = .sequence [.literal ['\\'], escapeBody] := rfl

/-- An escape begins with its `\` and reads past it. -/
theorem escape_begins {text : String} {position next : Nat}
    (escaped : Matches text position (.rule .escape) (some next)) :
    characterAt text position = some '\\' ∧ position + 1 ≤ next := by
  cases escaped with
  | rule inner =>
    rw [production_escape] at inner
    cases inner with
    | sequenceStep first rest =>
      cases first with
      | literalStands stands =>
        have single : byteLength ['\\'] = 1 := rfl
        have := rest.le rfl
        exact ⟨standsAt_head stands, by omega⟩

theorem NextStringRest.deterministic {quote : Char} {text : String} {position stop otherStop : Nat}
    (notBackslash : quote ≠ '\\') (first : NextStringRest quote text position stop)
    (second : NextStringRest quote text position otherStop) : stop = otherStop := by
  induction first generalizing otherStop with
  | close closes =>
    cases second with
    | close => rfl
    | escape escaped _ =>
      exact absurd (same_character closes (escape_begins escaped).1) notBackslash
    | character atFirst notQuote _ => exact absurd (same_character closes atFirst).symm notQuote
  | escape escaped _ inductionHypothesis =>
    cases second with
    | close closes =>
      exact absurd (same_character closes (escape_begins escaped).1) notBackslash
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ otherNotBackslash _ =>
      exact absurd (same_character atFirst (escape_begins escaped).1) otherNotBackslash
  | character atFirst notQuote characterNotBackslash _ _ inductionHypothesis =>
    cases second with
    | close closes => exact absurd (same_character closes atFirst).symm notQuote
    | escape escaped _ =>
      exact absurd (same_character atFirst (escape_begins escaped).1) characterNotBackslash
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem backslash_not_lineBreak : isLineBreak '\\' = false := rfl

/-- A string that closes is not refused. -/
theorem NextStringRest.not_fails {quote : Char} {text : String} {opening position stop : Nat}
    {refused : Refusal} (notBackslash : quote ≠ '\\') (notBreak : isLineBreak quote = false)
    (closed : NextStringRest quote text position stop)
    (fails : NextStringFails quote interpolates text opening position refused) : False := by
  induction closed with
  | close closes =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at closes; cases closes
    | lineBreak atFirst breaks =>
      cases same_character closes atFirst
      rw [notBreak] at breaks
      cases breaks
    | invalidEscape backslash _ => exact notBackslash (same_character closes backslash)
    | escape escaped _ => exact notBackslash (same_character closes (escape_begins escaped).1)
    | character atFirst notQuote _ _ _ => exact notQuote (same_character closes atFirst).symm
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | lineBreak atFirst breaks =>
      cases same_character backslash atFirst
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | invalidEscape _ invalid => cases escaped.deterministic invalid
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ otherNotBackslash _ _ =>
      exact otherNotBackslash (same_character atFirst backslash)
  | character atFirst _ characterNotBackslash notLineBreak _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak atSecond breaks =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
    | invalidEscape backslash _ => exact characterNotBackslash (same_character atFirst backslash)
    | escape escaped _ =>
      exact characterNotBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A string is refused for one reason, the first problem met. -/
theorem NextStringFails.deterministic {quote : Char} {text : String} {opening position : Nat}
    {refused other : Refusal} (first : NextStringFails quote interpolates text opening position refused)
    (second : NextStringFails quote interpolates text opening position other) : refused = other := by
  induction first generalizing other with
  | atEnd ends =>
    cases second with
    | atEnd => rfl
    | lineBreak atFirst _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | invalidEscape backslash _ => rw [isEnd_no_character ends] at backslash; cases backslash
    | escape escaped _ =>
      have backslash := (escape_begins escaped).1
      rw [isEnd_no_character ends] at backslash
      cases backslash
    | character atFirst _ _ _ _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
  | lineBreak atFirst breaks =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak => rfl
    | invalidEscape backslash _ =>
      cases same_character atFirst backslash
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | escape escaped _ =>
      cases same_character atFirst (escape_begins escaped).1
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | character atSecond _ _ notLineBreak _ =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
  | invalidEscape backslash invalid =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | lineBreak atFirst breaks =>
      cases same_character backslash atFirst
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | invalidEscape => rfl
    | escape escaped _ => cases escaped.deterministic invalid
    | character atFirst _ notBackslash _ _ => exact absurd (same_character atFirst backslash) notBackslash
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | lineBreak atFirst breaks =>
      cases same_character backslash atFirst
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | invalidEscape _ invalid => cases escaped.deterministic invalid
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ notBackslash _ _ => exact absurd (same_character atFirst backslash) notBackslash
  | character atFirst _ notBackslash notLineBreak _ inductionHypothesis =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak atSecond breaks =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
    | invalidEscape backslash _ => exact absurd (same_character atFirst backslash) notBackslash
    | escape escaped _ => exact absurd (same_character atFirst (escape_begins escaped).1) notBackslash
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A string's refusal is under one of NewspeakNext's string rules. -/
theorem NextStringFails.rule_of {quote : Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : NextStringFails quote interpolates text opening position refused) :
    refused.rule = .nextString ∨ refused.rule = .nextStringOneLine ∨
      refused.rule = .nextStringEscapeInvalid := by
  induction fails with
  | atEnd => exact Or.inl rfl
  | lineBreak => exact Or.inr (Or.inl rfl)
  | invalidEscape => exact Or.inr (Or.inr rfl)
  | escape _ _ inductionHypothesis => exact inductionHypothesis
  | character _ _ _ _ _ inductionHypothesis => exact inductionHypothesis

/-- A string's refusal stands at its opening quote or past it. -/
theorem NextStringFails.after_opening {quote : Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : NextStringFails quote interpolates text opening position refused)
    (opened : opening ≤ position) : opening ≤ refused.position := by
  induction fails with
  | atEnd => exact Nat.le_refl _
  | lineBreak => exact opened
  | invalidEscape => exact opened
  | escape escaped _ inductionHypothesis =>
    exact inductionHypothesis (by have := (escape_begins escaped).2; omega)
  | character _ _ _ _ _ inductionHypothesis => exact inductionHypothesis (by omega)

/-! ## NewspeakNext's multi-line strings -/

theorem LineEnding.first {text : String} {position next : Nat}
    (ending : LineEnding text position next) :
    ∃ character, characterAt text position = some character ∧ isLineBreak character = true := by
  cases ending with
  | carriageReturnLineFeed stands => exact ⟨_, standsAt_head stands, rfl⟩
  | lineFeed first => exact ⟨_, first, rfl⟩
  | carriageReturn first _ => exact ⟨_, first, rfl⟩

theorem LineEnding.breaks {text : String} {position next : Nat}
    (ending : LineEnding text position next) : characterIs text position isLineBreak = true := by
  obtain ⟨_, first, breaks⟩ := ending.first
  rw [characterIs_of first, breaks]

theorem LineEnding.deterministic {text : String} {position stop otherStop : Nat}
    (first : LineEnding text position stop) (second : LineEnding text position otherStop) :
    stop = otherStop := by
  cases first with
  | carriageReturnLineFeed stands =>
    cases second with
    | carriageReturnLineFeed => rfl
    | lineFeed atSecond => cases same_character (standsAt_head stands) atSecond
    | carriageReturn _ alone => rw [stands] at alone; cases alone
  | lineFeed atFirst =>
    cases second with
    | carriageReturnLineFeed stands => cases same_character (standsAt_head stands) atFirst
    | lineFeed => rfl
    | carriageReturn atSecond _ => cases same_character atFirst atSecond
  | carriageReturn atFirst alone =>
    cases second with
    | carriageReturnLineFeed stands => rw [stands] at alone; cases alone
    | lineFeed atSecond => cases same_character atFirst atSecond
    | carriageReturn => rfl

theorem LineEnding.longer {text : String} {position next : Nat}
    (ending : LineEnding text position next) : position < next := by
  cases ending <;> omega

/-- Where one of `spellings` stands first, one of them stands. -/
theorem literals_stand {text : String} {position stop : Nat} :
    ∀ {spellings : List (List Char)},
      Matches text position (.choice (spellings.map .literal)) (some stop) →
      ∃ spelling ∈ spellings, standsAt text position spelling = true
  | [], matched => by cases matched
  | spelling :: others, matched => by
    cases matched with
    | choiceFirst first =>
      cases first with
      | literalStands stands => exact ⟨spelling, List.mem_cons_self .., stands⟩
    | choiceNext _ rest =>
      obtain ⟨found, member, stands⟩ := literals_stand rest
      exact ⟨found, List.mem_cons_of_mem _ member, stands⟩

/-- After an escape's `\` stands a character that is no line break, no
space and no tab: an escape character or the `u` of `\u{…}`. -/
theorem escape_second {text : String} {position next : Nat}
    (escaped : Matches text position (.rule .escape) (some next)) :
    ∃ character, characterAt text (position + 1) = some character ∧
      isLineBreak character = false ∧ isIndentation character = false := by
  cases escaped with
  | rule inner =>
    rw [production_escape] at inner
    cases inner with
    | sequenceStep first rest =>
      cases first with
      | literalStands _ =>
        cases rest with
        | sequenceStep body _ =>
          have single : byteLength ['\\'] = 1 := rfl
          rw [single] at body
          unfold escapeBody at body
          cases body with
          | choiceFirst character =>
            cases character with
            | rule inner =>
              obtain ⟨spelling, member, stands⟩ := literals_stand
                (spellings := [['n'], ['t'], ['r'], ['0'], ['\\'], ['\''], ['"']]) inner
              simp only [List.mem_cons, List.mem_nil_iff, or_false] at member
              rcases member with rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
                exact ⟨_, standsAt_head stands, rfl, rfl⟩
          | choiceNext _ later =>
            cases later with
            | choiceFirst unicode =>
              cases unicode with
              | sequenceStep opening _ =>
                cases opening with
                | literalStands stands => exact ⟨_, standsAt_head stands, rfl, rfl⟩
            | choiceNext _ none => cases none

theorem Continuation.backslash {text : String} {position next : Nat}
    (continued : Continuation text position next) : characterAt text position = some '\\' := by
  cases continued with
  | intro backslash _ _ => exact backslash

theorem Continuation.deterministic {text : String} {position stop otherStop : Nat}
    (first : Continuation text position stop) (second : Continuation text position otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ spaces ending =>
    cases second with
    | intro _ otherSpaces otherEnding =>
      cases spaces.deterministic otherSpaces
      exact ending.deterministic otherEnding

theorem Continuation.longer {text : String} {position next : Nat}
    (continued : Continuation text position next) : position < next := by
  cases continued with
  | intro _ spaces ending =>
    have := spaces.monotone
    have := ending.longer
    omega

theorem escape_not_continuation {text : String} {position next stop : Nat}
    (escaped : Matches text position (.rule .escape) (some next))
    (continued : Continuation text position stop) : False := by
  obtain ⟨_, second, notBreak, notIndentation⟩ := escape_second escaped
  cases continued with
  | intro _ spaces ending =>
    cases spaces with
    | stop _ =>
      obtain ⟨_, atEnding, breaks⟩ := ending.first
      cases same_character second atEnding
      rw [notBreak] at breaks
      cases breaks
    | step atFirst holding _ =>
      cases same_character second atFirst
      rw [notIndentation] at holding
      cases holding

theorem escape_not_ending {text : String} {position next stop : Nat}
    (escaped : Matches text position (.rule .escape) (some next))
    (ending : LineEnding text position stop) : False := by
  obtain ⟨_, atEnding, breaks⟩ := ending.first
  cases same_character (escape_begins escaped).1 atEnding
  cases breaks

theorem LineEnding.not_character {text : String} {position stop : Nat} {character : Char}
    (ending : LineEnding text position stop) (first : characterAt text position = some character)
    (notLineBreak : isLineBreak character = false) : False := by
  obtain ⟨_, atEnding, breaks⟩ := ending.first
  cases same_character first atEnding
  rw [notLineBreak] at breaks
  cases breaks

theorem LineEnding.not_backslash {text : String} {position stop : Nat}
    (ending : LineEnding text position stop) (backslash : characterAt text position = some '\\') :
    False :=
  ending.not_character backslash rfl

theorem LineEnding.not_end {text : String} {position stop : Nat}
    (ending : LineEnding text position stop) (ends : isEnd text position = true) : False := by
  obtain ⟨_, atEnding, _⟩ := ending.first
  rw [isEnd_no_character ends] at atEnding
  cases atEnding

theorem LineEnding.not_closing {text : String} {position stop : Nat}
    (ending : LineEnding text position stop)
    (stands : standsAt text position tripleQuote = true) : False :=
  ending.not_character (standsAt_head stands) rfl

theorem LineRest.deterministic {text : String} {position stop otherStop : Nat}
    (first : LineRest text position stop) (second : LineRest text position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | ending ending =>
    cases second with
    | ending otherEnding => exact ending.deterministic otherEnding
    | continuation continued _ => exact (ending.not_backslash continued.backslash).elim
    | escape escaped _ => exact (escape_not_ending escaped ending).elim
    | character atFirst _ notLineBreak _ _ => exact (ending.not_character atFirst notLineBreak).elim
  | continuation continued _ =>
    cases second with
    | ending otherEnding => exact (otherEnding.not_backslash continued.backslash).elim
    | continuation otherContinued _ => exact continued.deterministic otherContinued
    | escape escaped _ => exact (escape_not_continuation escaped continued).elim
    | character atFirst notBackslash _ _ _ =>
      exact (notBackslash (same_character atFirst continued.backslash)).elim
  | escape escaped _ inductionHypothesis =>
    cases second with
    | ending ending => exact (escape_not_ending escaped ending).elim
    | continuation continued _ => exact (escape_not_continuation escaped continued).elim
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
  | character atFirst notBackslash notLineBreak _ _ inductionHypothesis =>
    cases second with
    | ending ending => exact (ending.not_character atFirst notLineBreak).elim
    | continuation continued _ =>
      exact (notBackslash (same_character atFirst continued.backslash)).elim
    | escape escaped _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem LineRest.not_fails {text : String} {opening position stop : Nat} {refused : Refusal}
    (line : LineRest text position stop) (fails : LineRestFails text opening position refused) :
    False := by
  induction line with
  | ending ending =>
    cases fails with
    | atEnd ends => exact ending.not_end ends
    | closing stands => exact ending.not_closing stands
    | invalidEscape backslash _ _ => exact ending.not_backslash backslash
    | lastContinuation continued _ => exact ending.not_backslash continued.backslash
    | escape escaped _ => exact escape_not_ending escaped ending
    | character atFirst _ notLineBreak _ _ => exact ending.not_character atFirst notLineBreak
  | continuation continued notLast =>
    have backslash := continued.backslash
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ notContinuation _ => exact notContinuation ⟨_, continued⟩
    | lastContinuation otherContinued last =>
      cases continued.deterministic otherContinued
      rw [last] at notLast
      cases notLast
    | escape escaped _ => exact escape_not_continuation escaped continued
    | character atFirst notBackslash _ _ _ => exact notBackslash (same_character atFirst backslash)
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ _ invalid => cases escaped.deterministic invalid
    | lastContinuation continued _ => exact escape_not_continuation escaped continued
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ => exact notBackslash (same_character atFirst backslash)
  | character atFirst notBackslash _ notClosing _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | closing stands => rw [stands] at notClosing; cases notClosing
    | invalidEscape backslash _ _ => exact notBackslash (same_character atFirst backslash)
    | lastContinuation continued _ =>
      exact notBackslash (same_character atFirst continued.backslash)
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem LineRestFails.deterministic {text : String} {opening position : Nat}
    {refused other : Refusal} (first : LineRestFails text opening position refused)
    (second : LineRestFails text opening position other) : refused = other := by
  induction first generalizing other with
  | atEnd ends =>
    cases second with
    | atEnd => rfl
    | closing stands => exact (standsAt_not_end stands ends).elim
    | invalidEscape backslash _ _ => rw [isEnd_no_character ends] at backslash; cases backslash
    | lastContinuation continued _ =>
      have backslash := continued.backslash
      rw [isEnd_no_character ends] at backslash
      cases backslash
    | escape escaped _ =>
      have backslash := (escape_begins escaped).1
      rw [isEnd_no_character ends] at backslash
      cases backslash
    | character atFirst _ _ _ _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
  | closing stands =>
    cases second with
    | atEnd ends => exact (standsAt_not_end stands ends).elim
    | closing => rfl
    | invalidEscape backslash _ _ => cases same_character backslash (standsAt_head stands)
    | lastContinuation continued _ =>
      cases same_character continued.backslash (standsAt_head stands)
    | escape escaped _ => cases same_character (escape_begins escaped).1 (standsAt_head stands)
    | character _ _ _ notClosing _ => rw [stands] at notClosing; cases notClosing
  | invalidEscape backslash notContinuation invalid =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape => rfl
    | lastContinuation continued _ => exact (notContinuation ⟨_, continued⟩).elim
    | escape escaped _ => cases escaped.deterministic invalid
    | character atFirst notBackslash _ _ _ =>
      exact absurd (same_character atFirst backslash) notBackslash
  | lastContinuation continued _ =>
    have backslash := continued.backslash
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ notContinuation _ => exact (notContinuation ⟨_, continued⟩).elim
    | lastContinuation => rfl
    | escape escaped _ => exact (escape_not_continuation escaped continued).elim
    | character atFirst notBackslash _ _ _ =>
      exact absurd (same_character atFirst backslash) notBackslash
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ _ invalid => cases escaped.deterministic invalid
    | lastContinuation continued _ => exact (escape_not_continuation escaped continued).elim
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ =>
      exact absurd (same_character atFirst backslash) notBackslash
  | character atFirst notBackslash _ notClosing _ inductionHypothesis =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | closing stands => rw [stands] at notClosing; cases notClosing
    | invalidEscape backslash _ _ => exact absurd (same_character atFirst backslash) notBackslash
    | lastContinuation continued _ =>
      exact absurd (same_character atFirst continued.backslash) notBackslash
    | escape escaped _ =>
      exact absurd (same_character atFirst (escape_begins escaped).1) notBackslash
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A line's refusal is under a multi-line string's rule, an invalid
escape's or a continuation's. -/
theorem LineRestFails.rule_of {text : String} {opening position : Nat} {refused : Refusal}
    (fails : LineRestFails text opening position refused) :
    refused.rule = .nextStringMultiLine ∨ refused.rule = .nextStringEscapeInvalid ∨
      refused.rule = .nextStringContinuation := by
  induction fails with
  | atEnd => exact Or.inl rfl
  | closing => exact Or.inl rfl
  | invalidEscape => exact Or.inr (Or.inl rfl)
  | lastContinuation => exact Or.inr (Or.inr rfl)
  | escape _ _ inductionHypothesis => exact inductionHypothesis
  | character _ _ _ _ _ inductionHypothesis => exact inductionHypothesis

theorem LineRest.longer {text : String} {position stop : Nat}
    (line : LineRest text position stop) : position < stop := by
  induction line with
  | ending ending => exact ending.longer
  | continuation continued _ => exact continued.longer
  | escape escaped _ inductionHypothesis => have := (escape_begins escaped).2; omega
  | character _ _ _ _ _ inductionHypothesis => omega

/-- Two runs of spaces and tabs that `"""` follows in one text are one. -/
theorem indentation_unique : ∀ {indentation other rest : List Char},
    indentation.all isIndentation = true → other.all isIndentation = true →
    (indentation ++ tripleQuote).isPrefixOf rest = true →
    (other ++ tripleQuote).isPrefixOf rest = true → indentation = other
  | [], [], _, _, _, _, _ => rfl
  | [], character :: _, rest, _, indented, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp [tripleQuote] at prefixed
    | cons head _ =>
      simp only [tripleQuote, List.nil_append, List.isPrefixOf, Bool.and_eq_true,
        beq_iff_eq] at prefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented
      rw [otherPrefixed.1, ← prefixed.1] at indented
      simp [isIndentation] at indented
  | character :: _, [], rest, indented, _, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp [tripleQuote] at otherPrefixed
    | cons head _ =>
      simp only [tripleQuote, List.nil_append, List.isPrefixOf, Bool.and_eq_true,
        beq_iff_eq] at otherPrefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at prefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented
      rw [prefixed.1, ← otherPrefixed.1] at indented
      simp [isIndentation] at indented
  | character :: after, otherCharacter :: otherAfter, rest, indented, otherIndented,
      prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at prefixed
    | cons head tail =>
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at prefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented otherIndented
      obtain ⟨rfl, prefixedTail⟩ := prefixed
      obtain ⟨rfl, otherTail⟩ := otherPrefixed
      rw [indentation_unique indented.2 otherIndented.2 prefixedTail otherTail]

theorem dropWhile_indentation : ∀ {indentation more : List Char},
    indentation.all isIndentation = true →
    (indentation ++ tripleQuote ++ more).dropWhile isIndentation = tripleQuote ++ more
  | [], _, _ => by simp [tripleQuote, isIndentation]
  | character :: after, more, indented => by
    simp only [List.all_cons, Bool.and_eq_true] at indented
    simp only [List.cons_append, List.dropWhile_cons, indented.1, ↓reduceIte]
    exact dropWhile_indentation indented.2

/-- A closing line is one. -/
theorem closesAt_of_closing {text : String} {position : Nat} {indentation : List Char}
    (indented : indentation.all isIndentation = true)
    (closes : standsAt text position (indentation ++ tripleQuote) = true) :
    closesAt text position = true := by
  unfold standsAt at closes
  unfold closesAt
  cases located : restAt text position with
  | none => simp [located] at closes
  | some rest =>
    simp only [located] at closes ⊢
    obtain ⟨more, rfl⟩ := List.isPrefixOf_iff_prefix.mp closes
    rw [dropWhile_indentation indented]
    exact List.isPrefixOf_iff_prefix.mpr (List.prefix_append _ _)

theorem standsAt_unique_indentation {text : String} {position : Nat}
    {indentation other : List Char} (indented : indentation.all isIndentation = true)
    (otherIndented : other.all isIndentation = true)
    (closes : standsAt text position (indentation ++ tripleQuote) = true)
    (otherCloses : standsAt text position (other ++ tripleQuote) = true) : indentation = other := by
  unfold standsAt at closes otherCloses
  cases located : restAt text position with
  | none => simp [located] at closes
  | some rest =>
    simp only [located] at closes otherCloses
    exact indentation_unique indented otherIndented closes otherCloses

theorem MultiLineLines.deterministic {text : String} {position : Nat}
    {starts otherStarts : List Nat} {indentation otherIndentation : List Char}
    {closingStart otherClosingStart : Nat}
    (first : MultiLineLines text position starts indentation closingStart)
    (second : MultiLineLines text position otherStarts otherIndentation otherClosingStart) :
    starts = otherStarts ∧ indentation = otherIndentation ∧ closingStart = otherClosingStart := by
  induction first generalizing otherStarts with
  | closing indented closes =>
    cases second with
    | closing otherIndented otherCloses =>
      exact ⟨rfl, standsAt_unique_indentation indented otherIndented closes otherCloses, rfl⟩
    | line notClosing _ _ => rw [closesAt_of_closing indented closes] at notClosing; cases notClosing
  | line notClosing line _ inductionHypothesis =>
    cases second with
    | closing indented closes => rw [closesAt_of_closing indented closes] at notClosing; cases notClosing
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl, rfl⟩ := inductionHypothesis rest
      exact ⟨rfl, rfl, rfl⟩

theorem MultiLineLines.not_fails {text : String} {opening position : Nat} {starts : List Nat}
    {indentation : List Char} {closingStart : Nat} {refused : Refusal}
    (lines : MultiLineLines text position starts indentation closingStart)
    (fails : MultiLineFails text opening position refused) : False := by
  induction lines with
  | closing indented closes =>
    cases fails with
    | line notClosing _ _ | lineFails notClosing _ =>
      rw [closesAt_of_closing indented closes] at notClosing
      cases notClosing
  | line _ line _ inductionHypothesis =>
    cases fails with
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest
    | lineFails _ lineFails => exact line.not_fails lineFails

theorem MultiLineFails.deterministic {text : String} {opening position : Nat}
    {refused other : Refusal} (first : MultiLineFails text opening position refused)
    (second : MultiLineFails text opening position other) : refused = other := by
  induction first generalizing other with
  | line _ line _ inductionHypothesis =>
    cases second with
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest
    | lineFails _ fails => exact (line.not_fails fails).elim
  | lineFails _ fails =>
    cases second with
    | line _ line _ => exact (line.not_fails fails).elim
    | lineFails _ otherFails => exact fails.deterministic otherFails

theorem MultiLineFails.rule_of {text : String} {opening position : Nat} {refused : Refusal}
    (fails : MultiLineFails text opening position refused) :
    refused.rule = .nextStringMultiLine ∨ refused.rule = .nextStringEscapeInvalid ∨
      refused.rule = .nextStringContinuation := by
  induction fails with
  | line _ _ _ inductionHypothesis => exact inductionHypothesis
  | lineFails _ fails => exact fails.rule_of

theorem MultiLineString.deterministic {text : String} {start stop otherStop : Nat}
    (first : MultiLineString text start stop) (second : MultiLineString text start otherStop) :
    stop = otherStop := by
  cases first with
  | intro _ ending lines _ =>
    cases second with
    | intro _ otherEnding otherLines _ =>
      cases ending.deterministic otherEnding
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      rfl

theorem MultiLineString.not_refused {text : String} {start stop : Nat} {refused : Refusal}
    (string : MultiLineString text start stop) (refusal : MultiLineRefused text start refused) :
    False := by
  cases string with
  | intro _ ending lines indented =>
    cases refusal with
    | noLineBreak _ notBreak => rw [ending.breaks] at notBreak; cases notBreak
    | fails _ otherEnding fails =>
      cases ending.deterministic otherEnding
      exact lines.not_fails fails
    | unindented _ otherEnding otherLines unindented =>
      cases ending.deterministic otherEnding
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      have notIndented := List.find?_some unindented
      have member := List.mem_of_find?_eq_some unindented
      rw [List.all_eq_true] at indented
      simp [indented _ member] at notIndented

theorem MultiLineRefused.deterministic {text : String} {opening : Nat} {refused other : Refusal}
    (first : MultiLineRefused text opening refused) (second : MultiLineRefused text opening other) :
    refused = other := by
  cases first with
  | noLineBreak _ notBreak =>
    cases second with
    | noLineBreak => rfl
    | fails _ ending _ | unindented _ ending _ _ => rw [ending.breaks] at notBreak; cases notBreak
  | fails _ ending fails =>
    cases second with
    | noLineBreak _ notBreak => rw [ending.breaks] at notBreak; cases notBreak
    | fails _ otherEnding otherFails =>
      cases ending.deterministic otherEnding
      exact fails.deterministic otherFails
    | unindented _ otherEnding lines _ =>
      cases ending.deterministic otherEnding
      exact (lines.not_fails fails).elim
  | unindented _ ending lines unindented =>
    cases second with
    | noLineBreak _ notBreak => rw [ending.breaks] at notBreak; cases notBreak
    | fails _ otherEnding fails =>
      cases ending.deterministic otherEnding
      exact (lines.not_fails fails).elim
    | unindented _ otherEnding otherLines otherUnindented =>
      cases ending.deterministic otherEnding
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      rw [unindented] at otherUnindented
      cases otherUnindented
      rfl

/-- A multi-line string's refusal is under its rules or an invalid
escape's. -/
theorem MultiLineRefused.rule_of {text : String} {opening : Nat} {refused : Refusal}
    (refusal : MultiLineRefused text opening refused) :
    refused.rule = .nextStringMultiLine ∨ refused.rule = .nextStringIndentation ∨
      refused.rule = .nextStringEscapeInvalid ∨ refused.rule = .nextStringContinuation := by
  cases refusal with
  | noLineBreak => exact Or.inl rfl
  | fails _ _ fails =>
    rcases fails.rule_of with ruled | ruled | ruled
    · exact Or.inl ruled
    · exact Or.inr (Or.inr (Or.inl ruled))
    · exact Or.inr (Or.inr (Or.inr ruled))
  | unindented => exact Or.inr (Or.inl rfl)

/-- A line's refusal stands at the string's opening `"""` or past it. -/
theorem LineRestFails.after_opening {text : String} {opening position : Nat} {refused : Refusal}
    (fails : LineRestFails text opening position refused) (opened : opening ≤ position) :
    opening ≤ refused.position := by
  induction fails with
  | atEnd => exact Nat.le_refl _
  | closing => exact opened
  | invalidEscape => exact opened
  | lastContinuation => exact opened
  | escape escaped _ inductionHypothesis =>
    exact inductionHypothesis (by have := (escape_begins escaped).2; omega)
  | character _ _ _ _ _ inductionHypothesis => exact inductionHypothesis (by omega)

theorem MultiLineFails.after_opening {text : String} {opening position : Nat} {refused : Refusal}
    (fails : MultiLineFails text opening position refused) (opened : opening ≤ position) :
    opening ≤ refused.position := by
  induction fails with
  | line _ line _ inductionHypothesis => exact inductionHypothesis (by have := line.longer; omega)
  | lineFails _ fails => exact fails.after_opening opened

/-- Every line of a multi-line string begins where its lines do or past
it. -/
theorem MultiLineLines.starts_after {text : String} {position closingStart : Nat}
    {starts : List Nat} {indentation : List Char}
    (lines : MultiLineLines text position starts indentation closingStart) :
    ∀ line ∈ starts, position ≤ line := by
  induction lines with
  | closing => simp
  | line _ line _ inductionHypothesis =>
    intro start member
    rcases List.mem_cons.mp member with rfl | member
    · exact Nat.le_refl _
    · have := inductionHypothesis start member
      have := line.longer
      omega

/-- A multi-line string's refusal stands at its opening `"""` or past
it. -/
theorem MultiLineRefused.after_opening {text : String} {opening : Nat} {refused : Refusal}
    (refusal : MultiLineRefused text opening refused) : opening ≤ refused.position := by
  cases refusal with
  | noLineBreak => exact Nat.le_refl _
  | fails _ ending fails => exact fails.after_opening (by have := ending.longer; omega)
  | unindented _ ending lines unindented =>
    have := lines.starts_after _ (List.mem_of_find?_eq_some unindented)
    have := ending.longer
    simp only
    omega

theorem MultiLineLines.monotone {text : String} {position closingStart : Nat}
    {starts : List Nat} {indentation : List Char}
    (lines : MultiLineLines text position starts indentation closingStart) :
    position ≤ closingStart := by
  induction lines with
  | closing => exact Nat.le_refl _
  | line _ line _ inductionHypothesis => have := line.longer; omega

theorem MultiLineString.longer {text : String} {start stop : Nat}
    (string : MultiLineString text start stop) : start < stop := by
  cases string with
  | intro _ ending lines _ =>
    have := ending.longer
    have := lines.monotone
    omega

/-- Where `"""` stands, the one-line string after its first `"` is the
empty one, never refused. -/
theorem NextStringFails.not_at_tripleQuote {text : String} {opening position : Nat}
    {refused : Refusal} (opens : standsAt text position tripleQuote = true)
    (fails : NextStringFails '"' interpolates text opening (position + 1) refused) : False :=
  (NextStringRest.close (quote := '"') (standsAt_head (standsAt_tail (character := '"') opens))).not_fails
    (by decide) (by decide) fails

theorem MultiLineString.opens {text : String} {start stop : Nat}
    (string : MultiLineString text start stop) : standsAt text start tripleQuote = true := by
  cases string with
  | intro opens _ _ _ => exact opens

theorem MultiLineRefused.opens {text : String} {opening : Nat} {refused : Refusal}
    (refusal : MultiLineRefused text opening refused) :
    standsAt text opening tripleQuote = true := by
  cases refusal with
  | noLineBreak opens _ | fails opens _ _ | unindented opens _ _ _ => exact opens

/-- No one-line string begins where `"""` stands. -/
theorem MultiLineString.not_oneLine {text : String} {start stop : Nat}
    (string : MultiLineString text start stop)
    (notMultiLine : standsAt text start tripleQuote = false) : False := by
  rw [string.opens] at notMultiLine
  cases notMultiLine

theorem MultiLineRefused.not_oneLine {text : String} {opening : Nat} {refused : Refusal}
    (refusal : MultiLineRefused text opening refused)
    (notMultiLine : standsAt text opening tripleQuote = false) : False := by
  rw [refusal.opens] at notMultiLine
  cases notMultiLine

theorem MultiLineString.not_nextFails {text : String} {start stop opening : Nat}
    {refused : Refusal} (string : MultiLineString text start stop)
    (fails : NextStringFails '"' interpolates text opening (start + 1) refused) : False :=
  NextStringFails.not_at_tripleQuote string.opens fails

theorem MultiLineRefused.not_nextFails {text : String} {position opening : Nat}
    {refused other : Refusal} (refusal : MultiLineRefused text position refused)
    (fails : NextStringFails '"' interpolates text opening (position + 1) other) : False :=
  NextStringFails.not_at_tripleQuote refusal.opens fails

/-! ## NewspeakNext's raw strings -/

theorem restAt_of_characterAt {text : String} {position : Nat} {character : Char}
    (first : characterAt text position = some character) :
    ∃ rest, restAt text position = some (character :: rest) := by
  unfold characterAt at first
  cases equation : restAt text position with
  | none => simp [equation] at first
  | some suffix =>
    rw [equation] at first
    cases suffix with
    | nil => simp at first
    | cons head tail =>
      simp at first
      exact ⟨tail, by rw [first]⟩

theorem standsAt_cons {text : String} {position : Nat} {character : Char} {rest : List Char} :
    standsAt text position (character :: rest) =
      (characterAt text position == some character &&
        standsAt text (position + character.utf8Size) rest) := by
  cases stands : standsAt text position (character :: rest)
  · symm
    cases first : characterAt text position with
    | none => simp
    | some other =>
      by_cases same : other = character
      · subst same
        obtain ⟨suffix, equation⟩ := restAt_of_characterAt first
        have stepped := suffixAt_step _ _ _ _ equation
        simp only [standsAt, equation, List.isPrefixOf, beq_self_eq_true, Bool.true_and] at stands
        simp only [beq_self_eq_true, Bool.true_and, standsAt, restAt, stepped]
        exact stands
      · simp [same]
  · rw [standsAt_head stands, standsAt_tail stands]
    simp

theorem byteLength_cons (character : Char) (rest : List Char) :
    byteLength (character :: rest) = character.utf8Size + byteLength rest := by
  simp [byteLength]

theorem byteLength_append (first second : List Char) :
    byteLength (first ++ second) = byteLength first + byteLength second := by
  simp [byteLength]

theorem byteLength_hashSigns (count : Nat) : byteLength (hashSigns count) = count := by
  induction count with
  | zero => rfl
  | succ count inductionHypothesis =>
    simp only [hashSigns, List.replicate_succ, byteLength, List.map_cons, List.sum_cons] at *
    rw [inductionHypothesis]
    have hash : '#'.utf8Size = 1 := rfl
    omega

/-- Where a spelling stands, its first part stands, and its second part
stands past the first. -/
theorem standsAt_append {text : String} :
    ∀ {position : Nat} {first second : List Char},
      standsAt text position (first ++ second) = true →
      standsAt text position first = true ∧
        standsAt text (position + byteLength first) second = true
  | position, [], second, stands => by
    refine ⟨?_, by simpa [byteLength] using stands⟩
    unfold standsAt at stands ⊢
    split at stands <;> simp_all
  | position, character :: more, second, stands => by
    have tail := standsAt_append (standsAt_tail (character := character) stands)
    refine ⟨?_, ?_⟩
    · rw [standsAt_cons]
      simp [standsAt_head stands, tail.1]
    · rw [byteLength_cons, ← Nat.add_assoc]
      exact tail.2

theorem dropWhile_hashSigns (count : Nat) (after : List Char) :
    (hashSigns count ++ '"' :: after).dropWhile (· == '#') = '"' :: after := by
  induction count with
  | zero => simp [hashSigns]
  | succ count inductionHypothesis =>
    simp only [hashSigns, List.replicate_succ, List.cons_append, List.dropWhile_cons,
      beq_self_eq_true, ↓reduceIte] at *
    exact inductionHypothesis

/-- Two runs of `#` that `"` follows in one text are as long. -/
theorem hashSigns_unique : ∀ {count other : Nat} {after otherAfter rest : List Char},
    (hashSigns count ++ '"' :: after).isPrefixOf rest = true →
    (hashSigns other ++ '"' :: otherAfter).isPrefixOf rest = true → count = other
  | 0, 0, _, _, _, _, _ => rfl
  | 0, _ + 1, _, _, rest, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at prefixed
    | cons head _ =>
      simp only [hashSigns, List.replicate, List.nil_append, List.isPrefixOf, Bool.and_eq_true,
        beq_iff_eq] at prefixed
      simp only [hashSigns, List.replicate_succ, List.cons_append, List.isPrefixOf,
        Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      rw [← prefixed.1] at otherPrefixed
      cases otherPrefixed.1
  | _ + 1, 0, _, _, rest, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at otherPrefixed
    | cons head _ =>
      simp only [hashSigns, List.replicate, List.nil_append, List.isPrefixOf, Bool.and_eq_true,
        beq_iff_eq] at otherPrefixed
      simp only [hashSigns, List.replicate_succ, List.cons_append, List.isPrefixOf,
        Bool.and_eq_true, beq_iff_eq] at prefixed
      rw [← otherPrefixed.1] at prefixed
      cases prefixed.1
  | count + 1, other + 1, after, otherAfter, rest, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp [hashSigns] at prefixed
    | cons head tail =>
      simp only [hashSigns, List.replicate_succ, List.cons_append, List.isPrefixOf,
        Bool.and_eq_true, beq_iff_eq] at prefixed otherPrefixed
      rw [hashSigns_unique (count := count) (other := other) prefixed.2 otherPrefixed.2]

/-- Two raw openings that stand at one position have as many `#`s. -/
theorem rawCount_unique {text : String} {position count other : Nat}
    {after otherAfter : List Char}
    (stands : standsAt text position ('r' :: (hashSigns count ++ '"' :: after)) = true)
    (otherStands : standsAt text position ('r' :: (hashSigns other ++ '"' :: otherAfter)) = true) :
    count = other := by
  have tail := standsAt_tail (character := 'r') stands
  have otherTail := standsAt_tail (character := 'r') otherStands
  unfold standsAt at tail otherTail
  split at tail
  · rename_i rest equation
    rw [equation] at otherTail
    exact hashSigns_unique tail otherTail
  · simp at tail

/-- No raw opening between double quotes stands where `r'` does. -/
theorem rawOpening_not_single {text : String} {position count : Nat} {after : List Char}
    (single : standsAt text position ['r', '\''] = true)
    (stands : standsAt text position ('r' :: (hashSigns count ++ '"' :: after)) = true) : False := by
  have quote := standsAt_head (standsAt_tail (character := 'r') single)
  cases count with
  | zero =>
    have second := standsAt_head (standsAt_tail (character := 'r') stands)
    cases same_character quote second
  | succ count =>
    have second := standsAt_head (standsAt_tail (character := 'r') stands)
    cases same_character quote second

theorem rawOpening_stands {text : String} {position count : Nat}
    (opens : standsAt text position (rawOpening count) = true) :
    standsAt text position ('r' :: (hashSigns count ++ '"' :: [])) = true := opens

theorem rawMultiLineOpening_stands {text : String} {position count : Nat}
    (opens : standsAt text position (rawMultiLineOpening count) = true) :
    standsAt text position ('r' :: (hashSigns count ++ '"' :: ['"', '"'])) = true := opens

/-- Past a raw opening's `r` and `#`s stands what follows them. -/
theorem rawOpening_after {text : String} {position count : Nat} {after : List Char}
    (stands : standsAt text position ('r' :: (hashSigns count ++ after)) = true) :
    standsAt text (position + 1 + count) after = true := by
  have split := (standsAt_append (first := 'r' :: hashSigns count) stands).2
  have single : 'r'.utf8Size = 1 := rfl
  rwa [byteLength_cons, byteLength_hashSigns, single, ← Nat.add_assoc] at split

/-- After a multi-line raw string's `r` and `#`s stands `"""`. -/
theorem rawMultiLineOpening_triple {text : String} {position count : Nat}
    (opens : standsAt text position (rawMultiLineOpening count) = true) :
    standsAt text (position + 1 + count) tripleQuote = true :=
  rawOpening_after opens

theorem rawPrefixOf_stands {characters : List Char} {count : Nat} {after : List Char}
    (prefixed : ('r' :: (hashSigns count ++ '"' :: after)).isPrefixOf characters = true) :
    rawPrefixOf characters = true := by
  obtain ⟨more, rfl⟩ := List.isPrefixOf_iff_prefix.mp prefixed
  simp only [List.cons_append, rawPrefixOf, List.append_assoc]
  rw [dropWhile_hashSigns]
  simp

theorem rawPrefixAt_of_opening {text : String} {position count : Nat} {after : List Char}
    (stands : standsAt text position ('r' :: (hashSigns count ++ '"' :: after)) = true) :
    rawPrefixAt text position = true := by
  unfold standsAt at stands
  unfold rawPrefixAt
  split at stands
  · rename_i rest equation
    rw [equation]
    exact rawPrefixOf_stands stands
  · simp at stands

theorem rawPrefixAt_of_single {text : String} {position : Nat}
    (stands : standsAt text position ['r', '\''] = true) : rawPrefixAt text position = true := by
  unfold standsAt at stands
  unfold rawPrefixAt
  split at stands
  · rename_i rest equation
    rw [equation]
    obtain ⟨more, rfl⟩ := List.isPrefixOf_iff_prefix.mp stands
    simp [rawPrefixOf]
  · simp at stands

/-- Where a raw string's prefix stands, `r` stands, and after it a `'`,
a `#` or a `"`. -/
theorem rawPrefixAt_characters {text : String} {position : Nat}
    (raw : rawPrefixAt text position = true) :
    characterAt text position = some 'r' ∧ ∃ character,
      characterAt text (position + 1) = some character ∧
        (character = '\'' ∨ character = '#' ∨ character = '"') := by
  unfold rawPrefixAt at raw
  split at raw
  · rename_i rest equation
    cases rest with
    | nil => simp [rawPrefixOf] at raw
    | cons first after =>
      by_cases isR : first = 'r'
      · subst isR
        have atR : characterAt text position = some 'r' := by simp [characterAt, equation]
        refine ⟨atR, ?_⟩
        have stepped : restAt text (position + 1) = some after :=
          suffixAt_step _ _ _ _ equation
        have head : ∀ character, after.head? = some character →
            characterAt text (position + 1) = some character := by
          intro character found
          simp [characterAt, stepped, found]
        simp only [rawPrefixOf, Bool.or_eq_true, beq_iff_eq] at raw
        rcases raw with quote | quote
        · exact ⟨_, head _ quote, Or.inl rfl⟩
        · cases after with
          | nil => simp at quote
          | cons second more =>
            refine ⟨second, head _ rfl, ?_⟩
            by_cases hash : second = '#'
            · exact Or.inr (Or.inl hash)
            · simp [hash] at quote
              exact Or.inr (Or.inr quote)
      · simp [rawPrefixOf, isR] at raw
  · cases raw

/-- An identifier that begins with a raw string's prefix is the `r`
alone. -/
theorem Identifier.at_raw {text : String} {start stop : Nat}
    (raw : rawPrefixAt text start = true) (name : Identifier text start stop) :
    stop = start + 1 := by
  obtain ⟨atR, character, second, quoted⟩ := rawPrefixAt_characters raw
  cases name with
  | intro atFirst _ rest =>
    cases same_character atFirst atR
    have stops : Run text isIdentifierPart (start + 1) (start + 1) :=
      Run.stop (by
        rw [characterIs_of second]
        rcases quoted with rfl | rfl | rfl <;> rfl)
    exact Run.deterministic rest stops

theorem Keyword.not_at_raw {text : String} {start stop : Nat}
    (raw : rawPrefixAt text start = true) (keyword : Keyword text start stop) : False := by
  obtain ⟨_, character, second, quoted⟩ := rawPrefixAt_characters raw
  cases keyword with
  | intro name colon _ =>
    cases name.at_raw raw
    cases same_character second colon
    rcases quoted with quoted | quoted | quoted <;> cases quoted

theorem SetterKeyword.not_at_raw {text : String} {start stop : Nat}
    (raw : rawPrefixAt text start = true) (keyword : SetterKeyword text start stop) : False := by
  obtain ⟨_, character, second, quoted⟩ := rawPrefixAt_characters raw
  cases keyword with
  | intro name colons _ =>
    cases name.at_raw raw
    cases same_character second (standsAt_head colons)
    rcases quoted with quoted | quoted | quoted <;> cases quoted

theorem RawRest.deterministic {quote : Char} {more : List Char} {text : String}
    {position stop otherStop : Nat}
    (first : RawRest (quote :: more) text position stop)
    (second : RawRest (quote :: more) text position otherStop) : stop = otherStop := by
  induction first generalizing otherStop with
  | close closes =>
    cases second with
    | close => rfl
    | character _ _ notClosing _ => rw [closes] at notClosing; cases notClosing
  | character atFirst _ notClosing _ inductionHypothesis =>
    cases second with
    | close closes => rw [closes] at notClosing; cases notClosing
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawRest.not_fails {quote : Char} {more : List Char} {text : String}
    {opening position stop : Nat} {refused : Refusal} (notBreak : isLineBreak quote = false)
    (string : RawRest (quote :: more) text position stop)
    (fails : RawFails (quote :: more) text opening position refused) : False := by
  induction string with
  | close closes =>
    cases fails with
    | atEnd ends => exact standsAt_not_end closes ends
    | lineBreak atFirst breaks =>
      cases same_character atFirst (standsAt_head closes)
      rw [notBreak] at breaks
      cases breaks
    | character _ _ notClosing _ => rw [closes] at notClosing; cases notClosing
  | character atFirst notLineBreak _ _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak atSecond breaks =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawFails.deterministic {quote : Char} {more : List Char} {text : String}
    {opening position : Nat} {refused other : Refusal}
    (first : RawFails (quote :: more) text opening position refused)
    (second : RawFails (quote :: more) text opening position other) : refused = other := by
  induction first generalizing other with
  | atEnd ends =>
    cases second with
    | atEnd => rfl
    | lineBreak atFirst _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | character atFirst _ _ _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
  | lineBreak atFirst breaks =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak => rfl
    | character atSecond notLineBreak _ _ =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
  | character atFirst notLineBreak _ _ inductionHypothesis =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak atSecond breaks =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawFails.rule_of {closing : List Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : RawFails closing text opening position refused) :
    refused.rule = .nextStringRaw ∨ refused.rule = .nextStringOneLine := by
  induction fails with
  | atEnd => exact Or.inl rfl
  | lineBreak => exact Or.inr rfl
  | character _ _ _ _ inductionHypothesis => exact inductionHypothesis

theorem RawFails.after_opening {closing : List Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : RawFails closing text opening position refused)
    (opened : opening ≤ position) : opening ≤ refused.position := by
  induction fails with
  | atEnd => exact Nat.le_refl _
  | lineBreak => exact opened
  | character _ _ _ _ inductionHypothesis => exact inductionHypothesis (by omega)

theorem RawRest.longer {quote : Char} {more : List Char} {text : String} {position stop : Nat}
    (string : RawRest (quote :: more) text position stop) : position < stop := by
  induction string with
  | close =>
    rw [byteLength_cons]
    have := Char.utf8Size_pos quote
    omega
  | character _ _ _ _ inductionHypothesis => omega

theorem RawLineRest.deterministic {quote : Char} {more : List Char} {text : String}
    {position stop otherStop : Nat}
    (first : RawLineRest (quote :: more) text position stop)
    (second : RawLineRest (quote :: more) text position otherStop) : stop = otherStop := by
  induction first generalizing otherStop with
  | ending ending =>
    cases second with
    | ending otherEnding => exact ending.deterministic otherEnding
    | character atFirst notLineBreak _ _ => exact (ending.not_character atFirst notLineBreak).elim
  | character atFirst notLineBreak _ _ inductionHypothesis =>
    cases second with
    | ending ending => exact (ending.not_character atFirst notLineBreak).elim
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawLineRest.not_fails {quote : Char} {more : List Char} {text : String}
    {opening position stop : Nat} {refused : Refusal} (notBreak : isLineBreak quote = false)
    (line : RawLineRest (quote :: more) text position stop)
    (fails : RawLineRestFails (quote :: more) text opening position refused) : False := by
  induction line with
  | ending ending =>
    cases fails with
    | atEnd ends => exact ending.not_end ends
    | closing stands => exact ending.not_character (standsAt_head stands) notBreak
    | character atFirst notLineBreak _ _ => exact ending.not_character atFirst notLineBreak
  | character atFirst _ notClosing _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | closing stands => rw [stands] at notClosing; cases notClosing
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawLineRestFails.deterministic {quote : Char} {more : List Char} {text : String}
    {opening position : Nat} {refused other : Refusal}
    (first : RawLineRestFails (quote :: more) text opening position refused)
    (second : RawLineRestFails (quote :: more) text opening position other) :
    refused = other := by
  induction first generalizing other with
  | atEnd ends =>
    cases second with
    | atEnd => rfl
    | closing stands => exact (standsAt_not_end stands ends).elim
    | character atFirst _ _ _ => rw [isEnd_no_character ends] at atFirst; cases atFirst
  | closing stands =>
    cases second with
    | atEnd ends => exact (standsAt_not_end stands ends).elim
    | closing => rfl
    | character _ _ notClosing _ => rw [stands] at notClosing; cases notClosing
  | character atFirst _ notClosing _ inductionHypothesis =>
    cases second with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | closing stands => rw [stands] at notClosing; cases notClosing
    | character atSecond _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem RawLineRestFails.rule_of {closing : List Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : RawLineRestFails closing text opening position refused) :
    refused.rule = .nextStringRawMultiLine := by
  induction fails with
  | atEnd => rfl
  | closing => rfl
  | character _ _ _ _ inductionHypothesis => exact inductionHypothesis

theorem RawLineRestFails.after_opening {closing : List Char} {text : String}
    {opening position : Nat} {refused : Refusal}
    (fails : RawLineRestFails closing text opening position refused)
    (opened : opening ≤ position) : opening ≤ refused.position := by
  induction fails with
  | atEnd => exact Nat.le_refl _
  | closing => exact opened
  | character _ _ _ _ inductionHypothesis => exact inductionHypothesis (by omega)

theorem RawLineRest.longer {closing : List Char} {text : String} {position stop : Nat}
    (line : RawLineRest closing text position stop) : position < stop := by
  induction line with
  | ending ending => exact ending.longer
  | character _ _ _ _ inductionHypothesis => omega

/-- Two runs of spaces and tabs that a closing delimiter follows in one
text are one, the delimiter beginning with no space and no tab. -/
theorem indentation_unique_before {quote : Char} {more : List Char}
    (notIndentation : isIndentation quote = false) :
    ∀ {indentation other rest : List Char},
    indentation.all isIndentation = true → other.all isIndentation = true →
    (indentation ++ quote :: more).isPrefixOf rest = true →
    (other ++ quote :: more).isPrefixOf rest = true → indentation = other
  | [], [], _, _, _, _, _ => rfl
  | [], character :: _, rest, _, indented, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at prefixed
    | cons head _ =>
      simp only [List.nil_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at prefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented
      rw [otherPrefixed.1, ← prefixed.1, notIndentation] at indented
      cases indented.1
  | character :: _, [], rest, indented, _, prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at otherPrefixed
    | cons head _ =>
      simp only [List.nil_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at prefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented
      rw [prefixed.1, ← otherPrefixed.1, notIndentation] at indented
      cases indented.1
  | character :: after, otherCharacter :: otherAfter, rest, indented, otherIndented,
      prefixed, otherPrefixed => by
    cases rest with
    | nil => simp at prefixed
    | cons head tail =>
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at prefixed
      simp only [List.cons_append, List.isPrefixOf, Bool.and_eq_true, beq_iff_eq] at otherPrefixed
      simp only [List.all_cons, Bool.and_eq_true] at indented otherIndented
      obtain ⟨rfl, prefixedTail⟩ := prefixed
      obtain ⟨rfl, otherTail⟩ := otherPrefixed
      rw [indentation_unique_before notIndentation indented.2 otherIndented.2 prefixedTail
        otherTail]

theorem dropWhile_indentation_before {quote : Char} {more after : List Char}
    (notIndentation : isIndentation quote = false) :
    ∀ {indentation : List Char}, indentation.all isIndentation = true →
    (indentation ++ quote :: more ++ after).dropWhile isIndentation = quote :: more ++ after
  | [], _ => by simp [notIndentation]
  | character :: rest, indented => by
    simp only [List.all_cons, Bool.and_eq_true] at indented
    simp only [List.cons_append, List.dropWhile_cons, indented.1, ↓reduceIte]
    exact dropWhile_indentation_before notIndentation indented.2

theorem rawClosesAt_of_closing {quote : Char} {more : List Char} {text : String}
    {position : Nat} {indentation : List Char} (notIndentation : isIndentation quote = false)
    (indented : indentation.all isIndentation = true)
    (closes : standsAt text position (indentation ++ quote :: more) = true) :
    rawClosesAt (quote :: more) text position = true := by
  unfold standsAt at closes
  unfold rawClosesAt
  cases located : restAt text position with
  | none => simp [located] at closes
  | some rest =>
    simp only [located] at closes ⊢
    obtain ⟨after, rfl⟩ := List.isPrefixOf_iff_prefix.mp closes
    rw [dropWhile_indentation_before notIndentation indented]
    exact List.isPrefixOf_iff_prefix.mpr (List.prefix_append _ _)

theorem RawLines.deterministic {quote : Char} {more : List Char} {text : String}
    {position : Nat} {starts otherStarts : List Nat} {indentation otherIndentation : List Char}
    {closingStart otherClosingStart : Nat} (notIndentation : isIndentation quote = false)
    (first : RawLines (quote :: more) text position starts indentation closingStart)
    (second : RawLines (quote :: more) text position otherStarts otherIndentation
      otherClosingStart) :
    starts = otherStarts ∧ indentation = otherIndentation ∧ closingStart = otherClosingStart := by
  induction first generalizing otherStarts with
  | closing indented closes =>
    cases second with
    | closing otherIndented otherCloses =>
      refine ⟨rfl, ?_, rfl⟩
      unfold standsAt at closes otherCloses
      split at closes
      · rename_i rest equation
        rw [equation] at otherCloses
        exact indentation_unique_before notIndentation indented otherIndented closes otherCloses
      · simp at closes
    | line notClosing _ _ =>
      rw [rawClosesAt_of_closing notIndentation indented closes] at notClosing
      cases notClosing
  | line notClosing line _ inductionHypothesis =>
    cases second with
    | closing indented closes =>
      rw [rawClosesAt_of_closing notIndentation indented closes] at notClosing
      cases notClosing
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl, rfl⟩ := inductionHypothesis rest
      exact ⟨rfl, rfl, rfl⟩

theorem RawLines.not_fails {quote : Char} {more : List Char} {text : String}
    {opening position : Nat} {starts : List Nat} {indentation : List Char} {closingStart : Nat}
    {refused : Refusal} (notBreak : isLineBreak quote = false)
    (notIndentation : isIndentation quote = false)
    (lines : RawLines (quote :: more) text position starts indentation closingStart)
    (fails : RawLinesFail (quote :: more) text opening position refused) : False := by
  induction lines with
  | closing indented closes =>
    cases fails with
    | line notClosing _ _ =>
      rw [rawClosesAt_of_closing notIndentation indented closes] at notClosing
      cases notClosing
    | lineFails notClosing _ =>
      rw [rawClosesAt_of_closing notIndentation indented closes] at notClosing
      cases notClosing
  | line _ line _ inductionHypothesis =>
    cases fails with
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest
    | lineFails _ lineFails => exact line.not_fails notBreak lineFails

theorem RawLinesFail.deterministic {quote : Char} {more : List Char} {text : String}
    {opening position : Nat} {refused other : Refusal} (notBreak : isLineBreak quote = false)
    (first : RawLinesFail (quote :: more) text opening position refused)
    (second : RawLinesFail (quote :: more) text opening position other) : refused = other := by
  induction first generalizing other with
  | line _ line _ inductionHypothesis =>
    cases second with
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest
    | lineFails _ fails => exact (line.not_fails notBreak fails).elim
  | lineFails _ fails =>
    cases second with
    | line _ line _ => exact (line.not_fails notBreak fails).elim
    | lineFails _ otherFails => exact fails.deterministic otherFails

theorem RawLinesFail.rule_of {closing : List Char} {text : String} {opening position : Nat}
    {refused : Refusal} (fails : RawLinesFail closing text opening position refused) :
    refused.rule = .nextStringRawMultiLine := by
  induction fails with
  | line _ _ _ inductionHypothesis => exact inductionHypothesis
  | lineFails _ fails => exact fails.rule_of

theorem RawLinesFail.after_opening {closing : List Char} {text : String}
    {opening position : Nat} {refused : Refusal}
    (fails : RawLinesFail closing text opening position refused) (opened : opening ≤ position) :
    opening ≤ refused.position := by
  induction fails with
  | line _ line _ inductionHypothesis => exact inductionHypothesis (by have := line.longer; omega)
  | lineFails _ fails => exact fails.after_opening opened

theorem RawLines.starts_after {closing : List Char} {text : String} {position closingStart : Nat}
    {starts : List Nat} {indentation : List Char}
    (lines : RawLines closing text position starts indentation closingStart) :
    ∀ line ∈ starts, position ≤ line := by
  induction lines with
  | closing => simp
  | line _ line _ inductionHypothesis =>
    intro start member
    rcases List.mem_cons.mp member with rfl | member
    · exact Nat.le_refl _
    · have := inductionHypothesis start member
      have := line.longer
      omega

theorem RawLines.monotone {closing : List Char} {text : String} {position closingStart : Nat}
    {starts : List Nat} {indentation : List Char}
    (lines : RawLines closing text position starts indentation closingStart) :
    position ≤ closingStart := by
  induction lines with
  | closing => exact Nat.le_refl _
  | line _ line _ inductionHypothesis => have := line.longer; omega

/-- A multi-line raw string's closing delimiter begins with a `"`. -/
theorem rawClosing_eq (count : Nat) :
    rawClosing count = '"' :: ('"' :: '"' :: hashSigns count) := rfl

theorem RawString.deterministic {text : String} {start stop otherStop : Nat}
    (first : RawString text start stop) (second : RawString text start otherStop) :
    stop = otherStop := by
  cases first with
  | single opens rest =>
    cases second with
    | single _ otherRest => exact rest.deterministic otherRest
    | double otherOpens _ _ => exact (rawOpening_not_single opens otherOpens).elim
  | double opens _ rest =>
    cases second with
    | single otherOpens _ => exact (rawOpening_not_single otherOpens opens).elim
    | double otherOpens _ otherRest =>
      cases rawCount_unique (rawOpening_stands opens) (rawOpening_stands otherOpens)
      exact rest.deterministic otherRest

theorem RawMultiLineString.deterministic {text : String} {start stop otherStop : Nat}
    (first : RawMultiLineString text start stop)
    (second : RawMultiLineString text start otherStop) : stop = otherStop := by
  cases first with
  | intro opens ending lines _ =>
    cases second with
    | intro otherOpens otherEnding otherLines _ =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at lines otherLines
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic rfl otherLines
      rfl

/-- No one-line raw string begins where a multi-line raw string's
opening stands. -/
theorem RawString.not_multiLine {text : String} {start stop count : Nat}
    (string : RawString text start stop)
    (opens : standsAt text start (rawMultiLineOpening count) = true) : False := by
  cases string with
  | single single _ => exact rawOpening_not_single single (rawMultiLineOpening_stands opens)
  | double otherOpens notMultiLine _ =>
    cases rawCount_unique (rawOpening_stands otherOpens) (rawMultiLineOpening_stands opens)
    rw [rawMultiLineOpening_triple opens] at notMultiLine
    cases notMultiLine

theorem RawMultiLineString.opens {text : String} {start stop : Nat}
    (string : RawMultiLineString text start stop) :
    ∃ count, standsAt text start (rawMultiLineOpening count) = true := by
  cases string with
  | intro opens _ _ _ => exact ⟨_, opens⟩

theorem RawString.not_multiLineString {text : String} {start stop otherStop : Nat}
    (string : RawString text start stop) (multiLine : RawMultiLineString text start otherStop) :
    False := by
  obtain ⟨_, opens⟩ := multiLine.opens
  exact string.not_multiLine opens

theorem RawString.not_refused {text : String} {start stop : Nat} {refused : Refusal}
    (string : RawString text start stop) (refusal : RawRefused text start refused) : False := by
  cases refusal with
  | single opens fails =>
    cases string with
    | single _ rest => exact rest.not_fails rfl fails
    | double otherOpens _ _ => exact rawOpening_not_single opens otherOpens
  | double opens _ fails =>
    cases string with
    | single otherOpens _ => exact rawOpening_not_single otherOpens opens
    | double otherOpens _ rest =>
      cases rawCount_unique (rawOpening_stands opens) (rawOpening_stands otherOpens)
      exact rest.not_fails rfl fails
  | noLineBreak opens _ => exact string.not_multiLine opens
  | fails opens _ _ => exact string.not_multiLine opens
  | unindented opens _ _ _ => exact string.not_multiLine opens

/-- Where a multi-line raw string's opening stands, no one-line raw
string's does. -/
theorem rawMultiLine_not_oneLine {text : String} {start count other : Nat}
    (opens : standsAt text start (rawMultiLineOpening count) = true)
    (otherOpens : standsAt text start (rawOpening other) = true)
    (notMultiLine : standsAt text (start + 1 + other) tripleQuote = false) : False := by
  cases rawCount_unique (rawOpening_stands otherOpens) (rawMultiLineOpening_stands opens)
  rw [rawMultiLineOpening_triple opens] at notMultiLine
  cases notMultiLine

theorem RawMultiLineString.not_refused {text : String} {start stop : Nat} {refused : Refusal}
    (string : RawMultiLineString text start stop) (refusal : RawRefused text start refused) :
    False := by
  cases string with
  | intro opens ending lines indented =>
    rw [rawClosing_eq] at lines
    cases refusal with
    | single otherOpens _ => exact rawOpening_not_single otherOpens (rawMultiLineOpening_stands opens)
    | double otherOpens notMultiLine _ => exact rawMultiLine_not_oneLine opens otherOpens notMultiLine
    | noLineBreak otherOpens notBreak =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      rw [ending.breaks] at notBreak
      cases notBreak
    | fails otherOpens otherEnding fails =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at fails
      exact lines.not_fails rfl rfl fails
    | unindented otherOpens otherEnding otherLines unindented =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at otherLines
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic rfl otherLines
      have notIndented := List.find?_some unindented
      have member := List.mem_of_find?_eq_some unindented
      rw [List.all_eq_true] at indented
      simp [indented _ member] at notIndented

theorem RawRefused.deterministic {text : String} {opening : Nat} {refused other : Refusal}
    (first : RawRefused text opening refused) (second : RawRefused text opening other) :
    refused = other := by
  cases first with
  | single opens fails =>
    cases second with
    | single _ otherFails => exact fails.deterministic otherFails
    | double otherOpens _ _ => exact (rawOpening_not_single opens otherOpens).elim
    | noLineBreak otherOpens _ =>
      exact (rawOpening_not_single opens (rawMultiLineOpening_stands otherOpens)).elim
    | fails otherOpens _ _ =>
      exact (rawOpening_not_single opens (rawMultiLineOpening_stands otherOpens)).elim
    | unindented otherOpens _ _ _ =>
      exact (rawOpening_not_single opens (rawMultiLineOpening_stands otherOpens)).elim
  | double opens notMultiLine fails =>
    cases second with
    | single otherOpens _ => exact (rawOpening_not_single otherOpens opens).elim
    | double otherOpens _ otherFails =>
      cases rawCount_unique (rawOpening_stands opens) (rawOpening_stands otherOpens)
      exact fails.deterministic otherFails
    | noLineBreak otherOpens _ => exact (rawMultiLine_not_oneLine otherOpens opens notMultiLine).elim
    | fails otherOpens _ _ => exact (rawMultiLine_not_oneLine otherOpens opens notMultiLine).elim
    | unindented otherOpens _ _ _ =>
      exact (rawMultiLine_not_oneLine otherOpens opens notMultiLine).elim
  | noLineBreak opens notBreak =>
    cases second with
    | single otherOpens _ =>
      exact (rawOpening_not_single otherOpens (rawMultiLineOpening_stands opens)).elim
    | double otherOpens notMultiLine _ =>
      exact (rawMultiLine_not_oneLine opens otherOpens notMultiLine).elim
    | noLineBreak => rfl
    | fails otherOpens ending _ =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      rw [ending.breaks] at notBreak
      cases notBreak
    | unindented otherOpens ending _ _ =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      rw [ending.breaks] at notBreak
      cases notBreak
  | fails opens ending fails =>
    rw [rawClosing_eq] at fails
    cases second with
    | single otherOpens _ =>
      exact (rawOpening_not_single otherOpens (rawMultiLineOpening_stands opens)).elim
    | double otherOpens notMultiLine _ =>
      exact (rawMultiLine_not_oneLine opens otherOpens notMultiLine).elim
    | noLineBreak otherOpens notBreak =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      rw [ending.breaks] at notBreak
      cases notBreak
    | fails otherOpens otherEnding otherFails =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at otherFails
      exact fails.deterministic rfl otherFails
    | unindented otherOpens otherEnding lines _ =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at lines
      exact (lines.not_fails rfl rfl fails).elim
  | unindented opens ending lines unindented =>
    rw [rawClosing_eq] at lines
    cases second with
    | single otherOpens _ =>
      exact (rawOpening_not_single otherOpens (rawMultiLineOpening_stands opens)).elim
    | double otherOpens notMultiLine _ =>
      exact (rawMultiLine_not_oneLine opens otherOpens notMultiLine).elim
    | noLineBreak otherOpens notBreak =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      rw [ending.breaks] at notBreak
      cases notBreak
    | fails otherOpens otherEnding fails =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at fails
      exact (lines.not_fails rfl rfl fails).elim
    | unindented otherOpens otherEnding otherLines otherUnindented =>
      cases rawCount_unique (rawMultiLineOpening_stands opens)
        (rawMultiLineOpening_stands otherOpens)
      cases ending.deterministic otherEnding
      rw [rawClosing_eq] at otherLines
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic rfl otherLines
      rw [unindented] at otherUnindented
      cases otherUnindented
      rfl

/-- A raw string's refusal is under its rules, a one-line string's or
the indentation's. -/
theorem RawRefused.rule_of {text : String} {opening : Nat} {refused : Refusal}
    (refusal : RawRefused text opening refused) :
    refused.rule = .nextStringRaw ∨ refused.rule = .nextStringOneLine ∨
      refused.rule = .nextStringRawMultiLine ∨ refused.rule = .nextStringIndentation := by
  cases refusal with
  | single _ fails =>
    rcases fails.rule_of with ruled | ruled
    · exact Or.inl ruled
    · exact Or.inr (Or.inl ruled)
  | double _ _ fails =>
    rcases fails.rule_of with ruled | ruled
    · exact Or.inl ruled
    · exact Or.inr (Or.inl ruled)
  | noLineBreak => exact Or.inr (Or.inr (Or.inl rfl))
  | fails _ _ fails => exact Or.inr (Or.inr (Or.inl fails.rule_of))
  | unindented => exact Or.inr (Or.inr (Or.inr rfl))

/-- A raw string's refusal stands at its `r` or past it. -/
theorem RawRefused.after_opening {text : String} {opening : Nat} {refused : Refusal}
    (refusal : RawRefused text opening refused) : opening ≤ refused.position := by
  cases refusal with
  | single _ fails => exact fails.after_opening (by omega)
  | double _ _ fails => exact fails.after_opening (by omega)
  | noLineBreak => exact Nat.le_refl _
  | fails _ ending fails => exact fails.after_opening (by have := ending.longer; omega)
  | unindented _ ending lines unindented =>
    have := lines.starts_after _ (List.mem_of_find?_eq_some unindented)
    have := ending.longer
    simp only
    omega

theorem RawString.longer {text : String} {start stop : Nat} (string : RawString text start stop) :
    start < stop := by
  cases string with
  | single _ rest => have := rest.longer; omega
  | double _ _ rest => have := rest.longer; omega

theorem RawMultiLineString.longer {text : String} {start stop : Nat}
    (string : RawMultiLineString text start stop) : start < stop := by
  cases string with
  | intro _ ending lines _ =>
    have := ending.longer
    have := lines.monotone
    omega

theorem RawString.prefix_at {text : String} {start stop : Nat}
    (string : RawString text start stop) : rawPrefixAt text start = true := by
  cases string with
  | single opens _ => exact rawPrefixAt_of_single opens
  | double opens _ _ => exact rawPrefixAt_of_opening (rawOpening_stands opens)

theorem RawMultiLineString.prefix_at {text : String} {start stop : Nat}
    (string : RawMultiLineString text start stop) : rawPrefixAt text start = true := by
  cases string with
  | intro opens _ _ _ => exact rawPrefixAt_of_opening (rawMultiLineOpening_stands opens)

theorem RawRefused.prefix_at {text : String} {opening : Nat} {refused : Refusal}
    (refusal : RawRefused text opening refused) : rawPrefixAt text opening = true := by
  cases refusal with
  | single opens _ => exact rawPrefixAt_of_single opens
  | double opens _ _ => exact rawPrefixAt_of_opening (rawOpening_stands opens)
  | noLineBreak opens _ => exact rawPrefixAt_of_opening (rawMultiLineOpening_stands opens)
  | fails opens _ _ => exact rawPrefixAt_of_opening (rawMultiLineOpening_stands opens)
  | unindented opens _ _ _ => exact rawPrefixAt_of_opening (rawMultiLineOpening_stands opens)

/-! ## Candidates -/

/-- The characters a token of `kind` may begin with: what tells two
candidates at one position apart. -/
def tokenStart : TokenKind → Char → Bool
  | .identifier | .keyword | .setterKeyword | .classWord | .publicWord | .protectedWord
  | .privateWord => isIdentifierStart
  | .binarySelector => startsBinarySelector
  | .leftParenthesis => (· == '(')
  | .rightParenthesis => (· == ')')
  | .leftBracket => (· == '[')
  | .rightBracket => (· == ']')
  | .leftBrace => (· == '{')
  | .rightBrace => (· == '}')
  | .caret => (· == '^')
  | .dot => (· == '.')
  | .semicolon => (· == ';')
  | .colon | .colonColonEquals => (· == ':')
  | .bar | .doubleBar => (· == '|')
  | .equals => (· == '=')
  | .lessThan | .mixinOperator | .eventualSendOperator => (· == '<')
  | .greaterThan => (· == '>')
  | .decimalNumber | .radixNumber => isDigit
  | .singleQuotedString => (· == '\'')
  | .doubleQuotedString => (· == '"')
  | .symbol => (· == '#')
  | .endOfInput => fun _ => false
  | .stringHead => fun character => character == '\'' || character == '"'
  | .stringMiddle | .stringTail => (· == ')')

/-- The characters a piece may begin with. -/
def pieceStart : Piece → Char → Bool
  | .whitespace _ _ => isWhitespace
  | .comment _ _ _ => fun character => character == '(' || character == '/'
  | .token token => tokenStart token.kind

theorem tokenStart_wordKind (text : String) (start stop : Nat) :
    tokenStart (wordKind text start stop) = isIdentifierStart := by
  unfold wordKind wordToken wordsWithTokens
  generalize String.ofList _ = word
  simp only [List.find?]
  split <;> (try split) <;> (try split) <;> (try split) <;> rfl

/-- The rows of the punctuation list, as alternatives. -/
theorem punctuation_rows {spelling : String} {kind : TokenKind}
    (listed : (spelling, kind) ∈ punctuation) :
    spelling = "(" ∧ kind = .leftParenthesis ∨ spelling = ")" ∧ kind = .rightParenthesis ∨
    spelling = "[" ∧ kind = .leftBracket ∨ spelling = "]" ∧ kind = .rightBracket ∨
    spelling = "{" ∧ kind = .leftBrace ∨ spelling = "}" ∧ kind = .rightBrace ∨
    spelling = "^" ∧ kind = .caret ∨ spelling = "." ∧ kind = .dot ∨
    spelling = ";" ∧ kind = .semicolon ∨ spelling = ":" ∧ kind = .colon ∨
    spelling = "|" ∧ kind = .bar ∨ spelling = "||" ∧ kind = .doubleBar ∨
    spelling = "=" ∧ kind = .equals ∨ spelling = "<" ∧ kind = .lessThan ∨
    spelling = ">" ∧ kind = .greaterThan ∨ spelling = "::=" ∧ kind = .colonColonEquals ∨
    spelling = "<:" ∧ kind = .mixinOperator ∨ spelling = "<-:" ∧ kind = .eventualSendOperator := by
  simpa [punctuation] using listed

/-- Splits a membership of the punctuation list into its eighteen rows,
substituting each row's spelling and kind. -/
syntax "punctuation_cases " term : tactic
set_option hygiene false in
macro_rules
  | `(tactic| punctuation_cases $listed) =>
    `(tactic| rcases _root_.FormalModel.Lexical.punctuation_rows $listed with
        ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ |
        ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ |
        ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩)

/-- Decides a contradiction between facts about one character's
classes by its code point. -/
syntax "character_classes" : tactic
macro_rules
  | `(tactic| character_classes) =>
    `(tactic| (
      (try simp only [pieceStart, tokenStart_wordKind] at *)
      simp [pieceStart, tokenStart, isWhitespace, isIdentifierStart, isLetter,
        isDigit, startsBinarySelector, isSpecialCharacter, specialCharacters, beginsSomething,
        Char.le_def, Char.ext_iff, UInt32.le_iff_toNat_le, ← UInt32.toNat_inj] at * <;> omega))


/-- Where no raw string's prefix stands, which `rawPrefixAbsurd`
refutes for a raw candidate, a candidate begins with a character of its
piece's class. -/
theorem rawPrefixAbsurd {text : String} {start : Nat}
    (notRaw : rawPrefixStands dialect text start = false) (next : dialect = .newspeakNext)
    (raw : rawPrefixAt text start = true) : False := by
  simp [rawPrefixStands, next, raw] at notRaw

theorem Candidate.first_character {text : String} {previous : Option Piece}
    {start stop : Nat} {piece : Piece} (notRaw : rawPrefixStands dialect text start = false)
    (candidate : Candidate dialect text previous start piece stop) :
    ∃ character, characterAt text start = some character ∧ pieceStart piece character = true := by
  cases candidate with
  | whitespace run => exact run.first
  | blockComment comment =>
    cases comment with
    | intro opens _ _ => exact ⟨'(', standsAt_head (character := '(') (rest := ['*']) opens,
        by simp [pieceStart]⟩
  | lineComment comment =>
    cases comment with
    | intro opens _ =>
      exact ⟨'/', standsAt_head (character := '/') (rest := ['/', '/']) opens,
        by simp [pieceStart]⟩
  | identifier _ name =>
    obtain ⟨character, atFirst, begins⟩ := name.first
    exact ⟨character, atFirst, by simp [pieceStart, tokenStart_wordKind, begins]⟩
  | keyword keyword =>
    cases keyword with
    | intro name _ _ => exact name.first
  | setterKeyword keyword =>
    cases keyword with
    | intro name _ _ => exact name.first
  | binarySelector selector _ _ => exact selector.first
  | punctuation listed stands _ _ =>
    punctuation_cases listed <;>
      (try simp only [String.reduceToList, Char.isValue] at *) <;>
      exact ⟨_, standsAt_head stands, by simp [pieceStart, tokenStart]⟩
  | decimalNumber number _ => exact number.first
  | radixNumber number _ _ => exact number.first
  | prefixedNumber _ number _ => exact number.first
  | singleQuotedString _ quote _ => exact ⟨_, quote, by simp [pieceStart, tokenStart]⟩
  | nextSingleQuotedString _ quote _ => exact ⟨_, quote, by simp [pieceStart, tokenStart]⟩
  | nextDoubleQuotedString _ quote _ _ => exact ⟨_, quote, by simp [pieceStart, tokenStart]⟩
  | multiLineString _ string =>
    exact ⟨_, standsAt_head string.opens, by simp [pieceStart, tokenStart]⟩
  | doubleQuotedString _ string =>
    cases string with
    | oneCharacter opens _ _ => exact ⟨_, opens, by simp [pieceStart, tokenStart]⟩
    | general opens _ _ => exact ⟨_, opens, by simp [pieceStart, tokenStart]⟩
  | rawString next string => exact (rawPrefixAbsurd notRaw next string.prefix_at).elim
  | rawMultiLineString next string => exact (rawPrefixAbsurd notRaw next string.prefix_at).elim
  | symbol hash _ => exact ⟨_, hash, by simp [pieceStart, tokenStart]⟩

/-- Two punctuation tokens over one span are one: no two spellings of
the list have one length and one first character. -/
theorem punctuation_same {text : String} {start : Nat} {spelling otherSpelling : String}
    {kind otherKind : TokenKind} (listed : (spelling, kind) ∈ punctuation)
    (stands : standsAt text start spelling.toList = true)
    (otherListed : (otherSpelling, otherKind) ∈ punctuation)
    (otherStands : standsAt text start otherSpelling.toList = true)
    (same : start + spelling.toList.length = start + otherSpelling.toList.length) :
    kind = otherKind ∧ spelling = otherSpelling := by
  punctuation_cases listed <;>
  punctuation_cases otherListed <;>
  simp only [String.reduceToList, List.length_cons, List.length_nil, Char.isValue] at stands otherStands same <;>
  first
    | exact ⟨rfl, rfl⟩
    | omega
    | (have := same_character (standsAt_head stands) (standsAt_head otherStands); simp at this)

theorem Identifier.not_keyword {text : String} {start stop otherStop : Nat}
    (name : Identifier text start stop) (keyword : Keyword text start otherStop)
    (same : stop = otherStop) : False := by
  cases keyword with
  | intro keywordName _ _ => have := name.deterministic keywordName; omega

theorem Identifier.not_setterKeyword {text : String} {start stop otherStop : Nat}
    (name : Identifier text start stop) (keyword : SetterKeyword text start otherStop)
    (same : stop = otherStop) : False := by
  cases keyword with
  | intro keywordName _ _ => have := name.deterministic keywordName; omega

theorem Keyword.not_setterKeyword {text : String} {start stop otherStop : Nat}
    (keyword : Keyword text start stop) (setter : SetterKeyword text start otherStop)
    (same : stop = otherStop) : False := by
  cases keyword with
  | intro name _ _ =>
    cases setter with
    | intro setterName _ _ => have := name.deterministic setterName; omega

theorem DecimalNumber.not_radixNumber {text : String} {start stop otherStop : Nat}
    (decimal : DecimalNumber separated text start stop)
    (radix : RadixNumber separated text start otherStop)
    (same : stop = otherStop) : False := by
  subst same
  exact decimal.not_radix radix

theorem BlockComment.first {text : String} {start stop : Nat}
    (comment : BlockComment text start stop) : characterAt text start = some '(' := by
  cases comment with
  | intro opens _ _ => exact standsAt_head (character := '(') (rest := ['*']) opens

theorem LineComment.first {text : String} {start stop : Nat}
    (comment : LineComment text start stop) : characterAt text start = some '/' := by
  cases comment with
  | intro opens _ => exact standsAt_head (character := '/') (rest := ['/', '/']) opens

theorem BlockComment.not_lineComment {text : String} {start stop otherStop : Nat}
    (comment : BlockComment text start stop) (line : LineComment text start otherStop) : False := by
  cases same_character comment.first line.first

theorem BlockComment.not_punctuation {text : String} {start stop : Nat} {spelling : String}
    {kind : TokenKind} (comment : BlockComment text start stop)
    (listed : (spelling, kind) ∈ punctuation) (stands : standsAt text start spelling.toList = true)
    (notGivingWay : punctuationGivesWay text start spelling = false) : False := by
  have opens : standsAt text start commentOpening = true := by
    cases comment with
    | intro opens _ _ => exact opens
  punctuation_cases listed <;>
  simp only [String.reduceToList, Char.isValue] at stands <;>
  first
    | (simp [punctuationGivesWay, opens] at notGivingWay; done)
    | (have := same_character comment.first (standsAt_head stands); simp at this)

theorem LineComment.not_selector {munched : Bool} {text : String} {start stop otherStop : Nat}
    (comment : LineComment text start stop)
    (selector : BinarySelector munched text start otherStop) :
    False := by
  cases comment with
  | intro opens _ =>
    cases selector with
    | intro _ _ noComment _ _ => simp [opens] at noComment

theorem LineComment.not_punctuation {text : String} {start stop : Nat} {spelling : String}
    {kind : TokenKind} (comment : LineComment text start stop)
    (listed : (spelling, kind) ∈ punctuation) (stands : standsAt text start spelling.toList = true) :
    False := by
  punctuation_cases listed <;>
  simp only [String.reduceToList, Char.isValue] at stands <;>
  (have := same_character comment.first (standsAt_head stands); simp at this)

/-- A selector's rest that is not empty begins with a character that
continues it. -/
theorem SelectorRest.goes_on {text : String} {position stop : Nat}
    (rest : SelectorRest text position stop) (longer : position < stop) :
    continuesSelector text position = true := by
  cases rest with
  | stop => omega
  | step goesOn _ => exact goesOn

theorem BinarySelector.not_punctuation {munched : Bool} {text : String} {start stop : Nat}
    {character : Char} {spelling : String} {kind : TokenKind}
    (selector : BinarySelector munched text start stop)
    (first : characterAt text start = some character)
    (notPunctuation : selectorIsPunctuation munched text start stop character = false)
    (listed : (spelling, kind) ∈ punctuation) (stands : standsAt text start spelling.toList = true)
    (same : stop = start + spelling.toList.length) : False := by
  cases selector with
  | intro selectorFirst begins _ noBars rest =>
    cases same_character first selectorFirst
    punctuation_cases listed <;>
    simp only [String.reduceToList, List.length_cons, List.length_nil, Char.isValue] at stands same <;>
    have atFirst := same_character first (standsAt_head stands) <;>
    subst atFirst <;>
    first
      | (simp [startsBinarySelector, isSpecialCharacter, specialCharacters] at begins; done)
      | (simp [same, selectorIsPunctuation, isPunctuationAlone] at notPunctuation; done)
      | (cases munched
         · simp [stands] at noBars
         · simp [selectorIsPunctuation, same, stands] at notPunctuation
         done)
      | (have goesOn := rest.goes_on (by omega)
         have second : characterAt text (start + 1) = some _ := standsAt_head (standsAt_tail stands)
         simp [continuesSelector, characterIs_of second, isSpecialCharacter,
           specialCharacters] at goesOn)

/-- Where a raw string's prefix stands, the only candidates are raw
strings: the `r` is no identifier there, and no other piece begins with
an `r`. -/
-- spec: lex.next.string.raw
theorem Candidate.at_raw {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece} (raw : rawPrefixStands dialect text start = true)
    (candidate : Candidate dialect text previous start piece stop) :
    piece = .token ⟨.doubleQuotedString, start, stop, joins previous⟩ ∧
      (RawString text start stop ∨ RawMultiLineString text start stop) := by
  simp only [rawPrefixStands, Bool.and_eq_true, beq_iff_eq] at raw
  obtain ⟨next, prefixRaw⟩ := raw
  have atR := (rawPrefixAt_characters prefixRaw).1
  have notR : ∀ {character : Char}, characterAt text start = some character →
      character ≠ 'r' → False := fun first differ => differ (same_character first atR)
  cases candidate with
  | whitespace run =>
    obtain ⟨_, first, holds⟩ := run.first
    cases same_character first atR
    exact absurd holds (by decide)
  | blockComment comment => exact (notR comment.first (by decide)).elim
  | lineComment comment => exact (notR comment.first (by decide)).elim
  | identifier notRaw _ => simp [rawPrefixStands, next, prefixRaw] at notRaw
  | keyword keyword => exact (Keyword.not_at_raw prefixRaw keyword).elim
  | setterKeyword keyword => exact (SetterKeyword.not_at_raw prefixRaw keyword).elim
  | binarySelector selector _ _ =>
    obtain ⟨_, first, begins⟩ := selector.first
    cases same_character first atR
    exact absurd begins (by decide)
  | punctuation listed stands _ _ =>
    exfalso
    punctuation_cases listed <;>
      (try simp only [String.reduceToList, Char.isValue] at stands) <;>
      exact notR (standsAt_head stands) (by decide)
  | decimalNumber number _ =>
    obtain ⟨_, first, digit⟩ := number.first
    cases same_character first atR
    exact absurd digit (by decide)
  | radixNumber number _ _ =>
    obtain ⟨_, first, digit⟩ := number.first
    cases same_character first atR
    exact absurd digit (by decide)
  | prefixedNumber _ number _ =>
    obtain ⟨_, first, digit⟩ := number.first
    cases same_character first atR
    exact absurd digit (by decide)
  | singleQuotedString _ quote _ => exact (notR quote (by decide)).elim
  | nextSingleQuotedString _ quote _ => exact (notR quote (by decide)).elim
  | nextDoubleQuotedString _ quote _ _ => exact (notR quote (by decide)).elim
  | doubleQuotedString three _ => exact (three_not_next three next).elim
  | multiLineString _ string => exact (notR (standsAt_head string.opens) (by decide)).elim
  | rawString _ string => exact ⟨rfl, Or.inl string⟩
  | rawMultiLineString _ string => exact ⟨rfl, Or.inr string⟩
  | symbol hash _ => exact (notR hash (by decide)).elim

-- The case analysis meets every pair of candidates, NewspeakNext's
-- strings among them: it needs between 200,000 and 300,000 heartbeats
-- (measured on 2026-12-15), the default being 200,000, so the limit
-- stands at about twice that.
set_option maxHeartbeats 600000 in
/-- Two candidates over one span are one piece: the clauses that share
a first character are disjoint where they would span the same text. -/
theorem Candidate.same_span {text : String} {previous : Option Piece} {start stop otherStop : Nat}
    {piece other : Piece} (first : Candidate dialect text previous start piece stop)
    (second : Candidate dialect text previous start other otherStop) (same : stop = otherStop) :
    piece = other := by
  cases raw : rawPrefixStands dialect text start
  case true =>
    obtain ⟨rfl, _⟩ := first.at_raw raw
    obtain ⟨rfl, _⟩ := second.at_raw raw
    subst same
    rfl
  obtain ⟨character, atFirst, firstClass⟩ := first.first_character raw
  obtain ⟨otherCharacter, atSecond, secondClass⟩ := second.first_character raw
  cases same_character atFirst atSecond
  cases first <;> cases second
  all_goals first
    | (subst same; rfl)
    | exact (rawPrefixAbsurd raw ‹_› (RawString.prefix_at ‹_›)).elim
    | exact (rawPrefixAbsurd raw ‹_› (RawMultiLineString.prefix_at ‹_›)).elim
    | exact (three_not_next ‹dialect = .newspeak3› ‹dialect = .newspeakNext›).elim
    | (exfalso; character_classes)
    | (have := punctuation_same ‹_› ‹_› ‹_› ‹_› same
       obtain ⟨rfl, rfl⟩ := this
       rfl)
    | exact (Identifier.not_keyword ‹_› ‹_› same).elim
    | exact (Identifier.not_keyword ‹_› ‹_› same.symm).elim
    | exact (Identifier.not_setterKeyword ‹_› ‹_› same).elim
    | exact (Identifier.not_setterKeyword ‹_› ‹_› same.symm).elim
    | exact (Keyword.not_setterKeyword ‹_› ‹_› same).elim
    | exact (Keyword.not_setterKeyword ‹_› ‹_› same.symm).elim
    | exact (DecimalNumber.not_radixNumber ‹_› ‹_› same).elim
    | exact (DecimalNumber.not_radixNumber ‹_› ‹_› same.symm).elim
    | exact (PrefixedNumber.not_radixNumber ‹_› ‹_›).elim
    | exact (BlockComment.not_lineComment ‹_› ‹_›).elim
    | exact (BlockComment.not_punctuation ‹_› ‹_› ‹_› ‹_›).elim
    | exact (LineComment.not_selector ‹_› ‹_›).elim
    | exact (LineComment.not_punctuation ‹_› ‹_› ‹_›).elim
    | exact (BinarySelector.not_punctuation ‹_› ‹_› ‹_› ‹_› ‹_› same).elim
    | exact (BinarySelector.not_punctuation ‹_› ‹_› ‹_› ‹_› ‹_› same.symm).elim
    | exact (MultiLineString.not_oneLine ‹_› ‹_›).elim
    | (exfalso
       have := same_character atFirst (BlockComment.first ‹_›)
       character_classes)
    | (exfalso
       have := same_character atFirst (LineComment.first ‹_›)
       character_classes)
    | (exfalso
       punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation› <;>
       character_classes)

/-- A candidate stands on a character. -/
theorem Candidate.has_character {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece} (candidate : Candidate dialect text previous start piece stop) :
    ∃ character, characterAt text start = some character := by
  cases raw : rawPrefixStands dialect text start
  · obtain ⟨character, atFirst, _⟩ := candidate.first_character raw
    exact ⟨character, atFirst⟩
  · simp only [rawPrefixStands, Bool.and_eq_true] at raw
    exact ⟨_, (rawPrefixAt_characters raw.2).1⟩

/-- Two lexemes at one position are one: the maximal munch premise makes
their stops equal, and two candidates over one span are one piece. -/
-- spec: lex.longest-token
theorem Lexeme.deterministic {text : String} {previous : Option Piece} {start stop otherStop : Nat}
    {piece other : Piece} (first : Lexeme dialect text previous start piece stop)
    (second : Lexeme dialect text previous start other otherStop) :
    piece = other ∧ stop = otherStop := by
  cases first with
  | longest candidate noLonger =>
    cases second with
    | longest otherCandidate otherNoLonger =>
      have same : stop = otherStop :=
        Nat.le_antisymm (otherNoLonger _ _ candidate) (noLonger _ _ otherCandidate)
      exact ⟨candidate.same_span otherCandidate same, same⟩

/-! ## Refusals -/

/-- The characters a refusal at `position` may stand on, by its rule. -/
def refusalStart (refused : Refusal) (position : Nat) (character : Char) : Bool :=
  match refused.rule with
  | .source => !beginsSomething character
  | .blockComment => character == '('
  | .singleQuotedString =>
    if refused.position == position then character == '\'' else character == '#'
  | .doubleQuotedString => character == '"'
  | .assignment => character == ':'
  | .literalArray | .symbol => character == '#'
  | .numberSeparator => isDigit character
  | .nextString | .nextStringOneLine | .nextStringEscapeInvalid =>
    character == '\'' || character == '"' || character == '#'
  | .nextStringMultiLine | .nextStringIndentation | .nextStringContinuation => character == '"'
  | .nextStringRaw | .nextStringRawMultiLine => character == 'r'
  | .nextStringInterpolation => character == '\'' || character == '"'
  | .nextCaretRefused => character == '^'

theorem LexicalRefusal.first_character {text : String} {previous : Option Piece}
    {position : Nat} {refused : Refusal} (notRaw : rawPrefixStands dialect text position = false)
    (refusal : LexicalRefusal dialect text previous position refused) :
    ∃ character, characterAt text position = some character ∧
      refusalStart refused position character = true := by
  cases refusal with
  | unexpectedCharacter first unexpected =>
    exact ⟨_, first, by simp [refusalStart, unexpected]⟩
  | unterminatedComment opens _ =>
    exact ⟨_, standsAt_head (character := '(') (rest := ['*']) opens, by simp [refusalStart]⟩
  | unterminatedSingleQuoted _ quote _ => exact ⟨_, quote, by simp [refusalStart]⟩
  | unterminatedSymbolString _ hash _ _ => exact ⟨_, hash, by simp [refusalStart]⟩
  | unterminatedDoubleQuoted _ quote _ _ => exact ⟨_, quote, by simp [refusalStart]⟩
  | assignment stands => exact ⟨_, standsAt_head stands, by simp [refusalStart]⟩
  | nextCaret _ caret => exact ⟨_, caret, by simp [refusalStart]⟩
  | literalArray stands => exact ⟨_, standsAt_head stands, by simp [refusalStart]⟩
  | symbolExpected hash _ _ => exact ⟨_, hash, by simp [refusalStart]⟩
  | numberSeparator _ number _ =>
    obtain ⟨_, atFirst, digit⟩ := number.first
    exact ⟨_, atFirst, by simp [refusalStart, digit]⟩
  | nextSingleQuotedString _ first fails | nextDoubleQuotedString _ first fails
  | nextSymbolSingleQuoted _ first _ fails | nextSymbolDoubleQuoted _ first _ fails =>
    refine ⟨_, first, ?_⟩
    rcases fails.rule_of with ruled | ruled | ruled <;> simp [refusalStart, ruled]
  | multiLineString _ quote refusal =>
    refine ⟨_, quote, ?_⟩
    rcases refusal.rule_of with ruled | ruled | ruled | ruled <;> simp [refusalStart, ruled]
  | rawString next _ refusal => exact (rawPrefixAbsurd notRaw next refusal.prefix_at).elim

/-- Where a raw string's prefix stands, the only refusal is a raw
string's. -/
-- spec: lex.next.string.raw
theorem LexicalRefusal.at_raw {text : String} {previous : Option Piece} {position : Nat}
    {refused : Refusal} (raw : rawPrefixStands dialect text position = true)
    (refusal : LexicalRefusal dialect text previous position refused) :
    RawRefused text position refused := by
  simp only [rawPrefixStands, Bool.and_eq_true, beq_iff_eq] at raw
  obtain ⟨next, prefixRaw⟩ := raw
  have atR := (rawPrefixAt_characters prefixRaw).1
  have notR : ∀ {character : Char}, characterAt text position = some character →
      character ≠ 'r' → False := fun first differ => differ (same_character first atR)
  cases refusal with
  | unexpectedCharacter first unexpected =>
    cases same_character first atR
    exact absurd unexpected (by decide)
  | unterminatedComment opens _ =>
    exact (notR (standsAt_head (character := '(') (rest := ['*']) opens) (by decide)).elim
  | unterminatedSingleQuoted _ quote _ => exact (notR quote (by decide)).elim
  | unterminatedSymbolString _ hash _ _ => exact (notR hash (by decide)).elim
  | unterminatedDoubleQuoted _ quote _ _ => exact (notR quote (by decide)).elim
  | assignment stands => exact (notR (standsAt_head stands) (by decide)).elim
  | nextCaret _ caret => exact (notR caret (by decide)).elim
  | literalArray stands => exact (notR (standsAt_head stands) (by decide)).elim
  | symbolExpected hash _ _ => exact (notR hash (by decide)).elim
  | numberSeparator _ number _ =>
    obtain ⟨_, first, digit⟩ := number.first
    cases same_character first atR
    exact absurd digit (by decide)
  | nextSingleQuotedString _ quote _ => exact (notR quote (by decide)).elim
  | nextDoubleQuotedString _ quote _ => exact (notR quote (by decide)).elim
  | nextSymbolSingleQuoted _ hash _ _ => exact (notR hash (by decide)).elim
  | nextSymbolDoubleQuoted _ hash _ _ => exact (notR hash (by decide)).elim
  | multiLineString _ quote _ => exact (notR quote (by decide)).elim
  | rawString _ _ refusal => exact refusal

/-- A refusal stands on a character. -/
theorem LexicalRefusal.has_character {text : String} {previous : Option Piece}
    {position : Nat} {refused : Refusal}
    (refusal : LexicalRefusal dialect text previous position refused) :
    ∃ character, characterAt text position = some character := by
  cases raw : rawPrefixStands dialect text position
  · obtain ⟨character, atFirst, _⟩ := refusal.first_character raw
    exact ⟨character, atFirst⟩
  · simp only [rawPrefixStands, Bool.and_eq_true] at raw
    exact ⟨_, (rawPrefixAt_characters raw.2).1⟩

theorem symbolString_not_literalArray {text : String} {position : Nat} {quote : Char}
    (quoted : characterAt text (position + 1) = some quote) (notParenthesis : quote ≠ '(')
    (stands : standsAt text position ['#', '('] = true) : False := by
  have parenthesis : characterAt text (position + 1) = some '(' :=
    standsAt_head (standsAt_tail stands)
  exact notParenthesis (same_character quoted parenthesis)

theorem symbolString_not_symbolExpected {text : String} {position : Nat}
    (quote : characterAt text (position + 1) = some '\'')
    (noForm : symbolFormBegins dialect text (position + 1) = false) : False := by
  simp [symbolFormBegins, characterIs_of quote] at noForm

/-- A `#"` whose string is refused is no `#` that no symbol's form
follows: after `#"""`, which begins no symbol, the one-line string
after the first `"` is the empty one, never refused. -/
theorem symbolDoubleQuoted_not_symbolExpected {text : String} {position : Nat} {refused : Refusal}
    (next : dialect = .newspeakNext) (quote : characterAt text (position + 1) = some '"')
    (noForm : symbolFormBegins dialect text (position + 1) = false)
    (fails : NextStringFails '"' interpolates text (position + 1) (position + 2) refused) : False := by
  subst next
  cases opens : standsAt text (position + 1) tripleQuote
  · simp [symbolFormBegins, characterIs_of quote, opens] at noForm
  · exact NextStringFails.not_at_tripleQuote opens fails

/-- Where two characters stand at one position, what follows from
their being one follows. -/
theorem same_character_then {text : String} {position : Nat} {character quote : Char}
    {goal : Prop} (atFirst : characterAt text position = some character)
    (quoted : characterAt text position = some quote) (continuation : character = quote → goal) :
    goal :=
  continuation (same_character atFirst quoted)

/-- Two different characters never stand at one position. -/
theorem characters_differ {text : String} {position : Nat} {first second : Char}
    (atFirst : characterAt text position = some first)
    (atSecond : characterAt text position = some second) (differ : first ≠ second) : False :=
  differ (same_character atFirst atSecond)

/-- Closes a goal where two of a quote, a double quote and `#` stand at
one position: at the refusal's position or one past it. -/
syntax "quotes_clash" : tactic
macro_rules
  | `(tactic| quotes_clash) =>
    `(tactic| first
      | exact characters_differ ‹characterAt _ _ = some '\''› ‹characterAt _ _ = some '"'›
          (by decide)
      | exact characters_differ ‹characterAt _ _ = some '"'› ‹characterAt _ _ = some '\''›
          (by decide)
      | exact characters_differ ‹characterAt _ _ = some '\''› ‹characterAt _ _ = some '#'›
          (by decide)
      | exact characters_differ ‹characterAt _ _ = some '#'› ‹characterAt _ _ = some '\''›
          (by decide)
      | exact characters_differ ‹characterAt _ _ = some '"'› ‹characterAt _ _ = some '#'›
          (by decide)
      | exact characters_differ ‹characterAt _ _ = some '#'› ‹characterAt _ _ = some '"'›
          (by decide))

theorem literalArray_not_symbolExpected {text : String} {position : Nat}
    (stands : standsAt text position ['#', '('] = true)
    (noParenthesis : characterIs text (position + 1) (· == '(') = false) : False := by
  have parenthesis : characterAt text (position + 1) = some '(' :=
    standsAt_head (standsAt_tail stands)
  simp [characterIs_of parenthesis] at noParenthesis

/-- Decides a contradiction between a refusal's and a candidate's or
another refusal's first characters. -/
syntax "refusal_classes" : tactic
macro_rules
  | `(tactic| refusal_classes) =>
    `(tactic| (
      (try simp only [pieceStart, tokenStart_wordKind] at *)
      simp [refusalStart, pieceStart, tokenStart, isWhitespace, isIdentifierStart, isLetter,
        isDigit, startsBinarySelector, isSpecialCharacter, specialCharacters, beginsSomething,
        Char.le_def, Char.ext_iff, UInt32.le_iff_toNat_le, ← UInt32.toNat_inj] at * <;> omega))

-- The case analysis meets every pair of refusals or of a candidate and
-- a refusal, NewspeakNext's strings among them: it needs between
-- 300,000 and 400,000 heartbeats (measured on 2026-12-15), the default
-- being 200,000, so the limit stands at about twice that.
set_option maxHeartbeats 800000 in
/-- One position is refused for one reason. -/
-- spec: lex.source
-- spec: lex.literal-array-refused
-- spec: lex.symbol
theorem LexicalRefusal.deterministic {text : String} {previous : Option Piece} {position : Nat}
    {refused other : Refusal}
    (first : LexicalRefusal dialect text previous position refused)
    (second : LexicalRefusal dialect text previous position other) :
    refused = other := by
  cases raw : rawPrefixStands dialect text position
  case true => exact (first.at_raw raw).deterministic (second.at_raw raw)
  obtain ⟨character, atFirst, firstClass⟩ := first.first_character raw
  obtain ⟨otherCharacter, atSecond, secondClass⟩ := second.first_character raw
  cases same_character atFirst atSecond
  cases first <;> cases second
  all_goals first
    | rfl
    | exact (rawPrefixAbsurd raw ‹_› (RawRefused.prefix_at ‹_›)).elim
    | (exfalso; omega)
    | exact (three_not_next ‹dialect = .newspeak3› ‹dialect = .newspeakNext›).elim
    | (exfalso; refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text position = some '\''› ?_
       intro same
       subst same
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text position = some '"'› ?_
       intro same
       subst same
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text position = some '#'› ?_
       intro same
       subst same
       refusal_classes)
    | (exfalso; quotes_clash)
    | exact NextStringFails.deterministic ‹_› ‹_›
    | exact (symbolString_not_literalArray ‹_› (by decide) ‹_›).elim
    | exact (symbolString_not_symbolExpected ‹_› ‹_›).elim
    | exact (symbolDoubleQuoted_not_symbolExpected ‹_› ‹_› ‹_› ‹_›).elim
    | exact MultiLineRefused.deterministic ‹_› ‹_›
    | exact (MultiLineRefused.not_nextFails ‹_› ‹_›).elim
    | exact (literalArray_not_symbolExpected ‹_› ‹_›).elim

theorem SymbolBody.not_unclosed_string {text : String} {position stop : Nat}
    (three : dialect = .newspeak3)
    (quote : characterAt text position = some '\'') (body : SymbolBody dialect text position stop)
    (unclosed : SingleQuotedUnclosed text (position + 1)) : False := by
  cases body with
  | string _ _ rest => exact rest.not_unclosed unclosed
  | nextSingleQuoted next _ _ => exact three_not_next three next
  | nextDoubleQuoted next _ _ _ => exact three_not_next three next
  | keywords keywords =>
    obtain ⟨_, name⟩ := keywords.first
    obtain ⟨_, atFirst, begins⟩ := name.first
    cases same_character quote atFirst
    simp [isIdentifierStart, isLetter] at begins
  | identifier name =>
    obtain ⟨_, atFirst, begins⟩ := name.first
    cases same_character quote atFirst
    simp [isIdentifierStart, isLetter] at begins
  | selector selector =>
    obtain ⟨_, atFirst, begins⟩ := selector.first
    cases same_character quote atFirst
    simp [startsBinarySelector, isSpecialCharacter, specialCharacters] at begins

/-- In NewspeakNext, a symbol whose string is refused has no body. -/
theorem SymbolBody.not_next_fails {quote : Char} {text : String} {position stop opening : Nat}
    {refused : Refusal} (next : dialect = .newspeakNext)
    (body : SymbolBody dialect text position stop)
    (fails : NextStringFails quote interpolates text opening (position + 1) refused)
    (quoted : characterAt text position = some quote) (isQuote : quote = '\'' ∨ quote = '"') :
    False := by
  rcases isQuote with rfl | rfl
  all_goals cases body with
    | string three _ _ => exact three_not_next three next
    | nextSingleQuoted _ single rest =>
      first
        | (cases same_character quoted single; exact rest.not_fails (by decide) (by decide) fails)
        | exact characters_differ quoted single (by decide)
    | nextDoubleQuoted _ double _ rest =>
      first
        | (cases same_character quoted double; exact rest.not_fails (by decide) (by decide) fails)
        | exact characters_differ quoted double (by decide)
    | keywords keywords =>
      obtain ⟨_, name⟩ := keywords.first
      obtain ⟨_, atFirst, begins⟩ := name.first
      cases same_character quoted atFirst
      simp [isIdentifierStart, isLetter] at begins
    | identifier name =>
      obtain ⟨_, atFirst, begins⟩ := name.first
      cases same_character quoted atFirst
      simp [isIdentifierStart, isLetter] at begins
    | selector selector =>
      obtain ⟨_, atFirst, begins⟩ := selector.first
      cases same_character quoted atFirst
      simp [startsBinarySelector, isSpecialCharacter, specialCharacters] at begins

theorem SymbolBody.form_begins {text : String} {position stop : Nat}
    (body : SymbolBody dialect text position stop) :
    symbolFormBegins dialect text position = true := by
  cases body with
  | string _ quote _ => simp [symbolFormBegins, characterIs_of quote]
  | nextSingleQuoted _ quote _ => simp [symbolFormBegins, characterIs_of quote]
  | nextDoubleQuoted next quote notMultiLine _ =>
    subst next
    simp [symbolFormBegins, characterIs_of quote, notMultiLine]
  | keywords keywords =>
    obtain ⟨_, name⟩ := keywords.first
    obtain ⟨_, atFirst, begins⟩ := name.first
    simp [symbolFormBegins, characterIs_of atFirst, begins]
  | identifier name =>
    obtain ⟨_, atFirst, begins⟩ := name.first
    simp [symbolFormBegins, characterIs_of atFirst, begins]
  | selector selector =>
    cases selector with
    | intro atFirst begins noComment _ =>
      simp [symbolFormBegins, characterIs_of atFirst, begins, noComment]

theorem SymbolBody.not_parenthesis {text : String} {position stop : Nat}
    (body : SymbolBody dialect text position stop)
    (parenthesis : characterAt text position = some '(') : False := by
  have begins := body.form_begins
  simp [symbolFormBegins, characterIs_of parenthesis, isIdentifierStart, isLetter,
    startsBinarySelector, isSpecialCharacter, specialCharacters] at begins

theorem SymbolBody.not_literalArray {text : String} {position stop : Nat}
    (stands : standsAt text position ['#', '('] = true)
    (body : SymbolBody dialect text (position + 1) stop) : False := by
  have parenthesis : characterAt text (position + 1) = some '(' :=
    standsAt_head (standsAt_tail stands)
  exact body.not_parenthesis parenthesis

theorem punctuation_not_assignment {text : String} {start : Nat} {spelling : String}
    {kind : TokenKind} (listed : (spelling, kind) ∈ punctuation)
    (stands : standsAt text start spelling.toList = true)
    (notGivingWay : punctuationGivesWay text start spelling = false)
    (assignment : standsAt text start [':', '='] = true) : False := by
  punctuation_cases listed <;>
  simp only [String.reduceToList, Char.isValue] at stands <;>
  first
    | (simp [punctuationGivesWay, assignment] at notGivingWay; done)
    | (have := same_character (standsAt_head stands) (standsAt_head assignment)
       simp at this
       done)
    | (have := standsAt_second stands assignment; simp at this)

/-- No punctuation token of NewspeakNext begins at a `^`: the one the
list spells so is Newspeak3's alone (`lex.next.caret-refused`). -/
theorem punctuation_not_nextCaret {text : String} {start : Nat} {spelling : String}
    {kind : TokenKind} (listed : (spelling, kind) ∈ punctuation)
    (stands : standsAt text start spelling.toList = true)
    (ofDialect : isPunctuationOf dialect spelling = true) (next : dialect = .newspeakNext)
    (caret : characterAt text start = some '^') : False := by
  subst next
  punctuation_cases listed <;>
  simp only [String.reduceToList, Char.isValue] at stands <;>
  first
    | (simp [isPunctuationOf, munchesBars] at ofDialect; done)
    | (have := same_character (standsAt_head stands) caret
       simp at this
       done)

theorem punctuation_not_unterminatedComment {text : String} {start : Nat} {spelling : String}
    {kind : TokenKind} (listed : (spelling, kind) ∈ punctuation)
    (stands : standsAt text start spelling.toList = true)
    (notGivingWay : punctuationGivesWay text start spelling = false)
    (opens : standsAt text start commentOpening = true) : False := by
  punctuation_cases listed <;>
  simp only [String.reduceToList, Char.isValue] at stands <;>
  first
    | (simp [punctuationGivesWay, opens] at notGivingWay; done)
    | (have := same_character (standsAt_head stands)
         (standsAt_head (character := '(') (rest := ['*']) opens)
       simp at this)

theorem NextStringRest.not_fails_of_quote {quote : Char} {text : String} {opening position stop : Nat}
    {refused : Refusal} (closed : NextStringRest quote text position stop)
    (fails : NextStringFails quote interpolates text opening position refused)
    (isQuote : quote = '\'' ∨ quote = '"') : False := by
  rcases isQuote with rfl | rfl
  · exact closed.not_fails (by decide) (by decide) fails
  · exact closed.not_fails (by decide) (by decide) fails

theorem DoubleQuoted.not_unclosed {text : String} {start stop : Nat}
    (string : DoubleQuoted text start stop)
    (notOneCharacter : oneCharacterStringAt text start = false)
    (unclosed : DoubleQuotedUnclosed text (start + 1)) : False := by
  cases string with
  | oneCharacter _ inner closes =>
    simp [DoubleQuoted.oneCharacter_stands inner closes] at notOneCharacter
  | general _ _ rest => exact rest.not_unclosed unclosed

-- The case analysis meets every pair of refusals or of a candidate and
-- a refusal, NewspeakNext's strings among them: it needs between
-- 300,000 and 400,000 heartbeats (measured on 2026-12-15), the default
-- being 200,000, so the limit stands at about twice that.
set_option maxHeartbeats 800000 in
/-- No candidate begins where the text is refused: every refusal stands
where no production derives a piece. -/
-- spec: lex.source
-- spec: lex.comment.block
-- spec: lex.string.single-quoted
-- spec: lex.string.double-quoted
-- spec: lex.assignment-refused
-- spec: lex.literal-array-refused
-- spec: lex.symbol
theorem Candidate.not_refused {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece} {refused : Refusal}
    (candidate : Candidate dialect text previous start piece stop)
    (refusal : LexicalRefusal dialect text previous start refused) : False := by
  cases raw : rawPrefixStands dialect text start
  case true =>
    obtain ⟨_, string⟩ := candidate.at_raw raw
    rcases string with string | string
    · exact string.not_refused (refusal.at_raw raw)
    · exact string.not_refused (refusal.at_raw raw)
  obtain ⟨character, atFirst, firstClass⟩ := candidate.first_character raw
  obtain ⟨otherCharacter, atSecond, secondClass⟩ := refusal.first_character raw
  cases same_character atFirst atSecond
  cases refusal <;> cases candidate
  all_goals first
    | omega
    | exact rawPrefixAbsurd raw ‹_› (RawRefused.prefix_at ‹_›)
    | exact rawPrefixAbsurd raw ‹_› (RawString.prefix_at ‹_›)
    | exact rawPrefixAbsurd raw ‹_› (RawMultiLineString.prefix_at ‹_›)
    | exact three_not_next ‹dialect = .newspeak3› ‹dialect = .newspeakNext›
    | refusal_classes
    | (refine same_character_then atFirst ‹characterAt text start = some '\''› ?_
       intro same
       subst same
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text start = some '"'› ?_
       intro same
       subst same
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text start = some '#'› ?_
       intro same
       subst same
       refusal_classes)
    | quotes_clash
    | exact NextStringRest.not_fails_of_quote ‹_› ‹_› (by decide)
    | exact SymbolBody.not_next_fails ‹_› ‹_› ‹_› ‹_› (by decide)
    | exact MultiLineString.not_refused ‹_› ‹_›
    | exact MultiLineRefused.not_oneLine ‹_› ‹_›
    | exact MultiLineString.not_nextFails ‹_› ‹_›
    | (punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation› <;>
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text start = some '\''› ?_
       intro same
       subst same
       punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation› <;>
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text start = some '"'› ?_
       intro same
       subst same
       punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation› <;>
       refusal_classes)
    | (refine same_character_then atFirst ‹characterAt text start = some '#'› ?_
       intro same
       subst same
       punctuation_cases ‹(_, _) ∈ _root_.FormalModel.Lexical.punctuation› <;>
       refusal_classes)
    | exact BlockComment.not_unclosed ‹_› ‹_›
    | exact punctuation_not_unterminatedComment ‹_› ‹_› ‹_› ‹_›
    | exact punctuation_not_assignment ‹_› ‹_› ‹_› ‹_›
    | exact punctuation_not_nextCaret ‹_› ‹_› ‹_› ‹_› ‹_›
    | exact SingleQuotedRest.not_unclosed ‹_› ‹_›
    | exact SymbolBody.not_unclosed_string ‹_› ‹_› ‹_› ‹_›
    | exact DoubleQuoted.not_unclosed ‹_› ‹_› ‹_›
    | exact SymbolBody.not_literalArray ‹_› ‹_›
    | (have := SymbolBody.form_begins ‹_›; simp_all)
    | (have := same_character atFirst (BlockComment.first ‹_›); refusal_classes)
    | (have := same_character atFirst (LineComment.first ‹_›); refusal_classes)
    | (simp [‹NumberPlaced _ _ _ _› ‹_› _ ‹NumberReading _ _ _ _›] at *; done)

theorem Lexeme.not_refused {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece} {refused : Refusal}
    (lexeme : Lexeme dialect text previous start piece stop)
    (refusal : LexicalRefusal dialect text previous start refused) : False := by
  cases lexeme with
  | longest candidate _ => exact candidate.not_refused refusal

/-! ## The segmentation -/

theorem Lexeme.not_at_end {text : String} {previous : Option Piece} {position next : Nat}
    {piece : Piece} (ends : isEnd text position = true)
    (lexeme : Lexeme dialect text previous position piece next) : False := by
  cases lexeme with
  | longest candidate _ =>
    obtain ⟨_, atFirst⟩ := candidate.has_character
    rw [isEnd_no_character ends] at atFirst
    cases atFirst

theorem LexicalRefusal.not_at_end {text : String} {previous : Option Piece} {position : Nat}
    {refused : Refusal} (ends : isEnd text position = true)
    (refusal : LexicalRefusal dialect text previous position refused) : False := by
  obtain ⟨_, atFirst⟩ := refusal.has_character
  rw [isEnd_no_character ends] at atFirst
  cases atFirst

/-! ## Interpolations -/

theorem opening_characters {text : String} {position : Nat}
    (opens : standsAt text position interpolationOpening = true) :
    characterAt text position = some '\\' ∧ characterAt text (position + 1) = some '(' := by
  unfold interpolationOpening at opens
  rw [standsAt_cons] at opens
  simp only [Bool.and_eq_true, beq_iff_eq] at opens
  obtain ⟨first, rest⟩ := opens
  exact ⟨first, standsAt_head rest⟩

/-- No escape begins with `\(`: the character after an escape's `\` is
an escape character or the `u` of `\u{…}`. -/
theorem escape_not_opening {text : String} {position next : Nat}
    (escaped : Matches text position (.rule .escape) (some next))
    (opens : standsAt text position interpolationOpening = true) : False := by
  have parenthesis := (opening_characters opens).2
  cases escaped with
  | rule inner =>
    rw [production_escape] at inner
    cases inner with
    | sequenceStep first rest =>
      cases first with
      | literalStands _ =>
        cases rest with
        | sequenceStep body _ =>
          have single : byteLength ['\\'] = 1 := rfl
          rw [single] at body
          unfold escapeBody at body
          cases body with
          | choiceFirst character =>
            cases character with
            | rule inner =>
              obtain ⟨spelling, member, stands⟩ := literals_stand
                (spellings := [['n'], ['t'], ['r'], ['0'], ['\\'], ['\''], ['"']]) inner
              simp only [List.mem_cons, List.mem_nil_iff, or_false] at member
              rcases member with rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
                cases same_character parenthesis (standsAt_head stands)
          | choiceNext _ later =>
            cases later with
            | choiceFirst unicode =>
              cases unicode with
              | sequenceStep opening _ =>
                cases opening with
                | literalStands stands => cases same_character parenthesis (standsAt_head stands)
            | choiceNext _ none => cases none

theorem NextStringHead.deterministic {quote : Char} {text : String} {position stop otherStop : Nat}
    (first : NextStringHead quote text position stop)
    (second : NextStringHead quote text position otherStop) : stop = otherStop := by
  induction first generalizing otherStop with
  | opening opens =>
    cases second with
    | opening => rfl
    | escape escaped _ => exact (escape_not_opening escaped opens).elim
    | character atFirst _ notBackslash _ _ =>
      exact (notBackslash (same_character atFirst (opening_characters opens).1)).elim
  | escape escaped _ inductionHypothesis =>
    cases second with
    | opening opens => exact (escape_not_opening escaped opens).elim
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ notBackslash _ _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
  | character atFirst _ notBackslash _ _ inductionHypothesis =>
    cases second with
    | opening opens =>
      exact (notBackslash (same_character atFirst (opening_characters opens).1)).elim
    | escape escaped _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A string's text that closes holds no interpolation before its
quote. -/
theorem NextStringRest.not_head {quote : Char} {text : String} {position stop otherStop : Nat}
    (notBackslash : quote ≠ '\\') (closed : NextStringRest quote text position stop)
    (head : NextStringHead quote text position otherStop) : False := by
  induction closed generalizing otherStop with
  | close closes =>
    cases head with
    | opening opens => exact notBackslash (same_character closes (opening_characters opens).1)
    | escape escaped _ => exact notBackslash (same_character closes (escape_begins escaped).1)
    | character atFirst notQuote _ _ _ => exact notQuote (same_character closes atFirst).symm
  | escape escaped _ inductionHypothesis =>
    cases head with
    | opening opens => exact escape_not_opening escaped opens
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ otherNotBackslash _ _ =>
      exact otherNotBackslash (same_character atFirst (escape_begins escaped).1)
  | character atFirst _ characterNotBackslash _ _ inductionHypothesis =>
    cases head with
    | opening opens =>
      exact characterNotBackslash (same_character atFirst (opening_characters opens).1)
    | escape escaped _ =>
      exact characterNotBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A string's text that reaches an interpolation is not refused before
it, where the string interpolates. -/
theorem NextStringHead.not_fails {quote : Char} {text : String} {opening position stop : Nat}
    {refused : Refusal} (head : NextStringHead quote text position stop)
    (fails : NextStringFails quote true text opening position refused) : False := by
  induction head with
  | opening opens =>
    have backslash := (opening_characters opens).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | lineBreak atFirst breaks =>
      cases same_character backslash atFirst
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | invalidEscape _ _ notOpening =>
      rcases notOpening with never | notOpens
      · cases never
      · rw [opens] at notOpens; cases notOpens
    | escape escaped _ => exact escape_not_opening escaped opens
    | character atFirst _ notBackslash _ _ => exact notBackslash (same_character atFirst backslash)
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | lineBreak atFirst breaks =>
      cases same_character backslash atFirst
      rw [backslash_not_lineBreak] at breaks
      cases breaks
    | invalidEscape _ invalid => cases escaped.deterministic invalid
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst _ notBackslash _ _ => exact notBackslash (same_character atFirst backslash)
  | character atFirst _ characterNotBackslash notLineBreak _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | lineBreak atSecond breaks =>
      cases same_character atFirst atSecond
      rw [notLineBreak] at breaks
      cases breaks
    | invalidEscape backslash _ => exact characterNotBackslash (same_character atFirst backslash)
    | escape escaped _ =>
      exact characterNotBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem NextStringHead.after {quote : Char} {text : String} {position stop : Nat}
    (head : NextStringHead quote text position stop) : position < stop := by
  induction head with
  | opening => omega
  | escape escaped _ inductionHypothesis => have := (escape_begins escaped).2; omega
  | character _ _ _ _ _ inductionHypothesis => have := Char.utf8Size_pos ‹Char›; omega

theorem LineHeadRest.deterministic {text : String} {position stop otherStop : Nat}
    (first : LineHeadRest text position stop) (second : LineHeadRest text position otherStop) :
    stop = otherStop := by
  induction first generalizing otherStop with
  | opening opens =>
    cases second with
    | opening => rfl
    | escape escaped _ => exact (escape_not_opening escaped opens).elim
    | character atFirst notBackslash _ _ _ =>
      exact (notBackslash (same_character atFirst (opening_characters opens).1)).elim
  | escape escaped _ inductionHypothesis =>
    cases second with
    | opening opens => exact (escape_not_opening escaped opens).elim
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
  | character atFirst notBackslash _ _ _ inductionHypothesis =>
    cases second with
    | opening opens =>
      exact (notBackslash (same_character atFirst (opening_characters opens).1)).elim
    | escape escaped _ =>
      exact (notBackslash (same_character atFirst (escape_begins escaped).1)).elim
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem Continuation.not_opening {text : String} {position next : Nat}
    (continued : Continuation text position next)
    (opens : standsAt text position interpolationOpening = true) : False := by
  have parenthesis := (opening_characters opens).2
  cases continued with
  | intro _ spaces ending =>
    cases spaces with
    | stop _ =>
      obtain ⟨_, atEnding, breaks⟩ := ending.first
      cases same_character parenthesis atEnding
      cases breaks
    | step atFirst holding _ =>
      cases same_character parenthesis atFirst
      cases holding

/-- A line of a multi-line string ends at its line break or holds an
interpolation, never both. -/
theorem LineRest.not_head {text : String} {position stop otherStop : Nat}
    (line : LineRest text position stop) (head : LineHeadRest text position otherStop) : False := by
  induction line generalizing otherStop with
  | ending ending =>
    cases head with
    | opening opens => exact ending.not_backslash (opening_characters opens).1
    | escape escaped _ => exact escape_not_ending escaped ending
    | character atFirst _ notLineBreak _ _ => exact ending.not_character atFirst notLineBreak
  | continuation continued _ =>
    cases head with
    | opening opens => exact continued.not_opening opens
    | escape escaped _ => exact escape_not_continuation escaped continued
    | character atFirst notBackslash _ _ _ =>
      exact notBackslash (same_character atFirst continued.backslash)
  | escape escaped _ inductionHypothesis =>
    cases head with
    | opening opens => exact escape_not_opening escaped opens
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ =>
      exact notBackslash (same_character atFirst (escape_begins escaped).1)
  | character atFirst notBackslash _ _ _ inductionHypothesis =>
    cases head with
    | opening opens => exact notBackslash (same_character atFirst (opening_characters opens).1)
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

/-- A line that reaches an interpolation is not refused before it. -/
theorem LineHeadRest.not_fails {text : String} {opening position stop : Nat} {refused : Refusal}
    (head : LineHeadRest text position stop) (fails : LineRestFails text opening position refused) :
    False := by
  induction head with
  | opening opens =>
    have backslash := (opening_characters opens).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ _ _ notOpening => rw [opens] at notOpening; cases notOpening
    | lastContinuation continued _ => exact continued.not_opening opens
    | escape escaped _ => exact escape_not_opening escaped opens
    | character atFirst notBackslash _ _ _ => exact notBackslash (same_character atFirst backslash)
  | escape escaped _ inductionHypothesis =>
    have backslash := (escape_begins escaped).1
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at backslash; cases backslash
    | closing stands => cases same_character backslash (standsAt_head stands)
    | invalidEscape _ _ invalid => cases escaped.deterministic invalid
    | lastContinuation continued _ => exact escape_not_continuation escaped continued
    | escape otherEscaped rest =>
      cases escaped.deterministic otherEscaped
      exact inductionHypothesis rest
    | character atFirst notBackslash _ _ _ => exact notBackslash (same_character atFirst backslash)
  | character atFirst notBackslash _ notClosing _ inductionHypothesis =>
    cases fails with
    | atEnd ends => rw [isEnd_no_character ends] at atFirst; cases atFirst
    | closing stands => rw [stands] at notClosing; cases notClosing
    | invalidEscape backslash _ _ => exact notBackslash (same_character atFirst backslash)
    | lastContinuation continued _ =>
      exact notBackslash (same_character atFirst continued.backslash)
    | escape escaped _ => exact notBackslash (same_character atFirst (escape_begins escaped).1)
    | character atSecond _ _ _ rest =>
      cases same_character atFirst atSecond
      exact inductionHypothesis rest

theorem LineHeadRest.after {text : String} {position stop : Nat}
    (head : LineHeadRest text position stop) : position < stop := by
  induction head with
  | opening => omega
  | escape escaped _ inductionHypothesis => have := (escape_begins escaped).2; omega
  | character _ _ _ _ _ inductionHypothesis => have := Char.utf8Size_pos ‹Char›; omega

theorem MultiLineHeadLines.deterministic {text : String} {position stop otherStop : Nat}
    {starts otherStarts : List Nat}
    (first : MultiLineHeadLines text position starts stop)
    (second : MultiLineHeadLines text position otherStarts otherStop) :
    starts = otherStarts ∧ stop = otherStop := by
  induction first generalizing otherStarts otherStop with
  | head _ head =>
    cases second with
    | head _ otherHead => exact ⟨rfl, head.deterministic otherHead⟩
    | line _ line _ => exact (line.not_head head).elim
  | line _ line _ inductionHypothesis =>
    cases second with
    | head _ head => exact (line.not_head head).elim
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl⟩ := inductionHypothesis rest
      exact ⟨rfl, rfl⟩

/-- A multi-line string's lines reach its closing line or an
interpolation, never both. -/
theorem MultiLineLines.not_head {text : String} {position closingStart stop : Nat}
    {starts otherStarts : List Nat} {indentation : List Char}
    (lines : MultiLineLines text position starts indentation closingStart)
    (head : MultiLineHeadLines text position otherStarts stop) : False := by
  induction lines generalizing otherStarts with
  | closing indented closes =>
    cases head with
    | head notClosing _ | line notClosing _ _ =>
      rw [closesAt_of_closing indented closes] at notClosing
      cases notClosing
  | line _ line _ inductionHypothesis =>
    cases head with
    | head _ head => exact line.not_head head
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest

theorem MultiLineHeadLines.not_fails {text : String} {opening position stop : Nat}
    {starts : List Nat} {refused : Refusal}
    (head : MultiLineHeadLines text position starts stop)
    (fails : MultiLineFails text opening position refused) : False := by
  induction head with
  | head _ head =>
    cases fails with
    | line _ line _ => exact line.not_head head
    | lineFails _ fails => exact head.not_fails fails
  | line _ line _ inductionHypothesis =>
    cases fails with
    | line _ otherLine rest =>
      cases line.deterministic otherLine
      exact inductionHypothesis rest
    | lineFails _ fails => exact line.not_fails fails

theorem MultiLineHeadLines.after {text : String} {position stop : Nat} {starts : List Nat}
    (head : MultiLineHeadLines text position starts stop) : position < stop := by
  induction head with
  | head _ head => exact head.after
  | line _ line _ inductionHypothesis => have := line.longer; omega

theorem InterpolationHead.deterministic {text : String} {start stop otherStop : Nat}
    {frame other : Interpolation} (first : InterpolationHead text start stop frame)
    (second : InterpolationHead text start otherStop other) : stop = otherStop ∧ frame = other := by
  cases first with
  | single quote rest =>
    cases second with
    | single _ otherRest => exact ⟨rest.deterministic otherRest, rfl⟩
    | double otherQuote _ _ => cases same_character quote otherQuote
    | multiLine opens _ _ => cases same_character quote (standsAt_head opens)
  | double quote notMultiLine rest =>
    cases second with
    | single otherQuote _ => cases same_character quote otherQuote
    | double _ _ otherRest => exact ⟨rest.deterministic otherRest, rfl⟩
    | multiLine opens _ _ => rw [opens] at notMultiLine; cases notMultiLine
  | multiLine opens ending lines =>
    cases second with
    | single quote _ => cases same_character quote (standsAt_head opens)
    | double _ notMultiLine _ => rw [opens] at notMultiLine; cases notMultiLine
    | multiLine _ otherEnding otherLines =>
      cases ending.deterministic otherEnding
      obtain ⟨rfl, rfl⟩ := lines.deterministic otherLines
      exact ⟨rfl, rfl⟩

theorem InterpolationHead.after {text : String} {start stop : Nat} {frame : Interpolation}
    (head : InterpolationHead text start stop frame) : start < stop := by
  cases head with
  | single _ rest => have := rest.after; omega
  | double _ _ rest => have := rest.after; omega
  | multiLine _ ending lines => have := ending.longer; have := lines.after; omega

theorem InterpolationHead.opening {text : String} {start stop : Nat} {frame : Interpolation}
    (head : InterpolationHead text start stop frame) : frame.opening = start := by
  cases head <;> rfl

theorem InterpolationHead.first {text : String} {start stop : Nat} {frame : Interpolation}
    (head : InterpolationHead text start stop frame) :
    characterAt text start = some '\'' ∨ characterAt text start = some '"' := by
  cases head with
  | single quote _ => exact Or.inl quote
  | double quote _ _ => exact Or.inr quote
  | multiLine opens _ _ => exact Or.inr (standsAt_head opens)

theorem SegmentRead.deterministic {text : String} {frame : Interpolation}
    {position stop otherStop : Nat} {after otherAfter : Option Interpolation}
    (first : SegmentRead text frame position stop after)
    (second : SegmentRead text frame position otherStop otherAfter)
    (notBackslash : ∀ quote, frame.form = .quoted quote → quote ≠ '\\') :
    stop = otherStop ∧ after = otherAfter := by
  cases first with
  | quotedMiddle form rest =>
    cases second with
    | quotedMiddle otherForm otherRest =>
      rw [form] at otherForm
      cases otherForm
      exact ⟨rest.deterministic otherRest, rfl⟩
    | quotedTail otherForm otherRest =>
      rw [form] at otherForm
      cases otherForm
      exact (otherRest.not_head (notBackslash _ form) rest).elim
    | inlineMiddle otherForm _ | linesMiddle otherForm _ _ | linesTail otherForm _ _ _ =>
      rw [form] at otherForm
      cases otherForm
  | quotedTail form rest =>
    cases second with
    | quotedMiddle otherForm otherRest =>
      rw [form] at otherForm
      cases otherForm
      exact (rest.not_head (notBackslash _ form) otherRest).elim
    | quotedTail otherForm otherRest =>
      rw [form] at otherForm
      cases otherForm
      exact ⟨rest.deterministic (notBackslash _ form) otherRest, rfl⟩
    | inlineMiddle otherForm _ | linesMiddle otherForm _ _ | linesTail otherForm _ _ _ =>
      rw [form] at otherForm
      cases otherForm
  | inlineMiddle form line =>
    cases second with
    | quotedMiddle otherForm _ | quotedTail otherForm _ => rw [form] at otherForm; cases otherForm
    | inlineMiddle _ otherLine => exact ⟨line.deterministic otherLine, rfl⟩
    | linesMiddle _ otherLine _ | linesTail _ otherLine _ _ => exact (otherLine.not_head line).elim
  | linesMiddle form line lines =>
    cases second with
    | quotedMiddle otherForm _ | quotedTail otherForm _ => rw [form] at otherForm; cases otherForm
    | inlineMiddle _ otherLine => exact (line.not_head otherLine).elim
    | linesMiddle _ otherLine otherLines =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl⟩ := lines.deterministic otherLines
      exact ⟨rfl, rfl⟩
    | linesTail _ otherLine otherLines _ =>
      cases line.deterministic otherLine
      exact (otherLines.not_head lines).elim
  | linesTail form line lines _ =>
    cases second with
    | quotedMiddle otherForm _ | quotedTail otherForm _ => rw [form] at otherForm; cases otherForm
    | inlineMiddle _ otherLine => exact (line.not_head otherLine).elim
    | linesMiddle _ otherLine otherLines =>
      cases line.deterministic otherLine
      exact (lines.not_head otherLines).elim
    | linesTail _ otherLine otherLines _ =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      exact ⟨rfl, rfl⟩

theorem SegmentRead.not_refused {text : String} {frame : Interpolation}
    {position stop : Nat} {after : Option Interpolation} {refused : Refusal}
    (read : SegmentRead text frame position stop after)
    (refusal : SegmentRefused text frame position refused)
    (notBackslash : ∀ quote, frame.form = .quoted quote → quote ≠ '\\')
    (notBreak : ∀ quote, frame.form = .quoted quote → isLineBreak quote = false) : False := by
  cases read with
  | quotedMiddle form rest =>
    cases refusal with
    | quoted otherForm fails =>
      rw [form] at otherForm
      cases otherForm
      exact rest.not_fails fails
    | lineFails otherForm _ | linesFail otherForm _ _ | unindented otherForm _ _ _ =>
      rw [form] at otherForm
      cases otherForm
  | quotedTail form rest =>
    cases refusal with
    | quoted otherForm fails =>
      rw [form] at otherForm
      cases otherForm
      exact rest.not_fails (notBackslash _ form) (notBreak _ form) fails
    | lineFails otherForm _ | linesFail otherForm _ _ | unindented otherForm _ _ _ =>
      rw [form] at otherForm
      cases otherForm
  | inlineMiddle form line =>
    cases refusal with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ fails => exact line.not_fails fails
    | linesFail _ otherLine _ | unindented _ otherLine _ _ => exact otherLine.not_head line
  | linesMiddle form line lines =>
    cases refusal with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ fails => exact line.not_fails fails
    | linesFail _ otherLine fails =>
      cases line.deterministic otherLine
      exact lines.not_fails fails
    | unindented _ otherLine otherLines _ =>
      cases line.deterministic otherLine
      exact otherLines.not_head lines
  | linesTail form line lines indented =>
    cases refusal with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ fails => exact line.not_fails fails
    | linesFail _ otherLine fails =>
      cases line.deterministic otherLine
      exact lines.not_fails fails
    | unindented _ otherLine otherLines unindented =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      have notIndented := List.find?_some unindented
      have member := List.mem_of_find?_eq_some unindented
      rw [List.all_eq_true] at indented
      simp [indented _ member] at notIndented

theorem SegmentRefused.deterministic {text : String} {frame : Interpolation} {position : Nat}
    {refused other : Refusal} (first : SegmentRefused text frame position refused)
    (second : SegmentRefused text frame position other) : refused = other := by
  cases first with
  | quoted form fails =>
    cases second with
    | quoted otherForm otherFails =>
      rw [form] at otherForm
      cases otherForm
      exact fails.deterministic otherFails
    | lineFails otherForm _ | linesFail otherForm _ _ | unindented otherForm _ _ _ =>
      rw [form] at otherForm
      cases otherForm
  | lineFails form fails =>
    cases second with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ otherFails => exact fails.deterministic otherFails
    | linesFail _ line _ | unindented _ line _ _ => exact (line.not_fails fails).elim
  | linesFail form line fails =>
    cases second with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ otherFails => exact (line.not_fails otherFails).elim
    | linesFail _ otherLine otherFails =>
      cases line.deterministic otherLine
      exact fails.deterministic otherFails
    | unindented _ otherLine lines _ =>
      cases line.deterministic otherLine
      exact (lines.not_fails fails).elim
  | unindented form line lines unindented =>
    cases second with
    | quoted otherForm _ => rw [form] at otherForm; cases otherForm
    | lineFails _ otherFails => exact (line.not_fails otherFails).elim
    | linesFail _ otherLine fails =>
      cases line.deterministic otherLine
      exact (lines.not_fails fails).elim
    | unindented _ otherLine otherLines otherUnindented =>
      cases line.deterministic otherLine
      obtain ⟨rfl, rfl, rfl⟩ := lines.deterministic otherLines
      rw [unindented] at otherUnindented
      cases otherUnindented
      rfl

/-- An interpolation of a string between quotes, `'` or `"`, or of a
multi-line string: never of a quote that is a `\` or a line break. -/
def Interpolation.Quoted (frame : Interpolation) : Prop :=
  ∀ quote, frame.form = .quoted quote → quote = '\'' ∨ quote = '"'

theorem InterpolationHead.quoted {text : String} {start stop : Nat} {frame : Interpolation}
    (head : InterpolationHead text start stop frame) : frame.Quoted := by
  intro quote form
  cases head with
  | single => cases form; exact Or.inl rfl
  | double => cases form; exact Or.inr rfl
  | multiLine => cases form

theorem Interpolation.Quoted.not_backslash {frame : Interpolation} (quoted : frame.Quoted) :
    ∀ quote, frame.form = .quoted quote → quote ≠ '\\' := by
  intro quote form
  rcases quoted quote form with rfl | rfl <;> decide

theorem Interpolation.Quoted.not_break {frame : Interpolation} (quoted : frame.Quoted) :
    ∀ quote, frame.form = .quoted quote → isLineBreak quote = false := by
  intro quote form
  rcases quoted quote form with rfl | rfl <;> rfl

/-- Every open interpolation is of a string between quotes or of a
multi-line string. -/
def AllQuoted (stack : List Interpolation) : Prop := ∀ frame ∈ stack, frame.Quoted

theorem countParentheses_quoted {stack : List Interpolation} {piece : Piece}
    (quoted : AllQuoted stack) : AllQuoted (countParentheses stack piece) := by
  match stack, piece with
  | inner :: outer, .token token =>
    intro frame member
    simp only [countParentheses] at member
    split at member
    · rcases List.mem_cons.mp member with rfl | member
      · exact quoted inner (List.mem_cons_self ..)
      · exact quoted frame (List.mem_cons_of_mem _ member)
    · split at member
      · rcases List.mem_cons.mp member with rfl | member
        · exact quoted inner (List.mem_cons_self ..)
        · exact quoted frame (List.mem_cons_of_mem _ member)
      · exact quoted frame member
  | [], _ => simpa [countParentheses] using quoted
  | _ :: _, .whitespace _ _ => simpa [countParentheses] using quoted
  | _ :: _, .comment _ _ _ => simpa [countParentheses] using quoted

theorem SegmentRead.quoted {text : String} {frame : Interpolation} {position stop : Nat}
    {after : Option Interpolation} (read : SegmentRead text frame position stop after)
    (quoted : frame.Quoted) : ∀ next, after = some next → next.Quoted := by
  intro next same
  cases read with
  | quotedMiddle => cases same; exact quoted
  | quotedTail => cases same
  | inlineMiddle => cases same; exact quoted
  | linesMiddle =>
    cases same
    exact quoted
  | linesTail => cases same

theorem closesInterpolation_of {stack outer : List Interpolation} {frame : Interpolation}
    {text : String} {position : Nat} (innermost : stack = frame :: outer)
    (closing : characterAt text position = some ')') (balanced : frame.parentheses = 0) :
    closesInterpolation stack text position = true := by
  subst innermost
  simp [closesInterpolation, balanced, characterIs, closing]

theorem Step.not_at_end {text : String} {stack after : List Interpolation}
    {previous : Option Piece} {position next : Nat} {piece : Piece}
    (ends : isEnd text position = true)
    (step : Step dialect text stack previous position piece next after) : False := by
  cases step with
  | lexeme _ _ lexeme => exact Lexeme.not_at_end ends lexeme
  | head _ _ opens =>
    rcases opens.first with quote | quote <;> rw [isEnd_no_character ends] at quote <;>
      cases quote
  | segment _ closing _ _ => rw [isEnd_no_character ends] at closing; cases closing

theorem Step.deterministic {text : String} {stack after otherAfter : List Interpolation}
    {previous : Option Piece} {position next otherNext : Nat} {piece other : Piece}
    (quoted : AllQuoted stack)
    (first : Step dialect text stack previous position piece next after)
    (second : Step dialect text stack previous position other otherNext otherAfter) :
    piece = other ∧ next = otherNext ∧ after = otherAfter := by
  cases first with
  | lexeme notClosing noHead lexeme =>
    cases second with
    | lexeme _ _ otherLexeme =>
      obtain ⟨rfl, rfl⟩ := lexeme.deterministic otherLexeme
      exact ⟨rfl, rfl, rfl⟩
    | head next _ opens => exact (noHead next _ _ opens).elim
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
  | head next notClosing opens =>
    cases second with
    | lexeme _ noHead _ => exact (noHead next _ _ opens).elim
    | head _ _ otherOpens =>
      obtain ⟨rfl, rfl⟩ := opens.deterministic otherOpens
      exact ⟨rfl, rfl, rfl⟩
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
  | segment innermost closing balanced read =>
    cases second with
    | lexeme notClosing _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | head _ notClosing _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | segment otherInnermost _ _ otherRead =>
      rw [innermost] at otherInnermost
      cases otherInnermost
      have frameQuoted := quoted _ (by rw [innermost]; exact List.mem_cons_self ..)
      obtain ⟨rfl, rfl⟩ := read.deterministic otherRead frameQuoted.not_backslash
      exact ⟨rfl, rfl, rfl⟩

theorem Step.quoted {text : String} {stack after : List Interpolation}
    {previous : Option Piece} {position next : Nat} {piece : Piece} (quoted : AllQuoted stack)
    (step : Step dialect text stack previous position piece next after) : AllQuoted after := by
  cases step with
  | lexeme => exact countParentheses_quoted quoted
  | head _ _ opens =>
    intro frame member
    rcases List.mem_cons.mp member with rfl | member
    · exact opens.quoted
    · exact quoted frame member
  | @segment inner outer _ after innermost _ _ read =>
    subst innermost
    intro frame member
    cases after with
    | none => exact quoted frame (List.mem_cons_of_mem _ member)
    | some next =>
      rcases List.mem_cons.mp member with same | member
      · subst same
        exact read.quoted (quoted _ (List.mem_cons_self ..)) _ rfl
      · exact quoted frame (List.mem_cons_of_mem _ member)

theorem Step.not_refused {text : String} {stack after : List Interpolation}
    {previous : Option Piece} {position next : Nat} {piece : Piece} {refused : Refusal}
    (quoted : AllQuoted stack)
    (step : Step dialect text stack previous position piece next after)
    (refusal : RefusedAt dialect text stack previous position refused) : False := by
  cases step with
  | lexeme notClosing noHead lexeme unbroken =>
    cases refusal with
    | lexical _ _ refusal => exact lexeme.not_refused refusal
    | brokenLexeme oneLine _ _ otherLexeme broken =>
      obtain ⟨rfl, rfl⟩ := lexeme.deterministic otherLexeme
      rw [unbroken oneLine] at broken
      cases broken
    | brokenHead next _ _ opens _ => exact noHead next _ _ opens
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | unclosed _ ends => exact Lexeme.not_at_end ends lexeme
  | head next notClosing opens unbroken =>
    cases refusal with
    | lexical _ noHead _ => exact noHead next _ _ opens
    | brokenLexeme _ _ noHead _ _ => exact noHead next _ _ opens
    | brokenHead _ oneLine _ otherOpens broken =>
      obtain ⟨rfl, rfl⟩ := opens.deterministic otherOpens
      rw [unbroken oneLine] at broken
      cases broken
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | unclosed _ ends =>
      rcases opens.first with quote | quote <;> rw [isEnd_no_character ends] at quote <;>
        cases quote
  | segment innermost closing balanced read =>
    cases refusal with
    | lexical notClosing _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | brokenLexeme _ notClosing _ _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | brokenHead _ _ notClosing _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | segment otherInnermost _ _ refusal =>
      rw [innermost] at otherInnermost
      cases otherInnermost
      have frameQuoted := quoted _ (by rw [innermost]; exact List.mem_cons_self ..)
      exact read.not_refused refusal frameQuoted.not_backslash frameQuoted.not_break
    | unclosed _ ends => rw [isEnd_no_character ends] at closing; cases closing

theorem RefusedAt.deterministic {text : String} {stack : List Interpolation}
    {previous : Option Piece} {position : Nat} {refused other : Refusal}
    (first : RefusedAt dialect text stack previous position refused)
    (second : RefusedAt dialect text stack previous position other) : refused = other := by
  cases first with
  | lexical notClosing noHead refusal =>
    cases second with
    | lexical _ _ otherRefusal => exact refusal.deterministic otherRefusal
    | brokenLexeme _ _ _ lexeme _ => exact (lexeme.not_refused refusal).elim
    | brokenHead next _ _ opens _ => exact (noHead next _ _ opens).elim
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | unclosed _ ends => exact (LexicalRefusal.not_at_end ends refusal).elim
  | brokenLexeme _ notClosing noHead lexeme broken =>
    cases second with
    | lexical _ _ refusal => exact (lexeme.not_refused refusal).elim
    | brokenLexeme _ _ _ otherLexeme otherBroken =>
      obtain ⟨rfl, rfl⟩ := lexeme.deterministic otherLexeme
      rw [broken] at otherBroken
      cases otherBroken
      rfl
    | brokenHead next _ _ opens _ => exact (noHead next _ _ opens).elim
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | unclosed _ ends => exact (Lexeme.not_at_end ends lexeme).elim
  | brokenHead next _ notClosing opens broken =>
    cases second with
    | lexical _ noHead _ => exact (noHead next _ _ opens).elim
    | brokenLexeme _ _ noHead _ _ => exact (noHead next _ _ opens).elim
    | brokenHead _ _ _ otherOpens otherBroken =>
      obtain ⟨rfl, rfl⟩ := opens.deterministic otherOpens
      rw [broken] at otherBroken
      cases otherBroken
      rfl
    | segment innermost closing balanced _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | unclosed _ ends =>
      rcases opens.first with quote | quote <;> rw [isEnd_no_character ends] at quote <;>
        cases quote
  | segment innermost closing balanced refusal =>
    cases second with
    | lexical notClosing _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | brokenLexeme _ notClosing _ _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | brokenHead _ _ notClosing _ _ =>
      rw [closesInterpolation_of innermost closing balanced] at notClosing
      cases notClosing
    | segment otherInnermost _ _ otherRefusal =>
      rw [innermost] at otherInnermost
      cases otherInnermost
      exact refusal.deterministic otherRefusal
    | unclosed _ ends => rw [isEnd_no_character ends] at closing; cases closing
  | unclosed innermost ends =>
    cases second with
    | lexical _ _ refusal => exact (LexicalRefusal.not_at_end ends refusal).elim
    | brokenLexeme _ _ _ lexeme _ => exact (Lexeme.not_at_end ends lexeme).elim
    | brokenHead _ _ _ opens _ =>
      rcases opens.first with quote | quote <;> rw [isEnd_no_character ends] at quote <;>
        cases quote
    | segment _ closing _ _ => rw [isEnd_no_character ends] at closing; cases closing
    | unclosed otherInnermost _ =>
      rw [innermost] at otherInnermost
      cases otherInnermost
      rfl

theorem SegmentsFrom.unique {text : String} {stack : List Interpolation} {position : Nat}
    {previous : Option Piece} {result other : Except Refusal (List Piece)}
    (quoted : AllQuoted stack)
    (first : SegmentsFrom dialect text stack position previous result)
    (second : SegmentsFrom dialect text stack position previous other) : result = other := by
  induction first generalizing other with
  | finish ends =>
    cases second with
    | finish => rfl
    | read step _ => exact (step.not_at_end ends).elim
    | readThenRefused step _ => exact (step.not_at_end ends).elim
    | refuse refusal =>
      cases refusal with
      | lexical _ _ refusal => exact (LexicalRefusal.not_at_end ends refusal).elim
      | brokenLexeme oneLine => simp [innermostOneLine] at oneLine
      | brokenHead _ oneLine => simp [innermostOneLine] at oneLine
      | segment _ closing _ _ => rw [isEnd_no_character ends] at closing; cases closing
      | unclosed innermost _ => cases innermost
  | read step _ inductionHypothesis =>
    cases second with
    | finish ends => exact (step.not_at_end ends).elim
    | read otherStep otherRest =>
      obtain ⟨rfl, rfl, rfl⟩ := step.deterministic quoted otherStep
      cases inductionHypothesis (step.quoted quoted) otherRest
      rfl
    | readThenRefused otherStep otherRest =>
      obtain ⟨rfl, rfl, rfl⟩ := step.deterministic quoted otherStep
      cases inductionHypothesis (step.quoted quoted) otherRest
    | refuse refusal => exact (step.not_refused quoted refusal).elim
  | readThenRefused step _ inductionHypothesis =>
    cases second with
    | finish ends => exact (step.not_at_end ends).elim
    | read otherStep otherRest =>
      obtain ⟨rfl, rfl, rfl⟩ := step.deterministic quoted otherStep
      cases inductionHypothesis (step.quoted quoted) otherRest
    | readThenRefused otherStep otherRest =>
      obtain ⟨rfl, rfl, rfl⟩ := step.deterministic quoted otherStep
      exact inductionHypothesis (step.quoted quoted) otherRest
    | refuse refusal => exact (step.not_refused quoted refusal).elim
  | refuse refusal =>
    cases second with
    | finish ends =>
      cases refusal with
      | lexical _ _ refusal => exact (LexicalRefusal.not_at_end ends refusal).elim
      | brokenLexeme oneLine => simp [innermostOneLine] at oneLine
      | brokenHead _ oneLine => simp [innermostOneLine] at oneLine
      | segment _ closing _ _ => rw [isEnd_no_character ends] at closing; cases closing
      | unclosed innermost _ => cases innermost
    | read step _ => exact (step.not_refused quoted refusal).elim
    | readThenRefused step _ => exact (step.not_refused quoted refusal).elim
    | refuse otherRefusal => rw [refusal.deterministic otherRefusal]

/-- A text has one segmentation: its pieces, or the one refusal that
ends them. -/
-- spec: lex.longest-token
-- spec: lex.source
theorem Segments.unique {text : String} {result other : Except Refusal (List Piece)}
    (first : Segments dialect text result)
    (second : Segments dialect text other) : result = other := by
  cases first with
  | tooLong long =>
    cases second with
    | tooLong => rfl
    | read within _ => exact absurd within (Nat.not_le.mpr long)
  | read within pieces =>
    cases second with
    | tooLong long => exact absurd within (Nat.not_le.mpr long)
    | read _ otherPieces => exact pieces.unique (fun _ member => by cases member) otherPieces

/-! ## Every lexeme advances -/

theorem SingleQuotedRest.longer {text : String} {position stop : Nat}
    (rest : SingleQuotedRest text position stop) : position < stop := by
  induction rest with
  | close => omega
  | doubled _ _ inductionHypothesis => omega
  | character _ _ _ inductionHypothesis => omega

theorem DoubleQuotedRest.longer {text : String} {position stop : Nat}
    (rest : DoubleQuotedRest text position stop) : position < stop := by
  induction rest with
  | close => omega
  | character _ _ _ inductionHypothesis => omega

theorem CommentItems.monotone {text : String} {position stop : Nat}
    (items : CommentItems text position stop) : position ≤ stop := by
  induction items with
  | empty => exact Nat.le_refl _
  | nested _ _ _ _ innerHypothesis restHypothesis => omega
  | character _ _ _ _ inductionHypothesis => omega

theorem Identifier.longer {text : String} {start stop : Nat} (name : Identifier text start stop) :
    start < stop := by
  cases name with
  | intro _ _ rest =>
    have := rest.monotone
    have := Char.utf8Size_pos ‹Char›
    omega

theorem Keyword.longer {text : String} {start stop : Nat} (keyword : Keyword text start stop) :
    start < stop := by
  cases keyword with
  | intro name _ _ => have := name.longer; omega

theorem Keywords.longer {text : String} {start stop : Nat} (keywords : Keywords text start stop) :
    start < stop := by
  induction keywords with
  | one keyword => exact keyword.longer
  | more keyword _ inductionHypothesis => have := keyword.longer; omega

theorem BinarySelector.longer {munched : Bool} {text : String} {start stop : Nat}
    (selector : BinarySelector munched text start stop) : start < stop := by
  cases selector with
  | intro _ _ _ _ rest => have := rest.monotone; omega

theorem SymbolSelector.longer {text : String} {start stop : Nat}
    (selector : SymbolSelector text start stop) : start < stop := by
  cases selector with
  | intro _ _ _ rest => have := rest.monotone; omega

theorem DecimalNumber.longer {text : String} {start stop : Nat}
    (number : DecimalNumber separated text start stop) : start < stop := by
  cases number with
  | intro digits fraction exponent =>
    have := digits.longer
    have := fraction.monotone
    have := exponent.monotone
    omega

theorem RadixNumber.longer {text : String} {start stop : Nat}
    (number : RadixNumber separated text start stop) : start < stop := by
  cases number with
  | intro radix _ sign digits fraction exponent =>
    have := radix.longer
    have := digits.longer
    have := fraction.monotone
    have := exponent.monotone
    cases sign <;> omega

theorem NextStringRest.longer {quote : Char} {text : String} {position stop : Nat}
    (rest : NextStringRest quote text position stop) : position < stop := by
  induction rest with
  | close => have := Char.utf8Size_pos quote; omega
  | escape escaped _ inductionHypothesis => have := (escape_begins escaped).2; omega
  | character _ _ _ _ _ inductionHypothesis => omega

theorem SymbolBody.longer {text : String} {start stop : Nat}
    (body : SymbolBody dialect text start stop) : start < stop := by
  cases body with
  | string _ _ rest => have := rest.longer; omega
  | nextSingleQuoted _ _ rest => have := rest.longer; omega
  | nextDoubleQuoted _ _ _ rest => have := rest.longer; omega
  | keywords keywords => exact keywords.longer
  | identifier name => exact name.longer
  | selector selector => exact selector.longer

/-- Every candidate covers at least one byte. -/
theorem Candidate.longer {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece}
    (candidate : Candidate dialect text previous start piece stop) : start < stop := by
  cases candidate with
  | whitespace run => exact run.longer
  | blockComment comment =>
    cases comment with
    | intro _ items _ => have := items.monotone; omega
  | lineComment comment =>
    cases comment with
    | intro _ body => have := body.monotone; omega
  | identifier _ name => exact name.longer
  | keyword keyword => exact keyword.longer
  | setterKeyword keyword =>
    cases keyword with
    | intro name _ _ => have := name.longer; omega
  | binarySelector selector _ _ => exact selector.longer
  | punctuation listed _ _ _ =>
    punctuation_cases listed <;> simp only [String.reduceToList, List.length_cons] <;> omega
  | decimalNumber number _ => exact number.longer
  | radixNumber number _ _ => exact number.longer
  | prefixedNumber _ number _ => exact number.longer
  | singleQuotedString _ _ rest => have := rest.longer; omega
  | nextSingleQuotedString _ _ rest => have := rest.longer; omega
  | nextDoubleQuotedString _ _ _ rest => have := rest.longer; omega
  | multiLineString _ string => exact string.longer
  | doubleQuotedString _ string =>
    cases string with
    | oneCharacter => omega
    | general _ _ rest => have := rest.longer; omega
  | rawString _ string => exact string.longer
  | rawMultiLineString _ string => exact string.longer
  | symbol _ body => have := body.longer; omega

/-- Every lexeme advances: a reading from a position goes on from a
later one, so the segmentation of a text is read in at most as many
steps as the text has bytes. -/
-- spec: lex.longest-token
theorem Lexeme.advances {text : String} {previous : Option Piece} {start stop : Nat}
    {piece : Piece} (lexeme : Lexeme dialect text previous start piece stop) : start < stop := by
  cases lexeme with
  | longest candidate _ => exact candidate.longer

end FormalModel.Lexical
