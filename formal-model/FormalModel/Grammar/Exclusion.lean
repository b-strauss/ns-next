import FormalModel.Grammar.Points
import FormalModel.Grammar.Stability
import FormalModel.Grammar.ClassSide

/-!
# The negative premises, and the reference parser's two directions

`docs/design/formal-model.md`, "The negative premises answered": a
success of the PEG is placed (`Placed`) wherever the question
`FirstAlternativeExcluded` holds at every evaluation the run reaches,
and the PEG is complete at the class declaration's and the slot
section's second alternatives wherever their first alternatives are
sound (`FirstAlternativesSoundBelow`). The two rest on each other at
lighter inputs: one induction on the input's weight proves both
(`firstAlternativesSound`).

**Soundness of the first alternatives.** A success of the first
alternative is a node through it (`EvaluatesAlternatives.reach`), which
derives (`evaluatesNode_derives`), nests within the limit
(`calls_shallow`) and is placed (`calls_placed`) wherever the question
holds at what its run reaches. Its run reaches nothing but its own
evaluation and evaluations after its first token
(`firstAlternative_visits_lighter`), where the question holds by the
induction; at its own evaluation the first alternative succeeded, so
the question asks nothing.

**The question.** Where the PEG took the second alternative, a reading
through the first nesting within the limit would be read by the first
alternative (`calls_complete_upTo`), given a follow that allows what
comes after it: the seed (`seedShapes`) allows every input after a slot
section and every input after a class declaration but one that begins
with `:`. That last case, a class declaration whose first alternative's
reading is followed by `:`, where its last class body reads a class
side and may throw, is the class-side lemma's (`classSide_excluded`,
`ClassSide.lean`): where the second alternative succeeded, no such
reading exists at all.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

section Visits

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- What a run reaches lies no further back than where it began. -/
theorem Visits.position_le {expression : PegExpression} {input : Position} {depth : Nat}
    {target : Nonterminal} {position : Position} {reached : Nat}
    (visits : Visits table tokens dialect expression input depth target position reached) :
    weightAt tokens position ≤ weightAt tokens input := by
  induction visits with
  | node => exact Nat.le_refl _
  | inside _ _ _ _ inductionHypothesis => exact inductionHypothesis
  | sequenceHead _ _ inductionHypothesis => exact inductionHypothesis
  | sequenceTail first _ inductionHypothesis =>
    exact Nat.le_trans inductionHypothesis (Evaluates.lighter first)
  | choiceFirst _ _ inductionHypothesis => exact inductionHypothesis
  | choiceNext _ _ inductionHypothesis => exact inductionHypothesis
  | labeledFirst _ _ inductionHypothesis => exact inductionHypothesis
  | labeledNext _ _ _ inductionHypothesis => exact inductionHypothesis
  | starHead _ _ _ inductionHypothesis => exact inductionHypothesis
  | starTail _ consumed _ inductionHypothesis =>
    exact Nat.le_trans inductionHypothesis (Nat.le_of_lt consumed)
  | plusHead _ _ inductionHypothesis => exact inductionHypothesis
  | plusTail _ consumed _ inductionHypothesis =>
    exact Nat.le_trans inductionHypothesis (Nat.le_of_lt consumed)
  | optional _ _ inductionHypothesis => exact inductionHypothesis
  | followedBy _ _ inductionHypothesis => exact inductionHypothesis
  | throwing _ _ inductionHypothesis => exact inductionHypothesis
  | touching _ _ _ inductionHypothesis => exact inductionHypothesis
  | level _ _ _ inductionHypothesis => exact inductionHypothesis
  | opensLevel _ _ inductionHypothesis => exact inductionHypothesis

/-- A sequence that begins with a terminal reaches nothing before the
terminal's token. -/
theorem Visits.lighter_after_terminal {terminal : Terminal} {later : List PegExpression}
    {input : Position} {depth : Nat} {target : Nonterminal} {position : Position} {reached : Nat}
    (visits : Visits table tokens dialect (.sequence (.terminal terminal :: later)) input depth
      target position reached) :
    weightAt tokens position < weightAt tokens input := by
  cases visits with
  | sequenceHead _ inner => cases inner
  | sequenceTail first rest =>
    cases first with
    | terminal read => exact Nat.lt_of_le_of_lt rest.position_le (readAt_lighter read)

/-- A sequence that begins with an optional terminal and a terminal
reaches nothing before the second terminal's token. -/
theorem Visits.lighter_after_optional_terminal {optionalTerminal terminal : Terminal}
    {later : List PegExpression} {input : Position} {depth : Nat} {target : Nonterminal}
    {position : Position} {reached : Nat}
    (visits : Visits table tokens dialect
      (.sequence (.optional (.terminal optionalTerminal) :: .terminal terminal :: later)) input
      depth target position reached) :
    weightAt tokens position < weightAt tokens input := by
  cases visits with
  | sequenceHead _ inner =>
    cases inner with
    | optional _ inside => cases inside
  | sequenceTail first rest =>
    exact Nat.lt_of_lt_of_le rest.lighter_after_terminal (Evaluates.lighter first)

end Visits

section FirstAlternatives

variable {dialect : Dialect} {tokens : Array GrammarToken}

/-- What the run of a first alternative with a negative premise reaches
lies after its first token: the class declaration's `class`, the slot
section's bar. -/
theorem firstAlternative_visits_lighter {nonterminal : Nonterminal} {first : PegExpression}
    (negative : hasNegativePremise nonterminal 1 = true)
    (found : (grammarTable dialect nonterminal).alternativesOf.1[0]? = some first)
    {input : Position} {depth : Nat} {target : Nonterminal} {position : Position} {reached : Nat}
    (visits : Visits (grammarTable dialect) tokens dialect first input depth target
        position reached) :
    weightAt tokens position < weightAt tokens input := by
  cases nonterminal <;> simp only [hasNegativePremise, reduceCtorEq] at negative
  · cases dialect <;>
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
        Option.some.injEq] at found <;>
      subst found <;>
      exact visits.lighter_after_optional_terminal
  · cases dialect <;>
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
        Option.some.injEq] at found <;>
      subst found <;>
      exact visits.lighter_after_terminal

/-- The first alternatives are sound on inputs no heavier than `bound`
wherever the question holds at every lighter evaluation: a success of
the first alternative is a node through it, which derives, nests within
the limit and is placed, since its run reaches only lighter
evaluations and its own, where the first alternative succeeded. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem firstAlternativesSound_step {bound : Nat}
    (excluded : ∀ nonterminal position depth, inputWeight (position.input tokens) < bound →
      FirstAlternativeExcluded dialect tokens (validReadings tokens) nonterminal position depth) :
    FirstAlternativesSoundBelow dialect tokens (bound + 1) := by
  intro nonterminal first position depth children rest newDepth negative found heavy light within
    evaluated
  have node : EvaluatesNode (grammarTable dialect) tokens dialect nonterminal position depth
      (.success (.node nonterminal 0 (.ofReversed children .nil)) rest) :=
    EvaluatesAlternatives.reach found evaluated
      (fun _ _ below _ => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
  have asked : AtVisited (grammarTable dialect) tokens dialect
      (FirstAlternativeExcluded dialect tokens (validReadings tokens)) (.nonterminal nonterminal)
      position depth := by
    intro target reachedPosition reached visits
    cases visits with
    | node =>
      intro _ taken
      obtain ⟨otherFirst, _, result, _, _, _, otherFound, firstEvaluated, failed, _⟩ := taken
      rw [found, Option.some.injEq] at otherFound
      subst otherFound
      rw [Evaluates.deterministic firstEvaluated evaluated] at failed
      simp [Result.failed] at failed
    | inside taken alternativeFound _ inner =>
      have same := EvaluatesAlternatives.deterministic node taken
      simp only [NodeResult.success.injEq, DerivationTree.node.injEq] at same
      obtain ⟨⟨-, rfl, -⟩, -⟩ := same
      rw [found, Option.some.injEq] at alternativeFound
      subst alternativeFound
      have lighter := firstAlternative_visits_lighter negative found inner
      unfold weightAt at lighter
      exact excluded target reachedPosition reached (by omega)
  have derived := evaluatesNode_derives node
  have shallow := ((calls_shallow dialect tokens (_ + 1)).node _ _ _ _ _ within
    (Nat.lt_succ_self _) node fun _ _ _ _ => trivial).1
  have placed := ((calls_placed dialect tokens (validReadings tokens) (_ + 1)).node _ _ _ _ _
    within (Nat.lt_succ_self _) node asked).1
  exact ⟨⟨derived, placed_levels_agree negative derived (by omega) heavy placed⟩, shallow⟩

/-- The question holds at an evaluation no heavier than `bound`, given
the first alternatives' soundness up to it: a reading through the first
alternative within the limit, followed by an input its seed allows,
would be read by the PEG's first alternative (`calls_complete_upTo`),
which did not succeed there; and a class declaration's reading followed
by `:`, the one input no seed allows, does not exist where the second
alternative succeeded (`classSide_excluded`). -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem firstAlternativeExcluded_of {bound : Nat}
    (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
    (bounded : bound ≤ inputWeight tokens.toList) {nonterminal : Nonterminal}
    {position : Position} {depth : Nat} (light : inputWeight (position.input tokens) ≤ bound) :
    FirstAlternativeExcluded dialect tokens (validReadings tokens) nonterminal position depth := by
  intro negative taken after children reading
  by_cases seeded : (seedShapes nonterminal).has (headShape after) = true
  · apply Nat.lt_of_not_le
    intro within
    obtain ⟨derived, placedBelow⟩ := reading
    have placed : Placed (validReadings tokens) dialect depth (position.input tokens)
        (.node nonterminal 0 children) :=
      placed_levels_agree negative derived (by omega) (by omega) placedBelow
    have startEnds := relationFollow_start_ends (dialect := dialect) (start := .compilationUnit) rfl
    obtain ⟨restPosition, node, _⟩ := calls_complete_upTo (nodeSites_of_start startEnds)
      (points_upTo startEnds sound bounded) (inputWeight (position.input tokens)) light
      (DerivationTree.walkWeight (.node nonterminal 0 children) + 1) nonterminal _ after _
      position depth (.inr ⟨Nat.le_refl _, Nat.lt_succ_self _⟩) derived (.seed seeded) within
      placed rfl
    obtain ⟨alternative, expression, _, _, _, found, evaluated, isTree, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    simp only [DerivationTree.node.injEq] at isTree
    obtain ⟨-, rfl, -⟩ := isTree
    obtain ⟨first, _, result, _, _, _, firstFound, firstEvaluated, failed, _⟩ := taken
    rw [found, Option.some.injEq] at firstFound
    subst firstFound
    rw [Evaluates.deterministic firstEvaluated evaluated] at failed
    simp [Result.failed] at failed
  · obtain ⟨derived, _⟩ := reading
    have unseeded : (seedShapes nonterminal).has (headShape after) = false := by
      simpa using seeded
    by_cases isClass : nonterminal = .classDeclaration
    · subst isClass
      exact (classSide_excluded taken derived ((by decide : ∀ shape, shape < 61 →
        (seedShapes .classDeclaration).has shape = false → shape = 39) _ (headShape_lt after)
        unseeded)).elim
    · have isSlot : nonterminal = .slotSection := by
        cases nonterminal <;> simp_all [hasNegativePremise]
      subst isSlot
      have everything := (by decide : ∀ shape, shape < 61 → (seedShapes .slotSection).has shape =
        true) _ (headShape_lt after)
      rw [unseeded] at everything
      cases everything

/-- The first alternatives are sound on every input no heavier than the
tokens: by induction on the bound, the question at every lighter
evaluation resting on soundness below it. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem firstAlternativesSound :
    ∀ bound, bound ≤ inputWeight tokens.toList + 1 →
      FirstAlternativesSoundBelow dialect tokens bound := by
  intro bound
  induction bound with
  | zero =>
    intro _ _ _ _ _ _ _ _ _ _ _ light
    exact absurd light (Nat.not_lt_zero _)
  | succ bound inductionHypothesis =>
    intro bounded
    exact firstAlternativesSound_step fun _ _ _ light =>
      firstAlternativeExcluded_of
        ((inductionHypothesis (by omega)).mono (by omega)) (by omega) (Nat.le_refl _)

end FirstAlternatives

/-! ## The reference parser's two directions -/

/-- What `parse` accepts is valid (`r[syntax.peg]`): the question holds
at every evaluation the accepted run reaches
(`firstAlternativeExcluded_of`), each no heavier than the tokens. -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parse_sound {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} (startSymbol : isStartSymbol start = true)
    (accepted : (parse dialect start tokens).Accepted tree) :
    Valid dialect start tokens tree := by
  obtain ⟨_, _, isAccepted⟩ := accepted
  obtain ⟨_, _, valid⟩ := parse_valid_of startSymbol
    (fun nonterminal position reached visits => by
      have light := visits.position_le
      have atStart : weightAt tokens.toArray ⟨[], 0⟩ = inputWeight tokens := by
        simp [weightAt, Position.input]
      rw [atStart] at light
      exact firstAlternativeExcluded_of (firstAlternativesSound _ (Nat.le_refl _))
        (Nat.le_refl _) light)
    isAccepted
  exact valid

/-- The start symbol's run reads every derivation of the tokens up to
their end-of-input token that stands at depth 0 and nests within the
limit, whatever condition its tree breaks: every PEG point is proved
and the first alternatives are sound (`firstAlternativesSound`). -/
-- spec: syntax.peg
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parseNonterminal_complete {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree} {last : GrammarToken}
    (startSymbol : isStartSymbol start = true) (isEnd : last.kind = .endOfInput)
    (derived : Derives dialect start tokens [last] tree)
    (placedTree : Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree)
    (shallow : nestingDepth tree ≤ nestingLimit) :
    parseNonterminal dialect start tokens = .success tree [last] :=
  parseNonterminal_complete_of_points startSymbol
    (points_upTo (relationFollow_start_ends startSymbol)
      (firstAlternativesSound _ (Nat.le_refl _)) (Nat.le_refl _))
    isEnd derived placedTree shallow

/-- Strong completeness of the reference parser (`r[syntax.peg]`):
where the tokens have a valid tree, `parse` accepts them with it. A
valid tree is a start symbol's, so no hypothesis names the start
symbol. -/
-- spec: syntax.peg
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parse_complete {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} (valid : Valid dialect start tokens tree) :
    (parse dialect start tokens).Accepted tree := by
  obtain ⟨startSymbol, last, isEnd, derived, placedTree, wellFormed⟩ := valid
  obtain ⟨noCondition, shallow⟩ := wellFormed.firstCondition_none
  refine ⟨last, isEnd, ?_⟩
  unfold parse
  rw [parseNonterminal_complete startSymbol isEnd derived placedTree shallow]
  simp [isEnd, noCondition]

end FormalModel.Grammar
