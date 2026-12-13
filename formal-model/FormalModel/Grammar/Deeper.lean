import FormalModel.Grammar.Semantics
import FormalModel.Grammar.PegTable

/-!
# One level deeper, without a labeled choice

`docs/design/formal-model.md`, "What `parse_sound` and `parse_complete`
still need": the PEG's meaning is not monotone in the depth, since a labeled choice may catch the nesting
limit's throw one level deeper and take a later alternative where at
the shallower depth its first succeeds. Without a labeled choice it is:
a throw passes out of every ordered choice, repetition, optional part
and predicate unchanged, so an expression whose reachable table holds no
labeled choice answers one level deeper what it answers at its depth, a
success one level deeper too, or the nesting limit's throw
(`Evaluates.deeper`). The type grammar is such an expression
(`typeGrammar_closed`), so the type arguments a primary reads one level
deeper than an inheritance clause are the same.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Labeled-choice-free expressions -/

mutual

/-- Whether an expression holds no labeled choice and calls only
nonterminals `allowed` says. -/
def PegExpression.labelFree (allowed : Nonterminal → Bool) : PegExpression → Bool
  | .terminal _ => true
  | .nonterminal called => allowed called
  | .sequence parts => PegExpression.allLabelFree allowed parts
  | .choice alternatives => PegExpression.allLabelFree allowed alternatives
  | .labeledChoice _ => false
  | .star inner => inner.labelFree allowed
  | .plus inner => inner.labelFree allowed
  | .optional inner => inner.labelFree allowed
  | .notFollowedBy inner => inner.labelFree allowed
  | .followedBy inner => inner.labelFree allowed
  | .throwing inner _ => inner.labelFree allowed
  | .touching inner => inner.labelFree allowed
  | .level inner => inner.labelFree allowed
  | .opensLevel inner => inner.labelFree allowed

/-- Whether every expression of a list is `labelFree`. -/
def PegExpression.allLabelFree (allowed : Nonterminal → Bool) : List PegExpression → Bool
  | [] => true
  | part :: later => part.labelFree allowed && PegExpression.allLabelFree allowed later

end

theorem PegExpression.allLabelFree_cons {allowed : Nonterminal → Bool} {part : PegExpression}
    {later : List PegExpression} (free : PegExpression.allLabelFree allowed (part :: later) = true) :
    part.labelFree allowed = true ∧ PegExpression.allLabelFree allowed later = true := by
  simpa [PegExpression.allLabelFree] using free

theorem PegExpression.allLabelFree_mem {allowed : Nonterminal → Bool} :
    {parts : List PegExpression} → PegExpression.allLabelFree allowed parts = true →
      ∀ part ∈ parts, part.labelFree allowed = true
  | [], _, _, member => nomatch member
  | _ :: _, free, part, member => by
    obtain ⟨head, tail⟩ := PegExpression.allLabelFree_cons free
    rcases List.mem_cons.mp member with rfl | inTail
    · exact head
    · exact PegExpression.allLabelFree_mem tail part inTail

/-- The nonterminals `allowed` says are closed: each production holds
no labeled choice, top-level or nested, and calls only allowed ones. -/
def LabelFreeClosed (table : Nonterminal → PegExpression) (allowed : Nonterminal → Bool) : Prop :=
  ∀ nonterminal, allowed nonterminal = true →
    (table nonterminal).labelFree allowed = true ∧ (table nonterminal).alternativesOf.2 = false

/-- A labeled-choice-free production's alternatives are each
labeled-choice-free. -/
theorem alternativesOf_labelFree {allowed : Nonterminal → Bool} {expression : PegExpression}
    (free : expression.labelFree allowed = true) :
    ∀ alternative ∈ expression.alternativesOf.1, alternative.labelFree allowed = true := by
  cases expression with
  | choice alternatives =>
    exact PegExpression.allLabelFree_mem
      (by simpa [PegExpression.labelFree, PegExpression.alternativesOf] using free)
  | labeledChoice => simp [PegExpression.labelFree] at free
  | _ =>
    intro alternative member
    simp only [PegExpression.alternativesOf, List.mem_singleton] at member
    subst member
    exact free

/-! ## The result one level deeper -/

/-- A result one level deeper: a success leaves one level deeper. -/
def Result.deeper : Result → Result
  | .success children rest depth => .success children rest (depth + 1)
  | other => other

/-- What one level deeper answers where the shallower answers
`shallow`: the same one level deeper, or the nesting limit's throw. -/
def DeeperOrLimit (shallow deep : Result) : Prop :=
  deep = shallow.deeper ∨ deep = .thrown .nestingLimit

theorem Result.deeper_failed {result : Result} : result.deeper.failed = result.failed := by
  cases result <;> rfl

theorem Result.deeper_of_failed {result : Result} {failed : Option RefusalRule}
    (notRead : result.failed = some failed) : result.deeper = result := by
  cases result <;> simp_all [Result.failed, Result.deeper]

theorem afterFailure_unlabeled_thrown {isLast : Bool} {pending : Option RefusalRule}
    {rule : RefusalRule} : afterFailure false isLast pending (some rule) = .levelFails (some rule) :=
  rfl

theorem Result.deeper_eq_failure {result : Result} (same : Result.failure = result.deeper) :
    result = .failure := by
  cases result <;> simp_all [Result.deeper]

theorem NodeResult.lift_deeper (depth : Nat) (result : NodeResult) :
    DeeperOrLimit (result.lift depth) (result.lift (depth + 1)) := by
  cases result <;> exact .inl rfl

theorem optionalResult_deeper (input : Position) (depth : Nat) (result : Result) :
    DeeperOrLimit (optionalResult input depth result)
      (optionalResult input (depth + 1) result.deeper) := by
  cases result <;> exact .inl rfl

theorem notFollowedByResult_deeper (input : Position) (depth : Nat) (result : Result) :
    DeeperOrLimit (notFollowedByResult input depth result)
      (notFollowedByResult input (depth + 1) result.deeper) := by
  cases result <;> exact .inl rfl

theorem followedByResult_deeper (input : Position) (depth : Nat) (result : Result) :
    DeeperOrLimit (followedByResult input depth result)
      (followedByResult input (depth + 1) result.deeper) := by
  cases result <;> exact .inl rfl

theorem throwingResult_deeper (rule : RefusalRule) (result : Result) :
    DeeperOrLimit (throwingResult rule result) (throwingResult rule result.deeper) := by
  cases result <;> exact .inl rfl

theorem levelResult_deeper (depth : Nat) (result : Result) :
    DeeperOrLimit (levelResult depth result) (levelResult (depth + 1) result.deeper) := by
  cases result <;> exact .inl rfl

theorem opensLevelResult_deeper (result : Result) :
    DeeperOrLimit (opensLevelResult result) (opensLevelResult result.deeper) := by
  cases result with
  | success children rest newDepth =>
    simp only [Result.deeper, opensLevelResult, DeeperOrLimit]
    by_cases deep : nestingLimit ≤ newDepth
    · simp [deep, Nat.le_succ_of_le deep]
    · by_cases deeper : nestingLimit ≤ newDepth + 1
      · simp [deeper]
      · simp [deep, deeper]
  | failure => exact .inl rfl
  | thrown => exact .inl rfl

section Deeper

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {allowed : Nonterminal → Bool}

set_option maxHeartbeats 1000000 in
mutual

/-- One level deeper, an expression without a labeled choice answers
what it answers at its depth, a success one level deeper, or the nesting
limit's throw (`r[syntax.nesting-limit]`). -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
theorem Evaluates.deeper (closed : LabelFreeClosed table allowed) {expression : PegExpression}
    (free : expression.labelFree allowed = true) {input : Position} {depth deepDepth : Nat}
    {shallow deep : Result}
    (shallowDerivation : Evaluates table tokens expression input depth shallow)
    (deepDerivation : Evaluates table tokens expression input deepDepth deep)
    (isDeeper : deepDepth = depth + 1) :
    DeeperOrLimit shallow deep :=
  match shallowDerivation, deepDerivation with
  | .terminal read, .terminal read' => by
    rw [read] at read'
    cases read'
    subst isDeeper
    exact .inl rfl
  | .terminal read, .terminalFails unread => (readAt_none_some unread read).elim
  | .terminalFails unread, .terminal read => (readAt_none_some unread read).elim
  | .terminalFails _, .terminalFails _ => .inl rfl
  | .nonterminal node, .nonterminal node' => by
    have nodeClosed := closed _ (by simpa [PegExpression.labelFree] using free)
    rcases EvaluatesAlternatives.deeper closed nodeClosed.2
      (alternativesOf_labelFree nodeClosed.1) node node' isDeeper with same | limit
    · subst same isDeeper
      exact NodeResult.lift_deeper _ _
    · subst limit
      exact .inr rfl
  | .sequence evaluated, .sequence evaluated' =>
    EvaluatesSequence.deeper closed (by simpa [PegExpression.labelFree] using free) evaluated
      evaluated' isDeeper
  | .choice evaluated, .choice evaluated' =>
    EvaluatesChoice.deeper closed (by simpa [PegExpression.labelFree] using free) evaluated
      evaluated' isDeeper
  | .labeledChoice _, .labeledChoice _ => by simp [PegExpression.labelFree] at free
  | .star evaluated, .star evaluated' =>
    EvaluatesStar.deeper closed (by simpa [PegExpression.labelFree] using free) evaluated
      evaluated' isDeeper
  | .plusMore inner consumed more, .plusMore inner' _ more' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact EvaluatesStar.deeper closed (by simpa [PegExpression.labelFree] using free) more more'
        sameDepth
    · cases limit
  | .plusMore inner consumed _, .plusOnce inner' unconsumed => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact absurd consumed unconsumed
    · cases limit
  | .plusMore inner _ _, .plusFails inner' notRead => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same
      cases notRead
    · exact .inr limit
  | .plusOnce inner unconsumed, .plusMore inner' consumed _ => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact absurd consumed unconsumed
    · cases limit
  | .plusOnce inner _, .plusOnce inner' _ =>
    Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner' isDeeper
  | .plusOnce inner _, .plusFails inner' notRead => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same
      cases notRead
    · exact .inr limit
  | .plusFails inner notRead, .plusMore inner' _ _ => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      cases notRead
    · cases limit
  | .plusFails inner notRead, .plusOnce inner' _ => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      cases notRead
    · cases limit
  | .plusFails inner _, .plusFails inner' _ =>
    Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner' isDeeper
  | .optional inner, .optional inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same isDeeper
      exact optionalResult_deeper _ _ _
    · subst limit
      exact .inr rfl
  | .notFollowedBy inner, .notFollowedBy inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same isDeeper
      exact notFollowedByResult_deeper _ _ _
    · subst limit
      exact .inr rfl
  | .followedBy inner, .followedBy inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same isDeeper
      exact followedByResult_deeper _ _ _
    · subst limit
      exact .inr rfl
  | .throwing inner, .throwing inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same
      exact throwingResult_deeper _ _
    · subst limit
      exact .inr rfl
  | .touching _ inner, .touching _ inner' =>
    Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner' isDeeper
  | .touching joined _, .touchingFails apart => by rw [joined] at apart; cases apart
  | .touchingFails apart, .touching joined _ => by rw [joined] at apart; cases apart
  | .touchingFails _, .touchingFails _ => .inl rfl
  | .levelTooDeep _, .levelTooDeep _ => .inr rfl
  | .levelTooDeep deep, .level within _ => by
    subst isDeeper
    exact absurd (Nat.le_succ_of_le deep) within
  | .level _ _, .levelTooDeep _ => .inr rfl
  | .level _ inner, .level _ inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      (by rw [isDeeper]) with same | limit
    · subst same isDeeper
      exact levelResult_deeper _ _
    · subst limit
      exact .inr rfl
  | .opensLevel inner, .opensLevel inner' => by
    rcases Evaluates.deeper closed (by simpa [PegExpression.labelFree] using free) inner inner'
      isDeeper with same | limit
    · subst same
      exact opensLevelResult_deeper _
    · subst limit
      exact .inr rfl
termination_by structural deepDerivation

/-- A sequence one level deeper. -/
theorem EvaluatesSequence.deeper (closed : LabelFreeClosed table allowed)
    {items : List PegExpression} (free : PegExpression.allLabelFree allowed items = true)
    {input : Position} {depth deepDepth : Nat} {accumulated : List DerivationTree}
    {shallow deep : Result}
    (shallowDerivation : EvaluatesSequence table tokens items input depth accumulated shallow)
    (deepDerivation : EvaluatesSequence table tokens items input deepDepth accumulated deep)
    (isDeeper : deepDepth = depth + 1) :
    DeeperOrLimit shallow deep :=
  match shallowDerivation, deepDerivation with
  | .nil, .nil => by subst isDeeper; exact .inl rfl
  | .cons item more, .cons item' more' => by
    obtain ⟨itemFree, laterFree⟩ := PegExpression.allLabelFree_cons free
    rcases Evaluates.deeper closed itemFree item item' isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact EvaluatesSequence.deeper closed laterFree more more' sameDepth
    · cases limit
  | .cons item _, .stops item' notRead => by
    rcases Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 item item' isDeeper
      with same | limit
    · subst same
      cases notRead
    · exact .inr limit
  | .stops item notRead, .cons item' _ => by
    rcases Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 item item' isDeeper
      with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      cases notRead
    · cases limit
  | .stops item _, .stops item' _ =>
    Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 item item' isDeeper
termination_by structural deepDerivation

/-- An ordered choice one level deeper. -/
theorem EvaluatesChoice.deeper (closed : LabelFreeClosed table allowed)
    {alternatives : List PegExpression}
    (free : PegExpression.allLabelFree allowed alternatives = true)
    {input : Position} {depth deepDepth : Nat} {shallow deep : Result}
    (shallowDerivation : EvaluatesChoice table tokens alternatives input depth shallow)
    (deepDerivation : EvaluatesChoice table tokens alternatives input deepDepth deep)
    (isDeeper : deepDepth = depth + 1) :
    DeeperOrLimit shallow deep :=
  match shallowDerivation, deepDerivation with
  | .nil, .nil => .inl rfl
  | .failed _ more, .failed _ more' =>
    EvaluatesChoice.deeper closed (PegExpression.allLabelFree_cons free).2 more more' isDeeper
  | .failed alternative _, .decided alternative' decides => by
    rcases Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 alternative
      alternative' isDeeper with same | limit
    · subst same
      exact absurd rfl decides
    · exact .inr limit
  | .decided alternative decides, .failed alternative' _ => by
    rcases Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 alternative
      alternative' isDeeper with same | limit
    · rw [Result.deeper_eq_failure same] at decides
      exact absurd rfl decides
    · cases limit
  | .decided alternative _, .decided alternative' _ =>
    Evaluates.deeper closed (PegExpression.allLabelFree_cons free).1 alternative alternative'
      isDeeper
termination_by structural deepDerivation

/-- A repetition one level deeper. -/
theorem EvaluatesStar.deeper (closed : LabelFreeClosed table allowed)
    {inner : PegExpression} (free : inner.labelFree allowed = true)
    {input : Position} {depth deepDepth : Nat} {accumulated : List DerivationTree}
    {shallow deep : Result}
    (shallowDerivation : EvaluatesStar table tokens inner input depth accumulated shallow)
    (deepDerivation : EvaluatesStar table tokens inner input deepDepth accumulated deep)
    (isDeeper : deepDepth = depth + 1) :
    DeeperOrLimit shallow deep :=
  match shallowDerivation, deepDerivation with
  | .more inner _ again, .more inner' _ again' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact EvaluatesStar.deeper closed free again again' sameDepth
    · cases limit
  | .more inner consumed _, .unconsumed inner' notConsumed => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact absurd consumed notConsumed
    · cases limit
  | .more inner _ _, .fails inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .more inner _ _, .throws inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · cases same
    · cases limit
      exact .inr rfl
  | .unconsumed inner notConsumed, .more inner' consumed _ => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact absurd consumed notConsumed
    · cases limit
  | .unconsumed _ _, .unconsumed _ _ => by subst isDeeper; exact .inl rfl
  | .unconsumed inner _, .fails inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .unconsumed inner _, .throws inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · cases same
    · cases limit
      exact .inr rfl
  | .fails inner, .more inner' _ _ => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .fails inner, .unconsumed inner' _ => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .fails _, .fails _ => by subst isDeeper; exact .inl rfl
  | .fails inner, .throws inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · cases same
    · cases limit
      exact .inr rfl
  | .throws inner, .more inner' _ _ => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .throws inner, .unconsumed inner' _ => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .throws inner, .fails inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | same <;> cases same
  | .throws inner, .throws inner' => by
    rcases Evaluates.deeper closed free inner inner' isDeeper with same | limit
    · cases same
      exact .inl rfl
    · cases limit
      exact .inr rfl
termination_by structural deepDerivation

/-- A nonterminal's unlabeled production one level deeper: the same
result, or the nesting limit's throw. -/
theorem EvaluatesAlternatives.deeper (closed : LabelFreeClosed table allowed)
    {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool}
    (notLabeled : labeled = false)
    (free : ∀ alternative ∈ alternatives, alternative.labelFree allowed = true)
    {alternative : Nat} {pending : Option RefusalRule} {input : Position}
    {depth deepDepth : Nat} {shallow deep : NodeResult}
    (shallowDerivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled
      alternative pending input depth shallow)
    (deepDerivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled
      alternative pending input deepDepth deep)
    (isDeeper : deepDepth = depth + 1) :
    deep = shallow ∨ deep = .thrown .nestingLimit :=
  match shallowDerivation, deepDerivation with
  | .outside _, .outside _ => .inl rfl
  | .outside past, .succeeded found _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .outside past, .next found _ _ _ _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .outside past, .fails found _ _ _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .succeeded found _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .next found _ _ _ _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .fails found _ _ _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .succeeded found evaluated, .succeeded found' evaluated' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨sameChildren, sameRest, sameDepth⟩ := same
      subst sameChildren sameRest
      exact .inl rfl
    · cases limit
  | .succeeded found evaluated, .next found' evaluated' notRead decided _ => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · subst same
      cases notRead
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead
      subst notRead
      cases decided
  | .succeeded found evaluated, .fails found' evaluated' notRead decided => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · subst same
      cases notRead
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead
      subst notRead
      simp only [afterFailure_unlabeled_thrown, AfterFailure.levelFails.injEq] at decided
      subst decided
      exact .inr rfl
  | .next found evaluated notRead _ _, .succeeded found' evaluated' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      cases notRead
    · cases limit
  | .next found evaluated notRead decided more,
      .next found' evaluated' notRead' decided' more' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      rw [notRead, Option.some.injEq] at notRead'
      subst notRead'
      rw [decided, AfterFailure.nextAlternative.injEq] at decided'
      have sameHeld := decided'.symm
      subst sameHeld
      exact EvaluatesAlternatives.deeper closed notLabeled free more more' isDeeper
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead'
      subst notRead'
      cases decided'
  | .next found evaluated notRead decided _, .fails found' evaluated' notRead' decided' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      rw [notRead, Option.some.injEq] at notRead'
      subst notRead'
      rw [decided] at decided'
      cases decided'
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead'
      subst notRead'
      simp only [afterFailure_unlabeled_thrown, AfterFailure.levelFails.injEq] at decided'
      subst decided'
      exact .inr rfl
  | .fails found evaluated notRead _, .succeeded found' evaluated' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      cases notRead
    · cases limit
  | .fails found evaluated notRead decided, .next found' evaluated' notRead' decided' _ => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      rw [notRead, Option.some.injEq] at notRead'
      subst notRead'
      rw [decided] at decided'
      cases decided'
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead'
      subst notRead'
      cases decided'
  | .fails found evaluated notRead decided, .fails found' evaluated' notRead' decided' => by
    have sameExpression := Option.some.inj (found'.symm.trans found)
    subst sameExpression
    rcases Evaluates.deeper closed (free _ (List.mem_of_getElem? found)) evaluated evaluated'
      isDeeper with same | limit
    · rw [Result.deeper_of_failed notRead] at same
      subst same
      rw [notRead, Option.some.injEq] at notRead'
      subst notRead'
      rw [decided, AfterFailure.levelFails.injEq] at decided'
      subst decided'
      exact .inl rfl
    · subst limit notLabeled
      simp only [Result.failed, Option.some.injEq] at notRead'
      subst notRead'
      simp only [afterFailure_unlabeled_thrown, AfterFailure.levelFails.injEq] at decided'
      subst decided'
      exact .inr rfl
termination_by structural deepDerivation

end

end Deeper

/-! ## The type grammar -/

/-- The nonterminals type arguments reach: the type grammar, which holds
no labeled choice. -/
def typeGrammar : Nonterminal → Bool
  | .typeArguments | .typeExpr | .typeTerm | .typeFactor | .typePrimary | .blockType
  | .tupleType | .nonEmptyBlockArgList | .blockArgTypes | .keywordTerm | .blockReturnType => true
  | _ => false

/-- The type grammar is closed and holds no labeled choice. -/
theorem typeGrammar_closed (dialect : Dialect) :
    LabelFreeClosed (grammarTable dialect) typeGrammar := by
  intro nonterminal allowed
  cases dialect <;> cases nonterminal <;> simp only [typeGrammar, reduceCtorEq] at allowed <;>
    exact ⟨by decide, by decide⟩

end FormalModel.Grammar
