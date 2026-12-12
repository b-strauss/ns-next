import FormalModel.Grammar.Levels
import FormalModel.Grammar.Weight
import FormalModel.Grammar.Admissible

/-!
# The PEG's meaning, as a relation

The book reads its grammar as a parsing expression grammar with labeled
failures (`r[syntax.peg]`, decision 36). `Evaluates` states what an
expression answers at a position, at a nesting depth, as a big-step
relation over the table: no weight carried, no rank bound, no frame
loop -- a nonterminal is its production's alternatives tried in order,
each one an expression, its own tail call a nonterminal like any other.
It is the reading every later theorem about the reference parser speaks
of; `FrameLoop.lean` proves that the interpreter (`evaluate`, `step`,
`Peg.lean`) computes it, and so that the frame loop, the weight it
carries and the rank bound it measures termination by change nothing a
relation would see (`docs/design/formal-model.md`, "The reference
parser's theorem").

The relation mirrors the book's operators one by one: a terminal read
whole or split (decision 28), a sequence, an ordered choice that passes
a throw on, a labeled choice that tries its next alternative after a
throw and refuses with the first label where none derives, a repetition
that ends where its expression fails or reads nothing, an optional
part, the predicates `!x` and `&x`, which never turn a throw into a
success, the throw `x^r`, the join `~ x`, and the nesting limit's two
marks, a level throwing `syntax.nesting-limit` on entry past the limit.
It is deterministic (`Evaluates.deterministic`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Results -/

/-- What an expression answers: the children it derived, last first, the
position it left and the nesting depth after it; a plain failure; or a
throw of a label. -/
inductive Result where
  | success (reversedChildren : List DerivationTree) (rest : Position) (depth : Nat)
  | failure
  | thrown (rule : RefusalRule)

/-- What a nonterminal answers: its tree and the position it left; a
plain failure; or a throw. -/
inductive NodeResult where
  | success (tree : DerivationTree) (rest : Position)
  | failure
  | thrown (rule : RefusalRule)

/-- A nonterminal's result as the result of the expression that calls
it, `depth` deep: its tree its one child, the depth its caller's. -/
def NodeResult.lift (depth : Nat) : NodeResult → Result
  | .success tree rest => .success [tree] rest depth
  | .failure => .failure
  | .thrown rule => .thrown rule

/-- A failure, plain (`none`) or a throw, as a nonterminal's result. -/
def NodeResult.ofFailure : Option RefusalRule → NodeResult
  | none => .failure
  | some rule => .thrown rule

/-- How a result failed, if it did: `some none` a plain failure, `some
(some rule)` a throw. -/
def Result.failed : Result → Option (Option RefusalRule)
  | .success .. => none
  | .failure => some none
  | .thrown rule => some (some rule)

/-- What the interpreter's outcome says, the weight it carries dropped. -/
def Outcome.result : Outcome → Result
  | .success children rest _ depth => .success children rest depth
  | .failure => .failure
  | .thrown rule => .thrown rule

/-- What the interpreter's node outcome says, the weight dropped. -/
def NodeOutcome.result : NodeOutcome → NodeResult
  | .success tree rest _ => .success tree rest
  | .failure => .failure
  | .thrown rule => .thrown rule

/-! ## Reading a terminal -/

/-- The weight of the input at a position. -/
def weightAt (tokens : Array GrammarToken) (position : Position) : Nat :=
  inputWeight (position.input tokens)

/-- A terminal read at `position`, whole or split (`Matches`): the
terminal as read and the position after it. -/
def readAt (tokens : Array GrammarToken) (terminal : Terminal) (position : Position) :
    Option (GrammarToken × Position) :=
  match position.next tokens with
  | none => none
  | some (token, after) =>
    if terminal.accepts token then some (token, after)
    else
      match terminal.split token with
      | some (first, more) => some (first, ⟨more ++ after.pieces, after.index⟩)
      | none => none

/-- `optionalResult`: an optional part succeeds without reading where
its expression fails. -/
def optionalResult (input : Position) (depth : Nat) : Result → Result
  | .failure => .success [] input depth
  | other => other

/-- `!x`: a success becomes a failure and a failure a success that reads
nothing; a throw stays a throw. -/
def notFollowedByResult (input : Position) (depth : Nat) : Result → Result
  | .success .. => .failure
  | .failure => .success [] input depth
  | .thrown rule => .thrown rule

/-- `&x`: a success reads nothing; a failure and a throw stay. -/
def followedByResult (input : Position) (depth : Nat) : Result → Result
  | .success .. => .success [] input depth
  | .failure => .failure
  | .thrown rule => .thrown rule

/-- `x^r`: a failure becomes the throw of `r`. -/
def throwingResult (rule : RefusalRule) : Result → Result
  | .failure => .thrown rule
  | other => other

/-- A level's inside answered at one level deeper: a success leaves the
depth the level was entered at. -/
def levelResult (depth : Nat) : Result → Result
  | .success children rest _ => .success children rest depth
  | other => other

/-- `opensLevel x`: after its match, what follows stands one level
deeper, and a match that would open a 129th level throws. -/
def opensLevelResult : Result → Result
  | .success children rest depth =>
    if nestingLimit ≤ depth then .thrown .nestingLimit else .success children rest (depth + 1)
  | other => other

/-- Where every alternative of a labeled choice failed: the first label
thrown, or a plain failure where none was. -/
def labeledEnd : Option RefusalRule → Result
  | some rule => .thrown rule
  | none => .failure

/-! ## The relation -/

section Relation

variable (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)

mutual

/-- `Evaluates table tokens expression input depth result`: at `input`,
`depth` levels of nesting deep, `expression` answers `result`
(`r[syntax.peg]`). -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
inductive Evaluates : PegExpression → Position → Nat → Result → Prop where
  | terminal {terminal : Terminal} {input rest : Position} {depth : Nat} {token : GrammarToken}
      (read : readAt tokens terminal input = some (token, rest)) :
      Evaluates (.terminal terminal) input depth (.success [.leaf token] rest depth)
  | terminalFails {terminal : Terminal} {input : Position} {depth : Nat}
      (unread : readAt tokens terminal input = none) :
      Evaluates (.terminal terminal) input depth .failure
  | nonterminal {nonterminal : Nonterminal} {input : Position} {depth : Nat}
      {result : NodeResult}
      (node : EvaluatesAlternatives nonterminal (table nonterminal).alternativesOf.1
        (table nonterminal).alternativesOf.2 0 none input depth result) :
      Evaluates (.nonterminal nonterminal) input depth (result.lift depth)
  | sequence {items : List PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : EvaluatesSequence items input depth [] result) :
      Evaluates (.sequence items) input depth result
  | choice {alternatives : List PegExpression} {input : Position} {depth : Nat}
      {result : Result}
      (evaluated : EvaluatesChoice alternatives input depth result) :
      Evaluates (.choice alternatives) input depth result
  | labeledChoice {alternatives : List PegExpression} {input : Position} {depth : Nat}
      {result : Result}
      (evaluated : EvaluatesLabeled alternatives input depth none result) :
      Evaluates (.labeledChoice alternatives) input depth result
  | star {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : EvaluatesStar inner input depth [] result) :
      Evaluates (.star inner) input depth result
  | plusMore {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree} {result : Result}
      (first : Evaluates inner input depth (.success children rest newDepth))
      (consumed : weightAt tokens rest < weightAt tokens input)
      (more : EvaluatesStar inner rest newDepth children result) :
      Evaluates (.plus inner) input depth result
  | plusOnce {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children : List DerivationTree}
      (first : Evaluates inner input depth (.success children rest newDepth))
      (unconsumed : ¬ weightAt tokens rest < weightAt tokens input) :
      Evaluates (.plus inner) input depth (.success children rest newDepth)
  | plusFails {inner : PegExpression} {input : Position} {depth : Nat}
      {failed : Option RefusalRule} {result : Result}
      (first : Evaluates inner input depth result) (notRead : result.failed = some failed) :
      Evaluates (.plus inner) input depth result
  | optional {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.optional inner) input depth (optionalResult input depth result)
  | notFollowedBy {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.notFollowedBy inner) input depth (notFollowedByResult input depth result)
  | followedBy {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.followedBy inner) input depth (followedByResult input depth result)
  | throwing {inner : PegExpression} {rule : RefusalRule} {input : Position} {depth : Nat}
      {result : Result}
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.throwing inner rule) input depth (throwingResult rule result)
  | touching {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (joined : beginsTouching tokens input = true)
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.touching inner) input depth result
  | touchingFails {inner : PegExpression} {input : Position} {depth : Nat}
      (apart : beginsTouching tokens input = false) :
      Evaluates (.touching inner) input depth .failure
  | levelTooDeep {inner : PegExpression} {input : Position} {depth : Nat}
      (deep : nestingLimit ≤ depth) :
      Evaluates (.level inner) input depth (.thrown .nestingLimit)
  | level {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (within : ¬ nestingLimit ≤ depth)
      (evaluated : Evaluates inner input (depth + 1) result) :
      Evaluates (.level inner) input depth (levelResult depth result)
  | opensLevel {inner : PegExpression} {input : Position} {depth : Nat} {result : Result}
      (evaluated : Evaluates inner input depth result) :
      Evaluates (.opensLevel inner) input depth (opensLevelResult result)

/-- A sequence's items one after another, the children so far last
first. -/
inductive EvaluatesSequence :
    List PegExpression → Position → Nat → List DerivationTree → Result → Prop where
  | nil {input : Position} {depth : Nat} {accumulated : List DerivationTree} :
      EvaluatesSequence [] input depth accumulated (.success accumulated input depth)
  | cons {item : PegExpression} {later : List PegExpression} {input rest : Position}
      {depth newDepth : Nat} {children accumulated : List DerivationTree} {result : Result}
      (first : Evaluates item input depth (.success children rest newDepth))
      (more : EvaluatesSequence later rest newDepth (children ++ accumulated) result) :
      EvaluatesSequence (item :: later) input depth accumulated result
  | stops {item : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {accumulated : List DerivationTree} {result : Result}
      {failed : Option RefusalRule}
      (first : Evaluates item input depth result) (notRead : result.failed = some failed) :
      EvaluatesSequence (item :: later) input depth accumulated result

/-- An ordered choice: the first alternative that does not fail; a
throw ends it. -/
inductive EvaluatesChoice : List PegExpression → Position → Nat → Result → Prop where
  | nil {input : Position} {depth : Nat} : EvaluatesChoice [] input depth .failure
  | failed {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {result : Result}
      (first : Evaluates alternative input depth .failure)
      (more : EvaluatesChoice later input depth result) :
      EvaluatesChoice (alternative :: later) input depth result
  | decided {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {result : Result}
      (first : Evaluates alternative input depth result)
      (decides : result.failed ≠ some none) :
      EvaluatesChoice (alternative :: later) input depth result

/-- The book's labeled choice: an alternative that fails or throws hands
on to the next, holding the first label thrown, which is the refusal
where none derives. -/
inductive EvaluatesLabeled :
    List PegExpression → Position → Nat → Option RefusalRule → Result → Prop where
  | nil {input : Position} {depth : Nat} {pending : Option RefusalRule} :
      EvaluatesLabeled [] input depth pending (labeledEnd pending)
  | failed {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {pending : Option RefusalRule} {result : Result}
      (first : Evaluates alternative input depth .failure)
      (more : EvaluatesLabeled later input depth pending result) :
      EvaluatesLabeled (alternative :: later) input depth pending result
  | thrown {alternative : PegExpression} {later : List PegExpression} {input : Position}
      {depth : Nat} {pending : Option RefusalRule} {rule : RefusalRule} {result : Result}
      (first : Evaluates alternative input depth (.thrown rule))
      (more : EvaluatesLabeled later input depth (pending.or (some rule)) result) :
      EvaluatesLabeled (alternative :: later) input depth pending result
  | succeeded {alternative : PegExpression} {later : List PegExpression} {input rest : Position}
      {depth newDepth : Nat} {pending : Option RefusalRule} {children : List DerivationTree}
      (first : Evaluates alternative input depth (.success children rest newDepth)) :
      EvaluatesLabeled (alternative :: later) input depth pending
        (.success children rest newDepth)

/-- A repetition: it ends where its expression fails or succeeds without
reading. -/
inductive EvaluatesStar :
    PegExpression → Position → Nat → List DerivationTree → Result → Prop where
  | more {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children accumulated : List DerivationTree} {result : Result}
      (first : Evaluates inner input depth (.success children rest newDepth))
      (consumed : weightAt tokens rest < weightAt tokens input)
      (again : EvaluatesStar inner rest newDepth (children ++ accumulated) result) :
      EvaluatesStar inner input depth accumulated result
  | unconsumed {inner : PegExpression} {input rest : Position} {depth newDepth : Nat}
      {children accumulated : List DerivationTree}
      (first : Evaluates inner input depth (.success children rest newDepth))
      (notConsumed : ¬ weightAt tokens rest < weightAt tokens input) :
      EvaluatesStar inner input depth accumulated (.success accumulated input depth)
  | fails {inner : PegExpression} {input : Position} {depth : Nat}
      {accumulated : List DerivationTree}
      (first : Evaluates inner input depth .failure) :
      EvaluatesStar inner input depth accumulated (.success accumulated input depth)
  | throws {inner : PegExpression} {input : Position} {depth : Nat}
      {accumulated : List DerivationTree} {rule : RefusalRule}
      (first : Evaluates inner input depth (.thrown rule)) :
      EvaluatesStar inner input depth accumulated (.thrown rule)

/-- A nonterminal's production from its alternative `alternative` on:
the first alternative that derives makes the node, numbered by it; a
failed alternative hands on as the book's choice says (`afterFailure`):
to the next alternative, holding the label a labeled choice holds, or to
the level's own refusal. -/
inductive EvaluatesAlternatives :
    Nonterminal → List PegExpression → Bool → Nat → Option RefusalRule → Position → Nat → NodeResult →
      Prop where
  | outside {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
      {pending : Option RefusalRule} {input : Position} {depth : Nat}
      (past : alternatives.length ≤ alternative) :
      EvaluatesAlternatives nonterminal alternatives labeled alternative pending input depth
        .failure
  | succeeded {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
      {pending : Option RefusalRule} {input rest : Position} {depth newDepth : Nat}
      {expression : PegExpression} {children : List DerivationTree}
      (found : alternatives[alternative]? = some expression)
      (evaluated : Evaluates expression input depth (.success children rest newDepth)) :
      EvaluatesAlternatives nonterminal alternatives labeled alternative pending input depth
        (.success (.node nonterminal alternative (.ofReversed children .nil)) rest)
  | next {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
      {pending held : Option RefusalRule} {input : Position} {depth : Nat}
      {expression : PegExpression} {result : Result} {failed : Option RefusalRule}
      {node : NodeResult}
      (found : alternatives[alternative]? = some expression)
      (evaluated : Evaluates expression input depth result)
      (notRead : result.failed = some failed)
      (decided : afterFailure labeled (alternative + 1 == alternatives.length) pending failed =
        .nextAlternative held)
      (more : EvaluatesAlternatives nonterminal alternatives labeled (alternative + 1) held input
        depth node) :
      EvaluatesAlternatives nonterminal alternatives labeled alternative pending input depth node
  | fails {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
      {pending : Option RefusalRule} {input : Position} {depth : Nat}
      {expression : PegExpression} {result : Result} {failed levelResult : Option RefusalRule}
      (found : alternatives[alternative]? = some expression)
      (evaluated : Evaluates expression input depth result)
      (notRead : result.failed = some failed)
      (decided : afterFailure labeled (alternative + 1 == alternatives.length) pending failed =
        .levelFails levelResult) :
      EvaluatesAlternatives nonterminal alternatives labeled alternative pending input depth
        (.ofFailure levelResult)

end

/-- A nonterminal's result at a position: its production's alternatives
from the first. -/
def EvaluatesNode (nonterminal : Nonterminal) (input : Position) (depth : Nat)
    (result : NodeResult) : Prop :=
  EvaluatesAlternatives table tokens nonterminal (table nonterminal).alternativesOf.1
    (table nonterminal).alternativesOf.2 0 none input depth result

end Relation

/-! ## Determinism -/

section Determinism

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

theorem readAt_none_some {terminal : Terminal} {input rest : Position} {token : GrammarToken}
    (unread : readAt tokens terminal input = none)
    (read : readAt tokens terminal input = some (token, rest)) : False := by
  rw [unread] at read
  cases read

mutual

/-- The PEG's meaning is deterministic: an expression answers one result
at a position and a depth. -/
-- spec: syntax.peg
theorem Evaluates.deterministic {expression : PegExpression} {input : Position}
    {depth : Nat} {first second : Result}
    (firstDerivation : Evaluates table tokens expression input depth first)
    (secondDerivation : Evaluates table tokens expression input depth second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .terminal read, .terminal read' => by rw [read] at read'; cases read'; rfl
  | .terminal read, .terminalFails unread => (readAt_none_some unread read).elim
  | .terminalFails unread, .terminal read => (readAt_none_some unread read).elim
  | .terminalFails _, .terminalFails _ => rfl
  | .nonterminal node, .nonterminal node' => by
    rw [EvaluatesAlternatives.deterministic node node']
  | .sequence evaluated, .sequence evaluated' => EvaluatesSequence.deterministic evaluated evaluated'
  | .choice evaluated, .choice evaluated' => EvaluatesChoice.deterministic evaluated evaluated'
  | .labeledChoice evaluated, .labeledChoice evaluated' =>
    EvaluatesLabeled.deterministic evaluated evaluated'
  | .star evaluated, .star evaluated' => EvaluatesStar.deterministic evaluated evaluated'
  | .plusMore inner consumed more, .plusMore inner' _ more' => by
    cases Evaluates.deterministic inner inner'
    exact EvaluatesStar.deterministic more more'
  | .plusMore inner consumed _, .plusOnce inner' unconsumed => by
    cases Evaluates.deterministic inner inner'
    exact absurd consumed unconsumed
  | .plusMore inner _ _, .plusFails inner' notRead => by
    cases Evaluates.deterministic inner inner'
    cases notRead
  | .plusOnce inner unconsumed, .plusMore inner' consumed _ => by
    cases Evaluates.deterministic inner inner'
    exact absurd consumed unconsumed
  | .plusOnce inner _, .plusOnce inner' _ => Evaluates.deterministic inner inner'
  | .plusOnce inner _, .plusFails inner' notRead => by
    cases Evaluates.deterministic inner inner'
    cases notRead
  | .plusFails inner notRead, .plusMore inner' _ _ => by
    cases Evaluates.deterministic inner inner'
    cases notRead
  | .plusFails inner notRead, .plusOnce inner' _ => by
    cases Evaluates.deterministic inner inner'
    cases notRead
  | .plusFails inner _, .plusFails inner' _ => Evaluates.deterministic inner inner'
  | .optional inner, .optional inner' => by rw [Evaluates.deterministic inner inner']
  | .notFollowedBy inner, .notFollowedBy inner' => by rw [Evaluates.deterministic inner inner']
  | .followedBy inner, .followedBy inner' => by rw [Evaluates.deterministic inner inner']
  | .throwing inner, .throwing inner' => by rw [Evaluates.deterministic inner inner']
  | .touching _ inner, .touching _ inner' => Evaluates.deterministic inner inner'
  | .touching joined _, .touchingFails apart => by rw [joined] at apart; cases apart
  | .touchingFails apart, .touching joined _ => by rw [joined] at apart; cases apart
  | .touchingFails _, .touchingFails _ => rfl
  | .levelTooDeep _, .levelTooDeep _ => rfl
  | .levelTooDeep deep, .level within _ => absurd deep within
  | .level within _, .levelTooDeep deep => absurd deep within
  | .level _ inner, .level _ inner' => by rw [Evaluates.deterministic inner inner']
  | .opensLevel inner, .opensLevel inner' => by rw [Evaluates.deterministic inner inner']
termination_by structural firstDerivation

theorem EvaluatesSequence.deterministic {items : List PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {first second : Result}
    (firstDerivation : EvaluatesSequence table tokens items input depth accumulated first)
    (secondDerivation : EvaluatesSequence table tokens items input depth accumulated second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .nil, .nil => rfl
  | .cons item more, .cons item' more' => by
    cases Evaluates.deterministic item item'
    exact EvaluatesSequence.deterministic more more'
  | .cons item _, .stops item' notRead => by
    cases Evaluates.deterministic item item'
    cases notRead
  | .stops item notRead, .cons item' _ => by
    cases Evaluates.deterministic item item'
    cases notRead
  | .stops item _, .stops item' _ => Evaluates.deterministic item item'
termination_by structural firstDerivation

theorem EvaluatesChoice.deterministic {alternatives : List PegExpression} {input : Position}
    {depth : Nat} {first second : Result}
    (firstDerivation : EvaluatesChoice table tokens alternatives input depth first)
    (secondDerivation : EvaluatesChoice table tokens alternatives input depth second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .nil, .nil => rfl
  | .failed _ more, .failed _ more' => EvaluatesChoice.deterministic more more'
  | .failed alternative _, .decided alternative' decides => by
    cases Evaluates.deterministic alternative alternative'
    exact absurd rfl decides
  | .decided alternative decides, .failed alternative' _ => by
    cases Evaluates.deterministic alternative alternative'
    exact absurd rfl decides
  | .decided alternative _, .decided alternative' _ => Evaluates.deterministic alternative alternative'
termination_by structural firstDerivation

theorem EvaluatesLabeled.deterministic {alternatives : List PegExpression} {input : Position}
    {depth : Nat} {pending : Option RefusalRule} {first second : Result}
    (firstDerivation : EvaluatesLabeled table tokens alternatives input depth pending first)
    (secondDerivation : EvaluatesLabeled table tokens alternatives input depth pending second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .nil, .nil => rfl
  | .failed _ more, .failed _ more' => EvaluatesLabeled.deterministic more more'
  | .failed alternative _, .thrown alternative' _ => by
    cases Evaluates.deterministic alternative alternative'
  | .failed alternative _, .succeeded alternative' => by
    cases Evaluates.deterministic alternative alternative'
  | .thrown alternative _, .failed alternative' _ => by
    cases Evaluates.deterministic alternative alternative'
  | .thrown alternative more, .thrown alternative' more' => by
    cases Evaluates.deterministic alternative alternative'
    exact EvaluatesLabeled.deterministic more more'
  | .thrown alternative _, .succeeded alternative' => by
    cases Evaluates.deterministic alternative alternative'
  | .succeeded alternative, .failed alternative' _ => by
    cases Evaluates.deterministic alternative alternative'
  | .succeeded alternative, .thrown alternative' _ => by
    cases Evaluates.deterministic alternative alternative'
  | .succeeded alternative, .succeeded alternative' =>
    Evaluates.deterministic alternative alternative'
termination_by structural firstDerivation

theorem EvaluatesStar.deterministic {inner : PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {first second : Result}
    (firstDerivation : EvaluatesStar table tokens inner input depth accumulated first)
    (secondDerivation : EvaluatesStar table tokens inner input depth accumulated second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .more inner _ again, .more inner' _ again' => by
    cases Evaluates.deterministic inner inner'
    exact EvaluatesStar.deterministic again again'
  | .more inner consumed _, .unconsumed inner' notConsumed => by
    cases Evaluates.deterministic inner inner'
    exact absurd consumed notConsumed
  | .more inner _ _, .fails inner' => by cases Evaluates.deterministic inner inner'
  | .more inner _ _, .throws inner' => by cases Evaluates.deterministic inner inner'
  | .unconsumed inner notConsumed, .more inner' consumed _ => by
    cases Evaluates.deterministic inner inner'
    exact absurd consumed notConsumed
  | .unconsumed _ _, .unconsumed _ _ => rfl
  | .unconsumed inner _, .fails inner' => by cases Evaluates.deterministic inner inner'
  | .unconsumed inner _, .throws inner' => by cases Evaluates.deterministic inner inner'
  | .fails inner, .more inner' _ _ => by cases Evaluates.deterministic inner inner'
  | .fails inner, .unconsumed inner' _ => by cases Evaluates.deterministic inner inner'
  | .fails _, .fails _ => rfl
  | .fails inner, .throws inner' => by cases Evaluates.deterministic inner inner'
  | .throws inner, .more inner' _ _ => by cases Evaluates.deterministic inner inner'
  | .throws inner, .unconsumed inner' _ => by cases Evaluates.deterministic inner inner'
  | .throws inner, .fails inner' => by cases Evaluates.deterministic inner inner'
  | .throws inner, .throws inner' => by cases Evaluates.deterministic inner inner'; rfl
termination_by structural firstDerivation

theorem EvaluatesAlternatives.deterministic {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
    {pending : Option RefusalRule} {input : Position} {depth : Nat} {first second : NodeResult}
    (firstDerivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative pending input
        depth first)
    (secondDerivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative pending
        input depth second) :
    first = second :=
  match firstDerivation, secondDerivation with
  | .outside _, .outside _ => rfl
  | .outside past, .succeeded found _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .outside past, .next found _ _ _ _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .outside past, .fails found _ _ _ => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .succeeded found _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .succeeded found evaluated, .succeeded found' evaluated' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    rfl
  | .succeeded found evaluated, .next found' evaluated' notRead _ _ => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    cases notRead
  | .succeeded found evaluated, .fails found' evaluated' notRead _ => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    cases notRead
  | .next found _ _ _ _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .next found evaluated notRead _ _, .succeeded found' evaluated' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    cases notRead
  | .next found evaluated notRead decided more, .next found' evaluated' notRead' decided' more' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    rw [notRead] at notRead'
    cases notRead'
    rw [decided] at decided'
    cases decided'
    exact EvaluatesAlternatives.deterministic more more'
  | .next found evaluated notRead decided _, .fails found' evaluated' notRead' decided' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    rw [notRead] at notRead'
    cases notRead'
    rw [decided] at decided'
    cases decided'
  | .fails found _ _ _, .outside past => by
    rw [List.getElem?_eq_none past] at found; cases found
  | .fails found evaluated notRead _, .succeeded found' evaluated' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    cases notRead
  | .fails found evaluated notRead decided, .next found' evaluated' notRead' decided' _ => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    rw [notRead] at notRead'
    cases notRead'
    rw [decided] at decided'
    cases decided'
  | .fails found evaluated notRead decided, .fails found' evaluated' notRead' decided' => by
    rw [found] at found'
    cases found'
    cases Evaluates.deterministic evaluated evaluated'
    rw [notRead] at notRead'
    cases notRead'
    rw [decided] at decided'
    cases decided'
    rfl
termination_by structural firstDerivation

end

end Determinism

/-! ## What a result leaves -/

section Facts

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- A success leaves no heavier an input than it found at `input`. -/
def Result.LighterThan (tokens : Array GrammarToken) (input : Position) : Result → Prop
  | .success _ rest _ => weightAt tokens rest ≤ weightAt tokens input
  | _ => True

/-- A node's success leaves no heavier an input than it found. -/
def NodeResult.LighterThan (tokens : Array GrammarToken) (input : Position) : NodeResult → Prop
  | .success _ rest => weightAt tokens rest ≤ weightAt tokens input
  | _ => True

/-- A success that read nothing: it leaves an input as heavy as it
found. -/
def Result.Unread (tokens : Array GrammarToken) (input : Position) : Result → Prop
  | .success _ rest _ => weightAt tokens rest = weightAt tokens input
  | _ => False

/-- A node's success that read nothing. -/
def NodeResult.Unread (tokens : Array GrammarToken) (input : Position) : NodeResult → Prop
  | .success _ rest => weightAt tokens rest = weightAt tokens input
  | _ => False

theorem Result.LighterThan.trans {middle input : Position} {result : Result}
    (lighter : weightAt tokens middle ≤ weightAt tokens input)
    (after : result.LighterThan tokens middle) : result.LighterThan tokens input := by
  cases result <;> simp only [Result.LighterThan] at after ⊢ <;> omega

/-- A terminal read lowers the weight. -/
theorem readAt_lighter {terminal : Terminal} {input rest : Position} {token : GrammarToken}
    (read : readAt tokens terminal input = some (token, rest)) :
    weightAt tokens rest < weightAt tokens input := by
  unfold readAt at read
  split at read
  · cases read
  · rename_i next after found
    have before := Position.next_input found
    unfold weightAt
    rw [before]
    split at read
    · simp only [Option.some.injEq, Prod.mk.injEq] at read
      obtain ⟨rfl, rfl⟩ := read
      simp only [inputWeight, tokenWeight]
      omega
    · split at read
      · rename_i first more splitAt
        simp only [Option.some.injEq, Prod.mk.injEq] at read
        obtain ⟨rfl, rfl⟩ := read
        have lighter := Terminal.split_lighter splitAt
        simp only [Position.input, List.append_assoc, inputWeight_append, inputWeight]
        omega
      · cases read


theorem optionalResult_lighter {input : Position} {depth : Nat} {result : Result}
    (inner : result.LighterThan tokens input) :
    (optionalResult input depth result).LighterThan tokens input := by
  cases result <;> simp_all [optionalResult, Result.LighterThan]

theorem notFollowedByResult_lighter {input : Position} {depth : Nat} {result : Result} :
    (notFollowedByResult input depth result).LighterThan tokens input := by
  cases result <;> simp [notFollowedByResult, Result.LighterThan]

theorem followedByResult_lighter {input : Position} {depth : Nat} {result : Result} :
    (followedByResult input depth result).LighterThan tokens input := by
  cases result <;> simp [followedByResult, Result.LighterThan]

theorem throwingResult_lighter {input : Position} {rule : RefusalRule} {result : Result}
    (inner : result.LighterThan tokens input) :
    (throwingResult rule result).LighterThan tokens input := by
  cases result <;> simp_all [throwingResult, Result.LighterThan]

theorem levelResult_lighter {input : Position} {depth : Nat} {result : Result}
    (inner : result.LighterThan tokens input) :
    (levelResult depth result).LighterThan tokens input := by
  cases result <;> simp_all [levelResult, Result.LighterThan]

theorem opensLevelResult_lighter {input : Position} {result : Result}
    (inner : result.LighterThan tokens input) :
    (opensLevelResult result).LighterThan tokens input := by
  cases result with
  | success children rest depth =>
    simp only [opensLevelResult]
    split <;> simp_all [Result.LighterThan]
  | _ => simp_all [opensLevelResult, Result.LighterThan]

theorem NodeResult.lift_lighter {input : Position} {depth : Nat} {result : NodeResult}
    (inner : result.LighterThan tokens input) :
    (result.lift depth).LighterThan tokens input := by
  cases result <;> simp_all [NodeResult.lift, NodeResult.LighterThan, Result.LighterThan]

theorem NodeResult.ofFailure_lighter {input : Position} {failed : Option RefusalRule} :
    (NodeResult.ofFailure failed).LighterThan tokens input := by
  cases failed <;> simp [NodeResult.ofFailure, NodeResult.LighterThan]

theorem labeledEnd_lighter {input : Position} {pending : Option RefusalRule} :
    (labeledEnd pending).LighterThan tokens input := by
  cases pending <;> simp [labeledEnd, Result.LighterThan]

mutual

/-- A success leaves no heavier an input than it found. -/
theorem Evaluates.lighter {expression : PegExpression} {input : Position} {depth : Nat}
    {result : Result} (derivation : Evaluates table tokens expression input depth result) :
    result.LighterThan tokens input :=
  match derivation with
  | .terminal read => Nat.le_of_lt (readAt_lighter read)
  | .terminalFails _ => trivial
  | .nonterminal node => NodeResult.lift_lighter (EvaluatesAlternatives.lighter node)
  | .sequence evaluated => EvaluatesSequence.lighter evaluated
  | .choice evaluated => EvaluatesChoice.lighter evaluated
  | .labeledChoice evaluated => EvaluatesLabeled.lighter evaluated
  | .star evaluated => EvaluatesStar.lighter evaluated
  | .plusMore _ consumed more => Result.LighterThan.trans (Nat.le_of_lt consumed)
      (EvaluatesStar.lighter more)
  | .plusOnce first _ => Evaluates.lighter first
  | .plusFails first _ => Evaluates.lighter first
  | .optional inner => optionalResult_lighter (Evaluates.lighter inner)
  | .notFollowedBy _ => notFollowedByResult_lighter
  | .followedBy _ => followedByResult_lighter
  | .throwing inner => throwingResult_lighter (Evaluates.lighter inner)
  | .touching _ inner => Evaluates.lighter inner
  | .touchingFails _ => trivial
  | .levelTooDeep _ => trivial
  | .level _ inner => levelResult_lighter (Evaluates.lighter inner)
  | .opensLevel inner => opensLevelResult_lighter (Evaluates.lighter inner)
termination_by structural derivation

theorem EvaluatesSequence.lighter {items : List PegExpression} {input : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (derivation : EvaluatesSequence table tokens items input depth accumulated result) :
    result.LighterThan tokens input :=
  match derivation with
  | .nil => Nat.le_refl _
  | .cons first more => Result.LighterThan.trans (Evaluates.lighter first)
      (EvaluatesSequence.lighter more)
  | .stops first _ => Evaluates.lighter first
termination_by structural derivation

theorem EvaluatesChoice.lighter {alternatives : List PegExpression} {input : Position}
    {depth : Nat} {result : Result}
    (derivation : EvaluatesChoice table tokens alternatives input depth result) :
    result.LighterThan tokens input :=
  match derivation with
  | .nil => trivial
  | .failed _ more => EvaluatesChoice.lighter more
  | .decided first _ => Evaluates.lighter first
termination_by structural derivation

theorem EvaluatesLabeled.lighter {alternatives : List PegExpression} {input : Position}
    {depth : Nat} {pending : Option RefusalRule} {result : Result}
    (derivation : EvaluatesLabeled table tokens alternatives input depth pending result) :
    result.LighterThan tokens input :=
  match derivation with
  | .nil => labeledEnd_lighter
  | .failed _ more => EvaluatesLabeled.lighter more
  | .thrown _ more => EvaluatesLabeled.lighter more
  | .succeeded first => Evaluates.lighter first
termination_by structural derivation

theorem EvaluatesStar.lighter {inner : PegExpression} {input : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (derivation : EvaluatesStar table tokens inner input depth accumulated result) :
    result.LighterThan tokens input :=
  match derivation with
  | .more first _ again => Result.LighterThan.trans (Evaluates.lighter first)
      (EvaluatesStar.lighter again)
  | .unconsumed _ _ => Nat.le_refl _
  | .fails _ => Nat.le_refl _
  | .throws _ => trivial
termination_by structural derivation

theorem EvaluatesAlternatives.lighter {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
    {pending : Option RefusalRule} {input : Position} {depth : Nat} {result : NodeResult}
    (derivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative
      pending input depth result) :
    result.LighterThan tokens input :=
  match derivation with
  | .outside _ => trivial
  | .succeeded _ evaluated => Evaluates.lighter evaluated
  | .next _ _ _ _ more => EvaluatesAlternatives.lighter more
  | .fails _ _ _ _ => NodeResult.ofFailure_lighter
termination_by structural derivation

end

/-! ## A success that reads nothing is nullable -/

theorem Result.Unread.failed {input : Position} {result : Result} {failed : Option RefusalRule}
    (unread : result.Unread tokens input) (notRead : result.failed = some failed) : False := by
  cases result <;> simp_all [Result.Unread, Result.failed]

theorem Result.Unread.of_lighter {middle input : Position} {result : Result}
    (unread : result.Unread tokens input) (lighter : result.LighterThan tokens middle)
    (between : weightAt tokens middle ≤ weightAt tokens input) :
    weightAt tokens middle = weightAt tokens input ∧ result.Unread tokens middle := by
  cases result <;> simp only [Result.Unread, Result.LighterThan] at unread lighter ⊢ <;> omega

theorem anyNullableWith_of_mem {nullable : List Nonterminal} {expression : PegExpression} :
    ∀ {expressions : List PegExpression}, expression ∈ expressions →
      expression.nullableWith nullable = true →
        PegExpression.anyNullableWith nullable expressions = true
  | _ :: _, .head _, holds => by simp [PegExpression.anyNullableWith, holds]
  | _ :: _, .tail _ later, holds => by
    simp [PegExpression.anyNullableWith, anyNullableWith_of_mem later holds]

theorem alternativesOf_nullable {nullable : List Nonterminal} {expression : PegExpression}
    (some : PegExpression.anyNullableWith nullable expression.alternativesOf.1 = true) :
    expression.nullableWith nullable = true := by
  cases expression <;>
    simp_all [PegExpression.alternativesOf, PegExpression.anyNullableWith,
      PegExpression.nullableWith]

/-- Where every nonterminal whose production can succeed without reading
is listed, the list is closed: Ford's fixpoint (`nullableNonterminals`). -/
def NullableClosed (table : Nonterminal → PegExpression) (nullable : List Nonterminal) : Prop :=
  ∀ nonterminal, (table nonterminal).nullableWith nullable = true →
    nullable.contains nonterminal = true

mutual

/-- A success that reads nothing comes from an expression the nullable
analysis calls nullable (Ford 2004, §3.6), the list being closed. -/
theorem Evaluates.nullable {nullable : List Nonterminal} (closed : NullableClosed table nullable)
    {expression : PegExpression} {input : Position} {depth : Nat} {result : Result}
    (derivation : Evaluates table tokens expression input depth result)
    (unread : result.Unread tokens input) : expression.nullableWith nullable = true :=
  match derivation, unread with
  | .terminal read, unread => by
    have lighter := readAt_lighter read
    simp only [Result.Unread] at unread
    omega
  | .terminalFails _, unread => unread.elim
  | .nonterminal (nonterminal := nonterminal) (result := node) evaluated, unread => by
    have nodeUnread : node.Unread tokens input := by
      cases node <;> simp_all [NodeResult.lift, NodeResult.Unread, Result.Unread]
    simp only [PegExpression.nullableWith]
    exact closed nonterminal
      (alternativesOf_nullable (EvaluatesAlternatives.nullable closed evaluated nodeUnread))
  | .sequence evaluated, unread => by
    simp only [PegExpression.nullableWith]
    exact EvaluatesSequence.nullable closed evaluated unread
  | .choice evaluated, unread => by
    simp only [PegExpression.nullableWith]
    exact EvaluatesChoice.nullable closed evaluated unread
  | .labeledChoice evaluated, unread => by
    simp only [PegExpression.nullableWith]
    exact EvaluatesLabeled.nullable closed evaluated unread
  | .star _, _ => rfl
  | .plusMore _ consumed more, unread => by
    have lighter := EvaluatesStar.lighter more
    exact (absurd (Result.Unread.of_lighter unread lighter (Nat.le_of_lt consumed)).1
      (Nat.ne_of_lt consumed))
  | .plusOnce first _, unread => by
    simp only [PegExpression.nullableWith]
    exact Evaluates.nullable closed first unread
  | .plusFails _ notRead, unread => (unread.failed notRead).elim
  | .optional _, _ => rfl
  | .notFollowedBy _, _ => rfl
  | .followedBy _, _ => rfl
  | .throwing (result := inner) evaluated, unread => by
    simp only [PegExpression.nullableWith]
    refine Evaluates.nullable closed evaluated ?_
    cases inner <;> simp_all [throwingResult, Result.Unread]
  | .touching _ evaluated, unread => by
    simp only [PegExpression.nullableWith]
    exact Evaluates.nullable closed evaluated unread
  | .touchingFails _, unread => unread.elim
  | .levelTooDeep _, unread => unread.elim
  | .level (result := inner) _ evaluated, unread => by
    simp only [PegExpression.nullableWith]
    refine Evaluates.nullable closed evaluated ?_
    cases inner <;> simp_all [levelResult, Result.Unread]
  | .opensLevel (result := inner) evaluated, unread => by
    simp only [PegExpression.nullableWith]
    refine Evaluates.nullable closed evaluated ?_
    cases inner with
    | success children rest newDepth =>
      simp only [opensLevelResult] at unread
      split at unread <;> simp_all [Result.Unread]
    | _ => simp_all [opensLevelResult, Result.Unread]
termination_by structural derivation

theorem EvaluatesSequence.nullable {nullable : List Nonterminal}
    (closed : NullableClosed table nullable) {items : List PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (derivation : EvaluatesSequence table tokens items input depth accumulated result)
    (unread : result.Unread tokens input) :
    PegExpression.allNullableWith nullable items = true :=
  match derivation, unread with
  | .nil, _ => rfl
  | .cons first more, unread => by
    have between := Evaluates.lighter first
    have after := EvaluatesSequence.lighter more
    obtain ⟨same, laterUnread⟩ := Result.Unread.of_lighter unread after between
    simp only [PegExpression.allNullableWith, Bool.and_eq_true]
    exact ⟨Evaluates.nullable closed first same,
      EvaluatesSequence.nullable closed more laterUnread⟩
  | .stops _ notRead, unread => (unread.failed notRead).elim
termination_by structural derivation

theorem EvaluatesChoice.nullable {nullable : List Nonterminal}
    (closed : NullableClosed table nullable) {alternatives : List PegExpression}
    {input : Position} {depth : Nat} {result : Result}
    (derivation : EvaluatesChoice table tokens alternatives input depth result)
    (unread : result.Unread tokens input) :
    PegExpression.anyNullableWith nullable alternatives = true :=
  match derivation, unread with
  | .nil, unread => unread.elim
  | .failed _ more, unread => by
    simp only [PegExpression.anyNullableWith, Bool.or_eq_true]
    exact .inr (EvaluatesChoice.nullable closed more unread)
  | .decided first _, unread => by
    simp only [PegExpression.anyNullableWith, Bool.or_eq_true]
    exact .inl (Evaluates.nullable closed first unread)
termination_by structural derivation

theorem EvaluatesLabeled.nullable {nullable : List Nonterminal}
    (closed : NullableClosed table nullable) {alternatives : List PegExpression}
    {input : Position} {depth : Nat} {pending : Option RefusalRule} {result : Result}
    (derivation : EvaluatesLabeled table tokens alternatives input depth pending result)
    (unread : result.Unread tokens input) :
    PegExpression.anyNullableWith nullable alternatives = true :=
  match derivation, unread with
  | .nil (pending := pending), unread => by
    cases pending <;> simp_all [labeledEnd, Result.Unread]
  | .failed _ more, unread => by
    simp only [PegExpression.anyNullableWith, Bool.or_eq_true]
    exact .inr (EvaluatesLabeled.nullable closed more unread)
  | .thrown _ more, unread => by
    simp only [PegExpression.anyNullableWith, Bool.or_eq_true]
    exact .inr (EvaluatesLabeled.nullable closed more unread)
  | .succeeded first, unread => by
    simp only [PegExpression.anyNullableWith, Bool.or_eq_true]
    exact .inl (Evaluates.nullable closed first unread)
termination_by structural derivation

theorem EvaluatesAlternatives.nullable {nullable : List Nonterminal}
    (closed : NullableClosed table nullable) {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} {alternative : Nat}
    {pending : Option RefusalRule} {input : Position} {depth : Nat} {result : NodeResult}
    (derivation : EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative
      pending input depth result)
    (unread : result.Unread tokens input) :
    PegExpression.anyNullableWith nullable alternatives = true :=
  match derivation, unread with
  | .outside _, unread => unread.elim
  | .succeeded found evaluated, unread =>
    anyNullableWith_of_mem (List.mem_of_getElem? found) (Evaluates.nullable closed evaluated unread)
  | .next _ _ _ _ more, unread => EvaluatesAlternatives.nullable closed more unread
  | .fails (levelResult := levelResult) _ _ _ _, unread => by
    cases levelResult <;> simp_all [NodeResult.ofFailure, NodeResult.Unread]
termination_by structural derivation

end

end Facts

end FormalModel.Grammar
