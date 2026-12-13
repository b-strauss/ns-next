import FormalModel.Grammar.Points
import FormalModel.Grammar.Brackets
import FormalModel.Grammar.Deeper

/-!
# The class-side lemma

`docs/design/formal-model.md`, "The class-side lemma": where the PEG
took a class declaration's second alternative, no reading through the
first is followed by `:` (`classSide_excluded`).

The proof compares three runs over one input: the reading `R` through
the first alternative, the second alternative's success, and the first
alternative's run, which did not succeed. Every comparison rests on
two facts the kernel computes over the tables, so that no case is
argued token by token: two readings, or a reading and a run, from one
input begin with a shape both their first shapes allow
(`DerivesItems.head_has`, `Evaluates.success_has`, `heads_disjoint`),
and two balanced readings from one input, each followed by a closing
bracket, end at the same bracket (`DerivesItems.rests_agree`).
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

variable {tokens : Array GrammarToken}

/-- A success of the PEG begins with a shape its analysis lets it not
fail at. -/
theorem Evaluates.success_has {expression : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth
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
    (evaluated : Evaluates (grammarTable dialect) tokens expression input depth result)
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
    Evaluates (grammarTable dialect) tokens expression input depth .failure := by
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
    | primaryName items =>
      obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
      cases same
      obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree
        (tail.append firstLater) secondWhole (by decide) (by decide) (by decide) (by decide)
      exact walk firstAfter secondAfter
    | primarySelf items =>
      obtain ⟨_, _, _, same, _, tail⟩ := items.after_whole rfl
      cases same
      obtain ⟨_, _, _, _, firstAfter, secondAfter⟩ := optionalTypeArguments_agree
        (tail.append firstLater) secondWhole (by decide) (by decide) (by decide) (by decide)
      exact walk firstAfter secondAfter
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
    | primaryBlock items | primaryParenthesized items =>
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
      obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .squareBrackets)
        (firstInside := blockInside) (secondInside := blockTypeInside)
        (firstTail.append firstLater) (secondTail.append secondLater) (by decide) (by decide)
      exact walk firstAfter secondAfter
    | primaryName items | primarySelf items | primarySuper items _ | primaryParenthesized items
    | primaryOuter items =>
      exact (items.clash blockTypeItems (by decide) (by decide) (by decide)).elim
    | primaryLiteral items =>
      cases items with
      | symbol literal _ =>
      cases literal with
      | literalNumber items | literalString items | literalSymbol items | literalTuple items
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
        obtain ⟨_, _, _, firstAfter, secondAfter⟩ := DerivesItems.groups_agree (pair := .braces)
          (firstInside := tupleInside) (secondInside := tupleTypeInside)
          (firstTail.append firstLater) (secondTail.append secondLater) (by decide) (by decide)
        exact walk firstAfter secondAfter
      | literalNumber items | literalString items | literalSymbol items | literalPattern items
      | literalWord items =>
        exact (items.clash tupleTypeItems (by decide) (by decide) (by decide)).elim
    | primaryName items | primarySelf items | primarySuper items _ | primaryParenthesized items
    | primaryOuter items | primaryBlock items =>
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
    | primaryName items | primarySelf items | primarySuper items _ | primaryBlock items
    | primaryOuter items =>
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
  | primaryName items | primarySelf items | primarySuper items _ | primaryBlock items
  | primaryOuter items =>
    exact (items.clash bodyItems (by decide) (by decide) (by decide)).elim
  | primaryLiteral items =>
    cases items with
    | symbol literal _ =>
    cases literal with
    | literalNumber items | literalString items | literalSymbol items | literalTuple items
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

/-- Where the second alternative's body and the first alternative's
factory tail read one input after the parameter's name, followed by
`:`, the tail is `=` and an inheritance clause with a class body or
mixin applications: every other shape the second alternative's body
meets is refused by the first shapes and the brackets
(`primary_against_typeExpr`, `primary_against_classBody`). -/
theorem secondBody_against_factoryTail {name : GrammarToken}
    {input secondRest after : List GrammarToken} {secondTree : DerivationTree}
    {firstChildren : DerivationForest} (named : Terminal.name.accepts name = true)
    (second : Derives dialect .inheritanceListAndOrBody (name :: input) secondRest secondTree)
    (first : DerivesItems dialect factoryTail input after firstChildren)
    (colon : headShape after = 39) :
    ∃ equalsToken clause middle clauseTree tail, input = equalsToken :: clause ∧
      equalsToken.kind = .equals ∧ Derives dialect .inheritanceClause clause middle clauseTree ∧
      DerivesItems dialect [.bodyOrMixins] middle after tail := by
  have nameHas := terminalStarts_of_accepts named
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
      exact (heads_disjoint ((restItems.append later).head_has (by decide))
        (show (2 ^ 34 : ShapeSet).has _ = true by rw [brace]; decide) (by decide)).elim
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
    | messageUnary unaryItems =>
      cases unaryItems with
      | symbol unary unaryDone =>
      cases unaryDone
      cases unary with
      | unaryMessage items =>
      cases items with
      | optionalPresent eventual _ =>
        exact (eventual.clash first (by decide) (by decide) (by decide)).elim
      | optionalAbsent nameItems =>
        obtain ⟨_, _, _, rfl, wordNamed, tail⟩ := nameItems.after_whole rfl
        obtain ⟨-, brace⟩ := factoryTail_after_name wordNamed first
        exact (heads_disjoint ((tail.append later).head_has (by decide))
          (show (2 ^ 34 : ShapeSet).has _ = true by rw [brace]; decide) (by decide)).elim
    | messageBinary binaryItems =>
      cases binaryItems with
      | symbol binary binaryDone =>
      cases binaryDone
      cases binary with
      | binaryMessage items =>
      cases items with
      | optionalPresent eventual _ =>
        exact (eventual.clash first (by decide) (by decide) (by decide)).elim
      | optionalAbsent operatorItems =>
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
        exact (items.clash first (by decide) (by decide) (by decide)).elim
    | messageKeyword keywordItems =>
      cases keywordItems with
      | symbol keyword _ =>
      cases keyword with
      | keywordMessageGeneric genericItems =>
        cases genericItems with
        | symbol generic _ =>
        cases generic with
        | genericKeywordMessage items =>
        cases items with
        | optionalPresent eventual _ =>
          exact (eventual.clash first (by decide) (by decide) (by decide)).elim
        | optionalAbsent keywordRest =>
        cases keywordRest with
        | symbol genericKeyword _ =>
        cases genericKeyword with
        | genericKeyword keywordItems =>
        obtain ⟨_, _, _, rfl, wordNamed, tail⟩ := keywordItems.after_whole rfl
        obtain ⟨-, brace⟩ := factoryTail_after_name wordNamed first
        exact (heads_disjoint (tail.head_has (by decide))
          (show (2 ^ 34 : ShapeSet).has _ = true by rw [brace]; decide) (by decide)).elim
      | keywordMessagePlain items =>
        exact (items.clash first (by decide) (by decide) (by decide)).elim

end Readings

end FormalModel.Grammar
