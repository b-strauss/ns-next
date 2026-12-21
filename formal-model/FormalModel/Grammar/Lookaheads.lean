import FormalModel.Grammar.Points

/-!
# The predicates a premise is written as

A constructor of `Derives` states each decision of the PEG's that is a
rule of the language as a premise, a Boolean function of the tokens
(`Derivation.lean`, "The lookaheads a premise reads"). The book writes
each premise as a predicate, `&e` where the function holds and `!e`
where it does not, in the grammar and in the PEG alike
(`docs/spec/language/grammar.md`, `r[syntax.peg]`). This module states,
for every such function, the expression `e` the book writes for it and
proves that `e` asks what the function answers, in both of the book's
readings (`PremisePredicate`):

- the grammar's: `e` read declaratively (`Reads`) -- an optional part
  present or absent, a repetition any number of times, any alternative
  of a choice, a predicate a condition on the tokens that follow --
  derives a beginning of the tokens exactly where the function holds;
- the PEG's: `e` evaluated by the reference interpreter in the book's
  table succeeds exactly where the function holds.

`generate-grammar` takes the expression it prints for a premise from
here, by the function's name, so that no expression the book prints for
a premise goes unproved.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The grammar's reading of a predicate's expression -/

/-- `step` taken any number of times, from `input` to `rest`: the
grammar's reading of a repetition. -/
inductive Repeats (step : List GrammarToken → List GrammarToken → Prop) :
    List GrammarToken → List GrammarToken → Prop where
  | done {input : List GrammarToken} : Repeats step input input
  | more {input middle rest : List GrammarToken} (first : step input middle)
      (again : Repeats step middle rest) : Repeats step input rest

mutual

/-- `Reads dialect expression input rest`: `expression`, read as the
grammar reads its productions, derives the tokens of `input` before
`rest` -- a terminal as `Matches` reads it, a nonterminal as `Derives`
derives it, an optional part present or absent, a repetition any number
of times, any alternative of a choice, `~ x` with its first token joined
to the one before it, and a predicate `&x` or `!x` reading nothing where
some beginning of the tokens, or none, is what `x` derives. A label, a
throw and a level change nothing the grammar derives (`r[syntax.peg]`). -/
-- spec: syntax.peg
def Reads (dialect : Dialect) :
    PegExpression → List GrammarToken → List GrammarToken → Prop
  | .terminal terminal, input, rest => ∃ token, Matches dialect terminal input rest token
  | .nonterminal nonterminal, input, rest => ∃ tree, Derives dialect nonterminal input rest tree
  | .sequence parts, input, rest => ReadsSequence dialect parts input rest
  | .choice alternatives, input, rest => ReadsChoice dialect alternatives input rest
  | .labeledChoice alternatives, input, rest => ReadsChoice dialect alternatives input rest
  | .star inner, input, rest => Repeats (Reads dialect inner) input rest
  | .plus inner, input, rest =>
    ∃ middle, Reads dialect inner input middle ∧ Repeats (Reads dialect inner) middle rest
  | .optional inner, input, rest => rest = input ∨ Reads dialect inner input rest
  | .notFollowedBy inner, input, rest => rest = input ∧ ¬ ∃ after, Reads dialect inner input after
  | .followedBy inner, input, rest => rest = input ∧ ∃ after, Reads dialect inner input after
  | .throwing inner _, input, rest => Reads dialect inner input rest
  | .touching inner, input, rest => beginsJoined input = true ∧ Reads dialect inner input rest
  | .level inner, input, rest => Reads dialect inner input rest
  | .opensLevel inner, input, rest => Reads dialect inner input rest

/-- A sequence's parts read one after another. -/
def ReadsSequence (dialect : Dialect) :
    List PegExpression → List GrammarToken → List GrammarToken → Prop
  | [], input, rest => rest = input
  | part :: later, input, rest =>
    ∃ middle, Reads dialect part input middle ∧ ReadsSequence dialect later middle rest

/-- Any alternative of a choice. -/
def ReadsChoice (dialect : Dialect) :
    List PegExpression → List GrammarToken → List GrammarToken → Prop
  | [], _, _ => False
  | alternative :: later, input, rest =>
    Reads dialect alternative input rest ∨ ReadsChoice dialect later input rest

end

/-- `expression` is what `function` asks, in both of the book's
readings: read as the grammar reads it, it derives a beginning of the
tokens exactly where `function` holds of them (`declarative`), and
evaluated by the PEG in the book's table, it succeeds at a position
exactly where `function` holds of the tokens from there (`parsed`). -/
structure PremisePredicate (function : List GrammarToken → Bool) where
  expression : PegExpression
  declarative : ∀ (dialect : Dialect) (input : List GrammarToken),
    function input = true ↔ ∃ rest, Reads dialect expression input rest
  parsed : ∀ (dialect : Dialect) (tokens : Array GrammarToken) (position : Position)
    (depth : Nat), function (position.input tokens) = true ↔
      ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect expression position
        depth (.success children rest newDepth)

/-! ## The grammar's reading of the parts -/

section Parts

variable {dialect : Dialect} {input rest : List GrammarToken}

theorem reads_sequence_nil : Reads dialect (.sequence []) input rest ↔ rest = input := Iff.rfl

theorem reads_sequence_cons {part : PegExpression} {later : List PegExpression} :
    Reads dialect (.sequence (part :: later)) input rest ↔
      ∃ middle, Reads dialect part input middle ∧ Reads dialect (.sequence later) middle rest :=
  Iff.rfl

theorem reads_choice_nil : Reads dialect (.choice []) input rest ↔ False := Iff.rfl

theorem reads_choice_cons {alternative : PegExpression} {later : List PegExpression} :
    Reads dialect (.choice (alternative :: later)) input rest ↔
      Reads dialect alternative input rest ∨ Reads dialect (.choice later) input rest :=
  Iff.rfl

theorem reads_optional {inner : PegExpression} :
    Reads dialect (.optional inner) input rest ↔ rest = input ∨ Reads dialect inner input rest :=
  Iff.rfl

theorem reads_star {inner : PegExpression} :
    Reads dialect (.star inner) input rest ↔ Repeats (Reads dialect inner) input rest := Iff.rfl

theorem reads_followedBy {inner : PegExpression} :
    Reads dialect (.followedBy inner) input rest ↔
      rest = input ∧ ∃ after, Reads dialect inner input after :=
  Iff.rfl

theorem reads_notFollowedBy {inner : PegExpression} :
    Reads dialect (.notFollowedBy inner) input rest ↔
      rest = input ∧ ¬ ∃ after, Reads dialect inner input after :=
  Iff.rfl

theorem reads_touching {inner : PegExpression} :
    Reads dialect (.touching inner) input rest ↔
      beginsJoined input = true ∧ Reads dialect inner input rest :=
  Iff.rfl

theorem reads_nonterminal {nonterminal : Nonterminal} :
    Reads dialect (.nonterminal nonterminal) input rest ↔
      ∃ tree, Derives dialect nonterminal input rest tree :=
  Iff.rfl

/-- A terminal no split applies to matches a token it accepts, whole. -/
theorem matches_whole_iff {terminal : Terminal} {token : GrammarToken}
    (unsplit : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar) :
    Matches dialect terminal input rest token ↔ input = token :: rest ∧
        terminal.accepts token = true := by
  constructor
  · intro matched
    cases matched with
    | whole accepted => exact ⟨rfl, accepted⟩
    | closingAngleSplit => exact absurd rfl unsplit.1
    | expectedBarSplit => exact absurd rfl unsplit.2
  · rintro ⟨rfl, accepted⟩
    exact .whole accepted

/-- A terminal no split applies to reads one token it accepts. -/
theorem reads_terminal {terminal : Terminal}
    (unsplit : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar) :
    Reads dialect (.terminal terminal) input rest ↔
      ∃ token, input = token :: rest ∧ terminal.accepts token = true := by
  simp only [Reads, matches_whole_iff unsplit]

/-- `classCategory` derives one string. -/
theorem derives_classCategory_iff :
    (∃ tree, Derives dialect .classCategory input rest tree) ↔
      ∃ token, input = token :: rest ∧ TokenCondition.isString token = true := by
  constructor
  · rintro ⟨_, derived⟩
    cases derived with
    | classCategory items =>
      cases items with
      | terminal matched later =>
        cases later
        rw [matches_whole_iff (by decide)] at matched
        exact ⟨_, matched.1, by simpa [Terminal.accepts] using matched.2⟩
  · rintro ⟨token, rfl, string⟩
    exact ⟨_, .classCategory (.terminal (.whole (by simpa [Terminal.accepts] using string)) .done)⟩

/-- `specialToken` derives one special token. -/
theorem derives_specialToken_iff :
    (∃ tree, Derives dialect .specialToken input rest tree) ↔
      ∃ token, input = token :: rest ∧ TokenCondition.isSpecialToken token = true := by
  constructor
  · rintro ⟨_, derived⟩
    cases derived <;>
      rename_i items <;>
      cases items with
      | terminal matched later =>
        cases later
        rw [matches_whole_iff (by decide)] at matched
        refine ⟨_, matched.1, ?_⟩
        have accepted := matched.2
        simp only [Terminal.accepts, beq_iff_eq] at accepted
        simp [TokenCondition.isSpecialToken, accepted]
  · rintro ⟨token, rfl, special⟩
    simp only [TokenCondition.isSpecialToken, Bool.or_eq_true, beq_iff_eq] at special
    rcases special with ((((selector | equals) | lessThan) | greaterThan) | bar) | doubleBar
    · exact ⟨_, .specialTokenSelector (.terminal (.whole (by simpa [Terminal.accepts]
        using selector)) .done)⟩
    · exact ⟨_, .specialTokenEquals (.terminal (.whole (by simp [Terminal.accepts, equals])) .done)⟩
    · exact ⟨_, .specialTokenLessThan
        (.terminal (.whole (by simp [Terminal.accepts, lessThan])) .done)⟩
    · exact ⟨_, .specialTokenGreaterThan
        (.terminal (.whole (by simp [Terminal.accepts, greaterThan])) .done)⟩
    · exact ⟨_, .specialTokenBar (.terminal (.whole (by simp [Terminal.accepts, bar])) .done)⟩
    · exact ⟨_, .specialTokenDoubleBar
        (.terminal (.whole (by simp [Terminal.accepts, doubleBar])) .done)⟩

/-- `~ specialToken` reads one special token joined to the token before
it. -/
theorem reads_joinedSpecialToken :
    Reads dialect (.touching (.rule .specialToken)) input rest ↔
      ∃ token, input = token :: rest ∧
        (token.joined && TokenCondition.isSpecialToken token) = true := by
  simp only [Reads, derives_specialToken_iff]
  constructor
  · rintro ⟨joined, token, rfl, special⟩
    exact ⟨token, rfl, by simp_all [beginsJoined]⟩
  · rintro ⟨token, rfl, both⟩
    simp only [Bool.and_eq_true] at both
    exact ⟨by simp [beginsJoined, both.1], token, rfl, both.2⟩

/-- Where no special token stands joined first, the special tokens
joined at the start are none. -/
theorem afterJoinedSpecialTokens_of_ends {tokens : List GrammarToken}
    (ends : beginsWithJoinedSpecialToken tokens = false) :
    afterJoinedSpecialTokens tokens = tokens := by
  cases tokens with
  | nil => rfl
  | cons first later =>
    simp only [beginsWithJoinedSpecialToken] at ends
    simp [afterJoinedSpecialTokens, ends]

/-- `(~ specialToken)* !(~ specialToken)` read as the grammar reads it:
the repetition takes every special token joined at the start, as the
PEG's does (`afterJoinedSpecialTokens`). -/
theorem joinedSpecialTokens_reads_all {middle : List GrammarToken} :
    (Repeats (Reads dialect (.touching (.rule .specialToken))) input middle ∧
      ¬ ∃ after, Reads dialect (.touching (.rule .specialToken)) middle after) ↔
      middle = afterJoinedSpecialTokens input := by
  have stops : ∀ tokens : List GrammarToken,
      (¬ ∃ after, Reads dialect (.touching (.rule .specialToken)) tokens after) ↔
        beginsWithJoinedSpecialToken tokens = false := by
    intro tokens
    cases tokens with
    | nil => simp [reads_joinedSpecialToken, beginsWithJoinedSpecialToken]
    | cons first later =>
      simp [reads_joinedSpecialToken, beginsWithJoinedSpecialToken]
  constructor
  · rintro ⟨repeated, stopped⟩
    rw [stops] at stopped
    induction repeated with
    | done => exact (afterJoinedSpecialTokens_of_ends stopped).symm
    | more first _ again =>
      rw [reads_joinedSpecialToken] at first
      obtain ⟨token, rfl, special⟩ := first
      rw [again stopped]
      simp [afterJoinedSpecialTokens, special]
  · rintro rfl
    rw [stops]
    refine ⟨?_, afterJoinedSpecialTokens_ends input⟩
    induction input with
    | nil => exact .done
    | cons first later again =>
      by_cases special : (first.joined && TokenCondition.isSpecialToken first) = true
      · simp only [afterJoinedSpecialTokens, special, ↓reduceIte]
        exact .more (reads_joinedSpecialToken.mpr ⟨first, rfl, special⟩) again
      · simp only [afterJoinedSpecialTokens, special, Bool.false_eq_true, ↓reduceIte]
        exact .done

end Parts

/-! ## The PEG's reading of the parts -/

section Evaluation

variable {dialect : Dialect} {tokens : Array GrammarToken} {position : Position} {depth : Nat}

/-- An expression that never throws and does not fail succeeds. -/
theorem succeeds_of_not_fails {expression : PegExpression}
    (never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      expression).mayThrow = false)
    (notFailed : ¬ Evaluates (grammarTable dialect) tokens dialect expression position
        depth .failure) :
    ∃ children rest newDepth,
      Evaluates (grammarTable dialect) tokens dialect expression position depth
      (.success children rest newDepth) := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | success => exact ⟨_, _, _, evaluated⟩
  | failure => exact absurd evaluated notFailed
  | thrown => exact (obeys.never never).elim

/-- A terminal no split applies to succeeds on a token it accepts. -/
theorem terminal_succeeds_iff {terminal : Terminal}
    (unsplit : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar) :
    (∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect (.terminal terminal)
      position depth (.success children rest newDepth)) ↔
      ∃ token later, position.input tokens = token :: later ∧ terminal.accepts token = true := by
  constructor
  · rintro ⟨_, _, _, evaluated⟩
    obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole unsplit evaluated
    exact ⟨token, _, inputIs, accepted⟩
  · rintro ⟨token, later, placed, accepted⟩
    obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
      (depth := depth) placed accepted
    exact ⟨_, _, _, read⟩

/-- A choice of terminals no split applies to succeeds on a token one of
them accepts. -/
theorem terminals_succeed_iff {terminals : List Terminal}
    (unsplit : ∀ terminal ∈ terminals, terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar)
    (never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.choice (terminals.map .terminal))).mayThrow = false) :
    (∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect
      (.choice (terminals.map .terminal)) position depth (.success children rest newDepth)) ↔
      ∃ token later, position.input tokens = token :: later ∧
        ∃ terminal ∈ terminals, terminal.accepts token = true := by
  constructor
  · rintro ⟨_, _, _, evaluated⟩
    obtain ⟨alternative, member, read⟩ :=
      EvaluatesChoice.decided_member (Evaluates.choice_success evaluated rfl) nofun
    obtain ⟨terminal, terminalMember, rfl⟩ := List.mem_map.mp member
    obtain ⟨token, inputIs, accepted⟩ :=
      Evaluates.terminal_whole (unsplit terminal terminalMember) read
    exact ⟨token, _, inputIs, terminal, terminalMember, accepted⟩
  · rintro ⟨token, later, placed, terminal, member, accepted⟩
    obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
      (depth := depth) placed accepted
    exact choice_succeeds (List.mem_map_of_mem member) never read

end Evaluation

/-! ## The predicates -/

/-- `accessModifier`, what `beginsWithAccessModifier` asks. -/
def accessModifierPredicate : PremisePredicate beginsWithAccessModifier where
  expression := .terminal .accessModifier
  declarative dialect input := by
    rw [show (∃ rest, Reads dialect (.terminal .accessModifier) input rest) ↔
        ∃ rest token, input = token :: rest ∧ Terminal.accepts .accessModifier token = true from
      exists_congr fun _ => reads_terminal (by decide)]
    cases input <;> simp [beginsWithAccessModifier, Terminal.accepts, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    rw [terminal_succeeds_iff (by decide)]
    cases position.input tokens <;> simp [beginsWithAccessModifier, Terminal.accepts]

/-- Whether the tokens begin with the identifier `NewspeakNext`, the
language id that selects the dialect NewspeakNext (`selectedDialect`). -/
def beginsWithNewspeakNext : List GrammarToken → Bool
  | token :: _ => TokenCondition.isWord "NewspeakNext" token
  | [] => false

/-- The dialect a language id selects is NewspeakNext exactly where the
tokens from it begin with `NewspeakNext`, and Newspeak3 everywhere
else: the premise `selectedDialect` on a module's first token is the
predicate `&"NewspeakNext"` in NewspeakNext and `!"NewspeakNext"` in
Newspeak3 (`r[syntax.dialect]`). -/
-- spec: syntax.dialect
theorem selectedDialect_iff {identifier : GrammarToken} {later : List GrammarToken}
    {dialect : Dialect} :
    selectedDialect identifier = dialect ↔
      beginsWithNewspeakNext (identifier :: later) = (dialect == .newspeakNext) := by
  cases dialect <;> by_cases next : TokenCondition.isWord "NewspeakNext" identifier = true <;>
    simp [selectedDialect, beginsWithNewspeakNext, next]

/-- `"NewspeakNext"`, what `beginsWithNewspeakNext` asks. -/
def newspeakNextPredicate : PremisePredicate beginsWithNewspeakNext where
  expression := .word "NewspeakNext"
  declarative dialect input := by
    rw [show (∃ rest, Reads dialect (.word "NewspeakNext") input rest) ↔
        ∃ rest token, input = token :: rest ∧ Terminal.accepts (.word "NewspeakNext") token = true
        from exists_congr fun _ => reads_terminal (by decide)]
    cases input <;> simp [beginsWithNewspeakNext, Terminal.accepts, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    rw [terminal_succeeds_iff (by decide)]
    cases position.input tokens <;> simp [beginsWithNewspeakNext, Terminal.accepts]

/-- `"extends"`, what `beginsWithExtends` asks
(`r[syntax.next.class-declaration]`). -/
-- spec: syntax.next.class-declaration
def extendsPredicate : PremisePredicate beginsWithExtends where
  expression := .word "extends"
  declarative dialect input := by
    rw [show (∃ rest, Reads dialect (.word "extends") input rest) ↔
        ∃ rest token, input = token :: rest ∧ Terminal.accepts (.word "extends") token = true
        from exists_congr fun _ => reads_terminal (by decide)]
    cases input <;> simp [beginsWithExtends, Terminal.accepts, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    rw [terminal_succeeds_iff (by decide)]
    cases position.input tokens <;> simp [beginsWithExtends, Terminal.accepts]

/-- `"{"`, what `beginsWithLeftBrace` asks: the word before it is a
factory's or a message's, not a clause's (`r[syntax.next.unreserved-word]`). -/
-- spec: syntax.next.unreserved-word
def leftBracePredicate : PremisePredicate beginsWithLeftBrace where
  expression := .token .leftBrace
  declarative dialect input := by
    rw [show (∃ rest, Reads dialect (.token .leftBrace) input rest) ↔
        ∃ rest token, input = token :: rest ∧ Terminal.accepts (.kind .leftBrace) token = true
        from exists_congr fun _ => reads_terminal (by decide)]
    cases input <;> simp [beginsWithLeftBrace, Terminal.accepts, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    rw [terminal_succeeds_iff (by decide)]
    cases position.input tokens <;> simp [beginsWithLeftBrace, Terminal.accepts]

/-- `"object" ("{" | "extends")`, what `beginsWithObjectLiteral` asks:
where an object literal begins, `object` names nothing
(`r[syntax.next.unreserved-word]`). -/
-- spec: syntax.next.unreserved-word
def objectLiteralPredicate : PremisePredicate beginsWithObjectLiteral where
  expression := objectLiteralBegins
  declarative dialect input := by
    rcases input with _ | ⟨first, _ | ⟨second, later⟩⟩ <;>
      simp [objectLiteralBegins, Reads, ReadsSequence, ReadsChoice, matches_whole_iff,
        Terminal.accepts, beginsWithObjectLiteral, TokenCondition.isWord]
    constructor
    · rintro ⟨object, brace | extendsWord⟩
      · exact ⟨later, _, ⟨first, ⟨rfl, rfl⟩, object⟩, .inl ⟨second, rfl, brace⟩⟩
      · exact ⟨later, _, ⟨first, ⟨rfl, rfl⟩, object⟩, .inr ⟨second, rfl, extendsWord⟩⟩
    · rintro ⟨rest, middle, ⟨token, ⟨rfl, rfl⟩, object⟩, ⟨token', same, brace⟩ | ⟨token', same,
        extendsWord⟩⟩ <;>
        (simp only [List.cons.injEq] at same; obtain ⟨rfl, rfl⟩ := same)
      · exact ⟨object, .inl brace⟩
      · exact ⟨object, .inr extendsWord⟩
  parsed dialect tokens position depth := by
    constructor
    · intro begins
      obtain ⟨_, _, succeeded⟩ := objectLiteralBegins_succeeds (table := grammarTable dialect)
        (dialect := dialect) (depth := depth) begins
      exact ⟨_, _, _, succeeded⟩
    · rintro ⟨_, _, _, succeeded⟩
      cases begins : beginsWithObjectLiteral (position.input tokens)
      · cases Evaluates.deterministic succeeded (objectLiteralBegins_fails begins)
      · rfl

/-- `("class" | accessModifier)`, what `beginsWithClassOrAccessModifier`
asks. -/
def classOrAccessModifierPredicate : PremisePredicate beginsWithClassOrAccessModifier where
  expression := .choice [.token .classWord, .terminal .accessModifier]
  declarative dialect input := by
    cases input <;>
      simp [Reads, ReadsChoice, matches_whole_iff, Terminal.accepts,
        beginsWithClassOrAccessModifier, and_assoc, exists_eq_left', exists_or]
  parsed dialect tokens position depth := by
    have := terminals_succeed_iff (dialect := dialect) (tokens := tokens) (position := position)
      (depth := depth) (terminals := [.kind .classWord, .accessModifier]) (by decide)
      (by cases dialect <;> decide)
    simp only [List.map] at this
    rw [this]
    cases position.input tokens <;> simp [beginsWithClassOrAccessModifier, Terminal.accepts]

/-- `("outer" | "self" | "super")`, what `beginsWithInheritancePrefix`
asks. -/
def inheritancePrefixPredicate : PremisePredicate beginsWithInheritancePrefix where
  expression := .choice [.word "outer", .word "self", .word "super"]
  declarative dialect input := by
    cases input <;>
      simp [Reads, ReadsChoice, matches_whole_iff, Terminal.accepts,
        beginsWithInheritancePrefix, and_assoc, exists_eq_left', exists_or, or_comm]
  parsed dialect tokens position depth := by
    have := terminals_succeed_iff (dialect := dialect) (tokens := tokens) (position := position)
      (depth := depth) (terminals := [.word "outer", .word "self", .word "super"]) (by decide)
      (by cases dialect <;> decide)
    simp only [List.map] at this
    rw [this]
    cases position.input tokens <;>
      simp [beginsWithInheritancePrefix, Terminal.accepts, or_comm]

/-- `~ specialToken`, what `beginsWithJoinedSpecialToken` asks. -/
def joinedSpecialTokenPredicate : PremisePredicate beginsWithJoinedSpecialToken where
  expression := .touching (.rule .specialToken)
  declarative dialect input := by
    simp only [reads_joinedSpecialToken]
    cases input <;> simp [beginsWithJoinedSpecialToken, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    constructor
    · intro begins
      refine succeeds_of_not_fails (by cases dialect <;> decide) fun failed => ?_
      cases inputIs : position.input tokens with
      | nil => rw [inputIs] at begins; cases begins
      | cons token after =>
        rw [inputIs] at begins
        have rejected := joinedSpecialToken_failure failed inputIs
        simp only [beginsWithJoinedSpecialToken] at begins
        rw [begins] at rejected
        cases rejected
    · rintro ⟨_, _, _, evaluated⟩
      obtain ⟨token, inputIs, special⟩ := joinedSpecialToken_success_token evaluated
      rw [inputIs]
      simpa [beginsWithJoinedSpecialToken] using special

/-- `(classCategory | [accessModifier] "class" name)`, what follows a
language id spelled `class` or an access modifier. -/
abbrev languageIdFollowsExpression : PegExpression :=
  .choice [.rule .classCategory,
    .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name]]

theorem languageIdFollows_reads {dialect : Dialect} {input : List GrammarToken} :
    languageIdFollows input = true ↔ ∃ rest, Reads dialect languageIdFollowsExpression input rest := by
  simp only [languageIdFollowsExpression, reads_choice_cons, reads_choice_nil, or_false,
    PegExpression.rule, reads_nonterminal, derives_classCategory_iff, reads_sequence_cons,
    reads_sequence_nil, reads_optional, PegExpression.token, reads_terminal (by decide : Terminal.accessModifier ≠ .closingAngle ∧ Terminal.accessModifier ≠ .expectedBar),
    reads_terminal (by decide : Terminal.kind .classWord ≠ .closingAngle ∧ Terminal.kind .classWord ≠ .expectedBar),
    reads_terminal (by decide : Terminal.name ≠ .closingAngle ∧ Terminal.name ≠ .expectedBar),
    Terminal.accepts, beq_iff_eq]
  rcases input with _ | ⟨first, _ | ⟨second, _ | ⟨third, more⟩⟩⟩ <;>
    simp [languageIdFollows, or_and_right, exists_or, and_assoc, exists_eq_left', or_comm,
      or_assoc]

/-- `("class" | accessModifier) &(classCategory | [accessModifier] "class"
name)`, what `languageIdBegins` asks. -/
abbrev languageIdBeginsExpression : PegExpression :=
  .sequence [.choice [.token .classWord, .terminal .accessModifier],
    .followedBy languageIdFollowsExpression]

/-- `("class" | accessModifier)` read as the grammar reads it: one
token, `class` or an access modifier. -/
theorem classOrAccessModifier_reads {dialect : Dialect} {input middle : List GrammarToken} :
    Reads dialect (.choice [.token .classWord, .terminal .accessModifier]) input middle ↔
      ∃ token, input = token :: middle ∧
        (token.kind = .classWord ∨ TokenCondition.isAccessModifier token = true) := by
  simp only [reads_choice_cons, reads_choice_nil, or_false, PegExpression.token,
    reads_terminal (by decide : Terminal.kind .classWord ≠ .closingAngle ∧
      Terminal.kind .classWord ≠ .expectedBar),
    reads_terminal (by decide : Terminal.accessModifier ≠ .closingAngle ∧
      Terminal.accessModifier ≠ .expectedBar),
    Terminal.accepts, beq_iff_eq, and_or_left, exists_or]

/-- `("class" | accessModifier)` succeeding reads one token, `class` or
an access modifier. -/
theorem classOrAccessModifier_evaluates {dialect : Dialect} {tokens : Array GrammarToken}
    {position rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect
      (.choice [.token .classWord, .terminal .accessModifier]) position depth
      (.success children rest newDepth)) :
    ∃ token, position.input tokens = token :: rest.input tokens ∧
      (token.kind = .classWord ∨ TokenCondition.isAccessModifier token = true) := by
  obtain ⟨alternative, member, read⟩ :=
    EvaluatesChoice.decided_member (Evaluates.choice_success evaluated rfl) nofun
  simp only [List.mem_cons, List.not_mem_nil, or_false] at member
  rcases member with rfl | rfl <;>
    obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) read <;>
    exact ⟨token, inputIs, by simp_all [Terminal.accepts]⟩

/-- `(classCategory | [accessModifier] "class" name)`, what
`languageIdFollows` asks. -/
def languageIdFollowsPredicate : PremisePredicate languageIdFollows where
  expression := languageIdFollowsExpression
  declarative _ _ := languageIdFollows_reads
  parsed _ _ _ _ :=
    ⟨fun follows => languageIdFollows_succeeds follows,
      fun ⟨_, _, _, evaluated⟩ => languageIdFollows_of_success evaluated⟩

/-- `("class" | accessModifier) &(classCategory | [accessModifier] "class"
name)`, what `languageIdBegins` asks. -/
def languageIdBeginsPredicate : PremisePredicate languageIdBegins where
  expression := languageIdBeginsExpression
  declarative dialect input := by
    simp only [languageIdBeginsExpression, reads_sequence_cons, reads_sequence_nil,
      reads_followedBy, classOrAccessModifier_reads, ← languageIdFollows_reads]
    cases input <;>
      simp [languageIdBegins, beginsWithClassOrAccessModifier, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    constructor
    · intro begins
      cases placed : position.input tokens with
      | nil => rw [placed] at begins; cases begins
      | cons first later =>
        rw [placed] at begins
        simp only [languageIdBegins, Bool.and_eq_true, List.tail] at begins
        obtain ⟨classOrModifier, follows⟩ := begins
        obtain ⟨_, firstRest, firstDepth, firstEvaluated⟩ :=
          (classOrAccessModifierPredicate.parsed dialect tokens position depth).mp
            (by rw [placed]; exact classOrModifier)
        obtain ⟨_, inputIs, _⟩ := classOrAccessModifier_evaluates firstEvaluated
        rw [placed] at inputIs
        injection inputIs with _ restIs
        obtain ⟨_, _, _, followsEvaluated⟩ := languageIdFollows_succeeds (dialect := dialect)
          (tokens := tokens) (position := firstRest) (depth := firstDepth)
          (by rw [← restIs]; exact follows)
        exact ⟨_, _, _, Evaluates.sequence
          (.cons firstEvaluated (.cons (Evaluates.followedBy followsEvaluated) .nil))⟩
    · rintro ⟨_, _, _, evaluated⟩
      obtain ⟨_, firstRest, _, firstEvaluated, more⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
      obtain ⟨_, _, _, aheadEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
      obtain ⟨⟨_, _, _, innerEvaluated⟩, _, _⟩ := Evaluates.followedBy_success aheadEvaluated rfl
      have follows := languageIdFollows_of_success innerEvaluated
      obtain ⟨token, inputIs, classOrModifier⟩ := classOrAccessModifier_evaluates firstEvaluated
      rw [inputIs]
      simp only [languageIdBegins, beginsWithClassOrAccessModifier, List.tail, follows,
        Bool.and_true, Bool.or_eq_true, beq_iff_eq]
      exact classOrModifier

/-- `[accessModifier] "class" name`, what `beginsWithClassHead` asks. -/
def classHeadPredicate : PremisePredicate beginsWithClassHead where
  expression := .sequence classHeadParts
  declarative dialect input := by
    simp only [classHeadParts, reads_sequence_cons, reads_sequence_nil, reads_optional,
      PegExpression.token, reads_terminal (by decide : Terminal.accessModifier ≠ .closingAngle ∧ Terminal.accessModifier ≠ .expectedBar),
      reads_terminal (by decide : Terminal.kind .classWord ≠ .closingAngle ∧ Terminal.kind .classWord ≠ .expectedBar),
      reads_terminal (by decide : Terminal.name ≠ .closingAngle ∧ Terminal.name ≠ .expectedBar),
      Terminal.accepts, beq_iff_eq]
    rcases input with _ | ⟨first, _ | ⟨second, _ | ⟨third, more⟩⟩⟩ <;>
      simp [beginsWithClassHead, or_and_right, exists_or, and_assoc, exists_eq_left']
  parsed dialect tokens position depth := by
    constructor
    · intro head
      obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens)
        (grammarTable_admits dialect) (.sequence classHeadParts) position depth
      obtain ⟨_, _, reads⟩ := classHead_reads (table := grammarTable dialect) (depth := depth) head
      cases evaluated with
      | sequence sequenced =>
        have ended := reads [] [] result (by simpa using sequenced)
        cases ended
        exact ⟨_, _, _, Evaluates.sequence sequenced⟩
    · rintro ⟨_, _, _, evaluated⟩
      exact classHead_success_begins evaluated

/-- A lazy slot or a method is committed exactly where no class head
begins the tokens it is derived from: `membersCommitted` is the
predicate `!([accessModifier] "class" name)` before each member of an
instance side that is no nested class (`r[syntax.instance-side]`). -/
-- spec: syntax.instance-side
theorem memberCommitted_iff {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (which : nonterminal = .lazySlot ∨ nonterminal = .method)
    (derives : Derives dialect nonterminal input rest tree) :
    memberCommitted tree = !beginsWithClassHead input := by
  cases committed : memberCommitted tree with
  | true => rw [committed_member_not_head which derives committed]; rfl
  | false =>
    have frontierHead : beginsWithClassHead tree.frontier = true := by
      rcases which with rfl | rfl <;> cases derives <;> simpa [memberCommitted] using committed
    rw [beginsWithClassHead_of_consumed (Derives.consumes derives) frontierHead]
    rfl

/-! ## `messageBegins` -/

section MessageBegins

variable {dialect : Dialect}

/-- A sequence whose first part reads one token, read from a token on. -/
theorem exists_reads_after_one {part : PegExpression} {parts : List PegExpression}
    {first : GrammarToken} {later : List GrammarToken} {condition : GrammarToken → Prop}
    (one : ∀ middle, Reads dialect part (first :: later) middle ↔
      ∃ token, first :: later = token :: middle ∧ condition token) :
    (∃ rest, Reads dialect (.sequence (part :: parts)) (first :: later) rest) ↔
      condition first ∧ ∃ rest, Reads dialect (.sequence parts) later rest := by
  simp only [reads_sequence_cons, one]
  constructor
  · rintro ⟨rest, middle, ⟨token, inputIs, holds⟩, reads⟩
    injection inputIs with tokenIs middleIs
    subst tokenIs middleIs
    exact ⟨holds, rest, reads⟩
  · rintro ⟨holds, rest, reads⟩
    exact ⟨rest, later, ⟨first, rfl, holds⟩, reads⟩

/-- A sequence of one part reads what the part reads. -/
theorem exists_reads_single {part : PegExpression} {input : List GrammarToken} :
    (∃ rest, Reads dialect (.sequence [part]) input rest) ↔ ∃ rest, Reads dialect part input rest := by
  simp only [reads_sequence_cons, reads_sequence_nil]
  constructor
  · rintro ⟨_, middle, reads, _⟩
    exact ⟨middle, reads⟩
  · rintro ⟨rest, reads⟩
    exact ⟨rest, rest, reads, rfl⟩

/-- `operandBegins` read as the grammar reads it: what
`beginsWithOperand` asks. -/
-- spec: syntax.super
theorem operandBegins_reads {input : List GrammarToken} :
    beginsWithOperand input = true ↔ ∃ rest, Reads dialect operandBegins input rest := by
  simp only [operandBegins, reads_choice_cons, reads_choice_nil, or_false, reads_sequence_cons,
    reads_sequence_nil, reads_touching, PegExpression.token, PegExpression.selector,
    reads_terminal, Terminal.accepts, beq_iff_eq, ne_eq, reduceCtorEq, not_false_eq_true,
    and_self]
  rcases input with _ | ⟨first, _ | ⟨second, more⟩⟩ <;>
    simp [beginsWithOperand, beginsJoined, exists_or, and_assoc, exists_eq_left', or_comm,
      or_assoc, or_left_comm]

/-- `(binarySelector | "=" | "<" | ">" | "|")` read as the grammar reads
it: one token of those kinds. -/
theorem singleOperator_reads {input middle : List GrammarToken} :
    Reads dialect singleOperator input middle ↔
      ∃ token, input = token :: middle ∧
        (token.kind = .binarySelector ∨ token.kind = .equals ∨ token.kind = .lessThan ∨
          token.kind = .greaterThan ∨ token.kind = .bar) := by
  simp only [singleOperator, reads_choice_cons, reads_choice_nil, or_false, PegExpression.token,
    reads_terminal, Terminal.accepts, beq_iff_eq, ne_eq, reduceCtorEq, not_false_eq_true,
    and_self, and_or_left, exists_or]

/-- `(~ specialToken)* !(~ specialToken) operandBegins` read as the
grammar reads it: an operand begins after every special token joined at
the start. -/
theorem joinedRun_reads {input : List GrammarToken} :
    (∃ rest, Reads dialect (.sequence [.star (.touching (.rule .specialToken)),
      .notFollowedBy (.touching (.rule .specialToken)), operandBegins]) input rest) ↔
      beginsWithOperand (afterJoinedSpecialTokens input) = true := by
  simp only [reads_sequence_cons, reads_sequence_nil, reads_star, reads_notFollowedBy]
  rw [operandBegins_reads (dialect := dialect)]
  constructor
  · rintro ⟨rest, middle, repeated, _, ⟨rfl, stopped⟩, _, operand, rfl⟩
    rw [← joinedSpecialTokens_reads_all.mp ⟨repeated, stopped⟩]
    exact ⟨_, operand⟩
  · rintro ⟨rest, operand⟩
    obtain ⟨repeated, stopped⟩ := (joinedSpecialTokens_reads_all (dialect := dialect)
      (input := input)).mpr rfl
    exact ⟨rest, _, repeated, _, ⟨rfl, stopped⟩, rest, operand, rfl⟩

/-- `messageBegins` after its optional `<-:` read as the grammar reads
it: what `beginsWithMessageAfterOperator` asks. -/
theorem messageAfterOperator_reads {input : List GrammarToken} :
    beginsWithMessageAfterOperator input = true ↔
      ∃ rest, Reads dialect messageAfterOperator input rest := by
  cases input with
  | nil =>
    simp [beginsWithMessageAfterOperator, messageAfterOperator, reads_choice_cons,
      reads_choice_nil, reads_sequence_cons, reads_terminal]
  | cons first later =>
    simp only [messageAfterOperator, reads_choice_cons, reads_choice_nil, or_false, exists_or]
    rw [exists_reads_after_one (condition := fun token => token.kind = .binarySelector ∨
        token.kind = .equals ∨ token.kind = .lessThan ∨ token.kind = .greaterThan ∨
        token.kind = .bar) fun _ => singleOperator_reads,
      exists_reads_after_one (condition := fun token => token.kind = .doubleBar)
        fun _ => by simp only [PegExpression.token, reads_terminal (terminal := .kind .doubleBar) (by decide), Terminal.accepts,
          beq_iff_eq],
      exists_reads_single, ← operandBegins_reads, joinedRun_reads]
    simp [beginsWithMessageAfterOperator, reads_terminal, Terminal.accepts, or_assoc, and_assoc,
      exists_eq_left']

/-- `messageBegins` read as the grammar reads it: what
`beginsWithMessage` asks. -/
-- spec: syntax.super
theorem messageBegins_reads {input : List GrammarToken} :
    beginsWithMessage input = true ↔ ∃ rest, Reads dialect messageBegins input rest := by
  have unfolded : messageBegins =
      .sequence [.optional (.token .eventualSendOperator), messageAfterOperator] := rfl
  have after := fun tokens => messageAfterOperator_reads (dialect := dialect) (input := tokens)
  rw [unfolded]
  simp only [reads_sequence_cons, reads_sequence_nil, reads_optional]
  constructor
  · intro begins
    cases input with
    | nil => cases begins
    | cons first later =>
      by_cases operator : first.kind = .eventualSendOperator
      · simp only [beginsWithMessage, operator, beq_self_eq_true, ↓reduceIte] at begins
        obtain ⟨rest, reads⟩ := (after later).mp begins
        exact ⟨rest, later, .inr ((reads_terminal (by decide)).mpr
          ⟨first, rfl, by simp [Terminal.accepts, operator]⟩), rest, reads, rfl⟩
      · have notOperator : (first.kind == .eventualSendOperator) = false := by simpa using operator
        simp only [beginsWithMessage, notOperator, Bool.false_eq_true, ↓reduceIte] at begins
        obtain ⟨rest, reads⟩ := (after _).mp begins
        exact ⟨rest, _, .inl rfl, rest, reads, rfl⟩
  · rintro ⟨rest, middle, operatorPart, _, reads, rfl⟩
    have afterHolds := (after middle).mpr ⟨_, reads⟩
    rcases operatorPart with rfl | read
    · cases middle with
      | nil => simp [beginsWithMessageAfterOperator] at afterHolds
      | cons first later =>
        by_cases operator : first.kind = .eventualSendOperator
        · exfalso
          simp [beginsWithMessageAfterOperator, operator, TokenCondition.isName] at afterHolds
        · simpa [beginsWithMessage, operator] using afterHolds
    · obtain ⟨token, rfl, accepted⟩ := (reads_terminal (by decide)).mp read
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      simpa [beginsWithMessage, accepted] using afterHolds

end MessageBegins

/-- `messageBegins`, what `beginsWithMessage` asks (`r[syntax.super]`). -/
def messageBeginsPredicate : PremisePredicate beginsWithMessage where
  expression := messageBegins
  declarative _ _ := messageBegins_reads
  parsed _ _ _ _ :=
    ⟨fun begins => messageBegins_succeeds begins,
      fun ⟨_, _, _, evaluated⟩ => messageBegins_success evaluated⟩

/-! ## Premises written through another function's predicate

Two premises ask something other than a Boolean function of the tokens
they read, and the book writes each through another function's proved
predicate. Each is paired with that predicate here, the pairing
carrying the theorem that justifies it, so that the generator reads
the pairing off these values and a wrong one fails to elaborate. -/

/-- A premise on a module's first token that answers the dialect the
token selects, written as `&e` in the dialect `selected` and `!e` in
the other, `e` the predicate of `function`, which holds of the tokens
from the first exactly where the premise answers `selected`. -/
structure DialectPremise (premise : GrammarToken → Dialect) where
  selected : Dialect
  function : List GrammarToken → Bool
  predicate : PremisePredicate function
  agrees : ∀ {identifier : GrammarToken} {later : List GrammarToken} {dialect : Dialect},
    premise identifier = dialect ↔ function (identifier :: later) = (dialect == selected)

/-- `selectedDialect` written as `"NewspeakNext"`: `&` in NewspeakNext,
`!` in Newspeak3 (`selectedDialect_iff`). -/
def selectedDialectPremise : DialectPremise selectedDialect where
  selected := .newspeakNext
  function := beginsWithNewspeakNext
  predicate := newspeakNextPredicate
  agrees := selectedDialect_iff

/-- A premise on an instance side's members that asks each member to
answer `member`, written as `!e` before each lazy slot and method, `e`
the predicate of `function`, which holds of the tokens a lazy slot or a
method is derived from exactly where `member` does not, and before no
nested class, which `member` always answers. -/
structure MemberPremise (premise : DerivationForest → Bool) where
  member : DerivationTree → Bool
  each : ∀ children, premise children = children.toList.all member
  function : List GrammarToken → Bool
  predicate : PremisePredicate function
  agrees : ∀ {dialect : Dialect} {nonterminal : Nonterminal} {input rest : List GrammarToken}
    {tree : DerivationTree}, (nonterminal = .lazySlot ∨ nonterminal = .method) →
    Derives dialect nonterminal input rest tree → member tree = !function input
  nested : ∀ {dialect : Dialect} {input rest : List GrammarToken} {tree : DerivationTree},
    Derives dialect .nestedClass input rest tree → member tree = true

/-- `membersCommitted` written as `!([accessModifier] "class" name)`
before each lazy slot and method (`memberCommitted_iff`). -/
def membersCommittedPremise : MemberPremise membersCommitted where
  member := memberCommitted
  each _ := rfl
  function := beginsWithClassHead
  predicate := classHeadPredicate
  agrees := memberCommitted_iff
  nested derives := by cases derives <;> rfl

end FormalModel.Grammar
