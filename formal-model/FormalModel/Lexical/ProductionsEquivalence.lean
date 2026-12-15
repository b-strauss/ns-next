import FormalModel.Lexical.ProductionsProofs
import FormalModel.Lexical.LexerProofs

/-!
# The productions state the segmentation's relations

Each production of the lexical chapter, as `Productions.lean` writes it
and the book prints it, read by `Matches`, is proved equal to the
relation of `Segmentation.lean` that states its rule and that the lexer
is proved against (`lex_sound`, `lex_complete`): `identifier_matches`,
`keyword_matches`, `setterKeyword_matches`, `lineComment_matches`,
`blockComment_matches`, `metadataComment_matches`,
`symbolSelector_matches`, `binarySelector_matches`,
`decimalNumber_matches`, `radixNumber_matches`,
`singleQuotedString_matches`, `doubleQuotedString_matches` and
`symbol_matches`, the one-character productions `letter`, `digit`,
`extendedDigit` and `lineBreak` through `CharacterLike`. Where the
segmentation reads a production otherwise, the theorem says how: a
decimal number's `-` is a piece of its own joined to it
(`r[lex.number.sign]`), and a symbol's ordered choice takes the longest
of the bodies the segmentation's relation allows, which its longest
candidate takes.
-/

namespace FormalModel.Lexical

open CharacterExpression

theorem Matches.sequence_cons_some {text : String} {position stop : Nat}
    {item : CharacterExpression} {items : List CharacterExpression}
    (matched : Matches text position (.sequence (item :: items)) (some stop)) :
    ∃ middle, Matches text position item (some middle) ∧
      Matches text middle (.sequence items) (some stop) := by
  cases matched with
  | sequenceStep first rest => exact ⟨_, first, rest⟩

theorem Matches.sequence_single {text : String} {position stop : Nat}
    {item : CharacterExpression}
    (matched : Matches text position (.sequence [item]) (some stop)) :
    Matches text position item (some stop) := by
  obtain ⟨middle, first, rest⟩ := matched.sequence_cons_some
  cases rest.sequence_nil
  exact first

theorem Matches.choice_single {text : String} {position stop : Nat}
    {alternative : CharacterExpression}
    (matched : Matches text position (.choice [alternative]) (some stop)) :
    Matches text position alternative (some stop) := by
  cases matched with
  | choiceFirst taken => exact taken
  | choiceNext _ rest => cases rest.choice_nil

theorem Matches.literal_some {text : String} {position stop : Nat} {spelling : List Char}
    (matched : Matches text position (.literal spelling) (some stop)) :
    standsAt text position spelling = true ∧ stop = position + byteLength spelling := by
  cases matched with
  | literalStands stands => exact ⟨stands, rfl⟩

theorem characterLike_colonOrEquals {text : String} :
    CharacterLike text (.choice [.literal [':'], .literal ['=']]) isColonOrEquals :=
  (characterLike_choice_cons characterLike_spelled
    (characterLike_choice_cons characterLike_spelled characterLike_choice_nil)).congr
    (fun character => by simp [isColonOrEquals])

/-- `identifier ← (letter | "_") (letter | digit | "_")*` is
`Identifier`. -/
-- spec: lex.identifier
theorem identifier_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .identifier) (some stop) ↔ Identifier text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, first, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, begins, rfl⟩ := characterLike_identifierStart.success first
    exact .intro at_ begins (characterLike_identifierPart.star_run rest.sequence_single)
  · rintro ⟨at_, begins, rest⟩
    exact .sequenceStep (characterLike_identifierStart.taken at_ begins)
      (.sequenceStep (characterLike_identifierPart.run_star rest) .sequenceEmpty)

/-- `keyword ← identifier ":" !(":" | "=")` is `Keyword`. -/
-- spec: lex.keyword
theorem keyword_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .keyword) (some stop) ↔ Keyword text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨nameStop, name, rest⟩ := matched.sequence_cons_some
    obtain ⟨colonStop, colon, rest⟩ := rest.sequence_cons_some
    obtain ⟨character, at_, isColon, rfl⟩ := characterLike_spelled.success colon
    simp at isColon
    subst isColon
    obtain ⟨predicateStop, alone, rest⟩ := rest.sequence_cons_some
    cases rest.sequence_nil
    obtain ⟨rfl, failed⟩ := alone.not_stop
    exact .intro (identifier_matches.1 name) at_ (characterLike_colonOrEquals.failure failed)
  · rintro ⟨name, colon, alone⟩
    have colonTaken := characterLike_spelled.taken (holds := (· == ':')) colon (by simp)
    exact .sequenceStep (identifier_matches.2 name)
      (.sequenceStep colonTaken
        (.sequenceStep (.notSucceeds (characterLike_colonOrEquals.absent alone)) .sequenceEmpty))

/-- `setterKeyword ← identifier "::" !"="` is `SetterKeyword`. -/
-- spec: lex.setter-keyword
theorem setterKeyword_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .setterKeyword) (some stop) ↔ SetterKeyword text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨nameStop, name, rest⟩ := matched.sequence_cons_some
    obtain ⟨colonsStop, colons, rest⟩ := rest.sequence_cons_some
    obtain ⟨stands, rfl⟩ := colons.literal_some
    obtain ⟨predicateStop, alone, rest⟩ := rest.sequence_cons_some
    cases rest.sequence_nil
    obtain ⟨rfl, failed⟩ := alone.not_stop
    exact .intro (identifier_matches.1 name) stands (characterLike_spelled.failure failed)
  · rintro ⟨name, colons, noEquals⟩
    exact .sequenceStep (identifier_matches.2 name)
      (.sequenceStep (.literalStands colons)
        (.sequenceStep (.notSucceeds (characterLike_spelled.absent noEquals)) .sequenceEmpty))

/-- `lineComment ← "///" (!lineBreak any)*` is `LineComment`. -/
-- spec: lex.comment.line
theorem lineComment_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .lineComment) (some stop) ↔ LineComment text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨openingStop, opening, rest⟩ := matched.sequence_cons_some
    obtain ⟨stands, rfl⟩ := opening.literal_some
    exact .intro stands (characterLike_lineCommentCharacter.star_run rest.sequence_single)
  · rintro ⟨opens, body⟩
    exact .sequenceStep (.literalStands opens)
      (.sequenceStep (characterLike_lineCommentCharacter.run_star body) .sequenceEmpty)

/-! ## Selectors -/

/-- `!"///" specialCharacter`, the expression a selector's rest repeats. -/
abbrev selectorItem : CharacterExpression :=
  .sequence [.notFollowedBy (.literal ['/', '/', '/']), specialCharacterClass]

theorem selectorItem_some {text : String} {position stop : Nat} :
    Matches text position selectorItem (some stop) ↔
      continuesSelector text position = true ∧ stop = position + 1 := by
  constructor
  · intro matched
    obtain ⟨middle, notComment, rest⟩ := matched.sequence_cons_some
    have notCommentStop := Matches.not_literal_iff.1 notComment
    split at notCommentStop
    · cases notCommentStop
    · rename_i noComment
      cases notCommentStop
      obtain ⟨character, at_, special, rfl⟩ := characterLike_class.success rest.sequence_single
      refine ⟨?_, by rw [utf8Size_of_isSpecialCharacter special]⟩
      simp [continuesSelector, lineCommentOpening, characterIs_of at_, special, noComment]
  · rintro ⟨goesOn, rfl⟩
    simp only [continuesSelector, Bool.and_eq_true, Bool.not_eq_true'] at goesOn
    obtain ⟨special, noComment⟩ := goesOn
    cases at_ : characterAt text position with
    | none => simp [characterIs, at_] at special
    | some character =>
      rw [characterIs_of at_] at special
      have taken := (characterLike_class (name := "specialCharacter")).taken at_ special
      rw [utf8Size_of_isSpecialCharacter special] at taken
      have noComment : standsAt text position ['/', '/', '/'] = false := noComment
      exact .sequenceStep (Matches.not_literal_iff.2 (by simp [noComment]))
        (.sequenceStep taken .sequenceEmpty)

theorem selectorItem_none {text : String} {position : Nat} :
    Matches text position selectorItem none ↔ continuesSelector text position = false := by
  constructor
  · intro matched
    cases matched with
    | sequenceFails notComment =>
      have comment := Matches.not_literal_iff.1 notComment
      split at comment
      · rename_i stands
        simp [continuesSelector, lineCommentOpening, stands]
      · cases comment
    | sequenceStep notComment rest =>
      have noComment := Matches.not_literal_iff.1 notComment
      split at noComment
      · cases noComment
      · cases noComment
        cases rest with
        | sequenceFails classFailed =>
          simp [continuesSelector, lineCommentOpening, characterLike_class.failure classFailed]
        | sequenceStep _ empty => cases empty.sequence_nil
  · intro stops
    simp only [continuesSelector, lineCommentOpening, Bool.and_eq_false_iff,
      Bool.not_eq_false'] at stops
    cases comment : standsAt text position ['/', '/', '/']
    · have notSpecial : characterIs text position isSpecialCharacter = false := by
        rcases stops with absent | stands
        · exact absent
        · rw [comment] at stands; cases stands
      exact .sequenceStep (Matches.not_literal_iff.2 (by simp [comment]))
        (.sequenceFails (characterLike_class.absent notSpecial))
    · exact .sequenceFails (Matches.not_literal_iff.2 (by simp [comment]))

theorem selectorRest_of_star {text : String} {position stop : Nat}
    (matched : Matches text position (.star selectorItem) (some stop)) :
    SelectorRest text position stop := by
  generalize shape : CharacterExpression.star selectorItem = written at matched
  generalize outcome : (some stop : Option Nat) = result at matched
  induction matched generalizing stop with
  | starStop failed =>
    cases shape
    cases outcome
    exact .stop (selectorItem_none.1 failed)
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨goesOn, rfl⟩ := selectorItem_some.1 taken
    exact .step goesOn (restIh rfl outcome)
  | _ => cases shape

theorem star_of_selectorRest {text : String} {position stop : Nat}
    (rest : SelectorRest text position stop) :
    Matches text position (.star selectorItem) (some stop) := by
  induction rest with
  | stop ends => exact .starStop (selectorItem_none.2 ends)
  | step goesOn _ restIh => exact .starStep (selectorItem_some.2 ⟨goesOn, rfl⟩) restIh

/-- `symbolSelector ← !"///" ("-" | specialCharacter) (!"///" specialCharacter)*`
is `SymbolSelector`. -/
-- spec: lex.binary-selector
-- spec: lex.symbol
theorem symbolSelector_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .symbolSelector) (some stop) ↔ SymbolSelector text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, notComment, rest⟩ := matched.sequence_cons_some
    have noComment := Matches.not_literal_iff.1 notComment
    split at noComment
    · cases noComment
    · rename_i noCommentStands
      cases noComment
      obtain ⟨firstStop, first, rest⟩ := rest.sequence_cons_some
      obtain ⟨character, at_, begins, rfl⟩ := characterLike_selectorStart.success first
      rw [utf8Size_of_startsBinarySelector begins] at rest
      exact .intro at_ begins (by simpa [lineCommentOpening] using noCommentStands)
        (selectorRest_of_star rest.sequence_single)
  · rintro ⟨at_, begins, noComment, rest⟩
    have first := characterLike_selectorStart.taken at_ begins
    rw [utf8Size_of_startsBinarySelector begins] at first
    have noComment : standsAt text start ['/', '/', '/'] = false := noComment
    exact .sequenceStep (Matches.not_literal_iff.2 (by simp [noComment]))
      (.sequenceStep first (.sequenceStep (star_of_selectorRest rest) .sequenceEmpty))

/-- `binarySelector ← !"||" symbolSelector` is Newspeak3's
`BinarySelector`. -/
-- spec: lex.binary-selector
theorem binarySelector_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .binarySelector) (some stop) ↔
      BinarySelector false text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, notBars, rest⟩ := matched.sequence_cons_some
    have noBars := Matches.not_literal_iff.1 notBars
    split at noBars
    · cases noBars
    · rename_i noBarsStands
      cases noBars
      obtain ⟨at_, begins, noComment, selectorRest⟩ :=
        symbolSelector_matches.1 rest.sequence_single
      exact .intro at_ begins noComment (by simpa using noBarsStands) selectorRest
  · rintro ⟨at_, begins, noComment, noBars, rest⟩
    simp only [Bool.not_false, Bool.and_true] at noBars
    exact .sequenceStep (Matches.not_literal_iff.2 (by simp [noBars]))
      (.sequenceStep (symbolSelector_matches.2 (.intro at_ begins noComment rest))
        .sequenceEmpty)

/-- `nextBinarySelector ← symbolSelector` is NewspeakNext's
`BinarySelector`, the bar read by maximal munch. -/
-- spec: lex.next.binary-selector
theorem nextBinarySelector_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .nextBinarySelector) (some stop) ↔
      BinarySelector true text start stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨at_, begins, noComment, rest⟩ := symbolSelector_matches.1 matched
    exact .intro at_ begins noComment (by simp) rest
  · rintro ⟨at_, begins, noComment, _, rest⟩
    exact symbolSelector_matches.2 (.intro at_ begins noComment rest)

/-! ## Numbers -/

theorem Matches.optional_cases {text : String} {position stop : Nat}
    {expression : CharacterExpression}
    (matched : Matches text position (.optional expression) (some stop)) :
    Matches text position expression (some stop) ∨
      (stop = position ∧ Matches text position expression none) := by
  cases matched with
  | optionalTaken taken => exact .inl taken
  | optionalAbsent failed => exact .inr ⟨rfl, failed⟩

theorem optionalMinus_matches {text : String} {position stop : Nat} :
    Matches text position (.optional (.literal ['-'])) (some stop) ↔
      OptionalMinus text position stop := by
  constructor
  · intro matched
    rcases matched.optional_cases with taken | ⟨rfl, failed⟩
    · obtain ⟨character, at_, isMinus, rfl⟩ := characterLike_spelled.success taken
      simp at isMinus
      subst isMinus
      exact .taken at_
    · exact .absent (characterLike_spelled.failure failed)
  · intro minus
    cases minus with
    | taken at_ => exact .optionalTaken (characterLike_spelled.taken (holds := (· == '-')) at_ (by simp))
    | absent noMinus => exact .optionalAbsent (characterLike_spelled.absent noMinus)

/-! ### Runs of digits -/

/-- `expression` reads a run of digits that `holds`, a `_` between two
of them where `separated` (`Digits`), and fails where no digit
begins. -/
def DigitsLike (separated : Bool) (text : String) (expression : CharacterExpression)
    (holds : Char → Bool) : Prop :=
  ∀ position,
    (∀ stop, Matches text position expression (some stop) ↔
      Digits separated text holds position stop) ∧
    (Matches text position expression none ↔ characterIs text position holds = false)

theorem DigitsLike.rule {separated : Bool} {text : String} {name : LexicalName}
    {holds : Char → Bool} (like : DigitsLike separated text (production name) holds) :
    DigitsLike separated text (.rule name) holds := fun position =>
  ⟨fun stop => Matches.rule_iff.trans ((like position).1 stop),
    Matches.rule_iff.trans (like position).2⟩

theorem digitsRest_false_iff {text : String} {holds : Char → Bool} {position stop : Nat} :
    DigitsRest false text holds position stop ↔ Run text holds position stop := by
  constructor
  · intro rest
    induction rest with
    | stop noDigit _ => exact .stop noDigit
    | digit at_ holding _ inductionHypothesis => exact .step at_ holding inductionHypothesis
    | separator separating => cases separating
  · intro run
    induction run with
    | stop ends => exact .stop ends (by simp)
    | step at_ holding _ inductionHypothesis => exact .digit at_ holding inductionHypothesis

/-- Newspeak3's `digit+` reads its digits unseparated. -/
theorem CharacterLike.plus_digits {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) :
    DigitsLike false text (.plus expression) holds := by
  intro position
  refine ⟨fun stop => ?_, like.plus_fails⟩
  rw [like.plus_run]
  constructor
  · rintro ⟨at_, holding, rest⟩
    exact .intro at_ holding (digitsRest_false_iff.2 rest)
  · rintro ⟨at_, holding, rest⟩
    exact .intro at_ holding (digitsRest_false_iff.1 rest)

/-- A separated run's repeated item, `"_"? digit`. -/
abbrev separatedItem (digit : CharacterExpression) : CharacterExpression :=
  .sequence [.optional (.literal ['_']), digit]

section Separated

variable {text : String} {digit : CharacterExpression} {holds : Char → Bool}

theorem underscore_not_digit (notUnderscore : holds '_' = false) {position : Nat}
    {character : Char} (at_ : characterAt text position = some character)
    (holding : holds character = true) : characterIs text position (· == '_') = false := by
  rw [characterIs_of at_]
  simp only [beq_eq_false_iff_ne, ne_eq]
  rintro rfl
  rw [notUnderscore] at holding
  cases holding

theorem separatedItem_some (like : CharacterLike text digit holds)
    (notUnderscore : holds '_' = false) {position stop : Nat} :
    Matches text position (separatedItem digit) (some stop) ↔
      (∃ character, characterAt text position = some character ∧ holds character = true ∧
          stop = position + character.utf8Size) ∨
        (characterAt text position = some '_' ∧
          ∃ character, characterAt text (position + 1) = some character ∧
            holds character = true ∧ stop = position + 1 + character.utf8Size) := by
  constructor
  · intro matched
    obtain ⟨middle, separator, rest⟩ := matched.sequence_cons_some
    have taken := rest.sequence_single
    rcases separator.optional_cases with present | ⟨rfl, _⟩
    · obtain ⟨character, at_, isUnderscore, rfl⟩ := characterLike_spelled.success present
      simp at isUnderscore
      subst isUnderscore
      exact .inr ⟨at_, like.success taken⟩
    · exact .inl (like.success taken)
  · rintro (⟨character, at_, holding, rfl⟩ | ⟨underscore, character, at_, holding, rfl⟩)
    · exact .sequenceStep (.optionalAbsent
        (characterLike_spelled.absent (underscore_not_digit notUnderscore at_ holding)))
        (.sequenceStep (like.taken at_ holding) .sequenceEmpty)
    · exact .sequenceStep
        (.optionalTaken (characterLike_spelled.taken (holds := (· == '_')) underscore (by simp)))
        (.sequenceStep (like.taken at_ holding) .sequenceEmpty)

theorem separatedItem_none (like : CharacterLike text digit holds)
    (notUnderscore : holds '_' = false) {position : Nat} :
    Matches text position (separatedItem digit) none ↔
      characterIs text position holds = false ∧
        (characterIs text position (· == '_') && characterIs text (position + 1) holds) =
          false := by
  constructor
  · intro matched
    cases matched with
    | sequenceFails separatorFailed => exact separatorFailed.optional_some.elim
    | sequenceStep separator rest =>
      rename_i middle
      have digitFailed : characterIs text middle holds = false := by
        cases rest with
        | sequenceFails failed => exact like.failure failed
        | sequenceStep _ empty => cases empty.sequence_nil
      rcases separator.optional_cases with present | ⟨rfl, absent⟩
      · obtain ⟨character, at_, isUnderscore, rfl⟩ := characterLike_spelled.success present
        simp at isUnderscore
        subst isUnderscore
        have later : characterIs text (position + 1) holds = false := digitFailed
        simp [characterIs_of at_, notUnderscore, later]
      · simp [digitFailed, characterLike_spelled.failure absent]
  · rintro ⟨noDigit, noSeparator⟩
    cases underscore : characterIs text position (· == '_')
    · exact .sequenceStep (.optionalAbsent (characterLike_spelled.absent underscore))
        (.sequenceFails (like.absent noDigit))
    · cases at_ : characterAt text position with
      | none => simp [characterIs, at_] at underscore
      | some character =>
        rw [characterIs_of at_] at underscore
        simp at underscore
        subst underscore
        have later : characterIs text (position + 1) holds = false := by
          simpa [characterIs_of at_] using noSeparator
        exact .sequenceStep
          (.optionalTaken (characterLike_spelled.taken (holds := (· == '_')) at_ (by simp)))
          (.sequenceFails (like.absent
            (show characterIs text (position + '_'.utf8Size) holds = false from later)))

theorem separatedStar_some (like : CharacterLike text digit holds)
    (notUnderscore : holds '_' = false) {position stop : Nat} :
    Matches text position (.star (separatedItem digit)) (some stop) ↔
      DigitsRest true text holds position stop := by
  constructor
  · intro matched
    generalize shape : CharacterExpression.star (separatedItem digit) = written at matched
    generalize outcome : (some stop : Option Nat) = result at matched
    induction matched generalizing stop with
    | starStop failed =>
      cases shape
      cases outcome
      obtain ⟨noDigit, noSeparator⟩ := (separatedItem_none like notUnderscore).1 failed
      exact .stop noDigit (by simpa using noSeparator)
    | starStep taken _ _ restIh =>
      cases shape
      rcases (separatedItem_some like notUnderscore).1 taken with
        ⟨character, at_, holding, rfl⟩ | ⟨underscore, character, at_, holding, rfl⟩
      · exact .digit at_ holding (restIh rfl outcome)
      · exact .separator rfl underscore (by simp [characterIs_of at_, holding])
          (.digit at_ holding (restIh rfl outcome))
    | _ => cases shape
  · intro rest
    induction rest with
    | stop noDigit noSeparator =>
      exact .starStop
        ((separatedItem_none like notUnderscore).2 ⟨noDigit, by simpa using noSeparator⟩)
    | digit at_ holding _ inductionHypothesis =>
      exact .starStep ((separatedItem_some like notUnderscore).2 (.inl ⟨_, at_, holding, rfl⟩))
        inductionHypothesis
    | separator _ underscore digitAfter _ inductionHypothesis =>
      cases inductionHypothesis with
      | starStop failed =>
        have := ((separatedItem_none like notUnderscore).1 failed).1
        rw [digitAfter] at this
        cases this
      | starStep taken rest =>
        rcases (separatedItem_some like notUnderscore).1 taken with
          ⟨character, at_, holding, rfl⟩ | ⟨otherUnderscore, _⟩
        · exact .starStep ((separatedItem_some like notUnderscore).2
            (.inr ⟨underscore, character, at_, holding, rfl⟩)) rest
        · simp [characterIs_of otherUnderscore, notUnderscore] at digitAfter

/-- NewspeakNext's `digit ("_"? digit)*` reads its digits separated. -/
theorem CharacterLike.separated_digits (like : CharacterLike text digit holds)
    (notUnderscore : holds '_' = false) :
    DigitsLike true text (separatedDigits digit) holds := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    obtain ⟨middle, first, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, holding, rfl⟩ := like.success first
    exact .intro at_ holding ((separatedStar_some like notUnderscore).1 rest.sequence_single)
  · rintro ⟨at_, holding, rest⟩
    exact .sequenceStep (like.taken at_ holding)
      (.sequenceStep ((separatedStar_some like notUnderscore).2 rest) .sequenceEmpty)
  · intro matched
    cases matched with
    | sequenceFails failed => exact like.failure failed
    | sequenceStep _ rest =>
      cases rest with
      | sequenceFails failed => exact failed.star_some.elim
      | sequenceStep _ empty => cases empty.sequence_nil
  · intro absent
    exact .sequenceFails (like.absent absent)

end Separated

theorem characterLike_hexadecimalDigit {text : String} :
    CharacterLike text (.rule .hexadecimalDigit) isHexadecimalDigit :=
  (characterLike_rule (name := .hexadecimalDigit)
    (characterLike_choice_cons characterLike_digit
      (characterLike_choice_cons characterLike_range characterLike_choice_nil))).congr
    (fun character => by simp [isHexadecimalDigit, inRange])

theorem characterLike_octalDigit {text : String} :
    CharacterLike text (.rule .octalDigit) isOctalDigit :=
  (characterLike_rule (name := .octalDigit) characterLike_range).congr
    (fun character => by simp [isOctalDigit, inRange])

theorem characterLike_binaryDigit {text : String} :
    CharacterLike text (.rule .binaryDigit) isBinaryDigit :=
  (characterLike_rule (name := .binaryDigit)
    (characterLike_choice_cons characterLike_spelled
      (characterLike_choice_cons characterLike_spelled characterLike_choice_nil))).congr
    (fun character => by simp [isBinaryDigit])

theorem digits_like {text : String} : DigitsLike true text (.rule .digits) isDigit :=
  DigitsLike.rule (characterLike_digit.separated_digits rfl)

theorem extendedDigits_like {text : String} :
    DigitsLike true text (.rule .extendedDigits) isExtendedDigit :=
  DigitsLike.rule (characterLike_extendedDigit.separated_digits rfl)

/-! ### Fractions and exponents -/

/-- A fraction's expression, `"." digits` over the digits
`digitsLike` reads. -/
abbrev fractionExpression (digits : CharacterExpression) : CharacterExpression :=
  .sequence [.literal ['.'], digits]

theorem fraction_fails {separated : Bool} {text : String} {digits : CharacterExpression}
    {isDigitOf : Char → Bool} (digitsLike : DigitsLike separated text digits isDigitOf)
    {position : Nat} :
    Matches text position (fractionExpression digits) none ↔
      fractionFollows text isDigitOf position = false := by
  constructor
  · intro matched
    cases matched with
    | sequenceFails noDot => simp [fractionFollows, characterLike_spelled.failure noDot]
    | sequenceStep dot rest =>
      obtain ⟨character, at_, isDot, rfl⟩ := characterLike_spelled.success dot
      simp at isDot
      subst isDot
      cases rest with
      | sequenceFails noDigit =>
        have noDigit : characterIs text (position + 1) isDigitOf = false :=
          (digitsLike _).2.1 noDigit
        simp [fractionFollows, characterIs_of at_, noDigit]
      | sequenceStep _ empty => cases empty.sequence_nil
  · intro incomplete
    cases dot : characterIs text position (· == '.')
    · exact .sequenceFails (characterLike_spelled.absent dot)
    · cases at_ : characterAt text position with
      | none => simp [characterIs, at_] at dot
      | some character =>
        rw [characterIs_of at_] at dot
        simp at dot
        subst dot
        have noDigit : characterIs text (position + 1) isDigitOf = false := by
          simpa [fractionFollows, characterIs_of at_] using incomplete
        exact .sequenceStep (characterLike_spelled.taken (holds := (· == '.')) at_ (by simp))
          (.sequenceFails ((digitsLike _).2.2 noDigit))

theorem fraction_matches {separated : Bool} {text : String} {digits : CharacterExpression}
    {isDigitOf : Char → Bool} (digitsLike : DigitsLike separated text digits isDigitOf)
    {position stop : Nat} :
    Matches text position (.optional (fractionExpression digits)) (some stop) ↔
      Fraction separated text isDigitOf position stop := by
  constructor
  · intro matched
    rcases matched.optional_cases with taken | ⟨rfl, failed⟩
    · obtain ⟨middle, dot, rest⟩ := taken.sequence_cons_some
      obtain ⟨character, at_, isDot, rfl⟩ := characterLike_spelled.success dot
      simp at isDot
      subst isDot
      exact .taken at_ (((digitsLike _).1 _).1 rest.sequence_single)
    · exact .absent ((fraction_fails digitsLike).1 failed)
  · intro fraction
    cases fraction with
    | taken dot run =>
      exact .optionalTaken (.sequenceStep
        (characterLike_spelled.taken (holds := (· == '.')) dot (by simp))
        (.sequenceStep (((digitsLike _).1 _).2 run) .sequenceEmpty))
    | absent incomplete => exact .optionalAbsent ((fraction_fails digitsLike).2 incomplete)

theorem minus_not_digit {text : String} {position : Nat}
    (at_ : characterAt text position = some '-') : characterIs text position isDigit = false := by
  rw [characterIs_of at_]
  rfl

section Exponent

variable {separated : Bool} {text : String} {name : LexicalName} {digits : CharacterExpression}

/-- An exponent's production is `"e" "-"? digits` over `digits`:
Newspeak3's `exponent` and NewspeakNext's `nextExponent`. -/
def ExponentShape (name : LexicalName) (digits : CharacterExpression) : Prop :=
  production name = .sequence [.literal ['e'], .optional (.literal ['-']), digits]

theorem exponent_some (shape : ExponentShape name digits)
    (digitsLike : DigitsLike separated text digits isDigit) {position stop : Nat} :
    Matches text position (production name) (some stop) ↔
      ∃ digitsStart, characterAt text position = some 'e' ∧
        OptionalMinus text (position + 1) digitsStart ∧
        Digits separated text isDigit digitsStart stop := by
  rw [shape]
  constructor
  · intro matched
    obtain ⟨middle, letter, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isE, rfl⟩ := characterLike_spelled.success letter
    simp at isE
    subst isE
    obtain ⟨digitsStart, sign, rest⟩ := rest.sequence_cons_some
    exact ⟨digitsStart, at_, optionalMinus_matches.1 sign,
      ((digitsLike _).1 _).1 rest.sequence_single⟩
  · rintro ⟨digitsStart, at_, sign, run⟩
    exact .sequenceStep (characterLike_spelled.taken (holds := (· == 'e')) at_ (by simp))
      (.sequenceStep (optionalMinus_matches.2 sign)
        (.sequenceStep (((digitsLike _).1 _).2 run) .sequenceEmpty))

theorem exponent_fails (shape : ExponentShape name digits)
    (digitsLike : DigitsLike separated text digits isDigit) {position : Nat} :
    Matches text position (production name) none ↔ exponentFollows text position = false := by
  rw [shape]
  constructor
  · intro matched
    cases matched with
    | sequenceFails noE => simp [exponentFollows, characterLike_spelled.failure noE]
    | sequenceStep letter rest =>
      obtain ⟨character, at_, isE, rfl⟩ := characterLike_spelled.success letter
      simp at isE
      subst isE
      have one : 'e'.utf8Size = 1 := rfl
      rw [one] at rest
      cases rest with
      | sequenceFails signFailed => exact signFailed.optional_some.elim
      | sequenceStep sign rest =>
        cases rest with
        | sequenceStep _ empty => cases empty.sequence_nil
        | sequenceFails digitsFailed =>
          have noDigit := (digitsLike _).2.1 digitsFailed
          rcases sign.optional_cases with taken | ⟨rfl, failed⟩
          · obtain ⟨minus, minusAt, isMinus, rfl⟩ := characterLike_spelled.success taken
            simp at isMinus
            subst isMinus
            have later : characterIs text (position + 2) isDigit = false := noDigit
            simp [exponentFollows, characterIs_of at_, minus_not_digit minusAt,
              characterIs_of minusAt, later]
          · have noMinus := characterLike_spelled.failure failed
            simp [exponentFollows, characterIs_of at_, noDigit, noMinus]
  · intro incomplete
    cases letter : characterIs text position (· == 'e')
    · exact .sequenceFails (characterLike_spelled.absent letter)
    · cases at_ : characterAt text position with
      | none => simp [characterIs, at_] at letter
      | some character =>
        rw [characterIs_of at_] at letter
        simp at letter
        subst letter
        have taken := characterLike_spelled.taken (holds := (· == 'e')) at_ (by simp)
        have one : 'e'.utf8Size = 1 := rfl
        rw [one] at taken
        simp only [exponentFollows, characterIs_of at_, beq_self_eq_true, Bool.true_and,
          Bool.or_eq_false_iff, Bool.and_eq_false_iff] at incomplete
        obtain ⟨noDigit, minusOrDigit⟩ := incomplete
        cases minus : characterAt text (position + 1) with
        | some next =>
          by_cases isMinus : next = '-'
          · subst isMinus
            have noLater : characterIs text (position + 1 + '-'.utf8Size) isDigit = false := by
              rcases minusOrDigit with notMinus | noLater
              · rw [characterIs_of minus] at notMinus
                simp at notMinus
              · exact noLater
            exact .sequenceStep taken (.sequenceStep
              (.optionalTaken (characterLike_spelled.taken (holds := (· == '-')) minus (by simp)))
              (.sequenceFails ((digitsLike _).2.2 noLater)))
          · exact .sequenceStep taken (.sequenceStep
              (.optionalAbsent (characterLike_spelled.absent
                (by rw [characterIs_of minus]; simpa using isMinus)))
              (.sequenceFails ((digitsLike _).2.2 noDigit)))
        | none =>
          exact .sequenceStep taken (.sequenceStep
            (.optionalAbsent (characterLike_spelled.absent (by simp [characterIs, minus])))
            (.sequenceFails ((digitsLike _).2.2 noDigit)))

theorem exponent_matches (shape : ExponentShape name digits)
    (digitsLike : DigitsLike separated text digits isDigit) {position stop : Nat} :
    Matches text position (.optional (.rule name)) (some stop) ↔
      Exponent separated text position stop := by
  constructor
  · intro matched
    rcases matched.optional_cases with taken | ⟨rfl, failed⟩
    · obtain ⟨digitsStart, at_, sign, run⟩ :=
        (exponent_some shape digitsLike).1 (Matches.rule_iff.1 taken)
      exact .taken at_ sign run
    · exact .absent ((exponent_fails shape digitsLike).1 (Matches.rule_iff.1 failed))
  · intro exponent
    cases exponent with
    | taken letter sign run =>
      exact .optionalTaken (.rule ((exponent_some shape digitsLike).2 ⟨_, letter, sign, run⟩))
    | absent incomplete =>
      exact .optionalAbsent (.rule ((exponent_fails shape digitsLike).2 incomplete))

end Exponent

/-! ### The numbers -/

section Numbers

variable {separated : Bool} {text : String}

/-- A decimal number's production, `"-"? digits ("." digits)?
exponent?`, over `digits` and the exponent `exponentName`. -/
theorem decimalShape_matches {expression digits : CharacterExpression}
    {exponentName : LexicalName} {exponentDigits : CharacterExpression}
    (shape : expression = .sequence [.optional (.literal ['-']), digits,
      .optional (fractionExpression digits), .optional (.rule exponentName)])
    (digitsLike : DigitsLike separated text digits isDigit)
    (exponentShape : ExponentShape exponentName exponentDigits)
    (exponentDigitsLike : DigitsLike separated text exponentDigits isDigit) {start stop : Nat} :
    Matches text start expression (some stop) ↔
      ∃ digitsStart, OptionalMinus text start digitsStart ∧
        DecimalNumber separated text digitsStart stop := by
  subst shape
  constructor
  · intro matched
    obtain ⟨digitsStart, sign, rest⟩ := matched.sequence_cons_some
    obtain ⟨integerStop, integer, rest⟩ := rest.sequence_cons_some
    obtain ⟨fractionStop, fraction, rest⟩ := rest.sequence_cons_some
    exact ⟨digitsStart, optionalMinus_matches.1 sign,
      .intro (((digitsLike _).1 _).1 integer) ((fraction_matches digitsLike).1 fraction)
        ((exponent_matches exponentShape exponentDigitsLike).1 rest.sequence_single)⟩
  · rintro ⟨digitsStart, sign, integer, fraction, exponent⟩
    exact .sequenceStep (optionalMinus_matches.2 sign)
      (.sequenceStep (((digitsLike _).1 _).2 integer)
        (.sequenceStep ((fraction_matches digitsLike).2 fraction)
          (.sequenceStep ((exponent_matches exponentShape exponentDigitsLike).2 exponent)
            .sequenceEmpty)))

/-- A radix number's production, `digits "r" "-"? extendedDigits ("."
extendedDigits)? exponent?`. -/
theorem radixShape_matches {expression digits extendedDigits : CharacterExpression}
    {exponentName : LexicalName} {exponentDigits : CharacterExpression}
    (shape : expression = .sequence [digits, .literal ['r'], .optional (.literal ['-']),
      extendedDigits, .optional (fractionExpression extendedDigits),
      .optional (.rule exponentName)])
    (digitsLike : DigitsLike separated text digits isDigit)
    (extendedLike : DigitsLike separated text extendedDigits isExtendedDigit)
    (exponentShape : ExponentShape exponentName exponentDigits)
    (exponentDigitsLike : DigitsLike separated text exponentDigits isDigit) {start stop : Nat} :
    Matches text start expression (some stop) ↔ RadixNumber separated text start stop := by
  subst shape
  constructor
  · intro matched
    obtain ⟨radixStop, radix, rest⟩ := matched.sequence_cons_some
    obtain ⟨letterStop, letter, rest⟩ := rest.sequence_cons_some
    obtain ⟨character, at_, isR, rfl⟩ := characterLike_spelled.success letter
    simp at isR
    subst isR
    obtain ⟨digitsStart, sign, rest⟩ := rest.sequence_cons_some
    obtain ⟨integerStop, integer, rest⟩ := rest.sequence_cons_some
    obtain ⟨fractionStop, fraction, rest⟩ := rest.sequence_cons_some
    exact .intro (((digitsLike _).1 _).1 radix) at_ (optionalMinus_matches.1 sign)
      (((extendedLike _).1 _).1 integer) ((fraction_matches extendedLike).1 fraction)
      ((exponent_matches exponentShape exponentDigitsLike).1 rest.sequence_single)
  · rintro ⟨radix, letter, sign, integer, fraction, exponent⟩
    exact .sequenceStep (((digitsLike _).1 _).2 radix)
      (.sequenceStep (characterLike_spelled.taken (holds := (· == 'r')) letter (by simp))
        (.sequenceStep (optionalMinus_matches.2 sign)
          (.sequenceStep (((extendedLike _).1 _).2 integer)
            (.sequenceStep ((fraction_matches extendedLike).2 fraction)
              (.sequenceStep ((exponent_matches exponentShape exponentDigitsLike).2 exponent)
                .sequenceEmpty)))))

/-- A base prefix's letter and its digits, `"x" hexadecimalDigits` and
its neighbours. -/
theorem baseShape_matches {letter : Char} {digits : CharacterExpression}
    {isBaseDigit : Char → Bool} (prefixes : baseDigits letter = some isBaseDigit)
    (like : DigitsLike true text digits isBaseDigit) {position stop : Nat} :
    Matches text position (.sequence [.literal [letter], digits]) (some stop) ↔
      characterAt text position = some letter ∧
        Digits true text isBaseDigit (position + 1) stop := by
  have size := (baseDigits_letter prefixes).2.2.2
  constructor
  · intro matched
    obtain ⟨middle, first, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isLetter, rfl⟩ := characterLike_spelled.success first
    simp at isLetter
    subst isLetter
    rw [size] at rest
    exact ⟨at_, ((like _).1 _).1 rest.sequence_single⟩
  · rintro ⟨at_, run⟩
    have taken := characterLike_spelled.taken (holds := (· == letter)) at_ (by simp)
    rw [size] at taken
    exact .sequenceStep taken (.sequenceStep (((like _).1 _).2 run) .sequenceEmpty)

/-- A base whose letter does not stand fails. -/
theorem baseShape_fails {letter : Char} {digits : CharacterExpression} {position : Nat}
    (absent : characterIs text position (· == letter) = false) :
    Matches text position (.sequence [.literal [letter], digits]) none :=
  .sequenceFails (characterLike_spelled.absent absent)

end Numbers

/-- `decimalNumber ← "-"? digit+ ("." digit+)? exponent?` is a
`DecimalNumber` after an optional `-`: the segmentation reads that `-`
as a piece of its own joined to the number (`r[lex.number.sign]`). -/
-- spec: lex.number
-- spec: lex.number.sign
theorem decimalNumber_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .decimalNumber) (some stop) ↔
      ∃ digitsStart, OptionalMinus text start digitsStart ∧
        DecimalNumber false text digitsStart stop := by
  rw [Matches.rule_iff]
  exact decimalShape_matches rfl characterLike_digit.plus_digits (exponentName := .exponent)
    rfl characterLike_digit.plus_digits

/-- `radixNumber ← digit+ "r" "-"? extendedDigit+ ("." extendedDigit+)? exponent?`
is `RadixNumber`. -/
-- spec: lex.number.radix
theorem radixNumber_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .radixNumber) (some stop) ↔ RadixNumber false text start stop := by
  rw [Matches.rule_iff]
  exact radixShape_matches rfl characterLike_digit.plus_digits
    characterLike_extendedDigit.plus_digits (exponentName := .exponent) rfl
    characterLike_digit.plus_digits

/-- `nextDecimalNumber ← "-"? digits ("." digits)? nextExponent?`, with
`digits ← digit ("_"? digit)*`, is NewspeakNext's `DecimalNumber`, its
digits separated, after an optional `-`. -/
-- spec: lex.next.number.separator
theorem nextDecimalNumber_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .nextDecimalNumber) (some stop) ↔
      ∃ digitsStart, OptionalMinus text start digitsStart ∧
        DecimalNumber true text digitsStart stop := by
  rw [Matches.rule_iff]
  exact decimalShape_matches rfl digits_like (exponentName := .nextExponent) rfl digits_like

/-- `nextRadixNumber ← digits "r" "-"? extendedDigits ("."
extendedDigits)? nextExponent?` is NewspeakNext's `RadixNumber`. -/
-- spec: lex.next.number.separator
theorem nextRadixNumber_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .nextRadixNumber) (some stop) ↔
      RadixNumber true text start stop := by
  rw [Matches.rule_iff]
  exact radixShape_matches rfl digits_like extendedDigits_like (exponentName := .nextExponent)
    rfl digits_like

/-- `prefixedNumber ← "-"? "0" ("x" hexadecimalDigits | "o" octalDigits
| "b" binaryDigits)` is a `PrefixedNumber` after an optional `-`, read
as a decimal number's sign is (`r[lex.number.sign]`). -/
-- spec: lex.next.number.prefix
theorem prefixedNumber_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .prefixedNumber) (some stop) ↔
      ∃ digitsStart, OptionalMinus text start digitsStart ∧
        PrefixedNumber text digitsStart stop := by
  rw [Matches.rule_iff]
  have hexadecimal : DigitsLike true text (.rule .hexadecimalDigits) isHexadecimalDigit :=
    DigitsLike.rule (characterLike_hexadecimalDigit.separated_digits rfl)
  have octal : DigitsLike true text (.rule .octalDigits) isOctalDigit :=
    DigitsLike.rule (characterLike_octalDigit.separated_digits rfl)
  have binary : DigitsLike true text (.rule .binaryDigits) isBinaryDigit :=
    DigitsLike.rule (characterLike_binaryDigit.separated_digits rfl)
  constructor
  · intro matched
    obtain ⟨digitsStart, sign, rest⟩ := matched.sequence_cons_some
    obtain ⟨zeroStop, zero, rest⟩ := rest.sequence_cons_some
    obtain ⟨character, zeroAt, isZero, rfl⟩ := characterLike_spelled.success zero
    simp at isZero
    subst isZero
    have chosen := rest.sequence_single
    refine ⟨digitsStart, optionalMinus_matches.1 sign, ?_⟩
    cases chosen with
    | choiceFirst taken =>
      obtain ⟨letterAt, run⟩ := (baseShape_matches rfl hexadecimal).1 taken
      exact .intro zeroAt letterAt rfl run
    | choiceNext _ chosen =>
      cases chosen with
      | choiceFirst taken =>
        obtain ⟨letterAt, run⟩ := (baseShape_matches rfl octal).1 taken
        exact .intro zeroAt letterAt rfl run
      | choiceNext _ chosen =>
        cases chosen with
        | choiceFirst taken =>
          obtain ⟨letterAt, run⟩ := (baseShape_matches rfl binary).1 taken
          exact .intro zeroAt letterAt rfl run
        | choiceNext _ chosen => cases chosen.choice_nil
  · rintro ⟨digitsStart, sign, ⟨zeroAt, letterAt, prefixes, run⟩⟩
    have zero := characterLike_spelled.taken (holds := (· == '0')) zeroAt (by simp)
    refine .sequenceStep (optionalMinus_matches.2 sign) (.sequenceStep zero
      (.sequenceStep ?_ .sequenceEmpty))
    replace letterAt : characterAt text (digitsStart + '0'.utf8Size) = _ := letterAt
    unfold baseDigits at prefixes
    split at prefixes
    · cases prefixes
      exact .choiceFirst ((baseShape_matches rfl hexadecimal).2 ⟨letterAt, run⟩)
    · cases prefixes
      exact .choiceNext (baseShape_fails (by rw [characterIs_of letterAt]; rfl))
        (.choiceFirst ((baseShape_matches rfl octal).2 ⟨letterAt, run⟩))
    · cases prefixes
      exact .choiceNext (baseShape_fails (by rw [characterIs_of letterAt]; rfl))
        (.choiceNext (baseShape_fails (by rw [characterIs_of letterAt]; rfl))
          (.choiceFirst ((baseShape_matches rfl binary).2 ⟨letterAt, run⟩)))
    · cases prefixes

/-! ## Strings -/

/-- A single-quoted string's item, `"''" | !"'" any`. -/
abbrev singleQuotedItem : CharacterExpression :=
  .choice [.literal ['\'', '\''], .sequence [.notFollowedBy (.literal ['\'']), .any]]

theorem characterLike_notQuote {text : String} :
    CharacterLike text (.sequence [.notFollowedBy (.literal ['\'']), .any])
      (fun character => !(character == '\'')) :=
  characterLike_unless characterLike_spelled

theorem standsAt_cons_of_other {text : String} {position : Nat} {character other : Char}
    {rest : List Char} (at_ : characterAt text position = some other) (different : other ≠ character) :
    standsAt text position (character :: rest) = false := by
  cases stands : standsAt text position (character :: rest)
  · rfl
  · exact absurd (same_character at_ (standsAt_head stands)) different

theorem singleQuotedRest_of_star {text : String} {position stop : Nat}
    (matched : Matches text position (.star singleQuotedItem) (some stop))
    (quote : characterAt text stop = some '\'') : SingleQuotedRest text position (stop + 1) := by
  generalize shape : CharacterExpression.star singleQuotedItem = written at matched
  generalize outcome : (some stop : Option Nat) = result at matched
  induction matched generalizing stop with
  | starStop failed =>
    cases shape
    cases outcome
    cases failed with
    | choiceNext doubledFailed _ =>
      have single := doubledFailed.literal_result
      split at single
      · cases single
      · rename_i notDoubled
        exact .close quote (by simpa [doubledQuote] using notDoubled)
  | starStep taken _ _ restIh =>
    cases shape
    cases taken with
    | choiceFirst doubled =>
      obtain ⟨stands, rfl⟩ := doubled.literal_some
      exact .doubled stands (restIh quote rfl outcome)
    | choiceNext _ later =>
      obtain ⟨character, at_, notQuote, rfl⟩ := characterLike_notQuote.success later.choice_single
      exact .character at_ (by simpa using notQuote) (restIh quote rfl outcome)
  | _ => cases shape

theorem star_of_singleQuotedRest {text : String} {position stop : Nat}
    (rest : SingleQuotedRest text position stop) :
    ∃ quoteAt, Matches text position (.star singleQuotedItem) (some quoteAt) ∧
      characterAt text quoteAt = some '\'' ∧ stop = quoteAt + 1 := by
  induction rest with
  | close quote single =>
    refine ⟨_, .starStop ?_, quote, rfl⟩
    exact .choiceNext (.literalAbsent single)
      (.choiceNext (characterLike_notQuote.absent (by rw [characterIs_of quote]; rfl)) .choiceEmpty)
  | doubled quotes _ restIh =>
    obtain ⟨quoteAt, matched, quote, rfl⟩ := restIh
    exact ⟨quoteAt, .starStep (.choiceFirst (.literalStands quotes)) matched, quote, rfl⟩
  | character at_ notQuote _ restIh =>
    obtain ⟨quoteAt, matched, quote, rfl⟩ := restIh
    refine ⟨quoteAt, .starStep (.choiceNext (.literalAbsent (standsAt_cons_of_other at_ notQuote))
      (.choiceFirst (characterLike_notQuote.taken at_ (by simpa using notQuote)))) matched,
      quote, rfl⟩

/-- `singleQuotedString ← "'" ("''" | !"'" any)* "'"` is a quote and a
`SingleQuotedRest`. -/
-- spec: lex.string.single-quoted
theorem singleQuotedString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .singleQuotedString) (some stop) ↔
      characterAt text start = some '\'' ∧ SingleQuotedRest text (start + 1) stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, opening, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isQuote, rfl⟩ := characterLike_spelled.success opening
    simp at isQuote
    subst isQuote
    obtain ⟨quoteAt, items, rest⟩ := rest.sequence_cons_some
    obtain ⟨closing, closingAt, isQuote, rfl⟩ := characterLike_spelled.success rest.sequence_single
    simp at isQuote
    subst isQuote
    exact ⟨at_, singleQuotedRest_of_star items closingAt⟩
  · rintro ⟨at_, rest⟩
    obtain ⟨quoteAt, items, quote, rfl⟩ := star_of_singleQuotedRest rest
    exact .sequenceStep (characterLike_spelled.taken (holds := (· == '\'')) at_ (by simp))
      (.sequenceStep items
        (.sequenceStep (characterLike_spelled.taken (holds := (· == '\'')) quote (by simp))
          .sequenceEmpty))

theorem characterLike_notDoubleQuote {text : String} :
    CharacterLike text (.sequence [.notFollowedBy (.literal ['"']), .any])
      (fun character => !(character == '"')) :=
  characterLike_unless characterLike_spelled

theorem doubleQuotedRest_iff {text : String} {position stop : Nat} :
    DoubleQuotedRest text position stop ↔
      ∃ quoteAt, Run text (fun character => !(character == '"')) position quoteAt ∧
        characterAt text quoteAt = some '"' ∧ stop = quoteAt + 1 := by
  constructor
  · intro rest
    induction rest with
    | close quote => exact ⟨_, .stop (by rw [characterIs_of quote]; rfl), quote, rfl⟩
    | character at_ notQuote _ restIh =>
      obtain ⟨quoteAt, run, quote, rfl⟩ := restIh
      exact ⟨quoteAt, .step at_ (by simpa using notQuote) run, quote, rfl⟩
  · rintro ⟨quoteAt, run, quote, rfl⟩
    induction run with
    | stop ends => exact .close quote
    | step at_ notQuote _ restIh =>
      exact .character at_ (by simpa using notQuote) (restIh quote)

/-- The one-character form, `"\"" any "\""`. -/
abbrev oneCharacterString : CharacterExpression :=
  .sequence [.literal ['"'], .any, .literal ['"']]

theorem oneCharacterString_fails {text : String} {start : Nat}
    (opens : characterAt text start = some '"') :
    Matches text start oneCharacterString none ↔ oneCharacterStringAt text start = false := by
  have opening := characterLike_spelled.taken (holds := (· == '"')) opens (by simp)
  have one : '"'.utf8Size = 1 := rfl
  rw [one] at opening
  constructor
  · intro matched
    cases matched with
    | sequenceFails failed => cases opening.deterministic failed
    | sequenceStep first rest =>
      cases opening.deterministic first
      cases rest with
      | sequenceFails anyFailed =>
        have := characterLike_any.failure anyFailed
        cases at_ : characterAt text (start + 1) with
        | none => simp [oneCharacterStringAt, at_]
        | some character => rw [characterIs_of at_] at this; cases this
      | sequenceStep anyTaken rest =>
        obtain ⟨character, at_, _, rfl⟩ := characterLike_any.success anyTaken
        cases rest with
        | sequenceFails closingFailed =>
          have := characterLike_spelled.failure closingFailed
          cases closing : characterAt text (start + 1 + character.utf8Size) with
          | none => simp [oneCharacterStringAt, at_, closing]
          | some other =>
            rw [characterIs_of closing] at this
            simp at this
            simp [oneCharacterStringAt, at_, closing, this]
        | sequenceStep _ empty => cases empty.sequence_nil
  · intro notOne
    cases at_ : characterAt text (start + 1) with
    | none =>
      exact .sequenceStep opening
        (.sequenceFails (characterLike_any.absent (by simp [characterIs, at_])))
    | some character =>
      have closing : characterIs text (start + 1 + character.utf8Size) (· == '"') = false := by
        simp only [oneCharacterStringAt, at_] at notOne
        cases closingAt : characterAt text (start + 1 + character.utf8Size) with
        | none => simp [characterIs, closingAt]
        | some other =>
          rw [closingAt] at notOne
          simpa [characterIs, closingAt] using notOne
      exact .sequenceStep opening (.sequenceStep (characterLike_any.taken at_ rfl)
        (.sequenceFails (characterLike_spelled.absent closing)))

/-- `doubleQuotedString ← "\"" any "\"" | "\"" (!"\"" any)* "\""` is
`DoubleQuoted`. -/
-- spec: lex.string.double-quoted
-- spec: lex.string.one-character
theorem doubleQuotedString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .doubleQuotedString) (some stop) ↔ DoubleQuoted text start stop := by
  rw [Matches.rule_iff]
  have one : '"'.utf8Size = 1 := rfl
  constructor
  · intro matched
    cases matched with
    | choiceFirst taken =>
      obtain ⟨middle, opening, rest⟩ := taken.sequence_cons_some
      obtain ⟨quote, opens, isQuote, rfl⟩ := characterLike_spelled.success opening
      simp at isQuote
      subst isQuote
      obtain ⟨innerStop, inner, rest⟩ := rest.sequence_cons_some
      obtain ⟨character, innerAt, _, rfl⟩ := characterLike_any.success inner
      obtain ⟨closing, closingAt, isQuote, rfl⟩ :=
        characterLike_spelled.success rest.sequence_single
      simp at isQuote
      subst isQuote
      rw [one] at innerAt closingAt ⊢
      have := DoubleQuoted.oneCharacter (text := text) opens innerAt closingAt
      have same : start + 1 + character.utf8Size + 1 = start + 2 + character.utf8Size := by omega
      rw [same]
      exact this
    | choiceNext firstFailed later =>
      have general := later.choice_single
      obtain ⟨middle, opening, rest⟩ := general.sequence_cons_some
      obtain ⟨quote, opens, isQuote, rfl⟩ := characterLike_spelled.success opening
      simp at isQuote
      subst isQuote
      obtain ⟨quoteAt, items, rest⟩ := rest.sequence_cons_some
      obtain ⟨closing, closingAt, isQuote, rfl⟩ :=
        characterLike_spelled.success rest.sequence_single
      simp at isQuote
      subst isQuote
      rw [one] at items ⊢
      exact .general opens ((oneCharacterString_fails opens).1 firstFailed)
        (doubleQuotedRest_iff.2 ⟨quoteAt, characterLike_notDoubleQuote.star_run items,
          closingAt, rfl⟩)
  · intro string
    cases string with
    | @oneCharacter character opens inner closes =>
      have opening := characterLike_spelled.taken (holds := (· == '"')) opens (by simp)
      rw [one] at opening
      have taken : Matches text start oneCharacterString
          (some (start + 1 + character.utf8Size + '"'.utf8Size)) :=
        .sequenceStep opening (.sequenceStep (characterLike_any.taken inner rfl)
          (.sequenceStep (characterLike_spelled.taken (holds := (· == '"')) closes (by simp))
            .sequenceEmpty))
      rw [one, show start + 1 + character.utf8Size + 1 = start + 2 + character.utf8Size by omega]
        at taken
      exact .choiceFirst taken
    | general opens notOne rest =>
      obtain ⟨quoteAt, run, quote, rfl⟩ := doubleQuotedRest_iff.1 rest
      have opening := characterLike_spelled.taken (holds := (· == '"')) opens (by simp)
      rw [one] at opening
      exact .choiceNext ((oneCharacterString_fails opens).2 notOne)
        (.choiceFirst (.sequenceStep opening (.sequenceStep (characterLike_notDoubleQuote.run_star run)
          (.sequenceStep (characterLike_spelled.taken (holds := (· == '"')) quote (by simp))
            .sequenceEmpty))))

/-! ## Block comments -/

/-- A block comment's item, `blockComment | !("*)" | "(*") any`. -/
abbrev commentItem : CharacterExpression :=
  .choice [.rule .blockComment,
    .sequence [.notFollowedBy (.choice [.literal ['*', ')'], .literal ['(', '*']]), .any]]

/-- `!("*)" | "(*")`'s choice fails where neither stands. -/
theorem commentMarks_fail {text : String} {position : Nat}
    (opensNothing : standsAt text position commentOpening = false)
    (closesNothing : standsAt text position commentClosing = false) :
    Matches text position (.choice [.literal ['*', ')'], .literal ['(', '*']]) none :=
  .choiceNext (.literalAbsent closesNothing) (.choiceNext (.literalAbsent opensNothing) .choiceEmpty)

/-- A block comment does not begin where `(*` does not stand. -/
theorem blockComment_fails {text : String} {position : Nat}
    (opensNothing : standsAt text position commentOpening = false) :
    Matches text position (.rule .blockComment) none :=
  .rule (.sequenceFails (.literalAbsent opensNothing))

theorem star_of_commentItems {text : String} {position stop : Nat}
    (items : CommentItems text position stop) :
    standsAt text stop commentClosing = true →
      Matches text position (.star commentItem) (some stop) := by
  induction items with
  | @empty position =>
    intro closes
    have opensNothing : standsAt text position commentOpening = false := by
      cases opens : standsAt text position commentOpening
      · rfl
      · exact (opening_not_closing opens closes).elim
    exact .starStop (.choiceNext (blockComment_fails opensNothing)
      (.choiceNext (.sequenceFails (.notFails (.choiceFirst (.literalStands closes))))
        .choiceEmpty))
  | nested opens _ innerCloses _ innerIh restIh =>
    intro closes
    exact .starStep (.choiceFirst (.rule (.sequenceStep (.literalStands opens)
      (.sequenceStep (innerIh innerCloses) (.sequenceStep (.literalStands innerCloses)
        .sequenceEmpty))))) (restIh closes)
  | character first opensNothing closesNothing _ restIh =>
    intro closes
    exact .starStep (.choiceNext (blockComment_fails opensNothing)
      (.choiceFirst (.sequenceStep (.notSucceeds (commentMarks_fail opensNothing closesNothing))
        (.sequenceStep (characterLike_any.taken first rfl) .sequenceEmpty)))) (restIh closes)

theorem blockComment_inverted {text : String} {start stop : Nat}
    (matched : Matches text start (.rule .blockComment) (some stop)) :
    ∃ middle, standsAt text start commentOpening = true ∧
      Matches text (start + 2) (.star commentItem) (some middle) ∧
      standsAt text middle commentClosing = true ∧ stop = middle + 2 := by
  obtain ⟨openingStop, opening, rest⟩ := (Matches.rule_iff.1 matched).sequence_cons_some
  obtain ⟨opens, rfl⟩ := opening.literal_some
  obtain ⟨middle, items, rest⟩ := rest.sequence_cons_some
  obtain ⟨closes, rfl⟩ := rest.sequence_single.literal_some
  exact ⟨middle, opens, items, closes, rfl⟩

theorem commentItems_of_matches : ∀ (bound : Nat),
    (∀ {start stop : Nat}, stop ≤ start + bound →
      Matches text start (.rule .blockComment) (some stop) → BlockComment text start stop) ∧
    (∀ {position stop : Nat}, stop ≤ position + bound →
      Matches text position (.star commentItem) (some stop) → CommentItems text position stop)
  | 0 => by
    refine ⟨fun bounded matched => ?_, fun bounded matched => ?_⟩
    · obtain ⟨middle, _, items, _, rfl⟩ := blockComment_inverted matched
      have := items.le rfl
      omega
    · cases matched with
      | starStop => exact .empty
      | starStep item rest =>
        have later := rest.le rfl
        cases item with
        | choiceFirst nested =>
          obtain ⟨middle, _, items, _, rfl⟩ := blockComment_inverted nested
          have := items.le rfl
          omega
        | choiceNext _ single =>
          obtain ⟨middle, notMarks, rest'⟩ := single.choice_single.sequence_cons_some
          obtain ⟨rfl, _⟩ := notMarks.not_stop
          obtain ⟨character, _, _, rfl⟩ := characterLike_any.success rest'.sequence_single
          have positive := Char.utf8Size_pos character
          omega
  | bound + 1 => by
    obtain ⟨_, starIh⟩ := commentItems_of_matches bound
    have commentClaim : ∀ {start stop : Nat}, stop ≤ start + (bound + 1) →
        Matches text start (.rule .blockComment) (some stop) → BlockComment text start stop := by
      intro start stop bounded matched
      obtain ⟨middle, opens, items, closes, rfl⟩ := blockComment_inverted matched
      exact .intro opens (starIh (by have := items.le rfl; omega) items) closes
    refine ⟨commentClaim, fun bounded matched => ?_⟩
    cases matched with
    | starStop => exact .empty
    | starStep item rest =>
      cases item with
      | choiceFirst nested =>
        obtain ⟨middle, opens, items, closes, rfl⟩ := blockComment_inverted nested
        have inner := items.le rfl
        have later := rest.le rfl
        have comment := commentClaim (by omega) nested
        cases comment with
        | intro _ innerItems _ =>
          exact .nested opens innerItems closes (starIh (by omega) rest)
      | choiceNext _ single =>
        obtain ⟨middle, notMarks, rest'⟩ := single.choice_single.sequence_cons_some
        obtain ⟨rfl, marksFailed⟩ := notMarks.not_stop
        obtain ⟨character, at_, _, rfl⟩ := characterLike_any.success rest'.sequence_single
        have positive := Char.utf8Size_pos character
        have later := rest.le rfl
        cases marksFailed with
        | choiceNext closingFailed rest'' =>
          cases rest'' with
          | choiceNext openingFailed _ =>
            exact .character at_ (by simpa [commentOpening] using openingFailed.literal_result)
              (by simpa [commentClosing] using closingFailed.literal_result)
              (starIh (by omega) rest)

/-- `blockComment ← "(*" (blockComment | !("*)" | "(*") any)* "*)"` is
`BlockComment`. -/
-- spec: lex.comment.block
theorem blockComment_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .blockComment) (some stop) ↔ BlockComment text start stop := by
  constructor
  · intro matched
    exact (commentItems_of_matches (stop - start)).1 (by omega) matched
  · rintro ⟨opens, items, closes⟩
    exact .rule (.sequenceStep (.literalStands opens)
      (.sequenceStep (star_of_commentItems items closes)
        (.sequenceStep (.literalStands closes) .sequenceEmpty)))

/-! ## Metadata comments -/

theorem run_dropWhile {text : String} {holds : Char → Bool} {position stop : Nat}
    (run : Run text holds position stop) :
    ∀ {characters : List Char}, restAt text position = some characters →
      restAt text stop = some (characters.dropWhile holds) := by
  induction run with
  | stop ends =>
    intro characters located
    cases characters with
    | nil => simpa using located
    | cons character after =>
      rw [characterIs_of_rest located] at ends
      simp only [List.head?_cons, Option.any_some] at ends
      simp [ends, located]
  | step first holding _ restIh =>
    intro characters located
    cases characters with
    | nil => simp [characterAt_of located] at first
    | cons character after =>
      rw [characterAt_of located] at first
      simp only [List.head?_cons, Option.some.injEq] at first
      subst first
      simpa [holding] using restIh (restAt_step located)

theorem run_of_dropWhile {text : String} (holds : Char → Bool) :
    ∀ (characters : List Char) {position : Nat}, restAt text position = some characters →
      ∃ stop, Run text holds position stop ∧ restAt text stop = some (characters.dropWhile holds)
  | [], position, located =>
    ⟨position, .stop (by simp [characterIs_of_rest located]), by simpa using located⟩
  | character :: after, position, located => by
    cases holding : holds character
    · exact ⟨position, .stop (by simp [characterIs_of_rest located, holding]),
        by simp [holding, located]⟩
    · obtain ⟨stop, run, rest⟩ := run_of_dropWhile holds after (restAt_step located)
      exact ⟨stop, .step (by simp [characterAt_of located]) holding run, by simpa [holding] using rest⟩

/-- `metadataText ← whitespace* ":" tag ":" payload`, `tag ← (!(whitespace | ":") any)+`
and `payload ← any*` read a block comment's text, between `(*` and
`*)`, exactly where `isMetadataText` says it makes the comment a
metadata comment. -/
-- spec: lex.comment.metadata
theorem metadataText_matches (characters : List Char) :
    isMetadataText characters = true ↔
      ∃ stop, Matches (String.ofList characters) 0 (.rule .metadataText) (some stop) := by
  have located : restAt (String.ofList characters) 0 = some characters := by
    simp [restAt, suffixAt]
  constructor
  · intro metadata
    obtain ⟨spaceStop, spaces, afterSpaces⟩ := run_of_dropWhile isWhitespace characters located
    unfold isMetadataText at metadata
    split at metadata
    · rename_i afterColon dropped
      rw [dropped] at afterSpaces
      simp only [Bool.and_eq_true, Bool.not_eq_true', beq_iff_eq] at metadata
      obtain ⟨nonempty, secondColon⟩ := metadata
      have colonAt : characterAt (String.ofList characters) spaceStop = some ':' := by
        simp [characterAt_of afterSpaces]
      have tagStart := restAt_step afterSpaces
      cases afterColon with
      | nil => simp at nonempty
      | cons first after =>
        cases tagFirst : isTagCharacter first
        · simp [tagFirst] at nonempty
        · have firstAt : characterAt (String.ofList characters) (spaceStop + ':'.utf8Size) =
              some first := by simp [characterAt_of tagStart]
          obtain ⟨tagStop, tagRun, afterTag⟩ :=
            run_of_dropWhile isTagCharacter after (restAt_step tagStart)
          simp only [List.dropWhile_cons, tagFirst, ite_true] at secondColon
          cases remaining : after.dropWhile isTagCharacter with
          | nil => simp [remaining] at secondColon
          | cons colon rest =>
            rw [remaining] at secondColon afterTag
            simp only [List.head?_cons, Option.some.injEq] at secondColon
            subst secondColon
            have closingAt : characterAt (String.ofList characters) tagStop = some ':' := by
              simp [characterAt_of afterTag]
            obtain ⟨payloadStop, payloadRun, _⟩ :=
              run_of_dropWhile (fun _ => true) rest (restAt_step afterTag)
            exact ⟨payloadStop, .rule (.sequenceStep (characterLike_class.run_star spaces)
              (.sequenceStep (characterLike_spelled.taken (holds := (· == ':')) colonAt (by simp))
                (.sequenceStep (.rule ((characterLike_tagCharacter.plus_run).2
                    (.intro firstAt tagFirst tagRun)))
                  (.sequenceStep
                    (characterLike_spelled.taken (holds := (· == ':')) closingAt (by simp))
                    (.sequenceStep (.rule (characterLike_any.run_star payloadRun))
                      .sequenceEmpty)))))⟩
    · simp at metadata
  · rintro ⟨stop, matched⟩
    obtain ⟨spaceStop, spaces, rest⟩ := (Matches.rule_iff.1 matched).sequence_cons_some
    have afterSpaces := run_dropWhile (characterLike_class.star_run spaces) located
    obtain ⟨colonStop, colon, rest⟩ := rest.sequence_cons_some
    obtain ⟨colonCharacter, colonAt, isColon, rfl⟩ := characterLike_spelled.success colon
    simp at isColon
    subst isColon
    obtain ⟨tagStop, tag, rest⟩ := rest.sequence_cons_some
    obtain ⟨firstAt, tagFirst, tagRun⟩ :=
      (characterLike_tagCharacter.plus_run).1 (Matches.rule_iff.1 tag)
    obtain ⟨closingStop, closing, _⟩ := rest.sequence_cons_some
    obtain ⟨closingCharacter, closingAt, isColon, rfl⟩ := characterLike_spelled.success closing
    simp at isColon
    subst isColon
    unfold isMetadataText
    cases dropped : characters.dropWhile isWhitespace with
    | nil => rw [dropped] at afterSpaces; simp [characterAt_of afterSpaces] at colonAt
    | cons head afterColon =>
      rw [dropped] at afterSpaces
      rw [characterAt_of afterSpaces] at colonAt
      simp only [List.head?_cons, Option.some.injEq] at colonAt
      subst colonAt
      have tagStart := restAt_step afterSpaces
      cases afterColon with
      | nil => simp [characterAt_of tagStart] at firstAt
      | cons first after =>
        rw [characterAt_of tagStart] at firstAt
        simp only [List.head?_cons, Option.some.injEq] at firstAt
        subst firstAt
        have afterTag := run_dropWhile tagRun (restAt_step tagStart)
        rw [characterAt_of afterTag] at closingAt
        simp [tagFirst]
        cases remaining : after.dropWhile isTagCharacter with
        | nil => rw [remaining] at closingAt; simp at closingAt
        | cons colon rest =>
          rw [remaining] at closingAt
          simpa using closingAt

/-- A block comment is a metadata comment exactly where `metadataText`
reads its text between `(*` and `*)`. -/
-- spec: lex.comment.metadata
theorem metadataComment_matches {text : String} {start stop : Nat} :
    isMetadataComment text start stop = true ↔
      ∃ readStop, Matches (String.ofList (charactersBetween text (start + 2) (stop - 2))) 0
        (.rule .metadataText) (some readStop) :=
  metadataText_matches _

/-! ## Symbols -/

theorem identifier_total {text : String} (position : Nat) :
    ∃ result, Matches text position (.rule .identifier) result := by
  rcases characterLike_identifierStart.decide (text := text) position with
    ⟨character, at_, _, taken⟩ | ⟨_, failed⟩
  · obtain ⟨rest, located⟩ := restAt_of_characterAt at_
    obtain ⟨stop, run, _⟩ := run_of_dropWhile isIdentifierPart rest (restAt_step located)
    exact ⟨_, .rule (.sequenceStep taken
      (.sequenceStep (characterLike_identifierPart.run_star run) .sequenceEmpty))⟩
  · exact ⟨_, .rule (.sequenceFails failed)⟩

theorem keyword_total {text : String} (position : Nat) :
    ∃ result, Matches text position (.rule .keyword) result := by
  obtain ⟨result, name⟩ := identifier_total (text := text) position
  cases result with
  | none => exact ⟨_, .rule (.sequenceFails name)⟩
  | some nameStop =>
    rcases characterLike_spelled (character := ':').decide (text := text) nameStop with
      ⟨_, _, _, colon⟩ | ⟨_, noColon⟩
    · rcases characterLike_colonOrEquals.decide (text := text) _ with
        ⟨_, _, _, follows⟩ | ⟨_, alone⟩
      · exact ⟨_, .rule (.sequenceStep name (.sequenceStep colon
          (.sequenceFails (.notFails follows))))⟩
      · exact ⟨_, .rule (.sequenceStep name (.sequenceStep colon
          (.sequenceStep (.notSucceeds alone) .sequenceEmpty)))⟩
    · exact ⟨_, .rule (.sequenceStep name (.sequenceFails noColon))⟩

theorem Keyword.advances {text : String} {start stop : Nat} (keyword : Keyword text start stop) :
    start < stop := by
  cases keyword with
  | intro name _ _ =>
    have := (identifier_matches.2 name).le rfl
    omega

theorem star_of_keywords_le {text : String} {start stop : Nat}
    (keywords : Keywords text start stop) : start ≤ stop := by
  induction keywords with
  | one keyword => exact Nat.le_of_lt keyword.advances
  | more keyword _ restIh => exact Nat.le_trans (Nat.le_of_lt keyword.advances) restIh

theorem star_keywords {text : String} {position stop : Nat}
    (matched : Matches text position (.star (.rule .keyword)) (some stop)) :
    (stop = position ∨ Keywords text position stop) ∧
      ∀ other, Keywords text position other → other ≤ stop := by
  generalize shape : CharacterExpression.star (.rule .keyword) = written at matched
  generalize outcome : (some stop : Option Nat) = result at matched
  induction matched generalizing stop with
  | @starStop start _ failed =>
    cases shape
    cases outcome
    refine ⟨.inl rfl, fun other keywords => ?_⟩
    have first : ∃ middle, Keyword text start middle := by
      cases keywords with
      | one keyword => exact ⟨_, keyword⟩
      | more keyword _ => exact ⟨_, keyword⟩
    obtain ⟨middle, keyword⟩ := first
    cases failed.deterministic (keyword_matches.2 keyword)
  | starStep taken rest _ restIh =>
    cases shape
    obtain ⟨chain, longest⟩ := restIh rfl outcome
    have keyword := keyword_matches.1 taken
    refine ⟨.inr ?_, fun other keywords => ?_⟩
    · rcases chain with rfl | chain
      · exact .one keyword
      · exact .more keyword chain
    · cases keywords with
      | one otherKeyword =>
        cases keyword.deterministic otherKeyword
        exact rest.le outcome.symm
      | more otherKeyword otherRest =>
        cases keyword.deterministic otherKeyword
        exact longest _ otherRest
  | _ => cases shape

theorem star_of_keywords {text : String} {position stop : Nat}
    (keywords : Keywords text position stop)
    (longest : ∀ other, Keywords text position other → other ≤ stop) :
    Matches text position (.star (.rule .keyword)) (some stop) := by
  induction keywords with
  | @one start stop keyword =>
    obtain ⟨result, after⟩ := keyword_total (text := text) stop
    cases result with
    | none => exact .starStep (keyword_matches.2 keyword) (.starStop after)
    | some later =>
      have further := longest later (.more keyword (.one (keyword_matches.1 after)))
      have := (keyword_matches.1 after).advances
      omega
  | more keyword _ restIh =>
    exact .starStep (keyword_matches.2 keyword)
      (restIh (fun other chain => longest other (.more keyword chain)))

/-- Every keyword of a chain ends within it. -/
theorem keywords_le {text : String} {start stop middle : Nat} (keywords : Keywords text start stop)
    (keyword : Keyword text start middle) : middle ≤ stop := by
  cases keywords with
  | one first => exact Nat.le_of_eq (keyword.deterministic first)
  | more first rest =>
    cases keyword.deterministic first
    exact (star_of_keywords_le rest)

theorem quote_not_identifierStart : isIdentifierStart '\'' = false := rfl

theorem quote_not_selectorStart : startsBinarySelector '\'' = false := by decide

theorem identifierStart_not_selectorStart {character : Char}
    (begins : isIdentifierStart character = true) : startsBinarySelector character = false := by
  cases selector : startsBinarySelector character
  · rfl
  · simp only [startsBinarySelector, isSpecialCharacter, specialCharacters, Bool.or_eq_true,
      beq_iff_eq, List.contains_eq_mem, List.mem_cons, List.mem_nil_iff, or_false,
      decide_eq_true_eq] at selector
    rcases selector with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl |
      rfl | rfl | rfl | rfl <;> cases begins

/-- What follows a symbol's `#`. -/
abbrev symbolBodyExpression : CharacterExpression :=
  .choice [.rule .singleQuotedString, .plus (.rule .keyword), .rule .identifier,
    .rule .symbolSelector]

theorem SymbolBody.string_first {text : String} {position stop : Nat}
    (body : SymbolBody text position stop) (quote : characterAt text position = some '\'') :
    ∃ rest, body = .string quote rest := by
  cases body with
  | string quote' rest => exact ⟨rest, rfl⟩
  | keywords keywords =>
    obtain ⟨_, name⟩ := keywords.first
    obtain ⟨_, at_, begins⟩ := name.first
    cases same_character quote at_
    cases begins
  | identifier name =>
    obtain ⟨_, at_, begins⟩ := name.first
    cases same_character quote at_
    cases begins
  | selector selector =>
    obtain ⟨_, at_, begins⟩ := selector.first
    cases same_character quote at_
    simp [quote_not_selectorStart] at begins

theorem plus_keywords {text : String} {position stop : Nat}
    (matched : Matches text position (.plus (.rule .keyword)) (some stop)) :
    Keywords text position stop ∧ ∀ other, Keywords text position other → other ≤ stop := by
  cases matched with
  | plusStep taken rest =>
    have keyword := keyword_matches.1 taken
    obtain ⟨chain, longest⟩ := star_keywords rest
    refine ⟨?_, fun other keywords => ?_⟩
    · rcases chain with rfl | chain
      · exact .one keyword
      · exact .more keyword chain
    · cases keywords with
      | one otherKeyword =>
        cases keyword.deterministic otherKeyword
        exact rest.le rfl
      | more otherKeyword otherRest =>
        cases keyword.deterministic otherKeyword
        exact longest _ otherRest

theorem Keywords.keyword_first {text : String} {start stop : Nat}
    (keywords : Keywords text start stop) : ∃ middle, Keyword text start middle := by
  cases keywords with
  | one keyword => exact ⟨_, keyword⟩
  | more keyword _ => exact ⟨_, keyword⟩

theorem plus_keyword_fails {text : String} {position : Nat}
    (failed : Matches text position (.plus (.rule .keyword)) none) {stop : Nat}
    (keywords : Keywords text position stop) : False := by
  obtain ⟨middle, keyword⟩ := keywords.keyword_first
  cases failed with
  | plusFails keywordFailed => cases keywordFailed.deterministic (keyword_matches.2 keyword)
  | plusStep _ rest => exact rest.star_some

theorem quote_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notQuote : character ≠ '\'') :
    Matches text position (.rule .singleQuotedString) none :=
  .rule (.sequenceFails (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notQuote)))

theorem symbolBody_matches {text : String} {position stop : Nat} :
    Matches text position symbolBodyExpression (some stop) ↔
      SymbolBody text position stop ∧ ∀ other, SymbolBody text position other → other ≤ stop := by
  constructor
  · intro matched
    cases matched with
    | choiceFirst string =>
      obtain ⟨quote, rest⟩ := singleQuotedString_matches.1 string
      refine ⟨.string quote rest, fun other body => ?_⟩
      obtain ⟨otherRest, rfl⟩ := body.string_first quote
      exact Nat.le_of_eq (otherRest.deterministic rest)
    | choiceNext stringFailed later =>
      cases later with
      | choiceFirst plus =>
        obtain ⟨keywords, longest⟩ := plus_keywords plus
        obtain ⟨_, name⟩ := keywords.first
        obtain ⟨character, at_, begins⟩ := name.first
        refine ⟨.keywords keywords, fun other body => ?_⟩
        cases body with
        | string quote _ => cases same_character at_ quote; cases begins
        | keywords otherKeywords => exact longest _ otherKeywords
        | identifier otherName =>
          obtain ⟨middle, keyword⟩ := keywords.keyword_first
          have bound := keywords_le keywords keyword
          cases keyword with
          | intro keywordName _ _ =>
            cases keywordName.deterministic otherName
            omega
        | selector selector =>
          obtain ⟨_, selectorAt, selectorBegins⟩ := selector.first
          cases same_character at_ selectorAt
          rw [identifierStart_not_selectorStart begins] at selectorBegins
          cases selectorBegins
      | choiceNext plusFailed later =>
        cases later with
        | choiceFirst identifier =>
          have name := identifier_matches.1 identifier
          obtain ⟨character, at_, begins⟩ := name.first
          refine ⟨.identifier name, fun other body => ?_⟩
          cases body with
          | string quote _ => cases same_character at_ quote; cases begins
          | keywords otherKeywords => exact (plus_keyword_fails plusFailed otherKeywords).elim
          | identifier otherName => exact Nat.le_of_eq (otherName.deterministic name)
          | selector selector =>
            obtain ⟨_, selectorAt, selectorBegins⟩ := selector.first
            cases same_character at_ selectorAt
            rw [identifierStart_not_selectorStart begins] at selectorBegins
            cases selectorBegins
        | choiceNext identifierFailed later =>
          have selector := symbolSelector_matches.1 later.choice_single
          refine ⟨.selector selector, fun other body => ?_⟩
          cases body with
          | string quote rest =>
            cases stringFailed.deterministic (singleQuotedString_matches.2 ⟨quote, rest⟩)
          | keywords otherKeywords => exact (plus_keyword_fails plusFailed otherKeywords).elim
          | identifier otherName =>
            cases identifierFailed.deterministic (identifier_matches.2 otherName)
          | selector otherSelector => exact Nat.le_of_eq (otherSelector.deterministic selector)
  · rintro ⟨body, longest⟩
    cases body with
    | string quote rest => exact .choiceFirst (singleQuotedString_matches.2 ⟨quote, rest⟩)
    | keywords keywords =>
      obtain ⟨_, name⟩ := keywords.first
      obtain ⟨character, at_, begins⟩ := name.first
      have notQuote : character ≠ '\'' := by
        rintro rfl
        cases begins
      have star := star_of_keywords keywords (fun other chain => longest other (.keywords chain))
      have plus : Matches text position (.plus (.rule .keyword)) (some stop) := by
        cases star with
        | starStop failed =>
          obtain ⟨_, keyword⟩ := keywords.keyword_first
          cases failed.deterministic (keyword_matches.2 keyword)
        | starStep taken rest => exact .plusStep taken rest
      exact .choiceNext (quote_absent at_ notQuote) (.choiceFirst plus)
    | identifier name =>
      obtain ⟨character, at_, begins⟩ := name.first
      have notQuote : character ≠ '\'' := by
        rintro rfl
        cases begins
      obtain ⟨result, keywordResult⟩ := keyword_total (text := text) position
      cases result with
      | none =>
        exact .choiceNext (quote_absent at_ notQuote)
          (.choiceNext (.plusFails keywordResult) (.choiceFirst (identifier_matches.2 name)))
      | some later =>
        have keyword := keyword_matches.1 keywordResult
        have bound := longest later (.keywords (.one keyword))
        cases keyword with
        | intro keywordName _ _ =>
          cases keywordName.deterministic name
          omega
    | selector selector =>
      obtain ⟨character, at_, begins⟩ := selector.first
      have notQuote : character ≠ '\'' := by
        rintro rfl
        simp [quote_not_selectorStart] at begins
      have notIdentifier : ∀ {other}, Identifier text position other → False := by
        intro other otherName
        obtain ⟨_, nameAt, nameBegins⟩ := otherName.first
        cases same_character at_ nameAt
        rw [identifierStart_not_selectorStart nameBegins] at begins
        cases begins
      obtain ⟨keywordResult, keywordMatched⟩ := keyword_total (text := text) position
      obtain ⟨identifierResult, identifierMatched⟩ := identifier_total (text := text) position
      cases keywordResult with
      | some later =>
        cases keyword_matches.1 keywordMatched with
        | intro keywordName _ _ => exact (notIdentifier keywordName).elim
      | none =>
        cases identifierResult with
        | some later => exact (notIdentifier (identifier_matches.1 identifierMatched)).elim
        | none =>
          exact .choiceNext (quote_absent at_ notQuote) (.choiceNext (.plusFails keywordMatched)
            (.choiceNext identifierMatched
              (.choiceFirst (symbolSelector_matches.2 selector))))

/-- `symbol ← "#" (singleQuotedString | keyword+ | identifier | symbolSelector)`
is a `#` and the longest `SymbolBody` after it: the ordered choice
takes `keyword+` before `identifier`, which is the longer reading where
both are, as the segmentation's longest candidate does. -/
-- spec: lex.symbol
theorem symbol_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .symbol) (some stop) ↔
      characterAt text start = some '#' ∧ SymbolBody text (start + 1) stop ∧
        ∀ other, SymbolBody text (start + 1) other → other ≤ stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, hash, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isHash, rfl⟩ := characterLike_spelled.success hash
    simp at isHash
    subst isHash
    exact ⟨at_, symbolBody_matches.1 rest.sequence_single⟩
  · rintro ⟨at_, body, longest⟩
    exact .sequenceStep (characterLike_spelled.taken (holds := (· == '#')) at_ (by simp))
      (.sequenceStep (symbolBody_matches.2 ⟨body, longest⟩) .sequenceEmpty)

end FormalModel.Lexical
