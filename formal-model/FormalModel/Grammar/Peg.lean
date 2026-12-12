import FormalModel.Grammar.Conditions

/-!
# The book's PEG as data, and its interpreter

The book reads its grammar as a parsing expression grammar with labeled
failures (`r[syntax.peg]`; `docs/design/formal-model.md`, "The reference
parser", decision 36). `PegExpression` is that notation as data, and
`evaluate` interprets it: one generic function over a table of
expressions (`PegTable.lean`), whose admissibility -- no left recursion,
no repetition of an expression that can succeed without reading -- is a
certificate the kernel checks (`Admissible.lean`).

An expression answers a success with the children it derived and the
input it left, a plain failure, or a throw of a label (`Outcome`); a
nonterminal wraps its alternative's children in a node of Task 8's
`DerivationTree`, numbered by the alternative of the book's production
it took, an inner choice told apart by its children
(`formal-model.md`, "The grammar as a declarative relation").

**Termination without fuel.** The interpreter carries the weight of the
input left, `remaining` -- `inputWeight` of it, each terminal weighing
the square of its byte width and one more -- rather than computing it,
so that whether an expression read anything is one comparison. Every
terminal read whole lowers it by the terminal's weight, and a split
lowers it too, since what it leaves covers exactly the split token's
bytes after its first (`touchesThrough`); a split whose rest weighs as
much as the token is refused, which no split of a lexed token is. The
recursion is well founded on `(remaining, bound, tier, size, subtier)`:
`bound` is the admissibility rank (`Admissible.lean`) of the nonterminal
entered at the current position, a nonterminal entered again there must
rank below it, and the bound returns to `top` once a terminal is read.
A left recursion the ranks do not allow answers a failure, which the
admissibility certificate proves never happens.

**Repetitions are loops.** A repetition, a sequence and a choice are
tail-recursive over their parts, and a nonterminal's own tail call --
`statements → expression ["." statements]`, `typeExpr`, `setterBound`,
`blockArgTypes`, which the book accepts at any length -- is run by
`step`, a loop over a stack of frames on the heap that assembles Task
8's right-nested tree when the innermost alternative completes. So the
native stack grows only with the nesting the limit bounds
(`r[syntax.nesting-limit]`): entering a 129th level throws
`syntax.nesting-limit` (decision 37), and the table enters each level
only where its reading is committed, where `ns-syntax` enters it.

**Positions and memoization.** The input is a `Position`, the pieces a
split left and the index of the next terminal, so that where a
nonterminal was entered is compared at once: the compiled code of
`step` is `PegMemo.lean`'s memoized interpreter, proved to answer the
same, which reads a nested part that several alternatives begin with
once rather than once for each.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Expressions -/

/-- The book's parsing expressions (`r[syntax.peg]`): a terminal, read
whole or, at `Terminal.closingAngle` and `Terminal.expectedBar`, split
(decision 28); a nonterminal; a sequence; an ordered choice `a | b`; the
book's labeled choice `p1 /{L} p2`; the repetitions `x*` and `x+`; an
optional part `[x]`; the predicates `!x` and `&x`; the throw `x^r`; a
joined part `~ x`, whose first token touches the one before it, the
joins of a `-` with its number and of a `||` with its special tokens
written with it; and the two marks of the nesting limit, `level x`,
inside which `x` stands one level deeper, and `opensLevel x`, after
whose match everything that follows in its production stands one level
deeper, as each setter keyword of an expression's chain does; entering a
level past the limit, before anything inside it is read, throws
`syntax.nesting-limit` (`r[syntax.nesting-limit]`). -/
-- spec: syntax.peg
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.nesting-limit
inductive PegExpression where
  | terminal (terminal : Terminal)
  | nonterminal (nonterminal : Nonterminal)
  | sequence (items : List PegExpression)
  | choice (alternatives : List PegExpression)
  /-- `p1 /{L} p2 /{L} …`: where an alternative throws, the next is
  tried, and where every later one fails or throws, the refusal is the
  first label thrown. `L` is every label thrown beneath the first
  alternative, which is whatever it throws, the nesting limit's
  included. -/
  | labeledChoice (alternatives : List PegExpression)
  | star (inner : PegExpression)
  | plus (inner : PegExpression)
  | optional (inner : PegExpression)
  | notFollowedBy (inner : PegExpression)
  | followedBy (inner : PegExpression)
  /-- `inner^rule`: where `inner` fails, the parse ends refused under
  `rule`. -/
  | throwing (inner : PegExpression) (rule : RefusalRule)
  | touching (inner : PegExpression)
  | level (inner : PegExpression)
  | opensLevel (inner : PegExpression)
  deriving Repr

namespace PegExpression

/-- A token of exactly this kind. -/
@[reducible] def token (kind : TokenKind) : PegExpression := .terminal (.kind kind)

/-- An identifier taken by its text. -/
@[reducible] def word (text : String) : PegExpression := .terminal (.word text)

/-- A nonterminal. -/
@[reducible] def rule (nonterminal : Nonterminal) : PegExpression := .nonterminal nonterminal

/-- A binary selector spelled so. -/
@[reducible] def selector (text : String) : PegExpression := .terminal (.selector text)

/-- The alternatives of a production and whether they are a labeled
choice: a top-level choice numbers its alternatives from 0, any other
expression is the production's one alternative. -/
def alternativesOf : PegExpression → List PegExpression × Bool
  | .choice alternatives => (alternatives, false)
  | .labeledChoice alternatives => (alternatives, true)
  | other => ([other], false)

end PegExpression

/-! ## Outcomes -/

deriving instance Hashable for TokenKind
deriving instance Hashable for GrammarToken

/-- A position in the input: the pieces a split left of the terminal
read last, and the index of the next of the lexer's terminals. The
input at a position is its pieces and the terminals from its index on
(`Position.input`); a position, unlike that list, is compared in a
step, which the memoized interpreter's table needs (`PegMemo.lean`). -/
structure Position where
  pieces : List GrammarToken
  index : Nat
  deriving DecidableEq, Hashable

/-- The input at `position` in `tokens`. -/
def Position.input (tokens : Array GrammarToken) (position : Position) : List GrammarToken :=
  position.pieces ++ tokens.toList.drop position.index

/-- The terminal at `position` and the position after it. -/
def Position.next (tokens : Array GrammarToken) : Position → Option (GrammarToken × Position)
  | ⟨piece :: pieces, index⟩ => some (piece, ⟨pieces, index⟩)
  | ⟨[], index⟩ => if inside : index < tokens.size then some (tokens[index], ⟨[], index + 1⟩)
    else none

/-- What an expression answers: the children it derived, last first, the
input it left with its weight and the nesting depth after it; a plain
failure; or a throw of a label. -/
inductive Outcome where
  | success (reversedChildren : List DerivationTree) (rest : Position)
      (remaining : Nat) (depth : Nat)
  | failure
  | thrown (rule : RefusalRule)

/-- What a nonterminal answers: its tree and the input it left, with its
weight; a plain failure; or a throw. -/
inductive NodeOutcome where
  | success (tree : DerivationTree) (rest : Position) (remaining : Nat)
  | failure
  | thrown (rule : RefusalRule)

/-- A nonterminal's outcome as the outcome of the expression that
calls it, `depth` deep: its tree its one child. -/
def NodeOutcome.lift (depth : Nat) : NodeOutcome → Outcome
  | .success tree rest remaining => .success [tree] rest remaining depth
  | .failure => .failure
  | .thrown rule => .thrown rule

/-- What the reference parser answers (`r[syntax.peg]`): a derivation
tree and the input it left, a plain failure, or a refusal with its
rule. `parse` answers no plain failure: at the start symbol it becomes
the start symbol's rule. -/
-- spec: syntax.peg
inductive ParseResult where
  | success (tree : DerivationTree) (rest : List GrammarToken)
  | failure
  | thrown (rule : RefusalRule)
  deriving DecidableEq, Repr

/-- A forest of children given last first, built in one loop. -/
def DerivationForest.ofReversed : List DerivationTree → DerivationForest → DerivationForest
  | [], built => built
  | child :: earlier, built => DerivationForest.ofReversed earlier (.cons child built)

/-! ## Weights -/

/-- A terminal's weight: the square of its byte width, and one, so that
reading any terminal lowers the input's weight, and a split, whose
pieces after the first cover the token's other bytes, each at least one,
lowers it too. -/
def tokenWeight (token : GrammarToken) : Nat :=
  (token.stop - token.start) * (token.stop - token.start) + 1

/-- The weight of a list of terminals. -/
def inputWeight : List GrammarToken → Nat
  | [] => 0
  | token :: rest => tokenWeight token + inputWeight rest

/-- The weight of a list of terminals added to `sum`, as a loop. -/
def inputWeightOnto : Nat → List GrammarToken → Nat
  | sum, [] => sum
  | sum, token :: rest => inputWeightOnto (sum + tokenWeight token) rest

/-- The weight of a list of terminals, by the loop. -/
def inputWeightLoop (tokens : List GrammarToken) : Nat := inputWeightOnto 0 tokens

theorem inputWeightOnto_eq : ∀ (sum : Nat) (tokens : List GrammarToken),
    inputWeightOnto sum tokens = sum + inputWeight tokens
  | _, [] => rfl
  | sum, token :: rest => by
    rw [inputWeightOnto, inputWeightOnto_eq, inputWeight, Nat.add_assoc]

/-- The compiled code weighs the input by the loop, so that a text of a
hundred thousand terminals needs no native stack as deep;
`inputWeight` states what the weight is. -/
@[csimp]
theorem inputWeight_eq_loop : @inputWeight = @inputWeightLoop := by
  funext tokens
  rw [inputWeightLoop, inputWeightOnto_eq, Nat.zero_add]

/-- The split a terminal class reads a token as, where it reads one:
the closing `>` and the `|` expected (decision 28). -/
def Terminal.split : Terminal → GrammarToken → Option (GrammarToken × List GrammarToken)
  | .closingAngle, token => splitClosingAngle token
  | .expectedBar, token => splitDoubleBar token
  | _, _ => none

/-- A terminal read at `position`, whole or split (`Matches`): the
terminal as read, the position after it and the weight of the input
left, below `remaining`. -/
def readTerminal (tokens : Array GrammarToken) (terminal : Terminal) (position : Position)
    (remaining : Nat) : Option (GrammarToken × Position × { left : Nat // left < remaining }) :=
  match position.next tokens with
  | none => none
  | some (token, after) =>
    if terminal.accepts token then
      if bounded : tokenWeight token ≤ remaining then
        some (token, after, ⟨remaining - tokenWeight token, by unfold tokenWeight at *; omega⟩)
      else none
    else
      match terminal.split token with
      | some (first, more) =>
        if bounded : inputWeight more < tokenWeight token ∧ tokenWeight token ≤ remaining then
          some (first, ⟨more ++ after.pieces, after.index⟩,
            ⟨remaining - tokenWeight token + inputWeight more, by omega⟩)
        else none
      | none => none

/-- Whether the terminal at `position` is joined to the one before it. -/
def beginsTouching (tokens : Array GrammarToken) (position : Position) : Bool :=
  match position.next tokens with
  | some (token, _) => token.joined
  | none => false

/-! ## The tail calls a nonterminal makes to itself -/

/-- Where an alternative calls its own nonterminal last: the call
itself, the last item of a sequence, inside an optional part or inside
a throw. -/
inductive TailShape where
  | call
  | sequence (before : List PegExpression) (last : TailShape)
  | optional (inner : TailShape)
  | throwing (inner : TailShape) (rule : RefusalRule)

mutual

/-- The tail shape of an alternative of `nonterminal`, if it calls
`nonterminal` last. -/
def tailShape (nonterminal : Nonterminal) : PegExpression → Option TailShape
  | .nonterminal called => if called = nonterminal then some .call else none
  | .sequence items => tailShapeOfItems nonterminal [] items
  | .optional inner => (tailShape nonterminal inner).map .optional
  | .throwing inner rule => (tailShape nonterminal inner).map (·.throwing rule)
  | _ => none

/-- The tail shape of a sequence whose items before `items` are
`before`: its last item's. -/
def tailShapeOfItems (nonterminal : Nonterminal) (before : List PegExpression) :
    List PegExpression → Option TailShape
  | [] => none
  | [last] => (tailShape nonterminal last).map (TailShape.sequence before)
  | item :: later => tailShapeOfItems nonterminal (before ++ [item]) later

end

/-- What surrounds a pending tail call, innermost first: an optional
part, with the children, the input and its weight from before it, where
the alternative completes if the call fails; a throw, which a failure of
the call becomes. -/
inductive Layer where
  | optional (saved : List DerivationTree) (position : Position) (remaining : Nat)
  | throwing (rule : RefusalRule)

/-- A level of a nonterminal waiting for its tail call: the alternative
it took, the label its labeled choice holds, where it began, its depth,
the children before the call, last first, and the layers around it. -/
structure Frame where
  alternative : Nat
  pending : Option RefusalRule
  start : Position
  startRemaining : Nat
  depth : Nat
  accumulated : List DerivationTree
  layers : List Layer

/-- A tail call's failure (`none`) or throw resolved by the layers
around it: an optional part completes the alternative, a throw turns a
failure into its label; otherwise the alternative fails as the call
did. -/
def resolveLayers :
    List Layer → Option RefusalRule →
      (List DerivationTree × Position × Nat) ⊕ Option RefusalRule
  | [], result => .inr result
  | .optional saved position remaining :: _, none => .inl (saved, position, remaining)
  | .optional .. :: outer, some rule => resolveLayers outer (some rule)
  | .throwing rule :: outer, none => resolveLayers outer (some rule)
  | .throwing _ :: outer, some thrown => resolveLayers outer (some thrown)

/-- The tree of every waiting level once the innermost has completed as
`tree`: each frame's node, its tail call's tree last. -/
def assemble (nonterminal : Nonterminal) : List Frame → DerivationTree → DerivationTree
  | [], tree => tree
  | frame :: below, tree =>
    assemble nonterminal below
      (.node nonterminal frame.alternative (.ofReversed (tree :: frame.accumulated) .nil))

/-- How a level of a choice goes on after its alternative failed with
`result`, `none` a plain failure: the next alternative, with the label a
labeled choice now holds, or the level's own refusal. -/
inductive AfterFailure where
  | nextAlternative (pending : Option RefusalRule)
  | levelFails (result : Option RefusalRule)

/-- The book's choices after an alternative fails (`r[syntax.peg]`): an
ordered choice tries the next alternative after a plain failure and
passes a throw on; a labeled choice tries the next after either, holding
the first label thrown, and refuses with it where none is left. -/
-- spec: syntax.peg
def afterFailure (labeled : Bool) (isLast : Bool) (pending result : Option RefusalRule) :
    AfterFailure :=
  if labeled then
    let held := pending.or result
    if isLast then .levelFails held else .nextAlternative held
  else
    match result with
    | some rule => .levelFails (some rule)
    | none => if isLast then .levelFails none else .nextAlternative pending

/-- What unwinding the waiting levels after a failed tail call answers:
the nonterminal's outcome, or a level to try again at its next
alternative, with the levels below it. -/
inductive UnwindResult where
  | done (outcome : NodeOutcome)
  | retry (frames : List Frame) (alternative : Nat) (pending : Option RefusalRule)
      (position : Position) (remaining : Nat) (depth : Nat)

/-- A failure as a nonterminal's outcome. -/
def NodeOutcome.ofFailure : Option RefusalRule → NodeOutcome
  | none => .failure
  | some rule => .thrown rule

/-- Unwinds the waiting levels after the innermost failed with `result`:
each level resolves the failure through its layers, completes where an
optional part was around the call, and otherwise fails its alternative,
which its choice answers (`afterFailure`). -/
def unwind (nonterminal : Nonterminal) (alternativeCount : Nat) (labeled : Bool) :
    List Frame → Option RefusalRule → UnwindResult
  | [], result => .done (.ofFailure result)
  | frame :: below, result =>
    match resolveLayers frame.layers result with
    | .inl (saved, position, remaining) =>
      .done (.success
        (assemble nonterminal below
          (.node nonterminal frame.alternative (.ofReversed saved .nil))) position remaining)
    | .inr failed =>
      match afterFailure labeled (frame.alternative + 1 == alternativeCount) frame.pending
          failed with
      | .nextAlternative pending =>
        if frame.alternative + 1 < alternativeCount then
          .retry below (frame.alternative + 1) pending frame.start frame.startRemaining frame.depth
        else unwind nonterminal alternativeCount labeled below pending
      | .levelFails levelResult => unwind nonterminal alternativeCount labeled below levelResult

/-! ## The potential of the frame loop -/

/-- A waiting level's share of the potential: the alternatives it has
left, at the weight of the input where it began. -/
def frameTerm (alternativeCount : Nat) (frame : Frame) : Nat :=
  (alternativeCount - frame.alternative - 1) * (alternativeCount + 1) ^ frame.startRemaining

/-- The waiting levels' potential. -/
def framesPotential (alternativeCount : Nat) : List Frame → Nat
  | [] => 0
  | frame :: below => frameTerm alternativeCount frame + framesPotential alternativeCount below

/-- The frame loop's potential, which every step lowers: each level's
alternatives left, weighted by a power of the input's weight where it
began, the current level's own alternative counted. -/
def loopPotential (alternativeCount : Nat) (frames : List Frame) (alternative remaining : Nat) :
    Nat :=
  framesPotential alternativeCount frames +
    (alternativeCount - alternative) * (alternativeCount + 1) ^ remaining

theorem power_positive (base exponent : Nat) : 0 < (base + 1) ^ exponent :=
  Nat.pow_pos (Nat.succ_pos base)

/-- Trying the next alternative lowers the potential. -/
theorem loopPotential_next {alternativeCount alternative remaining : Nat} {frames : List Frame}
    (valid : alternative < alternativeCount) :
    loopPotential alternativeCount frames (alternative + 1) remaining <
      loopPotential alternativeCount frames alternative remaining := by
  unfold loopPotential
  have positive := power_positive alternativeCount remaining
  have split : (alternativeCount - alternative) * (alternativeCount + 1) ^ remaining =
      (alternativeCount - (alternative + 1)) * (alternativeCount + 1) ^ remaining +
        (alternativeCount + 1) ^ remaining := by
    rw [show alternativeCount - alternative = (alternativeCount - (alternative + 1)) + 1 by omega,
      Nat.succ_mul]
  omega

/-- A tail call, which waits the current level and begins the called one
on less input, lowers the potential. -/
theorem loopPotential_push {alternativeCount alternative remaining left : Nat}
    {frames : List Frame} (frame : Frame) (valid : alternative < alternativeCount)
    (sameAlternative : frame.alternative = alternative)
    (sameStart : frame.startRemaining = remaining) (consumed : left < remaining) :
    loopPotential alternativeCount (frame :: frames) 0 left <
      loopPotential alternativeCount frames alternative remaining := by
  simp only [loopPotential, framesPotential, frameTerm]
  rw [sameAlternative, sameStart, Nat.sub_zero]
  have below : alternativeCount * (alternativeCount + 1) ^ left <
      (alternativeCount + 1) ^ remaining := by
    have step : (alternativeCount + 1) ^ (left + 1) ≤ (alternativeCount + 1) ^ remaining :=
      Nat.pow_le_pow_right (Nat.succ_pos _) consumed
    rw [Nat.pow_succ] at step
    have positive := power_positive alternativeCount left
    have expand : (alternativeCount + 1) ^ left * (alternativeCount + 1) =
        alternativeCount * (alternativeCount + 1) ^ left + (alternativeCount + 1) ^ left := by
      rw [Nat.mul_succ, Nat.mul_comm]
    omega
  have split : (alternativeCount - alternative) * (alternativeCount + 1) ^ remaining =
      (alternativeCount - alternative - 1) * (alternativeCount + 1) ^ remaining +
        (alternativeCount + 1) ^ remaining := by
    rw [show alternativeCount - alternative = (alternativeCount - alternative - 1) + 1 by omega,
      Nat.succ_mul, Nat.add_sub_cancel]
  omega

/-- A level unwinding tries again has no more potential than the levels
it came from. -/
theorem unwind_retry_le {nonterminal : Nonterminal} {alternativeCount : Nat} {labeled : Bool} :
    ∀ {frames : List Frame} {result : Option RefusalRule} {below : List Frame}
      {alternative : Nat} {pending : Option RefusalRule} {position : Position}
      {remaining depth : Nat},
    unwind nonterminal alternativeCount labeled frames result =
        .retry below alternative pending position remaining depth →
      loopPotential alternativeCount below alternative remaining ≤
        framesPotential alternativeCount frames
  | [], _, _, _, _, _, _, _, unwound => by simp [unwind] at unwound
  | frame :: others, result, below, alternative, pending, position, remaining, depth, unwound => by
    unfold unwind at unwound
    split at unwound
    · cases unwound
    · split at unwound
      · split at unwound
        · cases unwound
          simp only [loopPotential, framesPotential, frameTerm]
          have same : alternativeCount - (frame.alternative + 1) =
              alternativeCount - frame.alternative - 1 := by omega
          rw [same]
          omega
        · have earlier := unwind_retry_le unwound
          simp only [framesPotential]
          omega
      · have earlier := unwind_retry_le unwound
        simp only [framesPotential]
        omega

/-- A level unwinding tries again has less potential than the loop had
while its current level still had an alternative. -/
theorem unwind_retry_lt {nonterminal : Nonterminal} {alternativeCount : Nat} {labeled : Bool}
    {frames : List Frame} {result : Option RefusalRule} {below : List Frame}
    {alternative current : Nat} {pending : Option RefusalRule} {position : Position}
    {remaining currentRemaining depth : Nat}
    (unwound : unwind nonterminal alternativeCount labeled frames result =
        .retry below alternative pending position remaining depth)
    (valid : current < alternativeCount) :
    loopPotential alternativeCount below alternative remaining <
      loopPotential alternativeCount frames current currentRemaining := by
  have earlier := unwind_retry_le unwound
  have positive := power_positive alternativeCount currentRemaining
  have share : 0 < (alternativeCount - current) * (alternativeCount + 1) ^ currentRemaining :=
    Nat.mul_pos (by omega) positive
  unfold loopPotential at *
  omega

/-! ## Descending into an alternative that ends in a tail call -/

/-- What descending into an alternative's tail shape answers: the tail
call reached, with the children before it, last first, the layers
around it, the input, its weight and the depth there; the alternative
completed because an optional part around the call did not begin, with
its children and the input before that part; a failure; or a throw. -/
inductive Descent where
  | reachedTail (accumulated : List DerivationTree) (layers : List Layer)
      (rest : Position) (remaining : Nat) (depth : Nat)
  | completed (accumulated : List DerivationTree) (rest : Position) (remaining : Nat)
  | failed
  | thrownOut (rule : RefusalRule)

/-! ## The interpreter -/

section Interpreter

variable (table : Nonterminal → PegExpression) (rank : Nonterminal → Nat) (top : Nat)
  (tokens : Array GrammarToken)

/-- Proves a measure of the interpreter lower, lexicographically. -/
scoped macro "lexicographic" : tactic =>
  `(tactic| (simp_wf; first
    | (apply Prod.Lex.left; omega)
    | (apply Prod.Lex.right; apply Prod.Lex.left; omega)
    | (apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.left; omega)
    | (apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.left;
        omega)
    | (apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.right; omega)))

-- The hypotheses the branches name are read by the termination proofs
-- alone, which the linter does not see.
set_option linter.unusedVariables false in
mutual

/-- `expression` at `input`, whose weight is `remaining`, with the
nonterminals entered at this position ranking below `bound`, `depth`
levels of nesting deep (`r[syntax.peg]`). -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
def evaluate (expression : PegExpression) (input : Position)
    (remaining bound depth : Nat) : Outcome :=
  match expression with
  | .terminal terminal =>
    match readTerminal tokens terminal input remaining with
    | some (token, rest, left) => .success [.leaf token] rest left.1 depth
    | none => .failure
  | .nonterminal nonterminal =>
    if ranked : rank nonterminal < bound then
      let (alternatives, labeled) := (table nonterminal).alternativesOf
      (step nonterminal alternatives labeled remaining [] 0 none input remaining depth).lift depth
    else .failure
  | .sequence items => evaluateSequence items input remaining bound depth []
  | .choice alternatives => evaluateChoice alternatives input remaining bound depth
  | .labeledChoice alternatives => evaluateLabeled alternatives input remaining bound depth none
  | .star inner => evaluateStar inner input remaining bound depth []
  | .plus inner =>
    match evaluate inner input remaining bound depth with
    | .success children rest left newDepth =>
      if consumed : left < remaining then evaluateStar inner rest left top newDepth children
      else .success children rest left newDepth
    | .failure => .failure
    | .thrown rule => .thrown rule
  | .optional inner =>
    match evaluate inner input remaining bound depth with
    | .failure => .success [] input remaining depth
    | other => other
  | .notFollowedBy inner =>
    match evaluate inner input remaining bound depth with
    | .success .. => .failure
    | .failure => .success [] input remaining depth
    | .thrown rule => .thrown rule
  | .followedBy inner =>
    match evaluate inner input remaining bound depth with
    | .success .. => .success [] input remaining depth
    | .failure => .failure
    | .thrown rule => .thrown rule
  | .throwing inner rule =>
    match evaluate inner input remaining bound depth with
    | .failure => .thrown rule
    | other => other
  | .touching inner =>
    if beginsTouching tokens input then evaluate inner input remaining bound depth else .failure
  | .level inner =>
    if nestingLimit ≤ depth then .thrown .nestingLimit
    else
      match evaluate inner input remaining bound (depth + 1) with
      | .success children rest left _ => .success children rest left depth
      | other => other
  | .opensLevel inner =>
    match evaluate inner input remaining bound depth with
    | .success children rest left newDepth =>
      if nestingLimit ≤ newDepth then .thrown .nestingLimit
      else .success children rest left (newDepth + 1)
    | other => other
termination_by (remaining, bound, 0, 2 * sizeOf expression, 0)
decreasing_by all_goals lexicographic

/-- A sequence's items one after another, the children so far last
first. -/
def evaluateSequence (items : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) : Outcome :=
  match items with
  | [] => .success accumulated input remaining depth
  | item :: later =>
    match evaluate item input remaining bound depth with
    | .success children rest left newDepth =>
      if consumed : left < remaining then
        evaluateSequence later rest left top newDepth (children ++ accumulated)
      else if same : left = remaining then
        evaluateSequence later rest left bound newDepth (children ++ accumulated)
      else .failure
    | .failure => .failure
    | .thrown rule => .thrown rule
termination_by (remaining, bound, 0, 2 * sizeOf items + 1, 0)
decreasing_by all_goals (try subst same); all_goals lexicographic

/-- An ordered choice: the first alternative that derives; a throw ends
it. -/
def evaluateChoice (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) : Outcome :=
  match alternatives with
  | [] => .failure
  | alternative :: later =>
    match evaluate alternative input remaining bound depth with
    | .failure => evaluateChoice later input remaining bound depth
    | other => other
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

/-- The book's labeled choice: an alternative that fails or throws hands
on to the next, and where none derives, the refusal is the first label
thrown, or a plain failure where none was. -/
def evaluateLabeled (alternatives : List PegExpression) (input : Position)
    (remaining bound depth : Nat) (pending : Option RefusalRule) : Outcome :=
  match alternatives with
  | [] =>
    match pending with
    | some rule => .thrown rule
    | none => .failure
  | alternative :: later =>
    match evaluate alternative input remaining bound depth with
    | .failure => evaluateLabeled later input remaining bound depth pending
    | .thrown rule => evaluateLabeled later input remaining bound depth (pending.or (some rule))
    | success => success
termination_by (remaining, bound, 0, 2 * sizeOf alternatives + 1, 0)
decreasing_by all_goals lexicographic

/-- A repetition, as a loop: it ends where its expression fails, or
derives without reading, which admissibility excludes. -/
def evaluateStar (inner : PegExpression) (input : Position)
    (remaining bound depth : Nat) (accumulated : List DerivationTree) : Outcome :=
  match evaluate inner input remaining bound depth with
  | .success children rest left newDepth =>
    if consumed : left < remaining then
      evaluateStar inner rest left top newDepth (children ++ accumulated)
    else .success accumulated input remaining depth
  | .failure => .success accumulated input remaining depth
  | .thrown rule => .thrown rule
termination_by (remaining, bound, 0, 2 * sizeOf inner + 1, 0)
decreasing_by all_goals lexicographic

/-- The frame loop of `nonterminal` entered where the input weighed
`base`: tries alternative `alternative` at `position`, waiting its
level and beginning the called one where the alternative calls its own
nonterminal last, and assembling the tree once the innermost level
completes. -/
def step (nonterminal : Nonterminal) (alternatives : List PegExpression) (labeled : Bool)
    (base : Nat) (frames : List Frame) (alternative : Nat) (pending : Option RefusalRule)
    (position : Position) (positionRemaining depth : Nat) : NodeOutcome :=
  if valid : alternative < alternatives.length then
    let expression := alternatives[alternative]
    match tailShape nonterminal expression with
    | none =>
      let outcome :=
        if deeper : positionRemaining < base then
          evaluate expression position positionRemaining top depth
        else if atBase : positionRemaining = base then
          evaluate expression position positionRemaining (rank nonterminal) depth
        else .failure
      match outcome with
      | .success children rest left _ =>
        .success
          (assemble nonterminal frames
            (.node nonterminal alternative (.ofReversed children .nil))) rest left
      | .failure =>
        continueAfterFailure nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth none
      | .thrown rule =>
        continueAfterFailure nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth (some rule)
    | some shape =>
      match descend nonterminal base shape position positionRemaining depth [] [] with
      | .reachedTail accumulated layers rest left tailDepth =>
        if consumed : left < positionRemaining then
          step nonterminal alternatives labeled base
            (⟨alternative, pending, position, positionRemaining, depth, accumulated, layers⟩ ::
              frames) 0 none rest left tailDepth
        else
          continueAfterFailure nonterminal alternatives labeled base frames alternative pending
            position positionRemaining depth none
      | .completed accumulated rest left =>
        .success
          (assemble nonterminal frames
            (.node nonterminal alternative (.ofReversed accumulated .nil))) rest left
      | .failed =>
        continueAfterFailure nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth none
      | .thrownOut rule =>
        continueAfterFailure nonterminal alternatives labeled base frames alternative pending
          position positionRemaining depth (some rule)
  else .failure
termination_by
  (base, rank nonterminal, 2,
    loopPotential alternatives.length frames alternative positionRemaining, 1)
decreasing_by
  all_goals (try subst atBase)
  all_goals first
    | lexicographic
    | (simp_wf; apply Prod.Lex.right; apply Prod.Lex.right; apply Prod.Lex.right;
        apply Prod.Lex.left; exact loopPotential_push _ valid rfl rfl consumed)

/-- The current level's alternative failed with `result`: the choice
tries its next alternative, or the level fails and the waiting levels
unwind, one of them perhaps trying again. -/
def continueAfterFailure (nonterminal : Nonterminal) (alternatives : List PegExpression)
    (labeled : Bool) (base : Nat) (frames : List Frame) (alternative : Nat)
    (pending : Option RefusalRule) (position : Position)
    (positionRemaining depth : Nat) (result : Option RefusalRule) : NodeOutcome :=
  if valid : alternative < alternatives.length then
    match afterFailure labeled (alternative + 1 == alternatives.length) pending result with
    | .nextAlternative held =>
      if more : alternative + 1 < alternatives.length then
        step nonterminal alternatives labeled base frames (alternative + 1) held position
          positionRemaining depth
      else .failure
    | .levelFails levelResult =>
      match unwound : unwind nonterminal alternatives.length labeled frames levelResult with
      | .done outcome => outcome
      | .retry below retried held retryPosition retryRemaining retryDepth =>
        step nonterminal alternatives labeled base below retried held retryPosition
          retryRemaining retryDepth
  else .failure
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

/-- Descends into an alternative of `nonterminal` that ends in its tail
call, evaluating what stands before the call and recording the layers
around it. -/
def descend (nonterminal : Nonterminal) (base : Nat) (shape : TailShape)
    (position : Position) (positionRemaining depth : Nat)
    (accumulated : List DerivationTree) (layers : List Layer) : Descent :=
  match shape with
  | .call => .reachedTail accumulated layers position positionRemaining depth
  | .sequence before last =>
    let outcome :=
      if deeper : positionRemaining < base then
        evaluateSequence before position positionRemaining top depth []
      else if atBase : positionRemaining = base then
        evaluateSequence before position positionRemaining (rank nonterminal) depth []
      else .failure
    match outcome with
    | .success children rest left newDepth =>
      if bounded : left ≤ base then
        descend nonterminal base last rest left newDepth (children ++ accumulated) layers
      else .failed
    | .failure => .failed
    | .thrown rule => .thrownOut rule
  | .optional inner =>
    match descend nonterminal base inner position positionRemaining depth accumulated
        (.optional accumulated position positionRemaining :: layers) with
    | .failed => .completed accumulated position positionRemaining
    | other => other
  | .throwing inner rule =>
    match descend nonterminal base inner position positionRemaining depth accumulated
        (.throwing rule :: layers) with
    | .failed => .thrownOut rule
    | other => other
termination_by (base, rank nonterminal, 1, sizeOf shape, 0)
decreasing_by all_goals (try subst atBase); all_goals lexicographic

end

end Interpreter

end FormalModel.Grammar
