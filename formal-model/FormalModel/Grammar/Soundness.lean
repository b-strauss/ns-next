import FormalModel.Grammar.FrameLoop

/-!
# What the PEG derives, the relation derives

The first half of the reference parser's soundness: a success of the
PEG's meaning (`Evaluates`, `Semantics.lean`) is a derivation of the
declarative relation (`Derives`, `Derivation.lean`).

**Totality.** Under `Admits` every expression answers at every position
and depth (`Evaluates.total`, `EvaluatesNode.total`): the interpreter
computes an answer and `evaluate_sound` says it is the meaning's.

**Erasure.** `PegExpression.items` erases what a context-free reading
does not see -- the throws, the nesting marks, the predicates, the
labels -- and keeps the rest as the relation's items (`Item`): a
sequence's parts one after another, a choice's alternatives, a
repetition, an optional part, a join. A success of an expression is a
derivation of its items, its children the derivation's children in
order (`Evaluates.items_derive`): the reading the PEG took is one of
those the context-free items allow.

**The productions.** Each alternative of the table erases to the items
of the relation's constructor with its number, but where the PEG decides
by a predicate, a greedy commitment or the order of its alternatives,
which the relation states as a premise (`formal-model.md`, "Every PEG
point stated declaratively"). A success of the PEG at such a point
gives the premise: the predicate's failure is the Boolean lookahead's
`false`, the greedy repetition's end is the lookahead's end.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Totality -/

section Totality

variable {table : Nonterminal → PegExpression} {rank : Nonterminal → Nat} {top : Nat}
  {tokens : Array GrammarToken}

/-- Under `Admits`, every expression answers something at every position
and depth. -/
theorem Evaluates.total (admits : Admits table rank top) (expression : PegExpression)
    (input : Position) (depth : Nat) :
    ∃ result, Evaluates table tokens expression input depth result :=
  ⟨_, evaluate_sound table rank top tokens admits expression input
    (inputWeight (input.input tokens)) top depth rfl (BoundAbove.top admits.belowTop)⟩

/-- Under `Admits`, every nonterminal answers something at every position
and depth. -/
theorem EvaluatesNode.total (admits : Admits table rank top) (nonterminal : Nonterminal)
    (input : Position) (depth : Nat) :
    ∃ result, EvaluatesNode table tokens nonterminal input depth result := by
  obtain ⟨_, evaluated⟩ := Evaluates.total (tokens := tokens) admits (.nonterminal nonterminal)
    input depth
  cases evaluated with
  | nonterminal node => exact ⟨_, node⟩

end Totality

/-! ## Erasure -/

mutual

/-- The items a context-free reading of an expression sees: its throws,
nesting marks and labels dropped, its predicates and lookaheads reading
nothing. -/
def PegExpression.items : PegExpression → List Item
  | .terminal terminalClass => [.terminal terminalClass]
  | .nonterminal called => [.symbol called]
  | .sequence parts => PegExpression.itemsOfSequence parts
  | .choice alternatives => [.choice (PegExpression.itemsOfAlternatives alternatives)]
  | .labeledChoice alternatives => [.choice (PegExpression.itemsOfAlternatives alternatives)]
  | .star inner => [.many inner.items]
  | .plus inner => inner.items ++ [.many inner.items]
  | .optional inner => [.optional inner.items]
  | .notFollowedBy _ => []
  | .followedBy _ => []
  | .throwing inner _ => inner.items
  | .touching inner => [.touching inner.items]
  | .level inner => inner.items
  | .opensLevel inner => inner.items

/-- A sequence's items, part after part. -/
def PegExpression.itemsOfSequence : List PegExpression → List Item
  | [] => []
  | part :: later => part.items ++ PegExpression.itemsOfSequence later

/-- A choice's alternatives' items, one list each. -/
def PegExpression.itemsOfAlternatives : List PegExpression → List (List Item)
  | [] => []
  | alternative :: later => alternative.items :: PegExpression.itemsOfAlternatives later

end

/-! ## Forests -/

theorem DerivationForest.ofReversed_append :
    (first second : List DerivationTree) → (built : DerivationForest) →
      DerivationForest.ofReversed (first ++ second) built =
        DerivationForest.ofReversed second (DerivationForest.ofReversed first built)
  | [], _, _ => rfl
  | _ :: earlier, second, _ => DerivationForest.ofReversed_append earlier second _

theorem DerivationForest.append_nil :
    (forest : DerivationForest) → forest.append .nil = forest
  | .nil => rfl
  | .cons head tail => by
    rw [DerivationForest.append, DerivationForest.append_nil tail]

theorem DerivationForest.append_cons (head : DerivationTree) (tail later : DerivationForest) :
    (DerivationForest.cons head tail).append later = .cons head (tail.append later) := rfl

theorem DerivationForest.ofReversed_append_forest :
    (children : List DerivationTree) → (built later : DerivationForest) →
      (DerivationForest.ofReversed children built).append later =
        DerivationForest.ofReversed children (built.append later)
  | [], _, _ => rfl
  | _ :: earlier, _, later => DerivationForest.ofReversed_append_forest earlier _ later

theorem DerivationForest.ofReversed_nil_append (children : List DerivationTree)
    (later : DerivationForest) :
    (DerivationForest.ofReversed children .nil).append later =
      DerivationForest.ofReversed children later :=
  DerivationForest.ofReversed_append_forest children .nil later

theorem DerivationTree.walkWeight_pos (tree : DerivationTree) : 0 < tree.walkWeight := by
  cases tree <;> simp only [DerivationTree.walkWeight] <;> omega

theorem DerivationForest.walkWeight_pos (forest : DerivationForest) : 0 < forest.walkWeight := by
  cases forest with
  | nil => simp only [DerivationForest.walkWeight]; omega
  | cons head _ =>
    have positive := head.walkWeight_pos
    simp only [DerivationForest.walkWeight]
    omega

/-- A tree among the children given last first weighs less than the
forest they make. -/
theorem DerivationForest.walkWeight_ofReversed_lt {child : DerivationTree} :
    (children : List DerivationTree) → (built : DerivationForest) → child ∈ children →
      child.walkWeight < (DerivationForest.ofReversed children built).walkWeight
  | [], _, absent => by cases absent
  | head :: earlier, built, present => by
    have grows : ∀ (trees : List DerivationTree) (forest : DerivationForest),
        forest.walkWeight ≤ (DerivationForest.ofReversed trees forest).walkWeight := by
      intro trees
      induction trees with
      | nil => intro forest; exact Nat.le_refl _
      | cons tree others inductionHypothesis =>
        intro forest
        refine Nat.le_trans ?_ (inductionHypothesis (.cons tree forest))
        simp only [DerivationForest.walkWeight]
        omega
    cases present with
    | head =>
      refine Nat.lt_of_lt_of_le ?_ (grows earlier (.cons child built))
      simp only [DerivationForest.walkWeight]
      have positive := built.walkWeight_pos
      omega
    | tail _ later => exact DerivationForest.walkWeight_ofReversed_lt earlier _ later

/-! ## Reading a terminal, as the relation reads it -/

section Reading

variable {tokens : Array GrammarToken}

/-- A terminal the PEG reads at a position is one the relation matches
on the input there. -/
theorem readAt_matches {terminal : Terminal} {input rest : Position} {token : GrammarToken}
    (read : readAt tokens terminal input = some (token, rest)) :
    Matches terminal (input.input tokens) (rest.input tokens) token := by
  unfold readAt at read
  split at read
  · cases read
  · rename_i next after found
    rw [Position.next_input found]
    split at read
    · rename_i accepted
      simp only [Option.some.injEq, Prod.mk.injEq] at read
      obtain ⟨rfl, rfl⟩ := read
      exact .whole accepted
    · split at read
      · rename_i first more splitAt
        simp only [Option.some.injEq, Prod.mk.injEq] at read
        obtain ⟨rfl, rfl⟩ := read
        have shape : (Position.input tokens ⟨more ++ after.pieces, after.index⟩) =
            more ++ after.input tokens := by
          simp [Position.input]
        rw [shape]
        cases terminal with
        | closingAngle => exact .closingAngleSplit splitAt
        | expectedBar => exact .expectedBarSplit splitAt
        | _ => simp [Terminal.split] at splitAt
      · cases read

/-- The PEG's join is the relation's: the token at the position touches
the one before it. -/
theorem beginsTouching_joined {input : Position}
    (joined : beginsTouching tokens input = true) : beginsJoined (input.input tokens) = true := by
  unfold beginsTouching at joined
  split at joined
  · rename_i token after found
    rw [Position.next_input found]
    exact joined
  · cases joined

end Reading

/-! ## Successes of the operators -/

section Successes

variable {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
  {result : Result}

theorem optionalResult_success (succeeded : optionalResult input depth result =
    .success children rest newDepth) :
    result = .success children rest newDepth ∨
      (result = .failure ∧ children = [] ∧ rest = input ∧ newDepth = depth) := by
  cases result <;> simp_all [optionalResult]

theorem notFollowedByResult_success (succeeded : notFollowedByResult input depth result =
    .success children rest newDepth) : children = [] ∧ rest = input := by
  cases result <;> simp_all [notFollowedByResult]

theorem followedByResult_success (succeeded : followedByResult input depth result =
    .success children rest newDepth) : children = [] ∧ rest = input := by
  cases result <;> simp_all [followedByResult]

theorem throwingResult_success {rule : RefusalRule}
    (succeeded : throwingResult rule result = .success children rest newDepth) :
    result = .success children rest newDepth := by
  cases result <;> simp_all [throwingResult]

theorem levelResult_success
    (succeeded : levelResult depth result = .success children rest newDepth) :
    ∃ innerDepth, result = .success children rest innerDepth := by
  cases result <;> simp_all [levelResult]

theorem opensLevelResult_success
    (succeeded : opensLevelResult result = .success children rest newDepth) :
    ∃ innerDepth, result = .success children rest innerDepth := by
  cases result with
  | success =>
    simp only [opensLevelResult] at succeeded
    split at succeeded
    · cases succeeded
    · cases succeeded
      exact ⟨_, rfl⟩
  | failure => cases succeeded
  | thrown => cases succeeded

theorem NodeResult.lift_success {nodeResult : NodeResult}
    (succeeded : nodeResult.lift depth = .success children rest newDepth) :
    ∃ tree, nodeResult = .success tree rest ∧ children = [tree] := by
  cases nodeResult <;> simp_all [NodeResult.lift]

theorem labeledEnd_not_success {pending : Option RefusalRule}
    (succeeded : labeledEnd pending = .success children rest newDepth) : False := by
  cases pending <;> simp_all [labeledEnd]

end Successes

/-! ## A success is a derivation of the erased items -/

section Erased

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken} {lower : Lower}
  {dialect : Dialect}

/-- What a success of a nonterminal standing in a reading must give: a
derivation of the relation, for every call at a position no heavier
than `weight` whose tree weighs less than `size`. -/
def CallsDerive (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (lower : Lower) (dialect : Dialect) (weight size : Nat) : Prop :=
  ∀ nonterminal input depth tree rest,
    weightAt tokens input ≤ weight → tree.walkWeight < size →
      EvaluatesNode table tokens nonterminal input depth (.success tree rest) →
        Derives lower dialect nonterminal (input.input tokens) (rest.input tokens) tree

variable {weight size : Nat}

mutual

/-- A success of an expression derives its erased items, its children
given last first the derivation's children, whatever items follow. -/
theorem Evaluates.items_derive (calls : CallsDerive table tokens lower dialect weight size)
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens expression input depth result)
    (succeeded : result = .success children rest newDepth)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems lower dialect later (rest.input tokens) final tail) :
    DerivesItems lower dialect (expression.items ++ later) (input.input tokens) final
      (.ofReversed children tail) :=
  match evaluated with
  | .terminal read => by
    cases succeeded
    exact .terminal (readAt_matches read) after
  | .terminalFails _ => by cases succeeded
  | .nonterminal node => by
    obtain ⟨tree, isSuccess, isChildren⟩ := NodeResult.lift_success succeeded
    subst isChildren
    exact .symbol (calls _ _ _ _ _ light (small tree (List.mem_singleton_self _))
      (isSuccess ▸ node)) after
  | .sequence sequenceEvaluated => by
    obtain ⟨found, same, derived⟩ :=
      EvaluatesSequence.items_derive calls sequenceEvaluated succeeded light small after
    rw [List.append_nil] at same
    subst same
    exact derived
  | .choice choiceEvaluated => EvaluatesChoice.items_derive calls choiceEvaluated succeeded light
      small after
  | .labeledChoice labeledEvaluated => EvaluatesLabeled.items_derive calls labeledEvaluated
      succeeded light small after
  | .star starEvaluated => by
    obtain ⟨found, same, derived⟩ :=
      EvaluatesStar.items_derive calls starEvaluated succeeded light small after
    rw [List.append_nil] at same
    subst same
    exact derived
  | .plusMore (children := firstChildren) first _ more => by
    have firstLighter := Evaluates.lighter first
    simp only [Result.LighterThan] at firstLighter
    obtain ⟨found, same, derived⟩ := EvaluatesStar.items_derive calls more succeeded
      (Nat.le_trans firstLighter light) small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl light
      (fun child member => small child (List.mem_append_right _ member)) derived
    rw [DerivationForest.ofReversed_append]
    simpa only [PegExpression.items, List.append_assoc, List.singleton_append] using firstDerived
  | .plusOnce (inner := plusInner) first _ => by
    have firstDerived := Evaluates.items_derive calls first succeeded light small
      (later := .many plusInner.items :: later) (.manyDone after)
    simpa only [PegExpression.items, List.append_assoc, List.singleton_append] using firstDerived
  | .plusFails _ notRead => by
    subst succeeded
    cases notRead
  | .optional inner => by
    rcases optionalResult_success succeeded with isSuccess | ⟨_, isEmpty, isInput, _⟩
    · have present := Evaluates.items_derive calls inner isSuccess light small (later := [])
        (final := Position.input tokens rest) (tail := .nil) .done
      rw [List.append_nil] at present
      rw [← DerivationForest.ofReversed_nil_append]
      exact .optionalPresent present after
    · subst isEmpty
      subst isInput
      exact .optionalAbsent after
  | .notFollowedBy _ => by
    obtain ⟨isEmpty, isInput⟩ := notFollowedByResult_success succeeded
    subst isEmpty
    subst isInput
    exact after
  | .followedBy _ => by
    obtain ⟨isEmpty, isInput⟩ := followedByResult_success succeeded
    subst isEmpty
    subst isInput
    exact after
  | .throwing inner =>
    Evaluates.items_derive calls inner (throwingResult_success succeeded) light small after
  | .touching joined inner =>
    .touching (beginsTouching_joined joined)
      (Evaluates.items_derive calls inner succeeded light small after)
  | .touchingFails _ => by cases succeeded
  | .levelTooDeep _ => by cases succeeded
  | .level _ inner => by
    obtain ⟨_, isSuccess⟩ := levelResult_success succeeded
    exact Evaluates.items_derive calls inner isSuccess light small after
  | .opensLevel inner => by
    obtain ⟨_, isSuccess⟩ := opensLevelResult_success succeeded
    exact Evaluates.items_derive calls inner isSuccess light small after
termination_by structural evaluated

/-- A sequence's success derives its parts' items one after another. -/
theorem EvaluatesSequence.items_derive (calls : CallsDerive table tokens lower dialect weight size)
    {parts : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens parts input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems lower dialect later (rest.input tokens) final tail) :
    ∃ found, children = found ++ accumulated ∧
      DerivesItems lower dialect (PegExpression.itemsOfSequence parts ++ later)
        (input.input tokens) final (.ofReversed found tail) :=
  match evaluated with
  | .nil => by
    cases succeeded
    exact ⟨[], rfl, after⟩
  | .cons (children := firstChildren) first more => by
    have firstLighter := Evaluates.lighter first
    simp only [Result.LighterThan] at firstLighter
    obtain ⟨found, same, derived⟩ := EvaluatesSequence.items_derive calls more succeeded
      (Nat.le_trans firstLighter light) small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl light
      (fun child member => small child (List.mem_append_right _ (List.mem_append_left _ member)))
      derived
    refine ⟨found ++ firstChildren, by simp only [List.append_assoc], ?_⟩
    rw [DerivationForest.ofReversed_append]
    simpa only [PegExpression.itemsOfSequence, List.append_assoc] using firstDerived
  | .stops _ notRead => by
    subst succeeded
    cases notRead
termination_by structural evaluated

/-- An ordered choice's success derives one of its alternatives' items. -/
theorem EvaluatesChoice.items_derive (calls : CallsDerive table tokens lower dialect weight size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesChoice table tokens alternatives input depth result)
    (succeeded : result = .success children rest newDepth)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems lower dialect later (rest.input tokens) final tail) :
    DerivesItems lower dialect
      (.choice (PegExpression.itemsOfAlternatives alternatives) :: later)
      (input.input tokens) final (.ofReversed children tail) :=
  match evaluated with
  | .nil => by cases succeeded
  | .failed _ more =>
    .choiceLater (EvaluatesChoice.items_derive calls more succeeded light small after)
  | .decided first _ =>
    .choiceFirst (Evaluates.items_derive calls first succeeded light small after)
termination_by structural evaluated

/-- A labeled choice's success derives one of its alternatives' items. -/
theorem EvaluatesLabeled.items_derive (calls : CallsDerive table tokens lower dialect weight size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {pending : Option RefusalRule} {children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesLabeled table tokens alternatives input depth pending result)
    (succeeded : result = .success children rest newDepth)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems lower dialect later (rest.input tokens) final tail) :
    DerivesItems lower dialect
      (.choice (PegExpression.itemsOfAlternatives alternatives) :: later)
      (input.input tokens) final (.ofReversed children tail) :=
  match evaluated with
  | .nil => (labeledEnd_not_success succeeded).elim
  | .failed _ more =>
    .choiceLater (EvaluatesLabeled.items_derive calls more succeeded light small after)
  | .thrown _ more =>
    .choiceLater (EvaluatesLabeled.items_derive calls more succeeded light small after)
  | .succeeded first => .choiceFirst (Evaluates.items_derive calls first succeeded light small after)
termination_by structural evaluated

/-- A repetition's success derives its expression's items any number of
times. -/
theorem EvaluatesStar.items_derive (calls : CallsDerive table tokens lower dialect weight size)
    {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens inner input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems lower dialect later (rest.input tokens) final tail) :
    ∃ found, children = found ++ accumulated ∧
      DerivesItems lower dialect (.many inner.items :: later) (input.input tokens) final
        (.ofReversed found tail) :=
  match evaluated with
  | .more (children := firstChildren) first _ again => by
    have firstLighter := Evaluates.lighter first
    simp only [Result.LighterThan] at firstLighter
    obtain ⟨found, same, derived⟩ := EvaluatesStar.items_derive calls again succeeded
      (Nat.le_trans firstLighter light) small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl light
      (fun child member => small child (List.mem_append_right _ (List.mem_append_left _ member)))
      derived
    refine ⟨found ++ firstChildren, by simp only [List.append_assoc], ?_⟩
    rw [DerivationForest.ofReversed_append]
    exact .manyMore firstDerived
  | .unconsumed _ _ => by
    cases succeeded
    exact ⟨[], rfl, .manyDone after⟩
  | .fails _ => by
    cases succeeded
    exact ⟨[], rfl, .manyDone after⟩
  | .throws _ => by cases succeeded
termination_by structural evaluated

end

end Erased

/-! ## Inverting a success -/

section Inversion

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}

theorem Evaluates.sequence_success {parts : List PegExpression}
    (evaluated : Evaluates table tokens (.sequence parts) input depth
      (.success children rest newDepth)) :
    EvaluatesSequence table tokens parts input depth [] (.success children rest newDepth) := by
  cases evaluated with
  | sequence evaluated => exact evaluated

theorem EvaluatesSequence.cons_success {part : PegExpression} {later : List PegExpression}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens (part :: later) input depth accumulated result)
    (succeeded : result = .success children rest newDepth) :
    ∃ partChildren partRest partDepth,
      Evaluates table tokens part input depth (.success partChildren partRest partDepth) ∧
      EvaluatesSequence table tokens later partRest partDepth (partChildren ++ accumulated)
        (.success children rest newDepth) := by
  cases evaluated with
  | cons first more => subst succeeded; exact ⟨_, _, _, first, more⟩
  | stops _ notRead => subst succeeded; cases notRead

theorem EvaluatesSequence.nil_success {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens [] input depth accumulated result)
    (succeeded : result = .success children rest newDepth) :
    children = accumulated ∧ rest = input ∧ newDepth = depth := by
  cases evaluated with
  | nil => cases succeeded; exact ⟨rfl, rfl, rfl⟩

theorem Evaluates.optional_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens (.optional inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens inner input depth (.success children rest newDepth) ∨
      (Evaluates table tokens inner input depth .failure ∧ children = [] ∧ rest = input ∧
        newDepth = depth) := by
  cases evaluated with
  | optional innerEvaluated =>
    rcases optionalResult_success succeeded with isSuccess | ⟨isFailure, rfl, rfl, rfl⟩
    · exact .inl (isSuccess ▸ innerEvaluated)
    · exact .inr ⟨isFailure ▸ innerEvaluated, rfl, rfl, rfl⟩

theorem Evaluates.notFollowedBy_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens (.notFollowedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens inner input depth .failure ∧ children = [] ∧ rest = input := by
  cases evaluated with
  | notFollowedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | failure =>
      simp only [notFollowedByResult, Result.success.injEq] at succeeded
      exact ⟨innerEvaluated, succeeded.1.symm, succeeded.2.1.symm⟩
    | success => cases succeeded
    | thrown => cases succeeded

theorem Evaluates.followedBy_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens (.followedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    (∃ innerChildren innerRest innerDepth,
      Evaluates table tokens inner input depth (.success innerChildren innerRest innerDepth)) ∧
      children = [] ∧ rest = input := by
  cases evaluated with
  | followedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | success =>
      simp only [followedByResult, Result.success.injEq] at succeeded
      exact ⟨⟨_, _, _, innerEvaluated⟩, succeeded.1.symm, succeeded.2.1.symm⟩
    | failure => cases succeeded
    | thrown => cases succeeded

theorem Evaluates.throwing_success {inner : PegExpression} {rule : RefusalRule}
    {result : Result}
    (evaluated : Evaluates table tokens (.throwing inner rule) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens inner input depth (.success children rest newDepth) := by
  cases evaluated with
  | throwing innerEvaluated => exact throwingResult_success succeeded ▸ innerEvaluated

theorem Evaluates.level_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens (.level inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ innerDepth,
      Evaluates table tokens inner input (depth + 1) (.success children rest innerDepth) := by
  cases evaluated with
  | levelTooDeep => cases succeeded
  | level _ innerEvaluated =>
    obtain ⟨innerDepth, isSuccess⟩ := levelResult_success succeeded
    exact ⟨innerDepth, isSuccess ▸ innerEvaluated⟩

theorem Evaluates.choice_success {alternatives : List PegExpression} {result : Result}
    (evaluated : Evaluates table tokens (.choice alternatives) input depth result)
    (succeeded : result = .success children rest newDepth) :
    EvaluatesChoice table tokens alternatives input depth (.success children rest newDepth) := by
  cases evaluated with
  | choice evaluated => exact succeeded ▸ evaluated

theorem EvaluatesChoice.cons_success {first : PegExpression} {later : List PegExpression}
    {result : Result}
    (evaluated : EvaluatesChoice table tokens (first :: later) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens first input depth (.success children rest newDepth) ∨
      (Evaluates table tokens first input depth .failure ∧
        EvaluatesChoice table tokens later input depth (.success children rest newDepth)) := by
  cases evaluated with
  | failed firstFailed more => exact .inr ⟨firstFailed, succeeded ▸ more⟩
  | decided firstDecided _ => exact .inl (succeeded ▸ firstDecided)

theorem EvaluatesChoice.nil_success {result : Result}
    (evaluated : EvaluatesChoice table tokens [] input depth result)
    (succeeded : result = .success children rest newDepth) : False := by
  cases evaluated with
  | nil => cases succeeded

theorem Evaluates.terminal_success {terminal : Terminal} {result : Result}
    (evaluated : Evaluates table tokens (.terminal terminal) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ token, readAt tokens terminal input = some (token, rest) ∧ children = [.leaf token] := by
  cases evaluated with
  | terminal read => cases succeeded; exact ⟨_, read, rfl⟩
  | terminalFails => cases succeeded

theorem Evaluates.nonterminal_success {nonterminal : Nonterminal} {result : Result}
    (evaluated : Evaluates table tokens (.nonterminal nonterminal) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ tree, EvaluatesNode table tokens nonterminal input depth (.success tree rest) ∧
      children = [tree] := by
  cases evaluated with
  | nonterminal node =>
    obtain ⟨tree, isSuccess, isChildren⟩ := NodeResult.lift_success succeeded
    exact ⟨tree, isSuccess ▸ node, isChildren⟩

/-- A nonterminal's success from alternative `start` on: the alternative
it took, at or after `start`, succeeded, and every alternative between
failed or threw. -/
theorem EvaluatesAlternatives.success_alternative {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {start : Nat}
    {pending : Option RefusalRule} {tree : DerivationTree} {result : NodeResult}
    (evaluated : EvaluatesAlternatives table tokens nonterminal alternatives labeled start pending
      input depth result)
    (succeeded : result = .success tree rest) :
    ∃ alternative expression alternativeChildren alternativeDepth,
      start ≤ alternative ∧ alternatives[alternative]? = some expression ∧
      Evaluates table tokens expression input depth
        (.success alternativeChildren rest alternativeDepth) ∧
      tree = .node nonterminal alternative (.ofReversed alternativeChildren .nil) ∧
      ∀ earlier, start ≤ earlier → earlier < alternative →
        ∃ earlierExpression earlierResult, alternatives[earlier]? = some earlierExpression ∧
          Evaluates table tokens earlierExpression input depth earlierResult ∧
          earlierResult.failed ≠ none :=
  match evaluated with
  | .outside _ => by cases succeeded
  | .succeeded found alternativeEvaluated => by
    cases succeeded
    exact ⟨_, _, _, _, Nat.le_refl _, found, alternativeEvaluated, rfl,
      fun _ atLeast below => absurd below (Nat.not_lt.mpr atLeast)⟩
  | .next found failedEvaluated notRead _ more => by
    obtain ⟨alternative, expression, alternativeChildren, alternativeDepth, after, isFound,
      alternativeEvaluated, isTree, earlierFailed⟩ :=
      EvaluatesAlternatives.success_alternative more succeeded
    refine ⟨alternative, expression, alternativeChildren, alternativeDepth, by omega, isFound,
      alternativeEvaluated, isTree, ?_⟩
    intro earlier atLeast below
    by_cases isStart : earlier = start
    · subst isStart
      exact ⟨_, _, found, failedEvaluated, by rw [notRead]; simp⟩
    · exact earlierFailed earlier (by omega) below
  | .fails (levelResult := levelResult) _ _ _ _ => by
    cases levelResult <;> cases succeeded
termination_by structural evaluated

end Inversion

/-! ## The facts a predicate's outcome gives -/

section Facts

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {input rest : Position} {depth : Nat}

/-- A terminal the PEG does not read at a position is not the token
there, as it stands. -/
theorem readAt_none_rejects {terminal : Terminal} {token : GrammarToken}
    {after : List GrammarToken} (unread : readAt tokens terminal input = none)
    (atInput : input.input tokens = token :: after) : terminal.accepts token = false := by
  unfold readAt at unread
  cases found : input.next tokens with
  | none =>
    obtain ⟨pieces, index⟩ := input
    cases pieces with
    | cons => simp [Position.next] at found
    | nil =>
      simp only [Position.next] at found
      split at found
      · cases found
      · rename_i outside
        simp only [Position.input, List.nil_append] at atInput
        have empty : tokens.toList.drop index = [] := by
          simp only [List.drop_eq_nil_iff, Array.length_toList]
          omega
        rw [empty] at atInput
        cases atInput
  | some pair =>
    obtain ⟨found', after'⟩ := pair
    rw [found] at unread
    have before := Position.next_input found
    rw [atInput] at before
    simp only [List.cons.injEq] at before
    obtain ⟨rfl, _⟩ := before
    simp only at unread
    split at unread
    · cases unread
    · rename_i rejected
      simpa using rejected

/-- A terminal that is never split, read at a position, is the token
there, as it stands. -/
theorem readAt_some_whole {terminal : Terminal} {token : GrammarToken}
    (unsplit : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar)
    (read : readAt tokens terminal input = some (token, rest)) :
    input.input tokens = token :: rest.input tokens ∧ terminal.accepts token = true := by
  have matched := readAt_matches read
  generalize input.input tokens = inputList at matched ⊢
  generalize rest.input tokens = restList at matched ⊢
  cases matched with
  | whole accepted => exact ⟨rfl, accepted⟩
  | closingAngleSplit => exact absurd rfl unsplit.1
  | expectedBarSplit => exact absurd rfl unsplit.2

/-- Every alternative of an ordered choice that fails fails. -/
theorem EvaluatesChoice.failure_each :
    {alternatives : List PegExpression} → {result : Result} →
    EvaluatesChoice table tokens alternatives input depth result → result = .failure →
    ∀ alternative ∈ alternatives, Evaluates table tokens alternative input depth .failure
  | [], _, _, _, _, member => by cases member
  | _ :: later, _, evaluated, isFailure, alternative, member => by
    cases evaluated with
    | failed first more =>
      cases member with
      | head => exact first
      | tail _ inLater =>
        exact EvaluatesChoice.failure_each (alternatives := later) more isFailure alternative
          inLater
    | decided _ decides => subst isFailure; exact absurd rfl decides

/-- A terminal's failure: it does not stand at the position. -/
theorem Evaluates.terminal_failure {terminal : Terminal}
    (evaluated : Evaluates table tokens (.terminal terminal) input depth .failure) :
    readAt tokens terminal input = none := by
  cases evaluated with
  | terminalFails unread => exact unread

/-- A choice of terminals none of which stands at the position fails on
the token there, if any. -/
theorem choice_terminals_reject {terminals : List Terminal} {token : GrammarToken}
    {after : List GrammarToken}
    (evaluated : Evaluates table tokens (.choice (terminals.map .terminal)) input depth .failure)
    (atInput : input.input tokens = token :: after) :
    ∀ terminal ∈ terminals, terminal.accepts token = false := by
  cases evaluated with
  | choice choiceEvaluated =>
    intro terminal member
    have failed := EvaluatesChoice.failure_each choiceEvaluated rfl (.terminal terminal)
      (List.mem_map_of_mem member)
    exact readAt_none_rejects (Evaluates.terminal_failure failed) atInput

end Facts

/-! ## Splitting a sequence's success -/

section Split

variable {tokens : Array GrammarToken} {lower : Lower} {dialect : Dialect}
  {table : Nonterminal → PegExpression} {weight size : Nat}

/-- A sequence's success, its first part apart: the first part's
success, and the erased items of the parts after it derived from where
it stopped. -/
theorem EvaluatesSequence.split_first (calls : CallsDerive table tokens lower dialect weight size)
    {part : PegExpression} {later : List PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : EvaluatesSequence table tokens (part :: later) input depth []
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    ∃ partChildren partRest partDepth laterForest,
      Evaluates table tokens part input depth (.success partChildren partRest partDepth) ∧
      DerivesItems lower dialect (PegExpression.itemsOfSequence later)
        (partRest.input tokens) (rest.input tokens) laterForest ∧
      DerivationForest.ofReversed children .nil =
        DerivationForest.ofReversed partChildren laterForest ∧
      (∀ child ∈ partChildren, child.walkWeight < size) ∧
      weightAt tokens partRest ≤ weightAt tokens input := by
  obtain ⟨partChildren, partRest, partDepth, first, more⟩ :=
    EvaluatesSequence.cons_success evaluated rfl
  have firstLighter := Evaluates.lighter first
  simp only [Result.LighterThan] at firstLighter
  obtain ⟨found, same, derived⟩ := EvaluatesSequence.items_derive calls more rfl
    (Nat.le_trans firstLighter light) small (later := []) .done
  rw [List.append_nil] at derived
  subst same
  refine ⟨partChildren, partRest, partDepth, _, first, derived, ?_, ?_, firstLighter⟩
  · rw [List.append_nil, DerivationForest.ofReversed_append]
  · intro child member
    exact small child (by simp [member])

end Split

/-! ## How a repetition and a plain choice end -/

section Ends

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

theorem Result.failed_none {result : Result} (notRead : result.failed = some none) :
    result = .failure := by
  cases result <;> simp_all [Result.failed]

/-- Where a repetition stops: its expression fails there, or succeeds
without reading. -/
theorem EvaluatesStar.ends {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens inner input depth accumulated result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens inner rest newDepth .failure ∨
      ∃ innerChildren innerRest innerDepth,
        Evaluates table tokens inner rest newDepth
          (.success innerChildren innerRest innerDepth) ∧
        ¬ weightAt tokens innerRest < weightAt tokens rest :=
  match evaluated with
  | .more _ _ again => EvaluatesStar.ends again succeeded
  | .unconsumed first notConsumed => by
    cases succeeded
    exact .inr ⟨_, _, _, first, notConsumed⟩
  | .fails first => by
    cases succeeded
    exact .inl first
  | .throws _ => by cases succeeded
termination_by structural evaluated

/-- A plain choice's production that fails: every alternative from where
it began fails. -/
theorem EvaluatesAlternatives.failure_plain {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {start : Nat}
    {pending : Option RefusalRule} {input : Position} {depth : Nat} {result : NodeResult}
    (evaluated : EvaluatesAlternatives table tokens nonterminal alternatives labeled start pending
      input depth result)
    (plainChoice : labeled = false)
    (failed : result = .failure) :
    ∀ alternative, start ≤ alternative → ∀ expression,
      alternatives[alternative]? = some expression →
        Evaluates table tokens expression input depth .failure :=
  match evaluated with
  | .outside past => by
    intro alternative atLeast expression found
    rw [List.getElem?_eq_none (by omega)] at found
    cases found
  | .succeeded _ _ => by cases failed
  | .next (failed := alternativeFailed) found alternativeEvaluated notRead decided more => by
    have laterFailed := EvaluatesAlternatives.failure_plain more plainChoice failed
    intro alternative atLeast expression foundLater
    subst plainChoice
    have plain : alternativeFailed = none := by
      cases alternativeFailed with
      | none => rfl
      | some rule => simp [afterFailure] at decided
    by_cases isStart : alternative = start
    · subst isStart
      rw [found] at foundLater
      cases foundLater
      rw [plain] at notRead
      exact Result.failed_none notRead ▸ alternativeEvaluated
    · exact laterFailed alternative (by omega) expression foundLater
  | .fails (failed := alternativeFailed) (levelResult := levelResult) found alternativeEvaluated
      notRead decided => by
    intro alternative atLeast expression foundLater
    have plainLevel : levelResult = none := by
      cases levelResult with
      | none => rfl
      | some rule => cases failed
    subst plainLevel
    subst plainChoice
    have plain : alternativeFailed = none ∧
        (start + 1 == alternatives.length) = true := by
      cases alternativeFailed with
      | some rule => simp [afterFailure] at decided
      | none =>
        simp only [afterFailure, Bool.false_eq_true, ↓reduceIte] at decided
        split at decided
        · rename_i isLast
          exact ⟨rfl, isLast⟩
        · cases decided
    obtain ⟨isPlain, isLast⟩ := plain
    have lengthIs : start + 1 = alternatives.length := by simpa using isLast
    by_cases isStart : alternative = start
    · subst isStart
      rw [found] at foundLater
      cases foundLater
      rw [isPlain] at notRead
      exact Result.failed_none notRead ▸ alternativeEvaluated
    · rw [List.getElem?_eq_none (by omega)] at foundLater
      cases foundLater
termination_by structural evaluated

end Ends

/-! ## The PEG points -/

/-- The negative premises' question one level down, answered where the
PEG's first alternative of `nonterminal` did not succeed: no reading
through that alternative derives from a prefix there
(`formal-model.md`, "What `parse_sound` still needs"). -/
def FirstAlternativeExcluded (dialect : Dialect) (tokens : Array GrammarToken) (lower : Lower)
    (nonterminal : Nonterminal) : Prop :=
  ∀ expression input depth result,
    (grammarTable dialect nonterminal).alternativesOf.1[0]? = some expression →
    Evaluates (grammarTable dialect) tokens expression input depth result →
    result.failed ≠ none →
    ¬ ∃ after children,
      lower dialect nonterminal (input.input tokens) after (.node nonterminal 0 children)

section Points

variable {tokens : Array GrammarToken} {lower : Lower} {dialect : Dialect} {weight size : Nat}
  {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
  {expression : PegExpression}

/-- The earlier alternatives' failures, as the inversion of a success
gives them. -/
def EarlierFailed (dialect : Dialect) (tokens : Array GrammarToken) (nonterminal : Nonterminal)
    (input : Position) (depth alternative : Nat) : Prop :=
  ∀ earlier, 0 ≤ earlier → earlier < alternative →
    ∃ earlierExpression earlierResult,
      (grammarTable dialect nonterminal).alternativesOf.1[earlier]? = some earlierExpression ∧
      Evaluates (grammarTable dialect) tokens earlierExpression input depth earlierResult ∧
      earlierResult.failed ≠ none

/-- The class declaration without a message pattern: the PEG reached it
only where the first alternative did not succeed, so that, the
negative premise's question answered, no reading with one derives. -/
theorem bridge_classDeclaration
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (factory : FirstAlternativeExcluded dialect tokens lower .classDeclaration)
    (found : (grammarTable dialect .classDeclaration).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (earlierFailed : EarlierFailed dialect tokens .classDeclaration input depth 1)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .classDeclaration (input.input tokens) (rest.input tokens)
      (.node .classDeclaration 1 (.ofReversed children .nil)) := by
  have derived := Evaluates.items_derive calls evaluated rfl light small (later := []) .done
  obtain ⟨first, firstResult, firstFound, firstEvaluated, firstFailed⟩ :=
    earlierFailed 0 (Nat.le_refl 0) Nat.one_pos
  refine .classDeclarationWithoutFactory ?_
    (factory first input depth firstResult firstFound firstEvaluated firstFailed)
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived

/-- The sequential slot section: the PEG reached it only where the
simultaneous form did not succeed. -/
theorem bridge_slotSection
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (simultaneous : FirstAlternativeExcluded dialect tokens lower .slotSection)
    (found : (grammarTable dialect .slotSection).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (earlierFailed : EarlierFailed dialect tokens .slotSection input depth 1)
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .slotSection (input.input tokens) (rest.input tokens)
      (.node .slotSection 1 (.ofReversed children .nil)) := by
  have derived := Evaluates.items_derive calls evaluated rfl light small (later := []) .done
  obtain ⟨first, firstResult, firstFound, firstEvaluated, firstFailed⟩ :=
    earlierFailed 0 (Nat.le_refl 0) Nat.one_pos
  refine .slotSectionSequential ?_
    (simultaneous first input depth firstResult firstFound firstEvaluated firstFailed)
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived

/-- An inheritance clause without a prefix: `!("outer" | "self" |
"super")` succeeded, so none of the three words begins it
(`beginsWithInheritancePrefix`). -/
theorem bridge_inheritanceClause
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (found : (grammarTable dialect .inheritanceClause).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .inheritanceClause (input.input tokens) (rest.input tokens)
      (.node .inheritanceClause 1 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl light small (later := []) .done
  refine .inheritanceClausePlain ?_ ?_
  · simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived
  · obtain ⟨_, _, _, first, _⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨innerFailed, _, _⟩ := Evaluates.notFollowedBy_success first rfl
    cases inputIs : input.input tokens with
    | nil => rfl
    | cons token after =>
      have rejects := choice_terminals_reject
        (terminals := [.word "outer", .word "self", .word "super"]) innerFailed inputIs
      simp only [List.mem_cons, List.mem_nil_iff, or_false, forall_eq_or_imp, forall_eq,
        Terminal.accepts] at rejects
      simp [beginsWithInheritancePrefix, rejects]

/-- A method: `[accessModifier]` takes an access modifier wherever one
stands first, so a method that took none begins with none. -/
theorem bridge_method
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (found : (grammarTable dialect .method).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .method (input.input tokens) (rest.input tokens)
      (.node .method 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs, _, _⟩ :=
    EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) light small
  rw [forestIs]
  simp only [PegExpression.itemsOfSequence, PegExpression.items, List.append_nil,
    List.cons_append, List.nil_append] at laterDerived
  rcases Evaluates.optional_success first rfl with present | ⟨absent, rfl, partRestIs, _⟩
  · obtain ⟨token, read, rfl⟩ := Evaluates.terminal_success present rfl
    exact .methodWithModifier (.terminal (readAt_matches read) laterDerived)
  · rw [partRestIs] at laterDerived
    refine .methodWithoutModifier laterDerived ?_
    cases inputIs : input.input tokens with
    | nil => rfl
    | cons token after =>
      have rejected := readAt_none_rejects (Evaluates.terminal_failure absent) inputIs
      simpa [beginsWithAccessModifier, Terminal.accepts] using rejected

/-- A lazy slot: `"lazy" [accessModifier]` takes an access modifier after
`lazy` wherever one stands, so a lazy slot that took none after `lazy`
has none there. -/
theorem bridge_lazySlot
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (found : (grammarTable dialect .lazySlot).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .lazySlot (input.input tokens) (rest.input tokens)
      (.node .lazySlot 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs, _, _⟩ :=
    EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) light small
  rw [forestIs]
  simp only [PegExpression.itemsOfSequence, PegExpression.items, List.append_nil,
    List.cons_append, List.nil_append] at laterDerived
  rcases EvaluatesChoice.cons_success (Evaluates.choice_success first rfl) rfl with
    lazyFirst | ⟨_, more⟩
  · obtain ⟨lazyChildren, lazyRest, lazyDepth, lazyEvaluated, optionalSequence⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success lazyFirst) rfl
    obtain ⟨lazyToken, lazyRead, rfl⟩ := Evaluates.terminal_success lazyEvaluated rfl
    obtain ⟨optionalChildren, optionalRest, optionalDepth, optionalEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success optionalSequence rfl
    obtain ⟨rfl, rfl, rfl⟩ := EvaluatesSequence.nil_success ended rfl
    obtain ⟨inputIs, accepted⟩ := readAt_some_whole (by decide) lazyRead
    rcases Evaluates.optional_success optionalEvaluated rfl with
      present | ⟨absent, rfl, optionalRestIs, _⟩
    · obtain ⟨modifier, modifierRead, rfl⟩ := Evaluates.terminal_success present rfl
      exact .lazySlotLazyFirst
        (.terminal (readAt_matches lazyRead) (.terminal (readAt_matches modifierRead) laterDerived))
    · rw [optionalRestIs] at laterDerived
      rw [inputIs]
      refine .lazySlotAlone (.terminal (.whole accepted) laterDerived) ?_
      cases afterIs : lazyRest.input tokens with
      | nil => rfl
      | cons token after =>
        have rejected := readAt_none_rejects (Evaluates.terminal_failure absent) afterIs
        simpa [beginsWithAccessModifier, Terminal.accepts] using rejected
  · rcases EvaluatesChoice.cons_success more rfl with modifierFirst | ⟨_, none⟩
    · obtain ⟨modifierChildren, modifierRest, modifierDepth, modifierEvaluated, lazySequence⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success modifierFirst) rfl
      obtain ⟨modifier, modifierRead, rfl⟩ := Evaluates.terminal_success modifierEvaluated rfl
      obtain ⟨lazyChildren, lazyRest, lazyDepth, lazyEvaluated, ended⟩ :=
        EvaluatesSequence.cons_success lazySequence rfl
      obtain ⟨lazyToken, lazyRead, rfl⟩ := Evaluates.terminal_success lazyEvaluated rfl
      obtain ⟨rfl, rfl, rfl⟩ := EvaluatesSequence.nil_success ended rfl
      exact .lazySlotModifierFirst
        (.terminal (readAt_matches modifierRead) (.terminal (readAt_matches lazyRead) laterDerived))
    · exact (EvaluatesChoice.nil_success none rfl).elim

/-- A slot definition: one that does not take an access modifier as its
own begins with none (`!accessModifier`). -/
theorem bridge_slotDefinition
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (found : (grammarTable dialect .slotDefinition).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .slotDefinition (input.input tokens) (rest.input tokens)
      (.node .slotDefinition 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs,
    partSmall, _⟩ :=
    EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) light small
  rw [forestIs]
  rcases EvaluatesChoice.cons_success (Evaluates.choice_success first rfl) rfl with
    withModifier | ⟨_, more⟩
  · have derived := Evaluates.items_derive calls withModifier rfl light partSmall laterDerived
    exact .slotDefinitionWithModifier
      (by simpa [PegExpression.items, PegExpression.itemsOfSequence, initializerOperator,
        PegExpression.itemsOfAlternatives] using derived)
  · rcases EvaluatesChoice.cons_success more rfl with withoutModifier | ⟨_, none⟩
    · have derived := Evaluates.items_derive calls withoutModifier rfl light partSmall
        laterDerived
      refine .slotDefinitionWithoutModifier
        (by simpa [PegExpression.items, PegExpression.itemsOfSequence, initializerOperator,
          PegExpression.itemsOfAlternatives] using derived) ?_
      obtain ⟨_, _, _, predicate, _⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success withoutModifier) rfl
      obtain ⟨modifierFailed, _, _⟩ := Evaluates.notFollowedBy_success predicate rfl
      cases inputIs : input.input tokens with
      | nil => rfl
      | cons token after =>
        have rejected := readAt_none_rejects (Evaluates.terminal_failure modifierFailed) inputIs
        simpa [beginsWithAccessModifier, Terminal.accepts] using rejected
    · exact (EvaluatesChoice.nil_success none rfl).elim

/-- What a success of a nonterminal standing on a lighter input must
give: the lookahead after `super`, whose tree is no child. -/
def LighterCallsDerive (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (lower : Lower) (dialect : Dialect) (weight : Nat) : Prop :=
  ∀ nonterminal input depth tree rest,
    weightAt tokens input < weight →
      EvaluatesNode table tokens nonterminal input depth (.success tree rest) →
        Derives lower dialect nonterminal (input.input tokens) (rest.input tokens) tree

/-- `super` and its type arguments, a message following
(`r[syntax.super]`): the lookahead `&message` succeeded after `super`, on
a lighter input. -/
theorem bridge_primarySuper
    (calls : CallsDerive (grammarTable dialect) tokens lower dialect weight size)
    (lighter : LighterCallsDerive (grammarTable dialect) tokens lower dialect weight)
    (found : (grammarTable dialect .primary).alternativesOf.1[5]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
      (.success children rest newDepth))
    (light : weightAt tokens input ≤ weight)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives lower dialect .primary (input.input tokens) (rest.input tokens)
      (.node .primary 5 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨superChildren, superRest, superDepth, superEvaluated, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated, ended⟩ :=
    EvaluatesSequence.cons_success more rfl
  obtain ⟨childrenIs, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
  obtain ⟨⟨_, _, _, messageEvaluated⟩, aheadEmpty, aheadAt⟩ :=
    Evaluates.followedBy_success (Evaluates.throwing_success aheadEvaluated rfl) rfl
  rw [aheadEmpty, List.nil_append, List.append_nil] at childrenIs
  rw [aheadAt] at restIs
  rw [childrenIs] at small ⊢
  rw [restIs]
  obtain ⟨messageTree, messageNode, _⟩ := Evaluates.nonterminal_success messageEvaluated rfl
  have strictly : weightAt tokens superRest < weightAt tokens input := by
    obtain ⟨_, inner⟩ := Evaluates.level_success superEvaluated rfl
    obtain ⟨_, wordRest, _, wordEvaluated, afterWord⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    obtain ⟨_, wordRead, _⟩ := Evaluates.terminal_success wordEvaluated rfl
    have afterLighter := EvaluatesSequence.lighter afterWord
    simp only [Result.LighterThan] at afterLighter
    have wordLighter := readAt_lighter wordRead
    omega
  have messageDerives := lighter .message superRest _ messageTree _
    (Nat.lt_of_lt_of_le strictly light) messageNode
  have derived := Evaluates.items_derive calls superEvaluated rfl light small
    (later := [.followedBy .message]) (.followedBy messageDerives .done)
  exact .primarySuper (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)

end Points

/-! ## The productions without a PEG point -/


/-- The alternatives at which the PEG decides by a predicate, a greedy
commitment or its order, which the relation states as a premise, or
whose items the relation groups otherwise: each has a bridge of its
own. -/
def pegPoint : Nonterminal → Nat → Bool
  | .compilationUnit, _ => true
  | .languageId, _ => true
  | .classDeclaration, 1 => true
  | .inheritanceClause, 1 => true
  | .slotSection, 1 => true
  | .slotDefinition, _ => true
  | .lazySlot, _ => true
  | .method, _ => true
  | .primary, 5 => true
  | .doubleBarSelector, _ => true
  | _, _ => false

set_option maxHeartbeats 4000000 in
/-- Every other alternative's erased items are its constructor's: a
derivation of them is a derivation of the nonterminal. -/
theorem derives_of_items {lower : Lower} {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative : Nat} {expression : PegExpression} {input rest : List GrammarToken}
    {children : DerivationForest}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (plain : pegPoint nonterminal alternative = false)
    (derived : DerivesItems lower dialect expression.items input rest children) :
    Derives lower dialect nonterminal input rest (.node nonterminal alternative children) := by
  cases nonterminal <;> simp only [pegPoint] at plain <;>
    simp only [grammarTable, PegExpression.alternativesOf] at found <;>
    (rcases alternative with _ | _ | _ | _ | _ | _ | _ | alternative) <;>
    simp at found plain <;> subst found <;> first | (constructor <;> exact derived) | skip
  case statements.succ.succ.zero =>
    cases derived
    exact .statementsNone
  case sendExpression.succ.zero =>
    refine .sendExpressionPrimary ?_
    cases derived with
    | symbol derives later =>
      refine .symbol derives ?_
      cases later with
      | choiceFirst chosen =>
        simp only [PegExpression.items, PegExpression.itemsOfSequence,
          List.singleton_append] at chosen
        have whole := DerivesItems.optionalPresent (items := []) chosen .done
        rwa [DerivationForest.append_nil] at whole
      | choiceLater chosen =>
        cases chosen with
        | choiceFirst chosen => exact .optionalAbsent chosen
        | choiceLater chosen => cases chosen

end FormalModel.Grammar
