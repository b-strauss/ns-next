import FormalModel.Lexical.Productions

/-!
# Reading the lexical productions

Facts about `Matches` that the equivalences of
`ProductionsEquivalence.lean` rest on: one outcome at a position, a
read that goes forward, and the expressions that read one character --
a range, any character, a class, a one-character spelling, choices of
them and `!x any` -- whose repetitions are the segmentation's greedy
runs (`Run`, `NonemptyRun`).
-/

namespace FormalModel.Lexical

open CharacterExpression

/-! ## Spellings -/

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

theorem standsAt_single {text : String} {position : Nat} {character : Char} :
    standsAt text position [character] = true ↔ characterAt text position = some character := by
  constructor
  · exact standsAt_head
  · intro first
    obtain ⟨rest, equation⟩ := restAt_of_characterAt first
    simp [standsAt, equation, List.isPrefixOf]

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

/-! ## Expressions that read one character -/

/-- `expression` reads one character, one that `holds`, and fails where
none begins. -/
def CharacterLike (text : String) (expression : CharacterExpression) (holds : Char → Bool) :
    Prop :=
  ∀ position,
    (∀ stop, Matches text position expression (some stop) ↔
      ∃ character, characterAt text position = some character ∧ holds character = true ∧
        stop = position + character.utf8Size) ∧
    (Matches text position expression none ↔ characterIs text position holds = false)

theorem CharacterLike.taken {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position : Nat}
    {character : Char} (first : characterAt text position = some character)
    (holding : holds character = true) :
    Matches text position expression (some (position + character.utf8Size)) :=
  ((like position).1 _).2 ⟨character, first, holding, rfl⟩

theorem CharacterLike.absent {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position : Nat}
    (absent : characterIs text position holds = false) :
    Matches text position expression none :=
  (like position).2.2 absent

theorem CharacterLike.success {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position stop : Nat}
    (matched : Matches text position expression (some stop)) :
    ∃ character, characterAt text position = some character ∧ holds character = true ∧
      stop = position + character.utf8Size :=
  ((like position).1 stop).1 matched

theorem CharacterLike.failure {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position : Nat}
    (matched : Matches text position expression none) :
    characterIs text position holds = false :=
  (like position).2.1 matched

/-- Either a character-like expression reads its character, or it
fails. -/
theorem CharacterLike.decide {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) (position : Nat) :
    (∃ character, characterAt text position = some character ∧ holds character = true ∧
      Matches text position expression (some (position + character.utf8Size))) ∨
    (characterIs text position holds = false ∧ Matches text position expression none) := by
  cases holding : characterIs text position holds
  · exact .inr ⟨rfl, like.absent holding⟩
  · cases first : characterAt text position with
    | none => simp [characterIs, first] at holding
    | some character =>
      have : holds character = true := by simpa [characterIs, first] using holding
      exact .inl ⟨character, rfl, this, like.taken first this⟩

theorem characterLike_range {text : String} {low high : Char} :
    CharacterLike text (.range low high) (inRange low high) := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | rangeTaken first within => exact ⟨_, first, within, rfl⟩
  · rintro ⟨character, first, within, rfl⟩
    exact .rangeTaken first within
  · intro matched
    cases matched with
    | rangeAbsent absent => exact absent
  · exact .rangeAbsent

theorem characterLike_any {text : String} : CharacterLike text .any (fun _ => true) := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | anyTaken first => exact ⟨_, first, rfl, rfl⟩
  · rintro ⟨character, first, _, rfl⟩
    exact .anyTaken first
  · intro matched
    cases matched with
    | anyAbsent ends => simp [characterIs, ends]
  · intro absent
    apply Matches.anyAbsent
    cases first : characterAt text position with
    | none => rfl
    | some character => simp [characterIs, first] at absent

theorem characterLike_class {text : String} {name : String} {holds : Char → Bool} :
    CharacterLike text (.characterClass name holds) holds := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | classTaken first holding => exact ⟨_, first, holding, rfl⟩
  · rintro ⟨character, first, holding, rfl⟩
    exact .classTaken first holding
  · intro matched
    cases matched with
    | classAbsent absent => exact absent
  · exact .classAbsent

theorem characterLike_spelled {text : String} {character : Char} :
    CharacterLike text (.literal [character]) (· == character) := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | literalStands stands =>
      exact ⟨character, standsAt_single.1 stands, by simp, by simp [byteLength]⟩
  · rintro ⟨other, first, holding, rfl⟩
    simp at holding
    subst holding
    have := Matches.literalStands (text := text) (position := position)
      (standsAt_single.2 first)
    simpa [byteLength] using this
  · intro matched
    cases matched with
    | literalAbsent absent =>
      cases first : characterAt text position with
      | none => simp [characterIs, first]
      | some other =>
        simp only [characterIs, first, Option.any_some, beq_eq_false_iff_ne, ne_eq]
        rintro rfl
        rw [standsAt_single.2 first] at absent
        cases absent
  · intro absent
    apply Matches.literalAbsent
    cases stands : standsAt text position [character]
    · rfl
    · rw [characterIs_of (standsAt_single.1 stands)] at absent
      simp at absent

/-! ## Shapes that never fail or never succeed -/

theorem Matches.sequence_nil {text : String} {position : Nat} {result : Option Nat}
    (matched : Matches text position (.sequence []) result) : result = some position := by
  cases matched
  rfl

theorem Matches.choice_nil {text : String} {position : Nat} {result : Option Nat}
    (matched : Matches text position (.choice []) result) : result = none := by
  cases matched
  rfl

/-- A repetition never fails. -/
theorem Matches.star_some {text : String} {position : Nat} {expression : CharacterExpression}
    (matched : Matches text position (.star expression) none) : False := by
  generalize shape : CharacterExpression.star expression = written at matched
  generalize outcome : (none : Option Nat) = result at matched
  induction matched with
  | starStop => cases outcome
  | starStep _ _ _ restIh => exact restIh shape outcome
  | _ => cases shape

/-- An optional part never fails. -/
theorem Matches.optional_some {text : String} {position : Nat} {expression : CharacterExpression}
    (matched : Matches text position (.optional expression) none) : False := by
  cases matched

/-- A predicate reads nothing. -/
theorem Matches.not_stop {text : String} {position stop : Nat} {expression : CharacterExpression}
    (matched : Matches text position (.notFollowedBy expression) (some stop)) :
    stop = position ∧ Matches text position expression none := by
  cases matched with
  | notSucceeds failed => exact ⟨rfl, failed⟩

theorem Matches.not_none {text : String} {position : Nat} {expression : CharacterExpression}
    (matched : Matches text position (.notFollowedBy expression) none) :
    ∃ stop, Matches text position expression (some stop) := by
  cases matched with
  | notFails taken => exact ⟨_, taken⟩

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
  | _ =>
    intro stop same
    cases same
    all_goals omega

/-! ## Combining one-character expressions -/

theorem characterLike_choice_nil {text : String} :
    CharacterLike text (.choice []) (fun _ => false) := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched.choice_nil
  · rintro ⟨_, _, holding, _⟩
    cases holding
  · intro _
    simp [characterIs]
  · intro _
    exact .choiceEmpty

theorem characterLike_choice_cons {text : String} {alternative : CharacterExpression}
    {alternatives : List CharacterExpression} {first rest : Char → Bool}
    (firstLike : CharacterLike text alternative first)
    (restLike : CharacterLike text (.choice alternatives) rest) :
    CharacterLike text (.choice (alternative :: alternatives))
      (fun character => first character || rest character) := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | choiceFirst taken =>
      obtain ⟨character, at_, holding, rfl⟩ := firstLike.success taken
      exact ⟨character, at_, by simp [holding], rfl⟩
    | choiceNext failed later =>
      obtain ⟨character, at_, holding, rfl⟩ := restLike.success later
      exact ⟨character, at_, by simp [holding], rfl⟩
  · rintro ⟨character, at_, holding, rfl⟩
    cases firstHolds : first character
    · have firstFails := firstLike.absent (by rw [characterIs_of at_]; exact firstHolds)
      have restHolds : rest character = true := by simpa [firstHolds] using holding
      exact .choiceNext firstFails (restLike.taken at_ restHolds)
    · exact .choiceFirst (firstLike.taken at_ firstHolds)
  · intro matched
    cases matched with
    | choiceNext failed later =>
      have one := firstLike.failure failed
      have other := restLike.failure later
      cases at_ : characterAt text position with
      | none => simp [characterIs, at_]
      | some character =>
        rw [characterIs_of at_] at one other ⊢
        simp [one, other]
  · intro absent
    cases at_ : characterAt text position with
    | none =>
      have none_ : ∀ holds, characterIs text position holds = false := by
        intro holds
        simp [characterIs, at_]
      exact .choiceNext (firstLike.absent (none_ _)) (restLike.absent (none_ _))
    | some character =>
      rw [characterIs_of at_] at absent
      simp only [Bool.or_eq_false_iff] at absent
      exact .choiceNext (firstLike.absent (by rw [characterIs_of at_]; exact absent.1))
        (restLike.absent (by rw [characterIs_of at_]; exact absent.2))

theorem characterLike_unless {text : String} {excluded : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text excluded holds) :
    CharacterLike text (.sequence [.notFollowedBy excluded, .any])
      (fun character => !holds character) := by
  have anyLike : CharacterLike text .any (fun _ => true) := characterLike_any
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | sequenceStep notMatched rest =>
      obtain ⟨rfl, failed⟩ := notMatched.not_stop
      cases rest with
      | sequenceStep anyMatched empty =>
        cases empty.sequence_nil
        obtain ⟨character, at_, _, rfl⟩ := anyLike.success anyMatched
        have := like.failure failed
        rw [characterIs_of at_] at this
        exact ⟨character, at_, by simp [this], rfl⟩
  · rintro ⟨character, at_, holding, rfl⟩
    have failed := like.absent (by rw [characterIs_of at_]; simpa using holding)
    exact .sequenceStep (.notSucceeds failed)
      (.sequenceStep (anyLike.taken at_ rfl) .sequenceEmpty)
  · intro matched
    cases matched with
    | sequenceFails notMatched =>
      obtain ⟨_, taken⟩ := notMatched.not_none
      obtain ⟨character, at_, holding, _⟩ := like.success taken
      rw [characterIs_of at_]
      simp [holding]
    | sequenceStep notMatched rest =>
      obtain ⟨same, _⟩ := notMatched.not_stop
      rw [same] at rest
      cases rest with
      | sequenceFails anyFailed =>
        have := anyLike.failure anyFailed
        cases at_ : characterAt text position with
        | none => simp [characterIs, at_]
        | some character => rw [characterIs_of at_] at this; cases this
      | sequenceStep _ empty => cases empty.sequence_nil
  · intro absent
    cases at_ : characterAt text position with
    | none =>
      have nothing : ∀ holds, characterIs text position holds = false := by
        intro holds
        simp [characterIs, at_]
      exact .sequenceStep (.notSucceeds (like.absent (nothing _)))
        (.sequenceFails (anyLike.absent (nothing _)))
    | some character =>
      rw [characterIs_of at_] at absent
      have holding : holds character = true := by simpa using absent
      exact .sequenceFails (.notFails (like.taken at_ holding))

theorem characterLike_rule {text : String} {name : LexicalName} {holds : Char → Bool}
    (like : CharacterLike text (production name) holds) : CharacterLike text (.rule name) holds := by
  intro position
  refine ⟨fun stop => ⟨?_, ?_⟩, ⟨?_, ?_⟩⟩
  · intro matched
    cases matched with
    | rule inner => exact like.success inner
  · intro holding
    exact .rule (((like position).1 stop).2 holding)
  · intro matched
    cases matched with
    | rule inner => exact like.failure inner
  · intro absent
    exact .rule (like.absent absent)

theorem CharacterLike.congr {text : String} {expression : CharacterExpression}
    {holds other : Char → Bool} (like : CharacterLike text expression holds)
    (same : ∀ character, holds character = other character) :
    CharacterLike text expression other := by
  have : holds = other := funext same
  subst this
  exact like

/-! ## Repetitions of one character -/

theorem CharacterLike.star_run {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position stop : Nat}
    (matched : Matches text position (.star expression) (some stop)) :
    Run text holds position stop := by
  generalize shape : CharacterExpression.star expression = written at matched
  generalize outcome : (some stop : Option Nat) = result at matched
  induction matched generalizing stop with
  | starStop failed =>
    cases shape
    cases outcome
    exact .stop (like.failure failed)
  | starStep taken _ _ restIh =>
    cases shape
    obtain ⟨character, at_, holding, rfl⟩ := like.success taken
    exact .step at_ holding (restIh rfl outcome)
  | _ => cases shape

theorem CharacterLike.run_star {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position stop : Nat}
    (run : Run text holds position stop) :
    Matches text position (.star expression) (some stop) := by
  induction run with
  | stop ends => exact .starStop (like.absent ends)
  | step at_ holding _ restIh => exact .starStep (like.taken at_ holding) restIh

theorem CharacterLike.plus_run {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position stop : Nat} :
    Matches text position (.plus expression) (some stop) ↔ NonemptyRun text holds position stop := by
  constructor
  · intro matched
    cases matched with
    | plusStep taken rest =>
      obtain ⟨character, at_, holding, rfl⟩ := like.success taken
      exact .intro at_ holding (like.star_run rest)
  · rintro ⟨at_, holding, rest⟩
    exact .plusStep (like.taken at_ holding) (like.run_star rest)

theorem CharacterLike.plus_fails {text : String} {expression : CharacterExpression}
    {holds : Char → Bool} (like : CharacterLike text expression holds) {position : Nat} :
    Matches text position (.plus expression) none ↔ characterIs text position holds = false := by
  constructor
  · intro matched
    cases matched with
    | plusFails failed => exact like.failure failed
    | plusStep _ rest => exact rest.star_some.elim
  · intro absent
    exact .plusFails (like.absent absent)

/-! ## Productions by name -/

theorem Matches.rule_iff {text : String} {position : Nat} {name : LexicalName}
    {result : Option Nat} :
    Matches text position (.rule name) result ↔ Matches text position (production name) result := by
  constructor
  · intro matched
    cases matched with
    | rule inner => exact inner
  · exact .rule

theorem Matches.literal_result {text : String} {position : Nat} {spelling : List Char}
    {result : Option Nat} (matched : Matches text position (.literal spelling) result) :
    result = if standsAt text position spelling then some (position + byteLength spelling)
      else none := by
  cases matched with
  | literalStands stands => simp [stands]
  | literalAbsent absent => simp [absent]

theorem Matches.literal_eval (text : String) (position : Nat) (spelling : List Char) :
    Matches text position (.literal spelling)
      (if standsAt text position spelling then some (position + byteLength spelling)
        else none) := by
  cases stands : standsAt text position spelling
  · exact .literalAbsent stands
  · exact .literalStands stands

theorem Matches.not_literal_iff {text : String} {position : Nat} {spelling : List Char}
    {result : Option Nat} :
    Matches text position (.notFollowedBy (.literal spelling)) result ↔
      result = if standsAt text position spelling then none else some position := by
  constructor
  · intro matched
    cases matched with
    | notSucceeds failed =>
      have := failed.literal_result
      split at this
      · cases this
      · simp [*]
    | notFails taken =>
      have := taken.literal_result
      split at this
      · simp [*]
      · cases this
  · rintro rfl
    cases stands : standsAt text position spelling
    · exact .notSucceeds (.literalAbsent stands)
    · exact .notFails (.literalStands stands)

/-! ## The one-character expressions of the productions -/

theorem characterLike_letter {text : String} : CharacterLike text (.rule .letter) isLetter :=
  (characterLike_rule (name := .letter)
    (characterLike_choice_cons characterLike_range
      (characterLike_choice_cons characterLike_range characterLike_choice_nil))).congr
    (fun character => by simp [isLetter, inRange])

theorem characterLike_digit {text : String} : CharacterLike text (.rule .digit) isDigit :=
  (characterLike_rule (name := .digit) characterLike_range).congr
    (fun character => by simp [isDigit, inRange])

theorem characterLike_extendedDigit {text : String} :
    CharacterLike text (.rule .extendedDigit) isExtendedDigit :=
  (characterLike_rule (name := .extendedDigit)
    (characterLike_choice_cons characterLike_digit
      (characterLike_choice_cons characterLike_range characterLike_choice_nil))).congr
    (fun character => by simp [isExtendedDigit, inRange])

theorem characterLike_identifierStart {text : String} :
    CharacterLike text (.choice [.rule .letter, (.literal ['_'])]) isIdentifierStart :=
  (characterLike_choice_cons characterLike_letter
    (characterLike_choice_cons characterLike_spelled characterLike_choice_nil)).congr
    (fun character => by simp [isIdentifierStart])

theorem characterLike_identifierPart {text : String} :
    CharacterLike text (.choice [.rule .letter, .rule .digit, (.literal ['_'])]) isIdentifierPart :=
  (characterLike_choice_cons characterLike_letter
    (characterLike_choice_cons characterLike_digit
      (characterLike_choice_cons characterLike_spelled characterLike_choice_nil))).congr
    (fun character => by simp [isIdentifierPart, Bool.or_assoc])

theorem characterLike_lineCommentCharacter {text : String} :
    CharacterLike text (.sequence [.notFollowedBy (.rule .lineBreak), .any])
      (fun character => !isLineBreak character) :=
  characterLike_unless ((characterLike_rule (name := .lineBreak)
    (characterLike_choice_cons characterLike_spelled
      (characterLike_choice_cons characterLike_spelled characterLike_choice_nil))).congr
    (fun character => by simp [isLineBreak]))

theorem characterLike_tagCharacter {text : String} :
    CharacterLike text (.sequence [.notFollowedBy (.choice [whitespaceClass, (.literal [':'])]), .any])
      isTagCharacter :=
  (characterLike_unless (characterLike_choice_cons characterLike_class
    (characterLike_choice_cons characterLike_spelled characterLike_choice_nil))).congr
    (fun character => by simp [isTagCharacter, bne])

theorem characterLike_selectorStart {text : String} :
    CharacterLike text (.choice [(.literal ['-']), specialCharacterClass]) startsBinarySelector :=
  (characterLike_choice_cons characterLike_spelled
    (characterLike_choice_cons characterLike_class characterLike_choice_nil)).congr
    (fun character => by simp [startsBinarySelector])

end FormalModel.Lexical
