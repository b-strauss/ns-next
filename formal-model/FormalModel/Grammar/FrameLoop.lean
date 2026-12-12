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
interpreter's answer is the relation's one answer.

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

end FormalModel.Grammar
