import FormalModel.Grammar.Semantics

/-!
# The interpreter computes the PEG's meaning

`evaluate` and its frame loop (`step`, `descend`, `unwind`,
`resolveLayers`, `assemble`; `Peg.lean`) answer what the big-step
relation `Evaluates` says an expression answers (`Semantics.lean`): the
weight the interpreter carries, the rank bound it measures termination
by and the stack of frames it runs a nonterminal's own tail call on
change nothing the relation sees (`evaluate_sound`, `step_sound`). Since
the relation is deterministic (`Evaluates.deterministic`), the
interpreter's answer is the relation's one answer
(`evaluatesNode_eq_step`).

The theorem holds of an admissible table (`Admits`): Ford's
well-formedness, which `grammarTable_admissible` checks for the book's
PEG, says that a call the rank bound refuses is never made, so that the
interpreter's failure there, which the relation does not have, never
happens; and a production has at least one alternative. A frame waiting
for its tail call is read as what its alternative answers once the call
has answered (`FrameSound`): the descent into the alternative proves it
(`descend_sound`), and the loop's answer is the outermost level's
(`step_sound`).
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
  | choice alternatives =>
    simp only [PegExpression.leftCalls]
    exact choiceLeftCalls_of_mem member callee calls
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
  | .optional inner, shape, found => by
    simp only [tailShape, Option.map_eq_some_iff] at found
    obtain ⟨innerShape, innerFound, rfl⟩ := found
    simp only [TailShape.toExpression, tailShape_toExpression innerFound]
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
  | .throwing _ :: others, outer, none => by
    simp only [List.cons_append, resolveLayers]
    exact resolveLayers_append others outer _
  | .throwing _ :: others, outer, some _ => by
    simp only [List.cons_append, resolveLayers]
    exact resolveLayers_append others outer _

/-- A failure as a node's result says how it failed. -/
theorem NodeResult.ofFailure_lift_failed {depth : Nat} (result : Option RefusalRule) :
    ((NodeResult.ofFailure result).lift depth).failed = some result := by
  cases result <;> rfl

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
    (readTerminal tokens terminal input remaining).map (fun read => (read.1, read.2.1)) =
      readAt tokens terminal input := by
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
      cases splitAt : terminal.split token with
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
      EvaluatesSequence table tokens before input depth accumulated
          (.success middleChildren middle middleDepth) →
        EvaluatesSequence table tokens later middle middleDepth middleChildren result →
          EvaluatesSequence table tokens (before ++ later) input depth accumulated result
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
      EvaluatesSequence table tokens before input depth accumulated result →
        result.failed = some failed →
          EvaluatesSequence table tokens (before ++ later) input depth accumulated result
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
    (evaluated : Evaluates table tokens item input depth result) :
    EvaluatesSequence table tokens [item] input depth accumulated
      (sequenceLastResult accumulated result) := by
  cases result with
  | success children rest newDepth => exact .cons evaluated .nil
  | failure => exact .stops evaluated rfl
  | thrown rule => exact .stops evaluated rfl

end SequenceFacts

/-! ## What a waiting frame means -/

section Frames

variable (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
  (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)

/-- A level of `nonterminal` begun at `start` that has come to its
alternative `alternative`, holding `pending`, answers what the level
answers from its first alternative: the alternatives before failed as
the choice hands on. -/
def LevelFrom (alternative : Nat) (pending : Option RefusalRule) (start : Position)
    (depth : Nat) : Prop :=
  ∀ node, EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative pending
      start depth node →
    EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none start depth node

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
    LevelFrom table tokens nonterminal alternatives labeled frame.alternative frame.pending
      frame.start frame.depth ∧
    ∀ inner, EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none innerStart
        innerDepth inner →
      ∃ expression result, alternatives[frame.alternative]? = some expression ∧
        Evaluates table tokens expression frame.start frame.depth result ∧
        FrameAnswer frame.accumulated frame.layers inner result

/-- Every waiting frame is sound, each the tail call of the one below
it, the innermost that of the level begun at `innerStart`. -/
def FramesSound (base : Nat) : Position → Nat → List Frame → Prop
  | _, _, [] => True
  | innerStart, innerDepth, frame :: below =>
    FrameSound table tokens nonterminal alternatives labeled base frame innerStart innerDepth ∧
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
      FramesSound table tokens nonterminal alternatives labeled base start depth frames →
        EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none start depth
            (.success tree rest) →
          EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none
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
      FramesSound table tokens nonterminal alternatives labeled base start depth frames →
        EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none start depth
            (.ofFailure result) →
          (∀ {outcome : NodeOutcome},
            unwind nonterminal alternatives.length labeled frames result = .done outcome →
              EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none
                (outermost start depth frames).1 (outermost start depth frames).2
                outcome.result) ∧
          (∀ {below : List Frame} {alternative : Nat} {held : Option RefusalRule}
              {position : Position} {remaining retryDepth : Nat},
            unwind nonterminal alternatives.length labeled frames result =
                .retry below alternative held position remaining retryDepth →
              alternative < alternatives.length ∧ Weighed tokens position remaining ∧
                remaining ≤ base ∧
                LevelFrom table tokens nonterminal alternatives labeled alternative held position
                  retryDepth ∧
                FramesSound table tokens nonterminal alternatives labeled base position retryDepth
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
    (nullable : List Nonterminal) (nonterminal : Nonterminal) (expression : PegExpression)
    (position : Position) (positionRemaining depth : Nat) (accumulated : List DerivationTree)
    (layers : List Layer) : Descent → Prop
  | .reachedTail reached reachedLayers rest left tailDepth =>
    ∃ mine newLayers, reached = mine ++ accumulated ∧ reachedLayers = newLayers ++ layers ∧
      left ≤ positionRemaining ∧
      (left = positionRemaining → nonterminal ∈ expression.leftCalls nullable) ∧
      ∀ inner, EvaluatesNode table tokens nonterminal rest tailDepth inner →
        ∃ result, Evaluates table tokens expression position depth result ∧
          ShapeAnswer accumulated mine newLayers inner result
  | .completed reached rest _ =>
    ∃ mine newDepth, reached = mine ++ accumulated ∧
      Evaluates table tokens expression position depth (.success mine rest newDepth)
  | .failed => Evaluates table tokens expression position depth .failure
  | .thrownOut rule => Evaluates table tokens expression position depth (.thrown rule)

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

section Soundness

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken)

set_option maxHeartbeats 2000000 in
mutual

/-- An expression entered weighed, every call it makes at its position
ranking below the bound it is entered with, answers what the relation
says it answers. -/
theorem evaluate_sound (admits : Admits table rank top) (expression : PegExpression)
    (input : Position) (remaining bound depth : Nat) (weighed : Weighed tokens input remaining)
    (bounded : BoundAbove rank (expression.leftCalls (nullableNonterminals table)) bound) :
    Evaluates table tokens expression input depth
      (evaluate table rank top tokens expression input remaining bound depth).result := by
  cases expression with
  | terminal terminal =>
    rw [evaluate]
    have agree := readTerminal_readAt (terminal := terminal) weighed
    generalize readTerminal tokens terminal input remaining = read at agree ⊢
    cases read with
    | none => exact .terminalFails agree.symm
    | some triple =>
      obtain ⟨token, rest, left⟩ := triple
      exact .terminal agree.symm
  | nonterminal nonterminal =>
    rw [evaluate]
    have ranked : rank nonterminal < bound :=
      bounded nonterminal (by simp [PegExpression.leftCalls])
    simp only [ranked, ↓reduceDIte]
    rcases produced : (table nonterminal).alternativesOf with ⟨alternatives, labeled⟩
    dsimp only
    rw [NodeOutcome.lift_result]
    have positive : 0 < alternatives.length := by
      have nonempty := admits.inhabited nonterminal
      rw [produced] at nonempty
      cases alternatives with
      | nil => exact absurd rfl nonempty
      | cons => simp
    have stepped := step_sound admits nonterminal alternatives labeled remaining [] 0 none input
      remaining depth produced positive weighed (Nat.le_refl _) (fun _ held => held) trivial
    exact Evaluates.nonterminal (by rw [produced]; exact stepped)
  | sequence items =>
    rw [evaluate]
    exact .sequence (evaluateSequence_sound admits items input remaining bound depth [] weighed
      bounded)
  | choice alternatives =>
    rw [evaluate]
    exact .choice (evaluateChoice_sound admits alternatives input remaining bound depth weighed
      bounded)
  | labeledChoice alternatives =>
    rw [evaluate]
    exact .labeledChoice (evaluateLabeled_sound admits alternatives input remaining bound depth
      none weighed bounded)
  | star inner =>
    rw [evaluate]
    exact .star (evaluateStar_sound admits inner input remaining bound depth [] weighed bounded)
  | plus inner =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    have innerWeighed := evaluate_weighed table rank top tokens inner input remaining bound depth
      weighed
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound innerWeighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      unfold Outcome.Weighed Weighed at innerWeighed
      unfold Weighed at weighed
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        refine .plusMore innerSound (by unfold weightAt; omega)
          (evaluateStar_sound admits inner rest left top newDepth children innerWeighed
            (BoundAbove.top admits.belowTop))
      · simp only [consumed, ↓reduceDIte]
        exact .plusOnce innerSound (by unfold weightAt; omega)
    | failure => exact .plusFails innerSound rfl
    | thrown rule => exact .plusFails innerSound rfl
  | optional inner =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound ⊢
    cases outcome <;> exact .optional innerSound
  | notFollowedBy inner =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound ⊢
    cases outcome <;> exact .notFollowedBy innerSound
  | followedBy inner =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound ⊢
    cases outcome <;> exact .followedBy innerSound
  | throwing inner rule =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound ⊢
    cases outcome <;> exact .throwing innerSound
  | touching inner =>
    rw [evaluate]
    split
    · rename_i joined
      exact .touching joined (evaluate_sound admits inner input remaining bound depth weighed
        bounded)
    · rename_i apart
      exact .touchingFails (by simpa using apart)
  | level inner =>
    rw [evaluate]
    split
    · rename_i deep
      exact .levelTooDeep deep
    · rename_i within
      have innerSound := evaluate_sound admits inner input remaining bound (depth + 1) weighed
        bounded
      generalize evaluate table rank top tokens inner input remaining bound (depth + 1) = outcome
        at innerSound ⊢
      cases outcome <;> exact .level within innerSound
  | opensLevel inner =>
    rw [evaluate]
    have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
    generalize evaluate table rank top tokens inner input remaining bound depth = outcome
      at innerSound ⊢
    cases outcome with
    | success children rest left newDepth =>
      have opened := Evaluates.opensLevel (table := table) (tokens := tokens) innerSound
      dsimp only
      by_cases deep : nestingLimit ≤ newDepth
      · simp only [deep, ↓reduceIte]
        simp only [Outcome.result, opensLevelResult, deep, ↓reduceIte] at opened
        exact opened
      · simp only [deep, ↓reduceIte]
        simp only [Outcome.result, opensLevelResult, deep, ↓reduceIte] at opened
        exact opened
    | failure => exact .opensLevel innerSound
    | thrown rule => exact .opensLevel innerSound
termination_by (remaining, bound, 0, 2 * sizeOf expression, 0)
decreasing_by all_goals (try subst_vars); all_goals lexicographic

theorem evaluateSequence_sound (admits : Admits table rank top) (items : List PegExpression)
    (input : Position) (remaining bound depth : Nat) (accumulated : List DerivationTree)
    (weighed : Weighed tokens input remaining)
    (bounded : BoundAbove rank (PegExpression.sequenceLeftCalls (nullableNonterminals table) items)
      bound) :
    EvaluatesSequence table tokens items input depth accumulated
      (evaluateSequence table rank top tokens items input remaining bound depth
        accumulated).result := by
  cases items with
  | nil =>
    rw [evaluateSequence]
    exact .nil
  | cons item later =>
    rw [evaluateSequence]
    have itemSound := evaluate_sound admits item input remaining bound depth weighed
      (bounded.mono fun callee member => by
        simp only [PegExpression.sequenceLeftCalls, List.mem_append]
        exact .inl member)
    have itemWeighed := evaluate_weighed table rank top tokens item input remaining bound depth
      weighed
    generalize evaluate table rank top tokens item input remaining bound depth = outcome
      at itemSound itemWeighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      unfold Outcome.Weighed at itemWeighed
      have lighter := Evaluates.lighter itemSound
      simp only [Outcome.result, Result.LighterThan, weightAt] at lighter
      by_cases consumed : left < remaining
      · simp only [consumed, ↓reduceDIte]
        exact .cons itemSound (evaluateSequence_sound admits later rest left top newDepth
          (children ++ accumulated) itemWeighed (BoundAbove.top admits.belowTop))
      · simp only [consumed, ↓reduceDIte]
        by_cases same : left = remaining
        · simp only [same, ↓reduceDIte]
          have unread : Result.Unread tokens input (.success children rest newDepth) := by
            unfold Weighed at weighed itemWeighed
            simp only [Result.Unread, weightAt]
            omega
          have itemNullable := Evaluates.nullable admits.closed itemSound unread
          subst same
          exact .cons itemSound (evaluateSequence_sound admits later rest left bound newDepth
            (children ++ accumulated) itemWeighed (bounded.mono fun callee member => by
              simp only [PegExpression.sequenceLeftCalls, List.mem_append, itemNullable,
                ↓reduceIte]
              exact .inr member))
        · exfalso
          unfold Weighed at weighed itemWeighed
          omega
    | failure => exact .stops itemSound rfl
    | thrown rule => exact .stops itemSound rfl
termination_by (remaining, bound, 0, 2 * sizeOf items + 1, 0)
decreasing_by all_goals (try subst same); all_goals (try subst_vars); all_goals lexicographic

theorem evaluateChoice_sound (admits : Admits table rank top) (alternatives : List PegExpression)
    (input : Position) (remaining bound depth : Nat) (weighed : Weighed tokens input remaining)
    (bounded : BoundAbove rank
      (PegExpression.choiceLeftCalls (nullableNonterminals table) alternatives) bound) :
    EvaluatesChoice table tokens alternatives input depth
      (evaluateChoice table rank top tokens alternatives input remaining bound depth).result := by
  cases alternatives with
  | nil =>
    rw [evaluateChoice]
    exact .nil
  | cons alternative later =>
    rw [evaluateChoice]
    have alternativeSound := evaluate_sound admits alternative input remaining bound depth weighed
      (bounded.mono fun callee member => by
        simp only [PegExpression.choiceLeftCalls, List.mem_append]
        exact .inl member)
    generalize evaluate table rank top tokens alternative input remaining bound depth = outcome
      at alternativeSound ⊢
    cases outcome with
    | failure =>
      exact .failed alternativeSound (evaluateChoice_sound admits later input remaining bound
        depth weighed (bounded.mono fun callee member => by
          simp only [PegExpression.choiceLeftCalls, List.mem_append]
          exact .inr member))
    | success => exact .decided alternativeSound (by simp [Outcome.result, Result.failed])
    | thrown => exact .decided alternativeSound (by simp [Outcome.result, Result.failed])
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals (try subst_vars); all_goals lexicographic

theorem evaluateLabeled_sound (admits : Admits table rank top) (alternatives : List PegExpression)
    (input : Position) (remaining bound depth : Nat) (pending : Option RefusalRule)
    (weighed : Weighed tokens input remaining)
    (bounded : BoundAbove rank
      (PegExpression.choiceLeftCalls (nullableNonterminals table) alternatives) bound) :
    EvaluatesLabeled table tokens alternatives input depth pending
      (evaluateLabeled table rank top tokens alternatives input remaining bound depth
        pending).result := by
  cases alternatives with
  | nil => cases pending <;> (rw [evaluateLabeled]; exact .nil)
  | cons alternative later =>
    rw [evaluateLabeled]
    have alternativeSound := evaluate_sound admits alternative input remaining bound depth weighed
      (bounded.mono fun callee member => by
        simp only [PegExpression.choiceLeftCalls, List.mem_append]
        exact .inl member)
    have laterBounded : BoundAbove rank
        (PegExpression.choiceLeftCalls (nullableNonterminals table) later) bound :=
      bounded.mono fun callee member => by
        simp only [PegExpression.choiceLeftCalls, List.mem_append]
        exact .inr member
    generalize evaluate table rank top tokens alternative input remaining bound depth = outcome
      at alternativeSound ⊢
    cases outcome with
    | failure =>
      exact .failed alternativeSound (evaluateLabeled_sound admits later input remaining bound
        depth pending weighed laterBounded)
    | thrown rule =>
      exact .thrown alternativeSound (evaluateLabeled_sound admits later input remaining bound
        depth (pending.or (some rule)) weighed laterBounded)
    | success => exact .succeeded alternativeSound
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals (try subst_vars); all_goals lexicographic

theorem evaluateStar_sound (admits : Admits table rank top) (inner : PegExpression)
    (input : Position) (remaining bound depth : Nat) (accumulated : List DerivationTree)
    (weighed : Weighed tokens input remaining)
    (bounded : BoundAbove rank (inner.leftCalls (nullableNonterminals table)) bound) :
    EvaluatesStar table tokens inner input depth accumulated
      (evaluateStar table rank top tokens inner input remaining bound depth
        accumulated).result := by
  rw [evaluateStar]
  have innerSound := evaluate_sound admits inner input remaining bound depth weighed bounded
  have innerWeighed := evaluate_weighed table rank top tokens inner input remaining bound depth
    weighed
  generalize evaluate table rank top tokens inner input remaining bound depth = outcome
    at innerSound innerWeighed ⊢
  cases outcome with
  | success children rest left newDepth =>
    dsimp only
    unfold Outcome.Weighed Weighed at innerWeighed
    unfold Weighed at weighed
    by_cases consumed : left < remaining
    · simp only [consumed, ↓reduceDIte]
      exact .more innerSound (by unfold weightAt; omega)
        (evaluateStar_sound admits inner rest left top newDepth (children ++ accumulated)
          innerWeighed (BoundAbove.top admits.belowTop))
    · simp only [consumed, ↓reduceDIte]
      exact .unconsumed innerSound (by unfold weightAt; omega)
  | failure => exact .fails innerSound
  | thrown rule => exact .throws innerSound
termination_by (remaining, bound, 0, 2 * sizeOf inner + 1, 0)
decreasing_by all_goals (try subst_vars); all_goals lexicographic

/-- The frame loop answers the outermost level's node: where the current
level and every waiting frame are sound, what `step` answers is what the
relation says the nonterminal's alternatives answer where the outermost
level began. -/
theorem step_sound (admits : Admits table rank top) (nonterminal : Nonterminal)
    (alternatives : List PegExpression) (labeled : Bool) (base : Nat) (frames : List Frame)
    (alternative : Nat) (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat)
    (produced : (table nonterminal).alternativesOf = (alternatives, labeled))
    (inside : alternative < alternatives.length)
    (weighed : Weighed tokens position positionRemaining) (atMost : positionRemaining ≤ base)
    (levelFrom : LevelFrom table tokens nonterminal alternatives labeled alternative pending
      position depth)
    (framesSound : FramesSound table tokens nonterminal alternatives labeled base position depth
      frames) :
    EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none
      (outermost position depth frames).1 (outermost position depth frames).2
      (step table rank top tokens nonterminal alternatives labeled base frames alternative pending
        position positionRemaining depth).result := by
  rw [step]
  simp only [inside, ↓reduceDIte]
  have found : alternatives[alternative]? = some alternatives[alternative] :=
    List.getElem?_eq_getElem inside
  have member : alternatives[alternative] ∈ (table nonterminal).alternativesOf.1 := by
    rw [produced]
    exact List.getElem_mem inside
  have callsBelow : BoundAbove rank
      (alternatives[alternative].leftCalls (nullableNonterminals table)) (rank nonterminal) :=
    fun callee calls => admits.ranked nonterminal callee (alternativesOf_leftCalls member callee calls)
  rcases shaped : tailShape nonterminal alternatives[alternative] with _ | shape
  · dsimp only
    have evaluated : Evaluates table tokens alternatives[alternative] position depth
        (if deeper : positionRemaining < base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining top depth
          else if atBase : positionRemaining = base then
            evaluate table rank top tokens alternatives[alternative] position
              positionRemaining (rank nonterminal) depth
          else .failure).result := by
      by_cases deeper : positionRemaining < base
      · simp only [deeper, ↓reduceDIte]
        exact evaluate_sound admits alternatives[alternative] position positionRemaining top depth
          weighed (BoundAbove.top admits.belowTop)
      · simp only [deeper, ↓reduceDIte]
        have atBase : positionRemaining = base := by omega
        simp only [dite_eq_left_of_eq_true (eq_true atBase)]
        exact evaluate_sound admits alternatives[alternative] position positionRemaining
          (rank nonterminal) depth weighed callsBelow
    generalize (if deeper : positionRemaining < base then
          evaluate table rank top tokens alternatives[alternative] position
            positionRemaining top depth
        else if atBase : positionRemaining = base then
          evaluate table rank top tokens alternatives[alternative] position
            positionRemaining (rank nonterminal) depth
        else .failure) = outcome at evaluated ⊢
    cases outcome with
    | success children rest left newDepth =>
      exact propagate_success framesSound (levelFrom _ (.succeeded found evaluated))
    | failure =>
      exact continueAfterFailure_sound admits nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth none produced inside weighed atMost
        levelFrom framesSound ⟨_, _, found, evaluated, rfl⟩
    | thrown rule =>
      exact continueAfterFailure_sound admits nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth (some rule) produced inside weighed
        atMost levelFrom framesSound ⟨_, _, found, evaluated, rfl⟩
  · dsimp only
    have described := tailShape_toExpression shaped
    have descended := descend_sound admits nonterminal base shape position positionRemaining
      depth [] [] weighed atMost (fun _ => by rw [described]; exact callsBelow)
    have descendedWeighed := descend_weighed table rank top tokens nonterminal base shape position
      positionRemaining depth [] [] (fun _ absent => by cases absent) weighed
    rw [described] at descended
    generalize descend table rank top tokens nonterminal base shape position positionRemaining
      depth [] [] = descent at descended descendedWeighed ⊢
    cases descent with
    | reachedTail accumulated layers rest left tailDepth =>
      dsimp only [DescentSound] at descended
      obtain ⟨mine, newLayers, reachedIs, layersIs, leftAtMost, calls, answers⟩ := descended
      simp only [List.append_nil] at reachedIs layersIs
      subst reachedIs
      subst layersIs
      dsimp only
      by_cases consumed : left < positionRemaining
      · simp only [consumed, ↓reduceDIte]
        have pushed : FramesSound table tokens nonterminal alternatives labeled base rest tailDepth
            (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ ::
              frames) := by
          refine ⟨⟨inside, weighed, atMost, levelFrom, ?_⟩, framesSound⟩
          intro inner level
          have node : EvaluatesNode table tokens nonterminal rest tailDepth inner := by
            unfold EvaluatesNode
            rw [produced]
            exact level
          obtain ⟨result, evaluatedAlternative, answer⟩ := answers inner node
          exact ⟨alternatives[alternative], result, found, evaluatedAlternative,
            ShapeAnswer.toFrame answer⟩
        exact step_sound admits nonterminal alternatives labeled base
          (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ :: frames)
          0 none rest left tailDepth produced (by omega) descendedWeighed.2 (by omega)
          (fun _ held => held) pushed
      · exfalso
        have called := calls (by omega)
        exact Nat.lt_irrefl _
          (admits.ranked nonterminal nonterminal (alternativesOf_leftCalls member nonterminal called))
    | completed accumulated rest left =>
      dsimp only [DescentSound] at descended
      obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := descended
      simp only [List.append_nil] at reachedIs
      subst reachedIs
      exact propagate_success framesSound (levelFrom _ (.succeeded found evaluated))
    | failed =>
      exact continueAfterFailure_sound admits nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth none produced inside weighed atMost
        levelFrom framesSound ⟨_, _, found, descended, rfl⟩
    | thrownOut rule =>
      exact continueAfterFailure_sound admits nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth (some rule) produced inside weighed
        atMost levelFrom framesSound ⟨_, _, found, descended, rfl⟩
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 1)
decreasing_by
  all_goals (try subst atBase)
  all_goals first
    | lexicographic
    | (simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.left; exact loopPotential_push _ inside rfl rfl consumed)

/-- After the current level's alternative failed with `result`, the loop
answers the outermost level's node. -/
theorem continueAfterFailure_sound (admits : Admits table rank top) (nonterminal : Nonterminal)
    (alternatives : List PegExpression) (labeled : Bool) (base : Nat) (frames : List Frame)
    (alternative : Nat) (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat) (result : Option RefusalRule)
    (produced : (table nonterminal).alternativesOf = (alternatives, labeled))
    (inside : alternative < alternatives.length)
    (weighed : Weighed tokens position positionRemaining) (atMost : positionRemaining ≤ base)
    (levelFrom : LevelFrom table tokens nonterminal alternatives labeled alternative pending
      position depth)
    (framesSound : FramesSound table tokens nonterminal alternatives labeled base position depth
      frames)
    (current : ∃ expression evaluatedResult, alternatives[alternative]? = some expression ∧
      Evaluates table tokens expression position depth evaluatedResult ∧
      evaluatedResult.failed = some result) :
    EvaluatesAlternatives table tokens nonterminal alternatives labeled 0 none
      (outermost position depth frames).1 (outermost position depth frames).2
      (continueAfterFailure table rank top tokens nonterminal alternatives labeled base frames
        alternative pending position positionRemaining depth result).result := by
  rw [continueAfterFailure]
  simp only [inside, ↓reduceDIte]
  obtain ⟨expression, evaluatedResult, found, evaluated, notRead⟩ := current
  cases decided : afterFailure labeled (alternative + 1 == alternatives.length) pending result with
  | nextAlternative held =>
    dsimp only
    have more := afterFailure_more decided inside
    simp only [more, ↓reduceDIte]
    exact step_sound admits nonterminal alternatives labeled base frames (alternative + 1) held
      position positionRemaining depth produced more weighed atMost
      (fun node later => levelFrom node (.next found evaluated notRead decided later)) framesSound
  | levelFails levelResult =>
    dsimp only
    have propagated := propagate_unwind framesSound
      (levelFrom _ (.fails found evaluated notRead decided))
    cases unwound : unwind nonterminal alternatives.length labeled frames levelResult with
    | done outcome => exact propagated.1 unwound
    | retry below retried held retryPosition retryRemaining retryDepth =>
      obtain ⟨more, retryWeighed, retryAtMost, retryFrom, belowSound, same⟩ :=
        propagated.2 unwound
      rw [← same]
      exact step_sound admits nonterminal alternatives labeled base below retried held
        retryPosition retryRemaining retryDepth produced more retryWeighed retryAtMost retryFrom
        belowSound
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

/-- A descent into an alternative answers what the relation says the
alternative answers, a tail call reached standing for every answer the
call may give. -/
theorem descend_sound (admits : Admits table rank top) (nonterminal : Nonterminal) (base : Nat)
    (shape : TailShape) (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer)
    (weighed : Weighed tokens position positionRemaining) (atMost : positionRemaining ≤ base)
    (atBaseCalls : positionRemaining = base → BoundAbove rank
      ((shape.toExpression nonterminal).leftCalls (nullableNonterminals table)) (rank nonterminal)) :
    DescentSound table tokens (nullableNonterminals table) nonterminal
      (shape.toExpression nonterminal) position positionRemaining depth accumulated layers
      (descend table rank top tokens nonterminal base shape position positionRemaining depth
        accumulated layers) := by
  cases shape with
  | call =>
    rw [descend]
    refine ⟨[], [], rfl, rfl, Nat.le_refl _,
      fun _ => by simp [TailShape.toExpression, PegExpression.leftCalls], ?_⟩
    intro inner node
    refine ⟨inner.lift depth, .nonterminal node, ?_⟩
    cases inner with
    | success tree rest => exact ⟨depth, rfl⟩
    | failure => simp [ShapeAnswer, ShapeLayers, resolveLayers, NodeResult.lift, Result.failed]
    | thrown rule =>
      simp [ShapeAnswer, ShapeLayers, resolveLayers, NodeResult.lift, Result.failed]
  | sequence before last =>
    rw [descend]
    have sequenceCalls := sequenceLeftCalls_append (nullable := nullableNonterminals table) before
      [last.toExpression nonterminal]
    have evaluated : EvaluatesSequence table tokens before position depth []
        (if deeper : positionRemaining < base then
            evaluateSequence table rank top tokens before position positionRemaining top depth []
          else if atBase : positionRemaining = base then
            evaluateSequence table rank top tokens before position positionRemaining
              (rank nonterminal) depth []
          else .failure).result ∧
        (if deeper : positionRemaining < base then
            evaluateSequence table rank top tokens before position positionRemaining top depth []
          else if atBase : positionRemaining = base then
            evaluateSequence table rank top tokens before position positionRemaining
              (rank nonterminal) depth []
          else .failure).Weighed tokens := by
      by_cases deeper : positionRemaining < base
      · simp only [deeper, ↓reduceDIte]
        exact ⟨evaluateSequence_sound admits before position positionRemaining top depth []
            weighed (BoundAbove.top admits.belowTop),
          evaluateSequence_weighed table rank top tokens before position positionRemaining top
            depth [] weighed⟩
      · simp only [deeper, ↓reduceDIte]
        have atBase : positionRemaining = base := by omega
        simp only [dite_eq_left_of_eq_true (eq_true atBase)]
        exact ⟨evaluateSequence_sound admits before position positionRemaining (rank nonterminal)
            depth [] weighed ((atBaseCalls atBase).mono sequenceCalls.1),
          evaluateSequence_weighed table rank top tokens before position positionRemaining
            (rank nonterminal) depth [] weighed⟩
    obtain ⟨evaluated, evaluatedWeighed⟩ := evaluated
    generalize (if deeper : positionRemaining < base then
          evaluateSequence table rank top tokens before position positionRemaining top depth []
        else if atBase : positionRemaining = base then
          evaluateSequence table rank top tokens before position positionRemaining
            (rank nonterminal) depth []
        else .failure) = outcome at evaluated evaluatedWeighed ⊢
    cases outcome with
    | success children rest left newDepth =>
      dsimp only
      unfold Outcome.Weighed at evaluatedWeighed
      have lighter := EvaluatesSequence.lighter evaluated
      simp only [Outcome.result, Result.LighterThan, weightAt] at lighter
      have leftAtMost : left ≤ positionRemaining := by
        unfold Weighed at weighed evaluatedWeighed
        omega
      have bounded : left ≤ base := by omega
      simp only [bounded, ↓reduceDIte]
      have beforeNullable : left = positionRemaining →
          PegExpression.allNullableWith (nullableNonterminals table) before = true := by
        intro same
        have unread : Result.Unread tokens position (.success children rest newDepth) := by
          unfold Weighed at weighed evaluatedWeighed
          simp only [Result.Unread, weightAt]
          omega
        exact EvaluatesSequence.nullable admits.closed evaluated unread
      have lastCalls : ∀ callee ∈ (last.toExpression nonterminal).leftCalls
          (nullableNonterminals table), left = positionRemaining →
          callee ∈ ((TailShape.sequence before last).toExpression nonterminal).leftCalls
            (nullableNonterminals table) := by
        intro callee calls same
        exact sequenceCalls.2 (beforeNullable same) callee (by
          simp only [PegExpression.sequenceLeftCalls, List.mem_append]
          exact .inl calls)
      have innerSound := descend_sound admits nonterminal base last rest left newDepth
        (children ++ accumulated) layers evaluatedWeighed bounded (fun atBase callee calls =>
          atBaseCalls (by omega) callee (lastCalls callee calls (by omega)))
      generalize descend table rank top tokens nonterminal base last rest left newDepth
        (children ++ accumulated) layers = descent at innerSound ⊢
      cases descent with
      | reachedTail reached reachedLayers tailRest tailLeft tailDepth =>
        dsimp only [DescentSound] at innerSound ⊢
        obtain ⟨mine, newLayers, reachedIs, layersIs, tailAtMost, tailCalls, answers⟩ :=
          innerSound
        refine ⟨mine ++ children, newLayers, by simp [reachedIs], layersIs, by omega, ?_, ?_⟩
        · intro same
          exact lastCalls nonterminal (tailCalls (by omega)) (by omega)
        · intro inner node
          obtain ⟨result, lastEvaluated, answer⟩ := answers inner node
          exact ⟨sequenceLastResult children result,
            .sequence (EvaluatesSequence.append_success evaluated
              (EvaluatesSequence.single lastEvaluated)),
            ShapeAnswer.sequence answer⟩
      | completed reached tailRest tailLeft =>
        dsimp only [DescentSound] at innerSound ⊢
        obtain ⟨mine, completedDepth, reachedIs, lastEvaluated⟩ := innerSound
        exact ⟨mine ++ children, completedDepth, by simp [reachedIs],
          .sequence (EvaluatesSequence.append_success evaluated
            (EvaluatesSequence.single lastEvaluated))⟩
      | failed =>
        exact .sequence (EvaluatesSequence.append_success evaluated
          (EvaluatesSequence.single innerSound))
      | thrownOut rule =>
        exact .sequence (EvaluatesSequence.append_success evaluated
          (EvaluatesSequence.single innerSound))
    | failure => exact .sequence (EvaluatesSequence.append_failed evaluated rfl)
    | thrown rule => exact .sequence (EvaluatesSequence.append_failed evaluated rfl)
  | optional inner =>
    rw [descend]
    have innerSound := descend_sound admits nonterminal base inner position positionRemaining
      depth accumulated (.optional accumulated position positionRemaining :: layers) weighed atMost
      atBaseCalls
    generalize descend table rank top tokens nonterminal base inner position positionRemaining
      depth accumulated (.optional accumulated position positionRemaining :: layers) = descent
      at innerSound ⊢
    cases descent with
    | reachedTail reached reachedLayers rest left tailDepth =>
      dsimp only [DescentSound] at innerSound ⊢
      obtain ⟨mine, newLayers, reachedIs, layersIs, leftAtMost, calls, answers⟩ := innerSound
      refine ⟨mine, newLayers ++ [.optional accumulated position positionRemaining], reachedIs,
        by simp [layersIs], leftAtMost, calls, ?_⟩
      intro node evaluatedNode
      obtain ⟨result, evaluated, answer⟩ := answers node evaluatedNode
      exact ⟨optionalResult position depth result, .optional evaluated, ShapeAnswer.optional answer⟩
    | completed reached rest left =>
      dsimp only [DescentSound] at innerSound ⊢
      obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := innerSound
      exact ⟨mine, newDepth, reachedIs, .optional evaluated⟩
    | failed =>
      dsimp only [DescentSound] at innerSound ⊢
      exact ⟨[], depth, by simp, .optional innerSound⟩
    | thrownOut rule =>
      dsimp only [DescentSound] at innerSound ⊢
      exact .optional innerSound
  | throwing inner rule =>
    rw [descend]
    have innerSound := descend_sound admits nonterminal base inner position positionRemaining
      depth accumulated (.throwing rule :: layers) weighed atMost atBaseCalls
    generalize descend table rank top tokens nonterminal base inner position positionRemaining
      depth accumulated (.throwing rule :: layers) = descent at innerSound ⊢
    cases descent with
    | reachedTail reached reachedLayers rest left tailDepth =>
      dsimp only [DescentSound] at innerSound ⊢
      obtain ⟨mine, newLayers, reachedIs, layersIs, leftAtMost, calls, answers⟩ := innerSound
      refine ⟨mine, newLayers ++ [.throwing rule], reachedIs, by simp [layersIs], leftAtMost,
        calls, ?_⟩
      intro node evaluatedNode
      obtain ⟨result, evaluated, answer⟩ := answers node evaluatedNode
      exact ⟨throwingResult rule result, .throwing evaluated, ShapeAnswer.throwing answer⟩
    | completed reached rest left =>
      dsimp only [DescentSound] at innerSound ⊢
      obtain ⟨mine, newDepth, reachedIs, evaluated⟩ := innerSound
      exact ⟨mine, newDepth, reachedIs, .throwing evaluated⟩
    | failed =>
      dsimp only [DescentSound] at innerSound ⊢
      exact .throwing innerSound
    | thrownOut thrownRule =>
      dsimp only [DescentSound] at innerSound ⊢
      exact .throwing innerSound
termination_by (base, rank nonterminal, 1, sizeOf shape, 0)
decreasing_by all_goals (try subst atBase); all_goals (try subst_vars); all_goals lexicographic

end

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
    EvaluatesNode (grammarTable dialect) tokens.toArray nonterminal ⟨[], 0⟩ 0
      (step (grammarTable dialect) grammarRank grammarTop tokens.toArray nonterminal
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
  exact step_sound (grammarTable dialect) grammarRank grammarTop tokens.toArray admits nonterminal
    _ _ (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 rfl positive
    (parseStart_weighed tokens) (Nat.le_refl _) (fun _ held => held) trivial

/-- The converse: whatever the relation says a nonterminal answers at
the beginning of the tokens is what the reference parser's first step
answers, since the relation is deterministic. -/
-- spec: syntax.peg
theorem evaluatesNode_eq_step {dialect : Dialect} {nonterminal : Nonterminal}
    {tokens : List GrammarToken} {result : NodeResult}
    (evaluated : EvaluatesNode (grammarTable dialect) tokens.toArray nonterminal ⟨[], 0⟩ 0
      result) :
    result =
      (step (grammarTable dialect) grammarRank grammarTop tokens.toArray nonterminal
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
      EvaluatesNode (grammarTable dialect) tokens.toArray start ⟨[], 0⟩ 0
        (.success tree restPosition) := by
  have evaluated := parseNonterminal_evaluates dialect start tokens
  unfold parse parseNonterminal at accepted
  dsimp only at accepted
  generalize step (grammarTable dialect) grammarRank grammarTop tokens.toArray start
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
