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
nonterminal is entered, and a nonterminal's own reading never reads it.
`interpreterMemo_agrees` proves it answers what `step` answers, and
`step_eq_stepCached` makes it the compiled code of `step` (`@[csimp]`),
so that `parse` runs it while `step` remains what it means
(`docs/design/formal-model.md`, "The reference parser").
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
  (tokens : Array GrammarToken) (dialect : Dialect)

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
    match readTerminal dialect tokens terminal input remaining with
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
  step table rank top tokens dialect key.nonterminal alternatives labeled key.remaining [] 0 none
    key.position key.remaining key.depth

/-- A table every outcome of which is what its nonterminal answers
where it was entered. -/
def MemoValid (memo : Memo) : Prop :=
  ∀ key node, memo[key]? = some node → node = nodeAt table rank top tokens dialect key

theorem memoValid_empty : MemoValid table rank top tokens dialect ∅ := by
  intro key node found
  rw [Std.HashMap.getElem?_empty] at found
  cases found

theorem MemoValid.insert {memo : Memo} {key : MemoKey} {node : NodeOutcome}
    (valid : MemoValid table rank top tokens dialect memo)
    (correct : node = nodeAt table rank top tokens dialect key) :
    MemoValid table rank top tokens dialect (memo.insert key node) := by
  intro other found look
  rw [Std.HashMap.getElem?_insert] at look
  split at look
  · rename_i same
    have equal : key = other := eq_of_beq same
    subst equal
    cases look
    exact correct
  · exact valid other found look

/-- The memoized interpreter answers what the interpreter answers and
keeps its table valid, by one induction over its eight functions. -/
theorem interpreterMemo_agrees :
    (∀ expression input remaining bound depth memo, MemoValid table rank top tokens dialect memo →
      evaluate table rank top tokens dialect expression input remaining bound depth =
        (evaluateMemo table rank top tokens dialect expression input remaining bound depth memo).1 ∧
        MemoValid table rank top tokens dialect
          (evaluateMemo table rank top tokens dialect expression input remaining bound depth
              memo).2) ∧
    (∀ inner input remaining bound depth accumulated memo,
      MemoValid table rank top tokens dialect memo →
      evaluateStar table rank top tokens dialect inner input remaining bound depth accumulated =
        (evaluateStarMemo table rank top tokens dialect inner input remaining bound depth
            accumulated
          memo).1 ∧
        MemoValid table rank top tokens dialect
          (evaluateStarMemo table rank top tokens dialect inner input remaining bound depth
              accumulated
            memo).2) ∧
    (∀ alternatives input remaining bound depth pending memo,
      MemoValid table rank top tokens dialect memo →
      evaluateLabeled table rank top tokens dialect alternatives input remaining bound depth pending
          =
        (evaluateLabeledMemo table rank top tokens dialect alternatives input remaining bound depth
            pending
          memo).1 ∧
        MemoValid table rank top tokens dialect
          (evaluateLabeledMemo table rank top tokens dialect alternatives input remaining bound
              depth
            pending memo).2) ∧
    (∀ alternatives input remaining bound depth memo, MemoValid table rank top tokens dialect memo →
      evaluateChoice table rank top tokens dialect alternatives input remaining bound depth =
        (evaluateChoiceMemo table rank top tokens dialect alternatives input remaining bound depth
          memo).1 ∧
        MemoValid table rank top tokens dialect
          (evaluateChoiceMemo table rank top tokens dialect alternatives input remaining bound depth
            memo).2) ∧
    (∀ items input remaining bound depth accumulated memo,
      MemoValid table rank top tokens dialect memo →
      evaluateSequence table rank top tokens dialect items input remaining bound depth accumulated =
        (evaluateSequenceMemo table rank top tokens dialect items input remaining bound depth
            accumulated
          memo).1 ∧
        MemoValid table rank top tokens dialect
          (evaluateSequenceMemo table rank top tokens dialect items input remaining bound depth
            accumulated memo).2) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth memo, MemoValid table rank top tokens dialect memo →
      step table rank top tokens dialect nonterminal alternatives labeled base frames alternative
            pending position positionRemaining depth =
        (stepMemo table rank top tokens dialect nonterminal alternatives labeled base frames
            alternative
          pending position positionRemaining depth memo).1 ∧
        MemoValid table rank top tokens dialect
          (stepMemo table rank top tokens dialect nonterminal alternatives labeled base frames
              alternative
            pending position positionRemaining depth memo).2) ∧
    (∀ nonterminal base shape position positionRemaining depth accumulated layers memo,
      MemoValid table rank top tokens dialect memo →
      descend table rank top tokens dialect nonterminal base shape position positionRemaining depth
            accumulated layers =
        (descendMemo table rank top tokens dialect nonterminal base shape position positionRemaining
            depth
          accumulated layers memo).1 ∧
        MemoValid table rank top tokens dialect
          (descendMemo table rank top tokens dialect nonterminal base shape position
              positionRemaining
            depth accumulated layers memo).2) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth result memo, MemoValid table rank top tokens dialect memo →
      continueAfterFailure table rank top tokens dialect nonterminal alternatives labeled base
          frames
            alternative pending position positionRemaining depth result =
        (continueAfterFailureMemo table rank top tokens dialect nonterminal alternatives labeled
            base frames
          alternative pending position positionRemaining depth result memo).1 ∧
        MemoValid table rank top tokens dialect
          (continueAfterFailureMemo table rank top tokens dialect nonterminal alternatives labeled
              base
            frames alternative pending position positionRemaining depth result memo).2) := by
  apply evaluateMemo.mutual_induct table rank top tokens dialect
  all_goals
    intros
    first
      | rw [evaluateMemo, evaluate] | rw [evaluateSequenceMemo, evaluateSequence]
      | rw [evaluateChoiceMemo, evaluateChoice] | rw [evaluateLabeledMemo, evaluateLabeled]
      | rw [evaluateStarMemo, evaluateStar] | rw [stepMemo, step]
      | rw [continueAfterFailureMemo, continueAfterFailure] | rw [descendMemo, descend]
  all_goals try simp_all +zetaDelta [-Nat.not_lt, -Nat.not_le]
  -- case3: `evaluateMemo`, a nonterminal ranked below the bound and in the table
  case case3 =>
    rename_i shape _ _ _ found valid
    simp [valid _ _ found, nodeAt, shape]
  -- case51: `stepMemo`, an alternative without a tail call that derived
  -- case52: `stepMemo`, one without a tail call that failed
  -- case53: `stepMemo`, one without a tail call that threw
  -- case61: `descendMemo`, the items before it derived, within the base
  -- case62: `descendMemo`, derived beyond the base
  -- case63: `descendMemo`, the items before it failed
  -- case64: `descendMemo`, the items before it threw
  case case51 | case52 | case53 | case61 | case62 | case63 | case64 =>
    split at * <;> (try split at *) <;> simp_all +zetaDelta [-Nat.not_lt, -Nat.not_le]
  -- case4: `evaluateMemo`, a nonterminal ranked below the bound and not in the table
  case case4 =>
    rename_i shape _ _ _ _ _ _ held _
    exact held.2.insert table rank top tokens dialect (by simp [nodeAt, shape, held.1])
  -- case71: `continueAfterFailureMemo`, the level fails and the unwinding is done
  -- case72: `continueAfterFailureMemo`, the level fails and a waiting level retries
  case case71 | case72 => split <;> split <;> simp_all
  all_goals done

/-- `step` with a table of its own. -/
def stepCached (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)
    (base : Nat) (frames : List Frame) (alternative : Nat) (pending : Option RefusalRule)
    (position : Position) (positionRemaining depth : Nat) : NodeOutcome :=
  (stepMemo table rank top tokens dialect nonterminal alternatives labeled base frames alternative
    pending position positionRemaining depth ∅).1

end Memoized

/-- The compiled code of `step` is the memoized interpreter's, which
answers the same; `step` states what the answer is. -/
@[csimp]
theorem step_eq_stepCached : @step = @stepCached := by
  funext table rank top tokens dialect nonterminal alternatives labeled base frames alternative
      pending
    position positionRemaining depth
  exact ((interpreterMemo_agrees table rank top tokens dialect).2.2.2.2.2.1 nonterminal alternatives
    labeled base frames alternative pending position positionRemaining depth ∅
    (memoValid_empty table rank top tokens dialect)).1

end FormalModel.Grammar
