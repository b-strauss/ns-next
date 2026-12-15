import FormalModel.Grammar.Semantics

/-!
# The interpreter computes the PEG's meaning

`evaluate` and its frame loop (`step`, `descend`, `unwind`,
`resolveLayers`, `assemble`; `Peg.lean`) answer what the big-step
relation `Evaluates` says an expression answers (`Semantics.lean`): the
weight the interpreter carries, the rank bound it measures termination
by and the stack of frames it runs a nonterminal's own tail call on
change nothing the relation sees (`interpreter_sound`). Since
the relation is deterministic (`Evaluates.deterministic`), the
interpreter's answer is the relation's one answer
(`evaluatesNode_eq_step`).

The theorem holds of an admissible table (`Admits`): Ford's
well-formedness, which `grammarTable_admissible` checks for the book's
PEG, says that a call the rank bound refuses is never made, so that the
interpreter's failure there, which the relation does not have, never
happens; and a production has at least one alternative. A frame waiting
for its tail call is read as what its alternative answers once the call
has answered (`FrameSound`): the descent into the alternative proves it,
and the loop's answer is the outermost level's (`interpreter_sound`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The hypotheses -/

/-- Ford's admissibility of `table` under `rank`, below `top`, as the
proofs read it: the nullable nonterminals are closed under the table,
every call at a production's own position ranks below the production,
every rank is below `top`, and every production has an alternative. -/
structure Admits (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat) :
    Prop where
  closed : NullableClosed table (nullableNonterminals table)
  ranked : ∀ nonterminal, ∀ callee ∈ (table nonterminal).leftCalls (nullableNonterminals table),
    rank callee < rank nonterminal
  belowTop : ∀ nonterminal, rank nonterminal < top
  inhabited : ∀ nonterminal, (table nonterminal).alternativesOf.1 ≠ []

/-- Every call of a list ranks below `bound`. -/
def BoundAbove (rank : Nonterminal → Nat) (calls : List Nonterminal) (bound : Nat) : Prop :=
  ∀ callee ∈ calls, rank callee < bound

/-! ## Calls at a position -/

theorem BoundAbove.top {rank : Nonterminal → Nat} {top : Nat} {calls : List Nonterminal}
    (belowTop : ∀ nonterminal, rank nonterminal < top) : BoundAbove rank calls top :=
  fun callee _ => belowTop callee

theorem BoundAbove.mono {rank : Nonterminal → Nat} {first second : List Nonterminal}
    {bound : Nat} (bounded : BoundAbove rank second bound) (within : ∀ callee ∈ first, callee ∈ second) :
    BoundAbove rank first bound :=
  fun callee member => bounded callee (within callee member)

theorem choiceLeftCalls_of_mem {nullable : List Nonterminal} {expression : PegExpression} :
    ∀ {alternatives : List PegExpression}, expression ∈ alternatives →
      ∀ callee ∈ expression.leftCalls nullable,
        callee ∈ PegExpression.choiceLeftCalls nullable alternatives
  | _ :: _, .head _, callee, member => by
    simp only [PegExpression.choiceLeftCalls, List.mem_append]
    exact .inl member
  | _ :: _, .tail _ later, callee, member => by
    simp only [PegExpression.choiceLeftCalls, List.mem_append]
    exact .inr (choiceLeftCalls_of_mem later callee member)

/-- An alternative of a production calls at its position only what the
production calls there. -/
theorem alternativesOf_leftCalls {nullable : List Nonterminal} {production expression : PegExpression}
    (member : expression ∈ production.alternativesOf.1) :
    ∀ callee ∈ expression.leftCalls nullable, callee ∈ production.leftCalls nullable := by
  intro callee calls
  cases production with
  | choice alternatives
  | labeledChoice alternatives =>
    simp only [PegExpression.leftCalls]
    exact choiceLeftCalls_of_mem member callee calls
  | _ =>
    simp only [PegExpression.alternativesOf, List.mem_singleton] at member
    subst member
    exact calls

theorem sequenceLeftCalls_append {nullable : List Nonterminal} :
    ∀ (before later : List PegExpression),
      (∀ callee ∈ PegExpression.sequenceLeftCalls nullable before,
          callee ∈ PegExpression.sequenceLeftCalls nullable (before ++ later)) ∧
        (PegExpression.allNullableWith nullable before = true →
          ∀ callee ∈ PegExpression.sequenceLeftCalls nullable later,
            callee ∈ PegExpression.sequenceLeftCalls nullable (before ++ later))
  | [], later => ⟨fun _ absent => by simp [PegExpression.sequenceLeftCalls] at absent,
      fun _ callee member => member⟩
  | item :: others, later => by
    have earlier := sequenceLeftCalls_append (nullable := nullable) others later
    refine ⟨?_, ?_⟩
    · intro callee member
      simp only [List.cons_append, PegExpression.sequenceLeftCalls, List.mem_append] at member ⊢
      rcases member with here | there
      · exact .inl here
      · split at there
        · rename_i holds
          simp only [holds, ↓reduceIte]
          exact .inr (earlier.1 callee there)
        · cases there
    · intro allNullable callee member
      simp only [PegExpression.allNullableWith, Bool.and_eq_true] at allNullable
      simp only [List.cons_append, PegExpression.sequenceLeftCalls, List.mem_append,
        allNullable.1, ↓reduceIte]
      exact .inr (earlier.2 allNullable.2 callee member)

/-! ## The shape of a tail call -/

/-- The alternative a tail shape describes, `nonterminal` its call. -/
def TailShape.toExpression (nonterminal : Nonterminal) : TailShape → PegExpression
  | .call => .nonterminal nonterminal
  | .sequence before last => .sequence (before ++ [last.toExpression nonterminal])
  | .optional inner => .optional (inner.toExpression nonterminal)
  | .throwing inner rule => .throwing (inner.toExpression nonterminal) rule

mutual

/-- A tail shape describes the alternative it was found in. -/
theorem tailShape_toExpression {nonterminal : Nonterminal} :
    ∀ {expression : PegExpression} {shape : TailShape},
      tailShape nonterminal expression = some shape → shape.toExpression nonterminal = expression
  | .nonterminal called, shape, found => by
    simp only [tailShape] at found
    split at found
    · rename_i same
      cases found
      subst same
      rfl
    · cases found
  | .sequence items, shape, found => by
    simp only [tailShape] at found
    have described := tailShapeOfItems_toExpression found
    simpa using described
  | .optional inner, shape, found
  | .throwing inner rule, shape, found => by
    simp only [tailShape, Option.map_eq_some_iff] at found
    obtain ⟨innerShape, innerFound, rfl⟩ := found
    simp only [TailShape.toExpression, tailShape_toExpression innerFound]
  | .terminal _, _, found => by simp [tailShape] at found
  | .choice _, _, found => by simp [tailShape] at found
  | .labeledChoice _, _, found => by simp [tailShape] at found
  | .star _, _, found => by simp [tailShape] at found
  | .plus _, _, found => by simp [tailShape] at found
  | .notFollowedBy _, _, found => by simp [tailShape] at found
  | .followedBy _, _, found => by simp [tailShape] at found
  | .touching _, _, found => by simp [tailShape] at found
  | .level _, _, found => by simp [tailShape] at found
  | .opensLevel _, _, found => by simp [tailShape] at found

/-- A sequence's tail shape describes the sequence. -/
theorem tailShapeOfItems_toExpression {nonterminal : Nonterminal} :
    ∀ {before items : List PegExpression} {shape : TailShape},
      tailShapeOfItems nonterminal before items = some shape →
        shape.toExpression nonterminal = .sequence (before ++ items)
  | _, [], _, found => by simp [tailShapeOfItems] at found
  | before, [last], shape, found => by
    simp only [tailShapeOfItems, Option.map_eq_some_iff] at found
    obtain ⟨lastShape, lastFound, rfl⟩ := found
    simp only [TailShape.toExpression, tailShape_toExpression lastFound]
  | before, item :: next :: later, shape, found => by
    simp only [tailShapeOfItems] at found
    rw [tailShapeOfItems_toExpression found]
    simp
end

/-! ## Small facts the loop needs -/

/-- An ordered choice hands on to a next alternative only before its
last. -/
theorem afterFailure_more {labeled : Bool} {alternative count : Nat}
    {pending result held : Option RefusalRule}
    (decided : afterFailure labeled (alternative + 1 == count) pending result =
      .nextAlternative held)
    (valid : alternative < count) : alternative + 1 < count := by
  by_cases last : alternative + 1 = count
  · subst last
    simp only [beq_self_eq_true, afterFailure] at decided
    split at decided
    · cases decided
    · split at decided <;> cases decided
  · omega

/-- The layers of a pending tail call resolved from the inside out. -/
theorem resolveLayers_append :
    ∀ (inner outer : List Layer) (result : Option RefusalRule),
      resolveLayers (inner ++ outer) result =
        match resolveLayers inner result with
        | .inl saved => .inl saved
        | .inr failed => resolveLayers outer failed
  | [], _, result => by simp [resolveLayers]
  | .optional .. :: others, outer, none => by simp [resolveLayers]
  | .optional .. :: others, outer, some rule => by
    simp only [List.cons_append, resolveLayers]
    exact resolveLayers_append others outer (some rule)
  | .throwing _ :: others, outer, none
  | .throwing _ :: others, outer, some _ => by
    simp only [List.cons_append, resolveLayers]
    exact resolveLayers_append others outer _

theorem NodeOutcome.lift_result {depth : Nat} (outcome : NodeOutcome) :
    (outcome.lift depth).result = outcome.result.lift depth := by
  cases outcome <;> rfl

theorem NodeOutcome.ofFailure_result (result : Option RefusalRule) :
    (NodeOutcome.ofFailure result).result = NodeResult.ofFailure result := by
  cases result <;> rfl

section Reading

variable {tokens : Array GrammarToken}

/-- With the weight it carries the input's, the interpreter reads a
terminal as the relation does. -/
theorem readTerminal_readAt {terminal : Terminal} {input : Position} {remaining : Nat}
    (weighed : Weighed tokens input remaining) :
    (readTerminal dialect tokens terminal input remaining).map (fun read => (read.1, read.2.1)) =
      readAt dialect tokens terminal input := by
  unfold readTerminal readAt
  cases found : input.next tokens with
  | none => rfl
  | some pair =>
    obtain ⟨token, after⟩ := pair
    have before := Position.next_input found
    unfold Weighed at weighed
    rw [before, inputWeight] at weighed
    by_cases accepted : terminal.accepts token = true
    · simp only [accepted, ↓reduceIte, dite_eq_left (show tokenWeight token ≤ remaining by omega),
        Option.map_some]
    · simp only [accepted, Bool.false_eq_true, ↓reduceIte]
      cases splitAt : terminal.split dialect token with
      | none => rfl
      | some pair =>
        obtain ⟨first, more⟩ := pair
        have lighter := Terminal.split_lighter splitAt
        simp only [dite_eq_left (show inputWeight more < tokenWeight token ∧
          tokenWeight token ≤ remaining from ⟨lighter, by omega⟩), Option.map_some]

end Reading

/-! ## Sequences of the relation -/

section SequenceFacts

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- A sequence whose first items succeed goes on with the rest. -/
theorem EvaluatesSequence.append_success :
    ∀ {before : List PegExpression} {later : List PegExpression} {input middle : Position}
      {depth middleDepth : Nat} {accumulated middleChildren : List DerivationTree}
      {result : Result},
      EvaluatesSequence table tokens dialect before input depth accumulated
          (.success middleChildren middle middleDepth) →
        EvaluatesSequence table tokens dialect later middle middleDepth middleChildren result →
          EvaluatesSequence table tokens dialect (before ++ later) input depth accumulated result
  | [], _, _, _, _, _, _, _, _, first, second => by
    cases first
    exact second
  | _ :: _, _, _, _, _, _, _, _, _, .cons item more, second =>
    .cons item (EvaluatesSequence.append_success more second)
  | _ :: _, _, _, _, _, _, _, _, _, .stops _ notRead, _ => by cases notRead

/-- A sequence whose first items fail fails so. -/
theorem EvaluatesSequence.append_failed :
    ∀ {before : List PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {accumulated : List DerivationTree} {result : Result}
      {failed : Option RefusalRule},
      EvaluatesSequence table tokens dialect before input depth accumulated result →
        result.failed = some failed →
          EvaluatesSequence table tokens dialect (before ++ later) input depth accumulated result
  | [], _, _, _, _, _, _, first, notRead => by cases first; cases notRead
  | _ :: _, _, _, _, _, _, _, .cons item more, notRead =>
    .cons item (EvaluatesSequence.append_failed more notRead)
  | _ :: _, _, _, _, _, _, _, .stops item notRead, _ => .stops item notRead

/-- A one-item sequence's result. -/
def sequenceLastResult (accumulated : List DerivationTree) : Result → Result
  | .success children rest depth => .success (children ++ accumulated) rest depth
  | other => other

theorem EvaluatesSequence.single {item : PegExpression} {input : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens dialect item input depth result) :
    EvaluatesSequence table tokens dialect [item] input depth accumulated
      (sequenceLastResult accumulated result) := by
  cases result with
  | success children rest newDepth => exact .cons evaluated .nil
  | failure => exact .stops evaluated rfl
  | thrown rule => exact .stops evaluated rfl

end SequenceFacts

/-! ## What a waiting frame means -/

section Frames

variable (table : Nonterminal → PegExpression) (tokens : Array GrammarToken) (dialect : Dialect)
  (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)

/-- A level of `nonterminal` begun at `start` that has come to its
alternative `alternative`, holding `pending`, answers what the level
answers from its first alternative: the alternatives before failed as
the choice hands on. -/
def LevelFrom (alternative : Nat) (pending : Option RefusalRule) (start : Position)
    (depth : Nat) : Prop :=
  ∀ node, EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled alternative
      pending
      start depth node →
    EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none start depth
        node

/-- What an alternative answers where its tail call failed with
`failed`, by the layers around the call: an optional part's saved
children, or a failure. -/
def LayersAnswer (layers : List Layer) (failed : Option RefusalRule) (result : Result) : Prop :=
  match resolveLayers layers failed with
  | .inl (saved, position, _) => ∃ newDepth, result = .success saved position newDepth
  | .inr left => result.failed = some left

/-- What an alternative answers once its tail call answered `inner`,
the children before the call `accumulated` and the layers around it
`layers`. -/
def FrameAnswer (accumulated : List DerivationTree) (layers : List Layer) :
    NodeResult → Result → Prop
  | .success tree rest, result => ∃ newDepth, result = .success (tree :: accumulated) rest newDepth
  | .failure, result => LayersAnswer layers none result
  | .thrown rule, result => LayersAnswer layers (some rule) result

theorem FrameAnswer.ofFailure {accumulated : List DerivationTree} {layers : List Layer}
    {result : Result} (failed : Option RefusalRule)
    (answer : FrameAnswer accumulated layers (.ofFailure failed) result) :
    LayersAnswer layers failed result := by
  cases failed <;> exact answer

/-- A waiting frame of the loop, whose tail call is the level begun at
`innerStart`, `innerDepth` deep: its alternative is one, it began weighed
and no heavier than `base`, it came to its alternative as its choice
hands on, and its alternative answers, once the call has, what its
children and layers say. -/
def FrameSound (base : Nat) (frame : Frame) (innerStart : Position) (innerDepth : Nat) : Prop :=
  frame.alternative < alternatives.length ∧ Weighed tokens frame.start frame.startRemaining ∧
    frame.startRemaining ≤ base ∧
    LevelFrom table tokens dialect nonterminal alternatives labeled frame.alternative frame.pending
      frame.start frame.depth ∧
    ∀ inner, EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none
        innerStart
        innerDepth inner →
      ∃ expression result, alternatives[frame.alternative]? = some expression ∧
        Evaluates table tokens dialect expression frame.start frame.depth result ∧
        FrameAnswer frame.accumulated frame.layers inner result

/-- Every waiting frame is sound, each the tail call of the one below
it, the innermost that of the level begun at `innerStart`. -/
def FramesSound (base : Nat) : Position → Nat → List Frame → Prop
  | _, _, [] => True
  | innerStart, innerDepth, frame :: below =>
    FrameSound table tokens dialect nonterminal alternatives labeled base frame innerStart
        innerDepth ∧
      FramesSound base frame.start frame.depth below

end Frames

/-- Where the outermost level began: the bottom frame's start, or the
current level's where no frame waits. -/
def outermost : Position → Nat → List Frame → Position × Nat
  | start, depth, [] => (start, depth)
  | _, _, frame :: below => outermost frame.start frame.depth below

section Propagation

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool} {base : Nat}

/-- A level's success makes every waiting frame's node, the outermost
level answering the assembled tree. -/
theorem propagate_success :
    ∀ {frames : List Frame} {start : Position} {depth : Nat} {tree : DerivationTree}
      {rest : Position},
      FramesSound table tokens dialect nonterminal alternatives labeled base start depth frames →
        EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none start
            depth
            (.success tree rest) →
          EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none
            (outermost start depth frames).1 (outermost start depth frames).2
            (.success (assemble nonterminal frames tree) rest)
  | [], _, _, _, _, _, level => level
  | frame :: below, _, _, tree, rest, ⟨⟨_, _, _, levelFrom, answers⟩, belowSound⟩, level => by
    obtain ⟨expression, result, found, evaluated, answer⟩ := answers _ level
    obtain ⟨newDepth, rfl⟩ := answer
    exact propagate_success (frames := below) belowSound (levelFrom _ (.succeeded found evaluated))

/-- Unwinding the waiting frames after the current level, begun at
`start`, failed with `result`: an outcome is the outermost level's
answer, and a frame to try again begins a level as sound as the loop
needs. -/
theorem propagate_unwind :
    ∀ {frames : List Frame} {start : Position} {depth : Nat} {result : Option RefusalRule},
      FramesSound table tokens dialect nonterminal alternatives labeled base start depth frames →
        EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none start
            depth
            (.ofFailure result) →
          (∀ {outcome : NodeOutcome},
            unwind nonterminal alternatives.length labeled frames result = .done outcome →
              EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none
                (outermost start depth frames).1 (outermost start depth frames).2
                outcome.result) ∧
          (∀ {below : List Frame} {alternative : Nat} {held : Option RefusalRule}
              {position : Position} {remaining retryDepth : Nat},
            unwind nonterminal alternatives.length labeled frames result =
                .retry below alternative held position remaining retryDepth →
              alternative < alternatives.length ∧ Weighed tokens position remaining ∧
                remaining ≤ base ∧
                LevelFrom table tokens dialect nonterminal alternatives labeled alternative held
                    position
                  retryDepth ∧
                FramesSound table tokens dialect nonterminal alternatives labeled base position
                    retryDepth
                  below ∧
                outermost position retryDepth below = outermost start depth frames)
  | [], _, _, result, _, level => by
    refine ⟨?_, ?_⟩
    · intro outcome unwound
      simp only [unwind, UnwindResult.done.injEq] at unwound
      subst unwound
      rw [NodeOutcome.ofFailure_result]
      exact level
    · intro _ _ _ _ _ _ unwound
      simp [unwind] at unwound
  | frame :: below, _, _, result, ⟨⟨valid, weighed, atMost, levelFrom, answers⟩, belowSound⟩, level => by
    obtain ⟨expression, frameResult, found, evaluated, answer⟩ := answers _ level
    have layered := answer.ofFailure result
    unfold LayersAnswer at layered
    refine ⟨?_, ?_⟩
    · intro outcome unwound
      unfold unwind at unwound
      split at unwound
      · rename_i saved position remaining resolved
        rw [resolved] at layered
        obtain ⟨newDepth, rfl⟩ := layered
        simp only [UnwindResult.done.injEq] at unwound
        subst unwound
        exact propagate_success (frames := below) belowSound (levelFrom _ (.succeeded found evaluated))
      · rename_i failed resolved
        rw [resolved] at layered
        split at unwound
        · rename_i held decided
          split at unwound
          · cases unwound
          · rename_i noMore
            exact absurd (afterFailure_more decided valid) noMore
        · rename_i levelResult decided
          exact (propagate_unwind (frames := below) belowSound
            (levelFrom _ (.fails found evaluated layered decided))).1 unwound
    · intro below' alternative held position remaining retryDepth unwound
      unfold unwind at unwound
      split at unwound
      · cases unwound
      · rename_i failed resolved
        rw [resolved] at layered
        split at unwound
        · rename_i heldNext decided
          split at unwound
          · rename_i more
            simp only [UnwindResult.retry.injEq] at unwound
            obtain ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩ := unwound
            exact ⟨more, weighed, atMost,
              fun node later => levelFrom node (.next found evaluated layered decided later),
              belowSound, rfl⟩
          · rename_i noMore
            exact absurd (afterFailure_more decided valid) noMore
        · rename_i levelResult decided
          exact (propagate_unwind (frames := below) belowSound
            (levelFrom _ (.fails found evaluated layered decided))).2 unwound

end Propagation

/-! ## What a descent into an alternative means -/

/-- What an alternative answers where its tail call failed with
`failed`, by the layers the descent recorded: an optional part's saved
children, which hold the children `accumulated` before the descent
began, or a failure. -/
def ShapeLayers (accumulated : List DerivationTree) (layers : List Layer)
    (failed : Option RefusalRule) (result : Result) : Prop :=
  match resolveLayers layers failed with
  | .inl (saved, position, _) =>
    ∃ ownChildren newDepth, saved = ownChildren ++ accumulated ∧ result = .success ownChildren position newDepth
  | .inr left => result.failed = some left

/-- What a tail shape's alternative answers once its tail call answered
`inner`, the children it read before the call `mine`, the layers around
the call `layers`. -/
def ShapeAnswer (accumulated mine : List DerivationTree) (layers : List Layer) :
    NodeResult → Result → Prop
  | .success tree rest, result => ∃ newDepth, result = .success (tree :: mine) rest newDepth
  | .failure, result => ShapeLayers accumulated layers none result
  | .thrown rule, result => ShapeLayers accumulated layers (some rule) result

theorem ShapeAnswer.sequence {accumulated children mine : List DerivationTree}
    {layers : List Layer} {inner : NodeResult} {result : Result}
    (answer : ShapeAnswer (children ++ accumulated) mine layers inner result) :
    ShapeAnswer accumulated (mine ++ children) layers inner (sequenceLastResult children result) := by
  have layered : ∀ failed, ShapeLayers (children ++ accumulated) layers failed result →
      ShapeLayers accumulated layers failed (sequenceLastResult children result) := by
    intro failed layers'
    unfold ShapeLayers at layers' ⊢
    split at layers'
    · obtain ⟨ownChildren, newDepth, savedIs, rfl⟩ := layers'
      exact ⟨ownChildren ++ children, newDepth, by simp [savedIs], rfl⟩
    · cases result <;> simp_all [sequenceLastResult, Result.failed]
  cases inner with
  | success tree rest =>
    obtain ⟨newDepth, rfl⟩ := answer
    exact ⟨newDepth, by simp [sequenceLastResult]⟩
  | failure => exact layered none answer
  | thrown rule => exact layered (some rule) answer

theorem ShapeAnswer.optional {accumulated mine : List DerivationTree} {layers : List Layer}
    {position : Position} {remaining depth : Nat} {inner : NodeResult} {result : Result}
    (answer : ShapeAnswer accumulated mine layers inner result) :
    ShapeAnswer accumulated mine (layers ++ [.optional accumulated position remaining]) inner
      (optionalResult position depth result) := by
  have layered : ∀ failed, ShapeLayers accumulated layers failed result →
      ShapeLayers accumulated (layers ++ [.optional accumulated position remaining]) failed
        (optionalResult position depth result) := by
    intro failed layers'
    unfold ShapeLayers at layers' ⊢
    rw [resolveLayers_append]
    split at layers'
    · rename_i saved resolved
      rw [resolved]
      obtain ⟨ownChildren, newDepth, savedIs, rfl⟩ := layers'
      exact ⟨ownChildren, newDepth, savedIs, rfl⟩
    · rename_i left resolved
      rw [resolved]
      cases left with
      | none =>
        simp only [resolveLayers]
        refine ⟨[], depth, by simp, ?_⟩
        cases result <;> simp_all [Result.failed, optionalResult]
      | some rule =>
        simp only [resolveLayers]
        cases result <;> simp_all [Result.failed, optionalResult]
  cases inner with
  | success tree rest =>
    obtain ⟨newDepth, rfl⟩ := answer
    exact ⟨newDepth, rfl⟩
  | failure => exact layered none answer
  | thrown rule => exact layered (some rule) answer

theorem ShapeAnswer.throwing {accumulated mine : List DerivationTree} {layers : List Layer}
    {rule : RefusalRule} {inner : NodeResult} {result : Result}
    (answer : ShapeAnswer accumulated mine layers inner result) :
    ShapeAnswer accumulated mine (layers ++ [.throwing rule]) inner
      (throwingResult rule result) := by
  have layered : ∀ failed, ShapeLayers accumulated layers failed result →
      ShapeLayers accumulated (layers ++ [.throwing rule]) failed
        (throwingResult rule result) := by
    intro failed layers'
    unfold ShapeLayers at layers' ⊢
    rw [resolveLayers_append]
    split at layers'
    · rename_i saved resolved
      rw [resolved]
      obtain ⟨ownChildren, newDepth, savedIs, rfl⟩ := layers'
      exact ⟨ownChildren, newDepth, savedIs, rfl⟩
    · rename_i left resolved
      rw [resolved]
      cases left <;> simp only [resolveLayers] <;>
        cases result <;> simp_all [Result.failed, throwingResult]
  cases inner with
  | success tree rest =>
    obtain ⟨newDepth, rfl⟩ := answer
    exact ⟨newDepth, rfl⟩
  | failure => exact layered none answer
  | thrown thrownRule => exact layered (some thrownRule) answer

/-- A descent's answer read by the relation: a tail call reached, with
what the alternative answers for each answer of the call; an
alternative completed; or its failure or throw. -/
def DescentSound (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) (nullable : List Nonterminal) (nonterminal : Nonterminal) (expression :
        PegExpression)
    (position : Position) (positionRemaining depth : Nat) (accumulated : List DerivationTree)
    (layers : List Layer) : Descent → Prop
  | .reachedTail reached reachedLayers rest left tailDepth =>
    ∃ mine newLayers, reached = mine ++ accumulated ∧ reachedLayers = newLayers ++ layers ∧
      left ≤ positionRemaining ∧
      (left = positionRemaining → nonterminal ∈ expression.leftCalls nullable) ∧
      ∀ inner, EvaluatesNode table tokens dialect nonterminal rest tailDepth inner →
        ∃ result, Evaluates table tokens dialect expression position depth result ∧
          ShapeAnswer accumulated mine newLayers inner result
  | .completed reached rest _ =>
    ∃ mine newDepth, reached = mine ++ accumulated ∧
      Evaluates table tokens dialect expression position depth (.success mine rest newDepth)
  | .failed => Evaluates table tokens dialect expression position depth .failure
  | .thrownOut rule => Evaluates table tokens dialect expression position depth (.thrown rule)

/-- A descent begun with no children reads as its frame. -/
theorem ShapeAnswer.toFrame {mine : List DerivationTree} {layers : List Layer}
    {inner : NodeResult} {result : Result} (answer : ShapeAnswer [] mine layers inner result) :
    FrameAnswer mine layers inner result := by
  have layered : ∀ failed, ShapeLayers [] layers failed result →
      LayersAnswer layers failed result := by
    intro failed shaped
    unfold ShapeLayers at shaped
    unfold LayersAnswer
    generalize resolveLayers layers failed = resolved at shaped ⊢
    cases resolved with
    | inl saved =>
      obtain ⟨savedChildren, savedPosition, savedRemaining⟩ := saved
      obtain ⟨own, newDepth, savedIs, rfl⟩ := shaped
      exact ⟨newDepth, by simp [savedIs]⟩
    | inr left => exact shaped
  cases inner with
  | success => exact answer
  | failure => exact layered none answer
  | thrown rule => exact layered (some rule) answer

/-! ## The interpreter answers the relation -/

/-- A success of an expression entered weighed leaves a weighed rest. -/
theorem weighed_of_success {table : Nonterminal → PegExpression} {rank : Nonterminal → Nat}
    {top : Nat} {tokens : Array GrammarToken} {expression : PegExpression} {input rest : Position}
    {remaining bound depth left newDepth : Nat} {children : List DerivationTree}
    (weighed : Weighed tokens input remaining)
    (read : evaluate table rank top tokens dialect expression input remaining bound depth =
      .success children rest left newDepth) :
    Weighed tokens rest left := by
  have rested := evaluate_weighed table rank top tokens dialect expression input remaining bound
      depth
    weighed
  rwa [read] at rested

theorem weightAt_lt_iff {tokens : Array GrammarToken} {input rest : Position}
    {remaining left : Nat} (weighed : Weighed tokens input remaining)
    (rested : Weighed tokens rest left) :
    weightAt tokens rest < weightAt tokens input ↔ left < remaining := by
  unfold Weighed at weighed rested; unfold weightAt; omega

theorem BoundAbove.sequenceHead {rank : Nonterminal → Nat} {nullable : List Nonterminal}
    {item : PegExpression} {later : List PegExpression} {bound : Nat}
    (bounded : BoundAbove rank (PegExpression.sequenceLeftCalls nullable (item :: later)) bound) :
    BoundAbove rank (item.leftCalls nullable) bound :=
  bounded.mono fun _ member => by
    simp only [PegExpression.sequenceLeftCalls, List.mem_append]; exact .inl member

theorem BoundAbove.choiceHead {rank : Nonterminal → Nat} {nullable : List Nonterminal}
    {alternative : PegExpression} {later : List PegExpression} {bound : Nat}
    (bounded : BoundAbove rank (PegExpression.choiceLeftCalls nullable (alternative :: later))
      bound) :
    BoundAbove rank (alternative.leftCalls nullable) bound :=
  bounded.mono fun _ member => by
    simp only [PegExpression.choiceLeftCalls, List.mem_append]; exact .inl member

theorem BoundAbove.choiceTail {rank : Nonterminal → Nat} {nullable : List Nonterminal}
    {alternative : PegExpression} {later : List PegExpression} {bound : Nat}
    (bounded : BoundAbove rank (PegExpression.choiceLeftCalls nullable (alternative :: later))
      bound) :
    BoundAbove rank (PegExpression.choiceLeftCalls nullable later) bound :=
  bounded.mono fun _ member => by
    simp only [PegExpression.choiceLeftCalls, List.mem_append]; exact .inr member

/-- What holds of both outcomes the frame loop may evaluate an
alternative's part with holds of the one it takes. -/
theorem Outcome.ofBranches {motive : Outcome → Prop} {remaining base : Nat}
    {deeper atBase : Outcome} (atMost : remaining ≤ base)
    (whenDeeper : remaining < base → motive deeper)
    (whenAtBase : ¬ remaining < base → remaining = base → motive atBase) :
    motive (if _ : remaining < base then deeper else if _ : remaining = base then atBase
      else .failure) := by
  split
  · exact whenDeeper ‹_›
  · rw [dite_eq_left_of_eq_true (eq_true (by omega))]
    exact whenAtBase ‹_› (by omega)

/-- The calls an alternative makes at its production's position rank
below the production. -/
theorem Admits.alternativeCalls {table : Nonterminal → PegExpression} {rank : Nonterminal → Nat}
    {top : Nat} (admits : Admits table rank top) {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
    (produced : (table nonterminal).alternativesOf = (alternatives, labeled))
    (inside : alternative < alternatives.length) :
    BoundAbove rank (alternatives[alternative].leftCalls (nullableNonterminals table))
      (rank nonterminal) :=
  fun callee calls => admits.ranked nonterminal callee
    (alternativesOf_leftCalls (by rw [produced]; exact List.getElem_mem inside) callee calls)

theorem Outcome.result_ne_failure {outcome : Outcome} (notFailed : outcome = .failure → False) :
    outcome.result ≠ .failure := by
  cases outcome <;> simp_all [Outcome.result]

/-- An alternative without a tail call, evaluated as the frame loop
evaluates it, answers what the relation says, by the two ways the loop
may evaluate it. -/
theorem Admits.alternativeEvaluated {table : Nonterminal → PegExpression}
    {rank : Nonterminal → Nat} {top : Nat} {tokens : Array GrammarToken}
    (admits : Admits table rank top) {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative base : Nat}
    {position : Position} {positionRemaining depth : Nat}
    (produced : (table nonterminal).alternativesOf = (alternatives, labeled))
    (inside : alternative < alternatives.length)
    (weighed : Weighed tokens position positionRemaining) (atMost : positionRemaining ≤ base)
    (deeperSound : positionRemaining < base → Weighed tokens position positionRemaining →
      BoundAbove rank (alternatives[alternative].leftCalls (nullableNonterminals table)) top →
      Evaluates table tokens dialect alternatives[alternative] position depth
        (evaluate table rank top tokens dialect alternatives[alternative] position positionRemaining
            top
          depth).result)
    (atBaseSound : ¬ positionRemaining < base → positionRemaining = base →
      Weighed tokens position positionRemaining →
      BoundAbove rank (alternatives[alternative].leftCalls (nullableNonterminals table))
        (rank nonterminal) →
      Evaluates table tokens dialect alternatives[alternative] position depth
        (evaluate table rank top tokens dialect alternatives[alternative] position positionRemaining
          (rank nonterminal) depth).result) :
    Evaluates table tokens dialect alternatives[alternative] position depth
      (if _ : positionRemaining < base then
        evaluate table rank top tokens dialect alternatives[alternative] position positionRemaining
            top depth
      else if _ : positionRemaining = base then
        evaluate table rank top tokens dialect alternatives[alternative] position positionRemaining
          (rank nonterminal) depth
      else .failure).result :=
  Outcome.ofBranches (motive := fun outcome =>
      Evaluates table tokens dialect alternatives[alternative] position depth outcome.result) atMost
    (fun deeper => deeperSound deeper weighed (BoundAbove.top admits.belowTop))
    (fun notDeeper same => atBaseSound notDeeper same weighed
      (admits.alternativeCalls produced inside))

/-- A descent that reached its tail call leaves a weighed rest. -/
theorem descended_weighed {table : Nonterminal → PegExpression} {rank : Nonterminal → Nat}
    {top : Nat} {tokens : Array GrammarToken} {nonterminal : Nonterminal} {base : Nat}
    {shape : TailShape} {position rest : Position} {positionRemaining depth left tailDepth : Nat}
    {accumulated : List DerivationTree} {layers : List Layer}
    (weighed : Weighed tokens position positionRemaining)
    (read : descend table rank top tokens dialect nonterminal base shape position positionRemaining
        depth
      [] [] = .reachedTail accumulated layers rest left tailDepth) :
    Weighed tokens rest left := by
  have descended := descend_weighed table rank top tokens dialect nonterminal base shape position
    positionRemaining depth [] [] (fun _ absent => by cases absent) weighed
  rw [read] at descended
  exact descended.2

/-- The part of an alternative a descent evaluates before its tail call,
evaluated as the descent evaluates it, answers what the relation says,
and a success leaves a weighed rest. -/
theorem Admits.partEvaluated {table : Nonterminal → PegExpression} {rank : Nonterminal → Nat}
    {top : Nat} {tokens : Array GrammarToken} (admits : Admits table rank top)
    {nonterminal : Nonterminal} {base : Nat} {before : List PegExpression} {last : TailShape}
    {position : Position} {positionRemaining depth : Nat}
    (weighed : Weighed tokens position positionRemaining) (atMost : positionRemaining ≤ base)
    (atBaseCalls : positionRemaining = base → BoundAbove rank
      (((TailShape.sequence before last).toExpression nonterminal).leftCalls
        (nullableNonterminals table)) (rank nonterminal))
    (deeperSound : positionRemaining < base → Weighed tokens position positionRemaining →
      BoundAbove rank (PegExpression.sequenceLeftCalls (nullableNonterminals table) before) top →
      EvaluatesSequence table tokens dialect before position depth []
        (evaluateSequence table rank top tokens dialect before position positionRemaining top depth
          []).result)
    (atBaseSound : ¬ positionRemaining < base → positionRemaining = base →
      Weighed tokens position positionRemaining →
      BoundAbove rank (PegExpression.sequenceLeftCalls (nullableNonterminals table) before)
        (rank nonterminal) →
      EvaluatesSequence table tokens dialect before position depth []
        (evaluateSequence table rank top tokens dialect before position positionRemaining
          (rank nonterminal) depth []).result) :
    let outcome := if _ : positionRemaining < base then
        evaluateSequence table rank top tokens dialect before position positionRemaining top depth
            []
      else if _ : positionRemaining = base then
        evaluateSequence table rank top tokens dialect before position positionRemaining
          (rank nonterminal) depth []
      else .failure
    EvaluatesSequence table tokens dialect before position depth [] outcome.result ∧
      outcome.Weighed tokens :=
  Outcome.ofBranches (motive := fun outcome =>
      EvaluatesSequence table tokens dialect before position depth [] outcome.result ∧
        outcome.Weighed tokens) atMost
    (fun deeper => ⟨deeperSound deeper weighed (BoundAbove.top admits.belowTop),
      evaluateSequence_weighed table rank top tokens dialect before position positionRemaining top
          depth
        [] weighed⟩)
    (fun notDeeper same => ⟨atBaseSound notDeeper same weighed ((atBaseCalls same).mono
        (sequenceLeftCalls_append before [last.toExpression nonterminal]).1),
      evaluateSequence_weighed table rank top tokens dialect before position positionRemaining
        (rank nonterminal) depth [] weighed⟩)

section Soundness

/-- Closes a wrapper's case whose inner outcome is the wrapper's, by
the inner result's constructors. -/
local macro "wrapped_cases" : tactic =>
  `(tactic| (generalize Outcome.result _ = result
             cases result <;> simp_all [optionalResult, throwingResult, levelResult,
               opensLevelResult] <;> done))

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken) (dialect : Dialect)

/-- The interpreter answers the relation, by one induction over its
eight functions: an expression entered weighed, every call it makes at
its position ranking below the bound it is entered with, answers what
the relation says it answers; the frame loop, where the current level
and every waiting frame are sound, answers the outermost level's node;
and a descent into an alternative answers what the alternative answers,
a tail call reached standing for every answer the call may give. -/
theorem interpreter_sound (admits : Admits table rank top) :
    (∀ expression input remaining bound depth, Weighed tokens input remaining →
      BoundAbove rank (expression.leftCalls (nullableNonterminals table)) bound →
      Evaluates table tokens dialect expression input depth
        (evaluate table rank top tokens dialect expression input remaining bound depth).result) ∧
    (∀ inner input remaining bound depth accumulated, Weighed tokens input remaining →
      BoundAbove rank (inner.leftCalls (nullableNonterminals table)) bound →
      EvaluatesStar table tokens dialect inner input depth accumulated
        (evaluateStar table rank top tokens dialect inner input remaining bound depth
          accumulated).result) ∧
    (∀ alternatives input remaining bound depth pending, Weighed tokens input remaining →
      BoundAbove rank (PegExpression.choiceLeftCalls (nullableNonterminals table) alternatives)
        bound →
      EvaluatesLabeled table tokens dialect alternatives input depth pending
        (evaluateLabeled table rank top tokens dialect alternatives input remaining bound depth
          pending).result) ∧
    (∀ alternatives input remaining bound depth, Weighed tokens input remaining →
      BoundAbove rank (PegExpression.choiceLeftCalls (nullableNonterminals table) alternatives)
        bound →
      EvaluatesChoice table tokens dialect alternatives input depth
        (evaluateChoice table rank top tokens dialect alternatives input remaining bound
            depth).result) ∧
    (∀ items input remaining bound depth accumulated, Weighed tokens input remaining →
      BoundAbove rank (PegExpression.sequenceLeftCalls (nullableNonterminals table) items)
        bound →
      EvaluatesSequence table tokens dialect items input depth accumulated
        (evaluateSequence table rank top tokens dialect items input remaining bound depth
          accumulated).result) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth,
      (table nonterminal).alternativesOf = (alternatives, labeled) →
      alternative < alternatives.length → Weighed tokens position positionRemaining →
      positionRemaining ≤ base →
      LevelFrom table tokens dialect nonterminal alternatives labeled alternative pending position
          depth →
      FramesSound table tokens dialect nonterminal alternatives labeled base position depth frames →
      EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none
        (outermost position depth frames).1 (outermost position depth frames).2
        (step table rank top tokens dialect nonterminal alternatives labeled base frames alternative
          pending position positionRemaining depth).result) ∧
    (∀ nonterminal base shape position positionRemaining depth accumulated layers,
      Weighed tokens position positionRemaining → positionRemaining ≤ base →
      (positionRemaining = base → BoundAbove rank
        ((shape.toExpression nonterminal).leftCalls (nullableNonterminals table))
        (rank nonterminal)) →
      DescentSound table tokens dialect (nullableNonterminals table) nonterminal
        (shape.toExpression nonterminal) position positionRemaining depth accumulated layers
        (descend table rank top tokens dialect nonterminal base shape position positionRemaining
            depth
          accumulated layers)) ∧
    (∀ nonterminal alternatives labeled base frames alternative pending position
        positionRemaining depth result,
      (table nonterminal).alternativesOf = (alternatives, labeled) →
      alternative < alternatives.length → Weighed tokens position positionRemaining →
      positionRemaining ≤ base →
      LevelFrom table tokens dialect nonterminal alternatives labeled alternative pending position
          depth →
      FramesSound table tokens dialect nonterminal alternatives labeled base position depth frames →
      (∃ expression evaluatedResult, alternatives[alternative]? = some expression ∧
        Evaluates table tokens dialect expression position depth evaluatedResult ∧
        evaluatedResult.failed = some result) →
      EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled 0 none
        (outermost position depth frames).1 (outermost position depth frames).2
        (continueAfterFailure table rank top tokens dialect nonterminal alternatives labeled base
            frames
          alternative pending position positionRemaining depth result).result) := by
  apply evaluate.mutual_induct table rank top tokens dialect
  all_goals
    intros
    first
      | rw [evaluate] | rw [evaluateStar] | rw [evaluateLabeled] | rw [evaluateChoice]
      | rw [evaluateSequence] | rw [step] | rw [descend] | rw [continueAfterFailure]
  all_goals try simp +zetaDelta only [↓reduceDIte, ↓reduceIte, *]
  -- case1: `evaluate`, a terminal read
  -- case2: `evaluate`, a terminal not read
  case case1 | case2 =>
    rename_i read weighed _
    first
      | exact .terminal (by rw [← readTerminal_readAt weighed, read]; rfl)
      | exact .terminalFails (by rw [← readTerminal_readAt weighed, read]; rfl)
  -- case3: `evaluate`, a nonterminal ranked below the bound
  case case3 =>
    rename_i nonterminal _ alternatives _ produced stepped weighed _
    rw [NodeOutcome.lift_result]
    exact .nonterminal (by
      rw [produced]
      exact stepped produced (List.length_pos_iff.mpr (by
        simpa [produced] using admits.inhabited nonterminal)) weighed (Nat.le_refl _)
        (fun _ held => held) trivial)
  -- case4: `evaluate`, a nonterminal not ranked below it
  case case4 =>
    rename_i unranked _ bounded
    exact absurd (bounded _ (by simp [PegExpression.leftCalls])) unranked
  -- case5: `evaluate`, a sequence
  -- case6: `evaluate`, a choice
  -- case7: `evaluate`, a labeled choice
  -- case8: `evaluate`, a star
  case case5 | case6 | case7 | case8 =>
    rename_i sound weighed bounded
    first
      | exact .sequence (sound weighed bounded) | exact .choice (sound weighed bounded)
      | exact .labeledChoice (sound weighed bounded) | exact .star (sound weighed bounded)
  -- case9: `evaluate`, a plus whose first derivation read
  -- case31: `evaluateStar`, a derivation that read
  case case9 | case31 =>
    rename_i read consumed innerSound starSound weighed bounded
    have first := innerSound weighed bounded
    rw [read] at first
    have rested := weighed_of_success weighed read
    have lighter := (weightAt_lt_iff weighed rested).mpr consumed
    first
      | exact .plusMore first lighter (starSound rested (BoundAbove.top admits.belowTop))
      | exact .more first lighter (starSound rested (BoundAbove.top admits.belowTop))
  -- case10: `evaluate`, a plus whose first derivation read nothing
  -- case32: `evaluateStar`, a derivation that read nothing
  case case10 | case32 =>
    rename_i read unconsumed innerSound weighed bounded
    have first := innerSound weighed bounded
    rw [read] at first
    have rested := weighed_of_success weighed read
    have heavier := mt (weightAt_lt_iff weighed rested).mp unconsumed
    first | exact .plusOnce first heavier | exact .unconsumed first heavier
  -- case11: `evaluate`, a plus that failed
  -- case12: `evaluate`, a plus that threw
  -- case13: `evaluate`, an optional part that failed
  -- case15: `evaluate`, `!x` whose `x` derived
  -- case16: `evaluate`, `!x` whose `x` failed
  -- case17: `evaluate`, `!x` whose `x` threw
  -- case18: `evaluate`, `&x` whose `x` derived
  -- case19: `evaluate`, `&x` whose `x` failed
  -- case20: `evaluate`, `&x` whose `x` threw
  -- case21: `evaluate`, a throwing part that failed
  -- case26: `evaluate`, a level below it that derived
  -- case33: `evaluateStar`, a failure
  -- case34: `evaluateStar`, a throw
  case case11 | case12 | case13 | case15 | case16 | case17 | case18 | case19 | case20 | case21
      | case26 | case33 | case34 =>
    rename_i read innerSound weighed bounded
    have first := innerSound weighed bounded
    rw [read] at first
    first
      | exact .plusFails first rfl | exact .optional first | exact .notFollowedBy first
      | exact .followedBy first | exact .throwing first | exact .level ‹_› first
      | exact .fails first | exact .throws first
  -- case47: `evaluateSequence`, an item that failed
  -- case48: `evaluateSequence`, an item that threw
  case case47 | case48 =>
    rename_i read itemSound weighed bounded
    have first := itemSound weighed bounded.sequenceHead
    rw [read] at first
    exact .stops first rfl
  -- case28: `evaluate`, a level opened after it, at the limit
  -- case29: `evaluate`, a level opened after it, below the limit
  case case28 | case29 =>
    rename_i read deep innerSound weighed bounded
    have first := innerSound weighed bounded
    rw [read] at first
    simpa [Outcome.result, opensLevelResult, deep] using Evaluates.opensLevel first
  -- case14: `evaluate`, an optional part that did not fail
  -- case22: `evaluate`, a throwing part that did not fail
  case case14 | case22 =>
    rename_i notFailed innerSound weighed bounded
    have first := innerSound weighed bounded
    have notFailure := Outcome.result_ne_failure notFailed
    first
      | have derived := Evaluates.optional first; revert derived notFailure; wrapped_cases
      | have derived := Evaluates.throwing (rule := ‹_›) first; revert derived notFailure;
        wrapped_cases
  -- case27: `evaluate`, a level below it that did not derive
  case case27 =>
    rename_i input remaining bound depth inner within notSucceeded innerSound weighed bounded
    have derived := Evaluates.level within (innerSound weighed bounded)
    revert derived notSucceeded
    cases evaluate table rank top tokens dialect inner input remaining bound (depth + 1) with
    | success => exact fun notSucceeded => absurd rfl (notSucceeded _ _ _ _)
    | _ => simp_all [Outcome.result, levelResult]
  -- case30: `evaluate`, a level opened after a part that did not derive
  case case30 =>
    rename_i input remaining bound depth inner notSucceeded innerSound weighed bounded
    have derived := Evaluates.opensLevel (innerSound weighed bounded)
    revert derived notSucceeded
    cases evaluate table rank top tokens dialect inner input remaining bound depth with
    | success => exact fun notSucceeded => absurd rfl (notSucceeded _ _ _ _)
    | _ => simp_all [Outcome.result, opensLevelResult]
  -- case23: `evaluate`, a joined part that touches
  case case23 =>
    rename_i joined innerSound weighed bounded
    exact .touching joined (innerSound weighed bounded)
  -- case24: `evaluate`, a joined part that does not
  case case24 =>
    rename_i apart _ _
    exact .touchingFails (by simpa using apart)
  -- case25: `evaluate`, a level at the limit
  case case25 =>
    rename_i deep _ _
    exact .levelTooDeep deep
  -- case35: `evaluateLabeled`, no alternative left, a label pending
  -- case36: `evaluateLabeled`, no alternative left, none pending
  -- case40: `evaluateChoice`, no alternative left
  -- case43: `evaluateSequence`, no item left
  case case35 | case36 | case40 | case43 => exact .nil
  -- case37: `evaluateLabeled`, an alternative that failed
  -- case41: `evaluateChoice`, an alternative that failed
  case case37 | case41 =>
    rename_i read alternativeSound laterSound weighed bounded
    have first := alternativeSound weighed bounded.choiceHead
    rw [read] at first
    have later := laterSound weighed bounded.choiceTail
    first | exact .failed first later | exact .failed first later
  -- case38: `evaluateLabeled`, an alternative that threw
  case case38 =>
    rename_i read alternativeSound laterSound weighed bounded
    have first := alternativeSound weighed bounded.choiceHead
    rw [read] at first
    exact .thrown first (laterSound weighed bounded.choiceTail)
  -- case39: `evaluateLabeled`, an alternative that derived
  case case39 =>
    rename_i input remaining bound depth pending item later notFailed notThrown alternativeSound
      weighed bounded
    have first := alternativeSound weighed bounded.choiceHead
    revert first notFailed notThrown
    cases evaluate table rank top tokens dialect item input remaining bound depth with
    | success => exact fun _ _ first => .succeeded first
    | failure => exact fun notFailed => absurd rfl notFailed
    | thrown => exact fun _ notThrown => absurd rfl (notThrown _)
  -- case42: `evaluateChoice`, an alternative that did not fail
  case case42 =>
    rename_i notFailed alternativeSound weighed bounded
    have first := alternativeSound weighed bounded.choiceHead
    have notFailure := Outcome.result_ne_failure notFailed
    refine .decided first fun decided => notFailure ?_
    revert decided
    generalize Outcome.result _ = result
    cases result <;> simp [Result.failed]
  -- case44: `evaluateSequence`, an item that read
  case case44 =>
    rename_i read _ itemSound laterSound weighed bounded
    have first := itemSound weighed bounded.sequenceHead
    rw [read] at first
    exact .cons first (laterSound (weighed_of_success weighed read)
      (BoundAbove.top admits.belowTop))
  -- case45: `evaluateSequence`, an item that read nothing
  case case45 =>
    rename_i read _ itemSound laterSound weighed bounded
    have first := itemSound weighed bounded.sequenceHead
    rw [read] at first
    have rested := weighed_of_success weighed read
    have itemNullable := Evaluates.nullable admits.closed first (by
      unfold Weighed at weighed rested
      simp only [Outcome.result, Result.Unread, weightAt]
      omega)
    exact .cons first (laterSound rested (bounded.mono fun callee member => by
      simp only [PegExpression.sequenceLeftCalls, List.mem_append, itemNullable, ↓reduceIte]
      exact .inr member))
  -- case46: `evaluateSequence`, an item that left a heavier rest
  case case46 =>
    rename_i read unconsumed different itemSound weighed bounded
    have first := itemSound weighed bounded.sequenceHead
    rw [read] at first
    have rested := weighed_of_success weighed read
    have lighter := Evaluates.lighter first
    simp only [Outcome.result, Result.LighterThan, weightAt] at lighter
    unfold Weighed at weighed rested
    omega
  -- case49: `step`, an alternative without a tail call that derived
  case case49 =>
    rename_i outcome _ _ _ _ read deeperSound atBaseSound produced inside weighed atMost levelFrom
      framesSound
    have evaluated := admits.alternativeEvaluated produced inside weighed atMost deeperSound
      atBaseSound
    simp only [outcome] at read
    rw [read] at evaluated
    exact propagate_success framesSound
      (levelFrom _ (.succeeded (List.getElem?_eq_getElem inside) evaluated))
  -- case50: `step`, one without a tail call that failed
  -- case51: `step`, one without a tail call that threw
  case case50 | case51 =>
    first
      | rename_i outcome read deeperSound atBaseSound continueSound produced inside weighed atMost
          levelFrom framesSound
        simp only [outcome] at read
      | rename_i outcome _ read deeperSound atBaseSound continueSound produced inside weighed
          atMost levelFrom framesSound
        simp only [outcome] at read
    have evaluated := admits.alternativeEvaluated produced inside weighed atMost deeperSound
      atBaseSound
    rw [read] at evaluated
    exact continueSound produced inside weighed atMost levelFrom framesSound
      ⟨_, _, List.getElem?_eq_getElem inside, evaluated, rfl⟩
  -- case57: `step`, no alternative left
  -- case71: `continueAfterFailure`, no alternative left
  case case57 | case71 =>
    exact absurd ‹_ < List.length _› ‹¬ _ < List.length _›
  -- case52: `step`, a tail call reached after reading
  case case52 =>
    rename_i shape shaped accumulated layers rest left tailDepth read consumed descendSound
      stepSound produced inside weighed atMost levelFrom framesSound
    have described := tailShape_toExpression shaped
    have descended := descendSound weighed atMost fun _ => by
      rw [described]; exact admits.alternativeCalls produced inside
    rw [read, described] at descended
    obtain ⟨mine, newLayers, reachedIs, layersIs, _, _, answers⟩ := descended
    simp only [List.append_nil] at reachedIs layersIs
    subst reachedIs layersIs
    refine stepSound produced (by omega) (descended_weighed weighed read) (by omega)
      (fun _ held => held) ⟨⟨inside, weighed, atMost, levelFrom, fun inner level => ?_⟩, framesSound⟩
    obtain ⟨result, evaluatedAlternative, answer⟩ := answers inner (by
      unfold EvaluatesNode; rw [produced]; exact level)
    exact ⟨_, result, List.getElem?_eq_getElem inside, evaluatedAlternative,
      ShapeAnswer.toFrame answer⟩
  -- case53: `step`, a tail call reached without reading
  case case53 =>
    rename_i shape shaped _ _ _ _ _ read unconsumed descendSound _ produced inside weighed atMost
      _ _
    have described := tailShape_toExpression shaped
    have descended := descendSound weighed atMost fun _ => by
      rw [described]; exact admits.alternativeCalls produced inside
    rw [read, described] at descended
    obtain ⟨_, _, _, _, _, calls, _⟩ := descended
    exact absurd (admits.alternativeCalls produced inside _ (calls (by omega))) (Nat.lt_irrefl _)
  -- case54: `step`, a descent completed
  case case54 =>
    rename_i shape shaped _ _ _ read descendSound produced inside weighed atMost levelFrom
      framesSound
    have described := tailShape_toExpression shaped
    have descended := descendSound weighed atMost fun _ => by
      rw [described]; exact admits.alternativeCalls produced inside
    rw [read, described] at descended
    obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := descended
    simp only [List.append_nil] at reachedIs
    subst reachedIs
    exact propagate_success framesSound
      (levelFrom _ (.succeeded (List.getElem?_eq_getElem inside) evaluated))
  -- case55: `step`, a descent that failed
  -- case56: `step`, a descent that threw
  case case55 | case56 =>
    first
      | rename_i shape shaped read descendSound continueSound produced inside weighed atMost
          levelFrom framesSound
        have described := tailShape_toExpression shaped
        rw [read] at descendSound
      | rename_i shape shaped _ read descendSound continueSound produced inside weighed atMost
          levelFrom framesSound
        have described := tailShape_toExpression shaped
        rw [read] at descendSound
    have descended := descendSound weighed atMost fun _ => by
      rw [described]; exact admits.alternativeCalls produced inside
    rw [described] at descended
    exact continueSound produced inside weighed atMost levelFrom framesSound
      ⟨_, _, List.getElem?_eq_getElem inside, descended, rfl⟩
  -- case67: `continueAfterFailure`, the next alternative
  case case67 =>
    rename_i decided more stepSound produced _ weighed atMost levelFrom framesSound current
    obtain ⟨_, _, found, evaluated, notRead⟩ := current
    exact stepSound produced more weighed atMost
      (fun node later => levelFrom node (.next found evaluated notRead decided later)) framesSound
  -- case68: `continueAfterFailure`, no next alternative
  case case68 =>
    rename_i decided notMore _ inside _ _ _ _ _
    exact absurd (afterFailure_more decided inside) notMore
  -- case69: `continueAfterFailure`, the level fails and the unwinding is done
  case case69 =>
    rename_i decided _ unwound _ _ _ _ levelFrom framesSound current
    obtain ⟨_, _, found, evaluated, notRead⟩ := current
    have propagated := propagate_unwind framesSound
      (levelFrom _ (.fails found evaluated notRead decided))
    split <;> rename_i same <;> rw [unwound] at same <;> cases same
    exact propagated.1 unwound
  -- case70: `continueAfterFailure`, the level fails and a waiting level retries
  case case70 =>
    rename_i decided _ _ _ _ _ _ unwound stepSound produced _ _ _ levelFrom framesSound current
    obtain ⟨_, _, found, evaluated, notRead⟩ := current
    have propagated := propagate_unwind framesSound
      (levelFrom _ (.fails found evaluated notRead decided))
    split <;> rename_i same <;> rw [unwound] at same <;> cases same
    obtain ⟨more, retryWeighed, retryAtMost, retryFrom, belowSound, outer⟩ := propagated.2 unwound
    rw [← outer]
    exact stepSound produced more retryWeighed retryAtMost retryFrom belowSound
  -- case58: `descend`, the tail call
  case case58 =>
    refine ⟨[], [], rfl, rfl, Nat.le_refl _,
      fun _ => by simp [TailShape.toExpression, PegExpression.leftCalls], fun inner node => ?_⟩
    refine ⟨inner.lift _, .nonterminal node, ?_⟩
    cases inner with
    | success => exact ⟨_, rfl⟩
    | failure | thrown =>
      simp [ShapeAnswer, ShapeLayers, resolveLayers, NodeResult.lift, Result.failed]
  -- case59: `descend`, the items before it derived, within the base
  case case59 =>
    rename_i nonterminal base position positionRemaining depth accumulated layers before last
      outcome children rest left newDepth read bounded deeperSound atBaseSound lastSound weighed
      atMost atBaseCalls
    obtain ⟨evaluated, evaluatedWeighed⟩ :=
      admits.partEvaluated weighed atMost atBaseCalls deeperSound atBaseSound
    simp only [outcome] at read
    rw [read] at evaluated evaluatedWeighed
    simp only [Outcome.Weighed] at evaluatedWeighed
    have sequenceCalls := sequenceLeftCalls_append (nullable := nullableNonterminals table) before
      [last.toExpression nonterminal]
    have lighter := EvaluatesSequence.lighter evaluated
    simp only [Outcome.result, Result.LighterThan, weightAt] at lighter
    have leftAtMost : left ≤ positionRemaining := by
      unfold Weighed at weighed evaluatedWeighed
      omega
    have beforeNullable : left = positionRemaining →
        PegExpression.allNullableWith (nullableNonterminals table) before = true := fun same =>
      EvaluatesSequence.nullable admits.closed evaluated (by
        unfold Weighed at weighed evaluatedWeighed
        simp only [Outcome.result, Result.Unread, weightAt]
        omega)
    have lastCalls : ∀ callee ∈ (last.toExpression nonterminal).leftCalls
        (nullableNonterminals table), left = positionRemaining →
        callee ∈ ((TailShape.sequence before last).toExpression nonterminal).leftCalls
          (nullableNonterminals table) := fun callee calls same =>
      sequenceCalls.2 (beforeNullable same) callee (by
        simp only [PegExpression.sequenceLeftCalls, List.mem_append]
        exact .inl calls)
    have innerSound := lastSound evaluatedWeighed bounded (fun atBase callee calls =>
      atBaseCalls (by omega) callee (lastCalls callee calls (by omega)))
    generalize descend table rank top tokens dialect nonterminal base last rest left newDepth
      (children ++ accumulated) layers = descent at innerSound ⊢
    cases descent with
    | reachedTail reached reachedLayers tailRest tailLeft tailDepth =>
      obtain ⟨mine, newLayers, reachedIs, layersIs, tailAtMost, tailCalls, answers⟩ := innerSound
      refine ⟨mine ++ children, newLayers, by simp [reachedIs], layersIs, by omega,
        fun same => lastCalls nonterminal (tailCalls (by omega)) (by omega), fun inner node => ?_⟩
      obtain ⟨result, lastEvaluated, answer⟩ := answers inner node
      exact ⟨sequenceLastResult children result,
        .sequence (EvaluatesSequence.append_success evaluated
          (EvaluatesSequence.single lastEvaluated)),
        ShapeAnswer.sequence answer⟩
    | completed reached tailRest tailLeft =>
      obtain ⟨mine, completedDepth, reachedIs, lastEvaluated⟩ := innerSound
      exact ⟨mine ++ children, completedDepth, by simp [reachedIs],
        .sequence (EvaluatesSequence.append_success evaluated
          (EvaluatesSequence.single lastEvaluated))⟩
    | failed | thrownOut =>
      exact .sequence (EvaluatesSequence.append_success evaluated
        (EvaluatesSequence.single innerSound))
  -- case60: `descend`, derived beyond the base
  case case60 =>
    rename_i outcome _ _ _ _ read unbounded deeperSound atBaseSound weighed atMost atBaseCalls
    obtain ⟨evaluated, evaluatedWeighed⟩ :=
      admits.partEvaluated weighed atMost atBaseCalls deeperSound atBaseSound
    simp only [outcome] at read
    rw [read] at evaluated evaluatedWeighed
    have lighter := EvaluatesSequence.lighter evaluated
    simp only [Outcome.result, Result.LighterThan, weightAt] at lighter
    simp only [Outcome.Weighed] at evaluatedWeighed
    unfold Weighed at weighed evaluatedWeighed
    omega
  -- case61: `descend`, the items before it failed
  -- case62: `descend`, the items before it threw
  case case61 | case62 =>
    first
      | rename_i outcome read deeperSound atBaseSound weighed atMost atBaseCalls
        simp only [outcome] at read
      | rename_i outcome _ read deeperSound atBaseSound weighed atMost atBaseCalls
        simp only [outcome] at read
    obtain ⟨evaluated, _⟩ :=
      admits.partEvaluated weighed atMost atBaseCalls deeperSound atBaseSound
    rw [read] at evaluated
    exact .sequence (EvaluatesSequence.append_failed evaluated rfl)
  -- case63: `descend`, an optional layer that failed
  -- case65: `descend`, a throwing layer that failed
  case case63 | case65 =>
    first
      | rename_i read innerSound weighed atMost atBaseCalls
        have failed := innerSound weighed atMost atBaseCalls
        rw [read] at failed
        exact ⟨[], _, by simp, .optional failed⟩
      | rename_i read innerSound weighed atMost atBaseCalls
        have failed := innerSound weighed atMost atBaseCalls
        rw [read] at failed
        exact .throwing failed
  -- case64: `descend`, an optional layer that did not
  case case64 =>
    rename_i nonterminal base position positionRemaining depth accumulated layers inner notFailed
      innerSound weighed atMost atBaseCalls
    have descended := innerSound weighed atMost atBaseCalls
    revert notFailed descended
    cases descend table rank top tokens dialect nonterminal base inner position positionRemaining
        depth
        accumulated (.optional accumulated position positionRemaining :: layers) with
    | reachedTail reached reachedLayers rest left tailDepth =>
      intro _ descended
      obtain ⟨mine, newLayers, reachedIs, layersIs, leftAtMost, calls, answers⟩ := descended
      refine ⟨mine, newLayers ++ [.optional accumulated position positionRemaining], reachedIs,
        by simp [layersIs], leftAtMost, calls, fun node evaluatedNode => ?_⟩
      obtain ⟨result, evaluated, answer⟩ := answers node evaluatedNode
      exact ⟨optionalResult position depth result, .optional evaluated,
        ShapeAnswer.optional answer⟩
    | completed =>
      intro _ descended
      obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := descended
      exact ⟨mine, newDepth, reachedIs, .optional evaluated⟩
    | failed => exact fun notFailed => absurd rfl notFailed
    | thrownOut => exact fun _ descended => .optional descended
  -- case66: `descend`, a throwing layer that did not
  case case66 =>
    rename_i nonterminal base position positionRemaining depth accumulated layers inner rule
      notFailed innerSound weighed atMost atBaseCalls
    have descended := innerSound weighed atMost atBaseCalls
    revert notFailed descended
    cases descend table rank top tokens dialect nonterminal base inner position positionRemaining
        depth
        accumulated (.throwing rule :: layers) with
    | reachedTail reached reachedLayers rest left tailDepth =>
      intro _ descended
      obtain ⟨mine, newLayers, reachedIs, layersIs, leftAtMost, calls, answers⟩ := descended
      refine ⟨mine, newLayers ++ [.throwing rule], reachedIs, by simp [layersIs], leftAtMost,
        calls, fun node evaluatedNode => ?_⟩
      obtain ⟨result, evaluated, answer⟩ := answers node evaluatedNode
      exact ⟨throwingResult rule result, .throwing evaluated, ShapeAnswer.throwing answer⟩
    | completed =>
      intro _ descended
      obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := descended
      exact ⟨mine, newDepth, reachedIs, .throwing evaluated⟩
    | failed => exact fun notFailed => absurd rfl notFailed
    | thrownOut => exact fun _ descended => .throwing descended

end Soundness

/-! ## The book's PEG -/

/-- What `Admits` asks of the book's PEG beyond `admissible`, checked
for every nonterminal of both dialects: the nullable nonterminals are
closed, every rank lies below the top, and every production has an
alternative. -/
theorem grammarTable_checks (dialect : Dialect) :
    allNonterminals.all (fun nonterminal =>
      (!(grammarTable dialect nonterminal).nullableWith
          (nullableNonterminals (grammarTable dialect)) ||
        (nullableNonterminals (grammarTable dialect)).contains nonterminal) &&
      decide (grammarRank nonterminal < grammarTop) &&
      !(grammarTable dialect nonterminal).alternativesOf.1.isEmpty) = true := by
  cases dialect <;> decide +kernel

/-- The book's PEG, in either dialect, is admissible as the proofs read
it. -/
theorem grammarTable_admits (dialect : Dialect) :
    Admits (grammarTable dialect) grammarRank grammarTop := by
  have listed : ∀ nonterminal, nonterminal ∈ allNonterminals := fun nonterminal =>
    List.mem_of_getElem? (allNonterminals_index nonterminal)
  have checked := List.all_eq_true.mp (grammarTable_checks dialect)
  have admissibleTable : admissible (grammarTable dialect) grammarRank = true := by
    cases dialect
    · exact grammarTable_admissible.1
    · exact grammarTable_admissible.2
  unfold admissible at admissibleTable
  have ranked := List.all_eq_true.mp admissibleTable
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro nonterminal nullable
    have holds := checked nonterminal (listed nonterminal)
    simp only [nullable, Bool.not_true, Bool.false_or, Bool.and_eq_true] at holds
    exact holds.1.1
  · intro nonterminal callee calls
    have holds := ranked nonterminal (listed nonterminal)
    simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at holds
    exact holds.1 callee calls
  · intro nonterminal
    have holds := checked nonterminal (listed nonterminal)
    simp only [Bool.and_eq_true, decide_eq_true_eq] at holds
    exact holds.1.2
  · intro nonterminal empty
    have holds := checked nonterminal (listed nonterminal)
    simp [empty] at holds

/-- The reference parser's first step answers what the relation says
the start symbol answers at the beginning of the tokens. -/
theorem parseNonterminal_evaluates (dialect : Dialect) (nonterminal : Nonterminal)
    (tokens : List GrammarToken) :
    EvaluatesNode (grammarTable dialect) tokens.toArray dialect nonterminal ⟨[], 0⟩ 0
      (step (grammarTable dialect) grammarRank grammarTop tokens.toArray dialect nonterminal
        (grammarTable dialect nonterminal).alternativesOf.1
        (grammarTable dialect nonterminal).alternativesOf.2 (inputWeight tokens) [] 0 none ⟨[], 0⟩
        (inputWeight tokens) 0).result := by
  have admits := grammarTable_admits dialect
  have positive : 0 < (grammarTable dialect nonterminal).alternativesOf.1.length := by
    have nonempty := admits.inhabited nonterminal
    generalize (grammarTable dialect nonterminal).alternativesOf.1 = alternatives at nonempty ⊢
    cases alternatives with
    | nil => exact absurd rfl nonempty
    | cons => simp
  exact (interpreter_sound (grammarTable dialect) grammarRank grammarTop tokens.toArray dialect
    admits).2.2.2.2.2.1 nonterminal _ _ (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 rfl positive
    (parseStart_weighed tokens) (Nat.le_refl _) (fun _ held => held) trivial

/-- The converse: whatever the relation says a nonterminal answers at
the beginning of the tokens is what the reference parser's first step
answers, since the relation is deterministic. -/
-- spec: syntax.peg
theorem evaluatesNode_eq_step {dialect : Dialect} {nonterminal : Nonterminal}
    {tokens : List GrammarToken} {result : NodeResult}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens.toArray dialect nonterminal ⟨[], 0⟩ 0
      result) :
    result =
      (step (grammarTable dialect) grammarRank grammarTop tokens.toArray dialect nonterminal
        (grammarTable dialect nonterminal).alternativesOf.1
        (grammarTable dialect nonterminal).alternativesOf.2 (inputWeight tokens) [] 0 none ⟨[], 0⟩
        (inputWeight tokens) 0).result :=
  EvaluatesAlternatives.deterministic evaluated (parseNonterminal_evaluates dialect nonterminal tokens)

/-- What the reference parser accepts, the relation derives: the start
symbol succeeds at the beginning of the tokens, leaving only the
end-of-input token, and the tree breaks no condition. -/
-- spec: syntax.peg
theorem parse_evaluates {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {rest : List GrammarToken}
    (accepted : parse dialect start tokens = .success tree rest) :
    ∃ last restPosition, rest = [last] ∧ last.kind = .endOfInput ∧
      restPosition.input tokens.toArray = [last] ∧ firstCondition tree = none ∧
      EvaluatesNode (grammarTable dialect) tokens.toArray dialect start ⟨[], 0⟩ 0
        (.success tree restPosition) := by
  have evaluated := parseNonterminal_evaluates dialect start tokens
  unfold parse parseNonterminal at accepted
  dsimp only at accepted
  generalize step (grammarTable dialect) grammarRank grammarTop tokens.toArray dialect start
      (grammarTable dialect start).alternativesOf.1 (grammarTable dialect start).alternativesOf.2
      (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 = outcome
    at evaluated accepted
  cases outcome with
  | success parsedTree restPosition left =>
    dsimp only at accepted
    generalize restIs : restPosition.input tokens.toArray = restTokens at accepted
    rcases restTokens with _ | ⟨last, _ | ⟨next, more⟩⟩
    · simp at accepted
    · dsimp only at accepted
      by_cases isEnd : (last.kind == .endOfInput) = true
      · rw [ite_eq_left isEnd] at accepted
        cases noCondition : firstCondition parsedTree with
        | some rule => rw [noCondition] at accepted; cases accepted
        | none =>
          rw [noCondition] at accepted
          cases accepted
          exact ⟨last, restPosition, rfl, by simpa using isEnd, restIs, noCondition, evaluated⟩
      · rw [ite_eq_right isEnd] at accepted
        cases accepted
    · simp at accepted
  | failure => cases accepted
  | thrown rule => cases accepted

end FormalModel.Grammar
