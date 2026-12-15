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
`singleQuotedString_matches`, `doubleQuotedString_matches`,
`symbol_matches`, and NewspeakNext's `nextString_matches`,
`multiLineString_matches`, `rawString_matches`,
`rawMultiLineString_matches`, `nextSymbol_matches`, and the pieces of an
interpolated string, `stringHead_matches`, `singleQuotedPart_matches`,
`doubleQuotedPart_matches`, `linePart_matches`, `multiLinePart_matches`,
`singleQuotedEnd_matches`, `doubleQuotedEnd_matches` and
`multiLineEnd_matches`, the one-character productions `letter`, `digit`,
`extendedDigit` and `lineBreak` through `CharacterLike`. Where the
segmentation reads a production otherwise, the theorem says how: a
decimal number's `-` is a piece of its own joined to it
(`r[lex.number.sign]`), and a symbol's ordered choice takes the longest
of the bodies the segmentation's relation allows, which its longest
candidate takes. A raw string's production captures its `#`s and reads
them again at its end; `rawString_matches` and
`rawMultiLineString_matches` read the capture as the count of `#`s the
segmentation's relations name.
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

/-! ## NewspeakNext's strings -/

theorem characterLike_lineBreak {text : String} :
    CharacterLike text (.rule .lineBreak) isLineBreak :=
  (characterLike_rule (name := .lineBreak)
    (characterLike_choice_cons characterLike_spelled
      (characterLike_choice_cons characterLike_spelled characterLike_choice_nil))).congr
    (fun character => by simp [isLineBreak])

/-- A NewspeakNext string's plain character, `!(quote | "\\" | lineBreak) any`. -/
theorem characterLike_nextStringCharacter {text : String} {quote : Char} :
    CharacterLike text
      (.sequence [.notFollowedBy (.choice [.literal [quote], .literal ['\\'], .rule .lineBreak]),
        .any])
      (fun character => !(character == quote) && !(character == '\\') && !isLineBreak character) :=
  (characterLike_unless (characterLike_choice_cons characterLike_spelled
    (characterLike_choice_cons characterLike_spelled
      (characterLike_choice_cons characterLike_lineBreak characterLike_choice_nil)))).congr
    (fun character => by simp [Bool.not_or, Bool.and_assoc])

/-- A NewspeakNext string's item, `escape | !(quote | "\\" | lineBreak) any`. -/
abbrev nextStringItem (quote : Char) : CharacterExpression :=
  .choice [.rule .escape,
    .sequence [.notFollowedBy (.choice [.literal [quote], .literal ['\\'], .rule .lineBreak]), .any]]

/-- No escape begins at a character other than `\`. -/
theorem escape_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notBackslash : character ≠ '\\') :
    Matches text position (.rule .escape) none :=
  .rule (production_escape ▸ .sequenceFails
    (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notBackslash)))

theorem nextStringRest_of_star {text : String} {quote : Char} {position stop : Nat}
    (matched : Matches text position (.star (nextStringItem quote)) (some stop))
    (closing : characterAt text stop = some quote) :
    NextStringRest quote text position (stop + quote.utf8Size) := by
  generalize shape : CharacterExpression.star (nextStringItem quote) = written at matched
  generalize outcome : (some stop : Option Nat) = result at matched
  induction matched generalizing stop with
  | starStop _ =>
    cases shape
    cases outcome
    exact .close closing
  | starStep taken _ _ restIh =>
    cases shape
    cases taken with
    | choiceFirst escaped => exact .escape escaped (restIh closing rfl outcome)
    | choiceNext _ later =>
      obtain ⟨character, at_, plain, rfl⟩ :=
        characterLike_nextStringCharacter.success later.choice_single
      simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true, beq_eq_false_iff_ne,
        ne_eq] at plain
      exact .character at_ plain.1.1 plain.1.2 plain.2 (restIh closing rfl outcome)
  | _ => cases shape

theorem star_of_nextStringRest {text : String} {quote : Char} {position stop : Nat}
    (notBackslash : quote ≠ '\\') (rest : NextStringRest quote text position stop) :
    ∃ quoteAt, Matches text position (.star (nextStringItem quote)) (some quoteAt) ∧
      characterAt text quoteAt = some quote ∧ stop = quoteAt + quote.utf8Size := by
  induction rest with
  | close closes =>
    refine ⟨_, .starStop ?_, closes, rfl⟩
    exact .choiceNext (escape_absent closes notBackslash)
      (.choiceNext (characterLike_nextStringCharacter.absent (by rw [characterIs_of closes]; simp))
        .choiceEmpty)
  | escape escaped _ restIh =>
    obtain ⟨quoteAt, matched, closes, rfl⟩ := restIh
    exact ⟨quoteAt, .starStep (.choiceFirst escaped) matched, closes, rfl⟩
  | character at_ notQuote notCharacterBackslash notLineBreak _ restIh =>
    obtain ⟨quoteAt, matched, closes, rfl⟩ := restIh
    refine ⟨quoteAt, .starStep (.choiceNext (escape_absent at_ notCharacterBackslash)
      (.choiceFirst (characterLike_nextStringCharacter.taken at_ ?_))) matched, closes, rfl⟩
    simp [notQuote, notCharacterBackslash, notLineBreak]

/-- `quote (escape | !(quote | "\\" | lineBreak) any)* quote` is the
quote and a `NextStringRest` after it. -/
theorem quotedOnOneLine_matches {text : String} {quote : Char} {start stop : Nat}
    (notBackslash : quote ≠ '\\') (oneByte : quote.utf8Size = 1) :
    Matches text start (quotedOnOneLine quote) (some stop) ↔
      characterAt text start = some quote ∧ NextStringRest quote text (start + 1) stop := by
  unfold quotedOnOneLine
  constructor
  · intro matched
    obtain ⟨middle, opening, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isQuote, rfl⟩ := characterLike_spelled.success opening
    simp only [beq_iff_eq] at isQuote
    subst isQuote
    obtain ⟨quoteAt, items, rest⟩ := rest.sequence_cons_some
    obtain ⟨closing, closingAt, isQuote, rfl⟩ := characterLike_spelled.success rest.sequence_single
    simp only [beq_iff_eq] at isQuote
    subst isQuote
    rw [oneByte] at items
    exact ⟨at_, nextStringRest_of_star items closingAt⟩
  · rintro ⟨at_, rest⟩
    obtain ⟨quoteAt, items, closes, rfl⟩ := star_of_nextStringRest notBackslash rest
    have opening := characterLike_spelled.taken (holds := (· == quote)) at_ (by simp)
    rw [oneByte] at opening
    exact .sequenceStep opening
      (.sequenceStep items
        (.sequenceStep (characterLike_spelled.taken (holds := (· == quote)) closes (by simp))
          .sequenceEmpty))

/-- `"\"" … "\""` where no `"""` stands, a one-line string between
double quotes, is the quote and a `NextStringRest` after it
(`r[lex.next.string.multi-line]`). -/
theorem doubleQuotedOnOneLine_matches {text : String} {start stop : Nat} :
    Matches text start doubleQuotedOnOneLine (some stop) ↔
      characterAt text start = some '"' ∧ standsAt text start tripleQuote = false ∧
        NextStringRest '"' text (start + 1) stop := by
  unfold doubleQuotedOnOneLine
  constructor
  · intro matched
    obtain ⟨middle, notTriple, rest⟩ := matched.sequence_cons_some
    have decided := Matches.not_literal_iff.mp notTriple
    cases triple : standsAt text start tripleQuote
    · simp only [triple, Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at decided
      subst decided
      obtain ⟨quote, string⟩ := (quotedOnOneLine_matches (by decide) rfl).1 rest.sequence_single
      exact ⟨quote, rfl, string⟩
    · simp [triple] at decided
  · rintro ⟨quote, notTriple, string⟩
    exact .sequenceStep (Matches.not_literal_iff.mpr (by simp [notTriple]))
      (.sequenceStep ((quotedOnOneLine_matches (by decide) rfl).2 ⟨quote, string⟩) .sequenceEmpty)

/-- A NewspeakNext string after its opening quote, either quote, a
double quote where no `"""` stands. -/
def NextQuoted (text : String) (start stop : Nat) : Prop :=
  (characterAt text start = some '\'' ∧ NextStringRest '\'' text (start + 1) stop) ∨
    (characterAt text start = some '"' ∧ standsAt text start tripleQuote = false ∧
      NextStringRest '"' text (start + 1) stop)

/-- `nextString ← "'" … "'" | "\"" … "\""`, each quote's string on one
line with its escapes taken, is a quote and a `NextStringRest` of that
quote after it. -/
-- spec: lex.next.string
-- spec: lex.next.string.escape
-- spec: lex.next.string.one-line
theorem nextString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .nextString) (some stop) ↔ NextQuoted text start stop := by
  rw [Matches.rule_iff]
  show Matches text start (.choice [quotedOnOneLine '\'', doubleQuotedOnOneLine]) (some stop) ↔ _
  constructor
  · intro matched
    cases matched with
    | choiceFirst single => exact .inl ((quotedOnOneLine_matches (by decide) rfl).1 single)
    | choiceNext _ later => exact .inr (doubleQuotedOnOneLine_matches.1 later.choice_single)
  · rintro (single | double)
    · exact .choiceFirst ((quotedOnOneLine_matches (by decide) rfl).2 single)
    · refine .choiceNext ?_ (.choiceFirst (doubleQuotedOnOneLine_matches.2 double))
      unfold quotedOnOneLine
      exact .sequenceFails
        (characterLike_spelled.absent (by rw [characterIs_of double.1]; decide))

/-- No NewspeakNext string begins at a character that is no quote. -/
theorem nextString_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notQuote : character ≠ '\'')
    (notDoubleQuote : character ≠ '"') :
    Matches text position (.rule .nextString) none := by
  refine .rule ?_
  show Matches text position (.choice [quotedOnOneLine '\'', doubleQuotedOnOneLine]) none
  have notTriple : standsAt text position tripleQuote = false := by
    rw [show tripleQuote = '"' :: ['"', '"'] from rfl, standsAt_cons]
    simp [at_, notDoubleQuote]
  unfold doubleQuotedOnOneLine quotedOnOneLine
  exact .choiceNext
    (.sequenceFails (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notQuote)))
    (.choiceNext (.sequenceStep (.notSucceeds (.literalAbsent notTriple))
      (.sequenceFails (.sequenceFails
        (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notDoubleQuote)))))
      .choiceEmpty)

theorem NextQuoted.deterministic {text : String} {start stop otherStop : Nat}
    (first : NextQuoted text start stop) (second : NextQuoted text start otherStop) :
    stop = otherStop := by
  rcases first with ⟨at_, rest⟩ | ⟨at_, _, rest⟩ <;>
    rcases second with ⟨otherAt, otherRest⟩ | ⟨otherAt, _, otherRest⟩
  · exact rest.deterministic (by decide) otherRest
  · cases same_character at_ otherAt
  · cases same_character at_ otherAt
  · exact rest.deterministic (by decide) otherRest

/-! ## NewspeakNext's multi-line strings -/

/-- A closing line's indentation and its `"""`, `indentation "\"\"\""`. -/
abbrev closingPattern : CharacterExpression := .sequence [.rule .indentation, .literal tripleQuote]

/-- A multi-line string line's item, `escape | !("\"\"\"" | "\\" | lineBreak) any`. -/
abbrev lineItem : CharacterExpression :=
  .choice [.rule .escape,
    .sequence [.notFollowedBy (.choice [.literal tripleQuote, .literal ['\\'], .rule .lineBreak]),
      .any]]

/-- A multi-line string line's end,
`continuation !(indentation "\"\"\"") | lineEnding`. -/
abbrev lineEnd : CharacterExpression :=
  .choice [.sequence [.rule .continuation, .notFollowedBy closingPattern], .rule .lineEnding]

theorem production_multiLineLine :
    production .multiLineLine = .sequence [.notFollowedBy closingPattern, .star lineItem, lineEnd] :=
  rfl

theorem production_multiLineString :
    production .multiLineString = .sequence [.literal tripleQuote, .rule .lineEnding,
      .star (.rule .multiLineLine), .rule .indentation, .literal tripleQuote] := rfl

theorem characterLike_indentationItem {text : String} :
    CharacterLike text (.choice [.literal [' '], .literal ['\t']]) isIndentation :=
  (characterLike_choice_cons characterLike_spelled
    (characterLike_choice_cons characterLike_spelled characterLike_choice_nil)).congr
    (fun character => by simp [isIndentation])

theorem indentation_some {text : String} {position stop : Nat} :
    Matches text position (.rule .indentation) (some stop) ↔ Run text isIndentation position stop := by
  rw [Matches.rule_iff]
  exact ⟨characterLike_indentationItem.star_run, characterLike_indentationItem.run_star⟩

theorem indentation_total {text : String} (position : Nat) :
    ∃ stop, Matches text position (.rule .indentation) (some stop) := by
  cases restAt_located : restAt text position with
  | none =>
    refine ⟨position, indentation_some.2 (.stop ?_)⟩
    simp [characterIs, characterAt, restAt_located]
  | some characters =>
    obtain ⟨stop, run, _⟩ := run_of_dropWhile isIndentation characters restAt_located
    exact ⟨stop, indentation_some.2 run⟩

/-- A run of spaces and tabs that a closing delimiter follows -- `"""`,
or a multi-line raw string's -- is the closing line's indentation, as
`MultiLineLines.closing` and `RawLines.closing` name it. -/
theorem closing_of_run {text : String} {position stop : Nat} {closing : List Char}
    (run : Run text isIndentation position stop) (closes : standsAt text stop closing = true) :
    ∃ indentation, indentation.all isIndentation = true ∧
      standsAt text position (indentation ++ closing) = true ∧
      stop = position + byteLength indentation := by
  induction run with
  | stop _ => exact ⟨[], rfl, by simpa using closes, by simp [byteLength]⟩
  | @step position character _ first holding _ inductionHypothesis =>
    obtain ⟨indentation, indented, stands, same⟩ := inductionHypothesis closes
    refine ⟨character :: indentation, by simp [holding, indented], ?_, by
      rw [byteLength_cons]; omega⟩
    rw [List.cons_append, standsAt_cons]
    simp [first, stands]

theorem run_of_closing {text : String} {position : Nat} {closing : List Char}
    (quoted : closing.head? = some '"') :
    ∀ {indentation : List Char}, indentation.all isIndentation = true →
      standsAt text position (indentation ++ closing) = true →
      Run text isIndentation position (position + byteLength indentation) ∧
        standsAt text (position + byteLength indentation) closing = true
  | [], _, stands => by
    refine ⟨.stop ?_, by simpa [byteLength] using stands⟩
    obtain ⟨more, rfl⟩ : ∃ more, closing = '"' :: more := by
      cases closing with
      | nil => cases quoted
      | cons first more =>
        simp only [List.head?_cons, Option.some.injEq] at quoted
        exact ⟨more, by rw [quoted]⟩
    have quote := standsAt_head (character := '"') (rest := more) (by simpa using stands)
    simp [characterIs_of quote, isIndentation]
  | character :: indentation, indented, stands => by
    simp only [List.all_cons, Bool.and_eq_true] at indented
    rw [List.cons_append, standsAt_cons] at stands
    simp only [Bool.and_eq_true, beq_iff_eq] at stands
    obtain ⟨run, closes⟩ :=
      run_of_closing (position := position + character.utf8Size) quoted indented.2 stands.2
    rw [byteLength_cons, ← Nat.add_assoc]
    exact ⟨.step stands.1 indented.1 run, closes⟩

theorem closingPattern_some {text : String} {position stop : Nat} :
    Matches text position closingPattern (some stop) ↔
      ∃ indentation, indentation.all isIndentation = true ∧
        standsAt text position (indentation ++ tripleQuote) = true ∧
        stop = position + byteLength (indentation ++ tripleQuote) := by
  constructor
  · intro matched
    obtain ⟨middle, indentation, rest⟩ := matched.sequence_cons_some
    obtain ⟨closes, rfl⟩ := rest.sequence_single.literal_some
    obtain ⟨found, indented, stands, rfl⟩ := closing_of_run (indentation_some.1 indentation) closes
    refine ⟨found, indented, stands, ?_⟩
    simp only [byteLength, List.map_append, List.sum_append] at *
    omega
  · rintro ⟨indentation, indented, stands, rfl⟩
    obtain ⟨run, closes⟩ := run_of_closing rfl indented stands
    have := Matches.sequenceStep (indentation_some.2 run)
      (.sequenceStep (.literalStands closes) .sequenceEmpty)
    simp only [byteLength, List.map_append, List.sum_append, Nat.add_assoc] at this ⊢
    exact this

/-- `closesAt` reads a closing line as `closingPattern` does. -/
theorem closesAt_of_run {text : String} {position stop : Nat}
    (run : Run text isIndentation position stop) :
    closesAt text position = standsAt text stop tripleQuote := by
  cases located : restAt text position with
  | none =>
    have : stop = position := by
      cases run with
      | stop => rfl
      | step first => simp [characterAt, located] at first
    subst this
    simp [closesAt, standsAt, located]
  | some characters =>
    have dropped := run_dropWhile run located
    simp [closesAt, standsAt, located, dropped]

theorem closingPattern_none {text : String} {position : Nat} :
    Matches text position closingPattern none ↔ closesAt text position = false := by
  obtain ⟨stop, indentation⟩ := indentation_total (text := text) position
  have run := indentation_some.1 indentation
  rw [closesAt_of_run run]
  constructor
  · intro matched
    cases matched with
    | sequenceFails failed => cases failed.deterministic indentation
    | sequenceStep first rest =>
      cases first.deterministic indentation
      cases rest with
      | sequenceFails absent =>
        cases absent with
        | literalAbsent absent => exact absent
      | sequenceStep taken empty => cases empty.sequence_nil
  · intro absent
    exact .sequenceStep indentation (.sequenceFails (.literalAbsent absent))

theorem lineEnding_some {text : String} {position stop : Nat} :
    Matches text position (.rule .lineEnding) (some stop) ↔ LineEnding text position stop := by
  rw [Matches.rule_iff]
  show Matches text position (.choice [.literal ['\r', '\n'], .literal ['\n'], .literal ['\r']])
    (some stop) ↔ _
  constructor
  · intro matched
    cases matched with
    | choiceFirst crlf =>
      obtain ⟨stands, rfl⟩ := crlf.literal_some
      exact .carriageReturnLineFeed stands
    | choiceNext crlfAbsent later =>
      cases later with
      | choiceFirst lineFeed =>
        obtain ⟨stands, rfl⟩ := lineFeed.literal_some
        exact .lineFeed (standsAt_single.1 stands)
      | choiceNext _ last =>
        obtain ⟨stands, rfl⟩ := last.choice_single.literal_some
        cases crlfAbsent with
        | literalAbsent alone => exact .carriageReturn (standsAt_single.1 stands) alone
  · intro ending
    cases ending with
    | carriageReturnLineFeed stands => exact .choiceFirst (.literalStands stands)
    | lineFeed first =>
      refine .choiceNext (.literalAbsent ?_) (.choiceFirst (.literalStands (standsAt_single.2 first)))
      rw [standsAt_cons]
      simp [first]
    | carriageReturn first alone =>
      refine .choiceNext (.literalAbsent alone) (.choiceNext (.literalAbsent ?_)
        (.choiceFirst (.literalStands (standsAt_single.2 first))))
      rw [standsAt_cons]
      simp [first]

theorem lineEnding_none {text : String} {position : Nat}
    (notBreak : characterIs text position isLineBreak = false) :
    Matches text position (.rule .lineEnding) none := by
  have absent : ∀ character, isLineBreak character = true →
      standsAt text position [character] = false := by
    intro character breaks
    cases stands : standsAt text position [character]
    · rfl
    · rw [characterIs_of (standsAt_single.1 stands), breaks] at notBreak
      cases notBreak
  have crlfAbsent : standsAt text position ['\r', '\n'] = false := by
    cases stands : standsAt text position ['\r', '\n']
    · rfl
    · rw [characterIs_of (standsAt_head stands)] at notBreak
      cases notBreak
  exact .rule (.choiceNext (.literalAbsent crlfAbsent) (.choiceNext (.literalAbsent (absent _ rfl))
    (.choiceNext (.literalAbsent (absent _ rfl)) .choiceEmpty)))

/-- `continuation ← "\\" indentation lineEnding` is `Continuation`. -/
-- spec: lex.next.string.continuation
theorem continuation_some {text : String} {position stop : Nat} :
    Matches text position (.rule .continuation) (some stop) ↔ Continuation text position stop := by
  rw [Matches.rule_iff]
  show Matches text position (.sequence [.literal ['\\'], .rule .indentation, .rule .lineEnding])
    (some stop) ↔ _
  constructor
  · intro matched
    obtain ⟨middle, backslash, rest⟩ := matched.sequence_cons_some
    obtain ⟨stands, rfl⟩ := backslash.literal_some
    obtain ⟨spacesEnd, spaces, rest⟩ := rest.sequence_cons_some
    exact .intro (standsAt_single.1 stands) (indentation_some.1 spaces)
      (lineEnding_some.1 rest.sequence_single)
  · intro continued
    cases continued with
    | intro backslash spaces ending =>
      exact .sequenceStep (.literalStands (standsAt_single.2 backslash))
        (.sequenceStep (indentation_some.2 spaces)
          (.sequenceStep (lineEnding_some.2 ending) .sequenceEmpty))

theorem continuation_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notBackslash : character ≠ '\\') :
    Matches text position (.rule .continuation) none :=
  .rule (.sequenceFails
    (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notBackslash)))

theorem tripleQuote_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notQuote : character ≠ '"') :
    standsAt text position tripleQuote = false := by
  rw [show tripleQuote = '"' :: ['"', '"'] from rfl, standsAt_cons]
  simp [at_, notQuote]

/-- What a multi-line string's line takes no character at,
`"\"\"\"" | "\\" | lineBreak`. -/
abbrev excludedFromLine : CharacterExpression :=
  .choice [.literal tripleQuote, .literal ['\\'], .rule .lineBreak]

/-- A multi-line string line's plain character,
`!("\"\"\"" | "\\" | lineBreak) any`. -/
abbrev plainCharacter : CharacterExpression := .sequence [.notFollowedBy excludedFromLine, .any]

theorem excludedFromLine_none {text : String} {position : Nat} :
    Matches text position excludedFromLine none ↔
      standsAt text position tripleQuote = false ∧
        characterIs text position (· == '\\') = false ∧
        characterIs text position isLineBreak = false := by
  constructor
  · intro matched
    cases matched with
    | choiceNext triple rest =>
      cases rest with
      | choiceNext backslash rest =>
        cases rest with
        | choiceNext lineBreak _ =>
          cases triple with
          | literalAbsent tripleAbsent =>
            exact ⟨tripleAbsent, characterLike_spelled.failure backslash,
              characterLike_lineBreak.failure lineBreak⟩
  · rintro ⟨triple, backslash, lineBreak⟩
    exact .choiceNext (.literalAbsent triple) (.choiceNext (characterLike_spelled.absent backslash)
      (.choiceNext (characterLike_lineBreak.absent lineBreak) .choiceEmpty))

theorem plainCharacter_some {text : String} {position stop : Nat} :
    Matches text position plainCharacter (some stop) ↔
      ∃ character, characterAt text position = some character ∧ character ≠ '\\' ∧
        isLineBreak character = false ∧ standsAt text position tripleQuote = false ∧
        stop = position + character.utf8Size := by
  constructor
  · intro matched
    obtain ⟨middle, notExcluded, rest⟩ := matched.sequence_cons_some
    obtain ⟨rfl, excluded⟩ := notExcluded.not_stop
    obtain ⟨triple, backslash, lineBreak⟩ := excludedFromLine_none.1 excluded
    obtain ⟨character, at_, _, rfl⟩ := characterLike_any.success rest.sequence_single
    rw [characterIs_of at_] at backslash lineBreak
    exact ⟨character, at_, by simpa using backslash, lineBreak, triple, rfl⟩
  · rintro ⟨character, at_, notBackslash, notBreak, notTriple, rfl⟩
    refine .sequenceStep (.notSucceeds (excludedFromLine_none.2 ⟨notTriple, ?_, ?_⟩))
      (.sequenceStep (characterLike_any.taken at_ rfl) .sequenceEmpty)
    · rw [characterIs_of at_]
      simpa using notBackslash
    · rw [characterIs_of at_]
      exact notBreak

/-- No escape begins at a continuation's `\`: no escape character is a
space, a tab or a line break. -/
theorem escape_none_before_lineBreak {text : String} {position stop : Nat}
    (continued : Continuation text position stop) :
    Matches text position (.rule .escape) none := by
  obtain ⟨after, located⟩ := restAt_of_characterAt continued.backslash
  cases scanning : escapeEnd ('\\' :: after) position with
  | none => exact escapeEnd_none located scanning
  | some scan => exact (escape_not_continuation (escapeEnd_sound located scanning) continued).elim

theorem lineRest_of_star {text : String} {position middle stop : Nat}
    (matched : Matches text position (.star lineItem) (some middle))
    (ends : Matches text middle lineEnd (some stop)) : LineRest text position stop := by
  generalize shape : CharacterExpression.star lineItem = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    cases ends with
    | choiceFirst continuation =>
      obtain ⟨afterContinuation, continued, rest⟩ := continuation.sequence_cons_some
      obtain ⟨rfl, closingFails⟩ := rest.sequence_single.not_stop
      exact .continuation (continuation_some.1 continued) (closingPattern_none.1 closingFails)
    | choiceNext _ later => exact .ending (lineEnding_some.1 later.choice_single)
  | starStep taken _ _ restIh =>
    cases shape
    cases taken with
    | choiceFirst escaped => exact .escape escaped (restIh ends rfl outcome)
    | choiceNext _ later =>
      obtain ⟨character, at_, notBackslash, notBreak, notTriple, rfl⟩ :=
        plainCharacter_some.1 later.choice_single
      exact .character at_ notBackslash notBreak notTriple (restIh ends rfl outcome)
  | _ => cases shape

theorem star_of_lineRest {text : String} {position stop : Nat} (line : LineRest text position stop) :
    ∃ middle, Matches text position (.star lineItem) (some middle) ∧
      Matches text middle lineEnd (some stop) := by
  induction line with
  | ending ending =>
    obtain ⟨character, at_, breaks⟩ := ending.first
    have notBackslash : character ≠ '\\' := by
      rintro rfl
      cases breaks
    have notQuote : character ≠ '"' := by
      rintro rfl
      cases breaks
    have excluded : Matches text _ excludedFromLine (some (_ + character.utf8Size)) :=
      .choiceNext (.literalAbsent (tripleQuote_absent at_ notQuote))
        (.choiceNext (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notBackslash))
          (.choiceFirst (characterLike_lineBreak.taken at_ breaks)))
    exact ⟨_, .starStop (.choiceNext (escape_absent at_ notBackslash)
      (.choiceNext (.sequenceFails (.notFails excluded)) .choiceEmpty)),
      .choiceNext (.sequenceFails (continuation_absent at_ notBackslash))
        (.choiceFirst (lineEnding_some.2 ending))⟩
  | continuation continued notLast =>
    have backslash := continued.backslash
    have excluded : Matches text _ excludedFromLine (some (_ + '\\'.utf8Size)) :=
      .choiceNext (.literalAbsent (tripleQuote_absent backslash (by decide)))
        (.choiceFirst (characterLike_spelled.taken (holds := (· == '\\')) backslash (by decide)))
    exact ⟨_, .starStop (.choiceNext (escape_none_before_lineBreak continued)
      (.choiceNext (.sequenceFails (.notFails excluded)) .choiceEmpty)),
      .choiceFirst (.sequenceStep (continuation_some.2 continued)
        (.sequenceStep (.notSucceeds (closingPattern_none.2 notLast)) .sequenceEmpty))⟩
  | escape escaped _ restIh =>
    obtain ⟨middle, items, ends⟩ := restIh
    exact ⟨middle, .starStep (.choiceFirst escaped) items, ends⟩
  | character at_ notBackslash notBreak notTriple _ restIh =>
    obtain ⟨middle, items, ends⟩ := restIh
    exact ⟨middle, .starStep (.choiceNext (escape_absent at_ notBackslash)
      (.choiceFirst (plainCharacter_some.2 ⟨_, at_, notBackslash, notBreak, notTriple, rfl⟩)))
      items, ends⟩

theorem multiLineLine_some {text : String} {position stop : Nat} :
    Matches text position (.rule .multiLineLine) (some stop) ↔
      closesAt text position = false ∧ LineRest text position stop := by
  rw [Matches.rule_iff, production_multiLineLine]
  constructor
  · intro matched
    obtain ⟨middle, notClosing, rest⟩ := matched.sequence_cons_some
    obtain ⟨rfl, closingFails⟩ := notClosing.not_stop
    obtain ⟨itemsStop, items, rest⟩ := rest.sequence_cons_some
    exact ⟨closingPattern_none.1 closingFails, lineRest_of_star items rest.sequence_single⟩
  · rintro ⟨notClosing, line⟩
    obtain ⟨middle, items, ends⟩ := star_of_lineRest line
    exact .sequenceStep (.notSucceeds (closingPattern_none.2 notClosing))
      (.sequenceStep items (.sequenceStep ends .sequenceEmpty))

theorem multiLineLine_none_of_closing {text : String} {position : Nat} {indentation : List Char}
    (indented : indentation.all isIndentation = true)
    (closes : standsAt text position (indentation ++ tripleQuote) = true) :
    Matches text position (.rule .multiLineLine) none :=
  .rule (.sequenceFails (.notFails (closingPattern_some.2 ⟨indentation, indented, closes, rfl⟩)))

theorem MultiLineLines.closing_data {text : String} {position closingStart : Nat}
    {starts : List Nat} {indentation : List Char}
    (lines : MultiLineLines text position starts indentation closingStart) :
    indentation.all isIndentation = true ∧
      standsAt text closingStart (indentation ++ tripleQuote) = true := by
  induction lines with
  | closing indented closes => exact ⟨indented, closes⟩
  | line _ _ _ restIh => exact restIh

theorem lines_of_star {text : String} {position closing stop : Nat}
    (matched : Matches text position (.star (.rule .multiLineLine)) (some closing))
    (closes : Matches text closing closingPattern (some stop)) :
    ∃ starts indentation, MultiLineLines text position starts indentation closing ∧
      stop = closing + byteLength (indentation ++ tripleQuote) := by
  generalize shape : CharacterExpression.star (.rule .multiLineLine) = written at matched
  generalize outcome : (some closing : Option Nat) = result at matched
  induction matched generalizing closing with
  | starStop _ =>
    cases shape
    cases outcome
    obtain ⟨indentation, indented, stands, rfl⟩ := closingPattern_some.1 closes
    exact ⟨[], indentation, .closing indented stands, rfl⟩
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨notClosing, line⟩ := multiLineLine_some.1 taken
    obtain ⟨starts, indentation, lines, rfl⟩ := restIh closes rfl outcome
    exact ⟨_, indentation, .line notClosing line lines, rfl⟩
  | _ => cases shape

theorem star_of_lines {text : String} {position closingStart : Nat} {starts : List Nat}
    {indentation : List Char}
    (lines : MultiLineLines text position starts indentation closingStart) :
    Matches text position (.star (.rule .multiLineLine)) (some closingStart) := by
  induction lines with
  | closing indented closes => exact .starStop (multiLineLine_none_of_closing indented closes)
  | line notClosing line _ restIh => exact .starStep (multiLineLine_some.2 ⟨notClosing, line⟩) restIh

/-- A multi-line string as its production reads it: its opening `"""`,
its line break, its lines and its closing line, before the indentation
of its lines is judged. -/
def MultiLineShape (text : String) (start stop : Nat) : Prop :=
  ∃ first starts indentation closingStart, standsAt text start tripleQuote = true ∧
    LineEnding text (start + 3) first ∧ MultiLineLines text first starts indentation closingStart ∧
    stop = closingStart + byteLength (indentation ++ tripleQuote)

/-- `multiLineString ← "\"\"\"" lineEnding multiLineLine* indentation "\"\"\""`,
each line `!(indentation "\"\"\"") (escape | !("\"\"\"" | "\\" | lineBreak) any)*
(continuation | lineEnding)`, is the opening `"""`, a line break and a
`MultiLineLines` to the closing `"""`. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.line-ending
-- spec: lex.next.string.continuation
theorem multiLineString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .multiLineString) (some stop) ↔ MultiLineShape text start stop := by
  rw [Matches.rule_iff, production_multiLineString]
  constructor
  · intro matched
    obtain ⟨afterQuotes, opening, rest⟩ := matched.sequence_cons_some
    obtain ⟨opens, rfl⟩ := opening.literal_some
    obtain ⟨first, ending, rest⟩ := rest.sequence_cons_some
    obtain ⟨closing, lines, rest⟩ := rest.sequence_cons_some
    obtain ⟨starts, indentation, read, rfl⟩ := lines_of_star lines rest
    exact ⟨first, starts, indentation, closing, opens, lineEnding_some.1 ending, read, rfl⟩
  · rintro ⟨first, starts, indentation, closingStart, opens, ending, lines, rfl⟩
    obtain ⟨indented, closes⟩ := lines.closing_data
    exact .sequenceStep (.literalStands opens) (.sequenceStep (lineEnding_some.2 ending)
      (.sequenceStep (star_of_lines lines)
        (closingPattern_some.2 ⟨indentation, indented, closes, rfl⟩)))

/-- A multi-line string is its production's reading whose every line
the closing line's indentation begins or is blank, the condition
`r[lex.next.string.indentation]` states beside the production. -/
-- spec: lex.next.string.multi-line
-- spec: lex.next.string.indentation
theorem multiLineString_iff {text : String} {start stop : Nat} :
    MultiLineString text start stop ↔
      ∃ first starts indentation closingStart, standsAt text start tripleQuote = true ∧
        LineEnding text (start + 3) first ∧
        MultiLineLines text first starts indentation closingStart ∧
        stop = closingStart + byteLength (indentation ++ tripleQuote) ∧
        starts.all (lineIndented text indentation) = true := by
  constructor
  · intro string
    cases string with
    | intro opens ending lines indented => exact ⟨_, _, _, _, opens, ending, lines, rfl, indented⟩
  · rintro ⟨first, starts, indentation, closingStart, opens, ending, lines, rfl, indented⟩
    exact .intro opens ending lines indented

/-! ## NewspeakNext's raw strings -/

theorem standsAt_append_of {text : String} :
    ∀ {position : Nat} {first second : List Char},
      standsAt text position first = true →
      standsAt text (position + byteLength first) second = true →
      standsAt text position (first ++ second) = true
  | position, [], second, _, stands => by simpa [byteLength] using stands
  | position, character :: more, second, stands, rest => by
    rw [standsAt_cons] at stands
    rw [List.cons_append, standsAt_cons]
    simp only [Bool.and_eq_true, beq_iff_eq] at stands ⊢
    refine ⟨stands.1, standsAt_append_of stands.2 ?_⟩
    rw [byteLength_cons, ← Nat.add_assoc] at rest
    exact rest

/-- `expression` reads `spelling` where it stands, and fails where it
does not: a literal, and a raw string's closing delimiter once its `#`s
are read. -/
def ReadsSpelling (text : String) (expression : CharacterExpression) (spelling : List Char) :
    Prop :=
  ∀ position, (∀ stop, Matches text position expression (some stop) ↔
      standsAt text position spelling = true ∧ stop = position + byteLength spelling) ∧
    (Matches text position expression none ↔ standsAt text position spelling = false)

theorem readsSpelling_literal {text : String} {spelling : List Char} :
    ReadsSpelling text (.literal spelling) spelling := by
  intro position
  refine ⟨fun stop => ⟨fun matched => matched.literal_some, ?_⟩,
    ⟨fun matched => ?_, fun absent => .literalAbsent absent⟩⟩
  · rintro ⟨stands, rfl⟩
    exact .literalStands stands
  · cases matched with
    | literalAbsent absent => exact absent

theorem readsSpelling_pair {text : String} {first second : List Char} :
    ReadsSpelling text (.sequence [.literal first, .literal second]) (first ++ second) := by
  intro position
  refine ⟨fun stop => ⟨fun matched => ?_, ?_⟩, ⟨fun matched => ?_, fun absent => ?_⟩⟩
  · obtain ⟨middle, firstMatched, rest⟩ := matched.sequence_cons_some
    obtain ⟨firstStands, rfl⟩ := firstMatched.literal_some
    obtain ⟨secondStands, rfl⟩ := rest.sequence_single.literal_some
    refine ⟨standsAt_append_of firstStands secondStands, ?_⟩
    rw [byteLength_append]
    omega
  · rintro ⟨stands, rfl⟩
    obtain ⟨firstStands, secondStands⟩ := standsAt_append stands
    have taken := Matches.sequenceStep (.literalStands firstStands)
      (.sequenceStep (.literalStands secondStands) .sequenceEmpty)
    rw [byteLength_append, ← Nat.add_assoc]
    exact taken
  · rw [Bool.eq_false_iff]
    intro stands
    obtain ⟨firstStands, secondStands⟩ := standsAt_append stands
    have taken := Matches.sequenceStep (.literalStands firstStands)
      (.sequenceStep (items := []) (.literalStands secondStands) .sequenceEmpty)
    cases matched.deterministic taken
  · cases firstStands : standsAt text position first
    · exact .sequenceFails (.literalAbsent firstStands)
    · refine .sequenceStep (.literalStands firstStands) (.sequenceFails (.literalAbsent ?_))
      rw [Bool.eq_false_iff]
      intro secondStands
      rw [standsAt_append_of firstStands secondStands] at absent
      cases absent

/-- A raw string's character before its closing delimiter, which
`closing` reads: `!(closing | lineBreak) any`. -/
abbrev rawCharacter (closing : CharacterExpression) : CharacterExpression :=
  .sequence [.notFollowedBy (.choice [closing, .rule .lineBreak]), .any]

section RawCharacters

variable {text : String} {closingExpression : CharacterExpression} {closing : List Char}

theorem rawCharacter_some (reads : ReadsSpelling text closingExpression closing)
    {position stop : Nat} :
    Matches text position (rawCharacter closingExpression) (some stop) ↔
      ∃ character, characterAt text position = some character ∧
        isLineBreak character = false ∧ standsAt text position closing = false ∧
        stop = position + character.utf8Size := by
  constructor
  · intro matched
    obtain ⟨middle, notExcluded, rest⟩ := matched.sequence_cons_some
    obtain ⟨rfl, excluded⟩ := notExcluded.not_stop
    cases excluded with
    | choiceNext closingFails later =>
      cases later with
      | choiceNext lineBreakFails _ =>
        obtain ⟨character, at_, _, rfl⟩ := characterLike_any.success rest.sequence_single
        have notBreak := characterLike_lineBreak.failure lineBreakFails
        rw [characterIs_of at_] at notBreak
        exact ⟨character, at_, notBreak, (reads _).2.1 closingFails, rfl⟩
  · rintro ⟨character, at_, notBreak, notClosing, rfl⟩
    exact .sequenceStep (.notSucceeds (.choiceNext ((reads _).2.2 notClosing)
      (.choiceNext (characterLike_lineBreak.absent (by rw [characterIs_of at_]; exact notBreak))
        .choiceEmpty)))
      (.sequenceStep (characterLike_any.taken at_ rfl) .sequenceEmpty)

theorem rawCharacter_none_of_closing (reads : ReadsSpelling text closingExpression closing)
    {position : Nat} (closes : standsAt text position closing = true) :
    Matches text position (rawCharacter closingExpression) none :=
  .sequenceFails (.notFails (.choiceFirst (((reads _).1 _).2 ⟨closes, rfl⟩)))

theorem rawCharacter_none_of_lineBreak (reads : ReadsSpelling text closingExpression closing)
    {position : Nat} {character : Char} (at_ : characterAt text position = some character)
    (breaks : isLineBreak character = true) :
    Matches text position (rawCharacter closingExpression) none := by
  cases closes : standsAt text position closing
  · exact .sequenceFails (.notFails (.choiceNext ((reads _).2.2 closes)
      (.choiceFirst (characterLike_lineBreak.taken at_ breaks))))
  · exact rawCharacter_none_of_closing reads closes

/-- The characters of a one-line raw string up to its closing delimiter,
then that delimiter, are a `RawRest`. -/
theorem rawRest_of_star (reads : ReadsSpelling text closingExpression closing)
    {position middle : Nat}
    (matched : Matches text position (.star (rawCharacter closingExpression)) (some middle))
    (closes : standsAt text middle closing = true) :
    RawRest closing text position (middle + byteLength closing) := by
  generalize shape : CharacterExpression.star (rawCharacter closingExpression) = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    exact .close closes
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨character, at_, notBreak, notClosing, rfl⟩ := (rawCharacter_some reads).1 taken
    exact .character at_ notBreak notClosing (restIh closes rfl outcome)
  | _ => cases shape

theorem star_of_rawRest (reads : ReadsSpelling text closingExpression closing)
    {position stop : Nat} (rest : RawRest closing text position stop) :
    ∃ middle, Matches text position (.star (rawCharacter closingExpression)) (some middle) ∧
      standsAt text middle closing = true ∧ stop = middle + byteLength closing := by
  induction rest with
  | close closes => exact ⟨_, .starStop (rawCharacter_none_of_closing reads closes), closes, rfl⟩
  | character at_ notBreak notClosing _ restIh =>
    obtain ⟨middle, matched, closes, rfl⟩ := restIh
    exact ⟨middle, .starStep ((rawCharacter_some reads).2 ⟨_, at_, notBreak, notClosing, rfl⟩)
      matched, closes, rfl⟩

end RawCharacters

theorem takeBytes_hashSigns (more : List Char) :
    ∀ count, takeBytes (hashSigns count ++ more) count = hashSigns count
  | 0 => by cases more <;> simp [takeBytes, hashSigns]
  | count + 1 => by
    have one : '#'.utf8Size = 1 := rfl
    have step := takeBytes_hashSigns more count
    simp only [hashSigns] at step ⊢
    simp only [List.replicate_succ, List.cons_append, takeBytes, Nat.add_one_ne_zero, ↓reduceIte,
      one, Nat.add_sub_cancel, step]

/-- A run of `#`s that `after` follows is a raw string's `#`s. -/
theorem hashes_of_run {text : String} {position stop : Nat} {after : List Char}
    (run : Run text (· == '#') position stop) (follows : standsAt text stop after = true) :
    ∃ count, stop = position + count ∧
      standsAt text position (hashSigns count ++ after) = true := by
  induction run with
  | stop _ => exact ⟨0, rfl, by simpa [hashSigns] using follows⟩
  | @step position character _ first holding _ restIh =>
    obtain ⟨count, rfl, stands⟩ := restIh follows
    simp only [beq_iff_eq] at holding
    subst holding
    have one : '#'.utf8Size = 1 := rfl
    refine ⟨count + 1, by omega, ?_⟩
    rw [show hashSigns (count + 1) ++ after = '#' :: (hashSigns count ++ after) by
      simp [hashSigns, List.replicate_succ], standsAt_cons]
    simp [first, stands]

theorem charactersBetween_hashSigns {text : String} {position count : Nat} {after : List Char}
    (stands : standsAt text position (hashSigns count ++ after) = true) :
    charactersBetween text position (position + count) = hashSigns count := by
  unfold standsAt at stands
  unfold charactersBetween
  split at stands
  · rename_i rest located
    rw [Nat.add_sub_cancel_left]
    have split := List.prefix_iff_eq_append.mp (List.isPrefixOf_iff_prefix.mp stands)
    rw [← split, List.append_assoc, takeBytes_hashSigns]
  · cases stands

/-- A raw string's `#`s, then a `"`, are a run of `#`s. -/
theorem run_of_hashes {text : String} :
    ∀ {count position : Nat} {after : List Char},
      standsAt text position (hashSigns count ++ '"' :: after) = true →
      Run text (· == '#') position (position + count)
  | 0, position, after, stands => .stop (by
      have quote := standsAt_head (character := '"') (rest := after)
        (by simpa [hashSigns] using stands)
      rw [characterIs_of quote]
      decide)
  | count + 1, position, after, stands => by
    have one : '#'.utf8Size = 1 := rfl
    have hashed : standsAt text position ('#' :: (hashSigns count ++ '"' :: after)) = true := by
      simpa [hashSigns, List.replicate_succ] using stands
    rw [standsAt_cons] at hashed
    simp only [Bool.and_eq_true, beq_iff_eq] at hashed
    have run := run_of_hashes (position := position + '#'.utf8Size) hashed.2
    rw [show position + (count + 1) = position + '#'.utf8Size + count by rw [one]; omega]
    exact .step hashed.1 (by decide) run

/-! ### One-line raw strings -/

/-- A one-line raw string's part between double quotes, after its
`#`s: `!"\"\"\"" "\"" (!("\"" hashes | lineBreak) any)* "\"" hashes`. -/
abbrev rawDoubleBody : CharacterExpression :=
  .sequence [.notFollowedBy (.literal tripleQuote), .literal ['"'],
    .star (rawCharacter (.sequence [.literal ['"'], hashesReference])), .literal ['"'],
    hashesReference]

theorem production_rawString :
    production .rawString = .sequence [.literal ['r'],
      .choice [.sequence [.literal ['\''], .star (rawCharacter (.literal ['\''])), .literal ['\'']],
        capturedHashes rawDoubleBody]] := rfl

theorem rawDoubleBody_substitute (spelling : List Char) :
    rawDoubleBody.substitute hashesName spelling =
      .sequence [.notFollowedBy (.literal tripleQuote), .literal ['"'],
        .star (rawCharacter (.sequence [.literal ['"'], .literal spelling])), .literal ['"'],
        .literal spelling] := by
  simp [rawCharacter, CharacterExpression.substitute,
    CharacterExpression.substituteAll, hashesReference]

/-- `rawString ← "r" ("'" (!("'" | lineBreak) any)* "'" | hashes:"#"* !"\"\"\"" "\""
(!("\"" hashes | lineBreak) any)* "\"" hashes)` is `RawString`: the `#`s
captured are the ones the closing delimiter repeats. -/
-- spec: lex.next.string.raw
theorem rawString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .rawString) (some stop) ↔ RawString text start stop := by
  rw [Matches.rule_iff, production_rawString]
  have rByte : byteLength ['r'] = 1 := rfl
  have quoteByte : byteLength ['\''] = 1 := rfl
  have doubleByte : byteLength ['"'] = 1 := rfl
  constructor
  · intro matched
    obtain ⟨afterR, rMatched, rest⟩ := matched.sequence_cons_some
    obtain ⟨rStands, rfl⟩ := rMatched.literal_some
    rw [rByte] at rest
    cases rest.sequence_single with
    | choiceFirst single =>
      obtain ⟨afterQuote, quote, rest⟩ := single.sequence_cons_some
      obtain ⟨quoteStands, rfl⟩ := quote.literal_some
      obtain ⟨closingAt, items, rest⟩ := rest.sequence_cons_some
      obtain ⟨closes, rfl⟩ := rest.sequence_single.literal_some
      rw [quoteByte] at items
      refine .single (standsAt_append_of (first := ['r']) rStands quoteStands) ?_
      have rawRest := rawRest_of_star readsSpelling_literal items closes
      rwa [show start + 1 + 1 = start + 2 by omega] at rawRest
    | choiceNext _ later =>
      have captured := later.choice_single
      simp only [capturedHashes] at captured
      cases captured with
      | captureTaken hashes body =>
        rename_i middle
        have run := characterLike_spelled.star_run hashes
        generalize spelled : charactersBetween text (start + 1) middle = spelling at body
        rw [rawDoubleBody_substitute] at body
        obtain ⟨afterCheck, notTriple, rest⟩ := body.sequence_cons_some
        obtain ⟨rfl, tripleFails⟩ := notTriple.not_stop
        obtain ⟨afterQuote, quote, rest⟩ := rest.sequence_cons_some
        obtain ⟨quoteStands, rfl⟩ := quote.literal_some
        obtain ⟨count, rfl, stands⟩ := hashes_of_run run quoteStands
        rw [charactersBetween_hashSigns stands] at spelled
        subst spelled
        obtain ⟨closingAt, items, rest⟩ := rest.sequence_cons_some
        obtain ⟨closingHashes, closeQuote, rest⟩ := rest.sequence_cons_some
        obtain ⟨closeQuoteStands, rfl⟩ := closeQuote.literal_some
        obtain ⟨hashesStand, rfl⟩ := rest.sequence_single.literal_some
        refine .double (count := count) ?_ ?_ ?_
        · exact standsAt_append_of (first := ['r']) rStands stands
        · cases tripleFails with
          | literalAbsent absent => exact absent
        · rw [doubleByte] at items
          have rawRest := rawRest_of_star readsSpelling_pair items
            (standsAt_append_of closeQuoteStands hashesStand)
          rw [byteLength_append, doubleByte] at rawRest
          rw [doubleByte]
          rwa [show start + 1 + count + 1 = start + 2 + count by omega, ← Nat.add_assoc] at rawRest
  · intro string
    have rStands : standsAt text start ['r'] = true := by
      cases string with
      | single opens _ => exact (standsAt_append (first := ['r']) (second := ['\'']) opens).1
      | double opens _ _ => exact (standsAt_append (first := ['r']) (rawOpening_stands opens)).1
    refine .sequenceStep (.literalStands rStands) (.sequenceStep ?_ .sequenceEmpty)
    rw [rByte]
    cases string with
    | single opens rest =>
      have quoteStands := (standsAt_append (first := ['r']) (second := ['\'']) opens).2
      rw [rByte] at quoteStands
      obtain ⟨middle, items, closes, rfl⟩ := star_of_rawRest readsSpelling_literal rest
      refine .choiceFirst (.sequenceStep (.literalStands quoteStands)
        (.sequenceStep ?_ (.sequenceStep (.literalStands closes) .sequenceEmpty)))
      rw [quoteByte, show start + 1 + 1 = start + 2 by omega]
      exact items
    | @double count _ opens notMultiLine rest =>
      have afterR : standsAt text (start + 1) (hashSigns count ++ ['"']) = true := by
        have := (standsAt_append (first := ['r']) (rawOpening_stands opens)).2
        rwa [rByte] at this
      have quoteStands : standsAt text (start + 1 + count) ['"'] = true := rawOpening_after opens
      refine .choiceNext ?_ (.choiceFirst ?_)
      · refine .sequenceFails (.literalAbsent ?_)
        rw [Bool.eq_false_iff]
        intro quote
        exact rawOpening_not_single
          (standsAt_append_of (first := ['r']) rStands (by rw [rByte]; exact quote))
          (rawOpening_stands opens)
      · simp only [capturedHashes]
        refine .captureTaken (characterLike_spelled.run_star (run_of_hashes afterR)) ?_
        rw [charactersBetween_hashSigns afterR, rawDoubleBody_substitute]
        obtain ⟨middle, items, closes, rfl⟩ := star_of_rawRest
          (readsSpelling_pair (first := ['"']) (second := hashSigns count) :
            ReadsSpelling text _ ('"' :: hashSigns count)) rest
        obtain ⟨closeQuote, hashesStand⟩ := standsAt_append (first := ['"']) closes
        refine .sequenceStep (.notSucceeds (.literalAbsent notMultiLine))
          (.sequenceStep (.literalStands quoteStands) (.sequenceStep ?_
            (.sequenceStep (.literalStands closeQuote) (.sequenceStep ?_ .sequenceEmpty))))
        · rw [doubleByte, show start + 1 + count + 1 = start + 2 + count by omega]
          exact items
        · rw [byteLength_append, ← Nat.add_assoc]
          exact .literalStands hashesStand
/-! ### Multi-line raw strings -/

/-- A multi-line raw string's line, which `closing` -- its closing
delimiter -- reads: `!(indentation closing) (!(closing | lineBreak)
any)* lineEnding`. -/
abbrev rawLine (closing : CharacterExpression) : CharacterExpression :=
  .sequence [.notFollowedBy (.sequence [.rule .indentation, closing]),
    .star (rawCharacter closing), .rule .lineEnding]

/-- A multi-line raw string after its `#`s:
`"\"\"\"" lineEnding rawLine* indentation "\"\"\"" hashes`. -/
abbrev rawMultiLineBody : CharacterExpression :=
  .sequence [.literal tripleQuote, .rule .lineEnding, .star (rawLine rawClosingExpression),
    .rule .indentation, rawClosingExpression]

theorem production_rawMultiLineString :
    production .rawMultiLineString =
      .sequence [.literal ['r'], capturedHashes rawMultiLineBody] := rfl

theorem rawMultiLineBody_substitute (spelling : List Char) :
    rawMultiLineBody.substitute hashesName spelling =
      .sequence [.literal tripleQuote, .rule .lineEnding,
        .star (rawLine (.sequence [.literal tripleQuote, .literal spelling])), .rule .indentation,
        .sequence [.literal tripleQuote, .literal spelling]] := by
  simp [rawLine, rawCharacter, rawClosingExpression, CharacterExpression.substitute,
    CharacterExpression.substituteAll, hashesReference]

section RawLines

variable {text : String} {closingExpression : CharacterExpression} {closing : List Char}

/-- `rawClosesAt` reads a closing line as the closing pattern does. -/
theorem rawClosesAt_of_run {position stop : Nat} (run : Run text isIndentation position stop) :
    rawClosesAt closing text position = standsAt text stop closing := by
  cases located : restAt text position with
  | none =>
    have : stop = position := by
      cases run with
      | stop => rfl
      | step first => simp [characterAt, located] at first
    subst this
    simp [rawClosesAt, standsAt, located]
  | some characters =>
    have dropped := run_dropWhile run located
    simp [rawClosesAt, standsAt, located, dropped]

theorem rawClosingPattern_none (reads : ReadsSpelling text closingExpression closing)
    {position : Nat} :
    Matches text position (.sequence [.rule .indentation, closingExpression]) none ↔
      rawClosesAt closing text position = false := by
  obtain ⟨stop, indentation⟩ := indentation_total (text := text) position
  have run := indentation_some.1 indentation
  rw [rawClosesAt_of_run run]
  constructor
  · intro matched
    cases matched with
    | sequenceFails failed => cases failed.deterministic indentation
    | sequenceStep first rest =>
      cases first.deterministic indentation
      cases rest with
      | sequenceFails absent => exact (reads _).2.1 absent
      | sequenceStep taken empty => cases empty.sequence_nil
  · intro absent
    exact .sequenceStep indentation (.sequenceFails ((reads _).2.2 absent))

theorem rawClosingPattern_some (reads : ReadsSpelling text closingExpression closing)
    (quoted : closing.head? = some '"') {position stop : Nat} :
    Matches text position (.sequence [.rule .indentation, closingExpression]) (some stop) ↔
      ∃ indentation, indentation.all isIndentation = true ∧
        standsAt text position (indentation ++ closing) = true ∧
        stop = position + byteLength (indentation ++ closing) := by
  constructor
  · intro matched
    obtain ⟨middle, indentation, rest⟩ := matched.sequence_cons_some
    obtain ⟨closes, rfl⟩ := ((reads _).1 _).1 rest.sequence_single
    obtain ⟨found, indented, stands, rfl⟩ := closing_of_run (indentation_some.1 indentation) closes
    refine ⟨found, indented, stands, ?_⟩
    rw [byteLength_append]
    omega
  · rintro ⟨indentation, indented, stands, rfl⟩
    obtain ⟨run, closes⟩ := run_of_closing quoted indented stands
    have := Matches.sequenceStep (indentation_some.2 run)
      (.sequenceStep (((reads _).1 _).2 ⟨closes, rfl⟩) .sequenceEmpty)
    rw [byteLength_append, ← Nat.add_assoc]
    exact this

theorem rawLineRest_of_star (reads : ReadsSpelling text closingExpression closing)
    {position middle stop : Nat}
    (matched : Matches text position (.star (rawCharacter closingExpression)) (some middle))
    (ends : Matches text middle (.rule .lineEnding) (some stop)) :
    RawLineRest closing text position stop := by
  generalize shape : CharacterExpression.star (rawCharacter closingExpression) = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    exact .ending (lineEnding_some.1 ends)
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨character, at_, notBreak, notClosing, rfl⟩ := (rawCharacter_some reads).1 taken
    exact .character at_ notBreak notClosing (restIh ends rfl outcome)
  | _ => cases shape

theorem star_of_rawLineRest (reads : ReadsSpelling text closingExpression closing)
    {position stop : Nat} (line : RawLineRest closing text position stop) :
    ∃ middle, Matches text position (.star (rawCharacter closingExpression)) (some middle) ∧
      Matches text middle (.rule .lineEnding) (some stop) := by
  induction line with
  | ending ending =>
    obtain ⟨character, at_, breaks⟩ := ending.first
    exact ⟨_, .starStop (rawCharacter_none_of_lineBreak reads at_ breaks),
      lineEnding_some.2 ending⟩
  | character at_ notBreak notClosing _ restIh =>
    obtain ⟨middle, items, ends⟩ := restIh
    exact ⟨middle, .starStep ((rawCharacter_some reads).2 ⟨_, at_, notBreak, notClosing, rfl⟩)
      items, ends⟩

theorem rawLine_some (reads : ReadsSpelling text closingExpression closing)
    {position stop : Nat} :
    Matches text position (rawLine closingExpression) (some stop) ↔
      rawClosesAt closing text position = false ∧ RawLineRest closing text position stop := by
  constructor
  · intro matched
    obtain ⟨middle, notClosing, rest⟩ := matched.sequence_cons_some
    obtain ⟨rfl, closingFails⟩ := notClosing.not_stop
    obtain ⟨itemsStop, items, rest⟩ := rest.sequence_cons_some
    exact ⟨(rawClosingPattern_none reads).1 closingFails,
      rawLineRest_of_star reads items rest.sequence_single⟩
  · rintro ⟨notClosing, line⟩
    obtain ⟨middle, items, ends⟩ := star_of_rawLineRest reads line
    exact .sequenceStep (.notSucceeds ((rawClosingPattern_none reads).2 notClosing))
      (.sequenceStep items (.sequenceStep ends .sequenceEmpty))

theorem RawLines.closing_data {position closingStart : Nat} {starts : List Nat}
    {indentation : List Char} (lines : RawLines closing text position starts indentation closingStart) :
    indentation.all isIndentation = true ∧
      standsAt text closingStart (indentation ++ closing) = true := by
  induction lines with
  | closing indented closes => exact ⟨indented, closes⟩
  | line _ _ _ restIh => exact restIh

theorem rawLines_of_star (reads : ReadsSpelling text closingExpression closing)
    (quoted : closing.head? = some '"') {position closingStart stop : Nat}
    (matched : Matches text position (.star (rawLine closingExpression)) (some closingStart))
    (closes : Matches text closingStart (.sequence [.rule .indentation, closingExpression])
      (some stop)) :
    ∃ starts indentation, RawLines closing text position starts indentation closingStart ∧
      stop = closingStart + byteLength (indentation ++ closing) := by
  generalize shape : CharacterExpression.star (rawLine closingExpression) = written at matched
  generalize outcome : (some closingStart : Option Nat) = result at matched
  induction matched generalizing closingStart with
  | starStop _ =>
    cases shape
    cases outcome
    obtain ⟨indentation, indented, stands, rfl⟩ := (rawClosingPattern_some reads quoted).1 closes
    exact ⟨[], indentation, .closing indented stands, rfl⟩
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨notClosing, line⟩ := (rawLine_some reads).1 taken
    obtain ⟨starts, indentation, lines, rfl⟩ := restIh closes rfl outcome
    exact ⟨_, indentation, .line notClosing line lines, rfl⟩
  | _ => cases shape

theorem star_of_rawLines (reads : ReadsSpelling text closingExpression closing)
    (quoted : closing.head? = some '"') {position closingStart : Nat} {starts : List Nat}
    {indentation : List Char}
    (lines : RawLines closing text position starts indentation closingStart) :
    Matches text position (.star (rawLine closingExpression)) (some closingStart) := by
  induction lines with
  | closing indented closes =>
    exact .starStop (.sequenceFails (.notFails
      ((rawClosingPattern_some reads quoted).2 ⟨_, indented, closes, rfl⟩)))
  | line notClosing line _ restIh => exact .starStep ((rawLine_some reads).2 ⟨notClosing, line⟩) restIh

end RawLines

/-- A multi-line raw string as its production reads it: `r`, its `#`s
and `"""`, a line break, its lines and its closing line, before the
indentation of its lines is judged. -/
def RawMultiLineShape (text : String) (start stop : Nat) : Prop :=
  ∃ count first starts indentation closingStart,
    standsAt text start (rawMultiLineOpening count) = true ∧
    LineEnding text (start + 4 + count) first ∧
    RawLines (rawClosing count) text first starts indentation closingStart ∧
    stop = closingStart + byteLength (indentation ++ rawClosing count)

/-- `rawMultiLineString ← "r" hashes:"#"* "\"\"\"" lineEnding (!(indentation
"\"\"\"" hashes) (!("\"\"\"" hashes | lineBreak) any)* lineEnding)*
indentation "\"\"\"" hashes` is `r`, the `#`s, `"""`, a line break and a
`RawLines` to the closing delimiter that repeats the `#`s. -/
-- spec: lex.next.string.raw.multi-line
theorem rawMultiLineString_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .rawMultiLineString) (some stop) ↔
      RawMultiLineShape text start stop := by
  rw [Matches.rule_iff, production_rawMultiLineString]
  have rByte : byteLength ['r'] = 1 := rfl
  have tripleBytes : byteLength tripleQuote = 3 := rfl
  constructor
  · intro matched
    obtain ⟨afterR, rMatched, rest⟩ := matched.sequence_cons_some
    obtain ⟨rStands, rfl⟩ := rMatched.literal_some
    rw [rByte] at rest
    have captured := rest.sequence_single
    simp only [capturedHashes] at captured
    cases captured with
    | captureTaken hashes body =>
      rename_i middle
      have run := characterLike_spelled.star_run hashes
      generalize spelled : charactersBetween text (start + 1) middle = spelling at body
      rw [rawMultiLineBody_substitute] at body
      obtain ⟨afterTriple, triple, rest⟩ := body.sequence_cons_some
      obtain ⟨tripleStands, rfl⟩ := triple.literal_some
      obtain ⟨count, rfl, stands⟩ := hashes_of_run run tripleStands
      rw [charactersBetween_hashSigns stands] at spelled
      subst spelled
      obtain ⟨first, ending, rest⟩ := rest.sequence_cons_some
      obtain ⟨closingStart, lines, rest⟩ := rest.sequence_cons_some
      obtain ⟨starts, indentation, read, rfl⟩ :=
        rawLines_of_star (readsSpelling_pair (first := tripleQuote) (second := hashSigns count))
          rfl lines rest
      refine ⟨count, first, starts, indentation, closingStart,
        standsAt_append_of (first := ['r']) rStands stands, ?_, read, rfl⟩
      have lineEnding := lineEnding_some.1 ending
      rwa [tripleBytes, show start + 1 + count + 3 = start + 4 + count by omega] at lineEnding
  · rintro ⟨count, first, starts, indentation, closingStart, opens, ending, lines, rfl⟩
    have rStands := (standsAt_append (first := ['r']) (rawMultiLineOpening_stands opens)).1
    have afterR : standsAt text (start + 1) (hashSigns count ++ tripleQuote) = true := by
      have := (standsAt_append (first := ['r']) (rawMultiLineOpening_stands opens)).2
      rwa [rByte] at this
    have tripleStands : standsAt text (start + 1 + count) tripleQuote = true :=
      rawMultiLineOpening_triple opens
    have reads : ReadsSpelling text (.sequence [.literal tripleQuote, .literal (hashSigns count)])
        (rawClosing count) := readsSpelling_pair
    obtain ⟨indented, closes⟩ := lines.closing_data
    refine .sequenceStep (.literalStands rStands) (.sequenceStep ?_ .sequenceEmpty)
    rw [rByte]
    simp only [capturedHashes]
    refine .captureTaken (characterLike_spelled.run_star (run_of_hashes afterR)) ?_
    rw [charactersBetween_hashSigns afterR, rawMultiLineBody_substitute]
    refine .sequenceStep (.literalStands tripleStands) (.sequenceStep ?_
      (.sequenceStep (star_of_rawLines reads rfl lines)
        ((rawClosingPattern_some reads rfl).2 ⟨indentation, indented, closes, rfl⟩)))
    rw [tripleBytes, show start + 1 + count + 3 = start + 4 + count by omega]
    exact lineEnding_some.2 ending

/-- A multi-line raw string is its production's reading whose every line
the closing line's indentation begins or is blank, the condition
`r[lex.next.string.indentation]` states. -/
-- spec: lex.next.string.raw.multi-line
-- spec: lex.next.string.indentation
theorem rawMultiLineString_iff {text : String} {start stop : Nat} :
    RawMultiLineString text start stop ↔
      ∃ count first starts indentation closingStart,
        standsAt text start (rawMultiLineOpening count) = true ∧
        LineEnding text (start + 4 + count) first ∧
        RawLines (rawClosing count) text first starts indentation closingStart ∧
        stop = closingStart + byteLength (indentation ++ rawClosing count) ∧
        starts.all (lineIndented text indentation) = true := by
  constructor
  · intro string
    cases string with
    | intro opens ending lines indented =>
      exact ⟨_, _, _, _, _, opens, ending, lines, rfl, indented⟩
  · rintro ⟨count, first, starts, indentation, closingStart, opens, ending, lines, rfl, indented⟩
    exact .intro opens ending lines indented

/-! ## Symbols -/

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


/-- A symbol's body read through its alternatives: a quoted string as
`Quoted` describes it, keywords, an identifier or a binary selector. -/
def SymbolShape (Quoted : Nat → Prop) (text : String) (start stop : Nat) : Prop :=
  Quoted stop ∨ Keywords text start stop ∨ Identifier text start stop ∨
    SymbolSelector text start stop

/-- A symbol's string in `dialect`: Newspeak3's single-quoted one,
NewspeakNext's in either quote. -/
def SymbolString : Dialect → String → Nat → Nat → Prop
  | .newspeak3, text, start, stop =>
    characterAt text start = some '\'' ∧ SingleQuotedRest text (start + 1) stop
  | .newspeakNext, text, start, stop => NextQuoted text start stop

theorem SymbolBody.shape_iff {dialect : Dialect} {text : String} {start stop : Nat} :
    SymbolBody dialect text start stop ↔
      SymbolShape (SymbolString dialect text start) text start stop := by
  constructor
  · intro body
    cases body with
    | string three quote rest => subst three; exact .inl ⟨quote, rest⟩
    | nextSingleQuoted next quote rest => subst next; exact .inl (.inl ⟨quote, rest⟩)
    | nextDoubleQuoted next quote notMultiLine rest =>
      subst next
      exact .inl (.inr ⟨quote, notMultiLine, rest⟩)
    | keywords keywords => exact .inr (.inl keywords)
    | identifier name => exact .inr (.inr (.inl name))
    | selector selector => exact .inr (.inr (.inr selector))
  · rintro (string | keywords | name | selector)
    · cases dialect with
      | newspeak3 => exact .string rfl string.1 string.2
      | newspeakNext =>
        rcases string with ⟨quote, rest⟩ | ⟨quote, notMultiLine, rest⟩
        · exact .nextSingleQuoted rfl quote rest
        · exact .nextDoubleQuoted rfl quote notMultiLine rest
    · exact .keywords keywords
    · exact .identifier name
    · exact .selector selector

/-- A symbol's ordered choice, its string's alternative `first` reading
the strings `Quoted` describes, takes the longest body of
`SymbolShape`: `keyword+` before `identifier`, which is the longer
reading where both are, and a string, which begins with no character
the other alternatives begin with, before both. -/
theorem symbolShape_matches {text : String} {position : Nat} {first : CharacterExpression}
    {Quoted : Nat → Prop}
    (quotedMatches : ∀ stop, Matches text position first (some stop) ↔ Quoted stop)
    (quotedDeterministic : ∀ {one other}, Quoted one → Quoted other → one = other)
    (quotedBegins : ∀ {stop}, Quoted stop → ∃ character, characterAt text position = some character ∧
      isIdentifierStart character = false ∧ startsBinarySelector character = false)
    (quotedAbsent : ∀ {character}, characterAt text position = some character →
      isIdentifierStart character = true ∨ startsBinarySelector character = true →
      Matches text position first none)
    {stop : Nat} :
    Matches text position
        (.choice [first, .plus (.rule .keyword), .rule .identifier, .rule .symbolSelector])
        (some stop) ↔
      SymbolShape Quoted text position stop ∧
        ∀ other, SymbolShape Quoted text position other → other ≤ stop := by
  have notQuotedName {other : Nat} {character : Char} (quoted : Quoted other)
      (at_ : characterAt text position = some character)
      (begins : isIdentifierStart character = true) : False := by
    obtain ⟨_, quotedAt, notName, _⟩ := quotedBegins quoted
    cases same_character at_ quotedAt
    rw [begins] at notName
    cases notName
  have notQuotedSelector {other : Nat} {character : Char} (quoted : Quoted other)
      (at_ : characterAt text position = some character)
      (begins : startsBinarySelector character = true) : False := by
    obtain ⟨_, quotedAt, _, notSelector⟩ := quotedBegins quoted
    cases same_character at_ quotedAt
    rw [begins] at notSelector
    cases notSelector
  constructor
  · intro matched
    cases matched with
    | choiceFirst string =>
      have quoted := (quotedMatches _).1 string
      obtain ⟨character, at_, notName, notSelector⟩ := quotedBegins quoted
      refine ⟨.inl quoted, fun other body => ?_⟩
      rcases body with otherQuoted | keywords | name | selector
      · exact Nat.le_of_eq (quotedDeterministic otherQuoted quoted)
      · obtain ⟨_, name⟩ := keywords.first
        obtain ⟨_, nameAt, begins⟩ := name.first
        exact (notQuotedName quoted nameAt begins).elim
      · obtain ⟨_, nameAt, begins⟩ := name.first
        exact (notQuotedName quoted nameAt begins).elim
      · obtain ⟨_, selectorAt, begins⟩ := selector.first
        exact (notQuotedSelector quoted selectorAt begins).elim
    | choiceNext stringFailed later =>
      cases later with
      | choiceFirst plus =>
        obtain ⟨keywords, longest⟩ := plus_keywords plus
        obtain ⟨_, name⟩ := keywords.first
        obtain ⟨character, at_, begins⟩ := name.first
        refine ⟨.inr (.inl keywords), fun other body => ?_⟩
        rcases body with quoted | otherKeywords | otherName | selector
        · exact (notQuotedName quoted at_ begins).elim
        · exact longest _ otherKeywords
        · obtain ⟨middle, keyword⟩ := keywords.keyword_first
          have bound := keywords_le keywords keyword
          cases keyword with
          | intro keywordName _ _ =>
            cases keywordName.deterministic otherName
            omega
        · obtain ⟨_, selectorAt, selectorBegins⟩ := selector.first
          cases same_character at_ selectorAt
          rw [identifierStart_not_selectorStart begins] at selectorBegins
          cases selectorBegins
      | choiceNext plusFailed later =>
        cases later with
        | choiceFirst identifier =>
          have name := identifier_matches.1 identifier
          obtain ⟨character, at_, begins⟩ := name.first
          refine ⟨.inr (.inr (.inl name)), fun other body => ?_⟩
          rcases body with quoted | otherKeywords | otherName | selector
          · exact (notQuotedName quoted at_ begins).elim
          · exact (plus_keyword_fails plusFailed otherKeywords).elim
          · exact Nat.le_of_eq (otherName.deterministic name)
          · obtain ⟨_, selectorAt, selectorBegins⟩ := selector.first
            cases same_character at_ selectorAt
            rw [identifierStart_not_selectorStart begins] at selectorBegins
            cases selectorBegins
        | choiceNext identifierFailed later =>
          have selector := symbolSelector_matches.1 later.choice_single
          refine ⟨.inr (.inr (.inr selector)), fun other body => ?_⟩
          rcases body with quoted | otherKeywords | otherName | otherSelector
          · cases stringFailed.deterministic ((quotedMatches _).2 quoted)
          · exact (plus_keyword_fails plusFailed otherKeywords).elim
          · cases identifierFailed.deterministic (identifier_matches.2 otherName)
          · exact Nat.le_of_eq (otherSelector.deterministic selector)
  · rintro ⟨body, longest⟩
    rcases body with quoted | keywords | name | selector
    · exact .choiceFirst ((quotedMatches _).2 quoted)
    · obtain ⟨_, name⟩ := keywords.first
      obtain ⟨character, at_, begins⟩ := name.first
      have star := star_of_keywords keywords (fun other chain => longest other (.inr (.inl chain)))
      have plus : Matches text position (.plus (.rule .keyword)) (some stop) := by
        cases star with
        | starStop failed =>
          obtain ⟨_, keyword⟩ := keywords.keyword_first
          cases failed.deterministic (keyword_matches.2 keyword)
        | starStep taken rest => exact .plusStep taken rest
      exact .choiceNext (quotedAbsent at_ (.inl begins)) (.choiceFirst plus)
    · obtain ⟨character, at_, begins⟩ := name.first
      obtain ⟨result, keywordResult⟩ := keyword_total (text := text) position
      cases result with
      | none =>
        exact .choiceNext (quotedAbsent at_ (.inl begins))
          (.choiceNext (.plusFails keywordResult) (.choiceFirst (identifier_matches.2 name)))
      | some later =>
        have keyword := keyword_matches.1 keywordResult
        have bound := longest later (.inr (.inl (.one keyword)))
        cases keyword with
        | intro keywordName _ _ =>
          cases keywordName.deterministic name
          omega
    · obtain ⟨character, at_, begins⟩ := selector.first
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
          exact .choiceNext (quotedAbsent at_ (.inr begins)) (.choiceNext (.plusFails keywordMatched)
            (.choiceNext identifierMatched
              (.choiceFirst (symbolSelector_matches.2 selector))))

/-- What follows a symbol's `#` in Newspeak3. -/
abbrev symbolBodyExpression : CharacterExpression :=
  .choice [.rule .singleQuotedString, .plus (.rule .keyword), .rule .identifier,
    .rule .symbolSelector]

/-- What follows a symbol's `#` in NewspeakNext. -/
abbrev nextSymbolBodyExpression : CharacterExpression :=
  .choice [.rule .nextString, .plus (.rule .keyword), .rule .identifier, .rule .symbolSelector]

theorem quote_absent {text : String} {position : Nat} {character : Char}
    (at_ : characterAt text position = some character) (notQuote : character ≠ '\'') :
    Matches text position (.rule .singleQuotedString) none :=
  .rule (.sequenceFails (characterLike_spelled.absent (by rw [characterIs_of at_]; simpa using notQuote)))

theorem symbolBody_matches {text : String} {position stop : Nat} :
    Matches text position symbolBodyExpression (some stop) ↔
      SymbolBody .newspeak3 text position stop ∧
        ∀ other, SymbolBody .newspeak3 text position other → other ≤ stop := by
  simp only [SymbolBody.shape_iff]
  refine symbolShape_matches (fun _ => singleQuotedString_matches)
    (fun one other => one.2.deterministic other.2)
    (fun quoted => ⟨_, quoted.1, by decide, quote_not_selectorStart⟩)
    (fun at_ begins => quote_absent at_ ?_)
  rintro rfl
  simp [quote_not_selectorStart] at begins
  cases begins

theorem nextSymbolBody_matches {text : String} {position stop : Nat} :
    Matches text position nextSymbolBodyExpression (some stop) ↔
      SymbolBody .newspeakNext text position stop ∧
        ∀ other, SymbolBody .newspeakNext text position other → other ≤ stop := by
  simp only [SymbolBody.shape_iff]
  refine symbolShape_matches (fun _ => nextString_matches)
    (fun one other => one.deterministic other)
    (fun quoted => ?_)
    (fun at_ begins => nextString_absent at_ ?_ ?_)
  · rcases quoted with ⟨quote, _⟩ | ⟨quote, _, _⟩
    · exact ⟨_, quote, by decide, by decide⟩
    · exact ⟨_, quote, by decide, by decide⟩
  · rintro rfl
    revert begins
    decide
  · rintro rfl
    revert begins
    decide

/-- `symbol ← "#" (singleQuotedString | keyword+ | identifier | symbolSelector)`
is a `#` and the longest `SymbolBody` after it: the ordered choice
takes `keyword+` before `identifier`, which is the longer reading where
both are, as the segmentation's longest candidate does. -/
-- spec: lex.symbol
theorem symbol_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .symbol) (some stop) ↔
      characterAt text start = some '#' ∧ SymbolBody .newspeak3 text (start + 1) stop ∧
        ∀ other, SymbolBody .newspeak3 text (start + 1) other → other ≤ stop := by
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

/-- `nextSymbol ← "#" (nextString | keyword+ | identifier | symbolSelector)`
is a `#` and the longest NewspeakNext `SymbolBody` after it, its string
in either quote with its escapes. -/
-- spec: lex.next.symbol.quoted
theorem nextSymbol_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .nextSymbol) (some stop) ↔
      characterAt text start = some '#' ∧ SymbolBody .newspeakNext text (start + 1) stop ∧
        ∀ other, SymbolBody .newspeakNext text (start + 1) other → other ≤ stop := by
  rw [Matches.rule_iff]
  constructor
  · intro matched
    obtain ⟨middle, hash, rest⟩ := matched.sequence_cons_some
    obtain ⟨character, at_, isHash, rfl⟩ := characterLike_spelled.success hash
    simp at isHash
    subst isHash
    exact ⟨at_, nextSymbolBody_matches.1 rest.sequence_single⟩
  · rintro ⟨at_, body, longest⟩
    exact .sequenceStep (characterLike_spelled.taken (holds := (· == '#')) at_ (by simp))
      (.sequenceStep (nextSymbolBody_matches.2 ⟨body, longest⟩) .sequenceEmpty)

/-! ## NewspeakNext's interpolations -/

theorem production_stringHead :
    production .stringHead =
      .choice [.sequence [.literal ['\''], .rule .singleQuotedPart],
        .sequence [.notFollowedBy (.literal tripleQuote), .literal ['"'], .rule .doubleQuotedPart],
        .sequence [.literal tripleQuote, .rule .lineEnding, .rule .multiLinePart]] := rfl

theorem production_linePart :
    production .linePart = .sequence [.star lineItem, .literal ['\\', '(']] := rfl

theorem production_multiLinePart :
    production .multiLinePart = .sequence [.star (.rule .multiLineLine), .rule .linePart] := rfl

theorem production_multiLineEnd :
    production .multiLineEnd =
      .sequence [.plus (.rule .multiLineLine), .rule .indentation, .literal tripleQuote] := rfl

/-- The `\(` of an interpolation read as a literal. -/
theorem opening_matches {text : String} {position : Nat}
    (opens : standsAt text position interpolationOpening = true) :
    Matches text position (.literal ['\\', '(']) (some (position + 2)) :=
  .literalStands (spelling := ['\\', '(']) opens

/-- No escape begins at the `\(` of an interpolation. -/
theorem escape_none_at_opening {text : String} {position : Nat}
    (opens : standsAt text position interpolationOpening = true) :
    Matches text position (.rule .escape) none := by
  obtain ⟨after, located⟩ := restAt_of_characterAt (opening_characters opens).1
  cases scanning : escapeEnd ('\\' :: after) position with
  | none => exact escapeEnd_none located scanning
  | some scan => exact (escape_not_opening (escapeEnd_sound located scanning) opens).elim

/-! ### One-line strings -/

theorem nextStringHead_of_star {text : String} {quote : Char} {position middle : Nat}
    (matched : Matches text position (.star (nextStringItem quote)) (some middle))
    (opens : standsAt text middle interpolationOpening = true) :
    NextStringHead quote text position (middle + 2) := by
  generalize shape : CharacterExpression.star (nextStringItem quote) = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    exact .opening opens
  | starStep taken _ _ restIh =>
    cases shape
    cases taken with
    | choiceFirst escaped => exact .escape escaped (restIh opens rfl outcome)
    | choiceNext _ later =>
      obtain ⟨character, at_, plain, rfl⟩ :=
        characterLike_nextStringCharacter.success later.choice_single
      simp only [Bool.and_eq_true, Bool.not_eq_eq_eq_not, Bool.not_true, beq_eq_false_iff_ne,
        ne_eq] at plain
      exact .character at_ plain.1.1 plain.1.2 plain.2 (restIh opens rfl outcome)
  | _ => cases shape

theorem star_of_nextStringHead {text : String} {quote : Char} {position stop : Nat}
    (head : NextStringHead quote text position stop) :
    ∃ middle, Matches text position (.star (nextStringItem quote)) (some middle) ∧
      standsAt text middle interpolationOpening = true ∧ stop = middle + 2 := by
  induction head with
  | opening opens =>
    refine ⟨_, .starStop ?_, opens, rfl⟩
    exact .choiceNext (escape_none_at_opening opens)
      (.choiceNext (characterLike_nextStringCharacter.absent
        (by rw [characterIs_of (opening_characters opens).1]; simp)) .choiceEmpty)
  | escape escaped _ restIh =>
    obtain ⟨middle, matched, opens, rfl⟩ := restIh
    exact ⟨middle, .starStep (.choiceFirst escaped) matched, opens, rfl⟩
  | character at_ notQuote notCharacterBackslash notLineBreak _ restIh =>
    obtain ⟨middle, matched, opens, rfl⟩ := restIh
    refine ⟨middle, .starStep (.choiceNext (escape_absent at_ notCharacterBackslash)
      (.choiceFirst (characterLike_nextStringCharacter.taken at_ ?_))) matched, opens, rfl⟩
    simp [notQuote, notCharacterBackslash, notLineBreak]

/-- `(escape | !(quote | "\\" | lineBreak) any)* "\\("`, a one-line
string's text to the `\(` of its next interpolation, is a
`NextStringHead`. -/
theorem quotedPart_matches {text : String} {quote : Char} {position stop : Nat} :
    Matches text position (quotedText quote ['\\', '(']) (some stop) ↔
      NextStringHead quote text position stop := by
  unfold quotedText
  constructor
  · intro matched
    obtain ⟨middle, items, rest⟩ := matched.sequence_cons_some
    obtain ⟨opens, rfl⟩ := rest.sequence_single.literal_some
    exact nextStringHead_of_star items opens
  · intro head
    obtain ⟨middle, items, opens, rfl⟩ := star_of_nextStringHead head
    exact .sequenceStep items (.sequenceStep (opening_matches opens) .sequenceEmpty)

/-- `(escape | !(quote | "\\" | lineBreak) any)* quote`, a one-line
string's text to its closing quote, is a `NextStringRest`. -/
theorem quotedEnd_matches {text : String} {quote : Char} {position stop : Nat}
    (notBackslash : quote ≠ '\\') :
    Matches text position (quotedText quote [quote]) (some stop) ↔
      NextStringRest quote text position stop := by
  unfold quotedText
  constructor
  · intro matched
    obtain ⟨middle, items, rest⟩ := matched.sequence_cons_some
    obtain ⟨closes, rfl⟩ := rest.sequence_single.literal_some
    have closing : characterAt text middle = some quote := standsAt_single.1 closes
    simpa [byteLength] using nextStringRest_of_star items closing
  · intro rest
    obtain ⟨quoteAt, items, closes, rfl⟩ := star_of_nextStringRest notBackslash rest
    have closing := Matches.literalStands (text := text) (standsAt_single.2 closes)
    simp only [byteLength, List.map_cons, List.map_nil, List.sum_cons, List.sum_nil,
      Nat.add_zero] at closing
    exact .sequenceStep items (.sequenceStep closing .sequenceEmpty)

/-- `singleQuotedPart ← (escape | !("'" | "\\" | lineBreak) any)* "\\("`
is a `NextStringHead` of `'`: a string's text from its opening quote or
an interpolation's `)` to the `\(` of the next. -/
-- spec: lex.next.string.interpolation
theorem singleQuotedPart_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .singleQuotedPart) (some stop) ↔
      NextStringHead '\'' text position stop := by
  rw [Matches.rule_iff]
  exact quotedPart_matches

/-- `doubleQuotedPart ← (escape | !("\"" | "\\" | lineBreak) any)* "\\("`
is a `NextStringHead` of `"`. -/
-- spec: lex.next.string.interpolation
theorem doubleQuotedPart_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .doubleQuotedPart) (some stop) ↔
      NextStringHead '"' text position stop := by
  rw [Matches.rule_iff]
  exact quotedPart_matches

/-- `singleQuotedEnd ← (escape | !("'" | "\\" | lineBreak) any)* "'"`
is a `NextStringRest` of `'`: a string's text from an interpolation's
`)` to its closing quote. -/
-- spec: lex.next.string.interpolation
theorem singleQuotedEnd_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .singleQuotedEnd) (some stop) ↔
      NextStringRest '\'' text position stop := by
  rw [Matches.rule_iff]
  exact quotedEnd_matches (by decide)

/-- `doubleQuotedEnd ← (escape | !("\"" | "\\" | lineBreak) any)* "\""`
is a `NextStringRest` of `"`. -/
-- spec: lex.next.string.interpolation
theorem doubleQuotedEnd_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .doubleQuotedEnd) (some stop) ↔
      NextStringRest '"' text position stop := by
  rw [Matches.rule_iff]
  exact quotedEnd_matches (by decide)

/-! ### Multi-line strings -/

/-- `closesAt` past a space or a tab is `closesAt` after it, and at any
other character whether a `"""` stands there. -/
theorem closesAt_step {text : String} {position : Nat} {character : Char} {after : List Char}
    (located : restAt text position = some (character :: after)) :
    closesAt text position =
      if isIndentation character then closesAt text (position + character.utf8Size)
      else standsAt text position tripleQuote := by
  rw [closesAt_of_rest located, standsAt_of located]
  cases indented : isIndentation character
  · simp [indented]
  · rw [closesAt_of_rest (restAt_step located)]
    simp [indented]

/-- No closing line begins at a character that is no space, no tab and
no `"`. -/
theorem closesAt_false_of_first {text : String} {position : Nat} {character : Char}
    (first : characterAt text position = some character)
    (notIndentation : isIndentation character = false) (notQuote : character ≠ '"') :
    closesAt text position = false := by
  obtain ⟨after, located⟩ := restAt_of_characterAt first
  rw [closesAt_step located]
  simp only [notIndentation, Bool.false_eq_true, ↓reduceIte]
  exact tripleQuote_absent first notQuote

/-- A line's rest is no closing line: its spaces and tabs come before a
character that is no `"` of a `"""`. -/
theorem LineRest.not_closing {text : String} {position stop : Nat}
    (line : LineRest text position stop) : closesAt text position = false := by
  induction line with
  | ending ending =>
    obtain ⟨character, at_, breaks⟩ := ending.first
    have kinds : isIndentation character = false ∧ character ≠ '"' := by
      simp only [isLineBreak, Bool.or_eq_true, beq_iff_eq] at breaks
      rcases breaks with rfl | rfl <;> decide
    exact closesAt_false_of_first at_ kinds.1 kinds.2
  | continuation continued _ =>
    exact closesAt_false_of_first continued.backslash (by decide) (by decide)
  | escape escaped _ _ => exact closesAt_false_of_first (escape_begins escaped).1 (by decide) (by decide)
  | character at_ _ _ notClosing _ inductionHypothesis =>
    obtain ⟨after, located⟩ := restAt_of_characterAt at_
    rw [closesAt_step located]
    split
    · exact inductionHypothesis
    · exact notClosing

/-- A line's text to the `\(` of an interpolation is no closing line. -/
theorem LineHeadRest.not_closing {text : String} {position stop : Nat}
    (line : LineHeadRest text position stop) : closesAt text position = false := by
  induction line with
  | opening opens =>
    exact closesAt_false_of_first (opening_characters opens).1 (by decide) (by decide)
  | escape escaped _ _ => exact closesAt_false_of_first (escape_begins escaped).1 (by decide) (by decide)
  | character at_ _ _ notClosing _ inductionHypothesis =>
    obtain ⟨after, located⟩ := restAt_of_characterAt at_
    rw [closesAt_step located]
    split
    · exact inductionHypothesis
    · exact notClosing

/-- No plain character of a line begins at a `\`. -/
theorem plainCharacter_none_at_backslash {text : String} {position : Nat}
    (backslash : characterAt text position = some '\\') :
    Matches text position plainCharacter none :=
  .sequenceFails (.notFails (.choiceNext (.literalAbsent (tripleQuote_absent backslash (by decide)))
    (.choiceFirst (characterLike_spelled.taken (holds := (· == '\\')) backslash (by decide)))))

theorem lineHeadRest_of_star {text : String} {position middle : Nat}
    (matched : Matches text position (.star lineItem) (some middle))
    (opens : standsAt text middle interpolationOpening = true) :
    LineHeadRest text position (middle + 2) := by
  generalize shape : CharacterExpression.star lineItem = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    exact .opening opens
  | starStep taken _ _ restIh =>
    cases shape
    cases taken with
    | choiceFirst escaped => exact .escape escaped (restIh opens rfl outcome)
    | choiceNext _ later =>
      obtain ⟨character, at_, notBackslash, notBreak, notTriple, rfl⟩ :=
        plainCharacter_some.1 later.choice_single
      exact .character at_ notBackslash notBreak notTriple (restIh opens rfl outcome)
  | _ => cases shape

theorem star_of_lineHeadRest {text : String} {position stop : Nat}
    (line : LineHeadRest text position stop) :
    ∃ middle, Matches text position (.star lineItem) (some middle) ∧
      standsAt text middle interpolationOpening = true ∧ stop = middle + 2 := by
  induction line with
  | opening opens =>
    exact ⟨_, .starStop (.choiceNext (escape_none_at_opening opens)
      (.choiceNext (plainCharacter_none_at_backslash (opening_characters opens).1) .choiceEmpty)),
      opens, rfl⟩
  | escape escaped _ restIh =>
    obtain ⟨middle, items, opens, rfl⟩ := restIh
    exact ⟨middle, .starStep (.choiceFirst escaped) items, opens, rfl⟩
  | character at_ notBackslash notBreak notTriple _ restIh =>
    obtain ⟨middle, items, opens, rfl⟩ := restIh
    exact ⟨middle, .starStep (.choiceNext (escape_absent at_ notBackslash)
      (.choiceFirst (plainCharacter_some.2 ⟨_, at_, notBackslash, notBreak, notTriple, rfl⟩)))
      items, opens, rfl⟩

/-- `linePart ← (escape | !("\"\"\"" | "\\" | lineBreak) any)* "\\("`,
a multi-line string's text on one line to the `\(` of an interpolation,
is a `LineHeadRest`. -/
-- spec: lex.next.string.interpolation
theorem linePart_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .linePart) (some stop) ↔ LineHeadRest text position stop := by
  rw [Matches.rule_iff, production_linePart]
  constructor
  · intro matched
    obtain ⟨middle, items, rest⟩ := matched.sequence_cons_some
    obtain ⟨opens, rfl⟩ := rest.sequence_single.literal_some
    exact lineHeadRest_of_star items opens
  · intro line
    obtain ⟨middle, items, opens, rfl⟩ := star_of_lineHeadRest line
    exact .sequenceStep items (.sequenceStep (opening_matches opens) .sequenceEmpty)

/-- No line of a multi-line string is read whole where the `\(` of an
interpolation stands on it before its end. -/
theorem multiLineLine_none_of_head {text : String} {position stop : Nat}
    (head : LineHeadRest text position stop) :
    Matches text position (.rule .multiLineLine) none := by
  obtain ⟨middle, items, opens, rfl⟩ := star_of_lineHeadRest head
  have backslash := (opening_characters opens).1
  have parenthesis := (opening_characters opens).2
  have notBreak : characterIs text middle isLineBreak = false := by
    rw [characterIs_of backslash]; decide
  have parenthesisNotBreak : characterIs text (middle + 1) isLineBreak = false := by
    rw [characterIs_of parenthesis]; decide
  have indentationStays : Matches text (middle + 1) (.rule .indentation) (some (middle + 1)) :=
    indentation_some.2 (.stop (by rw [characterIs_of parenthesis]; decide))
  have continuationFails : Matches text middle (.rule .continuation) none :=
    .rule (.sequenceStep (characterLike_spelled.taken (holds := (· == '\\')) backslash (by decide))
      (.sequenceStep indentationStays (.sequenceFails (lineEnding_none parenthesisNotBreak))))
  rw [Matches.rule_iff, production_multiLineLine]
  exact .sequenceStep (.notSucceeds (closingPattern_none.2 head.not_closing))
    (.sequenceStep items (.sequenceFails
      (.choiceNext (.sequenceFails continuationFails)
        (.choiceNext (lineEnding_none notBreak) .choiceEmpty))))

theorem headLines_of_star {text : String} {position middle stop : Nat}
    (matched : Matches text position (.star (.rule .multiLineLine)) (some middle))
    (head : LineHeadRest text middle stop) :
    ∃ starts, MultiLineHeadLines text position starts stop := by
  generalize shape : CharacterExpression.star (.rule .multiLineLine) = written at matched
  generalize outcome : (some middle : Option Nat) = result at matched
  induction matched generalizing middle with
  | starStop _ =>
    cases shape
    cases outcome
    exact ⟨_, .head head.not_closing head⟩
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨notClosing, line⟩ := multiLineLine_some.1 taken
    obtain ⟨starts, lines⟩ := restIh head rfl outcome
    exact ⟨_, .line notClosing line lines⟩
  | _ => cases shape

theorem star_of_headLines {text : String} {position stop : Nat} {starts : List Nat}
    (lines : MultiLineHeadLines text position starts stop) :
    ∃ middle, Matches text position (.star (.rule .multiLineLine)) (some middle) ∧
      LineHeadRest text middle stop := by
  induction lines with
  | head _ line => exact ⟨_, .starStop (multiLineLine_none_of_head line), line⟩
  | line notClosing line _ restIh =>
    obtain ⟨middle, matched, head⟩ := restIh
    exact ⟨middle, .starStep (multiLineLine_some.2 ⟨notClosing, line⟩) matched, head⟩

/-- `multiLinePart ← multiLineLine* linePart`, a multi-line string's
text to the `\(` of an interpolation, its lines read whole first, is a
`MultiLineHeadLines`. -/
-- spec: lex.next.string.interpolation
theorem multiLinePart_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .multiLinePart) (some stop) ↔
      ∃ starts, MultiLineHeadLines text position starts stop := by
  rw [Matches.rule_iff, production_multiLinePart]
  constructor
  · intro matched
    obtain ⟨middle, lines, rest⟩ := matched.sequence_cons_some
    exact headLines_of_star lines (linePart_matches.1 rest.sequence_single)
  · rintro ⟨starts, lines⟩
    obtain ⟨middle, matched, head⟩ := star_of_headLines lines
    exact .sequenceStep matched (.sequenceStep (linePart_matches.2 head) .sequenceEmpty)

/-- A multi-line string's text after an interpolation's `)` to the
`\(` of the next, as `SegmentRead`'s middles read it: the rest of the
interpolation's line, or that rest whole and the lines after it. -/
theorem multiLinePart_iff {text : String} {position stop : Nat} :
    (∃ starts, MultiLineHeadLines text position starts stop) ↔
      LineHeadRest text position stop ∨
        ∃ next starts, LineRest text position next ∧ MultiLineHeadLines text next starts stop := by
  constructor
  · rintro ⟨starts, lines⟩
    cases lines with
    | head _ line => exact .inl line
    | line _ line rest => exact .inr ⟨_, _, line, rest⟩
  · rintro (line | ⟨next, starts, line, rest⟩)
    · exact ⟨_, .head line.not_closing line⟩
    · exact ⟨_, .line line.not_closing line rest⟩

/-- `multiLineEnd ← multiLineLine+ indentation "\"\"\""`, a multi-line
string's text after an interpolation's `)` to its closing `"""`, is the
rest of the interpolation's line, the lines after it and the closing
line, as `SegmentRead`'s tail reads them before their indentation is
judged. -/
-- spec: lex.next.string.interpolation
theorem multiLineEnd_matches {text : String} {position stop : Nat} :
    Matches text position (.rule .multiLineEnd) (some stop) ↔
      ∃ next starts indentation closingStart, LineRest text position next ∧
        MultiLineLines text next starts indentation closingStart ∧
        stop = closingStart + byteLength (indentation ++ tripleQuote) := by
  rw [Matches.rule_iff, production_multiLineEnd]
  constructor
  · intro matched
    obtain ⟨closing, lines, rest⟩ := matched.sequence_cons_some
    cases lines with
    | plusStep first later =>
      obtain ⟨_, line⟩ := multiLineLine_some.1 first
      obtain ⟨starts, indentation, read, rfl⟩ := lines_of_star later rest
      exact ⟨_, starts, indentation, closing, line, read, rfl⟩
  · rintro ⟨next, starts, indentation, closingStart, line, lines, rfl⟩
    obtain ⟨indented, closes⟩ := lines.closing_data
    exact .sequenceStep (.plusStep (multiLineLine_some.2 ⟨line.not_closing, line⟩)
      (star_of_lines lines)) (closingPattern_some.2 ⟨indentation, indented, closes, rfl⟩)

/-! ### A string's head -/

/-- `stringHead ← "'" singleQuotedPart | !"\"\"\"" "\"" doubleQuotedPart
| "\"\"\"" lineEnding multiLinePart`, a string to the `\(` of its first
interpolation, is an `InterpolationHead`. -/
-- spec: lex.next.string.interpolation
theorem stringHead_matches {text : String} {start stop : Nat} :
    Matches text start (.rule .stringHead) (some stop) ↔
      ∃ frame, InterpolationHead text start stop frame := by
  rw [Matches.rule_iff, production_stringHead]
  constructor
  · intro matched
    cases matched with
    | choiceFirst single =>
      obtain ⟨middle, quote, rest⟩ := single.sequence_cons_some
      obtain ⟨character, at_, isQuote, rfl⟩ := characterLike_spelled.success quote
      simp only [beq_iff_eq] at isQuote
      subst isQuote
      exact ⟨_, .single at_ (singleQuotedPart_matches.1 rest.sequence_single)⟩
    | choiceNext _ later =>
      cases later with
      | choiceFirst double =>
        obtain ⟨middle, notTriple, rest⟩ := double.sequence_cons_some
        obtain ⟨rfl, tripleFails⟩ := notTriple.not_stop
        obtain ⟨afterQuote, quote, rest⟩ := rest.sequence_cons_some
        obtain ⟨character, at_, isQuote, rfl⟩ := characterLike_spelled.success quote
        simp only [beq_iff_eq] at isQuote
        subst isQuote
        cases tripleFails with
        | literalAbsent absent =>
          exact ⟨_, .double at_ absent (doubleQuotedPart_matches.1 rest.sequence_single)⟩
      | choiceNext _ last =>
        obtain ⟨afterQuotes, opening, rest⟩ := last.choice_single.sequence_cons_some
        obtain ⟨opens, rfl⟩ := opening.literal_some
        obtain ⟨first, ending, rest⟩ := rest.sequence_cons_some
        obtain ⟨starts, lines⟩ := multiLinePart_matches.1 rest.sequence_single
        exact ⟨_, .multiLine opens (lineEnding_some.1 ending) lines⟩
  · rintro ⟨frame, head⟩
    cases head with
    | single quote rest =>
      exact .choiceFirst (.sequenceStep (characterLike_spelled.taken (holds := (· == '\'')) quote
        (by decide)) (.sequenceStep (singleQuotedPart_matches.2 rest) .sequenceEmpty))
    | double quote notMultiLine rest =>
      refine .choiceNext (.sequenceFails
        (characterLike_spelled.absent (by rw [characterIs_of quote]; decide)))
        (.choiceFirst (.sequenceStep (.notSucceeds (.literalAbsent notMultiLine))
          (.sequenceStep (characterLike_spelled.taken (holds := (· == '"')) quote (by decide))
            (.sequenceStep (doubleQuotedPart_matches.2 rest) .sequenceEmpty))))
    | multiLine opens ending lines =>
      have quote := standsAt_head (character := '"') (rest := ['"', '"']) opens
      exact .choiceNext (.sequenceFails
        (characterLike_spelled.absent (by rw [characterIs_of quote]; decide)))
        (.choiceNext (.sequenceFails (.notFails (.literalStands opens)))
          (.choiceFirst (.sequenceStep (.literalStands opens)
            (.sequenceStep (lineEnding_some.2 ending)
              (.sequenceStep (multiLinePart_matches.2 ⟨_, lines⟩) .sequenceEmpty)))))

end FormalModel.Lexical
