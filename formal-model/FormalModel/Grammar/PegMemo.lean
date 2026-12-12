import FormalModel.Grammar.Peg
import Std.Data.HashMap.Lemmas

/-!
# The interpreter, memoized

`evaluate` reads a nested part again for every alternative that begins
with it: `blockArgTypes` reads a type factor as a keyword term's and
again as a type term's, a slot section's two readings each read the
code that follows `||`, and a class declaration's labeled alternatives
each read its body. Nested 128 deep, that is 2 to the 128th readings.

The compiled interpreter is a packrat parser: `evaluateMemo` is
`evaluate` with a table of the outcomes of the nonterminals whose
productions enter a nesting level (`memoized`), by the position, weight
and depth each was entered at, consulted before entering it again.
Every nested part is read inside such a nonterminal, so each is read
once for each way into it the grammar has, a number the grammar bounds.
The rank bound is no part of the key: it decides only whether the
nonterminal is entered, and a nonterminal's own reading never reads it. `stepMemo_agrees` proves it
answers what `step` answers, and `step_eq_stepCached` makes it the
compiled code of `step` (`@[csimp]`), so that `parse` runs it while
`step` remains what it means (`docs/design/formal-model.md`, "The
reference parser").
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

deriving instance Hashable for Nonterminal

/-- Where a nonterminal was entered: the table's key. -/
structure MemoKey where
  nonterminal : Nonterminal
  position : Position
  remaining : Nat
  depth : Nat
  deriving DecidableEq, Hashable

/-- The outcomes of the nonterminals entered so far, by where they were
entered. -/
abbrev Memo := Std.HashMap MemoKey NodeOutcome

/-- The nonterminals whose outcomes the table keeps: those whose
productions enter a nesting level (`level`, `opensLevel`), which every
nested part is read inside, so that a nested part read again is found
in the table at every depth. Keeping the others too would answer the
same at twice the time and memory on a flat text;
`memoized_enters_level` holds the list to the book's table. -/
def memoized : Nonterminal → Bool
  | .nestedClass | .typeFactor | .typeArguments | .inferenceExpr | .expression | .primary
  | .outerSend | .pattern => true
  | _ => false

section Memoized

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken)

-- The hypotheses the branches name are read by the termination proofs
-- alone, which the linter does not see.
set_option linter.unusedVariables false in
mutual

/-- `evaluate`, consulting and filling `memo` wherever a nonterminal is
entered. -/
def evaluateMemo (expression : PegExpression) (input : Position)
    (remaining bound depth : Nat) (memo : Memo) : Outcome × Memo :=
  match expression with
  | .terminal terminal =>
    match readTerminal tokens terminal input remaining with
    | some (token, rest, left) => (.success [.leaf token] rest left.1 depth, memo)
    | none => (.failure, memo)
  | .nonterminal nonterminal =>
    if ranked : rank nonterminal < bound then
      let (alternatives, labeled) := (table nonterminal).alternativesOf
      if memoized nonterminal then
        let key : MemoKey := ⟨nonterminal, input, remaining, depth⟩
        match memo[key]? with
        | some node => (node.lift depth, memo)
        | none =>
          match stepMemo nonterminal alternatives labeled remaining [] 0 none input remaining
              depth memo with
          | (node, memo) => (node.lift depth, memo.insert key node)
      else
        match stepMemo nonterminal alternatives labeled remaining [] 0 none input remaining depth
            memo with
        | (node, memo) => (node.lift depth, memo)
    else (.failure, memo)
  | .sequence items => evaluateSequenceMemo items input remaining bound depth [] memo
  | .choice alternatives => evaluateChoiceMemo alternatives input remaining bound depth memo
  | .labeledChoice alternatives =>
    evaluateLabeledMemo alternatives input remaining bound depth none memo
  | .star inner => evaluateStarMemo inner input remaining bound depth [] memo
  | .plus inner =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.success children rest left newDepth, memo) =>
      if consumed : left < remaining then
        evaluateStarMemo inner rest left top newDepth children memo
      else (.success children rest left newDepth, memo)
    | (.failure, memo) => (.failure, memo)
    | (.thrown rule, memo) => (.thrown rule, memo)
  | .optional inner =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.failure, memo) => (.success [] input remaining depth, memo)
    | (other, memo) => (other, memo)
  | .notFollowedBy inner =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.success .., memo) => (.failure, memo)
    | (.failure, memo) => (.success [] input remaining depth, memo)
    | (.thrown rule, memo) => (.thrown rule, memo)
  | .followedBy inner =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.success .., memo) => (.success [] input remaining depth, memo)
    | (.failure, memo) => (.failure, memo)
    | (.thrown rule, memo) => (.thrown rule, memo)
  | .throwing inner rule =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.failure, memo) => (.thrown rule, memo)
    | (other, memo) => (other, memo)
  | .touching inner =>
    if beginsTouching tokens input then evaluateMemo inner input remaining bound depth memo
    else (.failure, memo)
  | .level inner =>
    if nestingLimit ≤ depth then (.thrown .nestingLimit, memo)
    else
      match evaluateMemo inner input remaining bound (depth + 1) memo with
      | (.success children rest left _, memo) => (.success children rest left depth, memo)
      | (other, memo) => (other, memo)
  | .opensLevel inner =>
    match evaluateMemo inner input remaining bound depth memo with
    | (.success children rest left newDepth, memo) =>
      if nestingLimit ≤ newDepth then (.thrown .nestingLimit, memo)
      else (.success children rest left (newDepth + 1), memo)
    | (other, memo) => (other, memo)
termination_by (remaining, bound, 0, 2 * sizeOf expression, 0)
decreasing_by all_goals lexicographic

/-- `evaluateSequence`, memoized. -/
def evaluateSequenceMemo (items : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) (memo : Memo) :
    Outcome × Memo :=
  match items with
  | [] => (.success accumulated input remaining depth, memo)
  | item :: later =>
    match evaluateMemo item input remaining bound depth memo with
    | (.success children rest left newDepth, memo) =>
      if consumed : left < remaining then
        evaluateSequenceMemo later rest left top newDepth (children ++ accumulated) memo
      else if same : left = remaining then
        evaluateSequenceMemo later rest left bound newDepth (children ++ accumulated) memo
      else (.failure, memo)
    | (.failure, memo) => (.failure, memo)
    | (.thrown rule, memo) => (.thrown rule, memo)
termination_by (remaining, bound, 0, 2 * sizeOf items + 1, 0)
decreasing_by all_goals (try subst same); all_goals lexicographic

/-- `evaluateChoice`, memoized. -/
def evaluateChoiceMemo (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (memo : Memo) : Outcome × Memo :=
  match alternatives with
  | [] => (.failure, memo)
  | alternative :: later =>
    match evaluateMemo alternative input remaining bound depth memo with
    | (.failure, memo) => evaluateChoiceMemo later input remaining bound depth memo
    | (other, memo) => (other, memo)
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

/-- `evaluateLabeled`, memoized. -/
def evaluateLabeledMemo (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (pending : Option RefusalRule) (memo : Memo) :
    Outcome × Memo :=
  match alternatives with
  | [] =>
    match pending with
    | some rule => (.thrown rule, memo)
    | none => (.failure, memo)
  | alternative :: later =>
    match evaluateMemo alternative input remaining bound depth memo with
    | (.failure, memo) => evaluateLabeledMemo later input remaining bound depth pending memo
    | (.thrown rule, memo) =>
      evaluateLabeledMemo later input remaining bound depth (pending.or (some rule)) memo
    | (success, memo) => (success, memo)
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

/-- `evaluateStar`, memoized. -/
def evaluateStarMemo (inner : PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) (memo : Memo) :
    Outcome × Memo :=
  match evaluateMemo inner input remaining bound depth memo with
  | (.success children rest left newDepth, memo) =>
    if consumed : left < remaining then
      evaluateStarMemo inner rest left top newDepth (children ++ accumulated) memo
    else (.success accumulated input remaining depth, memo)
  | (.failure, memo) => (.success accumulated input remaining depth, memo)
  | (.thrown rule, memo) => (.thrown rule, memo)
termination_by (remaining, bound, 0, 2 * sizeOf inner + 1, 0)
decreasing_by all_goals lexicographic

/-- `step`, memoized. -/
def stepMemo (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)
    (base : Nat) (frames : List Frame) (alternative : Nat) (pending : Option RefusalRule)
    (position : Position) (positionRemaining depth : Nat) (memo : Memo) : NodeOutcome × Memo :=
  if valid : alternative < alternatives.length then
    let expression := alternatives[alternative]
    match tailShape nonterminal expression with
    | none =>
      let outcome :=
        if deeper : positionRemaining < base then
          evaluateMemo expression position positionRemaining top depth memo
        else if atBase : positionRemaining = base then
          evaluateMemo expression position positionRemaining (rank nonterminal) depth memo
        else (.failure, memo)
      match outcome with
      | (.success children rest left _, memo) =>
        (.success
          (assemble nonterminal frames
            (.node nonterminal alternative (.ofReversed children .nil))) rest left, memo)
      | (.failure, memo) =>
        continueAfterFailureMemo nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth none memo
      | (.thrown rule, memo) =>
        continueAfterFailureMemo nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth (some rule) memo
    | some shape =>
      match descendMemo nonterminal base shape position positionRemaining depth [] [] memo with
      | (.reachedTail accumulated layers rest left tailDepth, memo) =>
        if consumed : left < positionRemaining then
          stepMemo nonterminal alternatives labeled base
            (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ ::
              frames) 0 none rest left tailDepth memo
        else
          continueAfterFailureMemo nonterminal alternatives labeled base frames alternative pending
            position positionRemaining depth none memo
      | (.completed accumulated rest left, memo) =>
        (.success
          (assemble nonterminal frames
            (.node nonterminal alternative (.ofReversed accumulated .nil))) rest left, memo)
      | (.failed, memo) =>
        continueAfterFailureMemo nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth none memo
      | (.thrownOut rule, memo) =>
        continueAfterFailureMemo nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth (some rule) memo
  else (.failure, memo)
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 1)
decreasing_by
  all_goals (try subst atBase)
  all_goals first
    | lexicographic
    | (simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.left; exact loopPotential_push _ valid rfl rfl consumed)

/-- `continueAfterFailure`, memoized. -/
def continueAfterFailureMemo (nonterminal : Nonterminal) (alternatives : List PegExpression)
    (labeled : Bool) (base : Nat) (frames : List Frame) (alternative : Nat)
    (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat) (result : Option RefusalRule) (memo : Memo) :
    NodeOutcome × Memo :=
  if valid : alternative < alternatives.length then
    match afterFailure labeled (alternative + 1 == alternatives.length) pending result with
    | .nextAlternative held =>
      if more : alternative + 1 < alternatives.length then
        stepMemo nonterminal alternatives labeled base frames (alternative + 1) held position
          positionRemaining depth memo
      else (.failure, memo)
    | .levelFails levelResult =>
      match unwound : unwind nonterminal alternatives.length labeled frames levelResult with
      | .done outcome => (outcome, memo)
      | .retry below retried held retryPosition retryRemaining retryDepth =>
        stepMemo nonterminal alternatives labeled base below retried held retryPosition
          retryRemaining retryDepth memo
  else (.failure, memo)
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 0)
decreasing_by
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact loopPotential_next valid
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact unwind_retry_lt unwound valid

/-- `descend`, memoized. -/
def descendMemo (nonterminal : Nonterminal) (base : Nat) (shape : TailShape)
    (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer) (memo : Memo) : Descent × Memo :=
  match shape with
  | .call => (.reachedTail accumulated layers position positionRemaining depth, memo)
  | .sequence before last =>
    let outcome :=
      if deeper : positionRemaining < base then
        evaluateSequenceMemo before position positionRemaining top depth [] memo
      else if atBase : positionRemaining = base then
        evaluateSequenceMemo before position positionRemaining (rank nonterminal) depth [] memo
      else (.failure, memo)
    match outcome with
    | (.success children rest left newDepth, memo) =>
      if bounded : left ≤ base then
        descendMemo nonterminal base last rest left newDepth (children ++ accumulated) layers memo
      else (.failed, memo)
    | (.failure, memo) => (.failed, memo)
    | (.thrown rule, memo) => (.thrownOut rule, memo)
  | .optional inner =>
    match descendMemo nonterminal base inner position positionRemaining depth accumulated
        (.optional accumulated position positionRemaining :: layers) memo with
    | (.failed, memo) => (.completed accumulated position positionRemaining, memo)
    | (other, memo) => (other, memo)
  | .throwing inner rule =>
    match descendMemo nonterminal base inner position positionRemaining depth accumulated
        (.throwing rule :: layers) memo with
    | (.failed, memo) => (.thrownOut rule, memo)
    | (other, memo) => (other, memo)
termination_by (base, rank nonterminal, 1, sizeOf shape, 0)
decreasing_by all_goals (try subst atBase); all_goals lexicographic

end

/-! ## The table answers what `step` answers -/

/-- What entering `key`'s nonterminal where `key` says answers: the
outcome a valid table holds for it. -/
def nodeAt (key : MemoKey) : NodeOutcome :=
  let (alternatives, labeled) := (table key.nonterminal).alternativesOf
  step table rank top tokens key.nonterminal alternatives labeled key.remaining [] 0 none
    key.position key.remaining key.depth

/-- A table every outcome of which is what its nonterminal answers
where it was entered. -/
def MemoValid (memo : Memo) : Prop :=
  ∀ key node, memo[key]? = some node → node = nodeAt table rank top tokens key

theorem memoValid_empty : MemoValid table rank top tokens ∅ := by
  intro key node found
  rw [Std.HashMap.getElem?_empty] at found
  cases found

theorem MemoValid.insert {memo : Memo} {key : MemoKey} {node : NodeOutcome}
    (valid : MemoValid table rank top tokens memo)
    (correct : node = nodeAt table rank top tokens key) :
    MemoValid table rank top tokens (memo.insert key node) := by
  intro other found look
  rw [Std.HashMap.getElem?_insert] at look
  split at look
  · rename_i same
    have equal : key = other := eq_of_beq same
    subst equal
    cases look
    exact correct
  · exact valid other found look

/-- Closes an agreement whose two sides are alike and whose table is
`valid`. -/
local macro "agree" valid:term : tactic =>
  `(tactic| first | exact ⟨rfl, $valid⟩ | exact $valid | exact ⟨trivial, $valid⟩)

set_option maxHeartbeats 1000000 in
mutual

theorem evaluateMemo_agrees (expression : PegExpression) (input : Position)
    (remaining bound depth : Nat) (memo : Memo) (valid : MemoValid table rank top tokens memo) :
    (evaluateMemo table rank top tokens expression input remaining bound depth memo).1 =
        evaluate table rank top tokens expression input remaining bound depth ∧
      MemoValid table rank top tokens
        (evaluateMemo table rank top tokens expression input remaining bound depth memo).2 := by
  cases expression with
  | terminal terminal =>
    rw [evaluateMemo, evaluate]
    generalize readTerminal tokens terminal input remaining = read
    cases read <;> agree valid
  | nonterminal nonterminal =>
    rw [evaluateMemo, evaluate]
    by_cases ranked : rank nonterminal < bound
    · simp only [ranked, ↓reduceDIte]
      rcases shape : (table nonterminal).alternativesOf with ⟨alternatives, labeled⟩
      dsimp only
      obtain ⟨same, valid'⟩ := stepMemo_agrees nonterminal alternatives labeled remaining [] 0
        none input remaining depth memo valid
      by_cases kept : memoized nonterminal = true
      · simp only [kept, ↓reduceIte]
        rcases look : memo[(⟨nonterminal, input, remaining, depth⟩ : MemoKey)]? with _ | node
        · generalize stepMemo table rank top tokens nonterminal alternatives labeled remaining []
            0 none input remaining depth memo = result at same valid' ⊢
          obtain ⟨node, memo'⟩ := result
          dsimp only at same valid' ⊢
          subst same
          refine ⟨rfl, valid'.insert table rank top tokens ?_⟩
          simp only [nodeAt, shape]
        · have correct := valid _ node look
          simp only [nodeAt, shape] at correct
          subst correct
          agree valid
      · simp only [kept, Bool.false_eq_true, ↓reduceIte]
        generalize stepMemo table rank top tokens nonterminal alternatives labeled remaining []
          0 none input remaining depth memo = result at same valid' ⊢
        obtain ⟨node, memo'⟩ := result
        dsimp only at same valid' ⊢
        subst same
        agree valid'
    · simp only [ranked, ↓reduceDIte]
      agree valid
  | sequence items =>
    rw [evaluateMemo, evaluate]
    exact evaluateSequenceMemo_agrees items input remaining bound depth [] memo valid
  | choice alternatives =>
    rw [evaluateMemo, evaluate]
    exact evaluateChoiceMemo_agrees alternatives input remaining bound depth memo valid
  | labeledChoice alternatives =>
    rw [evaluateMemo, evaluate]
    exact evaluateLabeledMemo_agrees alternatives input remaining bound depth none memo valid
  | star inner =>
    rw [evaluateMemo, evaluate]
    exact evaluateStarMemo_agrees inner input remaining bound depth [] memo valid
  | plus inner =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        exact evaluateStarMemo_agrees inner rest left top newDepth children memo' valid'
      · simp only [consumed, ↓reduceDIte]
        agree valid'
    | failure => agree valid'
    | thrown rule => agree valid'
  | optional inner =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome <;> agree valid'
  | notFollowedBy inner =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome <;> agree valid'
  | followedBy inner =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome <;> agree valid'
  | throwing inner rule =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome <;> agree valid'
  | touching inner =>
    rw [evaluateMemo, evaluate]
    by_cases touches : beginsTouching tokens input = true
    · simp only [touches, ↓reduceIte]
      exact evaluateMemo_agrees inner input remaining bound depth memo valid
    · simp only [touches, Bool.false_eq_true, ↓reduceIte]
      agree valid
  | level inner =>
    rw [evaluateMemo, evaluate]
    by_cases limit : nestingLimit ≤ depth
    · simp only [limit, ↓reduceIte]
      agree valid
    · simp only [limit, ↓reduceIte]
      obtain ⟨same, valid'⟩ :=
        evaluateMemo_agrees inner input remaining bound (depth + 1) memo valid
      generalize evaluateMemo table rank top tokens inner input remaining bound (depth + 1) memo =
        result at same valid' ⊢
      obtain ⟨outcome, memo'⟩ := result
      dsimp only at same valid' ⊢
      rw [← same]
      cases outcome <;> agree valid'
  | opensLevel inner =>
    rw [evaluateMemo, evaluate]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      split <;> agree valid'
    | failure => agree valid'
    | thrown rule => agree valid'
termination_by (remaining, bound, 0, 2 * sizeOf expression, 0)
decreasing_by all_goals lexicographic

theorem evaluateSequenceMemo_agrees (items : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) (memo : Memo)
    (valid : MemoValid table rank top tokens memo) :
    (evaluateSequenceMemo table rank top tokens items input remaining bound depth accumulated
        memo).1 =
        evaluateSequence table rank top tokens items input remaining bound depth accumulated ∧
      MemoValid table rank top tokens
        (evaluateSequenceMemo table rank top tokens items input remaining bound depth accumulated
          memo).2 := by
  cases items with
  | nil =>
    rw [evaluateSequenceMemo, evaluateSequence]
    agree valid
  | cons item later =>
    rw [evaluateSequenceMemo, evaluateSequence]
    obtain ⟨same, valid'⟩ := evaluateMemo_agrees item input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens item input remaining bound depth memo = result
      at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        exact evaluateSequenceMemo_agrees later rest left top newDepth (children ++ accumulated)
          memo' valid'
      · simp only [consumed, ↓reduceDIte]
        by_cases unchanged : left = remaining
        · simp only [unchanged, ↓reduceDIte]
          subst unchanged
          exact evaluateSequenceMemo_agrees later rest left bound newDepth
            (children ++ accumulated) memo' valid'
        · simp only [unchanged, ↓reduceDIte]
          agree valid'
    | failure => agree valid'
    | thrown rule => agree valid'
termination_by (remaining, bound, 0, 2 * sizeOf items + 1, 0)
decreasing_by all_goals (try subst unchanged); all_goals lexicographic

theorem evaluateChoiceMemo_agrees (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (memo : Memo) (valid : MemoValid table rank top tokens memo) :
    (evaluateChoiceMemo table rank top tokens alternatives input remaining bound depth memo).1 =
        evaluateChoice table rank top tokens alternatives input remaining bound depth ∧
      MemoValid table rank top tokens
        (evaluateChoiceMemo table rank top tokens alternatives input remaining bound depth
          memo).2 := by
  cases alternatives with
  | nil =>
    rw [evaluateChoiceMemo, evaluateChoice]
    agree valid
  | cons alternative later =>
    rw [evaluateChoiceMemo, evaluateChoice]
    obtain ⟨same, valid'⟩ :=
      evaluateMemo_agrees alternative input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens alternative input remaining bound depth memo =
      result at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome with
    | failure => exact evaluateChoiceMemo_agrees later input remaining bound depth memo' valid'
    | success => agree valid'
    | thrown => agree valid'
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

theorem evaluateLabeledMemo_agrees (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (pending : Option RefusalRule) (memo : Memo)
    (valid : MemoValid table rank top tokens memo) :
    (evaluateLabeledMemo table rank top tokens alternatives input remaining bound depth pending
        memo).1 =
        evaluateLabeled table rank top tokens alternatives input remaining bound depth pending ∧
      MemoValid table rank top tokens
        (evaluateLabeledMemo table rank top tokens alternatives input remaining bound depth
          pending memo).2 := by
  cases alternatives with
  | nil =>
    rw [evaluateLabeledMemo.eq_def, evaluateLabeled.eq_def]
    cases pending <;> agree valid
  | cons alternative later =>
    rw [evaluateLabeledMemo, evaluateLabeled]
    obtain ⟨same, valid'⟩ :=
      evaluateMemo_agrees alternative input remaining bound depth memo valid
    generalize evaluateMemo table rank top tokens alternative input remaining bound depth memo =
      result at same valid' ⊢
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases outcome with
    | failure =>
      exact evaluateLabeledMemo_agrees later input remaining bound depth pending memo' valid'
    | thrown rule =>
      exact evaluateLabeledMemo_agrees later input remaining bound depth (pending.or (some rule))
        memo' valid'
    | success => agree valid'
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

theorem evaluateStarMemo_agrees (inner : PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) (memo : Memo)
    (valid : MemoValid table rank top tokens memo) :
    (evaluateStarMemo table rank top tokens inner input remaining bound depth accumulated
        memo).1 =
        evaluateStar table rank top tokens inner input remaining bound depth accumulated ∧
      MemoValid table rank top tokens
        (evaluateStarMemo table rank top tokens inner input remaining bound depth accumulated
          memo).2 := by
  rw [evaluateStarMemo, evaluateStar]
  obtain ⟨same, valid'⟩ := evaluateMemo_agrees inner input remaining bound depth memo valid
  generalize evaluateMemo table rank top tokens inner input remaining bound depth memo = result
    at same valid' ⊢
  obtain ⟨outcome, memo'⟩ := result
  dsimp only at same valid' ⊢
  rw [← same]
  cases outcome with
  | success children rest left newDepth =>
    dsimp only
    by_cases consumed : left < remaining
    · simp only [consumed, ↓reduceDIte]
      exact evaluateStarMemo_agrees inner rest left top newDepth (children ++ accumulated) memo'
        valid'
    · simp only [consumed, ↓reduceDIte]
      agree valid'
  | failure => agree valid'
  | thrown rule => agree valid'
termination_by (remaining, bound, 0, 2 * sizeOf inner + 1, 0)
decreasing_by all_goals lexicographic

theorem stepMemo_agrees (nonterminal : Nonterminal) (alternatives : List PegExpression)
    (labeled : Bool) (base : Nat) (frames : List Frame) (alternative : Nat)
    (pending : Option RefusalRule) (position : Position) (positionRemaining depth : Nat)
    (memo : Memo) (valid : MemoValid table rank top tokens memo) :
    (stepMemo table rank top tokens nonterminal alternatives labeled base frames alternative
        pending position positionRemaining depth memo).1 =
        step table rank top tokens nonterminal alternatives labeled base frames alternative
          pending position positionRemaining depth ∧
      MemoValid table rank top tokens
        (stepMemo table rank top tokens nonterminal alternatives labeled base frames alternative
          pending position positionRemaining depth memo).2 := by
  rw [stepMemo, step]
  by_cases inside : alternative < alternatives.length
  · simp only [inside, ↓reduceDIte]
    rcases shaped : tailShape nonterminal alternatives[alternative] with _ | shape
    · dsimp only
      have evaluated : ∃ result : Outcome × Memo,
          (if deeper : positionRemaining < base then
            evaluateMemo table rank top tokens alternatives[alternative] position
              positionRemaining top depth memo
          else if atBase : positionRemaining = base then
            evaluateMemo table rank top tokens alternatives[alternative] position
              positionRemaining (rank nonterminal) depth memo
          else (.failure, memo)) = result ∧
          result.1 = (if deeper : positionRemaining < base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining top depth
          else if atBase : positionRemaining = base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining (rank nonterminal) depth
          else .failure) ∧ MemoValid table rank top tokens result.2 := by
        by_cases deeper : positionRemaining < base
        · simp only [deeper, ↓reduceDIte]
          exact ⟨_, rfl, evaluateMemo_agrees alternatives[alternative] position
            positionRemaining top depth memo valid⟩
        · simp only [deeper, ↓reduceDIte]
          by_cases atBase : positionRemaining = base
          · simp only [dite_eq_left_of_eq_true (eq_true atBase)]
            exact ⟨_, rfl, evaluateMemo_agrees alternatives[alternative] position
              positionRemaining (rank nonterminal) depth memo valid⟩
          · simp only [atBase, ↓reduceDIte]
            exact ⟨_, rfl, rfl, valid⟩
      obtain ⟨result, made, same, valid'⟩ := evaluated
      rw [made, ← same]
      obtain ⟨outcome, memo'⟩ := result
      dsimp only at valid' ⊢
      cases outcome with
      | success => agree valid'
      | failure =>
        exact continueAfterFailureMemo_agrees nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth none memo' valid'
      | thrown rule =>
        exact continueAfterFailureMemo_agrees nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth (some rule) memo' valid'
    · dsimp only
      obtain ⟨same, valid'⟩ := descendMemo_agrees nonterminal base shape position
        positionRemaining depth [] [] memo valid
      generalize descendMemo table rank top tokens nonterminal base shape position
        positionRemaining depth [] [] memo = result at same valid' ⊢
      obtain ⟨descent, memo'⟩ := result
      dsimp only at same valid' ⊢
      rw [← same]
      cases descent with
      | reachedTail accumulated layers rest left tailDepth =>
        dsimp only
        by_cases consumed : left < positionRemaining
        · simp only [consumed, ↓reduceDIte]
          exact stepMemo_agrees nonterminal alternatives labeled base
            (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ ::
              frames) 0 none rest left tailDepth memo' valid'
        · simp only [consumed, ↓reduceDIte]
          exact continueAfterFailureMemo_agrees nonterminal alternatives labeled base frames
            alternative pending position positionRemaining depth none memo' valid'
      | completed => agree valid'
      | failed =>
        exact continueAfterFailureMemo_agrees nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth none memo' valid'
      | thrownOut rule =>
        exact continueAfterFailureMemo_agrees nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth (some rule) memo' valid'
  · simp only [inside, ↓reduceDIte]
    agree valid
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 1)
decreasing_by
  all_goals (try subst atBase)
  all_goals first
    | lexicographic
    | (simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.left; exact loopPotential_push _ inside rfl rfl consumed)

theorem continueAfterFailureMemo_agrees (nonterminal : Nonterminal)
    (alternatives : List PegExpression) (labeled : Bool) (base : Nat) (frames : List Frame)
    (alternative : Nat) (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat) (result : Option RefusalRule) (memo : Memo)
    (valid : MemoValid table rank top tokens memo) :
    (continueAfterFailureMemo table rank top tokens nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth result memo).1 =
        continueAfterFailure table rank top tokens nonterminal alternatives labeled base frames
          alternative pending position positionRemaining depth result ∧
      MemoValid table rank top tokens
        (continueAfterFailureMemo table rank top tokens nonterminal alternatives labeled base
          frames alternative pending position positionRemaining depth result memo).2 := by
  rw [continueAfterFailureMemo, continueAfterFailure]
  by_cases inside : alternative < alternatives.length
  · simp only [inside, ↓reduceDIte]
    cases decided : afterFailure labeled (alternative + 1 == alternatives.length) pending result with
    | nextAlternative held =>
      dsimp only
      by_cases more : alternative + 1 < alternatives.length
      · simp only [more, ↓reduceDIte]
        exact stepMemo_agrees nonterminal alternatives labeled base frames (alternative + 1) held
          position positionRemaining depth memo valid
      · simp only [more, ↓reduceDIte]
        agree valid
    | levelFails levelResult =>
      dsimp only
      cases unwound : unwind nonterminal alternatives.length labeled frames levelResult with
      | done outcome => agree valid
      | retry below retried held retryPosition retryRemaining retryDepth =>
        exact stepMemo_agrees nonterminal alternatives labeled base below retried held
          retryPosition retryRemaining retryDepth memo valid
  · simp only [inside, ↓reduceDIte]
    agree valid
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 0)
decreasing_by
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact loopPotential_next inside
  · simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right
    apply Prod.Lex.left
    exact unwind_retry_lt unwound inside

theorem descendMemo_agrees (nonterminal : Nonterminal) (base : Nat) (shape : TailShape)
    (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer) (memo : Memo)
    (valid : MemoValid table rank top tokens memo) :
    (descendMemo table rank top tokens nonterminal base shape position positionRemaining depth
        accumulated layers memo).1 =
        descend table rank top tokens nonterminal base shape position positionRemaining depth
          accumulated layers ∧
      MemoValid table rank top tokens
        (descendMemo table rank top tokens nonterminal base shape position positionRemaining
          depth accumulated layers memo).2 := by
  cases shape with
  | call =>
    rw [descendMemo, descend]
    agree valid
  | sequence before last =>
    rw [descendMemo, descend]
    have evaluated : ∃ result : Outcome × Memo,
        (if deeper : positionRemaining < base then
          evaluateSequenceMemo table rank top tokens before position positionRemaining top depth
            [] memo
        else if atBase : positionRemaining = base then
          evaluateSequenceMemo table rank top tokens before position positionRemaining
            (rank nonterminal) depth [] memo
        else (.failure, memo)) = result ∧
        result.1 = (if deeper : positionRemaining < base then
          evaluateSequence table rank top tokens before position positionRemaining top depth []
        else if atBase : positionRemaining = base then
          evaluateSequence table rank top tokens before position positionRemaining
            (rank nonterminal) depth []
        else .failure) ∧ MemoValid table rank top tokens result.2 := by
      by_cases deeper : positionRemaining < base
      · simp only [deeper, ↓reduceDIte]
        exact ⟨_, rfl, evaluateSequenceMemo_agrees before position positionRemaining top depth
          [] memo valid⟩
      · simp only [deeper, ↓reduceDIte]
        by_cases atBase : positionRemaining = base
        · simp only [dite_eq_left_of_eq_true (eq_true atBase)]
          exact ⟨_, rfl, evaluateSequenceMemo_agrees before position positionRemaining
            (rank nonterminal) depth [] memo valid⟩
        · simp only [atBase, ↓reduceDIte]
          exact ⟨_, rfl, rfl, valid⟩
    obtain ⟨result, made, same, valid'⟩ := evaluated
    rw [made, ← same]
    obtain ⟨outcome, memo'⟩ := result
    dsimp only at valid' ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      by_cases bounded : left ≤ base
      · simp only [bounded, ↓reduceDIte]
        exact descendMemo_agrees nonterminal base last rest left newDepth
          (children ++ accumulated) layers memo' valid'
      · simp only [bounded, ↓reduceDIte]
        agree valid'
    | failure => agree valid'
    | thrown rule => agree valid'
  | optional inner =>
    rw [descendMemo, descend]
    obtain ⟨same, valid'⟩ := descendMemo_agrees nonterminal base inner position
      positionRemaining depth accumulated (.optional accumulated position positionRemaining ::
        layers) memo valid
    generalize descendMemo table rank top tokens nonterminal base inner position
      positionRemaining depth accumulated (.optional accumulated position positionRemaining ::
        layers) memo = result at same valid' ⊢
    obtain ⟨descent, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases descent <;> agree valid'
  | throwing inner rule =>
    rw [descendMemo, descend]
    obtain ⟨same, valid'⟩ := descendMemo_agrees nonterminal base inner position
      positionRemaining depth accumulated (.throwing rule :: layers) memo valid
    generalize descendMemo table rank top tokens nonterminal base inner position
      positionRemaining depth accumulated (.throwing rule :: layers) memo = result
      at same valid' ⊢
    obtain ⟨descent, memo'⟩ := result
    dsimp only at same valid' ⊢
    rw [← same]
    cases descent <;> agree valid'
termination_by (base, rank nonterminal, 1, sizeOf shape, 0)
decreasing_by all_goals (try subst atBase); all_goals lexicographic

end

/-- `step` with a table of its own. -/
def stepCached (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)
    (base : Nat) (frames : List Frame) (alternative : Nat) (pending : Option RefusalRule)
    (position : Position) (positionRemaining depth : Nat) : NodeOutcome :=
  (stepMemo table rank top tokens nonterminal alternatives labeled base frames alternative
    pending position positionRemaining depth ∅).1

end Memoized

/-- The compiled code of `step` is the memoized interpreter's, which
answers the same; `step` states what the answer is. -/
@[csimp]
theorem step_eq_stepCached : @step = @stepCached := by
  funext table rank top tokens nonterminal alternatives labeled base frames alternative pending
    position positionRemaining depth
  exact (stepMemo_agrees table rank top tokens nonterminal alternatives labeled base frames
    alternative pending position positionRemaining depth ∅
    (memoValid_empty table rank top tokens)).1.symm

end FormalModel.Grammar
