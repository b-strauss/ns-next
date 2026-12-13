import FormalModel.Grammar.Points
import FormalModel.Grammar.Stability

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
with `:`. Only that last case is left as a premise
(`UnseededReadingsExcluded`): a class declaration whose first
alternative's reading is followed by `:`, where its last class body
reads a class side and may throw.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

section Visits

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- What a run reaches lies no further back than where it began. -/
theorem Visits.position_le {expression : PegExpression} {input : Position} {depth : Nat}
    {target : Nonterminal} {position : Position} {reached : Nat}
    (visits : Visits table tokens expression input depth target position reached) :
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
    (visits : Visits table tokens (.sequence (.terminal terminal :: later)) input depth target
      position reached) :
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
    (visits : Visits table tokens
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
    (visits : Visits (grammarTable dialect) tokens first input depth target position reached) :
    weightAt tokens position < weightAt tokens input := by
  cases nonterminal <;> simp only [hasNegativePremise, reduceCtorEq] at negative
  · simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at found
    subst found
    exact visits.lighter_after_optional_terminal
  · simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at found
    subst found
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
  have node : EvaluatesNode (grammarTable dialect) tokens nonterminal position depth
      (.success (.node nonterminal 0 (.ofReversed children .nil)) rest) :=
    EvaluatesAlternatives.reach found evaluated
      (fun _ _ below _ => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
  have asked : AtVisited (grammarTable dialect) tokens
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

/-- What the seeds leave as a premise: where the PEG took the second
alternative, on an input no heavier than the tokens, every reading
through the first that `Valid` consults and that is followed by an
input no seed allows (`seedShapes`) nests beyond the limit. The seeds
allow every input after a slot section and every input after a class
declaration but one that begins with `:`, so this asks only of a class
declaration whose reading is followed by `:`, where the last class body
reads a class side and may throw. Only on inputs no heavier than the
tokens do the levels `validReadings` consults agree
(`placed_levels_agree`). -/
def UnseededReadingsExcluded (dialect : Dialect) (tokens : Array GrammarToken) : Prop :=
  ∀ nonterminal position depth after children,
    hasNegativePremise nonterminal 1 = true →
    inputWeight (position.input tokens) ≤ inputWeight tokens.toList →
    SecondTaken dialect tokens nonterminal position depth →
    (seedShapes nonterminal).has (headShape after) = false →
    validReadings tokens dialect nonterminal (position.input tokens) after
      (.node nonterminal 0 children) depth →
    nestingLimit < depth + nestingDepth (.node nonterminal 0 children)

/-- The question holds at an evaluation no heavier than `bound`, given
the first alternatives' soundness up to it: a reading through the first
alternative within the limit, followed by an input its seed allows,
would be read by the PEG's first alternative (`calls_complete_upTo`),
which did not succeed there. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem firstAlternativeExcluded_of (unseeded : UnseededReadingsExcluded dialect tokens)
    {bound : Nat} (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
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
    have startEnds := relationFollow_start_ends (start := .compilationUnit) (.inl rfl)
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
  · exact unseeded nonterminal position depth after children negative (by omega) taken
      (by simpa using seeded) reading

/-- The first alternatives are sound on every input no heavier than the
tokens: by induction on the bound, the question at every lighter
evaluation resting on soundness below it. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem firstAlternativesSound (unseeded : UnseededReadingsExcluded dialect tokens) :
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
      firstAlternativeExcluded_of unseeded
        ((inductionHypothesis (by omega)).mono (by omega)) (by omega) (Nat.le_refl _)

end FirstAlternatives

/-! ## The reference parser's two directions -/

/-- What `parse` accepts is valid (`r[syntax.peg]`), wherever the class
declarations' readings the seeds leave are excluded
(`UnseededReadingsExcluded`): the question holds at every evaluation the
accepted run reaches (`firstAlternativeExcluded_of`), each no heavier
than the tokens. -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parse_sound {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (startSymbol : isStartSymbol start = true)
    (unseeded : UnseededReadingsExcluded dialect tokens.toArray)
    (accepted : parse dialect start tokens = .success tree rest) :
    ∃ last, rest = [last] ∧ Valid dialect start tokens tree := by
  refine parse_valid_of startSymbol (fun nonterminal position reached visits => ?_) accepted
  have light := visits.position_le
  have atStart : weightAt tokens.toArray ⟨[], 0⟩ = inputWeight tokens := by
    simp [weightAt, Position.input]
  rw [atStart] at light
  exact firstAlternativeExcluded_of unseeded
    (firstAlternativesSound unseeded _ (Nat.le_refl _)) (Nat.le_refl _) light

/-- Strong completeness of the reference parser (`r[syntax.peg]`),
wherever the class declarations' readings the seeds leave are excluded
(`UnseededReadingsExcluded`): where the tokens have a valid tree,
`parse` accepts them with it, every PEG point proved and the first
alternatives sound (`firstAlternativesSound`). -/
-- spec: syntax.peg
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parse_complete {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} (isStart : start = .compilationUnit ∨ start = .codeBody)
    (unseeded : UnseededReadingsExcluded dialect tokens.toArray)
    (valid : Valid dialect start tokens tree) :
    ∃ last, parse dialect start tokens = .success tree [last] :=
  parse_complete_of_points isStart
    (points_upTo (relationFollow_start_ends isStart)
      (firstAlternativesSound unseeded _ (Nat.le_refl _)) (Nat.le_refl _)) valid

end FormalModel.Grammar
