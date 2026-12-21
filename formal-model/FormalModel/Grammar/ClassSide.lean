import FormalModel.Grammar.Points
import FormalModel.Grammar.Brackets
import FormalModel.Grammar.Deeper

/-!
# The class-side lemma

`docs/design/formal-model.md`, "The class-side lemma": where the PEG
took a class declaration's second alternative, no reading through the
first is followed by `:` (`classSide_excluded`).

The proof compares three runs over one input: the reading through the
first alternative, the second alternative's success, and the first
alternative's run, which did not succeed. The reading's prefix agrees
with the second alternative's (`prefix_agree`), its factory pattern is
`=` and a parameter (`factoryAndBody_at_equals`), and its body an `=`
and an inheritance clause (`secondBody_against_factoryTail`); from the
second alternative's pieces the first alternative's success is built
(`inheritanceClause_built`), which the PEG's determinism refuses. Every
comparison rests on facts the kernel computes over the tables, so that
no case is argued token by token: two readings, or a reading and a run,
from one input begin with a shape both their first shapes allow
(`DerivesItems.head_has`, `Evaluates.success_has`, `heads_disjoint`);
two balanced readings from one input, each followed by a closing
bracket, end at the same bracket (`DerivesItems.rests_agree`); and type
arguments read one level deeper read what they read at their depth
(`optionalTypeArguments_shallower`, `Deeper.lean`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Heads -/

section Heads

variable {dialect : Dialect}

/-- Two first-shape sets that share no shape cannot both hold of one
input's head. -/
theorem heads_disjoint {first second : ShapeSet} {shape : Nat}
    (inFirst : first.has shape = true) (inSecond : second.has shape = true)
    (apart : first &&& second = 0) : False := by
  have both := ShapeSet.has_and first second shape
  rw [apart, ShapeSet.has_zero, inFirst, inSecond] at both
  cases both

/-- A derivation of items that cannot derive nothing begins with one of
their first shapes. -/
theorem DerivesItems.head_has {items : List Item} {input rest : List GrammarToken}
    {children : DerivationForest} (derived : DerivesItems dialect items input rest children)
    (solid : (itemsLookahead relationLookahead items).nullable = false) :
    (itemsLookahead relationLookahead items).first.has (headShape input) = true := by
  rcases derived.lookahead with member | ⟨nullable, -⟩
  · exact member
  · rw [solid] at nullable
    cases nullable

/-- A derivation of a nonterminal that cannot derive nothing begins with
one of its first shapes. -/
theorem Derives.head_has {nonterminal : Nonterminal} {input rest : List GrammarToken}
    {tree : DerivationTree} (derived : Derives dialect nonterminal input rest tree)
    (solid : (relationLookahead nonterminal).nullable = false) :
    (relationLookahead nonterminal).first.has (headShape input) = true := by
  have items : DerivesItems dialect [.symbol nonterminal] input rest (.cons tree .nil) :=
    .symbol derived .done
  have member := items.head_has (by simp [itemsLookahead, Item.lookahead, Lookahead.andThen, solid])
  simpa [itemsLookahead, Item.lookahead, Lookahead.andThen, solid] using member

/-- Two derivations from one input whose items share no first shape and
cannot derive nothing do not both hold. -/
theorem DerivesItems.clash {firstItems secondItems : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect firstItems input firstRest firstChildren)
    (second : DerivesItems dialect secondItems input secondRest secondChildren)
    (firstSolid : (itemsLookahead relationLookahead firstItems).nullable = false)
    (secondSolid : (itemsLookahead relationLookahead secondItems).nullable = false)
    (apart : (itemsLookahead relationLookahead firstItems).first &&&
      (itemsLookahead relationLookahead secondItems).first = 0) : False :=
  heads_disjoint (first.head_has firstSolid) (second.head_has secondSolid) apart

/-- `DerivesItems.clash` over a dialect's own first shapes, where a
shape of the other dialect's would meet the first's: a Newspeak3 class
header's factory tail, which NewspeakNext's `->` cannot begin. -/
theorem DerivesItems.clashIn {firstItems secondItems : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect firstItems input firstRest firstChildren)
    (second : DerivesItems dialect secondItems input secondRest secondChildren)
    (firstSolid : (itemsLookahead (dialectLookahead dialect) firstItems).nullable = false)
    (secondSolid : (itemsLookahead (dialectLookahead dialect) secondItems).nullable = false)
    (apart : (itemsLookahead (dialectLookahead dialect) firstItems).first &&&
      (itemsLookahead (dialectLookahead dialect) secondItems).first = 0) : False := by
  have firstHas : (itemsLookahead (dialectLookahead dialect) firstItems).first.has
      (headShape input) = true := by
    rcases first.dialectAccounted with member | ⟨nullable, -⟩
    · exact member
    · rw [firstSolid] at nullable
      cases nullable
  have secondHas : (itemsLookahead (dialectLookahead dialect) secondItems).first.has
      (headShape input) = true := by
    rcases second.dialectAccounted with member | ⟨nullable, -⟩
    · exact member
    · rw [secondSolid] at nullable
      cases nullable
  exact heads_disjoint firstHas secondHas apart

variable {tokens : Array GrammarToken}

/-- A success of the PEG begins with a shape its analysis lets it not
fail at. -/
theorem Evaluates.success_has {expression : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth)) :
    (startsOf grammarStarts (nullableNonterminals (grammarTable dialect)) expression).mayNotFail.has
      (headShape (input.input tokens)) = true := by
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases member : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      expression).mayNotFail.has (headShape (input.input tokens))
  · cases obeys.mayNotFail member
  · rfl

/-- Where its analysis says an expression fails at the input's head, it
fails. -/
theorem Evaluates.failure_of_head {expression : PegExpression} {input : Position}
    {depth : Nat} {result : Result}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth result)
    (outside : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      expression).mayNotFail.has (headShape (input.input tokens)) = false) :
    result = .failure :=
  (Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated).mayNotFail outside

/-- An expression fails where its analysis says so. -/
theorem Evaluates.fails_at_head (dialect : Dialect) (expression : PegExpression)
    (input : Position) (depth : Nat)
    (outside : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      expression).mayNotFail.has (headShape (input.input tokens)) = false) :
    Evaluates (grammarTable dialect) tokens dialect expression input depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression input depth
  rw [← evaluated.failure_of_head outside]
  exact evaluated

end Heads

/-! ## Balanced readings -/

section Balanced

variable {dialect : Dialect}

/-- Two balanced item lists derived from one input, each followed by a
closing bracket of the pair, leave the same input. -/
theorem DerivesItems.rests_agree {pair : BracketPair} {first second : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (firstDerived : DerivesItems dialect first input firstRest firstChildren)
    (secondDerived : DerivesItems dialect second input secondRest secondChildren)
    (firstBalanced : itemsProfile pair first = some (0, 0))
    (secondBalanced : itemsProfile pair second = some (0, 0))
    (firstCloses : ∃ token later, firstRest = token :: later ∧ pair.step token.kind = -1)
    (secondCloses : ∃ token later, secondRest = token :: later ∧ pair.step token.kind = -1) :
    firstRest = secondRest :=
  balanced_rests_agree firstDerived.consumes secondDerived.consumes
    (firstDerived.profile firstBalanced) (secondDerived.profile secondBalanced) firstCloses
    secondCloses

/-- A closing bracket's terminal derived at an input is the input's head. -/
theorem closes_of_terminal {pair : BracketPair} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect (.token pair.closing :: items) input rest children) :
    ∃ token later, input = token :: later ∧ pair.step token.kind = -1 := by
  cases derived with
  | terminal matched _ =>
    cases matched with
    | whole accepted =>
      simp only [Terminal.accepts, beq_iff_eq] at accepted
      refine ⟨_, _, rfl, ?_⟩
      cases pair <;> simp_all [BracketPair.step, BracketPair.opening, BracketPair.closing]

/-- A terminal read only whole reads the input's head. -/
theorem DerivesItems.after_whole {terminal : Terminal} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (whole : terminal.readsWhole = true)
    (derived : DerivesItems dialect (.terminal terminal :: items) input rest children) :
    ∃ token later laterChildren, input = token :: later ∧ terminal.accepts token = true ∧
      DerivesItems dialect items later rest laterChildren := by
  cases derived with
  | terminal matched later =>
    cases matched with
    | whole accepted => exact ⟨_, _, _, rfl, accepted, later⟩
    | closingAngleSplit => simp [Terminal.readsWhole] at whole
    | expectedBarSplit => simp [Terminal.readsWhole] at whole

/-- Two derivations of type arguments from one input leave the same
input: their inside is balanced and followed by `]`. -/
theorem Derives.typeArguments_rest {input firstRest secondRest : List GrammarToken}
    {firstTree secondTree : DerivationTree}
    (first : Derives dialect .typeArguments input firstRest firstTree)
    (second : Derives dialect .typeArguments input secondRest secondTree) :
    firstRest = secondRest := by
  cases first with
  | typeArguments firstItems =>
  cases second with
  | typeArguments secondItems =>
  obtain ⟨_, firstAfter, _, rfl, _, firstLater⟩ := firstItems.after_whole rfl
  obtain ⟨_, secondAfter, _, secondIs, _, secondLater⟩ := secondItems.after_whole rfl
  cases secondIs
  obtain ⟨firstMiddle, _, _, firstInner, firstClose, -⟩ :=
    firstLater.split [.rule .typeExpr, .many [.comma, .rule .typeExpr]] [.token .rightBracket] rfl
  obtain ⟨secondMiddle, _, _, secondInner, secondClose, -⟩ :=
    secondLater.split [.rule .typeExpr, .many [.comma, .rule .typeExpr]] [.token .rightBracket] rfl
  have same := DerivesItems.rests_agree (pair := .squareBrackets) firstInner secondInner
    (by decide) (by decide) (closes_of_terminal firstClose) (closes_of_terminal secondClose)
  subst same
  obtain ⟨_, _, _, firstAt, _, firstDone⟩ := firstClose.after_whole rfl
  obtain ⟨_, _, _, secondAt, _, secondDone⟩ := secondClose.after_whole rfl
  rw [firstAt] at secondAt
  cases secondAt
  cases firstDone
  cases secondDone
  rfl

/-- Two groups read from one input, each a balanced inside followed by
the closing bracket of the pair: what follows each is derived from one
input. -/
theorem DerivesItems.groups_agree {pair : BracketPair}
    {firstInside secondInside firstLater secondLater : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect (firstInside ++ .token pair.closing :: firstLater) input firstRest
      firstChildren)
    (second : DerivesItems dialect (secondInside ++ .token pair.closing :: secondLater) input
      secondRest secondChildren)
    (firstBalanced : itemsProfile pair firstInside = some (0, 0))
    (secondBalanced : itemsProfile pair secondInside = some (0, 0)) :
    ∃ after firstTail secondTail, DerivesItems dialect firstLater after firstRest firstTail ∧
      DerivesItems dialect secondLater after secondRest secondTail := by
  obtain ⟨firstMiddle, _, _, firstInner, firstClose, -⟩ := first.split _ _ rfl
  obtain ⟨secondMiddle, _, _, secondInner, secondClose, -⟩ := second.split _ _ rfl
  have same := DerivesItems.rests_agree firstInner secondInner firstBalanced secondBalanced
    (closes_of_terminal firstClose) (closes_of_terminal secondClose)
  subst same
  obtain ⟨_, _, _, firstAt, _, firstDone⟩ := firstClose.after_whole rfl
  obtain ⟨_, _, _, secondAt, _, secondDone⟩ := secondClose.after_whole rfl
  rw [firstAt] at secondAt
  cases secondAt
  exact ⟨_, _, _, firstDone, secondDone⟩

end Balanced

/-! ## A type term against a primary's unary messages -/

section TypeTerm

variable {dialect : Dialect}

/-- What may follow a superclass clause's message: a class body or mixin
applications. -/
@[reducible] def Item.bodyOrMixins : Item :=
  .choice [[.rule .classBody], [.rule .mixinApplications]]

/-- What follows a primary's unary messages in the second alternative:
more of them, then a class body or mixin applications. -/
@[reducible] def unariesThenBody : List Item := [.many [.rule .unaryMessage], .bodyOrMixins]

/-- What follows a type factor's type primaries inside a type: more of
them, the operator and the rest of the type expression, the closing
angle. -/
@[reducible] def primariesThenClose : List Item :=
  [.many [.rule .typePrimary], .optional [.typeOperator, .rule .typeExpr],
    .terminal .closingAngle]

/-- Optional type arguments read from one input, each followed by what
begins with no `[`, end at one place. -/
theorem optionalTypeArguments_agree {firstLater secondLater : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect (.optional [.rule .typeArguments] :: firstLater) input firstRest
      firstChildren)
    (second : DerivesItems dialect (.optional [.rule .typeArguments] :: secondLater) input
      secondRest secondChildren)
    (firstSolid : (itemsLookahead relationLookahead firstLater).nullable = false)
    (secondSolid : (itemsLookahead relationLookahead secondLater).nullable = false)
    (firstApart : (itemsLookahead relationLookahead firstLater).first &&&
      (relationLookahead .typeArguments).first = 0)
    (secondApart : (itemsLookahead relationLookahead secondLater).first &&&
      (relationLookahead .typeArguments).first = 0) :
    ∃ after firstTail secondTail, inputWeight after ≤ inputWeight input ∧
      DerivesItems dialect firstLater after firstRest firstTail ∧
      DerivesItems dialect secondLater after secondRest secondTail := by
  cases first with
  | optionalPresent firstPresent firstAfter =>
    cases firstPresent with
    | symbol firstArguments firstDone =>
    cases firstDone
    cases second with
    | optionalPresent secondPresent secondAfter =>
      cases secondPresent with
      | symbol secondArguments secondDone =>
      cases secondDone
      have same := firstArguments.typeArguments_rest secondArguments
      subst same
      exact ⟨_, _, _, firstArguments.lighter, firstAfter, secondAfter⟩
    | optionalAbsent secondAfter =>
      exact (heads_disjoint (secondAfter.head_has secondSolid)
        (firstArguments.head_has (by decide)) secondApart).elim
  | optionalAbsent firstAfter =>
    cases second with
    | optionalPresent secondPresent _ =>
      cases secondPresent with
      | symbol secondArguments _ =>
      exact (heads_disjoint (firstAfter.head_has firstSolid)
        (secondArguments.head_has (by decide)) firstApart).elim
    | optionalAbsent secondAfter => exact ⟨_, _, _, Nat.le_refl _, firstAfter, secondAfter⟩

/-- A unary message and a type primary read from one input end at one
place, past the input's head. -/
theorem unary_typePrimary_agree {input firstRest secondRest : List GrammarToken}
    {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect (.rule .unaryMessage :: unariesThenBody) input firstRest
      firstChildren)
    (second : DerivesItems dialect (.rule .typePrimary :: primariesThenClose) input secondRest
      secondChildren) :
    ∃ after firstTail secondTail, inputWeight after < inputWeight input ∧
      DerivesItems dialect unariesThenBody after firstRest firstTail ∧
      DerivesItems dialect primariesThenClose after secondRest secondTail := by
  cases first with
  | symbol unary firstLater =>
  cases second with
  | symbol primary secondLater =>
  cases unary with
  | unaryMessage unaryItems =>
  cases primary with
  | typePrimary primaryItems =>
  cases unaryItems with
  | optionalPresent eventual _ =>
    exact (heads_disjoint (eventual.head_has (by decide)) (primaryItems.head_has (by decide))
      (by decide)).elim
  | optionalAbsent unaryRest =>
    obtain ⟨token, later, _, rfl, _, unaryTail⟩ := unaryRest.after_whole rfl
    obtain ⟨_, _, _, same, _, primaryTail⟩ := primaryItems.after_whole rfl
    cases same
    obtain ⟨after, _, _, light, firstAfter, secondAfter⟩ :=
      optionalTypeArguments_agree (unaryTail.append firstLater) (primaryTail.append secondLater)
        (by decide) (by decide) (by decide) (by decide)
    refine ⟨after, _, _, ?_, firstAfter, secondAfter⟩
    simp only [inputWeight, tokenWeight] at light ⊢
    omega

/-- A primary's unary messages followed by a class body or mixin
applications never read a type factor's type primaries followed by
the rest of its type: wherever one stops, the other's next token is of
a shape the first's never begins with. -/
theorem unaries_against_primaries : ∀ (weight : Nat) {input firstRest secondRest : List GrammarToken}
    {firstChildren secondChildren : DerivationForest}, inputWeight input < weight →
    DerivesItems dialect unariesThenBody input firstRest firstChildren →
    DerivesItems dialect primariesThenClose input secondRest secondChildren → False
  | 0, _, _, _, _, _, light, _, _ => absurd light (Nat.not_lt_zero _)
  | weight + 1, _, _, _, _, _, light, first, second => by
    cases first with
    | manyMore firstAgain =>
      cases second with
      | manyMore secondAgain =>
        obtain ⟨_, _, _, lighter, firstAfter, secondAfter⟩ :=
          unary_typePrimary_agree firstAgain secondAgain
        exact unaries_against_primaries weight (by omega) firstAfter secondAfter
      | manyDone secondLater =>
        exact heads_disjoint (firstAgain.head_has (by decide)) (secondLater.head_has (by decide))
          (by decide)
    | manyDone firstLater =>
      cases second with
      | manyMore secondAgain =>
        exact heads_disjoint (firstLater.head_has (by decide)) (secondAgain.head_has (by decide))
          (by decide)
      | manyDone secondLater =>
        exact heads_disjoint (firstLater.head_has (by decide)) (secondLater.head_has (by decide))
          (by decide)

/-- A literal word's derivation reads its first token, then its optional
type arguments. -/
theorem literalWord_rest {first : GrammarToken} {later rest : List GrammarToken}
    {children : DerivationForest}
    (items : DerivesItems dialect
      [.choice [[.word "true"], [.word "false"], [.word "nil"]], .optional [.rule .typeArguments]]
      (first :: later) rest children) :
    ∃ tail, DerivesItems dialect [.optional [.rule .typeArguments]] later rest tail := by
  rcases items with _ | _ | _ | _ | _ | _ | _ | ⟨chosen⟩ | ⟨others⟩
  · obtain ⟨_, _, _, same, _, tail⟩ := chosen.after_whole rfl
    cases same
    exact ⟨_, tail⟩
  rcases others with _ | _ | _ | _ | _ | _ | _ | ⟨chosen⟩ | ⟨others⟩
  · obtain ⟨_, _, _, same, _, tail⟩ := chosen.after_whole rfl
    cases same
    exact ⟨_, tail⟩
  rcases others with _ | _ | _ | _ | _ | _ | _ | ⟨chosen⟩ | ⟨others⟩
  · obtain ⟨_, _, _, same, _, tail⟩ := chosen.after_whole rfl
    cases same
    exact ⟨_, tail⟩
  cases others

/-- A block's inside, between its brackets. -/
@[reducible] def blockInside : List Item :=
  [.optional [.token .colon, .rule .parameter, .many [.token .colon, .rule .parameter],
    .terminal .expectedBar], .rule .codeBody]

/-- A block type's inside, between its brackets. -/
@[reducible] def blockTypeInside : List Item :=
  [.choice [[.rule .nonEmptyBlockArgList], [.optional [.rule .blockReturnType]]]]

/-- A tuple's inside, between its braces. -/
@[reducible] def tupleInside : List Item :=
  [.optional [.rule .expression, .many [.token .dot, .rule .expression], .optional [.token .dot]]]

/-- A tuple type's inside, between its braces. -/
@[reducible] def tupleTypeInside : List Item :=
  [.optional [.rule .typeExpr, .many [.token .dot, .rule .typeExpr]]]

/-- A primary followed by its unary messages and a class body or mixin
applications never reads a type expression followed by its closing
angle: the primary reads the type expression's first factor, or its
first two type primaries after `outer`, and its unary messages stop
before the factor's type primaries do (`unaries_against_primaries`). -/
theorem primary_against_typeExpr {input firstRest secondRest : List GrammarToken}
    {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect (.rule .primary :: unariesThenBody) input firstRest
      firstChildren)
    (second : DerivesItems dialect [.rule .typeExpr, .terminal .closingAngle] input secondRest
      secondChildren) : False := by
  have walk := fun {after : List GrammarToken} {firstRest secondRest : List GrammarToken}
      {firstTail secondTail : DerivationForest}
      (firstAfter : DerivesItems dialect unariesThenBody after firstRest firstTail)
      (secondAfter : DerivesItems dialect primariesThenClose after secondRest secondTail) =>
    unaries_against_primaries (inputWeight after + 1) (Nat.lt_succ_self _) firstAfter secondAfter
  cases second with
  | symbol typeExpr closeItems =>
  cases typeExpr with
  | typeExpr typeExprItems =>
  cases typeExprItems with
  | symbol typeTerm operatorItems =>
  cases typeTerm with
  | typeTerm termItems =>
  cases termItems with
  | symbol factor primariesItems =>
  have secondLater := primariesItems.append (operatorItems.append closeItems)
  cases first with
  | symbol primary firstLater =>
  cases factor with
  | typeFactorPrimary factorItems =>
    cases factorItems with
    | symbol typePrimary factorDone =>
    cases factorDone
    cases typePrimary with
    | typePrimary primaryItems =>
    obtain ⟨_, _, _, rfl, _, secondTail⟩ := primaryItems.after_whole rfl
    have secondWhole := secondTail.append secondLater
    cases primary with
    | primaryName items
    | primaryNameNext items _
    | primarySelf items
    | primarySuper items _ =>
      obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
      cases same
      obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree
        (tail.append firstLater) secondWhole (by decide) (by decide) (by decide) (by decide)
      exact walk firstAfter secondAfter
    | primaryLiteral items =>
      cases items with
      | symbol literal literalDone =>
      cases literalDone
      cases literal with
      | literalWord wordItems =>
        obtain ⟨_, chosen⟩ := literalWord_rest wordItems
        obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ :=
          optionalTypeArguments_agree (chosen.append firstLater) secondWhole (by decide)
            (by decide) (by decide) (by decide)
        exact walk firstAfter secondAfter
      | literalNumber items | literalString items | literalSymbol items | literalTuple items
      | literalPattern items =>
        exact (items.clash primaryItems (by decide) (by decide) (by decide)).elim
    | primaryOuter items =>
      cases items with
      | symbol outerSend outerDone =>
      cases outerDone
      cases outerSend with
      | outerSend outerItems =>
      obtain ⟨_, _, _, same, _, tail⟩ := outerItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree
        (tail.append firstLater) secondWhole (by decide) (by decide) (by decide) (by decide)
      cases secondAfter with
      | manyDone closing =>
        exact (firstAfter.clash closing (by decide) (by decide) (by decide)).elim
      | manyMore again =>
        cases again with
        | symbol nextPrimary nextLater =>
        cases nextPrimary with
        | typePrimary nextItems =>
        obtain ⟨_, _, _, rfl, _, nextTail⟩ := nextItems.after_whole rfl
        obtain ⟨_, _, _, same, _, outerTail⟩ := firstAfter.after_whole rfl
        cases same
        obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree outerTail
          (nextTail.append nextLater) (by decide) (by decide) (by decide) (by decide)
        exact walk firstAfter secondAfter
    | primaryBlock items | primaryParenthesized items | primaryInterpolationNext items =>
      exact (items.clash primaryItems (by decide) (by decide) (by decide)).elim
  | typeFactorBlock factorItems =>
    cases factorItems with
    | symbol blockType factorDone =>
    cases factorDone
    cases blockType with
    | blockType blockTypeItems =>
      cases primary with
      | primaryBlock items =>
        cases items with
        | symbol block blockDone =>
        cases blockDone
        cases block with
        | block blockItems =>
          obtain ⟨_, _, _, rfl, _, secondTail⟩ := blockTypeItems.after_whole rfl
          obtain ⟨_, _, _, same, _, firstTail⟩ := blockItems.after_whole rfl
          cases same
          obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
            (pair := .squareBrackets) (firstInside := blockInside)
            (secondInside := blockTypeInside) (firstTail.append firstLater)
            (secondTail.append secondLater) (by decide) (by decide)
          exact walk firstAfter secondAfter
      | primaryName items | primarySelf items | primarySuper items _
      | primaryParenthesized items
      | primaryOuter items =>
        exact (items.clash blockTypeItems (by decide) (by decide) (by decide)).elim
      | primaryLiteral items =>
        cases items with
        | symbol literal literalDone =>
        cases literal with
        | literalTuple items =>
          cases items with
          | symbol tuple tupleDone =>
          cases literalDone
          cases tupleDone
          cases tuple with
          | tuple tupleItems =>
            exact (tupleItems.clash blockTypeItems (by decide) (by decide) (by decide)).elim
        | literalNumber items | literalString items | literalSymbol items
        | literalPattern items | literalWord items =>
          exact (items.clash blockTypeItems (by decide) (by decide) (by decide)).elim
    | blockTypeNext blockTypeItems =>
      cases primary with
      | primaryBlock items =>
        cases items with
        | symbol block blockDone =>
        cases blockDone
        cases block with
        | blockNext blockItems =>
          obtain ⟨_, _, _, rfl, _, secondTail⟩ := blockTypeItems.after_whole rfl
          obtain ⟨_, _, _, same, _, firstTail⟩ := blockItems.after_whole rfl
          cases same
          obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
            (pair := .braces) (firstInside := blockInside)
            (secondInside := blockTypeInside) (firstTail.append firstLater)
            (secondTail.append secondLater) (by decide) (by decide)
          exact walk firstAfter secondAfter
      | primaryNameNext items _ | primarySelf items | primarySuper items _
      | primaryParenthesized items
      | primaryOuter items | primaryInterpolationNext items =>
        exact (items.clash blockTypeItems (by decide) (by decide) (by decide)).elim
      | primaryLiteral items =>
        cases items with
        | symbol literal literalDone =>
        cases literal with
        | literalTuple items =>
          cases items with
          | symbol tuple tupleDone =>
          cases literalDone
          cases tupleDone
          cases tuple with
          | tupleNext tupleItems =>
            exact (tupleItems.clash blockTypeItems (by decide) (by decide) (by decide)).elim
        | literalNumber items | literalString items | literalSymbol items
        | literalPattern items | literalWord items =>
          exact (items.clash blockTypeItems (by decide) (by decide) (by decide)).elim
  | typeFactorTuple factorItems =>
    cases factorItems with
    | symbol tupleType factorDone =>
    cases factorDone
    cases tupleType with
    | tupleType tupleTypeItems =>
      cases primary with
      | primaryLiteral items =>
        cases items with
        | symbol literal literalDone =>
        cases literalDone
        cases literal with
        | literalTuple items =>
          cases items with
          | symbol tuple tupleDone =>
          cases tupleDone
          cases tuple with
          | tuple tupleItems =>
            obtain ⟨_, _, _, rfl, _, secondTail⟩ := tupleTypeItems.after_whole rfl
            obtain ⟨_, _, _, same, _, firstTail⟩ := tupleItems.after_whole rfl
            cases same
            obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
              (pair := .braces) (firstInside := tupleInside) (secondInside := tupleTypeInside)
              (firstTail.append firstLater) (secondTail.append secondLater) (by decide)
              (by decide)
            exact walk firstAfter secondAfter
        | literalNumber items | literalString items | literalSymbol items | literalPattern items
        | literalWord items =>
          exact (items.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
      | primaryBlock items =>
        cases items with
        | symbol block blockDone =>
        cases blockDone
        cases block with
        | block blockItems =>
          exact (blockItems.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
      | primaryName items | primarySelf items | primarySuper items _
      | primaryParenthesized items
      | primaryOuter items =>
        exact (items.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
    | tupleTypeNext tupleTypeItems =>
      cases primary with
      | primaryLiteral items =>
        cases items with
        | symbol literal literalDone =>
        cases literalDone
        cases literal with
        | literalTuple items =>
          cases items with
          | symbol tuple tupleDone =>
          cases tupleDone
          cases tuple with
          | tupleNext tupleItems =>
            obtain ⟨_, _, _, rfl, _, secondTail⟩ := tupleTypeItems.after_whole rfl
            obtain ⟨_, _, _, same, _, firstTail⟩ := tupleItems.after_whole rfl
            cases same
            obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
              (pair := .squareBrackets) (firstInside := tupleInside)
              (secondInside := tupleTypeInside) (firstTail.append firstLater)
              (secondTail.append secondLater) (by decide) (by decide)
            exact walk firstAfter secondAfter
        | literalNumber items | literalString items | literalSymbol items | literalPattern items
        | literalWord items =>
          exact (items.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
      | primaryBlock items =>
        cases items with
        | symbol block blockDone =>
        cases blockDone
        cases block with
        | blockNext blockItems =>
          exact (blockItems.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
      | primaryNameNext items _ | primarySelf items | primarySuper items _
      | primaryParenthesized items
      | primaryOuter items | primaryInterpolationNext items =>
        exact (items.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
  | typeFactorParenthesized factorItems =>
    cases primary with
    | primaryParenthesized items =>
      obtain ⟨_, _, _, rfl, _, secondTail⟩ := factorItems.after_whole rfl
      obtain ⟨_, _, _, same, _, firstTail⟩ := items.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .parentheses)
        (firstInside := [.rule .expression]) (secondInside := [.rule .typeExpr])
        (firstTail.append firstLater) (secondTail.append secondLater) (by decide) (by decide)
      exact walk firstAfter secondAfter
    | primaryName items | primaryNameNext items _ | primarySelf items | primarySuper items _
    | primaryBlock items
    | primaryOuter items | primaryInterpolationNext items =>
      exact (items.clash factorItems (by decide) (by decide) (by decide)).elim
    | primaryLiteral items =>
      cases items with
      | symbol literal _ =>
      cases literal with
      | literalNumber items | literalString items | literalSymbol items | literalTuple items
      | literalPattern items | literalWord items =>
        exact (items.clash factorItems (by decide) (by decide) (by decide)).elim

/-- A primary followed by its unary messages and a class body or mixin
applications never reads a class body followed by `:`: the primary is
the parenthesized expression over the class header, the class body
after it reads the instance side as its header, and its own instance
side would need a `(` where the `:` stands. -/
theorem primary_against_classBody {input firstRest after : List GrammarToken}
    {firstChildren : DerivationForest} {tree : DerivationTree}
    (first : DerivesItems dialect (.rule .primary :: unariesThenBody) input firstRest
      firstChildren)
    (second : Derives dialect .classBody input after tree) (colon : headShape after = 39) :
    False := by
  cases second with
  | classBody bodyItems =>
    cases first with
    | symbol primary firstLater =>
    cases primary with
    | primaryParenthesized items =>
      obtain ⟨_, _, _, rfl, _, secondTail⟩ := bodyItems.after_whole rfl
      obtain ⟨_, _, _, same, _, firstTail⟩ := items.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .parentheses)
        (firstInside := [.rule .expression]) (secondInside := [.rule .classHeader])
        (firstTail.append firstLater) secondTail (by decide) (by decide)
      cases firstAfter with
      | manyMore again => exact (again.clash secondAfter (by decide) (by decide) (by decide)).elim
      | manyDone bodyOrMixins =>
        cases bodyOrMixins with
        | choiceFirst chosen =>
          cases chosen with
          | symbol body bodyDone =>
          cases body with
          | classBody innerItems =>
          obtain ⟨_, _, _, rfl, _, secondTail⟩ := secondAfter.after_whole rfl
          obtain ⟨_, _, _, same, _, firstTail⟩ := innerItems.after_whole rfl
          cases same
          obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
            (pair := .parentheses) (firstInside := [.rule .classHeader])
            (secondInside := [.rule .instanceSide]) firstTail secondTail (by decide) (by decide)
          cases secondAfter with
          | optionalPresent classSide _ =>
            exact (firstAfter.clash classSide (by decide) (by decide) (by decide)).elim
          | optionalAbsent done =>
            cases done
            have opens := firstAfter.head_has (by decide)
            rw [colon] at opens
            exact absurd opens (by decide)
        | choiceLater others =>
          cases others with
          | choiceFirst chosen =>
            exact (chosen.clash secondAfter (by decide) (by decide) (by decide)).elim
          | choiceLater none => cases none
    | primaryName items | primarySelf items | primarySuper items _
    | primaryBlock items
    | primaryOuter items =>
      exact (items.clash bodyItems (by decide) (by decide) (by decide)).elim
    | primaryLiteral items =>
      cases items with
      | symbol literal _ =>
      cases literal with
      | literalNumber items | literalString items | literalSymbol items | literalTuple items
      | literalPattern items | literalWord items =>
        exact (items.clash bodyItems (by decide) (by decide) (by decide)).elim
  | classBodyNext bodyItems =>
    cases first with
    | symbol primary firstLater =>
    cases primary with
    | primaryBlock items =>
      cases items with
      | symbol block blockDone =>
      cases blockDone
      cases block with
      | blockNext blockItems =>
      obtain ⟨_, _, _, rfl, _, secondTail⟩ := bodyItems.after_whole rfl
      obtain ⟨_, _, _, same, _, firstTail⟩ := blockItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .braces)
        (firstInside := blockInside) (secondInside := [.rule .classHeader])
        (firstTail.append firstLater) secondTail (by decide) (by decide)
      cases firstAfter with
      | manyMore again => exact (again.clash secondAfter (by decide) (by decide) (by decide)).elim
      | manyDone bodyOrMixins =>
        cases bodyOrMixins with
        | choiceFirst chosen =>
          cases chosen with
          | symbol body bodyDone =>
          cases body with
          | classBodyNext innerItems =>
          obtain ⟨_, _, _, rfl, _, secondTail⟩ := secondAfter.after_whole rfl
          obtain ⟨_, _, _, same, _, firstTail⟩ := innerItems.after_whole rfl
          cases same
          obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree
            (pair := .braces) (firstInside := [.rule .classHeader])
            (secondInside := [.rule .instanceSide]) firstTail secondTail (by decide) (by decide)
          cases secondAfter with
          | optionalPresent classSide _ =>
            exact (firstAfter.clash classSide (by decide) (by decide) (by decide)).elim
          | optionalAbsent done =>
            cases done
            have opens := firstAfter.head_has (by decide)
            rw [colon] at opens
            exact absurd opens (by decide)
        | choiceLater others =>
          cases others with
          | choiceFirst chosen =>
            exact (chosen.clash secondAfter (by decide) (by decide) (by decide)).elim
          | choiceLater none => cases none
    | primaryNameNext items _ | primarySelf items | primarySuper items _
    | primaryParenthesized items
    | primaryOuter items | primaryInterpolationNext items =>
      exact (items.clash bodyItems (by decide) (by decide) (by decide)).elim
    | primaryLiteral items =>
      cases items with
      | symbol literal _ =>
      cases literal with
      | literalTuple items =>
        cases items with
        | symbol tuple _ =>
        cases tuple with
        | tupleNext tupleItems =>
          exact (tupleItems.clash bodyItems (by decide) (by decide) (by decide)).elim
      | literalNumber items | literalString items | literalSymbol items
      | literalPattern items | literalWord items =>
        exact (items.clash bodyItems (by decide) (by decide) (by decide)).elim

end TypeTerm

/-! ## The second alternative against the reading through the first -/

section Readings

variable {dialect : Dialect}

/-- What the reading through the first alternative derives after its
factory pattern's parameter name: the parameter's type, the return
type and the where clause, each optional, the `=` and the class's
body. -/
@[reducible] def factoryTail : List Item :=
  [.optional [.rule .type], .optional [.rule .returnType], .optional [.rule .whereClause],
    .token .equals, .rule .inheritanceListAndOrBody]

/-- A name the factory tail begins with is `where`, and a `{` follows
it. -/
theorem factoryTail_after_name {name : GrammarToken} {input after : List GrammarToken}
    {children : DerivationForest} (named : Terminal.name.accepts name = true)
    (first : DerivesItems dialect factoryTail (name :: input) after children) :
    shapeOf name = 6 ∧ headShape input = 34 := by
  have nameHas := terminalStarts_of_accepts named
  rcases first with _ | _ | _ | ⟨typeItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (typeItems.head_has (by decide)) nameHas (by decide)).elim
  rcases rest with _ | _ | _ | ⟨returnItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (returnItems.head_has (by decide)) nameHas (by decide)).elim
  rcases rest with _ | _ | _ | ⟨whereItems, _⟩ | ⟨rest⟩
  · cases whereItems with
    | symbol whereClause _ =>
    cases whereClause with
    | whereClause items =>
    obtain ⟨_, _, _, same, isWhere, tail⟩ := items.after_whole rfl
    cases same
    obtain ⟨_, _, _, rfl, isBrace, _⟩ := tail.after_whole rfl
    simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at isWhere
    simp only [Terminal.accepts, beq_iff_eq] at isBrace
    refine ⟨?_, ?_⟩
    · simp [shapeOf, isWhere.1, isWhere.2]
      decide
    · simp [headShape, shapeOf, isBrace, otherShape]
  · exact (heads_disjoint (rest.head_has (by decide)) nameHas (by decide)).elim

/-- At an `=`, the factory tail is that `=` and the class's body. -/
theorem factoryTail_at_equals {equalsToken : GrammarToken} {input after : List GrammarToken}
    {children : DerivationForest} (equals : (Terminal.kind .equals).accepts equalsToken = true)
    (first : DerivesItems dialect factoryTail (equalsToken :: input) after children) :
    ∃ tree, Derives dialect .inheritanceListAndOrBody input after tree := by
  have head := terminalStarts_of_accepts equals
  rcases first with _ | _ | _ | ⟨typeItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (typeItems.head_has (by decide)) head (by decide)).elim
  rcases rest with _ | _ | _ | ⟨returnItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (returnItems.head_has (by decide)) head (by decide)).elim
  rcases rest with _ | _ | _ | ⟨whereItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (whereItems.head_has (by decide)) head (by decide)).elim
  obtain ⟨_, _, _, same, _, tail⟩ := rest.after_whole rfl
  cases same
  cases tail with
  | symbol body done =>
  cases done
  exact ⟨_, body⟩

/-- At a `<`, the factory tail begins with the parameter's type: a type
expression and its closing angle. -/
theorem factoryTail_at_lessThan {lessThanToken : GrammarToken} {input after : List GrammarToken}
    {children : DerivationForest}
    (lessThan : (Terminal.kind .lessThan).accepts lessThanToken = true)
    (first : DerivesItems dialect factoryTail (lessThanToken :: input) after children) :
    ∃ middle tail, DerivesItems dialect [.rule .typeExpr, .terminal .closingAngle] input middle
      tail := by
  have head := terminalStarts_of_accepts lessThan
  rcases first with _ | _ | _ | ⟨typeItems, _⟩ | ⟨rest⟩
  · cases typeItems with
    | symbol type _ =>
    cases type with
    | type items =>
    obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
    cases same
    exact ⟨_, _, tail⟩
  · exact (heads_disjoint (rest.head_has (by decide)) head (by decide)).elim

/-- An optional part whose items cannot derive nothing and never begin
with the input's head shape is absent. -/
theorem DerivesItems.optional_absent {inner later : List Item} {input rest : List GrammarToken}
    {children : DerivationForest} {shape : Nat}
    (derived : DerivesItems dialect (.optional inner :: later) input rest children)
    (headIs : headShape input = shape)
    (solid : (itemsLookahead relationLookahead inner).nullable = false)
    (apart : (itemsLookahead relationLookahead inner).first.has shape = false) :
    ∃ tail, DerivesItems dialect later input rest tail := by
  cases derived with
  | optionalPresent present _ =>
    have opens := present.head_has solid
    rw [headIs, apart] at opens
    cases opens
  | optionalAbsent tail => exact ⟨_, tail⟩

/-- Where the factory tail reads a where clause after its parameter's
name, no class body is read where the where clause's `{` stands: in
Newspeak3 a class body begins with `(`; in NewspeakNext its header's
braces close where the where clause's do, and its instance side's `{`
would stand where the factory tail's `=` does. -/
theorem factoryTail_against_classBody {name : GrammarToken}
    {input after bodyRest : List GrammarToken} {children : DerivationForest}
    {bodyTree : DerivationTree} (named : Terminal.name.accepts name = true)
    (first : DerivesItems dialect factoryTail (name :: input) after children)
    (body : Derives dialect .classBody input bodyRest bodyTree) : False := by
  have nameHas := terminalStarts_of_accepts named
  rcases first with _ | _ | _ | ⟨typeItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (typeItems.head_has (by decide)) nameHas (by decide)).elim
  rcases rest with _ | _ | _ | ⟨returnItems, _⟩ | ⟨rest⟩
  · exact (heads_disjoint (returnItems.head_has (by decide)) nameHas (by decide)).elim
  rcases rest with _ | _ | _ | ⟨whereItems, whereLater⟩ | ⟨rest⟩
  · cases whereItems with
    | symbol whereClause whereDone =>
    cases whereDone
    cases whereClause with
    | whereClause items =>
    obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
    cases same
    cases body with
    | classBody bodyItems =>
      exact (tail.clash bodyItems (by decide) (by decide) (by decide)).elim
    | classBodyNext bodyItems =>
      obtain ⟨_, _, _, rfl, _, secondTail⟩ := bodyItems.after_whole rfl
      obtain ⟨_, _, _, same, _, firstTail⟩ := tail.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .braces)
        (firstInside := [.rule .whereClauseEntry, .many [.comma, .rule .whereClauseEntry]])
        (secondInside := [.rule .classHeader]) (firstTail.append whereLater) secondTail
        (by decide) (by decide)
      exact (firstAfter.clash secondAfter (by decide) (by decide) (by decide)).elim
  · exact (heads_disjoint (rest.head_has (by decide)) nameHas (by decide)).elim

/-- A class body or mixin applications read where a `{` stands are a
class body. -/
theorem bodyOrMixins_at_brace {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.bodyOrMixins] input rest children)
    (brace : headShape input = 34) :
    ∃ bodyRest bodyTree, Derives dialect .classBody input bodyRest bodyTree := by
  cases derived with
  | choiceFirst chosen =>
    cases chosen with
    | symbol body _ => exact ⟨_, _, body⟩
  | choiceLater others =>
    cases others with
    | choiceFirst chosen =>
      have opens := chosen.head_has (by decide)
      rw [brace] at opens
      exact absurd opens (by decide)
    | choiceLater none => cases none

/-- Where the second alternative's body and the first alternative's
factory tail read one input after the parameter's name, followed by
`:`, the tail is `=` and an inheritance clause with a class body or
mixin applications: every other shape the second alternative's body
meets is refused by the first shapes and the brackets
(`primary_against_typeExpr`, `primary_against_classBody`). -/
theorem secondBody_against_factoryTail {name : GrammarToken}
    {input secondRest after : List GrammarToken} {secondTree : DerivationTree}
    {firstChildren : DerivationForest} (three : dialect = .newspeak3)
    (named : Terminal.name.accepts name = true)
    (second : Derives dialect .inheritanceListAndOrBody (name :: input) secondRest secondTree)
    (first : DerivesItems dialect factoryTail input after firstChildren)
    (colon : headShape after = 39) :
    ∃ equalsToken clause middle clauseTree tail, input = equalsToken :: clause ∧
      equalsToken.kind = .equals ∧ Derives dialect .inheritanceClause clause middle clauseTree ∧
      DerivesItems dialect [.bodyOrMixins] middle after tail := by
  have nameHas := terminalStarts_of_accepts named
  subst three
  cases second with
  | inheritanceListAndOrBodyBody items =>
    exact (heads_disjoint (items.head_has (by decide)) nameHas (by decide)).elim
  | inheritanceListAndOrBodyClause items =>
  cases items with
  | symbol clause later =>
  cases clause with
  | inheritanceClausePrefixed clauseItems =>
    cases clauseItems with
    | symbol prefixDerivation prefixLater =>
    cases prefixDerivation with
    | inheritancePrefixOuter prefixItems =>
      obtain ⟨_, _, _, same, _, prefixTail⟩ := prefixItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, rfl, secondNamed, prefixDone⟩ := prefixTail.after_whole rfl
      cases prefixDone
      obtain ⟨-, brace⟩ := factoryTail_after_name secondNamed first
      obtain ⟨third, thirdLater, _, rfl, thirdNamed, _⟩ := prefixLater.after_whole rfl
      have braceHas : (2 ^ 34 : ShapeSet).has (headShape (third :: thirdLater)) = true := by
        rw [brace]
        decide
      exact (heads_disjoint (terminalStarts_of_accepts thirdNamed) braceHas (by decide)).elim
    | inheritancePrefixSelf prefixItems | inheritancePrefixSuper prefixItems =>
      obtain ⟨_, _, _, same, _, prefixDone⟩ := prefixItems.after_whole rfl
      cases same
      cases prefixDone
      obtain ⟨_, _, _, rfl, secondNamed, restItems⟩ := prefixLater.after_whole rfl
      obtain ⟨-, brace⟩ := factoryTail_after_name secondNamed first
      obtain ⟨_, noArguments⟩ := (restItems.append later).optional_absent brace (by decide)
        (by decide)
      obtain ⟨_, noMessage⟩ := noArguments.optional_absent brace (by decide) (by decide)
      obtain ⟨_, _, body⟩ := bodyOrMixins_at_brace noMessage brace
      exact (factoryTail_against_classBody secondNamed first body).elim
  | inheritanceClausePlain clauseItems _ =>
    obtain ⟨_, _, _, same, _, clauseTail⟩ := clauseItems.after_whole rfl
    cases same
    cases clauseTail with
    | optionalPresent arguments _ =>
      exact (arguments.clash first (by decide) (by decide) (by decide)).elim
    | optionalAbsent messageItems =>
    cases messageItems with
    | optionalAbsent done =>
      cases done
      exact (later.clash first (by decide) (by decide) (by decide)).elim
    | optionalPresent message messageDone =>
    cases messageDone
    cases message with
    | symbol messageDerivation messageEnd =>
    cases messageEnd
    cases messageDerivation with
    | messageUnary nameItems =>
        obtain ⟨_, _, _, rfl, wordNamed, tail⟩ := nameItems.after_whole rfl
        obtain ⟨-, brace⟩ := factoryTail_after_name wordNamed first
        obtain ⟨_, noArguments⟩ := (tail.append later).optional_absent brace (by decide)
          (by decide)
        obtain ⟨_, _, body⟩ := bodyOrMixins_at_brace noArguments brace
        exact (factoryTail_against_classBody wordNamed first body).elim
    | messageBinary operatorItems =>
      cases operatorItems with
      | symbol operator operatorLater =>
      have afterOperator := operatorLater.append later
      cases operator with
      | binaryOperatorEquals equalsItems =>
        obtain ⟨_, _, _, rfl, equals, equalsDone⟩ := equalsItems.after_whole rfl
        cases equalsDone
        obtain ⟨_, body⟩ := factoryTail_at_equals equals first
        cases body with
        | inheritanceListAndOrBodyBody bodyItems =>
          cases bodyItems with
          | symbol classBody bodyDone =>
          cases bodyDone
          exact (primary_against_classBody afterOperator classBody colon).elim
        | inheritanceListAndOrBodyClause bodyItems =>
          cases bodyItems with
          | symbol clause tail =>
          simp only [Terminal.accepts, beq_iff_eq] at equals
          exact ⟨_, _, _, _, _, rfl, equals, clause, tail⟩
      | binaryOperatorLessThan lessThanItems =>
        obtain ⟨_, _, _, rfl, lessThan, lessThanDone⟩ := lessThanItems.after_whole rfl
        cases lessThanDone
        obtain ⟨_, _, typeExpr⟩ := factoryTail_at_lessThan lessThan first
        exact (primary_against_typeExpr afterOperator typeExpr).elim
      | binaryOperatorSelector items | binaryOperatorGreaterThan items | binaryOperatorBar items
      | binaryOperatorDoubleBar items =>
        exact (items.clashIn first (by decide) (by decide) (by decide)).elim
    | messageGeneric keywordRest =>
        cases keywordRest with
        | symbol genericKeyword _ =>
        cases genericKeyword with
        | genericKeyword keywordItems =>
        obtain ⟨_, _, _, rfl, wordNamed, tail⟩ := keywordItems.after_whole rfl
        obtain ⟨-, brace⟩ := factoryTail_after_name wordNamed first
        exact (heads_disjoint (tail.head_has (by decide))
          (show (2 ^ 34 : ShapeSet).has _ = true by rw [brace]; decide) (by decide)).elim
    | messageKeyword items =>
        exact (items.clash first (by decide) (by decide) (by decide)).elim

end Readings

/-! ## The first alternative's pieces -/

section FirstAlternative
/-- A terminal matches one input in one way. -/
theorem Matches.deterministic {terminal : Terminal} {input firstAfter secondAfter : List GrammarToken}
    {firstToken secondToken : GrammarToken}
    (first : Matches dialect terminal input firstAfter firstToken)
    (second : Matches dialect terminal input secondAfter secondToken) :
    firstAfter = secondAfter ∧ firstToken = secondToken := by
  cases first with
  | whole accepted =>
    cases second with
    | whole => exact ⟨rfl, rfl⟩
    | closingAngleSplit split =>
      simp [splitClosingAngle] at split
      simp_all [Terminal.accepts]
    | expectedBarSplit split =>
      simp [splitDoubleBar] at split
      simp_all [Terminal.accepts]
  | closingAngleSplit split =>
    cases second with
    | whole accepted =>
      simp [splitClosingAngle] at split
      simp_all [Terminal.accepts]
    | closingAngleSplit split' =>
      rw [split] at split'
      cases split'
      exact ⟨rfl, rfl⟩
  | expectedBarSplit split =>
    cases second with
    | whole accepted =>
      simp [splitDoubleBar] at split
      simp_all [Terminal.accepts]
    | expectedBarSplit split' =>
      rw [split] at split'
      cases split'
      exact ⟨rfl, rfl⟩

variable {dialect : Dialect}

/-- Two derivations of class type parameters from one input leave the
same input. -/
theorem Derives.classTypeParameters_rest {input firstRest secondRest : List GrammarToken}
    {firstTree secondTree : DerivationTree}
    (first : Derives dialect .classTypeParameters input firstRest firstTree)
    (second : Derives dialect .classTypeParameters input secondRest secondTree) :
    firstRest = secondRest := by
  cases first with
  | classTypeParametersAngled firstItems =>
    cases second with
    | classTypeParametersAngled secondItems =>
      obtain ⟨_, _, _, rfl, _, firstLater⟩ := firstItems.after_whole rfl
      obtain ⟨_, _, _, same, _, secondLater⟩ := secondItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, rfl, _, firstLater⟩ := firstLater.after_whole rfl
      obtain ⟨_, _, _, same, _, secondLater⟩ := secondLater.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstClose, secondClose⟩ := DerivesItems.groups_agree
        (pair := .squareBrackets) (firstInside := [.terminal .name, .many [.comma, .terminal .name]])
        (secondInside := [.terminal .name, .many [.comma, .terminal .name]])
        firstLater secondLater (by decide) (by decide)
      cases firstClose with
      | terminal firstMatched firstDone =>
      cases secondClose with
      | terminal secondMatched secondDone =>
      obtain ⟨rfl, -⟩ := firstMatched.deterministic secondMatched
      cases firstDone
      cases secondDone
      rfl
    | classTypeParametersBracketed secondItems =>
      exact (firstItems.clash secondItems (by decide) (by decide) (by decide)).elim
  | classTypeParametersBracketed firstItems =>
    cases second with
    | classTypeParametersAngled secondItems =>
      exact (firstItems.clash secondItems (by decide) (by decide) (by decide)).elim
    | classTypeParametersBracketed secondItems =>
      cases firstItems with
      | symbol firstDeclaration firstDone =>
      cases firstDone
      cases secondItems with
      | symbol secondDeclaration secondDone =>
      cases secondDone
      cases firstDeclaration with
      | typeParameterDecl firstItems =>
      cases secondDeclaration with
      | typeParameterDecl secondItems =>
      obtain ⟨_, _, _, rfl, _, firstLater⟩ := firstItems.after_whole rfl
      obtain ⟨_, _, _, same, _, secondLater⟩ := secondItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, firstDone, secondDone⟩ := DerivesItems.groups_agree
        (pair := .squareBrackets)
        (firstInside := [.rule .typeParameter, .many [.comma, .rule .typeParameter]])
        (secondInside := [.rule .typeParameter, .many [.comma, .rule .typeParameter]])
        (firstLater := []) (secondLater := []) firstLater secondLater (by decide) (by decide)
      cases firstDone
      cases secondDone
      rfl

/-- The items a class declaration reads before its factory pattern. -/
@[reducible] def declarationPrefix : List Item :=
  [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
    .optional [.rule .classTypeParameters]]

/-- What the reading through the first alternative derives after its
prefix. -/
@[reducible] def factoryAndBody : List Item :=
  [.rule .messagePattern, .token .equals, .rule .inheritanceListAndOrBody]

/-- The reading through the first alternative and a derivation of the
prefix followed by `=` read the prefix alike. -/
theorem prefix_agree {input after middle : List GrammarToken}
    {children prefixChildren : DerivationForest}
    (reading : DerivesItems dialect (declarationPrefix ++ factoryAndBody) input after children)
    (prefixDerived : DerivesItems dialect declarationPrefix input middle prefixChildren)
    (equals : headShape middle = 42) :
    ∃ tail, DerivesItems dialect factoryAndBody middle after tail := by
  have equalsHas : (2 ^ 42 : ShapeSet).has (headShape middle) = true := by
    rw [equals]
    decide
  have afterModifier : ∃ input' readingChildren prefixChildren',
      DerivesItems dialect (.token .classWord :: .terminal .name ::
        .optional [.rule .classTypeParameters] :: factoryAndBody) input' after readingChildren ∧
      DerivesItems dialect [.token .classWord, .terminal .name,
        .optional [.rule .classTypeParameters]] input' middle prefixChildren' := by
    cases reading with
    | optionalPresent readingModifier readingLater =>
      cases prefixDerived with
      | optionalPresent prefixModifier prefixLater =>
        obtain ⟨_, _, _, rfl, _, readingDone⟩ := readingModifier.after_whole rfl
        obtain ⟨_, _, _, same, _, prefixDone⟩ := prefixModifier.after_whole rfl
        cases same
        cases readingDone
        cases prefixDone
        exact ⟨_, _, _, readingLater, prefixLater⟩
      | optionalAbsent prefixLater =>
        exact (readingModifier.clash prefixLater (by decide) (by decide) (by decide)).elim
    | optionalAbsent readingLater =>
      cases prefixDerived with
      | optionalPresent prefixModifier _ =>
        exact (prefixModifier.clash readingLater (by decide) (by decide) (by decide)).elim
      | optionalAbsent prefixLater => exact ⟨_, _, _, readingLater, prefixLater⟩
  obtain ⟨_, _, _, reading, prefixDerived⟩ := afterModifier
  obtain ⟨_, _, _, rfl, _, reading⟩ := reading.after_whole rfl
  obtain ⟨_, _, _, same, _, prefixDerived⟩ := prefixDerived.after_whole rfl
  cases same
  obtain ⟨_, _, _, rfl, _, reading⟩ := reading.after_whole rfl
  obtain ⟨_, _, _, same, _, prefixDerived⟩ := prefixDerived.after_whole rfl
  cases same
  cases reading with
  | optionalPresent readingParameters readingLater =>
    cases prefixDerived with
    | optionalPresent prefixParameters prefixDone =>
      cases readingParameters with
      | symbol readingDerivation readingDone =>
      cases readingDone
      cases prefixParameters with
      | symbol prefixDerivation prefixParametersDone =>
      cases prefixParametersDone
      cases readingDerivation.classTypeParameters_rest prefixDerivation
      cases prefixDone
      exact ⟨_, readingLater⟩
    | optionalAbsent prefixDone =>
      cases prefixDone
      exact (heads_disjoint (readingParameters.head_has (by decide)) equalsHas (by decide)).elim
  | optionalAbsent readingLater =>
    cases prefixDerived with
    | optionalAbsent prefixDone =>
      cases prefixDone
      exact ⟨_, readingLater⟩
    | optionalPresent prefixParameters _ =>
      cases prefixParameters with
      | symbol parameters _ =>
      cases parameters with
      | classTypeParametersBracketed items =>
        exact (items.clash readingLater (by decide) (by decide) (by decide)).elim
      | classTypeParametersAngled items =>
      cases readingLater with
      | symbol pattern _ =>
      cases pattern with
      | messagePattern patternItems =>
      cases patternItems with
      | choiceFirst chosen =>
        exact (chosen.clash items (by decide) (by decide) (by decide)).elim
      | choiceLater others =>
      cases others with
      | choiceLater others =>
        cases others with
        | choiceFirst chosen =>
          exact (chosen.clash items (by decide) (by decide) (by decide)).elim
        | choiceLater none => cases none
      | choiceFirst chosen =>
      cases chosen with
      | symbol binary _ =>
      cases binary with
      | binaryPattern binaryItems =>
      cases binaryItems with
      | symbol operator operatorLater =>
      cases operator with
      | binaryOperatorLessThan lessThanItems =>
        obtain ⟨_, _, _, rfl, _, lessThanDone⟩ := lessThanItems.after_whole rfl
        cases lessThanDone
        obtain ⟨_, _, _, same, _, angledLater⟩ := items.after_whole rfl
        cases same
        exact (operatorLater.clash angledLater (by decide) (by decide) (by decide)).elim
      | binaryOperatorSelector operatorItems | binaryOperatorEquals operatorItems
      | binaryOperatorGreaterThan operatorItems | binaryOperatorBar operatorItems
      | binaryOperatorDoubleBar operatorItems =>
        exact (operatorItems.clash items (by decide) (by decide) (by decide)).elim

variable {tokens : Array GrammarToken}

/-- A child weighs no more than its siblings together. -/
theorem walkWeight_le_sum : ∀ {children : List DerivationTree} {child : DerivationTree},
    child ∈ children → child.walkWeight ≤ (children.map DerivationTree.walkWeight).sum
  | _ :: _, _, .head _ => by simp
  | _ :: _, _, .tail _ member => by
    have := walkWeight_le_sum member
    simp only [List.map_cons, List.sum_cons]
    omega

/-- A success of the PEG derives its erased items, followed by whatever
derives from where it ends. -/
theorem Evaluates.derives {expression : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree} {later : List Item}
    {final : List GrammarToken} {tail : DerivationForest}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect expression input depth
      (.success children rest newDepth))
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    DerivesItems dialect (expression.items ++ later) (input.input tokens) final
      (.ofReversed children tail) :=
  evaluated.items_derive (calls_derive (question := fun _ _ _ => True)
      ((children.map DerivationTree.walkWeight).sum + 1)) rfl (fun _ _ _ _ => trivial)
    (fun _ member => Nat.lt_succ_of_le (walkWeight_le_sum member)) after

/-- At an `=`, the reading's factory pattern is a binary pattern of
`=` and a parameter: the factory tail follows the parameter's name. -/
theorem factoryAndBody_at_equals {equalsToken : GrammarToken} {later after : List GrammarToken}
    {children : DerivationForest}
    (equalsHas : (2 ^ 42 : ShapeSet).has (headShape (equalsToken :: later)) = true)
    (reading : DerivesItems dialect factoryAndBody (equalsToken :: later) after children) :
    ∃ name input tail, later = name :: input ∧ Terminal.name.accepts name = true ∧
      DerivesItems dialect factoryTail input after tail := by
  cases reading with
  | symbol pattern patternLater =>
  cases pattern with
  | messagePattern patternItems =>
  cases patternItems with
  | choiceFirst chosen =>
    exact (heads_disjoint (chosen.head_has (by decide)) equalsHas (by decide)).elim
  | choiceLater others =>
  cases others with
  | choiceLater others =>
    cases others with
    | choiceFirst chosen =>
      exact (heads_disjoint (chosen.head_has (by decide)) equalsHas (by decide)).elim
    | choiceLater none => cases none
  | choiceFirst chosen =>
  cases chosen with
  | symbol binary binaryLater =>
  cases binary with
  | binaryPattern binaryItems =>
  cases binaryItems with
  | symbol operator operatorLater =>
  cases operator with
  | binaryOperatorEquals equalsItems =>
    obtain ⟨_, _, _, same, _, equalsDone⟩ := equalsItems.after_whole rfl
    cases same
    cases equalsDone
    cases operatorLater with
    | symbol parameter parameterDone =>
    cases parameterDone
    cases parameter with
    | parameter parameterItems =>
    obtain ⟨_, _, _, rfl, named, typeItems⟩ := parameterItems.after_whole rfl
    exact ⟨_, _, _, rfl, named, typeItems.append (binaryLater.append patternLater)⟩
  | binaryOperatorSelector operatorItems | binaryOperatorLessThan operatorItems
  | binaryOperatorGreaterThan operatorItems | binaryOperatorBar operatorItems
  | binaryOperatorDoubleBar operatorItems =>
    exact (heads_disjoint (operatorItems.head_has (by decide)) equalsHas (by decide)).elim

/-- A shape one set has and the other shares none with is not the
other's. -/
theorem has_false_of_apart {first second : ShapeSet} {shape : Nat}
    (inFirst : first.has shape = true) (apart : first &&& second = 0) :
    second.has shape = false := by
  cases inSecond : second.has shape
  · rfl
  · exact (heads_disjoint inFirst inSecond apart).elim

/-- Optional type arguments a level deeper read what they read one
level shallower: the type grammar holds no labeled choice, so the
deeper reading is the shallower one or the nesting limit's throw
(`Evaluates.deeper`). -/
theorem optionalTypeArguments_shallower {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (deep : Evaluates (grammarTable dialect) tokens dialect
      (.optional (.nonterminal .typeArguments)) input (depth + 1)
      (.success children rest newDepth)) :
    ∃ shallowDepth, Evaluates (grammarTable dialect) tokens dialect
      (.optional (.nonterminal .typeArguments)) input depth (.success children rest shallowDepth) := by
  obtain ⟨result, shallow⟩ := Evaluates.total (grammarTable_admits dialect)
    (.optional (.nonterminal .typeArguments)) input depth
  rcases Evaluates.deeper (typeGrammar_closed dialect) (by decide) shallow deep rfl with
    same | limit
  · cases result with
    | success shallowChildren shallowRest shallowDepth =>
      simp only [Result.deeper, Result.success.injEq] at same
      obtain ⟨rfl, rfl, -⟩ := same
      exact ⟨_, shallow⟩
    | failure => simp [Result.deeper] at same
    | thrown => simp [Result.deeper] at same
  · cases limit

/-- Optional type arguments derived up to a known input, followed there
by items that cannot begin with `[`, end where the optional type
arguments of another derivation from the same input end. -/
theorem optionalTypeArguments_rest {firstLater secondLater : List Item}
    {input middle firstRest secondRest : List GrammarToken}
    {firstChildren secondChildren laterChildren : DerivationForest}
    (first : DerivesItems dialect (.optional [.rule .typeArguments] :: firstLater) input firstRest
      firstChildren)
    (second : DerivesItems dialect [.optional [.rule .typeArguments]] input middle secondChildren)
    (secondFollows : DerivesItems dialect secondLater middle secondRest laterChildren)
    (firstSolid : (itemsLookahead relationLookahead firstLater).nullable = false)
    (secondSolid : (itemsLookahead relationLookahead secondLater).nullable = false)
    (firstApart : (itemsLookahead relationLookahead firstLater).first &&&
      (relationLookahead .typeArguments).first = 0)
    (secondApart : (itemsLookahead relationLookahead secondLater).first &&&
      (relationLookahead .typeArguments).first = 0) :
    ∃ tail, DerivesItems dialect firstLater middle firstRest tail := by
  cases first with
  | optionalPresent firstArguments firstAfter =>
    cases second with
    | optionalPresent secondArguments secondDone =>
      cases secondDone
      cases firstArguments with
      | symbol firstDerivation firstDone =>
      cases firstDone
      cases secondArguments with
      | symbol secondDerivation secondArgumentsDone =>
      cases secondArgumentsDone
      cases firstDerivation.typeArguments_rest secondDerivation
      exact ⟨_, firstAfter⟩
    | optionalAbsent secondDone =>
      cases secondDone
      exact (heads_disjoint (secondFollows.head_has secondSolid)
        (firstArguments.head_has (by decide)) secondApart).elim
  | optionalAbsent firstAfter =>
    cases second with
    | optionalAbsent secondDone =>
      cases secondDone
      exact ⟨_, firstAfter⟩
    | optionalPresent secondArguments _ =>
      exact (heads_disjoint (firstAfter.head_has firstSolid)
        (secondArguments.head_has (by decide)) firstApart).elim

/-- Two derivations from one input that each begin with an optional
eventual send operator, followed by items that cannot begin with one,
read it alike. -/
theorem eventual_agree {firstLater secondLater : List Item}
    {input firstRest secondRest : List GrammarToken} {firstChildren secondChildren : DerivationForest}
    (first : DerivesItems dialect (.optional [.token .eventualSendOperator] :: firstLater) input
      firstRest firstChildren)
    (second : DerivesItems dialect (.optional [.token .eventualSendOperator] :: secondLater) input
      secondRest secondChildren)
    (firstSolid : (itemsLookahead relationLookahead firstLater).nullable = false)
    (secondSolid : (itemsLookahead relationLookahead secondLater).nullable = false)
    (firstApart : (itemsLookahead relationLookahead firstLater).first &&& 2 ^ 47 = 0)
    (secondApart : (itemsLookahead relationLookahead secondLater).first &&& 2 ^ 47 = 0) :
    ∃ after firstTail secondTail, DerivesItems dialect firstLater after firstRest firstTail ∧
      DerivesItems dialect secondLater after secondRest secondTail := by
  cases first with
  | optionalPresent firstEventual firstAfter =>
    cases second with
    | optionalPresent secondEventual secondAfter =>
      obtain ⟨_, _, _, rfl, _, firstDone⟩ := firstEventual.after_whole rfl
      obtain ⟨_, _, _, same, _, secondDone⟩ := secondEventual.after_whole rfl
      cases same
      cases firstDone
      cases secondDone
      exact ⟨_, _, _, firstAfter, secondAfter⟩
    | optionalAbsent secondAfter =>
      exact (heads_disjoint (secondAfter.head_has secondSolid) (firstEventual.head_has rfl)
        secondApart).elim
  | optionalAbsent firstAfter =>
    cases second with
    | optionalAbsent secondAfter => exact ⟨_, _, _, firstAfter, secondAfter⟩
    | optionalPresent secondEventual _ =>
      exact (heads_disjoint (firstAfter.head_has firstSolid) (secondEventual.head_has rfl)
        firstApart).elim

/-- Two unary messages in a row are never an inheritance clause's
message followed by a class body or mixin applications: the clause's
message is one unary message at most, and what follows it begins with
`(` or `<:`. -/
theorem unaries_against_message {input firstRest secondRest : List GrammarToken}
    {firstChildren secondChildren : DerivationForest} (three : dialect = .newspeak3)
    (first : DerivesItems dialect [.rule .unaryMessage, .rule .unaryMessage] input firstRest
      firstChildren)
    (second : DerivesItems dialect [.optional [.rule .message], .bodyOrMixins] input secondRest
      secondChildren) : False := by
  subst three
  cases second with
  | optionalAbsent body => exact first.clash body (by decide) (by decide) (by decide)
  | optionalPresent messageItems body =>
  cases messageItems with
  | symbol message messageDone =>
  cases messageDone
  cases first with
  | symbol firstUnary firstLater =>
  cases firstUnary with
  | unaryMessage firstItems =>
  have firstWhole := firstItems.append firstLater
  cases message with
  | messageUnary secondItems =>
    obtain ⟨_, _, _, firstAfter, secondAfter⟩ := eventual_agree firstWhole
      (.optionalAbsent (secondItems.append body)) (by decide) (by decide) (by decide)
      (by decide)
    obtain ⟨_, _, _, rfl, _, firstAfter⟩ := firstAfter.after_whole rfl
    obtain ⟨_, _, _, same, _, secondAfter⟩ := secondAfter.after_whole rfl
    cases same
    obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree firstAfter
      secondAfter (by decide) (by decide) (by decide) (by decide)
    exact firstAfter.clash secondAfter (by decide) (by decide) (by decide)
  | messageBinary secondItems =>
    obtain ⟨_, _, _, firstAfter, secondAfter⟩ := eventual_agree firstWhole
      (.optionalAbsent (secondItems.append body)) (by decide) (by decide) (by decide)
      (by decide)
    exact firstAfter.clash secondAfter (by decide) (by decide) (by decide)
  | messageGeneric secondItems =>
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := eventual_agree firstWhole
        (.optionalAbsent (secondItems.append body)) (by decide) (by decide) (by decide)
        (by decide)
      cases secondAfter with
      | symbol keywordDerivation keywordLater =>
      cases keywordDerivation with
      | genericKeyword keywordParts =>
      obtain ⟨_, _, _, rfl, _, firstAfter⟩ := firstAfter.after_whole rfl
      obtain ⟨_, _, _, same, _, secondAfter⟩ := keywordParts.after_whole rfl
      cases same
      cases secondAfter with
      | symbol secondArguments secondLater =>
      cases firstAfter with
      | optionalAbsent firstLater =>
        exact (firstLater.clash (secondLater.append keywordLater |> fun later =>
          DerivesItems.symbol secondArguments later) (by decide) (by decide) (by decide)).elim
      | optionalPresent firstArguments firstLater =>
        cases firstArguments with
        | symbol firstDerivation firstDone =>
        cases firstDone
        cases firstDerivation.typeArguments_rest secondArguments
        exact firstLater.clash (secondLater.append keywordLater) (by decide) (by decide)
          (by decide)
  | messageKeyword secondItems =>
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := eventual_agree firstWhole
        (.optionalAbsent (secondItems.append body)) (by decide) (by decide) (by decide)
        (by decide)
      exact firstAfter.clash secondAfter (by decide) (by decide) (by decide)

section Inversions

variable {table : Nonterminal → PegExpression}

/-- A nonterminal's success is its node's, at the depth it was asked
at. -/
theorem Evaluates.node_success {nonterminal : Nonterminal} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates table tokens dialect (.nonterminal nonterminal) input depth
      (.success children rest newDepth)) :
    ∃ tree, EvaluatesNode table tokens dialect nonterminal input depth (.success tree rest) ∧
      children = [tree] ∧ newDepth = depth := by
  obtain ⟨node, evaluatedNode, lifted⟩ := evaluated.nonterminal_inverse
  cases node with
  | success tree nodeRest =>
    simp only [NodeResult.lift, Result.success.injEq] at lifted
    obtain ⟨rfl, rfl, rfl⟩ := lifted
    exact ⟨_, evaluatedNode, rfl, rfl⟩
  | failure => simp [NodeResult.lift] at lifted
  | thrown => simp [NodeResult.lift] at lifted

/-- An optional nonterminal's success leaves the depth it was asked at. -/
theorem Evaluates.optional_nonterminal_depth {nonterminal : Nonterminal} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates table tokens dialect (.optional (.nonterminal nonterminal)) input depth
      (.success children rest newDepth)) : newDepth = depth := by
  rcases evaluated.optional_success rfl with inner | ⟨_, _, _, same⟩
  · obtain ⟨_, _, _, same⟩ := inner.node_success
    exact same
  · exact same

/-- A terminal's success is its read. -/
theorem Evaluates.terminal_read {terminal : Terminal} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates table tokens dialect (.terminal terminal) input depth
      (.success children rest newDepth)) :
    ∃ token, readAt dialect tokens terminal input = some (token, rest) ∧ children = [.leaf token] ∧
      newDepth = depth := by
  cases evaluated with
  | terminal read => exact ⟨_, read, rfl, rfl⟩

end Inversions

/-- The class body or mixin applications' first shapes, as the PEG's
choice between them. -/
@[reducible] def bodyOrMixinsExpression : PegExpression :=
  .choice [.nonterminal .classBody, .nonterminal .mixinApplications]

/-- Where the second alternative's unary messages end before a class
body or mixin applications, an inheritance clause's optional message
ends: none of them, or exactly one (`unaries_against_message`). -/
theorem message_tail {start final : Position} {depth finalDepth : Nat}
    {accumulated starChildren : List DerivationTree} {after : List GrammarToken}
    {readingChildren : DerivationForest} (three : dialect = .newspeak3)
    (star : EvaluatesStar (grammarTable dialect) tokens dialect (.nonterminal .unaryMessage) start
      depth accumulated (.success starChildren final finalDepth))
    (bodyHas : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      bodyOrMixinsExpression).mayNotFail.has (headShape (final.input tokens)) = true)
    (reading : DerivesItems dialect [.optional [.rule .message], .bodyOrMixins]
      (start.input tokens) after readingChildren) :
    ∃ children messageDepth, Evaluates (grammarTable dialect) tokens dialect
      (.optional (.nonterminal .message)) start depth (.success children final messageDepth) := by
  subst three
  cases star with
  | fails _ =>
    exact ⟨_, _, .optional (Evaluates.fails_at_head .newspeak3 _ _ _
      (has_false_of_apart bodyHas (by decide)))⟩
  | unconsumed first _ =>
    exact (heads_disjoint first.success_has bodyHas (by decide)).elim
  | more first _ again =>
    cases again with
    | fails _ =>
      -- The one unary message is the clause's, which no `<-:` begins: a
      -- `<-:` begins neither the clause's message nor what follows it.
      obtain ⟨_, unaryNode, rfl, rfl⟩ := first.node_success
      obtain ⟨unaryAlternative, _, _, _, _, unaryFound, unaryEvaluated, rfl, _⟩ :=
        EvaluatesAlternatives.success_alternative unaryNode rfl
      rcases unaryAlternative with _ | unaryAlternative
      case succ => simp [grammarTable, PegExpression.alternativesOf] at unaryFound
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
        Option.some.injEq] at unaryFound
      subst unaryFound
      obtain ⟨_, _, _, eventualEvaluated, afterEventual⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success unaryEvaluated) rfl
      rcases eventualEvaluated.optional_success rfl with present | ⟨_, rfl, rfl, rfl⟩
      · exact (heads_disjoint present.success_has (reading.head_has (by decide))
          (by decide)).elim
      exact ⟨_, _, .optional (.nonterminal (.succeeded (alternative := 0)
        rfl (Evaluates.sequence afterEventual)))⟩
    | unconsumed second _ =>
      exact (heads_disjoint second.success_has bodyHas (by decide)).elim
    | more second _ _ =>
      exact (unaries_against_message rfl (first.derives (second.derives .done)) reading).elim


/-- A terminal that never splits reads the first token and leaves the
input after it. -/
theorem readAt_input {terminal : Terminal} {position rest : Position} {token : GrammarToken}
    (whole : ∀ token, terminal.split dialect token = none)
    (read : readAt dialect tokens terminal position = some (token, rest)) :
    position.input tokens = token :: rest.input tokens ∧ terminal.accepts token = true := by
  unfold readAt at read
  cases found : position.next tokens with
  | none =>
    rw [found] at read
    cases read
  | some next =>
    obtain ⟨first, after⟩ := next
    rw [found] at read
    simp only [whole] at read
    split at read
    · simp only [Option.some.injEq, Prod.mk.injEq] at read
      obtain ⟨rfl, rfl⟩ := read
      exact ⟨Position.next_input found, by assumption⟩
    · cases read

/-- Two terminals that never split read a token the second accepts
alike. -/
theorem readAt_other {firstTerminal secondTerminal : Terminal} {position rest : Position}
    {token : GrammarToken} (firstWhole : ∀ token, firstTerminal.split dialect token = none)
    (secondWhole : ∀ token, secondTerminal.split dialect token = none)
    (read : readAt dialect tokens firstTerminal position = some (token, rest))
    (accepted : secondTerminal.accepts token = true) :
    readAt dialect tokens secondTerminal position = some (token, rest) := by
  unfold readAt at read ⊢
  cases found : position.next tokens with
  | none =>
    rw [found] at read
    cases read
  | some next =>
    obtain ⟨first, after⟩ := next
    rw [found] at read
    simp only [firstWhole, secondWhole] at read ⊢
    split at read
    · simp only [Option.some.injEq, Prod.mk.injEq] at read
      obtain ⟨rfl, rfl⟩ := read
      simp [accepted]
    · cases read

/-- A repetition's success derives its erased items, followed by
whatever derives from where it ends. -/
theorem EvaluatesStar.derives {inner : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {accumulated children : List DerivationTree} {later : List Item}
    {final : List GrammarToken} {tail : DerivationForest}
    (evaluated : EvaluatesStar (grammarTable dialect) tokens dialect inner input depth accumulated
      (.success children rest newDepth))
    (after : DerivesItems dialect later (rest.input tokens) final tail) :
    ∃ forest, DerivesItems dialect (.many inner.items :: later) (input.input tokens) final
      forest := by
  obtain ⟨_, _, derived⟩ := evaluated.items_derive (calls_derive
      (question := fun _ _ _ => True) ((children.map DerivationTree.walkWeight).sum + 1)) rfl
    (fun _ _ _ _ => trivial) (fun _ member => Nat.lt_succ_of_le (walkWeight_le_sum member)) after
  exact ⟨_, derived⟩

/-- The inheritance clause's first alternative, a prefix before its
name, as the PEG table writes it. -/
@[reducible] def prefixedClause : PegExpression :=
  .sequence [.rule .inheritancePrefix, .throwing (.terminal .name) .inheritanceClause,
    .optional (.rule .typeArguments), .optional (.rule .message)]

/-- The three words an inheritance clause's prefix begins with. -/
@[reducible] def prefixWords : PegExpression :=
  .choice [.word "outer", .word "self", .word "super"]

/-- The inheritance clause the first alternative reads where the second
read a name with its type arguments as the binary message's primary,
followed by unary messages before a class body or mixin applications. -/
theorem plain_built {clauseStart afterName afterArguments final bodyRest : Position}
    {depth argumentsDepth finalDepth bodyDepth bodyNewDepth : Nat} {name : GrammarToken}
    {argumentsChildren starChildren bodyChildren : List DerivationTree}
    {after : List GrammarToken} {readingChildren : DerivationForest} (three : dialect = .newspeak3)
    (prefixedFails : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      prefixedClause).mayNotFail.has (headShape (clauseStart.input tokens)) = false)
    (wordsFail : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      prefixWords).mayNotFail.has (headShape (clauseStart.input tokens)) = false)
    (nameRead : readAt dialect tokens .name clauseStart = some (name, afterName))
    (arguments : Evaluates (grammarTable dialect) tokens dialect (.optional (.rule .typeArguments))
      afterName depth (.success argumentsChildren afterArguments argumentsDepth))
    (star : Evaluates (grammarTable dialect) tokens dialect (.star (.rule .unaryMessage))
      afterArguments depth (.success starChildren final finalDepth))
    (body : Evaluates (grammarTable dialect) tokens dialect bodyOrMixinsExpression final bodyDepth
      (.success bodyChildren bodyRest bodyNewDepth))
    (reading : DerivesItems dialect [.optional [.rule .typeArguments], .optional [.rule .message],
      .bodyOrMixins] (afterName.input tokens) after readingChildren) :
    ∃ children, Evaluates (grammarTable dialect) tokens dialect (.nonterminal .inheritanceClause)
      clauseStart depth (.success children final depth) := by
  have sameDepth := arguments.optional_nonterminal_depth
  subst sameDepth
  cases star with
  | star repeated =>
  obtain ⟨_, follows⟩ := repeated.derives (body.derives .done)
  obtain ⟨_, tail⟩ := optionalTypeArguments_rest reading (arguments.derives .done) follows
    (by decide) (by decide) (by decide) (by decide)
  obtain ⟨_, _, message⟩ := message_tail three repeated body.success_has tail
  exact ⟨_, .nonterminal (.next (alternative := 0) rfl
    (Evaluates.fails_at_head dialect _ _ _ prefixedFails) rfl rfl
    (.succeeded (alternative := 1) rfl (.sequence (.cons
      (.notFollowedBy (Evaluates.fails_at_head dialect prefixWords _ _ wordsFail))
      (.cons (.terminal nameRead) (.cons arguments (.cons message .nil)))))))⟩

/-- The inheritance clause the first alternative reads where the second
read a prefix as the binary message's primary and the clause's name as
its first unary message, then unary messages before a class body or
mixin applications. -/
theorem prefixed_built {clauseStart afterPrefix final bodyRest : Position}
    {depth prefixDepth finalDepth bodyDepth bodyNewDepth : Nat}
    {prefixChildren starChildren bodyChildren : List DerivationTree}
    {after : List GrammarToken} {readingChildren : DerivationForest} (three : dialect = .newspeak3)
    (prefixEvaluated : Evaluates (grammarTable dialect) tokens dialect (.rule .inheritancePrefix)
      clauseStart depth (.success prefixChildren afterPrefix prefixDepth))
    (star : Evaluates (grammarTable dialect) tokens dialect (.star (.rule .unaryMessage))
      afterPrefix depth (.success starChildren final finalDepth))
    (body : Evaluates (grammarTable dialect) tokens dialect bodyOrMixinsExpression final bodyDepth
      (.success bodyChildren bodyRest bodyNewDepth))
    (reading : DerivesItems dialect [.terminal .name, .optional [.rule .typeArguments],
      .optional [.rule .message], .bodyOrMixins] (afterPrefix.input tokens) after
      readingChildren) :
    ∃ children, Evaluates (grammarTable dialect) tokens dialect (.nonterminal .inheritanceClause)
      clauseStart depth (.success children final depth) := by
  obtain ⟨_, _, _, sameDepth⟩ := prefixEvaluated.node_success
  subst sameDepth
  obtain ⟨_, _, _, placed, named, readingTail⟩ := reading.after_whole rfl
  have nameHas := terminalStarts_of_accepts named
  cases star with
  | star repeated =>
  cases repeated with
  | fails _
  | unconsumed _ _ =>
    have bodyHas := body.success_has
    rw [placed] at bodyHas
    exact (heads_disjoint nameHas bodyHas (by cases dialect <;> decide)).elim
  | more first _ again =>
  obtain ⟨_, node, _, rfl⟩ := first.node_success
  obtain ⟨alternative, _, _, _, _, found, evaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative node rfl
  rcases alternative with _ | alternative
  case succ => simp [grammarTable, PegExpression.alternativesOf] at found
  simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
    Option.some.injEq] at found
  subst found
  obtain ⟨_, eventualRest, _, eventual, afterEventual⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  rcases eventual.optional_success rfl with present | ⟨_, rfl, rfl, rfl⟩
  · have presentHas := present.success_has
    rw [placed] at presentHas
    exact (heads_disjoint nameHas presentHas (by cases dialect <;> decide)).elim
  obtain ⟨_, _, _, nameEvaluated, afterName⟩ := EvaluatesSequence.cons_success afterEventual rfl
  obtain ⟨_, nameRead, rfl, rfl⟩ := nameEvaluated.terminal_read
  obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterName rfl
  obtain ⟨_, _, _, colon, afterColon⟩ := EvaluatesSequence.cons_success afterArguments rfl
  obtain ⟨_, rfl, rfl⟩ := Evaluates.notFollowedBy_success colon rfl
  cases afterColon
  have sameDepth := arguments.optional_nonterminal_depth
  subst sameDepth
  obtain ⟨placedAgain, _⟩ := readAt_input (fun _ => rfl) nameRead
  rw [placed] at placedAgain
  cases placedAgain
  obtain ⟨_, follows⟩ := again.derives (body.derives .done)
  obtain ⟨_, tail⟩ := optionalTypeArguments_rest readingTail (arguments.derives .done) follows
    (by decide) (by decide) (by decide) (by decide)
  obtain ⟨_, _, message⟩ := message_tail three again body.success_has tail
  exact ⟨_, .nonterminal (.succeeded (alternative := 0) rfl (.sequence (.cons prefixEvaluated
    (.cons (.throwing (.terminal nameRead)) (.cons arguments (.cons message .nil))))))⟩

/-- Optional type arguments before a name read nothing. -/
theorem optionalTypeArguments_absent {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree} {name : GrammarToken} {later : List GrammarToken}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.optional (.rule .typeArguments))
      input depth (.success children rest newDepth))
    (placed : input.input tokens = name :: later) (named : Terminal.name.accepts name = true) :
    rest = input := by
  rcases evaluated.optional_success rfl with present | ⟨_, _, same, _⟩
  · have presentHas := present.success_has
    rw [placed] at presentHas
    exact (heads_disjoint (terminalStarts_of_accepts named) presentHas
      (by cases dialect <;> decide)).elim
  · exact same

/-- `true`, `false` or `nil` read as a literal is a name read. -/
theorem literalWord_read {input rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect
      (.choice [.word "true", .word "false", .word "nil"]) input depth
      (.success children rest newDepth)) :
    (∃ token, readAt dialect tokens .name input = some (token, rest)) ∧ newDepth = depth := by
  have toName := fun {text : String} {token : GrammarToken}
      (read : readAt dialect tokens (.word text) input = some (token, rest)) =>
    readAt_other (secondTerminal := .name) (fun _ => rfl) (fun _ => rfl) read (by
      have accepted := (readAt_input (fun _ => rfl) read).2
      simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq]
        at accepted
      simp [Terminal.accepts, TokenCondition.isName, accepted.1])
  cases evaluated with
  | choice chosen =>
  rcases chosen.cons_success rfl with first | ⟨_, chosen⟩
  · obtain ⟨_, read, _, same⟩ := first.terminal_read
    exact ⟨⟨_, toName read⟩, same⟩
  rcases chosen.cons_success rfl with second | ⟨_, chosen⟩
  · obtain ⟨_, read, _, same⟩ := second.terminal_read
    exact ⟨⟨_, toName read⟩, same⟩
  rcases chosen.cons_success rfl with third | ⟨_, chosen⟩
  · obtain ⟨_, read, _, same⟩ := third.terminal_read
    exact ⟨⟨_, toName read⟩, same⟩
  cases chosen

/-- The inheritance clause's prefix alternatives, as the PEG table
writes them. -/
@[reducible] def outerPrefix : PegExpression :=
  .sequence [.word "outer", .throwing (.terminal .name) .inheritanceClause]

/-- Where the second alternative read the binary message's primary and
its unary messages before a class body or mixin applications, and the
reading through the first derives an inheritance clause there, the
first alternative reads that inheritance clause up to the same
position: the primary is a name, a literal word, `self`, `super` or an
`outer` send, each a clause's name or prefix, the unary messages its
name and message (`plain_built`, `prefixed_built`); every other primary
cannot begin an inheritance clause. -/
theorem inheritanceClause_built {clauseStart primaryRest final bodyRest : Position}
    {depth primaryDepth finalDepth bodyDepth bodyNewDepth : Nat}
    {primaryChildren starChildren bodyChildren : List DerivationTree}
    {after : List GrammarToken} {readingChildren : DerivationForest} (three : dialect = .newspeak3)
    (primary : Evaluates (grammarTable dialect) tokens dialect (.rule .primary) clauseStart depth
      (.success primaryChildren primaryRest primaryDepth))
    (star : Evaluates (grammarTable dialect) tokens dialect (.star (.rule .unaryMessage))
      primaryRest primaryDepth (.success starChildren final finalDepth))
    (body : Evaluates (grammarTable dialect) tokens dialect bodyOrMixinsExpression final bodyDepth
      (.success bodyChildren bodyRest bodyNewDepth))
    (reading : DerivesItems dialect [.rule .inheritanceClause, .bodyOrMixins]
      (clauseStart.input tokens) after readingChildren) :
    ∃ children, Evaluates (grammarTable dialect) tokens dialect (.nonterminal .inheritanceClause)
      clauseStart depth (.success children final depth) := by
  subst three
  obtain ⟨_, node, _, rfl⟩ := primary.node_success
  obtain ⟨alternative, _, _, _, _, found, evaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative node rfl
  have clauseHas := reading.head_has (by decide)
  cases reading with
  | symbol clause bodyAfter =>
  rcases alternative with _ | _ | _ | _ | _ | _ | _ | alternative <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
      List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq] at found <;>
    subst found
  · -- a name and its type arguments
    obtain ⟨_, inner⟩ := evaluated.level_success rfl
    have primaryHas := inner.success_has
    obtain ⟨_, _, _, nameEvaluated, afterName⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    obtain ⟨_, nameRead, rfl, rfl⟩ := nameEvaluated.terminal_read
    obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterName rfl
    cases afterArguments
    obtain ⟨_, shallowArguments⟩ := optionalTypeArguments_shallower arguments
    obtain ⟨placedName, accepted⟩ := readAt_input (fun _ => rfl) nameRead
    cases clause with
    | inheritanceClausePrefixed items =>
      exact (heads_disjoint (items.head_has (by decide)) primaryHas
        (by decide)).elim
    | inheritanceClausePlain items _ =>
      obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
      rw [placedName] at same
      cases same
      exact plain_built rfl (has_false_of_apart primaryHas (by decide))
        (has_false_of_apart primaryHas (by decide))
        (readAt_other (fun _ => rfl) (fun _ => rfl) nameRead (by
          simp only [Terminal.accepts, TokenCondition.isNameButNotReserved, Bool.and_eq_true]
            at accepted
          exact accepted.1)) shallowArguments star body (tail.append bodyAfter)
  · -- `self` and its type arguments
    obtain ⟨_, inner⟩ := evaluated.level_success rfl
    have primaryHas := inner.success_has
    obtain ⟨_, _, _, selfEvaluated, afterSelf⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    obtain ⟨_, selfRead, rfl, rfl⟩ := selfEvaluated.terminal_read
    obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterSelf rfl
    cases afterArguments
    obtain ⟨placedSelf, accepted⟩ := readAt_input (fun _ => rfl) selfRead
    cases clause with
    | inheritanceClausePlain _ noPrefix =>
      rw [placedSelf] at noPrefix
      simp only [Terminal.accepts] at accepted
      simp [beginsWithInheritancePrefix, accepted] at noPrefix
    | inheritanceClausePrefixed items =>
    cases items with
    | symbol prefixDerivation prefixLater =>
    cases prefixDerivation with
    | inheritancePrefixOuter prefixItems | inheritancePrefixSuper prefixItems =>
      exact (heads_disjoint (prefixItems.head_has (by decide)) primaryHas
        (by decide)).elim
    | inheritancePrefixSelf prefixItems =>
    obtain ⟨_, _, _, same, _, prefixDone⟩ := prefixItems.after_whole rfl
    rw [placedSelf] at same
    cases same
    cases prefixDone
    obtain ⟨_, _, _, placedName, named, _⟩ := prefixLater.after_whole rfl
    cases optionalTypeArguments_absent arguments placedName named
    exact prefixed_built rfl (.nonterminal (.next (alternative := 0) rfl
        (Evaluates.fails_at_head .newspeak3 outerPrefix _ _
          (has_false_of_apart primaryHas (by decide))) rfl rfl
        (.succeeded (alternative := 1) rfl (.terminal selfRead))))
      star body (prefixLater.append bodyAfter)
  · -- a literal
    obtain ⟨_, inner⟩ := evaluated.level_success rfl
    obtain ⟨_, literalNode, _, _⟩ := inner.node_success
    obtain ⟨literalAlternative, _, _, _, _, literalFound, literalEvaluated, _, _⟩ :=
      EvaluatesAlternatives.success_alternative literalNode rfl
    have literalHas := literalEvaluated.success_has
    rcases literalAlternative with _ | _ | _ | _ | _ | _ | literalAlternative <;>
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
        List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq]
        at literalFound <;>
      subst literalFound
    iterate 5
      · exact (heads_disjoint clauseHas literalHas (by decide)).elim
    obtain ⟨_, _, _, wordEvaluated, afterWord⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success literalEvaluated) rfl
    obtain ⟨⟨_, nameRead⟩, rfl⟩ := literalWord_read wordEvaluated
    obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterWord rfl
    cases afterArguments
    obtain ⟨_, shallowArguments⟩ := optionalTypeArguments_shallower arguments
    obtain ⟨placedName, _⟩ := readAt_input (fun _ => rfl) nameRead
    cases clause with
    | inheritanceClausePrefixed items =>
      exact (heads_disjoint (items.head_has (by decide)) literalHas
        (by decide)).elim
    | inheritanceClausePlain items _ =>
      obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
      rw [placedName] at same
      cases same
      exact plain_built rfl (has_false_of_apart literalHas (by decide))
        (has_false_of_apart literalHas (by decide)) nameRead shallowArguments
        star body (tail.append bodyAfter)
  · obtain ⟨_, inner⟩ := evaluated.level_success rfl
    exact (heads_disjoint clauseHas inner.success_has (by decide)).elim
  · obtain ⟨_, inner⟩ := evaluated.level_success rfl
    exact (heads_disjoint clauseHas inner.success_has (by decide)).elim
  · -- `super` and its type arguments, followed by a message
    obtain ⟨_, _, _, level, afterLevel⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨_, _, _, follows, afterFollows⟩ := EvaluatesSequence.cons_success afterLevel rfl
    obtain ⟨_, rfl, rfl⟩ := Evaluates.followedBy_success_depth (follows.throwing_success rfl) rfl
    cases afterFollows
    obtain ⟨_, inner⟩ := level.level_success rfl
    have levelHas := inner.success_has
    obtain ⟨_, _, _, superEvaluated, afterSuper⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    obtain ⟨_, superRead, rfl, rfl⟩ := superEvaluated.terminal_read
    obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterSuper rfl
    cases afterArguments
    obtain ⟨placedSuper, accepted⟩ := readAt_input (fun _ => rfl) superRead
    cases clause with
    | inheritanceClausePlain _ noPrefix =>
      rw [placedSuper] at noPrefix
      simp only [Terminal.accepts] at accepted
      simp [beginsWithInheritancePrefix, accepted] at noPrefix
    | inheritanceClausePrefixed items =>
    cases items with
    | symbol prefixDerivation prefixLater =>
    cases prefixDerivation with
    | inheritancePrefixOuter prefixItems | inheritancePrefixSelf prefixItems =>
      exact (heads_disjoint (prefixItems.head_has (by decide)) levelHas
        (by decide)).elim
    | inheritancePrefixSuper prefixItems =>
    obtain ⟨_, _, _, same, _, prefixDone⟩ := prefixItems.after_whole rfl
    rw [placedSuper] at same
    cases same
    cases prefixDone
    obtain ⟨_, _, _, placedName, named, _⟩ := prefixLater.after_whole rfl
    cases optionalTypeArguments_absent arguments placedName named
    exact prefixed_built rfl (.nonterminal (.next (alternative := 0) rfl
        (Evaluates.fails_at_head .newspeak3 outerPrefix _ _
          (has_false_of_apart levelHas (by decide))) rfl rfl
        (.next (alternative := 1) rfl
          (Evaluates.fails_at_head .newspeak3 (.word "self") _ _
            (has_false_of_apart levelHas (by decide))) rfl rfl
          (.succeeded (alternative := 2) rfl (.terminal superRead)))))
      star body (prefixLater.append bodyAfter)
  · -- an `outer` send
    obtain ⟨_, outerNode, _, _⟩ := evaluated.node_success
    obtain ⟨outerAlternative, _, _, _, _, outerFound, outerEvaluated, _, _⟩ :=
      EvaluatesAlternatives.success_alternative outerNode rfl
    rcases outerAlternative with _ | outerAlternative
    case succ => simp [grammarTable, PegExpression.alternativesOf] at outerFound
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at outerFound
    subst outerFound
    obtain ⟨_, _, _, level, afterLevel⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success outerEvaluated) rfl
    obtain ⟨_, _, _, nameEvaluated, afterName⟩ := EvaluatesSequence.cons_success afterLevel rfl
    obtain ⟨_, _, _, arguments, afterArguments⟩ := EvaluatesSequence.cons_success afterName rfl
    cases afterArguments
    obtain ⟨_, nameRead, rfl, rfl⟩ := (nameEvaluated.throwing_success rfl).terminal_read
    obtain ⟨_, inner⟩ := level.level_success rfl
    have primaryHas := inner.success_has
    obtain ⟨_, _, _, outerEvaluatedWord, afterOuter⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success inner) rfl
    obtain ⟨_, outerRead, rfl, rfl⟩ := outerEvaluatedWord.terminal_read
    obtain ⟨_, _, _, outerArguments, afterOuterArguments⟩ :=
      EvaluatesSequence.cons_success afterOuter rfl
    cases afterOuterArguments
    obtain ⟨placedOuter, accepted⟩ := readAt_input (fun _ => rfl) outerRead
    cases clause with
    | inheritanceClausePlain _ noPrefix =>
      rw [placedOuter] at noPrefix
      simp only [Terminal.accepts] at accepted
      simp [beginsWithInheritancePrefix, accepted] at noPrefix
    | inheritanceClausePrefixed items =>
    cases items with
    | symbol prefixDerivation prefixLater =>
    cases prefixDerivation with
    | inheritancePrefixSelf prefixItems | inheritancePrefixSuper prefixItems =>
      exact (heads_disjoint (prefixItems.head_has (by decide)) primaryHas
        (by decide)).elim
    | inheritancePrefixOuter prefixItems =>
    obtain ⟨_, _, _, same, _, prefixTail⟩ := prefixItems.after_whole rfl
    rw [placedOuter] at same
    cases same
    obtain ⟨_, _, _, placedFirstName, firstNamed, prefixDone⟩ := prefixTail.after_whole rfl
    cases prefixDone
    cases optionalTypeArguments_absent outerArguments placedFirstName firstNamed
    obtain ⟨placedName, _⟩ := readAt_input (fun _ => rfl) nameRead
    rw [placedFirstName] at placedName
    cases placedName
    obtain ⟨_, _, _, placedSecondName, secondNamed, _⟩ := prefixLater.after_whole rfl
    cases optionalTypeArguments_absent arguments placedSecondName secondNamed
    exact prefixed_built rfl (.nonterminal (.succeeded (alternative := 0) rfl
        (.sequence (.cons (.terminal outerRead) (.cons (.throwing (.terminal nameRead)) .nil)))))
      star body (prefixLater.append bodyAfter)

/-- An `=` token's shape. -/
theorem equals_has {equalsToken : GrammarToken} {later : List GrammarToken}
    (equals : (Terminal.kind .equals).accepts equalsToken = true) :
    (2 ^ 42 : ShapeSet).has (headShape (equalsToken :: later)) = true :=
  terminalStarts_of_accepts equals

/-- The class-side lemma: where the PEG took a class declaration's
second alternative, no reading through the first is followed by `:`.
The reading's factory pattern is then `=` and a parameter, and its
class body an inheritance clause with a class body or mixin
applications (`secondBody_against_factoryTail`); the second
alternative read that parameter as its superclass's name, `=` as a
binary message's operator and the inheritance clause as the message's
primary and unary messages (`inheritanceClause_built`) -- so the first
alternative succeeds there too, and the PEG would have taken it. No
depth is assumed: where the binary message's primary would throw the
nesting limit, the second alternative does not succeed. -/
-- spec: syntax.class-declaration
-- spec: syntax.peg
theorem classSide_excluded {position : Position} {depth : Nat} {after : List GrammarToken}
    {children : DerivationForest}
    (taken : SecondTaken dialect tokens .classDeclaration position depth)
    (reading : Derives dialect .classDeclaration (position.input tokens) after
      (.node .classDeclaration 0 children))
    (colon : headShape after = 39) : False := by
  obtain ⟨first, second, result, _, _, _, firstFound, firstEvaluated, failed, secondFound,
    secondEvaluated⟩ := taken
  -- Only Newspeak3's class declaration has a second alternative.
  have three : dialect = .newspeak3 := by
    cases dialect
    · rfl
    · simp [grammarTable, PegExpression.alternativesOf] at secondFound
  have table : grammarTable dialect .classDeclaration = grammarTable .newspeak3 .classDeclaration :=
    by rw [three]
  rw [table] at firstFound secondFound
  simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
    List.getElem?_cons_zero, Option.some.injEq] at firstFound secondFound
  subst firstFound secondFound
  -- the second alternative, item by item
  obtain ⟨_, _, _, modifierEvaluated, afterModifier⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success secondEvaluated) rfl
  obtain ⟨_, _, _, classEvaluated, afterClass⟩ := EvaluatesSequence.cons_success afterModifier rfl
  obtain ⟨_, _, _, nameEvaluated, afterName⟩ := EvaluatesSequence.cons_success afterClass rfl
  obtain ⟨_, factoryStart, factoryDepth, parametersEvaluated, afterParameters⟩ :=
    EvaluatesSequence.cons_success afterName rfl
  obtain ⟨_, _, _, equalsEvaluated, afterEquals⟩ :=
    EvaluatesSequence.cons_success afterParameters rfl
  obtain ⟨_, _, _, bodyEvaluated, afterBody⟩ := EvaluatesSequence.cons_success afterEquals rfl
  cases afterBody
  obtain ⟨equalsToken, equalsRead, rfl, rfl⟩ := (equalsEvaluated.throwing_success rfl).terminal_read
  obtain ⟨placedEquals, equalsAccepted⟩ := readAt_input (fun _ => rfl) equalsRead
  -- the reading's prefix ends where the second alternative's `=` stands
  subst three
  cases reading with
  | classDeclarationWithFactory items =>
  have prefixDerived := modifierEvaluated.derives (classEvaluated.derives
    (nameEvaluated.derives (parametersEvaluated.derives .done)))
  obtain ⟨_, factory⟩ := prefix_agree items prefixDerived (by
    rw [placedEquals]
    simp only [Terminal.accepts, beq_iff_eq] at equalsAccepted
    simp [headShape, shapeOf, equalsAccepted, otherShape])
  rw [placedEquals] at factory
  obtain ⟨parameterName, _, _, placedParameter, named, tail⟩ :=
    factoryAndBody_at_equals (equals_has equalsAccepted) factory
  -- the second alternative's body
  obtain ⟨_, bodyNode, _, rfl⟩ := (bodyEvaluated.throwing_success rfl).node_success
  have bodyDerived := evaluatesNode_derives bodyNode
  rw [placedParameter] at bodyDerived
  obtain ⟨secondEquals, clause, _, _, _, placedClause, secondEqualsKind, clauseDerived,
    clauseBody⟩ := secondBody_against_factoryTail rfl named bodyDerived tail colon
  have secondEqualsHas : (2 ^ 42 : ShapeSet).has (headShape (secondEquals :: clause)) = true :=
    equals_has (by simp [Terminal.accepts, secondEqualsKind])
  obtain ⟨bodyAlternative, _, _, _, _, bodyFound, bodyAlternativeEvaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative bodyNode rfl
  rcases bodyAlternative with _ | _ | bodyAlternative <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
      List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq] at bodyFound <;>
    subst bodyFound
  · have bodyHas := bodyAlternativeEvaluated.success_has
    rw [placedParameter] at bodyHas
    exact heads_disjoint (terminalStarts_of_accepts named) bodyHas (by decide)
  obtain ⟨_, clauseEnd, _, clauseEvaluated, afterClause⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success bodyAlternativeEvaluated) rfl
  obtain ⟨_, _, _, mixinsEvaluated, afterMixins⟩ := EvaluatesSequence.cons_success afterClause rfl
  cases afterMixins
  obtain ⟨_, clauseNode, _, rfl⟩ := clauseEvaluated.node_success
  obtain ⟨clauseAlternative, _, _, _, _, clauseFound, clauseAlternativeEvaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative clauseNode rfl
  rcases clauseAlternative with _ | _ | clauseAlternative <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
      List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq]
      at clauseFound <;>
    subst clauseFound
  · -- a prefix would need a name where the second `=` stands
    obtain ⟨_, prefixed⟩ : ∃ forest, DerivesItems .newspeak3 [.rule .inheritancePrefix,
        .terminal .name, .optional [.rule .typeArguments], .optional [.rule .message]] _ _ forest :=
      ⟨_, clauseAlternativeEvaluated.derives .done⟩
    rw [placedParameter, placedClause] at prefixed
    cases prefixed with
    | symbol prefixDerivation prefixLater =>
    cases prefixDerivation with
    | inheritancePrefixOuter prefixItems =>
      obtain ⟨_, _, _, same, _, prefixTail⟩ := prefixItems.after_whole rfl
      cases same
      obtain ⟨_, _, _, same, nameAccepted, _⟩ := prefixTail.after_whole rfl
      cases same
      simp [Terminal.accepts, TokenCondition.isName, secondEqualsKind] at nameAccepted
    | inheritancePrefixSelf prefixItems | inheritancePrefixSuper prefixItems =>
      obtain ⟨_, _, _, same, _, prefixDone⟩ := prefixItems.after_whole rfl
      cases same
      cases prefixDone
      obtain ⟨_, _, _, same, nameAccepted, _⟩ := prefixLater.after_whole rfl
      cases same
      simp [Terminal.accepts, TokenCondition.isName, secondEqualsKind] at nameAccepted
  -- the clause without a prefix: its name, then the binary message `=`
  obtain ⟨_, _, _, wordsEvaluated, afterWords⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success clauseAlternativeEvaluated) rfl
  obtain ⟨_, rfl, rfl⟩ := Evaluates.notFollowedBy_success_depth wordsEvaluated rfl
  obtain ⟨_, messageStart, _, clauseNameEvaluated, afterClauseName⟩ :=
    EvaluatesSequence.cons_success afterWords rfl
  obtain ⟨_, clauseNameRead, rfl, rfl⟩ := clauseNameEvaluated.terminal_read
  obtain ⟨placedClauseName, _⟩ := readAt_input (fun _ => rfl) clauseNameRead
  rw [placedParameter] at placedClauseName
  simp only [List.cons.injEq] at placedClauseName
  obtain ⟨rfl, rfl⟩ := placedClauseName
  have placedMessage := placedClause
  have messageEqualsHas : (2 ^ 42 : ShapeSet).has (headShape (messageStart.input tokens)) = true := by
    rw [placedMessage]
    exact secondEqualsHas
  obtain ⟨_, _, _, argumentsEvaluated, afterArguments⟩ :=
    EvaluatesSequence.cons_success afterClauseName rfl
  rcases argumentsEvaluated.optional_success rfl with present | ⟨_, rfl, rfl, rfl⟩
  · have presentHas := present.success_has
    rw [placedMessage] at presentHas
    exact heads_disjoint secondEqualsHas presentHas (by decide)
  obtain ⟨_, _, _, messageEvaluated, afterMessage⟩ :=
    EvaluatesSequence.cons_success afterArguments rfl
  cases afterMessage
  have mixins := mixinsEvaluated.throwing_success rfl
  rcases messageEvaluated.optional_success rfl with present | ⟨_, rfl, rfl, rfl⟩
  rotate_left
  · have mixinsHas := mixins.success_has
    rw [placedMessage] at mixinsHas
    exact heads_disjoint secondEqualsHas mixinsHas (by decide)
  obtain ⟨_, messageNode, _, rfl⟩ := present.node_success
  obtain ⟨messageAlternative, _, _, _, _, messageFound, messageAlternativeEvaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative messageNode rfl
  have messageHas := messageAlternativeEvaluated.success_has
  rw [placedMessage] at messageHas
  rcases messageAlternative with _ | _ | _ | _ | messageAlternative <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
      List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq]
      at messageFound <;>
    subst messageFound
  · exact heads_disjoint secondEqualsHas messageHas (by decide)
  rotate_left
  iterate 2
    · exact heads_disjoint secondEqualsHas messageHas (by decide)
  obtain ⟨_, primaryStart, _, operatorEvaluated, afterOperator⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success messageAlternativeEvaluated) rfl
  obtain ⟨_, _, _, primaryEvaluated, afterPrimary⟩ :=
    EvaluatesSequence.cons_success afterOperator rfl
  obtain ⟨_, _, _, starEvaluated, afterStar⟩ := EvaluatesSequence.cons_success afterPrimary rfl
  cases afterStar
  -- the operator is the `=` read
  obtain ⟨_, operatorNode, _, rfl⟩ := operatorEvaluated.node_success
  obtain ⟨operatorAlternative, _, _, _, _, operatorFound, operatorAlternativeEvaluated, _, _⟩ :=
    EvaluatesAlternatives.success_alternative operatorNode rfl
  have operatorHas := operatorAlternativeEvaluated.success_has
  rw [placedMessage] at operatorHas
  rcases operatorAlternative with _ | _ | _ | _ | _ | _ | operatorAlternative <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_succ,
      List.getElem?_cons_zero, Option.some.injEq, List.getElem?_nil, reduceCtorEq]
      at operatorFound <;>
    subst operatorFound
  · exact heads_disjoint secondEqualsHas operatorHas (by decide)
  rotate_left
  iterate 4
    · exact heads_disjoint secondEqualsHas operatorHas (by decide)
  obtain ⟨_, secondEqualsRead, rfl, rfl⟩ := operatorAlternativeEvaluated.terminal_read
  obtain ⟨placedPrimary, _⟩ := readAt_input (fun _ => rfl) secondEqualsRead
  rw [placedMessage] at placedPrimary
  cases placedPrimary
  -- the first alternative succeeds
  have equalsAt : (2 ^ 42 : ShapeSet).has (headShape (factoryStart.input tokens)) = true := by
    rw [placedEquals]
    exact equals_has equalsAccepted
  have clauseHas := clauseDerived.head_has (by decide)
  obtain ⟨_, clauseBuilt⟩ := inheritanceClause_built rfl primaryEvaluated starEvaluated mixins
    (.symbol clauseDerived clauseBody)
  have atFactory : ∀ {expression : PegExpression} {anyDepth : Nat},
      (2 ^ 42 : ShapeSet) &&& (startsOf grammarStarts (nullableNonterminals (grammarTable .newspeak3))
        expression).mayNotFail = 0 →
      Evaluates (grammarTable .newspeak3) tokens .newspeak3 expression factoryStart anyDepth .failure :=
    fun apart => Evaluates.fails_at_head .newspeak3 _ _ _ (has_false_of_apart equalsAt apart)
  have atMessage : ∀ {expression : PegExpression} {anyPosition : Position} {anyDepth : Nat},
      (2 ^ 42 : ShapeSet).has (headShape (anyPosition.input tokens)) = true →
      (2 ^ 42 : ShapeSet) &&& (startsOf grammarStarts (nullableNonterminals (grammarTable .newspeak3))
        expression).mayNotFail = 0 →
      Evaluates (grammarTable .newspeak3) tokens .newspeak3 expression anyPosition anyDepth .failure :=
    fun placed apart => Evaluates.fails_at_head .newspeak3 _ _ _ (has_false_of_apart placed apart)
  have operatorBuilt := fun (anyDepth : Nat) =>
    Evaluates.nonterminal (table := grammarTable .newspeak3) (tokens := tokens)
      (nonterminal := .binaryOperator) (depth := anyDepth)
      (.next (alternative := 0) rfl (atFactory (expression := .token .binarySelector)
        (by decide)) rfl rfl
        (.succeeded (alternative := 1) rfl (.terminal equalsRead)))
  have parameterBuilt := fun (anyDepth : Nat) =>
    Evaluates.nonterminal (table := grammarTable .newspeak3) (tokens := tokens)
      (nonterminal := .parameter) (depth := anyDepth)
      (.succeeded (alternative := 0) rfl (.sequence (.cons (.terminal clauseNameRead)
        (.cons (.optional (atMessage messageEqualsHas (expression := .rule .type)
          (by decide))) .nil))))
  have binaryPatternBuilt := fun (anyDepth : Nat) =>
    Evaluates.nonterminal (table := grammarTable .newspeak3) (tokens := tokens)
      (nonterminal := .binaryPattern) (depth := anyDepth)
      (.succeeded (alternative := 0) rfl (.sequence (.cons (operatorBuilt anyDepth)
        (.cons (parameterBuilt anyDepth) .nil))))
  have patternBuilt := fun (anyDepth : Nat) =>
    Evaluates.nonterminal (table := grammarTable .newspeak3) (tokens := tokens)
      (nonterminal := .messagePattern) (depth := anyDepth)
      (.succeeded (alternative := 0) rfl (.sequence (.cons
        (.labeledChoice (.failed (atFactory (expression := .rule .keywordPattern)
          (by decide)) (.succeeded (binaryPatternBuilt anyDepth))))
        (.cons (.optional (atMessage messageEqualsHas (expression := .rule .returnType)
          (by decide)))
          (.cons (.optional (atMessage messageEqualsHas (expression := .rule .whereClause)
            (by decide))) .nil)))))
  have bodyBuilt := Evaluates.nonterminal (table := grammarTable .newspeak3) (tokens := tokens)
    (nonterminal := .inheritanceListAndOrBody)
    (.next (alternative := 0) rfl
      (Evaluates.fails_at_head .newspeak3 (.rule .classBody) _ _
        (has_false_of_apart clauseHas (by decide))) rfl rfl
      (.succeeded (alternative := 1) rfl
        (.sequence (.cons clauseBuilt (.cons mixinsEvaluated .nil)))))
  have firstSucceeds := Evaluates.sequence (EvaluatesSequence.cons modifierEvaluated
    (.cons classEvaluated (.cons nameEvaluated (.cons parametersEvaluated
      (.cons (patternBuilt _) (.cons (.terminal secondEqualsRead) (.cons bodyBuilt .nil)))))))
  rw [Evaluates.deterministic firstEvaluated firstSucceeds] at failed
  simp [Result.failed] at failed

end FirstAlternative

end FormalModel.Grammar
