import FormalModel.Grammar.FrameLoop

/-!
# What the PEG derives, the relation derives

The reference parser's soundness, up to the question asked at what the
run reaches (`FirstAlternativeExcluded`), which `Exclusion.lean`
answers: a success of the PEG's meaning (`Evaluates`,
`Semantics.lean`) is a derivation of the declarative relation
(`Derives`, `Derivation.lean`).

**Totality.** Under `Admits` every expression answers at every position
and depth (`Evaluates.total`, `EvaluatesNode.total`): the interpreter
computes an answer and `interpreter_sound` says it is the meaning's.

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
`false`, the greedy repetition's end is the lookahead's end. The class
declaration's and the slot section's second alternatives carry no
premise in the relation: their negative premise is the placement's
(`Placed`, decision 39), and the question that gives it,
`FirstAlternativeExcluded`, is asked where the PEG took the second
alternative, the first having failed or thrown any label: no reading
through the first nests within the limit from there.

**The run.** That question is asked only at the evaluations the run
reaches (`Visits`): a success's parts, the alternatives a choice took,
a lookahead's inside, and a nonterminal's own evaluation, so that a
position holds only the pieces of a split the run made and a depth only
one the run reached. `Evaluates.items_derive` carries the question
down the run (`AtVisited`) as it carries the derivation up.

**The induction.** `calls_derive` proves `CallsDerive` at every size, by
induction on the tree's weight: a child is a smaller tree.
`evaluatesNode_derives` and `parse_derived` follow, and
`parse_valid_of`, conditional on the question at what the run reaches,
which `Exclusion.lean` answers (`parse_sound`).

**The nesting bound and the placement.** One induction on the tree's
weight, `calls_kept`, says what holds of every success entered within
the limit: the run lays each node's children where the walks of
`nestingDepth` and `Placed` stand them (`NodeLaid`) -- at the depth the
run evaluated each at, inside the node's levels or beside them, and on
the input the run read it from (`Spread`, `ChildrenLaid`) -- so that a
fact that holds of every terminal and of every node whose children are
laid holds of the tree. The kernel checks that every alternative opens
its levels where `nestingWeight` counts them
(`grammarTable_nestingShapes`), and the expression's setter keywords and
the outer send's level are proved on their own. Two facts instantiate
it: nesting within the limit (`calls_shallow`, `parse_shallow`,
obligation (d)'s soundness half), and the placement (`calls_placed`,
`parse_placed`), each node with a negative premise standing where the
run took its second alternative, so that the question asked there is the
premise.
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
    ∃ result, Evaluates table tokens dialect expression input depth result :=
  ⟨_, (interpreter_sound table rank top tokens dialect admits).1 expression input
    (inputWeight (input.input tokens)) top depth rfl (BoundAbove.top admits.belowTop)⟩

/-- Under `Admits`, every nonterminal answers something at every position
and depth. -/
theorem EvaluatesNode.total (admits : Admits table rank top) (nonterminal : Nonterminal)
    (input : Position) (depth : Nat) :
    ∃ result, EvaluatesNode table tokens dialect nonterminal input depth result := by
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

theorem DerivationForest.ofReversed_toList :
    (children : List DerivationTree) → (built : DerivationForest) →
      (DerivationForest.ofReversed children built).toList = children.reverse ++ built.toList
  | [], _ => rfl
  | child :: earlier, built => by
    rw [DerivationForest.ofReversed, DerivationForest.ofReversed_toList earlier]
    simp [DerivationForest.toList]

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

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- A terminal the PEG reads at a position is one the relation matches
on the input there. -/
theorem readAt_matches {terminal : Terminal} {input rest : Position} {token : GrammarToken}
    (read : readAt dialect tokens terminal input = some (token, rest)) :
    Matches dialect terminal (input.input tokens) (rest.input tokens) token := by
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

/-- The terminal at a position whose input begins with a token. -/
theorem Position.next_of_input {position : Position} {token : GrammarToken}
    {after : List GrammarToken} (placed : position.input tokens = token :: after) :
    ∃ rest, position.next tokens = some (token, rest) ∧ rest.input tokens = after := by
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found] at placed
    cases placed
  | some pair =>
    obtain ⟨first, rest⟩ := pair
    have input := Position.next_input found
    rw [placed, List.cons.injEq] at input
    obtain ⟨rfl, same⟩ := input
    exact ⟨rest, rfl, same.symm⟩

/-- A terminal reads a token it accepts whole. -/
theorem Evaluates.terminal_accepts {terminal : Terminal} {position : Position} {depth : Nat}
    {token : GrammarToken} {after : List GrammarToken}
    (placed : position.input tokens = token :: after) (accepted : terminal.accepts token = true) :
    ∃ rest, Evaluates table tokens dialect (.terminal terminal) position depth
      (.success [.leaf token] rest depth) ∧ rest.input tokens = after := by
  obtain ⟨rest, found, restPlaced⟩ := Position.next_of_input placed
  exact ⟨rest, .terminal (by simp [readAt, found, accepted]), restPlaced⟩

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

theorem Evaluates.followedBy_success_depth {inner : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens dialect (.followedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    children = [] ∧ rest = input ∧ newDepth = depth := by
  cases evaluated with
  | followedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult <;> simp_all [followedByResult]

end Successes

/-! ## The evaluations a run reaches -/

/-- `Visits table tokens dialect expression input depth nonterminal position
reached`: the evaluation of `expression` at `input`, `depth` levels
deep, evaluates `nonterminal` at `position`, `reached` levels deep,
descending only into evaluations that succeed -- the parts of a
sequence, the alternative a choice took, the iterations a repetition
kept, the inside of an optional part, a lookahead `&x`, a throw, a join
and a level -- and into a nonterminal only through the alternative it
took. A nonterminal's own evaluation is reached whatever it answers.
The question the placement needs is asked only at what the accepted
run reaches (`FirstAlternativeExcluded`): a position the run reached
holds the pieces of a split the run made, and a depth the run
reached. -/
inductive Visits (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) :
    PegExpression → Position → Nat → Nonterminal → Position → Nat → Prop where
  | node {nonterminal : Nonterminal} {input : Position} {depth : Nat} :
      Visits table tokens dialect (.nonterminal nonterminal) input depth nonterminal input depth
  | inside {nonterminal : Nonterminal} {input rest : Position} {depth newDepth : Nat}
      {alternative : Nat} {expression : PegExpression} {children : List DerivationTree}
      {target : Nonterminal} {position : Position} {reached : Nat}
      (taken : EvaluatesNode table tokens dialect nonterminal input depth
        (.success (.node nonterminal alternative (.ofReversed children .nil)) rest))
      (found : (table nonterminal).alternativesOf.1[alternative]? = some expression)
      (evaluated : Evaluates table tokens dialect expression input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect expression input depth target position reached) :
      Visits table tokens dialect (.nonterminal nonterminal) input depth target position reached
  | sequenceHead {part : PegExpression} {later : List PegExpression} {input rest : Position}
      {depth newDepth : Nat} {children : List DerivationTree}
      {target : Nonterminal} {position : Position} {reached : Nat}
      (first : Evaluates table tokens dialect part input depth (.success children rest newDepth))
      (visits : Visits table tokens dialect part input depth target position reached) :
      Visits table tokens dialect (.sequence (part :: later)) input depth target position reached
  | sequenceTail {part : PegExpression} {later : List PegExpression} {input rest : Position}
      {depth newDepth : Nat} {children : List DerivationTree}
      {target : Nonterminal} {position : Position} {reached : Nat}
      (first : Evaluates table tokens dialect part input depth (.success children rest newDepth))
      (visits : Visits table tokens dialect (.sequence later) rest newDepth target
          position reached) :
      Visits table tokens dialect (.sequence (part :: later)) input depth target position reached
  | choiceFirst {alternative : PegExpression} {later : List PegExpression} {input rest : Position}
      {depth newDepth : Nat} {children : List DerivationTree}
      {target : Nonterminal} {position : Position} {reached : Nat}
      (first : Evaluates table tokens dialect alternative input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect alternative input depth target position reached) :
      Visits table tokens dialect (.choice (alternative :: later)) input depth target
          position reached
  | choiceNext {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {target : Nonterminal} {position : Position} {reached : Nat}
      (first : Evaluates table tokens dialect alternative input depth .failure)
      (visits : Visits table tokens dialect (.choice later) input depth target position reached) :
      Visits table tokens dialect (.choice (alternative :: later)) input depth target
          position reached
  | labeledFirst {alternative : PegExpression} {later : List PegExpression}
      {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
      {target : Nonterminal} {position : Position} {reached : Nat}
      (first : Evaluates table tokens dialect alternative input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect alternative input depth target position reached) :
      Visits table tokens dialect (.labeledChoice (alternative :: later)) input depth target
        position reached
  | labeledNext {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {result : Result} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (first : Evaluates table tokens dialect alternative input depth result)
      (notRead : result.failed ≠ none)
      (visits : Visits table tokens dialect (.labeledChoice later) input depth target
          position reached) :
      Visits table tokens dialect (.labeledChoice (alternative :: later)) input depth target
        position reached
  | starHead {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (first : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (consumed : weightAt tokens rest < weightAt tokens input)
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.star inner) input depth target position reached
  | starTail {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (first : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (consumed : weightAt tokens rest < weightAt tokens input)
      (visits : Visits table tokens dialect (.star inner) rest newDepth target position reached) :
      Visits table tokens dialect (.star inner) input depth target position reached
  | plusHead {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (first : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.plus inner) input depth target position reached
  | plusTail {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (first : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (consumed : weightAt tokens rest < weightAt tokens input)
      (visits : Visits table tokens dialect (.star inner) rest newDepth target position reached) :
      Visits table tokens dialect (.plus inner) input depth target position reached
  | optional {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (present : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.optional inner) input depth target position reached
  | followedBy {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (ahead : Evaluates table tokens dialect inner input depth (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.followedBy inner) input depth target position reached
  | throwing {inner : PegExpression} {rule : RefusalRule} {input rest : Position}
      {depth newDepth : Nat} {children : List DerivationTree} {target : Nonterminal}
      {position : Position} {reached : Nat}
      (evaluated : Evaluates table tokens dialect inner input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.throwing inner rule) input depth target position reached
  | touching {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (joined : beginsTouching tokens input = true)
      (evaluated : Evaluates table tokens dialect inner input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.touching inner) input depth target position reached
  | level {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (within : ¬ nestingLimit ≤ depth)
      (evaluated : Evaluates table tokens dialect inner input (depth + 1)
        (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input (depth + 1) target position reached) :
      Visits table tokens dialect (.level inner) input depth target position reached
  | opensLevel {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {target : Nonterminal} {position : Position}
      {reached : Nat}
      (evaluated : Evaluates table tokens dialect inner input depth
          (.success children rest newDepth))
      (visits : Visits table tokens dialect inner input depth target position reached) :
      Visits table tokens dialect (.opensLevel inner) input depth target position reached

/-- What holds at every evaluation `expression`'s run at `input`,
`depth` levels deep, reaches. -/
def AtVisited (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) (question : Nonterminal → Position → Nat → Prop)
    (expression : PegExpression)
    (input : Position) (depth : Nat) : Prop :=
  ∀ nonterminal position reached,
    Visits table tokens dialect expression input depth nonterminal position reached →
      question nonterminal position reached

/-! ## A success is a derivation of the erased items -/

section Erased

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {dialect : Dialect} {question : Nonterminal → Position → Nat → Prop}

/-- What a success of a nonterminal standing in a reading must give: a
derivation of the relation, for every call whose tree weighs less than
`size`, wherever `question` holds at every evaluation its run
reaches. -/
def CallsDerive (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) (question : Nonterminal → Position → Nat → Prop) (size : Nat) : Prop :=
  ∀ nonterminal input depth tree rest, tree.walkWeight < size →
      EvaluatesNode table tokens dialect nonterminal input depth (.success tree rest) →
        AtVisited table tokens dialect question (.nonterminal nonterminal) input depth →
          Derives dialect nonterminal (input.input tokens) (rest.input tokens) tree

variable {size : Nat}

mutual

/-- A success of an expression derives its erased items, its children
given last first the derivation's children, whatever items follow. -/
theorem Evaluates.items_derive
    (calls : CallsDerive table tokens dialect question size)
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens dialect expression input depth result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    DerivesItems dialect (expression.items ++ later) (input.input tokens) final
      (.ofReversed children tail) :=
  match evaluated with
  | .terminal read => by
    cases succeeded
    exact .terminal (readAt_matches read) after
  | .terminalFails _ => by cases succeeded
  | .nonterminal node => by
    obtain ⟨tree, isSuccess, isChildren⟩ := NodeResult.lift_success succeeded
    subst isChildren
    exact .symbol (calls _ _ _ _ _ (small tree (List.mem_singleton_self _))
      (isSuccess ▸ node) asked) after
  | .sequence sequenceEvaluated => by
    obtain ⟨found, same, derived⟩ :=
      EvaluatesSequence.items_derive calls sequenceEvaluated succeeded asked small after
    rw [List.append_nil] at same
    subst same
    exact derived
  | .choice choiceEvaluated => EvaluatesChoice.items_derive calls choiceEvaluated succeeded asked
      small after
  | .labeledChoice labeledEvaluated => EvaluatesLabeled.items_derive calls labeledEvaluated
      succeeded asked small after
  | .star starEvaluated => by
    obtain ⟨found, same, derived⟩ :=
      EvaluatesStar.items_derive calls starEvaluated succeeded asked small after
    rw [List.append_nil] at same
    subst same
    exact derived
  | .plusMore (children := firstChildren) first consumed more => by
    obtain ⟨found, same, derived⟩ := EvaluatesStar.items_derive calls more succeeded
      (fun _ _ _ visits => asked _ _ _ (.plusTail first consumed visits))
      small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl
      (fun _ _ _ visits => asked _ _ _ (.plusHead first visits))
      (fun child member => small child (List.mem_append_right _ member)) derived
    rw [DerivationForest.ofReversed_append]
    simpa only [PegExpression.items, List.append_assoc, List.singleton_append] using firstDerived
  | .plusOnce (inner := plusInner) first _ => by
    have firstDerived := Evaluates.items_derive calls first succeeded
      (fun _ _ _ visits => asked _ _ _ (.plusHead first visits)) small
      (later := .many plusInner.items :: later) (.manyDone after)
    simpa only [PegExpression.items, List.append_assoc, List.singleton_append] using firstDerived
  | .plusFails _ notRead => by
    subst succeeded
    cases notRead
  | .optional inner => by
    rcases optionalResult_success succeeded with isSuccess | ⟨_, isEmpty, isInput, _⟩
    · have present := Evaluates.items_derive calls inner isSuccess
        (fun _ _ _ visits => asked _ _ _ (.optional (isSuccess ▸ inner) visits)) small
        (later := [])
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
  | .throwing inner => by
    have isSuccess := throwingResult_success succeeded
    exact Evaluates.items_derive calls inner isSuccess
      (fun _ _ _ visits => asked _ _ _ (.throwing (isSuccess ▸ inner) visits)) small after
  | .touching joined inner =>
    .touching (beginsTouching_joined joined)
      (Evaluates.items_derive calls inner succeeded
        (fun _ _ _ visits => asked _ _ _ (.touching joined (succeeded ▸ inner) visits))
        small after)
  | .touchingFails _ => by cases succeeded
  | .levelTooDeep _ => by cases succeeded
  | .level within inner => by
    obtain ⟨_, isSuccess⟩ := levelResult_success succeeded
    exact Evaluates.items_derive calls inner isSuccess
      (fun _ _ _ visits => asked _ _ _ (.level within (isSuccess ▸ inner) visits)) small
      after
  | .opensLevel inner => by
    obtain ⟨_, isSuccess⟩ := opensLevelResult_success succeeded
    exact Evaluates.items_derive calls inner isSuccess
      (fun _ _ _ visits => asked _ _ _ (.opensLevel (isSuccess ▸ inner) visits)) small
      after
termination_by structural evaluated

/-- A sequence's success derives its parts' items one after another. -/
theorem EvaluatesSequence.items_derive
    (calls : CallsDerive table tokens dialect question size)
    {parts : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect parts input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.sequence parts) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    ∃ found, children = found ++ accumulated ∧
      DerivesItems dialect (PegExpression.itemsOfSequence parts ++ later)
        (input.input tokens) final (.ofReversed found tail) :=
  match evaluated with
  | .nil => by
    cases succeeded
    exact ⟨[], rfl, after⟩
  | .cons (children := firstChildren) first more => by
    obtain ⟨found, same, derived⟩ := EvaluatesSequence.items_derive calls more succeeded
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail first visits))
      small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl
      (fun _ _ _ visits => asked _ _ _ (.sequenceHead first visits))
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
theorem EvaluatesChoice.items_derive
    (calls : CallsDerive table tokens dialect question size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesChoice table tokens dialect alternatives input depth result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.choice alternatives) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    DerivesItems dialect
      (.choice (PegExpression.itemsOfAlternatives alternatives) :: later)
      (input.input tokens) final (.ofReversed children tail) :=
  match evaluated with
  | .nil => by cases succeeded
  | .failed firstFailed more =>
    .choiceLater (EvaluatesChoice.items_derive calls more succeeded
      (fun _ _ _ visits => asked _ _ _ (.choiceNext firstFailed visits)) small after)
  | .decided first _ =>
    .choiceFirst (Evaluates.items_derive calls first succeeded
      (fun _ _ _ visits => asked _ _ _ (.choiceFirst (succeeded ▸ first) visits)) small
      after)
termination_by structural evaluated

/-- A labeled choice's success derives one of its alternatives' items. -/
theorem EvaluatesLabeled.items_derive
    (calls : CallsDerive table tokens dialect question size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {pending : Option RefusalRule} {children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesLabeled table tokens dialect alternatives input depth pending result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.labeledChoice alternatives) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    DerivesItems dialect
      (.choice (PegExpression.itemsOfAlternatives alternatives) :: later)
      (input.input tokens) final (.ofReversed children tail) :=
  match evaluated with
  | .nil => (labeledEnd_not_success succeeded).elim
  | .failed firstFailed more =>
    .choiceLater (EvaluatesLabeled.items_derive calls more succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstFailed (by simp [Result.failed])
        visits)) small after)
  | .thrown firstThrown more =>
    .choiceLater (EvaluatesLabeled.items_derive calls more succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstThrown (by simp [Result.failed])
        visits)) small after)
  | .succeeded first =>
    .choiceFirst (Evaluates.items_derive calls first succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledFirst first visits)) small after)
termination_by structural evaluated

/-- A repetition's success derives its expression's items any number of
times. -/
theorem EvaluatesStar.items_derive
    (calls : CallsDerive table tokens dialect question size)
    {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.star inner) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size)
    {later : List Item} {final : List GrammarToken} {tail : DerivationForest}
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    ∃ found, children = found ++ accumulated ∧
      DerivesItems dialect (.many inner.items :: later) (input.input tokens) final
        (.ofReversed found tail) :=
  match evaluated with
  | .more (children := firstChildren) first consumed again => by
    obtain ⟨found, same, derived⟩ := EvaluatesStar.items_derive calls again succeeded
      (fun _ _ _ visits => asked _ _ _ (.starTail first consumed visits))
      small after
    subst same
    have firstDerived := Evaluates.items_derive calls first rfl
      (fun _ _ _ visits => asked _ _ _ (.starHead first consumed visits))
      (fun child member => small child (List.mem_append_right _ (List.mem_append_left _ member)))
      derived
    refine ⟨found ++ firstChildren, by simp only [List.append_assoc], ?_⟩
    rw [DerivationForest.ofReversed_append]
    exact .manyMore firstDerived
  | .unconsumed _ _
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
    (evaluated : Evaluates table tokens dialect (.sequence parts) input depth
      (.success children rest newDepth)) :
    EvaluatesSequence table tokens dialect parts input depth []
        (.success children rest newDepth) := by
  cases evaluated with
  | sequence evaluated => exact evaluated

theorem EvaluatesSequence.cons_success {part : PegExpression} {later : List PegExpression}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect (part :: later) input depth
        accumulated result)
    (succeeded : result = .success children rest newDepth) :
    ∃ partChildren partRest partDepth,
      Evaluates table tokens dialect part input depth (.success partChildren partRest partDepth) ∧
      EvaluatesSequence table tokens dialect later partRest partDepth (partChildren ++ accumulated)
        (.success children rest newDepth) := by
  cases evaluated with
  | cons first more => subst succeeded; exact ⟨_, _, _, first, more⟩
  | stops _ notRead => subst succeeded; cases notRead

theorem EvaluatesSequence.nil_success {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect [] input depth accumulated result)
    (succeeded : result = .success children rest newDepth) :
    children = accumulated ∧ rest = input ∧ newDepth = depth := by
  cases evaluated with
  | nil => cases succeeded; exact ⟨rfl, rfl, rfl⟩

theorem Evaluates.optional_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.optional inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens dialect inner input depth (.success children rest newDepth) ∨
      (Evaluates table tokens dialect inner input depth .failure ∧ children = [] ∧ rest = input ∧
        newDepth = depth) := by
  cases evaluated with
  | optional innerEvaluated =>
    rcases optionalResult_success succeeded with isSuccess | ⟨isFailure, rfl, rfl, rfl⟩
    · exact .inl (isSuccess ▸ innerEvaluated)
    · exact .inr ⟨isFailure ▸ innerEvaluated, rfl, rfl, rfl⟩

theorem Evaluates.notFollowedBy_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.notFollowedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens dialect inner input depth .failure ∧ children = [] ∧ rest = input := by
  cases evaluated with
  | notFollowedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | failure =>
      simp only [notFollowedByResult, Result.success.injEq] at succeeded
      exact ⟨innerEvaluated, succeeded.1.symm, succeeded.2.1.symm⟩
    | success => cases succeeded
    | thrown => cases succeeded

theorem Evaluates.notFollowedBy_success_depth {inner : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens dialect (.notFollowedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    children = [] ∧ rest = input ∧ newDepth = depth := by
  cases evaluated with
  | notFollowedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult <;> simp_all [notFollowedByResult]

theorem Evaluates.followedBy_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.followedBy inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    (∃ innerChildren innerRest innerDepth,
      Evaluates table tokens dialect inner input depth
          (.success innerChildren innerRest innerDepth)) ∧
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
    (evaluated : Evaluates table tokens dialect (.throwing inner rule) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens dialect inner input depth (.success children rest newDepth) := by
  cases evaluated with
  | throwing innerEvaluated => exact throwingResult_success succeeded ▸ innerEvaluated

theorem Evaluates.level_success {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.level inner) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ innerDepth,
      Evaluates table tokens dialect inner input (depth + 1)
          (.success children rest innerDepth) := by
  cases evaluated with
  | levelTooDeep => cases succeeded
  | level _ innerEvaluated =>
    obtain ⟨innerDepth, isSuccess⟩ := levelResult_success succeeded
    exact ⟨innerDepth, isSuccess ▸ innerEvaluated⟩

theorem Evaluates.choice_success {alternatives : List PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.choice alternatives) input depth result)
    (succeeded : result = .success children rest newDepth) :
    EvaluatesChoice table tokens dialect alternatives input depth
        (.success children rest newDepth) := by
  cases evaluated with
  | choice evaluated => exact succeeded ▸ evaluated

theorem EvaluatesChoice.cons_success {first : PegExpression} {later : List PegExpression}
    {result : Result}
    (evaluated : EvaluatesChoice table tokens dialect (first :: later) input depth result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens dialect first input depth (.success children rest newDepth) ∨
      (Evaluates table tokens dialect first input depth .failure ∧
        EvaluatesChoice table tokens dialect later input depth
            (.success children rest newDepth)) := by
  cases evaluated with
  | failed firstFailed more => exact .inr ⟨firstFailed, succeeded ▸ more⟩
  | decided firstDecided _ => exact .inl (succeeded ▸ firstDecided)

/-- A choice that does not fail answers what one of its alternatives
answers. -/
theorem EvaluatesChoice.decided_member :
    {alternatives : List PegExpression} → {input : Position} → {depth : Nat} → {result : Result} →
    EvaluatesChoice table tokens dialect alternatives input depth result → result ≠ .failure →
      ∃ alternative ∈ alternatives, Evaluates table tokens dialect alternative input depth result
  | _, _, _, _, .nil, notFailed => absurd rfl notFailed
  | _, _, _, _, .failed _ more, notFailed => by
    obtain ⟨alternative, member, evaluated⟩ := EvaluatesChoice.decided_member more notFailed
    exact ⟨alternative, .tail _ member, evaluated⟩
  | _, _, _, _, .decided first _, _ => ⟨_, .head _, first⟩

theorem EvaluatesChoice.nil_success {result : Result}
    (evaluated : EvaluatesChoice table tokens dialect [] input depth result)
    (succeeded : result = .success children rest newDepth) : False := by
  cases evaluated with
  | nil => cases succeeded

theorem Evaluates.terminal_success {terminal : Terminal} {result : Result}
    (evaluated : Evaluates table tokens dialect (.terminal terminal) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ token, readAt dialect tokens terminal input = some (token, rest) ∧
        children = [.leaf token] := by
  cases evaluated with
  | terminal read => cases succeeded; exact ⟨_, read, rfl⟩
  | terminalFails => cases succeeded

theorem Evaluates.nonterminal_success {nonterminal : Nonterminal} {result : Result}
    (evaluated : Evaluates table tokens dialect (.nonterminal nonterminal) input depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ tree, EvaluatesNode table tokens dialect nonterminal input depth (.success tree rest) ∧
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
    (evaluated : EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled start
      pending input depth result)
    (succeeded : result = .success tree rest) :
    ∃ alternative expression alternativeChildren alternativeDepth,
      start ≤ alternative ∧ alternatives[alternative]? = some expression ∧
      Evaluates table tokens dialect expression input depth
        (.success alternativeChildren rest alternativeDepth) ∧
      tree = .node nonterminal alternative (.ofReversed alternativeChildren .nil) ∧
      ∀ earlier, start ≤ earlier → earlier < alternative →
        ∃ earlierExpression earlierResult, alternatives[earlier]? = some earlierExpression ∧
          Evaluates table tokens dialect earlierExpression input depth earlierResult ∧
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
    {after : List GrammarToken} (unread : readAt dialect tokens terminal input = none)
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
    (read : readAt dialect tokens terminal input = some (token, rest)) :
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
    EvaluatesChoice table tokens dialect alternatives input depth result → result = .failure →
    ∀ alternative ∈ alternatives, Evaluates table tokens dialect alternative input depth .failure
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
    (evaluated : Evaluates table tokens dialect (.terminal terminal) input depth .failure) :
    readAt dialect tokens terminal input = none := by
  cases evaluated with
  | terminalFails unread => exact unread

/-- A choice of terminals none of which stands at the position fails on
the token there, if any. -/
theorem choice_terminals_reject {terminals : List Terminal} {token : GrammarToken}
    {after : List GrammarToken}
    (evaluated : Evaluates table tokens dialect (.choice (terminals.map .terminal)) input
        depth .failure)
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

variable {tokens : Array GrammarToken} {dialect : Dialect}
  {question : Nonterminal → Position → Nat → Prop} {table : Nonterminal → PegExpression}
  {size : Nat}

/-- A sequence's success, its first part apart: the first part's
success, and the erased items of the parts after it derived from where
it stopped. -/
theorem EvaluatesSequence.split_first (calls : CallsDerive table tokens dialect question size)
    {part : PegExpression} {later : List PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : EvaluatesSequence table tokens dialect (part :: later) input depth []
      (.success children rest newDepth))
    (asked : AtVisited table tokens dialect question (.sequence (part :: later)) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    ∃ partChildren partRest partDepth laterForest,
      Evaluates table tokens dialect part input depth (.success partChildren partRest partDepth) ∧
      DerivesItems dialect (PegExpression.itemsOfSequence later)
        (partRest.input tokens) (rest.input tokens) laterForest ∧
      DerivationForest.ofReversed children .nil =
        DerivationForest.ofReversed partChildren laterForest ∧
      (∀ child ∈ partChildren, child.walkWeight < size) ∧
      AtVisited table tokens dialect question part input depth := by
  obtain ⟨partChildren, partRest, partDepth, first, more⟩ :=
    EvaluatesSequence.cons_success evaluated rfl
  obtain ⟨found, same, derived⟩ := EvaluatesSequence.items_derive calls more rfl
    (fun _ _ _ visits => asked _ _ _ (.sequenceTail first visits))
    small (later := []) .done
  rw [List.append_nil] at derived
  subst same
  refine ⟨partChildren, partRest, partDepth, _, first, derived, ?_, ?_,
    fun _ _ _ visits => asked _ _ _ (.sequenceHead first visits)⟩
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
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result)
    (succeeded : result = .success children rest newDepth) :
    Evaluates table tokens dialect inner rest newDepth .failure ∨
      ∃ innerChildren innerRest innerDepth,
        Evaluates table tokens dialect inner rest newDepth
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
    (evaluated : EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled start
      pending input depth result)
    (plainChoice : labeled = false)
    (failed : result = .failure) :
    ∀ alternative, start ≤ alternative → ∀ expression,
      alternatives[alternative]? = some expression →
        Evaluates table tokens dialect expression input depth .failure :=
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

/-! ## Inverting a failure -/

section FailureInversion

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {input : Position} {depth : Nat}

theorem Evaluates.sequence_failure {parts : List PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.sequence parts) input depth result)
    (failed : result = .failure) :
    EvaluatesSequence table tokens dialect parts input depth [] .failure := by
  cases evaluated with
  | sequence evaluated => exact failed ▸ evaluated

theorem EvaluatesSequence.cons_failure {part : PegExpression} {later : List PegExpression}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect (part :: later) input depth
        accumulated result)
    (failed : result = .failure) :
    Evaluates table tokens dialect part input depth .failure ∨
      ∃ partChildren partRest partDepth,
        Evaluates table tokens dialect part input depth (.success partChildren partRest partDepth) ∧
        EvaluatesSequence table tokens dialect later partRest partDepth
          (partChildren ++ accumulated) .failure := by
  cases evaluated with
  | cons first more => exact .inr ⟨_, _, _, first, failed ▸ more⟩
  | stops first _ => exact .inl (failed ▸ first)

theorem EvaluatesSequence.nil_failure {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect [] input depth accumulated result)
    (failed : result = .failure) : False := by
  cases evaluated with
  | nil => cases failed

theorem Evaluates.optional_failure {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.optional inner) input depth result)
    (failed : result = .failure) : False := by
  cases evaluated with
  | optional innerEvaluated =>
    rename_i innerResult
    cases innerResult <;> simp [optionalResult] at failed

theorem Evaluates.notFollowedBy_failure {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.notFollowedBy inner) input depth result)
    (failed : result = .failure) :
    ∃ innerChildren innerRest innerDepth,
      Evaluates table tokens dialect inner input depth
          (.success innerChildren innerRest innerDepth) := by
  cases evaluated with
  | notFollowedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | success => exact ⟨_, _, _, innerEvaluated⟩
    | failure => simp [notFollowedByResult] at failed
    | thrown => simp [notFollowedByResult] at failed

theorem Evaluates.followedBy_failure {inner : PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.followedBy inner) input depth result)
    (failed : result = .failure) :
    Evaluates table tokens dialect inner input depth .failure := by
  cases evaluated with
  | followedBy innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | success => simp [followedByResult] at failed
    | failure => exact innerEvaluated
    | thrown => simp [followedByResult] at failed

theorem Evaluates.choice_failure {alternatives : List PegExpression} {result : Result}
    (evaluated : Evaluates table tokens dialect (.choice alternatives) input depth result)
    (failed : result = .failure) :
    ∀ alternative ∈ alternatives,
        Evaluates table tokens dialect alternative input depth .failure := by
  cases evaluated with
  | choice evaluated => exact EvaluatesChoice.failure_each evaluated failed

/-- A sequence's first part whose success is known: the sequence goes
on with the rest from where it left. -/
theorem EvaluatesSequence.cons_known {part : PegExpression} {later : List PegExpression}
    {partRest : Position} {partDepth : Nat} {accumulated partChildren : List DerivationTree}
    {result : Result}
    (known : Evaluates table tokens dialect part input depth
        (.success partChildren partRest partDepth))
    (evaluated : EvaluatesSequence table tokens dialect (part :: later) input depth
        accumulated result) :
    EvaluatesSequence table tokens dialect later partRest partDepth (partChildren ++ accumulated)
      result := by
  cases evaluated with
  | cons first more =>
    cases Evaluates.deterministic first known
    exact more
  | stops first notRead =>
    cases Evaluates.deterministic first known
    simp [Result.failed] at notRead

end FailureInversion

/-! ## The PEG points -/

/-- The negative premise's hypotheses at one evaluation of
`nonterminal`, at `input`, `depth` levels deep: its first alternative
did not succeed there -- it failed, or threw any label, the nesting
limit's among them -- and its second succeeded. -/
def SecondTaken (dialect : Dialect) (tokens : Array GrammarToken)
    (nonterminal : Nonterminal) (input : Position) (depth : Nat) : Prop :=
  ∃ first second result secondChildren secondRest secondDepth,
    (grammarTable dialect nonterminal).alternativesOf.1[0]? = some first ∧
    Evaluates (grammarTable dialect) tokens dialect first input depth result ∧
    result.failed ≠ none ∧
    (grammarTable dialect nonterminal).alternativesOf.1[1]? = some second ∧
    Evaluates (grammarTable dialect) tokens dialect second input depth
      (.success secondChildren secondRest secondDepth)

/-- The question asked at every evaluation of the class declaration and
the slot section an accepted run reaches (decision 39): where the PEG
took the second alternative there (`SecondTaken`), no reading through
the first nests within the limit from `depth` -- every one `readings`
has from there nests beyond it, the negative premise `Placed` asks of
the node (`FirstAlternativeTooDeep`). Asked only where the second
alternative succeeds: where the first throws at a greedy tail --
`class A = x = (y) () : z` throws under the class side although a
factory's prefix derives -- the second throws too, and the PEG takes
neither. It rests on the first alternative's completeness under the
follow its seed allows (`seedShapes`; `Exclusion.lean`,
`firstAlternativeExcluded_of`), and asks nothing of the run around the
evaluation; a reading beyond the limit it need not exclude, since the
premise does not ask that of the node. -/
def FirstAlternativeExcluded (dialect : Dialect) (tokens : Array GrammarToken)
    (readings : Readings) (nonterminal : Nonterminal) (input : Position) (depth : Nat) : Prop :=
  hasNegativePremise nonterminal 1 = true →
    SecondTaken dialect tokens nonterminal input depth →
      FirstAlternativeTooDeep readings dialect nonterminal depth (input.input tokens)

section Points

variable {tokens : Array GrammarToken} {dialect : Dialect} {size : Nat}
  {question : Nonterminal → Position → Nat → Prop}
  {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
  {expression : PegExpression}

/-- The class declaration without a message pattern: its items, the
negative premise being `Valid`'s (`Placed`). -/
theorem bridge_classDeclaration
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .classDeclaration).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .classDeclaration (input.input tokens) (rest.input tokens)
      (.node .classDeclaration 1 (.ofReversed children .nil)) := by
  cases dialect
  · have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
    refine .classDeclarationWithoutFactory ?_
    simp only [grammarTable, PegExpression.alternativesOf] at found
    simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived
  · simp [grammarTable, PegExpression.alternativesOf] at found

/-- The sequential slot section: its items, the negative premise being
`Valid`'s (`Placed`). -/
theorem bridge_slotSection
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .slotSection).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .slotSection (input.input tokens) (rest.input tokens)
      (.node .slotSection 1 (.ofReversed children .nil)) := by
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .slotSectionSequential ?_
  cases dialect <;>
  · simp only [grammarTable, PegExpression.alternativesOf] at found
    simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived

/-- An inheritance clause without a prefix: `!("outer" | "self" |
"super")` succeeded, so none of the three words begins it
(`beginsWithInheritancePrefix`). -/
theorem bridge_inheritanceClause
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .inheritanceClause).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .inheritanceClause (input.input tokens) (rest.input tokens)
      (.node .inheritanceClause 1 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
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

/-- A NewspeakNext class's factory pattern: `!"extends"` succeeded, so
`extends` does not begin it (`beginsWithExtends`). -/
theorem bridge_classFactory
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .classFactory).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .classFactory (input.input tokens) (rest.input tokens)
      (.node .classFactory 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .classFactory ?_ ?_
  · simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived
  · obtain ⟨_, _, _, first, _⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨innerFailed, _, _⟩ := Evaluates.notFollowedBy_success first rfl
    cases inputIs : input.input tokens with
    | nil => rfl
    | cons token after =>
      have rejects := readAt_none_rejects (Evaluates.terminal_failure innerFailed) inputIs
      simp only [Terminal.accepts] at rejects
      simp [beginsWithExtends, rejects]

/-- A method: `[accessModifier]` takes an access modifier wherever one
stands first, so a method that took none begins with none. -/
theorem bridge_method
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .method).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .method (input.input tokens) (rest.input tokens)
      (.node .method 0 (.ofReversed children .nil)) := by
  cases dialect <;>
  simp only [grammarTable, PegExpression.alternativesOf] at found <;>
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found <;>
  subst found <;>
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs, _,
    _⟩ := EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) asked
      small <;>
  rw [forestIs] <;>
  simp only [PegExpression.itemsOfSequence, PegExpression.items, List.append_nil,
    List.cons_append, List.nil_append] at laterDerived <;>
  rcases Evaluates.optional_success first rfl with present | ⟨absent, rfl, partRestIs, _⟩
  rotate_left 2
  · obtain ⟨token, read, rfl⟩ := Evaluates.terminal_success present rfl
    exact .methodWithModifierNext (.terminal (readAt_matches read) laterDerived)
  · rw [partRestIs] at laterDerived
    refine .methodWithoutModifierNext laterDerived ?_
    cases inputIs : input.input tokens with
    | nil => rfl
    | cons token after =>
      have rejected := readAt_none_rejects (Evaluates.terminal_failure absent) inputIs
      simpa [beginsWithAccessModifier, Terminal.accepts] using rejected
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
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .lazySlot).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .lazySlot (input.input tokens) (rest.input tokens)
      (.node .lazySlot 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs, _,
    _⟩ := EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) asked
      small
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
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .slotDefinition).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .slotDefinition (input.input tokens) (rest.input tokens)
      (.node .slotDefinition 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  obtain ⟨partChildren, partRest, partDepth, laterForest, first, laterDerived, forestIs,
    partSmall, partAsked⟩ :=
    EvaluatesSequence.split_first calls (Evaluates.sequence_success evaluated) asked small
  rw [forestIs]
  rcases EvaluatesChoice.cons_success (Evaluates.choice_success first rfl) rfl with
    withModifier | ⟨modifierFirstFailed, more⟩
  · have derived := Evaluates.items_derive calls withModifier rfl
      (fun _ _ _ visits => partAsked _ _ _ (.choiceFirst withModifier visits)) partSmall
      laterDerived
    exact .slotDefinitionWithModifier
      (by simpa [PegExpression.items, PegExpression.itemsOfSequence, initializerOperator,
        PegExpression.itemsOfAlternatives] using derived)
  · rcases EvaluatesChoice.cons_success more rfl with withoutModifier | ⟨_, none⟩
    · have derived := Evaluates.items_derive calls withoutModifier rfl
        (fun _ _ _ visits => partAsked _ _ _
          (.choiceNext modifierFirstFailed (.choiceFirst withoutModifier visits)))
        partSmall laterDerived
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

/-- A nonterminal that fails as an expression fails as a node. -/
theorem Evaluates.nonterminal_failure {nonterminal : Nonterminal} {result : Result}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.nonterminal nonterminal) input
      depth result)
    (failed : result = .failure) :
    EvaluatesNode (grammarTable dialect) tokens dialect nonterminal input depth .failure := by
  cases evaluated with
  | nonterminal node =>
    rename_i nodeResult
    cases nodeResult <;> cases failed
    exact node

/-- A special token's success reads one token. -/
theorem specialToken_success_reads {tree : DerivationTree}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect .specialToken input depth
      (.success tree rest)) :
    weightAt tokens rest < weightAt tokens input := by
  obtain ⟨alternative, expression, alternativeChildren, alternativeDepth, _, found,
    alternativeEvaluated, _, _⟩ := EvaluatesAlternatives.success_alternative evaluated rfl
  simp only [grammarTable, PegExpression.alternativesOf] at found
  rcases alternative with _ | _ | _ | _ | _ | _ | alternative <;>
    simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq,
      List.getElem?_nil, reduceCtorEq] at found <;>
    subst found <;>
    obtain ⟨_, read, _⟩ := Evaluates.terminal_success alternativeEvaluated rfl <;>
    exact readAt_lighter read

/-- A special token's failure: the token there is none. -/
theorem specialToken_failure_rejects {token : GrammarToken} {after : List GrammarToken}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect .specialToken input
        depth .failure)
    (atInput : input.input tokens = token :: after) :
    TokenCondition.isSpecialToken token = false := by
  have each := EvaluatesAlternatives.failure_plain evaluated
    (by simp [grammarTable, PegExpression.alternativesOf]) rfl
  simp only [grammarTable, PegExpression.alternativesOf] at each
  have reject := fun (index : Nat) (terminal : Terminal) found =>
    readAt_none_rejects (Evaluates.terminal_failure
      (each index (Nat.zero_le _) (.terminal terminal) found)) atInput
  have first := reject 0 _ rfl
  have second := reject 1 _ rfl
  have third := reject 2 _ rfl
  have fourth := reject 3 _ rfl
  have fifth := reject 4 _ rfl
  have sixth := reject 5 _ rfl
  simp only [Terminal.accepts] at first second third fourth fifth sixth
  simp_all [TokenCondition.isSpecialToken]

/-- `~ specialToken` failing: no special token stands joined there. -/
theorem joinedSpecialToken_failure {token : GrammarToken} {after : List GrammarToken}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.touching (.rule .specialToken))
      input depth .failure)
    (atInput : input.input tokens = token :: after) :
    (token.joined && TokenCondition.isSpecialToken token) = false := by
  cases evaluated with
  | touchingFails apart =>
    cases nextIs : input.next tokens with
    | none =>
      have empty := Position.next_none nextIs
      rw [atInput] at empty
      cases empty
    | some pair =>
      obtain ⟨found, foundRest⟩ := pair
      have nextInput := Position.next_input nextIs
      rw [atInput] at nextInput
      simp only [List.cons.injEq] at nextInput
      obtain ⟨rfl, _⟩ := nextInput
      simp only [beginsTouching, nextIs] at apart
      simp [apart]
  | touching _ inner =>
    have rejected := specialToken_failure_rejects (Evaluates.nonterminal_failure inner rfl) atInput
    simp [rejected]

/-- `~ specialToken` succeeding reads a token. -/
theorem joinedSpecialToken_success_reads {innerChildren : List DerivationTree}
    {innerRest : Position} {innerDepth : Nat}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.touching (.rule .specialToken))
      input depth (.success innerChildren innerRest innerDepth)) :
    weightAt tokens innerRest < weightAt tokens input := by
  cases evaluated with
  | touching _ inner =>
    obtain ⟨_, node, _⟩ := Evaluates.nonterminal_success inner rfl
    exact specialToken_success_reads node

/-- A `||` selector: the repetition of joined special tokens stopped
where none stands joined. -/
theorem bridge_doubleBarSelector
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .doubleBarSelector).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .doubleBarSelector (input.input tokens) (rest.input tokens)
      (.node .doubleBarSelector 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .doubleBarSelector
    (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived) ?_
  obtain ⟨_, _, _, _, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨_, _, _, starEvaluated, ended⟩ := EvaluatesSequence.cons_success more rfl
  obtain ⟨_, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
  subst restIs
  cases starEvaluated with
  | star starred =>
    rcases EvaluatesStar.ends starred rfl with stopped | ⟨_, _, _, unconsumed, notLighter⟩
    · cases inputIs : Position.input tokens _ with
      | nil => rfl
      | cons token after =>
        simpa [beginsWithJoinedSpecialToken] using joinedSpecialToken_failure stopped inputIs
    · exact absurd (joinedSpecialToken_success_reads unconsumed) notLighter

/-- A token the PEG read as a terminal never split: the input begins
with it, and the terminal accepts it. -/
theorem Evaluates.terminal_whole {terminal : Terminal} {innerChildren : List DerivationTree}
    {innerRest : Position} {innerDepth : Nat}
    (unsplit : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.terminal terminal) input depth
      (.success innerChildren innerRest innerDepth)) :
    ∃ token, input.input tokens = token :: innerRest.input tokens ∧
      terminal.accepts token = true := by
  obtain ⟨token, read, _⟩ := Evaluates.terminal_success evaluated rfl
  exact ⟨token, readAt_some_whole unsplit read⟩

/-- `~ specialToken` succeeding reads one special token joined to the
token before it. -/
theorem joinedSpecialToken_success_token {innerChildren : List DerivationTree}
    {innerRest : Position} {innerDepth : Nat}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.touching (.rule .specialToken))
      input depth (.success innerChildren innerRest innerDepth)) :
    ∃ token, input.input tokens = token :: innerRest.input tokens ∧
      (token.joined && TokenCondition.isSpecialToken token) = true := by
  cases evaluated with
  | touching joined inner =>
    obtain ⟨_, node, _⟩ := Evaluates.nonterminal_success inner rfl
    obtain ⟨alternative, expression, _, _, _, found, alternativeEvaluated, _, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    have joinedInput := beginsTouching_joined joined
    simp only [grammarTable, PegExpression.alternativesOf] at found
    rcases alternative with _ | _ | _ | _ | _ | _ | alternative <;>
      simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq,
        List.getElem?_nil, reduceCtorEq] at found <;>
      subst found <;>
      obtain ⟨token, inputIs, accepted⟩ :=
        Evaluates.terminal_whole (by decide) alternativeEvaluated <;>
      rw [inputIs] at joinedInput <;>
      exact ⟨token, inputIs, by simp_all [beginsJoined, Terminal.accepts,
        TokenCondition.isSpecialToken, TokenCondition.isSelectorButNotMinus]⟩

/-- The repetition of joined special tokens ends where they do. -/
theorem EvaluatesStar.joinedSpecialTokens_rest {inner : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {accumulated children : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar (grammarTable dialect) tokens dialect inner input depth
        accumulated result)
    (isJoined : inner = .touching (.rule .specialToken))
    (succeeded : result = .success children rest newDepth) :
    rest.input tokens = afterJoinedSpecialTokens (input.input tokens) :=
  match evaluated with
  | .more first _ again =>
    have later := EvaluatesStar.joinedSpecialTokens_rest again isJoined succeeded
    by
      subst isJoined
      obtain ⟨token, inputIs, special⟩ := joinedSpecialToken_success_token first
      rw [later, inputIs]
      simp [afterJoinedSpecialTokens, special]
  | .unconsumed first notConsumed => by
    subst isJoined
    exact absurd (joinedSpecialToken_success_reads first) notConsumed
  | .fails first => by
    subst isJoined
    injection succeeded with _ restIs _
    rw [← restIs]
    cases inputIs : Position.input tokens _ with
    | nil => simp [afterJoinedSpecialTokens]
    | cons token after =>
      have notSpecial := joinedSpecialToken_failure first inputIs
      simp [afterJoinedSpecialTokens, notSpecial]
  | .throws _ => by cases succeeded
termination_by structural evaluated

/-- An operand begins where `operandBegins` succeeds. -/
theorem operandBegins_success {children : List DerivationTree} {rest : Position}
    {newDepth : Nat}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect operandBegins input depth
      (.success children rest newDepth)) :
    beginsWithOperand (input.input tokens) = true := by
  obtain ⟨alternative, member, alternativeEvaluated⟩ :=
    EvaluatesChoice.decided_member (Evaluates.choice_success evaluated rfl) nofun
  simp only [List.mem_cons, List.not_mem_nil, or_false] at member
  rcases member with rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl | rfl
  case inr.inr.inr.inr.inr.inr.inr.inr.inr.inr =>
    obtain ⟨_, minusRest, _, minusEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
    obtain ⟨_, _, _, numberEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
    obtain ⟨minus, inputIs, minusAccepted⟩ := Evaluates.terminal_whole (by decide) minusEvaluated
    cases numberEvaluated with
    | touching joined numberRead =>
      obtain ⟨number, restIs, numberAccepted⟩ := Evaluates.terminal_whole (by decide) numberRead
      have joinedInput := beginsTouching_joined joined
      rw [restIs] at joinedInput
      rw [inputIs, restIs]
      simp_all [beginsWithOperand, beginsJoined, Terminal.accepts]
  all_goals
    obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) alternativeEvaluated
    rw [inputIs]
    simp_all [beginsWithOperand, Terminal.accepts]

/-- A message begins where `messageBegins` succeeds. -/
theorem messageBegins_success {children : List DerivationTree} {rest : Position}
    {newDepth : Nat}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect messageBegins input depth
      (.success children rest newDepth)) :
    beginsWithMessage (input.input tokens) = true := by
  obtain ⟨_, operatorRest, _, operatorEvaluated, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨_, _, _, choiceEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
  have afterOperator : beginsWithMessageAfterOperator (operatorRest.input tokens) = true := by
    obtain ⟨alternative, member, alternativeEvaluated⟩ :=
      EvaluatesChoice.decided_member (Evaluates.choice_success choiceEvaluated rfl) nofun
    simp only [List.mem_cons, List.not_mem_nil, or_false] at member
    rcases member with rfl | rfl | rfl | rfl
    · obtain ⟨token, inputIs, accepted⟩ :=
        Evaluates.terminal_whole (by decide) alternativeEvaluated
      rw [inputIs]
      simp_all [beginsWithMessageAfterOperator, Terminal.accepts]
    · obtain ⟨token, inputIs, accepted⟩ :=
        Evaluates.terminal_whole (by decide) alternativeEvaluated
      rw [inputIs]
      simp_all [beginsWithMessageAfterOperator, Terminal.accepts]
    · obtain ⟨_, _, _, selectorEvaluated, more⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
      obtain ⟨_, _, _, operandEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
      have operand := operandBegins_success operandEvaluated
      obtain ⟨selector, selectorMember, selectorRead⟩ :=
        EvaluatesChoice.decided_member (Evaluates.choice_success selectorEvaluated rfl) nofun
      simp only [List.mem_cons, List.not_mem_nil, or_false] at selectorMember
      rcases selectorMember with rfl | rfl | rfl | rfl | rfl <;>
        obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) selectorRead <;>
        rw [inputIs] <;>
        simp_all [beginsWithMessageAfterOperator, Terminal.accepts]
    · obtain ⟨_, _, _, barEvaluated, more⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
      obtain ⟨_, _, _, starEvaluated, more⟩ := EvaluatesSequence.cons_success more rfl
      obtain ⟨_, _, _, stopEvaluated, more⟩ := EvaluatesSequence.cons_success more rfl
      obtain ⟨_, _, _, operandEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
      have operand := operandBegins_success operandEvaluated
      obtain ⟨_, _, stopRest⟩ := Evaluates.notFollowedBy_success stopEvaluated rfl
      rw [stopRest] at operand
      obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) barEvaluated
      cases starEvaluated with
      | star starred =>
        rw [EvaluatesStar.joinedSpecialTokens_rest starred rfl rfl] at operand
        rw [inputIs]
        simp_all [beginsWithMessageAfterOperator, Terminal.accepts]
  rcases Evaluates.optional_success operatorEvaluated rfl with read | ⟨failed, _, rfl, _⟩
  · obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) read
    rw [inputIs]
    simp_all [beginsWithMessage, Terminal.accepts]
  · cases inputIs : operatorRest.input tokens with
    | nil =>
      rw [inputIs] at afterOperator
      simp [beginsWithMessageAfterOperator] at afterOperator
    | cons token after =>
      have notOperator := readAt_none_rejects (Evaluates.terminal_failure failed) inputIs
      rw [inputIs] at afterOperator
      simp_all [beginsWithMessage, Terminal.accepts]

/-- A sequence whose last part is `&"{"` leaves an input a `{` begins. -/
theorem EvaluatesSequence.brace_last {parts : List PegExpression}
    {accumulated : List DerivationTree} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (evaluated : EvaluatesSequence (grammarTable dialect) tokens dialect
      (parts ++ [.followedBy (.token .leftBrace)]) input depth accumulated
      (.success children rest newDepth)) :
    beginsWithLeftBrace (rest.input tokens) = true := by
  induction parts generalizing input depth accumulated with
  | nil =>
    obtain ⟨_, aheadRest, _, aheadEvaluated, ended⟩ := EvaluatesSequence.cons_success evaluated rfl
    obtain ⟨_, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
    obtain ⟨⟨_, _, _, braceEvaluated⟩, _, aheadAt⟩ :=
      Evaluates.followedBy_success aheadEvaluated rfl
    obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by simp) braceEvaluated
    rw [restIs, aheadAt, inputIs]
    simpa [beginsWithLeftBrace, Terminal.accepts] using accepted
  | cons part later inductionHypothesis =>
    obtain ⟨_, _, _, _, more⟩ := EvaluatesSequence.cons_success evaluated rfl
    exact inductionHypothesis more

/-- A class's factory pattern `extends`: `&"{"` succeeded after it
(`r[syntax.next.unreserved-word]`). -/
theorem bridge_classFactoryExtends
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .classFactory).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .classFactory (input.input tokens) (rest.input tokens)
      (.node .classFactory 1 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  exact .classFactoryExtends
    (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)
    (EvaluatesSequence.brace_last (parts := [.word "extends"])
      (Evaluates.sequence_success evaluated))

/-- A NewspeakNext superclass clause's unary message `with`: `&"{"`
succeeded after it (`r[syntax.next.unreserved-word]`). -/
theorem bridge_messageWith
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .message).alternativesOf.1[4]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .message (input.input tokens) (rest.input tokens)
      (.node .message 4 (.ofReversed children .nil)) := by
  cases dialect
  · simp [grammarTable, PegExpression.alternativesOf] at found
  · simp only [grammarTable, PegExpression.alternativesOf] at found
    simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
    exact .messageWithNext
      (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)
      (EvaluatesSequence.brace_last (parts := [.word "with"])
        (Evaluates.sequence_success evaluated))

/-- The unary message `with` in a NewspeakNext superclass clause's
message: `&"{"` succeeded after it (`r[syntax.next.unreserved-word]`). -/
theorem bridge_clauseUnaryMessageWith
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .clauseUnaryMessage).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .clauseUnaryMessage (input.input tokens) (rest.input tokens)
      (.node .clauseUnaryMessage 1 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  exact .clauseUnaryMessageWith
    (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)
    (EvaluatesSequence.brace_last
      (parts := [.optional (.token .eventualSendOperator), .word "with"])
      (Evaluates.sequence_success evaluated))

/-- `"object" ("{" | "extends")` succeeds where `beginsWithObjectLiteral`
holds. -/
theorem objectLiteralBegins_succeeds {table : Nonterminal → PegExpression} {position : Position}
    {depth : Nat} (begins : beginsWithObjectLiteral (position.input tokens) = true) :
    ∃ children rest, Evaluates table tokens dialect objectLiteralBegins position depth
      (.success children rest depth) := by
  cases placed : position.input tokens with
  | nil => rw [placed] at begins; cases begins
  | cons first later =>
    cases later with
    | nil => rw [placed] at begins; simp [beginsWithObjectLiteral] at begins
    | cons second others =>
      rw [placed] at begins
      simp only [beginsWithObjectLiteral, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at begins
      obtain ⟨isObject, secondIs⟩ := begins
      obtain ⟨objectRest, objectRead, objectPlaced⟩ :=
        Evaluates.terminal_accepts (table := table) (dialect := dialect)
          (terminal := .word "object") (depth := depth) placed
          (by simpa [Terminal.accepts] using isObject)
      rcases secondIs with brace | extendsWord
      · obtain ⟨_, braceRead, _⟩ := Evaluates.terminal_accepts (table := table)
          (dialect := dialect) (terminal := .kind .leftBrace) (depth := depth) objectPlaced
          (by simp [Terminal.accepts, brace])
        exact ⟨_, _, .sequence (.cons objectRead
          (.cons (.choice (.decided braceRead (by simp [Result.failed]))) .nil))⟩
      · obtain ⟨_, extendsRead, _⟩ := Evaluates.terminal_accepts (table := table)
          (dialect := dialect) (terminal := .word "extends") (depth := depth) objectPlaced
          (by simpa [Terminal.accepts] using extendsWord)
        obtain ⟨_, found, _⟩ := Position.next_of_input objectPlaced
        have notBrace : second.kind ≠ .leftBrace := by
          simp only [TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at extendsWord
          rw [extendsWord.1]
          decide
        have braceFails : Evaluates table tokens dialect (.token .leftBrace) objectRest depth
            .failure :=
          .terminalFails (by simp [readAt, found, Terminal.accepts, Terminal.split, notBrace])
        exact ⟨_, _, .sequence (.cons objectRead
          (.cons (.choice (.failed braceFails (.decided extendsRead (by simp [Result.failed]))))
            .nil))⟩

/-- A primary's name: in NewspeakNext `!("object" ("{" | "extends"))`
passed before it, so no object literal begins it
(`r[syntax.next.unreserved-word]`). -/
theorem bridge_primaryName
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .primary).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .primary (input.input tokens) (rest.input tokens)
      (.node .primary 0 (.ofReversed children .nil)) := by
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  cases dialect <;> simp only [grammarTable, PegExpression.alternativesOf] at found <;>
    simp only [List.getElem?_cons_zero, Option.some.injEq] at found <;> subst found
  · exact .primaryName (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)
  · refine .primaryNameNext (by
      simpa [PegExpression.items, PegExpression.itemsOfSequence, objectLiteralRefused] using
        derived) ?_
    obtain ⟨_, inner⟩ := Evaluates.level_success evaluated rfl
    obtain ⟨_, _, _, refusedEvaluated, _⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    have notEvaluated := Evaluates.throwing_success refusedEvaluated rfl
    obtain ⟨beginsFails, _, _⟩ := Evaluates.notFollowedBy_success notEvaluated rfl
    cases begins : beginsWithObjectLiteral (input.input tokens)
    · rfl
    · obtain ⟨_, _, succeeded⟩ := objectLiteralBegins_succeeds (table := grammarTable .newspeakNext)
        (dialect := .newspeakNext) (depth := depth + 1) begins
      cases Evaluates.deterministic beginsFails succeeded

/-- `super` and its type arguments, a message's first tokens following
(`r[syntax.super]`): the lookahead `&messageBegins` succeeded after
them. -/
theorem bridge_primarySuper
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .primary).alternativesOf.1[5]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .primary (input.input tokens) (rest.input tokens)
      (.node .primary 5 (.ofReversed children .nil)) := by
  have sameExpression : expression = .sequence [.level (.sequence [.word "super",
      .optional (.rule .typeArguments)]), .throwing (.followedBy messageBegins) .super] := by
    cases dialect <;>
    · simp only [grammarTable, PegExpression.alternativesOf] at found
      simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
      exact found.symm
  subst sameExpression
  obtain ⟨superChildren, superRest, superDepth, superEvaluated, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated, ended⟩ :=
    EvaluatesSequence.cons_success more rfl
  obtain ⟨childrenIs, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
  have aheadInner := Evaluates.throwing_success aheadEvaluated rfl
  obtain ⟨⟨_, _, _, beginsEvaluated⟩, aheadEmpty, aheadAt⟩ :=
    Evaluates.followedBy_success aheadInner rfl
  rw [aheadEmpty, List.nil_append, List.append_nil] at childrenIs
  rw [aheadAt] at restIs
  rw [childrenIs] at small ⊢
  rw [restIs]
  have derived := Evaluates.items_derive calls superEvaluated rfl
    (fun _ _ _ visits => asked _ _ _ (.sequenceHead superEvaluated visits)) small
    (later := []) .done
  exact .primarySuper (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived)
    (messageBegins_success beginsEvaluated)

/-- `&(classCategory | [accessModifier] "class" name)` succeeding:
`languageIdFollows` holds. -/
theorem languageIdFollows_of_success {innerChildren : List DerivationTree}
    {innerRest : Position} {innerDepth : Nat}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect
      (.choice [.rule .classCategory,
        .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name]])
      input depth (.success innerChildren innerRest innerDepth)) :
    languageIdFollows (input.input tokens) = true := by
  rcases EvaluatesChoice.cons_success (Evaluates.choice_success evaluated rfl) rfl with
    category | ⟨_, more⟩
  · obtain ⟨_, node, _⟩ := Evaluates.nonterminal_success category rfl
    obtain ⟨alternative, expression, _, _, _, found, alternativeEvaluated, _, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    simp only [grammarTable, PegExpression.alternativesOf] at found
    rcases alternative with _ | alternative
    · simp only [List.getElem?_cons_zero, Option.some.injEq] at found
      subst found
      obtain ⟨token, inputIs, accepted⟩ :=
        Evaluates.terminal_whole (by decide) alternativeEvaluated
      rw [inputIs]
      simp only [Terminal.accepts] at accepted
      simp [languageIdFollows, accepted]
    · simp at found
  · rcases EvaluatesChoice.cons_success more rfl with spelled | ⟨_, none⟩
    · obtain ⟨_, modifierRest, _, modifierEvaluated, afterModifier⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success spelled) rfl
      obtain ⟨_, classRest, _, classEvaluated, afterClass⟩ :=
        EvaluatesSequence.cons_success afterModifier rfl
      obtain ⟨_, _, _, nameEvaluated, _⟩ := EvaluatesSequence.cons_success afterClass rfl
      obtain ⟨classToken, classIs, classAccepted⟩ :=
        Evaluates.terminal_whole (by decide) classEvaluated
      obtain ⟨nameToken, nameIs, nameAccepted⟩ :=
        Evaluates.terminal_whole (by decide) nameEvaluated
      simp only [Terminal.accepts] at classAccepted nameAccepted
      rcases Evaluates.optional_success modifierEvaluated rfl with
        present | ⟨_, _, modifierRestIs, _⟩
      · obtain ⟨modifier, modifierIs, modifierAccepted⟩ :=
          Evaluates.terminal_whole (by decide) present
        simp only [Terminal.accepts] at modifierAccepted
        rw [modifierIs, classIs, nameIs]
        simp [languageIdFollows, modifierAccepted, classAccepted, nameAccepted]
      · rw [← modifierRestIs, classIs, nameIs]
        simp [languageIdFollows, classAccepted, nameAccepted]
    · exact (EvaluatesChoice.nil_success none rfl).elim

/-- A language id spelled `class` or an access modifier: what follows
it is a class category or a class declaration. -/
theorem bridge_languageIdWord
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .languageId).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .languageId (input.input tokens) (rest.input tokens)
      (.node .languageId 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .languageIdWord
    (by simpa [PegExpression.items, PegExpression.itemsOfSequence,
      PegExpression.itemsOfAlternatives] using derived) ?_
  obtain ⟨_, _, _, _, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨_, _, _, aheadEvaluated, ended⟩ := EvaluatesSequence.cons_success more rfl
  obtain ⟨_, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
  obtain ⟨⟨_, _, _, aheadInner⟩, _, aheadAt⟩ := Evaluates.followedBy_success aheadEvaluated rfl
  rw [restIs, aheadAt]
  exact languageIdFollows_of_success aheadInner

/-- A language id that is a name: neither `class` nor an access
modifier begins it. -/
theorem bridge_languageIdName
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .languageId).alternativesOf.1[1]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .languageId (input.input tokens) (rest.input tokens)
      (.node .languageId 1 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .languageIdName
    (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived) ?_
  obtain ⟨_, _, _, first, _⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨innerFailed, _, _⟩ := Evaluates.notFollowedBy_success first rfl
  cases inputIs : input.input tokens with
  | nil => rfl
  | cons token after =>
    have rejects := choice_terminals_reject
      (terminals := [.kind .classWord, .accessModifier]) innerFailed inputIs
    simp only [List.mem_cons, List.mem_nil_iff, or_false, forall_eq_or_imp, forall_eq,
      Terminal.accepts] at rejects
    simp [beginsWithClassOrAccessModifier, rejects]

/-- A terminal the PEG does not read where the input ends or on the
token there: the token, if any, is not of the class. -/
theorem terminal_failure_rejects {terminal : Terminal}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.terminal terminal) input
        depth .failure) :
    ∀ token after, input.input tokens = token :: after → terminal.accepts token = false :=
  fun _ _ atInput => readAt_none_rejects (Evaluates.terminal_failure evaluated) atInput

/-- `languageIdFollows` failing, by its three forms. -/
theorem languageIdFollows_false {first : GrammarToken} {later : List GrammarToken}
    (notString : TokenCondition.isString first = false)
    (noModifierForm : TokenCondition.isAccessModifier first = true →
      ∀ second third further, later = second :: third :: further →
        (second.kind == .classWord && TokenCondition.isName third) = false)
    (noClassForm : ∀ second further, later = second :: further →
      (first.kind == .classWord && TokenCondition.isName second) = false) :
    languageIdFollows (first :: later) = false := by
  match later, noModifierForm, noClassForm with
  | [], _, _ => simp [languageIdFollows, notString]
  | [second], _, noClass =>
    simp [languageIdFollows, notString, noClass second [] rfl]
  | second :: third :: further, noModifier, noClass =>
    cases modifierIs : TokenCondition.isAccessModifier first with
    | false =>
      simp [languageIdFollows, notString, modifierIs, noClass second (third :: further) rfl]
    | true =>
      simp [languageIdFollows, notString, modifierIs, noModifier modifierIs second third further rfl,
        noClass second (third :: further) rfl]

/-- `&(classCategory | [accessModifier] "class" name)` failing:
`languageIdFollows` does not hold. -/
theorem languageIdFollows_of_failure
    (evaluated : Evaluates (grammarTable dialect) tokens dialect
      (.choice [.rule .classCategory,
        .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name]])
      input depth .failure) :
    languageIdFollows (input.input tokens) = false := by
  have each := Evaluates.choice_failure evaluated rfl
  have categoryFailed := Evaluates.nonterminal_failure (each (.rule .classCategory) (by simp)) rfl
  have stringFailed := EvaluatesAlternatives.failure_plain categoryFailed
    (by simp [grammarTable, PegExpression.alternativesOf]) rfl 0 (Nat.le_refl 0) (.terminal .string)
    (by simp [grammarTable, PegExpression.alternativesOf])
  have notString := terminal_failure_rejects stringFailed
  have spelledFailed := Evaluates.sequence_failure
    (each (.sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name])
      (by simp)) rfl
  cases inputIs : input.input tokens with
  | nil => rfl
  | cons first later =>
    have firstNotString := notString first later inputIs
    simp only [Terminal.accepts] at firstNotString
    apply languageIdFollows_false firstNotString
    all_goals
      rcases EvaluatesSequence.cons_failure spelledFailed rfl with
        optionalFailed | ⟨_, modifierRest, _, modifierEvaluated, afterModifier⟩
      · exact (Evaluates.optional_failure optionalFailed rfl).elim
      rcases Evaluates.optional_success modifierEvaluated rfl with
        present | ⟨absent, _, modifierRestIs, _⟩
      · obtain ⟨modifier, modifierIs, modifierAccepted⟩ :=
          Evaluates.terminal_whole (by decide) present
        rw [inputIs] at modifierIs
        simp only [List.cons.injEq] at modifierIs
        obtain ⟨rfl, laterIs⟩ := modifierIs
        simp only [Terminal.accepts, TokenCondition.isAccessModifier] at modifierAccepted
        have notClass : (first.kind == .classWord) = false := by
          revert modifierAccepted
          cases first.kind <;> simp
        rcases EvaluatesSequence.cons_failure afterModifier rfl with
          classFailed | ⟨_, classRest, _, classEvaluated, afterClass⟩
        · first
            | (intro _ second third further laterCase
               have secondNotClass := terminal_failure_rejects classFailed second (third :: further)
                 (by rw [← laterIs, laterCase])
               simp only [Terminal.accepts] at secondNotClass
               simp [secondNotClass])
            | (intro _ _ _; simp [notClass])
        · obtain ⟨classToken, classIs, _⟩ := Evaluates.terminal_whole (by decide) classEvaluated
          rcases EvaluatesSequence.cons_failure afterClass rfl with
            nameFailed | ⟨_, _, _, _, ended⟩
          · first
              | (intro _ second third further laterCase
                 rw [← laterIs, laterCase] at classIs
                 obtain ⟨_, restIs⟩ := List.cons.inj classIs
                 have thirdNotName := terminal_failure_rejects nameFailed third further restIs.symm
                 simp only [Terminal.accepts] at thirdNotName
                 simp [thirdNotName])
              | (intro _ _ _; simp [notClass])
          · exact (EvaluatesSequence.nil_failure ended rfl).elim
      · subst modifierRestIs
        have firstNotModifier := terminal_failure_rejects absent first later inputIs
        simp only [Terminal.accepts] at firstNotModifier
        rcases EvaluatesSequence.cons_failure afterModifier rfl with
          classFailed | ⟨_, classRest, _, classEvaluated, afterClass⟩
        · have firstNotClass := terminal_failure_rejects classFailed first later inputIs
          simp only [Terminal.accepts] at firstNotClass
          first
            | (intro isModifier; simp [firstNotModifier] at isModifier)
            | (intro _ _ _; simp [firstNotClass])
        · obtain ⟨classToken, classIs, _⟩ := Evaluates.terminal_whole (by decide) classEvaluated
          rw [inputIs] at classIs
          simp only [List.cons.injEq] at classIs
          obtain ⟨rfl, laterIs⟩ := classIs
          rcases EvaluatesSequence.cons_failure afterClass rfl with
            nameFailed | ⟨_, _, _, _, ended⟩
          · first
              | (intro isModifier; simp [firstNotModifier] at isModifier)
              | (intro second further laterCase
                 have secondNotName := terminal_failure_rejects nameFailed second further
                   (by rw [← laterIs, laterCase])
                 simp only [Terminal.accepts] at secondNotName
                 simp [secondNotName])
          · exact (EvaluatesSequence.nil_failure ended rfl).elim

/-- A language id the PEG does not find: none begins the input. -/
theorem languageId_failure_not_begins
    (failed : EvaluatesNode (grammarTable dialect) tokens dialect .languageId input
        depth .failure) :
    languageIdBegins (input.input tokens) = false := by
  have each := EvaluatesAlternatives.failure_plain failed
    (by simp [grammarTable, PegExpression.alternativesOf]) rfl
  have firstFailed := Evaluates.sequence_failure (each 0 (Nat.le_refl 0) _ rfl) rfl
  cases inputIs : input.input tokens with
  | nil => simp [languageIdBegins, beginsWithClassOrAccessModifier]
  | cons token after =>
    simp only [languageIdBegins, beginsWithClassOrAccessModifier, List.tail_cons]
    rcases EvaluatesSequence.cons_failure firstFailed rfl with
      wordFailed | ⟨_, wordRest, _, wordEvaluated, afterWord⟩
    · have rejects := choice_terminals_reject
        (terminals := [.kind .classWord, .accessModifier]) wordFailed inputIs
      simp only [List.mem_cons, List.mem_nil_iff, or_false, forall_eq_or_imp, forall_eq,
        Terminal.accepts] at rejects
      simp [rejects]
    · have wordRestIs : wordRest.input tokens = after := by
        rcases EvaluatesChoice.cons_success (Evaluates.choice_success wordEvaluated rfl) rfl with
          classRead | ⟨_, more⟩
        · obtain ⟨_, classIs, _⟩ := Evaluates.terminal_whole (by decide) classRead
          rw [inputIs] at classIs
          exact (List.cons.inj classIs).2.symm
        · rcases EvaluatesChoice.cons_success more rfl with modifierRead | ⟨_, none⟩
          · obtain ⟨_, modifierIs, _⟩ := Evaluates.terminal_whole (by decide) modifierRead
            rw [inputIs] at modifierIs
            exact (List.cons.inj modifierIs).2.symm
          · exact (EvaluatesChoice.nil_success none rfl).elim
      rcases EvaluatesSequence.cons_failure afterWord rfl with
        aheadFailed | ⟨_, _, _, _, ended⟩
      · have notFollows := languageIdFollows_of_failure (Evaluates.followedBy_failure aheadFailed rfl)
        rw [wordRestIs] at notFollows
        simp [notFollows]
      · exact (EvaluatesSequence.nil_failure ended rfl).elim

/-- A language id's success reads a token. -/
theorem languageId_success_reads {tree : DerivationTree}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect .languageId input depth
      (.success tree rest)) :
    weightAt tokens rest < weightAt tokens input := by
  obtain ⟨alternative, expression, _, _, _, found, alternativeEvaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative evaluated rfl
  simp only [grammarTable, PegExpression.alternativesOf] at found
  rcases alternative with _ | _ | alternative
  · simp only [List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    obtain ⟨_, wordRest, _, wordEvaluated, afterWord⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
    have afterLighter := EvaluatesSequence.lighter afterWord
    simp only [Result.LighterThan] at afterLighter
    have wordStrict : weightAt tokens wordRest < weightAt tokens input := by
      rcases EvaluatesChoice.cons_success (Evaluates.choice_success wordEvaluated rfl) rfl with
        classRead | ⟨_, more⟩
      · obtain ⟨_, read, _⟩ := Evaluates.terminal_success classRead rfl
        exact readAt_lighter read
      · rcases EvaluatesChoice.cons_success more rfl with modifierRead | ⟨_, none⟩
        · obtain ⟨_, read, _⟩ := Evaluates.terminal_success modifierRead rfl
          exact readAt_lighter read
        · exact (EvaluatesChoice.nil_success none rfl).elim
    omega
  · simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    obtain ⟨_, aheadRest, _, aheadEvaluated, afterAhead⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
    obtain ⟨_, _, aheadAt⟩ := Evaluates.notFollowedBy_success aheadEvaluated rfl
    subst aheadAt
    obtain ⟨_, nameRest, _, nameEvaluated, ended⟩ := EvaluatesSequence.cons_success afterAhead rfl
    obtain ⟨_, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
    subst restIs
    obtain ⟨_, read, _⟩ := Evaluates.terminal_success nameEvaluated rfl
    exact readAt_lighter read
  · simp at found

/-- The module's compilation unit: the guard decides the dialect the
language id selects, and a language id the PEG does not find begins
no reading of the input. -/
theorem bridge_compilationUnit
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .compilationUnit).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .compilationUnit (input.input tokens) (rest.input tokens)
      (.node .compilationUnit 0 (.ofReversed children .nil)) := by
  have guardAndRest : ∃ guard, expression =
      .sequence [guard, .optional (.rule .languageId), .optional (.rule .classCategory),
        .rule .classDeclaration] ∧
      ((dialect = .newspeak3 ∧ guard = .notFollowedBy (.word "NewspeakNext")) ∨
        (dialect = .newspeakNext ∧ guard = .followedBy (.word "NewspeakNext"))) := by
    cases dialect <;>
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
        Option.some.injEq] at found
    · exact ⟨_, found.symm, .inl ⟨rfl, rfl⟩⟩
    · exact ⟨_, found.symm, .inr ⟨rfl, rfl⟩⟩
  obtain ⟨guard, rfl, which⟩ := guardAndRest
  obtain ⟨guardChildren, guardRest, guardDepth, guardEvaluated, more⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  have guardFacts : guardChildren = [] ∧ guardRest = input := by
    rcases which with ⟨_, rfl⟩ | ⟨_, rfl⟩
    · obtain ⟨_, childrenIs, restIs⟩ := Evaluates.notFollowedBy_success guardEvaluated rfl
      exact ⟨childrenIs, restIs⟩
    · obtain ⟨_, childrenIs, restIs⟩ := Evaluates.followedBy_success guardEvaluated rfl
      exact ⟨childrenIs, restIs⟩
  obtain ⟨rfl, rfl⟩ := guardFacts
  simp only [List.append_nil] at more
  obtain ⟨partChildren, partRest, _, laterForest, languageEvaluated, laterDerived, forestIs,
    partSmall, partAsked⟩ := EvaluatesSequence.split_first calls more
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail guardEvaluated visits)) small
  rw [forestIs]
  simp only [PegExpression.itemsOfSequence, PegExpression.items, List.append_nil,
    List.cons_append, List.nil_append] at laterDerived
  rcases Evaluates.optional_success languageEvaluated rfl with
    present | ⟨absent, rfl, partRestIs, _⟩
  · obtain ⟨tree, node, rfl⟩ := Evaluates.nonterminal_success present rfl
    have languageDerives := calls .languageId guardRest guardDepth tree partRest
      (partSmall tree (by simp)) node (fun _ _ _ visits => partAsked _ _ _ (.optional present visits))
    have strict := languageId_success_reads node
    cases inputIs : guardRest.input tokens with
    | nil =>
      simp only [weightAt, inputIs, inputWeight] at strict
      omega
    | cons identifier after =>
      rw [inputIs] at languageDerives
      refine .compilationUnitWithLanguageId (.symbol languageDerives laterDerived) ?_
      rcases which with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩
      · obtain ⟨wordFailed, _, _⟩ := Evaluates.notFollowedBy_success guardEvaluated rfl
        have notWord := terminal_failure_rejects wordFailed identifier after inputIs
        simp only [Terminal.accepts] at notWord
        simp [selectedDialect, notWord]
      · obtain ⟨⟨_, _, _, wordSucceeded⟩, _, _⟩ :=
          Evaluates.followedBy_success guardEvaluated rfl
        obtain ⟨word, wordIs, isWord⟩ := Evaluates.terminal_whole (by decide) wordSucceeded
        rw [inputIs] at wordIs
        obtain ⟨rfl, _⟩ := List.cons.inj wordIs
        simp only [Terminal.accepts] at isWord
        simp [selectedDialect, isWord]
  · subst partRestIs
    have languageFailed := Evaluates.nonterminal_failure absent rfl
    rcases which with ⟨rfl, rfl⟩ | ⟨rfl, rfl⟩
    · exact .compilationUnitWithoutLanguageId laterDerived
        (languageId_failure_not_begins languageFailed)
    · exfalso
      obtain ⟨⟨_, _, _, wordSucceeded⟩, _, _⟩ := Evaluates.followedBy_success guardEvaluated rfl
      obtain ⟨word, wordIs, isWord⟩ := Evaluates.terminal_whole (by decide) wordSucceeded
      simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at isWord
      have each := EvaluatesAlternatives.failure_plain languageFailed
        (by simp [grammarTable, PegExpression.alternativesOf]) rfl
      have nameFailed := Evaluates.sequence_failure (each 1 (Nat.zero_le 1) _ rfl) rfl
      rcases EvaluatesSequence.cons_failure nameFailed rfl with
        aheadFailed | ⟨_, aheadRest, _, aheadEvaluated, afterAhead⟩
      · obtain ⟨_, _, _, wordRead⟩ := Evaluates.notFollowedBy_failure aheadFailed rfl
        rcases EvaluatesChoice.cons_success (Evaluates.choice_success wordRead rfl) rfl with
          classRead | ⟨_, more⟩
        · obtain ⟨_, classIs, classAccepted⟩ := Evaluates.terminal_whole (by decide) classRead
          rw [wordIs] at classIs
          obtain ⟨rfl, _⟩ := List.cons.inj classIs
          simp [Terminal.accepts, isWord.1] at classAccepted
        · rcases EvaluatesChoice.cons_success more rfl with modifierRead | ⟨_, none⟩
          · obtain ⟨_, modifierIs, modifierAccepted⟩ :=
              Evaluates.terminal_whole (by decide) modifierRead
            rw [wordIs] at modifierIs
            obtain ⟨rfl, _⟩ := List.cons.inj modifierIs
            simp [Terminal.accepts, TokenCondition.isAccessModifier, isWord.1] at modifierAccepted
          · exact (EvaluatesChoice.nil_success none rfl).elim
      · obtain ⟨_, _, aheadAt⟩ := Evaluates.notFollowedBy_success aheadEvaluated rfl
        subst aheadAt
        rcases EvaluatesSequence.cons_failure afterAhead rfl with
          nameRejected | ⟨_, _, _, _, ended⟩
        · have notName := terminal_failure_rejects nameRejected _ _ wordIs
          simp [Terminal.accepts, TokenCondition.isName, isWord.1] at notName
        · exact (EvaluatesSequence.nil_failure ended rfl).elim

/-! ### The instance side's members -/

/-- A terminal a derivation read whole: one of a kind no split's piece
has stands first in the input. -/
theorem consumeTerminal_whole {input after : List GrammarToken} {token : GrammarToken}
    (consumed : consumeTerminal dialect input token = some after)
    (notAngle : token.kind ≠ .greaterThan) (notBar : token.kind ≠ .bar) :
    input = token :: after := by
  cases input with
  | nil => simp [consumeTerminal] at consumed
  | cons first later =>
    by_cases same : first = token
    · subst same
      simp_all [consumeTerminal]
    · simp only [consumeTerminal, same, ↓reduceIte] at consumed
      cases angle : splitClosingAngle dialect first with
      | some pair =>
        obtain ⟨piece, more⟩ := pair
        obtain ⟨_, pieceKind, _⟩ := splitClosingAngle_covers angle
        by_cases pieceIs : piece = token
        · subst pieceIs
          exact absurd pieceKind notAngle
        · simp [angle, pieceIs] at consumed
      | none =>
        cases bar : splitDoubleBar dialect first with
        | some pair =>
          obtain ⟨piece, more⟩ := pair
          obtain ⟨_, pieceKind, _⟩ := splitDoubleBar_covers bar
          by_cases pieceIs : piece = token
          · subst pieceIs
            exact absurd pieceKind notBar
          · simp [angle, bar, pieceIs] at consumed
        | none => simp [angle, bar] at consumed

theorem isName_kind {token : GrammarToken} (named : TokenCondition.isName token = true) :
    token.kind ≠ .greaterThan ∧ token.kind ≠ .bar := by
  simp only [TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at named
  constructor <;> intro kindIs <;> rw [kindIs] at named <;> simp at named

theorem isAccessModifier_kind {token : GrammarToken}
    (modifier : TokenCondition.isAccessModifier token = true) :
    token.kind ≠ .greaterThan ∧ token.kind ≠ .bar := by
  simp only [TokenCondition.isAccessModifier, Bool.or_eq_true, beq_iff_eq] at modifier
  constructor <;> intro kindIs <;> rw [kindIs] at modifier <;> simp at modifier

/-- Terminals a derivation read from `input` that begin as a nested class
were read whole, so `input` begins so too. -/
theorem beginsWithClassHead_of_consumed {input rest terminals : List GrammarToken}
    (consumed : consumeAll dialect input terminals = some rest)
    (head : beginsWithClassHead terminals = true) : beginsWithClassHead input = true := by
  match terminals, head with
  | first :: second :: later, head =>
    simp only [consumeAll, Option.bind_eq_some_iff] at consumed
    obtain ⟨afterFirst, firstConsumed, secondStep⟩ := consumed
    obtain ⟨afterSecond, secondConsumed, laterConsumed⟩ := secondStep
    simp only [beginsWithClassHead, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at head
    have classKind : ∀ token : GrammarToken, token.kind = .classWord →
        token.kind ≠ .greaterThan ∧ token.kind ≠ .bar := fun token kindIs => by
      rw [kindIs]; exact ⟨by decide, by decide⟩
    rcases head with ⟨firstClass, secondName⟩ | ⟨⟨firstModifier, secondClass⟩, laterName⟩
    · obtain ⟨notAngle, notBar⟩ := classKind first firstClass
      have firstIs := consumeTerminal_whole firstConsumed notAngle notBar
      obtain ⟨secondAngle, secondBar⟩ := isName_kind secondName
      have secondIs := consumeTerminal_whole secondConsumed secondAngle secondBar
      subst firstIs secondIs
      simp [beginsWithClassHead, firstClass, secondName]
    · obtain ⟨notAngle, notBar⟩ := isAccessModifier_kind firstModifier
      have firstIs := consumeTerminal_whole firstConsumed notAngle notBar
      obtain ⟨secondAngle, secondBar⟩ := classKind second secondClass
      have secondIs := consumeTerminal_whole secondConsumed secondAngle secondBar
      subst firstIs secondIs
      match later, laterName with
      | name :: others, named =>
        simp only [consumeAll, Option.bind_eq_some_iff] at laterConsumed
        obtain ⟨afterName, nameConsumed, _⟩ := laterConsumed
        obtain ⟨nameAngle, nameBar⟩ := isName_kind named
        have nameIs := consumeTerminal_whole nameConsumed nameAngle nameBar
        subst nameIs
        simp [beginsWithClassHead, firstModifier, secondClass, named]

/-- `[accessModifier] "class" name`, `nestedClass`'s lookahead and the
first parts of both of the class declaration's alternatives. -/
abbrev classHeadParts : List PegExpression :=
  [.optional (.terminal .accessModifier), .token .classWord, .terminal .name]

/-- Where a class head begins the input, the class head's parts succeed,
whatever follows them in a sequence. -/
theorem classHead_reads {table : Nonterminal → PegExpression} {position : Position}
    {depth : Nat}
    (head : beginsWithClassHead (position.input tokens) = true) :
    ∃ headChildren headRest, ∀ later accumulated result,
      EvaluatesSequence table tokens dialect (classHeadParts ++ later) position depth accumulated
          result →
        EvaluatesSequence table tokens dialect later headRest depth (headChildren ++ accumulated)
          result := by
  cases placed : position.input tokens with
  | nil => rw [placed] at head; cases head
  | cons first others =>
    rw [placed] at head
    rcases others with _ | ⟨second, later⟩
    · cases head
    simp only [beginsWithClassHead, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at head
    rcases head with ⟨firstClass, secondName⟩ | ⟨⟨firstModifier, secondClass⟩, laterName⟩
    · obtain ⟨afterFirst, found, _⟩ := Position.next_of_input placed
      have modifierFails : Evaluates table tokens dialect (.terminal .accessModifier) position depth
          .failure :=
        .terminalFails (by
          simp [readAt, found, Terminal.accepts, Terminal.split,
            TokenCondition.isAccessModifier, firstClass])
      obtain ⟨afterClass, classRead, classPlaced⟩ :=
        Evaluates.terminal_accepts (table := table) (terminal := .kind .classWord)
          (depth := depth) placed (by simpa [Terminal.accepts] using firstClass)
      obtain ⟨afterName, nameRead, _⟩ :=
        Evaluates.terminal_accepts (table := table) (terminal := .name)
          (depth := depth) classPlaced (by simpa [Terminal.accepts] using secondName)
      refine ⟨[.leaf second, .leaf first], afterName, fun later accumulated result evaluated => ?_⟩
      have afterModifier := EvaluatesSequence.cons_known (Evaluates.optional modifierFails)
        evaluated
      have afterClassWord := EvaluatesSequence.cons_known classRead afterModifier
      have afterNameRead := EvaluatesSequence.cons_known nameRead afterClassWord
      simpa [optionalResult] using afterNameRead
    · rcases later with _ | ⟨name, rest⟩
      · simp at laterName
      simp only at laterName
      obtain ⟨afterModifier, modifierRead, modifierPlaced⟩ :=
        Evaluates.terminal_accepts (table := table) (terminal := .accessModifier)
          (depth := depth) placed (by simpa [Terminal.accepts] using firstModifier)
      obtain ⟨afterClass, classRead, classPlaced⟩ :=
        Evaluates.terminal_accepts (table := table) (terminal := .kind .classWord)
          (depth := depth) modifierPlaced (by simpa [Terminal.accepts] using secondClass)
      obtain ⟨afterName, nameRead, _⟩ :=
        Evaluates.terminal_accepts (table := table) (terminal := .name)
          (depth := depth) classPlaced (by simpa [Terminal.accepts] using laterName)
      refine ⟨[.leaf name, .leaf second, .leaf first], afterName,
        fun later accumulated result evaluated => ?_⟩
      have afterOptional := EvaluatesSequence.cons_known (Evaluates.optional modifierRead)
        evaluated
      have afterClassWord := EvaluatesSequence.cons_known classRead afterOptional
      have afterNameRead := EvaluatesSequence.cons_known nameRead afterClassWord
      simpa [optionalResult] using afterNameRead

/-- `![accessModifier] "class" name` succeeds only where no class head
begins the input: where one does, the class head's parts read it. -/
theorem classHead_absent {position : Position} {depth : Nat}
    (failed : Evaluates (grammarTable dialect) tokens dialect (.sequence classHeadParts) position
      depth .failure) :
    beginsWithClassHead (position.input tokens) = false := by
  cases head : beginsWithClassHead (position.input tokens) with
  | false => rfl
  | true =>
    exfalso
    obtain ⟨_, _, reads⟩ := classHead_reads (table := grammarTable dialect) (depth := depth) head
    exact EvaluatesSequence.nil_failure
      (reads [] [] .failure (by simpa only [List.append_nil] using
        Evaluates.sequence_failure failed rfl)) rfl

/-- An instance side's member: a nested class, or a lazy slot or a
method behind it. -/
abbrev instanceMember : PegExpression :=
  .choice [.rule .nestedClass,
    .sequence [.notFollowedBy (.sequence classHeadParts),
      .labeledChoice [.rule .lazySlot, .rule .method]]]

/-- A labeled choice of nonterminals that succeeded: one of them took
its one child, a derivation from the input. -/
theorem EvaluatesLabeled.rule_derives
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    {alternatives : List PegExpression} {position memberRest : Position}
    {depth memberDepth : Nat} {pending : Option RefusalRule}
    {memberChildren : List DerivationTree} {result : Result}
    (evaluated : EvaluatesLabeled (grammarTable dialect) tokens dialect alternatives position depth
      pending result)
    (succeeded : result = .success memberChildren memberRest memberDepth)
    (rules : ∀ alternative ∈ alternatives, ∃ nonterminal, alternative = .rule nonterminal)
    (asked : AtVisited (grammarTable dialect) tokens dialect question (.labeledChoice alternatives)
      position depth)
    (small : ∀ child ∈ memberChildren, child.walkWeight < size) :
    ∃ nonterminal tree, memberChildren = [tree] ∧
      Derives dialect nonterminal (position.input tokens) (memberRest.input tokens) tree :=
  match evaluated with
  | .nil => (labeledEnd_not_success succeeded).elim
  | .failed firstFailed more =>
    EvaluatesLabeled.rule_derives calls more succeeded
      (fun alternative member => rules alternative (List.mem_cons_of_mem _ member))
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstFailed (by simp [Result.failed])
        visits)) small
  | .thrown firstThrown more =>
    EvaluatesLabeled.rule_derives calls more succeeded
      (fun alternative member => rules alternative (List.mem_cons_of_mem _ member))
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstThrown (by simp [Result.failed])
        visits)) small
  | .succeeded first => by
    cases succeeded
    obtain ⟨nonterminal, rfl⟩ := rules _ (List.mem_cons_self ..)
    obtain ⟨tree, node, rfl⟩ := Evaluates.nonterminal_success first rfl
    exact ⟨nonterminal, tree, rfl, calls _ _ _ _ _ (small tree (List.mem_singleton_self _))
      node (fun _ _ _ visits => asked _ _ _ (.labeledFirst first visits))⟩
termination_by structural evaluated

/-- A member the instance side read is committed (`memberCommitted`): a
nested class, or a lazy slot or a method read behind
`!([accessModifier] "class" name)`, so where no class head begins the
input, and so read from terminals that do not begin as one. -/
theorem instanceMember_committed
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    {position memberRest : Position} {depth memberDepth : Nat}
    {memberChildren : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect instanceMember position depth
      (.success memberChildren memberRest memberDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question instanceMember position depth)
    (small : ∀ child ∈ memberChildren, child.walkWeight < size) :
    ∀ child ∈ memberChildren, memberCommitted child = true := by
  rcases EvaluatesChoice.cons_success (Evaluates.choice_success evaluated rfl) rfl with
    nested | ⟨nestedFailed, more⟩
  · obtain ⟨tree, node, rfl⟩ := Evaluates.nonterminal_success nested rfl
    obtain ⟨_, _, _, _, _, _, _, rfl, _⟩ := EvaluatesAlternatives.success_alternative node rfl
    intro child member
    rw [List.mem_singleton] at member
    subst member
    rfl
  · rcases EvaluatesChoice.cons_success more rfl with guarded | ⟨_, none⟩
    · obtain ⟨guardChildren, guardRest, guardDepth, guardEvaluated, labeledSequence⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success guarded) rfl
      have guardSame := Evaluates.notFollowedBy_success_depth guardEvaluated rfl
      obtain ⟨headFailed, _, _⟩ := Evaluates.notFollowedBy_success guardEvaluated rfl
      obtain ⟨rfl, rfl, rfl⟩ := guardSame
      have notHead := classHead_absent headFailed
      obtain ⟨labeledChildren, labeledRest, labeledDepth, labeledEvaluated, ended⟩ :=
        EvaluatesSequence.cons_success labeledSequence rfl
      obtain ⟨rfl, rfl, rfl⟩ := EvaluatesSequence.nil_success ended rfl
      simp only [List.append_nil] at small ⊢
      cases labeledEvaluated with
      | labeledChoice inner =>
        obtain ⟨_, tree, rfl, derived⟩ := EvaluatesLabeled.rule_derives calls inner rfl
          (by simp)
          (fun _ _ _ visits => asked _ _ _ (.choiceNext nestedFailed
            (.choiceFirst guarded (.sequenceTail guardEvaluated
              (.sequenceHead (.labeledChoice inner) visits))))) small
        intro child member
        rw [List.mem_singleton] at member
        subst member
        have treeHead : beginsWithClassHead child.frontier = false := by
          cases treeHeadIs : beginsWithClassHead child.frontier with
          | false => rfl
          | true =>
            rw [beginsWithClassHead_of_consumed (Derives.consumes derived) treeHeadIs] at notHead
            cases notHead
        unfold memberCommitted
        split
        · rfl
        · simp [treeHead]
    · exact (EvaluatesChoice.nil_success none rfl).elim

/-- Every member a repetition of instance-side members read is
committed. -/
theorem EvaluatesStar.members_committed
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    {position memberRest : Position} {depth memberDepth : Nat}
    {accumulated memberChildren : List DerivationTree} {result : Result}
    {inner : PegExpression}
    (evaluated : EvaluatesStar (grammarTable dialect) tokens dialect inner position depth
      accumulated result)
    (isMember : inner = instanceMember)
    (succeeded : result = .success memberChildren memberRest memberDepth)
    (asked : AtVisited (grammarTable dialect) tokens dialect question (.star inner) position depth)
    (small : ∀ child ∈ memberChildren, child.walkWeight < size)
    (earlier : ∀ child ∈ accumulated, memberCommitted child = true) :
    ∀ child ∈ memberChildren, memberCommitted child = true :=
  match evaluated with
  | .more (children := firstChildren) first consumed again => by
    obtain ⟨found, same, _⟩ := EvaluatesStar.items_derive (later := []) calls again succeeded
      (fun _ _ _ visits => asked _ _ _ (.starTail first consumed visits))
      small .done
    subst same
    have firstCommitted : ∀ child ∈ firstChildren, memberCommitted child = true := by
      subst isMember
      exact instanceMember_committed calls first
        (fun _ _ _ visits => asked _ _ _ (.starHead first consumed visits))
        (fun child member => small child (List.mem_append_right _ (List.mem_append_left _ member)))
    exact EvaluatesStar.members_committed calls again isMember succeeded
      (fun _ _ _ visits => asked _ _ _ (.starTail first consumed visits))
      small (fun child member => by
        rcases List.mem_append.mp member with inFirst | inEarlier
        · exact firstCommitted child inFirst
        · exact earlier child inEarlier)
  | .unconsumed _ _
  | .fails _ => by
    cases succeeded
    exact earlier
  | .throws _ => by cases succeeded
termination_by structural evaluated

/-- An instance side: every member is committed, since `nestedClass` is
tried first at each. -/
theorem bridge_instanceSide
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect .instanceSide).alternativesOf.1[0]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect .instanceSide (input.input tokens) (rest.input tokens)
      (.node .instanceSide 0 (.ofReversed children .nil)) := by
  simp only [grammarTable, PegExpression.alternativesOf] at found
  simp only [List.getElem?_cons_zero, Option.some.injEq] at found
  subst found
  have derived := Evaluates.items_derive calls evaluated rfl asked small (later := []) .done
  refine .instanceSide (by
    simpa [PegExpression.items, PegExpression.itemsOfAlternatives,
      PegExpression.itemsOfSequence] using derived) ?_
  cases evaluated with
  | star starEvaluated =>
    have committed := EvaluatesStar.members_committed calls starEvaluated rfl rfl asked
      small
      (by simp)
    simp only [membersCommitted, DerivationForest.ofReversed_toList, DerivationForest.toList,
      List.append_nil, List.all_eq_true, List.mem_reverse]
    exact committed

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
  | .instanceSide, _ => true
  | .lazySlot, _ => true
  | .method, _ => true
  | .primary, 0 => true
  | .primary, 5 => true
  | .doubleBarSelector, _ => true
  | .classFactory, _ => true
  | .message, 4 => true
  | .clauseUnaryMessage, 1 => true
  | _, _ => false

/-- Every other alternative's erased items are its constructor's: a
derivation of them is a derivation of the nonterminal. -/
theorem derives_of_items {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative : Nat} {expression : PegExpression} {input rest : List GrammarToken}
    {children : DerivationForest}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (plain : pegPoint nonterminal alternative = false)
    (derived : DerivesItems dialect expression.items input rest children) :
    Derives dialect nonterminal input rest (.node nonterminal alternative children) := by
  cases dialect <;> cases nonterminal <;> simp only [pegPoint] at plain <;>
    simp only [grammarTable, PegExpression.alternativesOf] at found <;>
    (rcases alternative with _ | _ | _ | _ | _ | _ | _ | _ | alternative) <;>
    simp at found plain <;> subst found <;> first | (constructor <;> exact derived) | skip
  case newspeak3.statements.succ.succ.zero | newspeakNext.statements.succ.succ.zero =>
    cases derived
    exact .statementsNone
  case newspeak3.sendExpression.succ.zero | newspeakNext.sendExpression.succ.zero =>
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


/-! ## A success derives -/

section Success

variable {tokens : Array GrammarToken} {dialect : Dialect} {size : Nat}
  {question : Nonterminal → Position → Nat → Prop}
  {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
  {expression : PegExpression}

/-- The alternative a nonterminal took derives the nonterminal: through
its erased items, or through the bridge at its PEG point. -/
theorem alternative_derives {nonterminal : Nonterminal} {alternative : Nat}
    (calls : CallsDerive (grammarTable dialect) tokens dialect question size)
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    Derives dialect nonterminal (input.input tokens) (rest.input tokens)
      (.node nonterminal alternative (.ofReversed children .nil)) := by
  cases plainIs : pegPoint nonterminal alternative with
  | false =>
    have derived := Evaluates.items_derive calls evaluated rfl asked small (later := [])
      .done
    rw [List.append_nil] at derived
    exact derives_of_items found plainIs derived
  | true =>
    cases nonterminal <;> (rcases alternative with _ | _ | _ | _ | _ | _ | alternative) <;>
      simp only [pegPoint, Bool.false_eq_true] at plainIs <;>
      try (cases dialect <;> simp [grammarTable, PegExpression.alternativesOf] at found; done)
    case compilationUnit.zero =>
      exact bridge_compilationUnit calls found evaluated asked small
    case languageId.zero => exact bridge_languageIdWord calls found evaluated asked small
    case languageId.succ.zero =>
      exact bridge_languageIdName calls found evaluated asked small
    case classDeclaration.succ.zero =>
      exact bridge_classDeclaration calls found evaluated asked small
    case inheritanceClause.succ.zero =>
      exact bridge_inheritanceClause calls found evaluated asked small
    case slotSection.succ.zero =>
      exact bridge_slotSection calls found evaluated asked small
    case slotDefinition.zero =>
      exact bridge_slotDefinition calls found evaluated asked small
    case instanceSide.zero =>
      exact bridge_instanceSide calls found evaluated asked small
    case lazySlot.zero => exact bridge_lazySlot calls found evaluated asked small
    case method.zero => exact bridge_method calls found evaluated asked small
    case primary.succ.succ.succ.succ.succ.zero =>
      exact bridge_primarySuper calls found evaluated asked small
    case doubleBarSelector.zero =>
      exact bridge_doubleBarSelector calls found evaluated asked small
    case classFactory.zero =>
      exact bridge_classFactory calls found evaluated asked small
    case classFactory.succ.zero =>
      exact bridge_classFactoryExtends calls found evaluated asked small
    case primary.zero => exact bridge_primaryName calls found evaluated asked small
    case message.succ.succ.succ.succ.zero =>
      exact bridge_messageWith calls found evaluated asked small
    case clauseUnaryMessage.succ.zero =>
      exact bridge_clauseUnaryMessageWith calls found evaluated asked small

/-- Every success of a nonterminal derives its tree: by induction on the
tree's weight. The question the run's
evaluations are asked is any; a derivation needs none, the negative
premises being the placement's (`Placed`). -/
-- spec: syntax.peg
theorem calls_derive :
    ∀ size, CallsDerive (grammarTable dialect) tokens dialect question size := by
  intro size
  induction size with
  | zero => intro _ _ _ _ _ small _ _; omega
  | succ size sizeHypothesis =>
    intro nonterminal input depth tree rest small node nodeAsked
    obtain ⟨alternative, expression, alternativeChildren, alternativeDepth, _, found,
      alternativeEvaluated, rfl, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    have childrenSmall : ∀ child ∈ alternativeChildren, child.walkWeight < size := by
      intro child member
      have below := DerivationForest.walkWeight_ofReversed_lt alternativeChildren .nil member
      simp only [DerivationTree.walkWeight] at small
      omega
    exact alternative_derives sizeHypothesis found alternativeEvaluated
      (fun _ _ _ visits => nodeAsked _ _ _ (.inside node found alternativeEvaluated visits))
      childrenSmall

/-- A nonterminal's success derives its tree (`calls_derive`). -/
-- spec: syntax.peg
theorem evaluatesNode_derives {nonterminal : Nonterminal} {tree : DerivationTree}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect nonterminal input depth
      (.success tree rest)) :
    Derives dialect nonterminal (input.input tokens) (rest.input tokens) tree :=
  calls_derive (question := fun _ _ _ => True) (tree.walkWeight + 1) nonterminal input depth
    tree rest (Nat.lt_succ_self _) evaluated fun _ _ _ _ => trivial

end Success


/-! ## The parser's acceptance derives -/

/-- What `parse` accepts derives, its tree with no condition broken
(`parse_evaluates`). -/
-- spec: syntax.peg
theorem parse_derived {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (accepted : parse dialect start tokens = .success tree rest) :
    ∃ last, rest = [last] ∧ last.kind = .endOfInput ∧ firstCondition dialect tree = none ∧
      Derives dialect start tokens [last] tree := by
  obtain ⟨last, restPosition, restIs, isEnd, restInput, noCondition, evaluated⟩ :=
    parse_evaluates accepted
  have derived := evaluatesNode_derives evaluated
  have startInput : (⟨[], 0⟩ : Position).input tokens.toArray = tokens := by
    simp [Position.input]
  rw [startInput, restInput] at derived
  exact ⟨last, restIs, isEnd, noCondition, derived⟩

/-! ## No condition found, none broken -/

/-- A fold of earlier conditions that keeps none started from none and
met no condition. -/
theorem foldl_earlierCondition_none {offset : RefusalRule → Nat × RefusalRule} :
    (rules : List RefusalRule) → (best : Option (Nat × RefusalRule)) →
      rules.foldl (fun kept rule => earlierCondition kept (offset rule)) best = none →
        best = none ∧ rules = []
  | [], _, kept => ⟨kept, rfl⟩
  | rule :: later, best, kept => by
    have earlier := (foldl_earlierCondition_none later _ kept).1
    cases best <;> simp [earlierCondition] at earlier <;> split at earlier <;> cases earlier

/-- A walk that finds no condition began with none and visits forests
no node of which breaks one. -/
theorem firstConditionWalk_none (pending : List DerivationForest)
    (best : Option (Nat × RefusalRule)) (found : firstConditionWalk dialect pending best = none) :
    best = none ∧ ∀ forest ∈ pending, forest.unrefusedNodes dialect = true := by
  fun_induction firstConditionWalk dialect pending best with
  | case1 best => exact ⟨found, fun _ member => by cases member⟩
  | case2 later best inductionHypothesis =>
    obtain ⟨isNone, unrefused⟩ := inductionHypothesis found
    refine ⟨isNone, fun forest member => ?_⟩
    cases member with
    | head => rfl
    | tail _ inLater => exact unrefused forest inLater
  | case3 token tail later best inductionHypothesis =>
    obtain ⟨isNone, unrefused⟩ := inductionHypothesis found
    refine ⟨isNone, fun forest member => ?_⟩
    cases member with
    | head =>
      simp only [DerivationForest.unrefusedNodes, DerivationTree.unrefusedNodes, Bool.true_and]
      exact unrefused tail (by simp)
    | tail _ inLater => exact unrefused forest (List.mem_cons_of_mem _ inLater)
  | case4 nonterminal alternative children tail later best kept inductionHypothesis =>
    obtain ⟨keptNone, unrefused⟩ := inductionHypothesis found
    obtain ⟨isNone, noRules⟩ := foldl_earlierCondition_none _ best keptNone
    refine ⟨isNone, fun forest member => ?_⟩
    cases member with
    | head =>
      simp only [DerivationForest.unrefusedNodes, DerivationTree.unrefusedNodes, noRules,
        List.isEmpty_nil, Bool.true_and, Bool.and_eq_true]
      exact ⟨unrefused children (by simp), unrefused tail (by simp)⟩
    | tail _ inLater =>
      exact unrefused forest (List.mem_cons_of_mem _ (List.mem_cons_of_mem _ inLater))

/-- A tree in which the walk finds no condition breaks none by a node of
its own. -/
-- spec: syntax.peg
theorem firstCondition_none_unrefused {tree : DerivationTree}
    (noCondition : firstCondition dialect tree = none) : tree.unrefusedNodes dialect = true := by
  unfold firstCondition at noCondition
  have walked : firstConditionWalk dialect [.cons tree .nil] none = none := by
    cases walk : firstConditionWalk dialect [.cons tree .nil] none with
    | none => rfl
    | some pair => rw [walk] at noCondition; cases noCondition
  have unrefused := (firstConditionWalk_none _ _ walked).2 (.cons tree .nil) (by simp)
  simp only [DerivationForest.unrefusedNodes, Bool.and_true] at unrefused
  exact unrefused

/-! ## The nesting bound and the placement -/

section Nesting

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken} {dialect : Dialect}
  {question : Nonterminal → Position → Nat → Prop}
  {fact : Nat → List GrammarToken → DerivationTree → Prop}

mutual

/-- Whether an expression keeps every child it derives at the depth it
was entered at: no level and no setter keyword's level among the parts
whose children it keeps, a predicate keeping none. -/
def PegExpression.flat : PegExpression → Bool
  | .terminal _ => true
  | .nonterminal _ => true
  | .sequence parts => PegExpression.flatAll parts
  | .choice alternatives => PegExpression.flatAll alternatives
  | .labeledChoice alternatives => PegExpression.flatAll alternatives
  | .star inner => inner.flat
  | .plus inner => inner.flat
  | .optional inner => inner.flat
  | .notFollowedBy _ => true
  | .followedBy _ => true
  | .throwing inner _ => inner.flat
  | .touching inner => inner.flat
  | .level _ => false
  | .opensLevel _ => false

/-- Whether every expression of a list is flat. -/
def PegExpression.flatAll : List PegExpression → Bool
  | [] => true
  | part :: later => part.flat && PegExpression.flatAll later

end

/-- Whether an expression is one level around a flat one, alone or
beside a lookahead: the shape of every alternative whose node opens one
level around all its children. -/
def PegExpression.wrapped : PegExpression → Bool
  | .level inner => inner.flat
  | .sequence [.followedBy _, .level inner] => inner.flat
  | .sequence [.level inner, .throwing (.followedBy _) _] => inner.flat
  | _ => false

/-- Children that nest within the limit from `depth`. -/
def ShallowAt (depth : Nat) (children : List DerivationTree) : Prop :=
  ∀ child ∈ children, depth + nestingDepth child ≤ nestingLimit

/-- The children a success answers extend those it was handed. -/
def Result.Extends (accumulated : List DerivationTree) : Result → Prop
  | .success children _ _ => ∃ found, children = found ++ accumulated
  | _ => True

theorem EvaluatesSequence.children_extend {parts : List PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens dialect parts input depth accumulated result) :
    result.Extends accumulated :=
  match evaluated with
  | .nil => ⟨[], rfl⟩
  | .cons (children := children) (result := result) _ more => by
    have moreExtends := EvaluatesSequence.children_extend more
    cases result with
    | success =>
      obtain ⟨found, isFound⟩ := moreExtends
      exact ⟨found ++ children, by simp [isFound]⟩
    | failure => trivial
    | thrown => trivial
  | .stops (result := result) _ notRead => by
    cases result with
    | success => cases notRead
    | failure => trivial
    | thrown => trivial
termination_by structural evaluated

theorem EvaluatesStar.children_extend {inner : PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result) :
    result.Extends accumulated :=
  match evaluated with
  | .more (children := children) (result := result) _ _ again => by
    have againExtends := EvaluatesStar.children_extend again
    cases result with
    | success =>
      obtain ⟨found, isFound⟩ := againExtends
      exact ⟨found ++ children, by simp [isFound]⟩
    | failure => trivial
    | thrown => trivial
  | .unconsumed _ _ => ⟨[], rfl⟩
  | .fails _ => ⟨[], rfl⟩
  | .throws _ => trivial
termination_by structural evaluated

theorem ShallowAt.append {depth : Nat} {first second : List DerivationTree}
    (firstShallow : ShallowAt depth first) (secondShallow : ShallowAt depth second) :
    ShallowAt depth (first ++ second) := by
  intro child member
  rcases List.mem_append.mp member with inFirst | inSecond
  · exact firstShallow child inFirst
  · exact secondShallow child inSecond

/-! ### Where the run read the children -/

/-- Children read one after another from `start` to `finish`, given
last first, each `depth` levels deep on what the terminals of those
before it leave of `start`, and `fact` holding of it there. -/
def Spread (dialect : Dialect) (fact : Nat → List GrammarToken → DerivationTree → Prop)
    (depth : Nat) (start : List GrammarToken) : List DerivationTree → List GrammarToken → Prop
  | [], finish => finish = start
  | child :: earlier, finish => ∃ middle, Spread dialect fact depth start earlier middle ∧
      fact depth middle child ∧ consumeAll dialect middle child.frontier = some finish

/-- Children read one after another from `input`, in order, the first
`inside` of them at `insideDepth`, the others at `outsideDepth`, each on
what the terminals of those before it leave, and `fact` holding of each
where it stands: `PlacedChildren`'s walk, for any fact. -/
def ChildrenLaid (dialect : Dialect) (fact : Nat → List GrammarToken → DerivationTree → Prop)
    (insideDepth outsideDepth : Nat) : Nat → List GrammarToken → List DerivationTree → Prop
  | _, _, [] => True
  | inside, input, head :: tail =>
    fact (if inside = 0 then outsideDepth else insideDepth) input head ∧
      ∃ after, consumeAll dialect input head.frontier = some after ∧
        ChildrenLaid dialect fact insideDepth outsideDepth (inside - 1) after tail

theorem Spread.append {depth : Nat} {start middle : List GrammarToken}
    {earlier : List DerivationTree} (first : Spread dialect fact depth start earlier middle) :
    (later : List DerivationTree) → {finish : List GrammarToken} →
      Spread dialect fact depth middle later finish →
      Spread dialect fact depth start (later ++ earlier) finish
  | [], _, same => by
    simp only [Spread] at same
    subst same
    exact first
  | _ :: later, _, ⟨between, spread, holds, consumed⟩ =>
    ⟨between, Spread.append first later spread, holds, consumed⟩

theorem Spread.mono {other : Nat → List GrammarToken → DerivationTree → Prop}
    {depth otherDepth : Nat} {start : List GrammarToken} :
    (children : List DerivationTree) → {finish : List GrammarToken} →
      (∀ input child, child ∈ children → other otherDepth input child →
        fact depth input child) →
      Spread dialect other otherDepth start children finish →
      Spread dialect fact depth start children finish
  | [], _, _, same => same
  | _ :: earlier, _, each, ⟨between, spread, holds, consumed⟩ =>
    ⟨between, Spread.mono earlier
      (fun input child member => each input child (List.mem_cons_of_mem _ member)) spread,
      each _ _ (List.mem_cons_self ..) holds, consumed⟩

/-- Children spread inside a node's levels begin its laid children. -/
theorem Spread.laid {insideDepth outsideDepth : Nat} {start : List GrammarToken} :
    (earlier : List DerivationTree) → {middle : List GrammarToken} →
      Spread dialect fact insideDepth start earlier middle → {inside : Nat} →
      {tail : List DerivationTree} →
      ChildrenLaid dialect fact insideDepth outsideDepth inside middle tail →
      ChildrenLaid dialect fact insideDepth outsideDepth (earlier.length + inside) start
        (earlier.reverse ++ tail)
  | [], _, same, _, _, laid => by
    simp only [Spread] at same
    subst same
    simpa using laid
  | child :: earlier, _, ⟨between, spread, holds, consumed⟩, inside, tail, laid => by
    have extended := Spread.laid earlier spread (inside := inside + 1) (tail := child :: tail)
      ⟨by simpa using holds, _, consumed, by simpa using laid⟩
    simpa [Nat.add_assoc, Nat.add_comm 1 inside] using extended

/-- Children spread beside a node's levels end its laid children. -/
theorem Spread.laid_outside {insideDepth outsideDepth : Nat} {start : List GrammarToken} :
    (earlier : List DerivationTree) → {middle : List GrammarToken} →
      Spread dialect fact outsideDepth start earlier middle → {tail : List DerivationTree} →
      ChildrenLaid dialect fact insideDepth outsideDepth 0 middle tail →
      ChildrenLaid dialect fact insideDepth outsideDepth 0 start (earlier.reverse ++ tail)
  | [], _, same, _, laid => by
    simp only [Spread] at same
    subst same
    simpa using laid
  | child :: earlier, _, ⟨between, spread, holds, consumed⟩, tail, laid => by
    simpa using Spread.laid_outside earlier spread (tail := child :: tail)
      ⟨by simpa using holds, _, consumed, laid⟩

theorem ChildrenLaid.members {insideDepth outsideDepth : Nat} :
    (inside : Nat) → (input : List GrammarToken) → (children : List DerivationTree) →
      ChildrenLaid dialect fact insideDepth outsideDepth inside input children →
      (∀ child ∈ children.take inside, ∃ middle, fact insideDepth middle child) ∧
        (∀ child ∈ children.drop inside, ∃ middle, fact outsideDepth middle child)
  | _, _, [], _ => ⟨fun _ member => by simp at member, fun _ member => by simp at member⟩
  | inside, input, head :: tail, ⟨holds, after, _, laid⟩ => by
    obtain ⟨insideTail, outsideTail⟩ := ChildrenLaid.members (inside - 1) after tail laid
    rcases inside with _ | inside
    · refine ⟨fun _ member => by simp at member, fun child member => ?_⟩
      simp only [List.drop_zero, List.mem_cons] at member
      rcases member with rfl | inTail
      · exact ⟨input, by simpa using holds⟩
      · exact outsideTail child (by simpa using inTail)
    · refine ⟨fun child member => ?_, fun child member => ?_⟩
      · simp only [List.take_succ_cons, List.mem_cons] at member
        rcases member with rfl | inTail
        · exact ⟨input, by simpa using holds⟩
        · exact insideTail child (by simpa using inTail)
      · exact outsideTail child (by simpa using member)

/-- What the run gives of a node: its levels fit from `depth`, and its
children are laid inside them or beside them from `input`, as
`nestingDepth` and `Placed` count them. -/
def NodeLaid (dialect : Dialect) (fact : Nat → List GrammarToken → DerivationTree → Prop)
    (depth : Nat) (input : List GrammarToken) (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) : Prop :=
  depth + nestingWeight nonterminal alternative children ≤ nestingLimit ∧
    ChildrenLaid dialect fact (depth + nestingWeight nonterminal alternative children) depth
      (insideCount nonterminal alternative children.toList) input children.toList

/-- What a success of a nonterminal standing in a reading must give, for
every call entered within the limit whose tree weighs less than `size`,
wherever `question` holds
at every evaluation its run reaches: `fact` of its tree, where it was
entered, and the input it leaves after reading the tree's terminals; and
`fact` of every terminal read within the limit. -/
structure CallsKept (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) (question : Nonterminal → Position → Nat → Prop)
    (fact : Nat → List GrammarToken → DerivationTree → Prop) (size : Nat) : Prop where
  leaf : ∀ depth input token, depth ≤ nestingLimit → fact depth input (.leaf token)
  node : ∀ nonterminal input depth tree rest,
    depth ≤ nestingLimit → tree.walkWeight < size →
      EvaluatesNode table tokens dialect nonterminal input depth (.success tree rest) →
        AtVisited table tokens dialect question (.nonterminal nonterminal) input depth →
          fact depth (input.input tokens) tree ∧
            consumeAll dialect (input.input tokens) tree.frontier = some (rest.input tokens)

variable {size : Nat}

mutual

/-- A flat expression's success keeps its children at the depth it was
entered at, each where the run read it. -/
theorem Evaluates.flat_spread (calls : CallsKept table tokens dialect question fact size)
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (flat : expression.flat = true)
    (evaluated : Evaluates table tokens dialect expression input depth result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question expression input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    newDepth = depth ∧ Spread dialect fact depth (input.input tokens) children
        (rest.input tokens) :=
  match evaluated with
  | .terminal read => by
    cases succeeded
    refine ⟨rfl, _, rfl, calls.leaf _ _ _ within, ?_⟩
    simp [DerivationTree.frontier, consumeAll, consumeTerminal_of_matches (readAt_matches read)]
  | .terminalFails _ => by cases succeeded
  | .nonterminal (result := nodeResult) node => by
    cases nodeResult with
    | success tree treeRest =>
      simp only [NodeResult.lift, Result.success.injEq] at succeeded
      obtain ⟨rfl, rfl, rfl⟩ := succeeded
      obtain ⟨holds, consumed⟩ := calls.node _ _ _ _ _ within
        (small _ (List.mem_singleton_self _)) node asked
      exact ⟨rfl, _, rfl, holds, consumed⟩
    | failure => cases succeeded
    | thrown => cases succeeded
  | .sequence sequenceEvaluated => by
    simp only [PegExpression.flat] at flat
    exact EvaluatesSequence.flat_spread calls flat sequenceEvaluated succeeded asked within small rfl
  | .choice choiceEvaluated => by
    simp only [PegExpression.flat] at flat
    exact EvaluatesChoice.flat_spread calls flat choiceEvaluated succeeded asked within small
  | .labeledChoice labeledEvaluated => by
    simp only [PegExpression.flat] at flat
    exact EvaluatesLabeled.flat_spread calls flat labeledEvaluated succeeded asked within small
  | .star starEvaluated => by
    simp only [PegExpression.flat] at flat
    exact EvaluatesStar.flat_spread calls flat starEvaluated succeeded asked within small rfl
  | .plusMore (children := firstChildren) first consumed more => by
    simp only [PegExpression.flat] at flat
    have extended := EvaluatesStar.children_extend more
    rw [succeeded] at extended
    obtain ⟨found, isFound⟩ := extended
    obtain ⟨firstDepthIs, firstSpread⟩ := Evaluates.flat_spread calls flat first rfl
      (fun _ _ _ visits => asked _ _ _ (.plusHead first visits)) within
      (fun child member => small child (by simp [isFound, member]))
    subst firstDepthIs
    exact EvaluatesStar.flat_spread calls flat more succeeded
      (fun _ _ _ visits => asked _ _ _ (.plusTail first consumed visits)) within small
      firstSpread
  | .plusOnce first _ => by
    simp only [PegExpression.flat] at flat
    exact Evaluates.flat_spread calls flat first succeeded
      (fun _ _ _ visits => asked _ _ _ (.plusHead (succeeded ▸ first) visits)) within small
  | .plusFails _ notRead => by
    subst succeeded
    cases notRead
  | .optional inner => by
    simp only [PegExpression.flat] at flat
    rcases optionalResult_success succeeded with isSuccess | ⟨_, rfl, rfl, rfl⟩
    · exact Evaluates.flat_spread calls flat inner isSuccess
        (fun _ _ _ visits => asked _ _ _ (.optional (isSuccess ▸ inner) visits)) within small
    · exact ⟨rfl, rfl⟩
  | .notFollowedBy inner => by
    obtain ⟨rfl, rfl, rfl⟩ :=
      Evaluates.notFollowedBy_success_depth (.notFollowedBy inner) succeeded
    exact ⟨rfl, rfl⟩
  | .followedBy inner => by
    obtain ⟨rfl, rfl, rfl⟩ := Evaluates.followedBy_success_depth (.followedBy inner) succeeded
    exact ⟨rfl, rfl⟩
  | .throwing inner => by
    simp only [PegExpression.flat] at flat
    have isSuccess := throwingResult_success succeeded
    exact Evaluates.flat_spread calls flat inner isSuccess
      (fun _ _ _ visits => asked _ _ _ (.throwing (isSuccess ▸ inner) visits)) within small
  | .touching joined inner => by
    simp only [PegExpression.flat] at flat
    exact Evaluates.flat_spread calls flat inner succeeded
      (fun _ _ _ visits => asked _ _ _ (.touching joined (succeeded ▸ inner) visits)) within small
  | .touchingFails _ => by cases succeeded
  | .levelTooDeep _ => by simp [PegExpression.flat] at flat
  | .level _ _ => by simp [PegExpression.flat] at flat
  | .opensLevel _ => by simp [PegExpression.flat] at flat
termination_by structural evaluated

/-- A flat sequence's success keeps every part's children at the depth
it was entered at, after the children kept before it. -/
theorem EvaluatesSequence.flat_spread (calls : CallsKept table tokens dialect question fact size)
    {parts : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result} {start : List GrammarToken}
    (flat : PegExpression.flatAll parts = true)
    (evaluated : EvaluatesSequence table tokens dialect parts input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.sequence parts) input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size)
    (accumulatedSpread : Spread dialect fact depth start accumulated (input.input tokens)) :
    newDepth = depth ∧ Spread dialect fact depth start children (rest.input tokens) :=
  match evaluated with
  | .nil => by
    cases succeeded
    exact ⟨rfl, accumulatedSpread⟩
  | .cons (children := firstChildren) first more => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    have extended := EvaluatesSequence.children_extend more
    rw [succeeded] at extended
    obtain ⟨found, isFound⟩ := extended
    obtain ⟨firstDepthIs, firstSpread⟩ := Evaluates.flat_spread calls flat.1 first rfl
      (fun _ _ _ visits => asked _ _ _ (.sequenceHead first visits)) within
      (fun child member => small child (by simp [isFound, member]))
    subst firstDepthIs
    exact EvaluatesSequence.flat_spread calls flat.2 more succeeded
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail first visits)) within small
      (accumulatedSpread.append firstChildren firstSpread)
  | .stops _ notRead => by
    subst succeeded
    cases notRead
termination_by structural evaluated

/-- A flat choice's success is one of its alternatives'. -/
theorem EvaluatesChoice.flat_spread (calls : CallsKept table tokens dialect question fact size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (flat : PegExpression.flatAll alternatives = true)
    (evaluated : EvaluatesChoice table tokens dialect alternatives input depth result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.choice alternatives) input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    newDepth = depth ∧ Spread dialect fact depth (input.input tokens) children
        (rest.input tokens) :=
  match evaluated with
  | .nil => by cases succeeded
  | .failed firstFailed more => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact EvaluatesChoice.flat_spread calls flat.2 more succeeded
      (fun _ _ _ visits => asked _ _ _ (.choiceNext firstFailed visits)) within small
  | .decided first _ => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact Evaluates.flat_spread calls flat.1 first succeeded
      (fun _ _ _ visits => asked _ _ _ (.choiceFirst (succeeded ▸ first) visits)) within small
termination_by structural evaluated

/-- A flat labeled choice's success is one of its alternatives'. -/
theorem EvaluatesLabeled.flat_spread (calls : CallsKept table tokens dialect question fact size)
    {alternatives : List PegExpression} {input rest : Position} {depth newDepth : Nat}
    {pending : Option RefusalRule} {children : List DerivationTree} {result : Result}
    (flat : PegExpression.flatAll alternatives = true)
    (evaluated : EvaluatesLabeled table tokens dialect alternatives input depth pending result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.labeledChoice alternatives) input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    newDepth = depth ∧ Spread dialect fact depth (input.input tokens) children
        (rest.input tokens) :=
  match evaluated with
  | .nil => (labeledEnd_not_success succeeded).elim
  | .failed firstFailed more => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact EvaluatesLabeled.flat_spread calls flat.2 more succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstFailed (by simp [Result.failed])
        visits)) within small
  | .thrown firstThrown more => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact EvaluatesLabeled.flat_spread calls flat.2 more succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledNext firstThrown (by simp [Result.failed])
        visits)) within small
  | .succeeded first => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact Evaluates.flat_spread calls flat.1 first succeeded
      (fun _ _ _ visits => asked _ _ _ (.labeledFirst first visits)) within small
termination_by structural evaluated

/-- A flat repetition's success keeps every iteration's children at the
depth it was entered at, after the children kept before it. -/
theorem EvaluatesStar.flat_spread (calls : CallsKept table tokens dialect question fact size)
    {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {accumulated children : List DerivationTree} {result : Result} {start : List GrammarToken}
    (flat : inner.flat = true)
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.star inner) input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size)
    (accumulatedSpread : Spread dialect fact depth start accumulated (input.input tokens)) :
    newDepth = depth ∧ Spread dialect fact depth start children (rest.input tokens) :=
  match evaluated with
  | .more (children := firstChildren) first consumed again => by
    have extended := EvaluatesStar.children_extend again
    rw [succeeded] at extended
    obtain ⟨found, isFound⟩ := extended
    obtain ⟨firstDepthIs, firstSpread⟩ := Evaluates.flat_spread calls flat first rfl
      (fun _ _ _ visits => asked _ _ _ (.starHead first consumed visits)) within
      (fun child member => small child (by simp [isFound, member]))
    subst firstDepthIs
    exact EvaluatesStar.flat_spread calls flat again succeeded
      (fun _ _ _ visits => asked _ _ _ (.starTail first consumed visits)) within small
      (accumulatedSpread.append firstChildren firstSpread)
  | .unconsumed _ _ => by
    cases succeeded
    exact ⟨rfl, accumulatedSpread⟩
  | .fails _ => by
    cases succeeded
    exact ⟨rfl, accumulatedSpread⟩
  | .throws _ => by cases succeeded
termination_by structural evaluated

end

/-! ### A node's depth from its children's -/

theorem deepest_le {bound : Nat} {depths : List Nat} (each : ∀ depth ∈ depths, depth ≤ bound) :
    deepest depths ≤ bound := by
  unfold deepest
  have general : ∀ (start : Nat), start ≤ bound → depths.foldl max start ≤ bound := by
    induction depths with
    | nil => intro start atMost; exact atMost
    | cons head tail inductionHypothesis =>
      intro start atMost
      simp only [List.foldl_cons]
      exact inductionHypothesis (fun depth member => each depth (List.mem_cons_of_mem _ member))
        _ (Nat.max_le.mpr ⟨atMost, each head (List.mem_cons_self ..)⟩)
  exact general 0 (Nat.zero_le _)

/-- A node nests within the limit from `depth` where its levels do and
its children laid inside them and beside them do from where they
stand. -/
theorem nestingDepth_node_of_laid {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {depth : Nat} {input : List GrammarToken}
    (laid : NodeLaid dialect (fun depth _ child => depth + nestingDepth child ≤ nestingLimit) depth
      input nonterminal alternative children) :
    depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit := by
  obtain ⟨weightFits, laid⟩ := laid
  obtain ⟨insideFit, outsideFit⟩ := ChildrenLaid.members _ _ _ laid
  rw [nestingDepth]
  generalize insideCount nonterminal alternative children.toList = count at insideFit outsideFit ⊢
  generalize nestingWeight nonterminal alternative children = weight at weightFits insideFit ⊢
  have bounded : deepest (contributions weight count (childDepths children)) ≤
      nestingLimit - depth := by
    apply deepest_le
    intro reach member
    unfold contributions at member
    rw [childDepths_eq_map] at member
    rcases List.mem_append.mp member with taken | dropped
    · rw [← List.map_take] at taken
      obtain ⟨childDepth, inTaken, rfl⟩ := List.mem_map.mp taken
      obtain ⟨child, inChildren, rfl⟩ := List.mem_map.mp inTaken
      obtain ⟨_, fits⟩ := insideFit child inChildren
      omega
    · rw [← List.map_drop] at dropped
      obtain ⟨child, inChildren, rfl⟩ := List.mem_map.mp dropped
      obtain ⟨_, fits⟩ := outsideFit child inChildren
      omega
  omega

/-! ### The levels around a flat expression -/

theorem levelResult_success_depth {depth newDepth : Nat} {result : Result}
    {children : List DerivationTree} {rest : Position}
    (succeeded : levelResult depth result = .success children rest newDepth) :
    newDepth = depth ∧ ∃ innerDepth, result = .success children rest innerDepth := by
  cases result <;> simp_all [levelResult]

/-- One level around a flat expression: its children stand one level
deeper, each where the run read it, and the level fits. -/
theorem Evaluates.level_flat_spread (calls : CallsKept table tokens dialect question fact size)
    {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (flat : inner.flat = true)
    (evaluated : Evaluates table tokens dialect (.level inner) input depth result)
    (succeeded : result = .success children rest newDepth)
    (asked : AtVisited table tokens dialect question (.level inner) input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    depth < nestingLimit ∧ newDepth = depth ∧
      Spread dialect fact (depth + 1) (input.input tokens) children (rest.input tokens) := by
  cases evaluated with
  | levelTooDeep => cases succeeded
  | level within innerEvaluated =>
    obtain ⟨isDepth, innerDepth, isSuccess⟩ := levelResult_success_depth succeeded
    subst isSuccess
    obtain ⟨_, spread⟩ := Evaluates.flat_spread calls flat innerEvaluated rfl
      (fun _ _ _ visits => asked _ _ _ (.level within innerEvaluated visits)) (by omega) small
    exact ⟨by omega, isDepth, spread⟩

/-- A wrapped expression's success: its children stand one level
deeper, each where the run read it, the level fits, and the depth after
it is the one it was entered at. -/
theorem Evaluates.wrapped_spread (calls : CallsKept table tokens dialect question fact size)
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (wrapped : expression.wrapped = true)
    (evaluated : Evaluates table tokens dialect expression input depth
        (.success children rest newDepth))
    (asked : AtVisited table tokens dialect question expression input depth)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    depth < nestingLimit ∧ newDepth = depth ∧
      Spread dialect fact (depth + 1) (input.input tokens) children (rest.input tokens) := by
  unfold PegExpression.wrapped at wrapped
  split at wrapped
  · exact Evaluates.level_flat_spread calls wrapped evaluated rfl asked small
  · obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨levelChildren, levelRest, levelDepth, levelEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success more rfl
    obtain ⟨childrenIs, restIs, depthIs⟩ := EvaluatesSequence.nil_success ended rfl
    obtain ⟨rfl, rfl, rfl⟩ := Evaluates.followedBy_success_depth aheadEvaluated rfl
    simp only [List.append_nil] at childrenIs
    subst childrenIs restIs
    obtain ⟨fits, levelDepthIs, spread⟩ := Evaluates.level_flat_spread calls wrapped
      levelEvaluated rfl
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail aheadEvaluated (.sequenceHead levelEvaluated
        visits))) small
    exact ⟨fits, by omega, spread⟩
  · obtain ⟨levelChildren, levelRest, levelDepth, levelEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success more rfl
    obtain ⟨childrenIs, restIs, depthIs⟩ := EvaluatesSequence.nil_success ended rfl
    obtain ⟨rfl, rfl, rfl⟩ :=
      Evaluates.followedBy_success_depth (Evaluates.throwing_success aheadEvaluated rfl) rfl
    simp only [List.append_nil, List.nil_append] at childrenIs
    subst childrenIs restIs
    obtain ⟨fits, levelDepthIs, spread⟩ := Evaluates.level_flat_spread calls wrapped
      levelEvaluated rfl (fun _ _ _ visits => asked _ _ _ (.sequenceHead levelEvaluated visits))
      small
    exact ⟨fits, by omega, spread⟩
  · cases wrapped

/-! ### The setter keywords' levels -/

/-- What a repetition of setter keywords, each opening a level, gives
where it succeeds: the keywords read, last first, before the children it
was handed, each where the run read it, each level fitting, the depth
after them one deeper for each. -/
def Result.SettersFrom (tokens : Array GrammarToken) (dialect : Dialect) (depth : Nat)
    (input : Position) (accumulated : List DerivationTree) : Result → Prop
  | .success children rest newDepth =>
    depth ≤ nestingLimit →
      ∃ found, children = found ++ accumulated ∧
        (∀ child ∈ found, ∃ token, child = .leaf token ∧ token.kind = .setterKeyword) ∧
        newDepth = depth + found.length ∧ newDepth ≤ nestingLimit ∧
        Spread dialect (fun _ _ _ => True) 0 (input.input tokens) found (rest.input tokens)
  | _ => True

theorem opensLevelResult_success_depth {newDepth : Nat} {result : Result}
    {children : List DerivationTree} {rest : Position}
    (succeeded : opensLevelResult result = .success children rest newDepth) :
    ∃ innerDepth, result = .success children rest innerDepth ∧ innerDepth < nestingLimit ∧
      newDepth = innerDepth + 1 := by
  cases result with
  | success innerChildren innerRest innerDepth =>
    simp only [opensLevelResult] at succeeded
    split at succeeded
    · cases succeeded
    · rename_i fits
      cases succeeded
      exact ⟨innerDepth, rfl, by omega, rfl⟩
  | failure => cases succeeded
  | thrown => cases succeeded

/-- A setter keyword opening a level: the keyword read, the level
fitting, one level deeper after it. -/
theorem Evaluates.setter_success {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens dialect (.opensLevel (.token .setterKeyword)) input
        depth result)
    (succeeded : result = .success children rest newDepth) :
    ∃ token, children = [.leaf token] ∧ token.kind = .setterKeyword ∧ depth < nestingLimit ∧
      newDepth = depth + 1 ∧
      consumeAll dialect (input.input tokens) (DerivationTree.leaf token).frontier =
        some (rest.input tokens) := by
  cases evaluated with
  | opensLevel innerEvaluated =>
    obtain ⟨innerDepth, isSuccess, fits, isDepth⟩ := opensLevelResult_success_depth succeeded
    subst isSuccess
    cases innerEvaluated with
    | terminal read =>
      have accepted := (readAt_some_whole (by decide) read).2
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      refine ⟨_, rfl, accepted, fits, isDepth, ?_⟩
      simp [DerivationTree.frontier, consumeAll,
        consumeTerminal_of_matches (readAt_matches read)]

theorem EvaluatesStar.setters {inner : PegExpression} {input : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (isSetter : inner = .opensLevel (.token .setterKeyword))
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result) :
    result.SettersFrom tokens dialect depth input accumulated :=
  match evaluated with
  | .more (children := firstChildren) (result := starResult) first _ again => by
    have againSetters := EvaluatesStar.setters isSetter again
    subst isSetter
    cases starResult with
    | success children rest newDepth =>
      intro within
      obtain ⟨token, rfl, isKind, fits, firstDepthIs, consumed⟩ :=
        Evaluates.setter_success first rfl
      subst firstDepthIs
      obtain ⟨found, rfl, setterLeaves, newDepthIs, newFits, foundSpread⟩ :=
        againSetters (by omega)
      refine ⟨found ++ [.leaf token], by simp, ?_, by simp; omega, newFits,
        Spread.append (earlier := [.leaf token]) ⟨_, rfl, trivial, consumed⟩ found
          foundSpread⟩
      intro child member
      rcases List.mem_append.mp member with inFound | isToken
      · exact setterLeaves child inFound
      · simp only [List.mem_singleton] at isToken
        subst isToken
        exact ⟨token, rfl, isKind⟩
    | failure => trivial
    | thrown => trivial
  | .unconsumed _ _
  | .fails _ => by
    intro within
    exact ⟨[], rfl, (fun _ member => by cases member), rfl, within, rfl⟩
  | .throws _ => trivial
termination_by structural evaluated

end Nesting

/-! ### The nodes that open levels of their own -/

section Nodes

variable {tokens : Array GrammarToken} {dialect : Dialect} {size : Nat}

/-- A nonterminal's success is a node. -/
theorem EvaluatesNode.success_node {nonterminal : Nonterminal} {input rest : Position}
    {depth : Nat} {tree : DerivationTree}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect nonterminal input depth
      (.success tree rest)) :
    tree.leafToken = none := by
  obtain ⟨_, _, _, _, _, _, _, rfl, _⟩ := EvaluatesAlternatives.success_alternative evaluated rfl
  rfl

theorem setter_leaves_counted {found : List DerivationTree}
    (setterLeaves : ∀ child ∈ found, ∃ token, child = .leaf token ∧ token.kind = .setterKeyword) :
    ((found.filterMap DerivationTree.leafToken).filter
      fun token => token.kind == .setterKeyword).length = found.length := by
  induction found with
  | nil => rfl
  | cons head tail inductionHypothesis =>
    obtain ⟨token, rfl, isKind⟩ := setterLeaves head (List.mem_cons_self ..)
    have tailCounted := inductionHypothesis
      (fun child member => setterLeaves child (List.mem_cons_of_mem _ member))
    simp [DerivationTree.leafToken, isKind, tailCounted]

/-- Children spread at one depth are a node's laid children, all inside
its levels, at any node but an outer send's. -/
theorem laid_of_spread {nonterminal : Nonterminal} {alternative insideDepth depth : Nat}
    {children : List DerivationTree} {input finish : List GrammarToken}
    (notOuterSend : nonterminal ≠ .outerSend)
    (spread : Spread dialect fact insideDepth input children finish) :
    ChildrenLaid dialect fact insideDepth depth
      (insideCount nonterminal alternative (DerivationForest.ofReversed children .nil).toList) input
      (DerivationForest.ofReversed children .nil).toList := by
  have laid :=
    Spread.laid children spread (inside := 0) (tail := []) (outsideDepth := depth) trivial
  have counted :
      insideCount nonterminal alternative (DerivationForest.ofReversed children .nil).toList =
      children.length := by
    cases nonterminal <;> simp_all [insideCount, DerivationForest.ofReversed_toList,
      DerivationForest.toList]
  rw [counted, DerivationForest.ofReversed_toList]
  simpa [DerivationForest.toList] using laid

/-- An expression: its setter keywords open a level each, which fit, and
its send and the keywords stand inside all of them, each where the run
read it. -/
theorem expression_laid
    (calls : CallsKept (grammarTable dialect) tokens dialect question fact size) {alternative : Nat}
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (found : (grammarTable dialect .expression).alternativesOf.1[alternative]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    NodeLaid dialect fact depth (input.input tokens) .expression alternative
      (.ofReversed children .nil) := by
  unfold NodeLaid
  simp only [grammarTable, PegExpression.alternativesOf] at found
  rcases alternative with _ | alternative
  · simp only [List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    obtain ⟨starChildren, starRest, starDepth, starEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨sendChildren, sendRest, sendDepth, sendEvaluated, afterSend⟩ :=
      EvaluatesSequence.cons_success more rfl
    obtain ⟨setterChildren, setterRest, setterDepth, setterEvaluated, afterSetter⟩ :=
      EvaluatesSequence.cons_success afterSend rfl
    obtain ⟨eventualChildren, eventualRest, eventualDepth, eventualEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success afterSetter rfl
    obtain ⟨childrenIs, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
    obtain ⟨rfl, rfl, _⟩ :=
      Evaluates.notFollowedBy_success_depth (Evaluates.throwing_success setterEvaluated rfl) rfl
    obtain ⟨rfl, rfl, _⟩ :=
      Evaluates.notFollowedBy_success_depth (Evaluates.throwing_success eventualEvaluated rfl) rfl
    subst restIs
    have setters : Result.SettersFrom tokens dialect depth input []
        (.success starChildren starRest starDepth) := by
      cases starEvaluated with
      | star repetition => exact EvaluatesStar.setters rfl repetition
    obtain ⟨setterLeavesFound, starChildrenIs, setterLeaves, starDepthIs, starFits,
      settersSpread⟩ :=
      setters within
    obtain ⟨tree, node, rfl⟩ := Evaluates.nonterminal_success sendEvaluated rfl
    simp only [List.append_nil, List.nil_append, List.singleton_append, starChildrenIs] at childrenIs
    subst childrenIs
    have isNode := EvaluatesNode.success_node node
    obtain ⟨treeHolds, treeConsumed⟩ := calls.node _ _ _ _ _ starFits
      (small tree (List.mem_cons_self ..)) node
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail starEvaluated
        (.sequenceHead sendEvaluated visits)))
    have weightIs : nestingWeight .expression 0
        (.ofReversed (tree :: setterLeavesFound) .nil) = setterLeavesFound.length := by
      simp only [nestingWeight, DerivationForest.leaves, DerivationForest.ofReversed_toList,
        DerivationForest.toList, List.reverse_cons, List.append_nil, List.filterMap_append,
        List.filterMap_cons, isNode, List.filterMap_nil, List.filterMap_reverse,
        List.filter_reverse, List.length_reverse]
      exact setter_leaves_counted setterLeaves
    rw [weightIs]
    subst starDepthIs
    refine ⟨starFits, laid_of_spread (by decide) ⟨_, ?_, treeHolds, treeConsumed⟩⟩
    refine Spread.mono setterLeavesFound (fun _ child member _ => ?_) settersSpread
    obtain ⟨token, rfl, _⟩ := setterLeaves child member
    exact calls.leaf _ _ _ starFits
  · simp at found

/-! ### A forest's children -/

theorem takeWhile_length_of_stop {predicate : DerivationTree → Bool} {stop : DerivationTree}
    (stops : predicate stop = false) :
    (before after : List DerivationTree) → (∀ child ∈ before, predicate child = true) →
      (List.takeWhile predicate (before ++ stop :: after)).length = before.length
  | [], after, _ => by simp [stops]
  | head :: before, after, taken => by
    simp only [List.cons_append, List.takeWhile_cons, taken head (List.mem_cons_self ..),
      ite_true, List.length_cons]
    rw [takeWhile_length_of_stop stops before after
      (fun child member => taken child (List.mem_cons_of_mem _ member))]

/-! ### The shapes the nesting depth follows -/

/-- Whether an alternative's levels are where its node's nesting weight
says: none where the weight is 0, one around everything where it is 1,
the setter keywords and the outer send's levels proved on their own. -/
def nestingShape (nonterminal : Nonterminal) (alternative : Nat) (expression : PegExpression) :
    Bool :=
  decide (nonterminal = .expression) || decide (nonterminal = .outerSend) ||
    (nestingWeight nonterminal alternative .nil == 0 && expression.flat) ||
    (nestingWeight nonterminal alternative .nil == 1 && expression.wrapped)

/-- Whether every alternative of every production has its shape. -/
def nestingShapes (table : Nonterminal → PegExpression) : Bool :=
  allNonterminals.all fun nonterminal =>
    (table nonterminal).alternativesOf.1.zipIdx.all fun (expression, alternative) =>
      nestingShape nonterminal alternative expression

/-- The book's PEG opens its levels where the nesting depth counts them,
in both dialects: the kernel checks every alternative. -/
-- spec: syntax.nesting-limit
theorem grammarTable_nestingShapes :
    nestingShapes (grammarTable .newspeak3) = true ∧
      nestingShapes (grammarTable .newspeakNext) = true := by
  decide +kernel

theorem grammarTable_nestingShape (dialect : Dialect) {nonterminal : Nonterminal}
    {alternative : Nat} {expression : PegExpression}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression) :
    nestingShape nonterminal alternative expression = true := by
  have shapes : nestingShapes (grammarTable dialect) = true := by
    cases dialect
    · exact grammarTable_nestingShapes.1
    · exact grammarTable_nestingShapes.2
  simp only [nestingShapes, List.all_eq_true] at shapes
  have listed := shapes nonterminal
    (List.mem_of_getElem? (allNonterminals_index nonterminal))
  exact listed (expression, alternative) (List.mem_zipIdx_iff_getElem?.mpr found)

theorem nestingWeight_of_ne_expression {nonterminal : Nonterminal} {alternative : Nat}
    (children : DerivationForest) (notExpression : nonterminal ≠ .expression) :
    nestingWeight nonterminal alternative children = nestingWeight nonterminal alternative .nil := by
  cases nonterminal <;> simp_all [nestingWeight]

end Nodes

/-! ### The outer send's levels -/

section Kept

variable {tokens : Array GrammarToken} {dialect : Dialect} {size : Nat}

/-- An outer send: `outer` and its type arguments stand inside its
level, the class's name and its type arguments beside it, since the
name is no reserved word, each where the run read it. -/
theorem outerSend_laid
    (calls : CallsKept (grammarTable dialect) tokens dialect question fact size) {alternative : Nat}
    {expression : PegExpression} {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (found : (grammarTable dialect .outerSend).alternativesOf.1[alternative]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    NodeLaid dialect fact depth (input.input tokens) .outerSend alternative
      (.ofReversed children .nil) := by
  unfold NodeLaid
  simp only [grammarTable, PegExpression.alternativesOf] at found
  rcases alternative with _ | alternative
  · simp only [List.getElem?_cons_zero, Option.some.injEq] at found
    subst found
    obtain ⟨levelChildren, levelRest, levelDepth, levelEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨nameChildren, nameRest, nameDepth, nameEvaluated, afterName⟩ :=
      EvaluatesSequence.cons_success more rfl
    obtain ⟨argumentChildren, argumentRest, argumentDepth, argumentEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success afterName rfl
    obtain ⟨childrenIs, restIs, _⟩ := EvaluatesSequence.nil_success ended rfl
    subst childrenIs restIs
    obtain ⟨fits, levelDepthIs, levelSpread⟩ :=
      Evaluates.level_flat_spread calls (by decide) levelEvaluated rfl
        (fun _ _ _ visits => asked _ _ _ (.sequenceHead levelEvaluated visits))
        (fun child member => small child (by simp [member]))
    subst levelDepthIs
    obtain ⟨nameDepthIs, nameSpread⟩ :=
      Evaluates.flat_spread calls (by decide) nameEvaluated rfl
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail levelEvaluated
        (.sequenceHead nameEvaluated visits))) within
      (fun child member => small child (by simp [member]))
    subst nameDepthIs
    obtain ⟨_, argumentSpread⟩ := Evaluates.flat_spread calls (by decide) argumentEvaluated rfl
      (fun _ _ _ visits => asked _ _ _ (.sequenceTail levelEvaluated
        (.sequenceTail nameEvaluated (.sequenceHead argumentEvaluated visits)))) within
      (fun child member => small child (by simp [member]))
    obtain ⟨name, _, rfl⟩ :=
      Evaluates.terminal_success (Evaluates.throwing_success nameEvaluated rfl) rfl
    obtain ⟨innerDepth, innerEvaluated⟩ := Evaluates.level_success levelEvaluated rfl
    obtain ⟨wordChildren, wordRest, wordDepth, wordEvaluated, afterWord⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success innerEvaluated) rfl
    obtain ⟨optionalChildren, optionalRest, optionalDepth, optionalEvaluated, innerEnded⟩ :=
      EvaluatesSequence.cons_success afterWord rfl
    obtain ⟨levelChildrenIs, _, _⟩ := EvaluatesSequence.nil_success innerEnded rfl
    subst levelChildrenIs
    obtain ⟨outerWord, wordRead, rfl⟩ := Evaluates.terminal_success wordEvaluated rfl
    simp only [List.append_nil, List.singleton_append] at levelSpread ⊢
    have optionalNodes : ∀ child ∈ optionalChildren.reverse ++ DerivationTree.leaf name ::
        argumentChildren.reverse,
        child ∈ optionalChildren.reverse → child.leafToken.isNone = true := by
      intro child _ member
      rcases Evaluates.optional_success optionalEvaluated rfl with
        present | ⟨_, rfl, _, _⟩
      · obtain ⟨tree, node, rfl⟩ := Evaluates.nonterminal_success present rfl
        simp only [List.reverse_singleton, List.mem_singleton] at member
        rw [member, EvaluatesNode.success_node node]
        rfl
      · cases member
    have weightIs : nestingWeight .outerSend 0
        (.ofReversed (argumentChildren ++ DerivationTree.leaf name ::
          (optionalChildren ++ [.leaf outerWord])) .nil) = 1 := rfl
    have split : (DerivationForest.ofReversed (argumentChildren ++ DerivationTree.leaf name ::
        (optionalChildren ++ [.leaf outerWord])) .nil).toList =
        (optionalChildren ++ [DerivationTree.leaf outerWord]).reverse ++
          ((argumentChildren ++ [DerivationTree.leaf name]).reverse ++ []) := by
      simp [DerivationForest.ofReversed_toList, DerivationForest.toList]
    have counted : insideCount .outerSend 0
        (DerivationForest.ofReversed (argumentChildren ++ DerivationTree.leaf name ::
          (optionalChildren ++ [.leaf outerWord])) .nil).toList =
        (optionalChildren ++ [DerivationTree.leaf outerWord]).length + 0 := by
      rw [split]
      simp only [List.reverse_append, List.reverse_cons, List.reverse_nil, List.nil_append,
        List.append_nil, List.cons_append, insideCount, List.length_append,
        List.length_singleton]
      rw [takeWhile_length_of_stop (by simp [DerivationTree.leafToken]) _ _
        (fun child member => optionalNodes child (List.mem_append_left _ member) member)]
      simp
    rw [weightIs, counted, split]
    refine ⟨by omega, Spread.laid _ levelSpread
      (Spread.laid_outside _ (nameSpread.append argumentChildren argumentSpread) trivial)⟩
  · simp at found

/-! ### Every node -/

/-- A node the PEG built: its levels fit, and its children are laid
inside them or beside them, each at the depth and on the input the run
evaluated it at, where their calls say what holds of them. -/
theorem node_laid (calls : CallsKept (grammarTable dialect) tokens dialect question fact size)
    {nonterminal : Nonterminal} {alternative : Nat} {expression : PegExpression}
    {input rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (asked : AtVisited (grammarTable dialect) tokens dialect question expression input depth)
    (within : depth ≤ nestingLimit)
    (small : ∀ child ∈ children, child.walkWeight < size) :
    NodeLaid dialect fact depth (input.input tokens) nonterminal alternative
      (.ofReversed children .nil) := by
  unfold NodeLaid
  by_cases isExpression : nonterminal = .expression
  · subst isExpression
    exact expression_laid calls found evaluated asked within small
  by_cases isOuterSend : nonterminal = .outerSend
  · subst isOuterSend
    exact outerSend_laid calls found evaluated asked within small
  have shape := grammarTable_nestingShape dialect found
  have weightIs := nestingWeight_of_ne_expression (alternative := alternative)
    (.ofReversed children .nil) isExpression
  simp only [nestingShape, isExpression, isOuterSend, decide_false, Bool.false_or,
    Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at shape
  rw [weightIs]
  rcases shape with ⟨weightZero, flat⟩ | ⟨weightOne, wrapped⟩
  · obtain ⟨_, spread⟩ := Evaluates.flat_spread calls flat evaluated rfl asked within small
    rw [weightZero, Nat.add_zero]
    exact ⟨within, laid_of_spread isOuterSend spread⟩
  · obtain ⟨fits, _, spread⟩ := Evaluates.wrapped_spread calls wrapped evaluated asked small
    rw [weightOne]
    exact ⟨fits, laid_of_spread isOuterSend spread⟩

/-- What holds of every success of a nonterminal entered within the
limit, wherever `question` holds at what its run reaches: `fact`, where it holds of
every terminal and of every node whose levels fit and whose children are
laid where the run evaluated them. By induction on the tree's weight. -/
theorem calls_kept
    (leaf : ∀ depth input token, depth ≤ nestingLimit → fact depth input (.leaf token))
    (assemble : ∀ nonterminal alternative children input depth rest,
      EvaluatesNode (grammarTable dialect) tokens dialect nonterminal input depth
        (.success (.node nonterminal alternative (.ofReversed children .nil)) rest) →
      AtVisited (grammarTable dialect) tokens dialect question (.nonterminal nonterminal)
          input depth →
      NodeLaid dialect fact depth (input.input tokens) nonterminal alternative
        (.ofReversed children .nil) →
      fact depth (input.input tokens) (.node nonterminal alternative (.ofReversed children .nil))) :
    ∀ size, CallsKept (grammarTable dialect) tokens dialect question fact size
  | 0 => ⟨leaf, fun _ _ _ _ _ _ small => absurd small (Nat.not_lt_zero _)⟩
  | size + 1 => ⟨leaf, fun _ _ _ tree _ within small node asked => by
    obtain ⟨alternative, expression, children, _, _, found, evaluated, rfl, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    simp only [DerivationTree.walkWeight] at small
    have laid := node_laid (calls_kept leaf assemble size) found evaluated
      (fun _ _ _ visits => asked _ _ _ (.inside node found evaluated visits)) within
      (fun child member => by
        have lighter := DerivationForest.walkWeight_ofReversed_lt children .nil member
        omega)
    exact ⟨assemble _ _ _ _ _ _ node asked laid,
      Derives.consumes (evaluatesNode_derives node)⟩⟩

/-- Every success of a nonterminal entered within the limit nests
within it (`r[syntax.nesting-limit]`): the PEG's levels are the nesting
depth's. -/
-- spec: syntax.nesting-limit
theorem calls_shallow (dialect : Dialect) (tokens : Array GrammarToken) :
    ∀ size, CallsKept (grammarTable dialect) tokens dialect (fun _ _ _ => True)
      (fun depth _ tree => depth + nestingDepth tree ≤ nestingLimit) size :=
  calls_kept (fun _ _ _ within => by simpa [nestingDepth] using within)
    fun _ _ _ _ _ _ _ _ laid => nestingDepth_node_of_laid laid

theorem PlacedChildren.of_laid {readings : Readings} {insideDepth outsideDepth : Nat} :
    (children : DerivationForest) → (inside : Nat) → (input : List GrammarToken) →
      ChildrenLaid dialect (Placed readings dialect) insideDepth outsideDepth inside input
        children.toList →
      PlacedChildren readings dialect insideDepth outsideDepth inside input children
  | .nil, _, _, _ => trivial
  | .cons _ tail, inside, _, ⟨placed, after, consumed, laid⟩ =>
    ⟨placed, after, consumed, PlacedChildren.of_laid tail (inside - 1) after laid⟩

/-- Where a nonterminal's success took its second alternative, the PEG
took it as `SecondTaken` says. -/
theorem EvaluatesNode.secondTaken {nonterminal : Nonterminal} {input rest : Position}
    {depth : Nat} {children : DerivationForest}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens dialect nonterminal input depth
      (.success (.node nonterminal 1 children) rest)) :
    SecondTaken dialect tokens nonterminal input depth := by
  obtain ⟨alternative, second, _, _, _, found, secondEvaluated, isTree, earlierFailed⟩ :=
    EvaluatesAlternatives.success_alternative evaluated rfl
  cases isTree
  obtain ⟨first, firstResult, firstFound, firstEvaluated, firstFailed⟩ :=
    earlierFailed 0 (Nat.le_refl 0) Nat.zero_lt_one
  exact ⟨first, second, firstResult, _, _, _, firstFound, firstEvaluated, firstFailed, found,
    secondEvaluated⟩

/-- Every success of a nonterminal entered within the limit is placed
where the run evaluated it, wherever the first alternative is excluded within the
limit at what its run reaches (`FirstAlternativeExcluded`): each node
with a negative premise stands at the depth and on the input of the
evaluation that built it, the question asked there its premise. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem calls_placed (dialect : Dialect) (tokens : Array GrammarToken) (readings : Readings) :
    ∀ size, CallsKept (grammarTable dialect) tokens dialect
      (FirstAlternativeExcluded dialect tokens readings) (Placed readings dialect) size :=
  calls_kept (fun _ _ _ _ => trivial)
    fun nonterminal alternative _ _ _ _ node asked ⟨_, laid⟩ =>
    ⟨fun premise => by
      have isSecond : alternative = 1 := by
        cases nonterminal <;> rcases alternative with _ | _ | alternative <;>
          simp_all [hasNegativePremise]
      subst isSecond
      exact asked _ _ _ .node premise (EvaluatesNode.secondTaken node),
      PlacedChildren.of_laid _ _ _ laid⟩

end Kept

/-- What `parse` accepts nests no deeper than the limit
(`r[syntax.nesting-limit]`, obligation (d)'s soundness half): its run
enters no level past the limit. -/
-- spec: syntax.nesting-limit
theorem parse_shallow {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (accepted : parse dialect start tokens = .success tree rest) :
    nestingDepth tree ≤ nestingLimit := by
  obtain ⟨_, _, _, _, _, _, evaluated⟩ := parse_evaluates accepted
  have shallow := ((calls_shallow dialect tokens.toArray (tree.walkWeight + 1)).node _ _ 0 tree _
    (Nat.zero_le _) (Nat.lt_succ_self _) evaluated fun _ _ _ _ => trivial).1
  simpa using shallow

/-- What `parse` accepts is placed, every node with a negative premise
standing at the depth and on the input the PEG evaluated it at, wherever
the first alternative is excluded within the limit at what its run
reaches (`FirstAlternativeExcluded`). -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem parse_placed {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (premises : AtVisited (grammarTable dialect) tokens.toArray dialect
      (FirstAlternativeExcluded dialect tokens.toArray (readingsBelow (inputWeight tokens + 1)))
      (.nonterminal start) ⟨[], 0⟩ 0)
    (accepted : parse dialect start tokens = .success tree rest) :
    Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree := by
  obtain ⟨_, _, _, _, _, _, evaluated⟩ := parse_evaluates accepted
  have placed := ((calls_placed dialect tokens.toArray (readingsBelow (inputWeight tokens + 1))
    (tree.walkWeight + 1)).node _ _ 0 tree _ (Nat.zero_le _) (Nat.lt_succ_self _) evaluated
    premises).1
  simpa [Position.input] using placed

/-- What `parse` accepts is valid, wherever the first alternative is
excluded within the limit at what its run reaches
(`FirstAlternativeExcluded`; `Exclusion.lean`, `parse_sound`):
it derives (`parse_derived`), is placed (`parse_placed`) and nests no
deeper than the limit (`parse_shallow`). -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
theorem parse_valid_of {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (startSymbol : isStartSymbol start = true)
    (premises : AtVisited (grammarTable dialect) tokens.toArray dialect
      (FirstAlternativeExcluded dialect tokens.toArray (readingsBelow (inputWeight tokens + 1)))
      (.nonterminal start) ⟨[], 0⟩ 0)
    (accepted : parse dialect start tokens = .success tree rest) :
    ∃ last, rest = [last] ∧ Valid dialect start tokens tree := by
  obtain ⟨last, restIs, isEnd, noCondition, derived⟩ := parse_derived accepted
  exact ⟨last, restIs, startSymbol, last, isEnd, derived, parse_placed premises accepted,
    WellFormed.of_check (firstCondition_none_unrefused noCondition) (parse_shallow accepted)⟩

end FormalModel.Grammar
