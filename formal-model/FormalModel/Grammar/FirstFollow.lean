import FormalModel.Grammar.Shapes
import FormalModel.Grammar.Completeness

/-!
# What the relation's derivations begin with, and what follows them

The relation's side of the choice points' obligations
(`docs/design/formal-model.md`, "Completeness reduced to its obligations"): the
shapes a derivation of an item list may begin with, and the inputs a
nonterminal may leave.

**First shapes.** `itemsLookahead` computes, over a table of what each
nonterminal may begin with (`relationLookahead`), the first shapes of an
item list and whether it can derive nothing; `DerivesItems.accounted`
proves that a derivation begins with one of those shapes or reads
nothing at all, and `derives_accounted` that the table is closed under
every constructor of `Derives`, which the kernel checks constructor by
constructor.

**The follow.** `Follows` is the follow strong completeness is asked
under: the start symbol's end, and wherever a nonterminal stands in an
alternative, what the items after it derive followed by what its own
nonterminal may leave -- at an alternative that is no PEG point where
`Sites` walks it (`OccursIn`), at a PEG point among the items of the
constructor (`OccursInItems`, `pointItems`). It is the follow
`CompletenessObligations` needs at a nonterminal by its definition, and
precise enough for the PEG points that look further than a token.
`follows_accounted` bounds it by shapes: whatever a nonterminal leaves
begins with a shape of `relationFollow`, a table the kernel checks
closed under every place a nonterminal stands.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## First shapes -/

/-- What an item list may begin with: its first shapes, and whether it
can derive nothing. -/
structure Lookahead where
  first : ShapeSet
  nullable : Bool
  deriving DecidableEq, Repr

/-- One part's lookahead followed by another's. -/
def Lookahead.andThen (head later : Lookahead) : Lookahead :=
  ⟨if head.nullable then head.first ||| later.first else head.first,
    head.nullable && later.nullable⟩

/-- Either of two parts' lookaheads. -/
def Lookahead.or (one other : Lookahead) : Lookahead :=
  ⟨one.first ||| other.first, one.nullable || other.nullable⟩

/-- Whether a lookahead covers a derivation from `input` to `rest`: it
begins with a first shape, or reads nothing where the lookahead allows
that. -/
def Lookahead.Accounts (lookahead : Lookahead) (input rest : List GrammarToken) : Prop :=
  lookahead.first.has (headShape input) = true ∨ (lookahead.nullable = true ∧ input = rest)

section Items

variable (nodes : Nonterminal → Lookahead)

mutual

/-- An item's lookahead, given each nonterminal's. -/
def Item.lookahead : Item → Lookahead
  | .terminal terminal => ⟨terminalStarts terminal, false⟩
  | .symbol nonterminal => nodes nonterminal
  | .optional items => ⟨(itemsLookahead items).first, true⟩
  | .many items => ⟨(itemsLookahead items).first, true⟩
  | .choice alternatives => alternativesLookahead alternatives
  | .touching items => itemsLookahead items

/-- An item list's lookahead. -/
def itemsLookahead : List Item → Lookahead
  | [] => ⟨0, true⟩
  | item :: later => (Item.lookahead item).andThen (itemsLookahead later)

/-- A choice's lookahead: any alternative's. -/
def alternativesLookahead : List (List Item) → Lookahead
  | [] => ⟨0, false⟩
  | alternative :: later => (itemsLookahead alternative).or (alternativesLookahead later)

end

end Items

/-- Whether every first shape of one lookahead is another's, and the
first can derive nothing only where the second can. -/
def Lookahead.within (one other : Lookahead) : Bool :=
  one.first.within other.first && (!one.nullable || other.nullable)

theorem Lookahead.accounts_of_within {one other : Lookahead} (within : one.within other = true)
    {input rest : List GrammarToken} (accounted : one.Accounts input rest) :
    other.Accounts input rest := by
  simp only [Lookahead.within, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at within
  rcases accounted with first | ⟨nullable, same⟩
  · exact .inl (ShapeSet.has_of_within within.1 first)
  · refine .inr ⟨?_, same⟩
    rcases within.2 with notNullable | otherNullable
    · rw [nullable] at notNullable
      cases notNullable
    · exact otherNullable

theorem Lookahead.andThen_head {head later : Lookahead} {input rest : List GrammarToken}
    (first : head.first.has (headShape input) = true) :
    (head.andThen later).Accounts input rest := by
  left
  simp only [Lookahead.andThen]
  split <;> simp [ShapeSet.has_or, first]

theorem Lookahead.andThen_later {head later : Lookahead} {input rest : List GrammarToken}
    (nullable : head.nullable = true) (accounted : later.Accounts input rest) :
    (head.andThen later).Accounts input rest := by
  rcases accounted with first | ⟨laterNullable, same⟩
  · left
    simp [Lookahead.andThen, nullable, ShapeSet.has_or, first]
  · exact .inr ⟨by simp [Lookahead.andThen, nullable, laterNullable], same⟩

/-- An item list's lookahead followed by another's is the two lists'
one after the other. -/
theorem itemsLookahead_append (nodes : Nonterminal → Lookahead) :
    (first second : List Item) →
      itemsLookahead nodes (first ++ second) =
        (itemsLookahead nodes first).andThen (itemsLookahead nodes second)
  | [], second => by
    simp only [List.nil_append, itemsLookahead]
    generalize itemsLookahead nodes second = whole
    obtain ⟨first, nullable⟩ := whole
    simp [Lookahead.andThen]
  | item :: later, second => by
    simp only [List.cons_append, itemsLookahead, itemsLookahead_append nodes later second]
    generalize Item.lookahead nodes item = head
    generalize itemsLookahead nodes later = middle
    generalize itemsLookahead nodes second = final
    obtain ⟨headFirst, headNullable⟩ := head
    obtain ⟨middleFirst, middleNullable⟩ := middle
    obtain ⟨finalFirst, finalNullable⟩ := final
    cases headNullable <;> cases middleNullable <;> simp [Lookahead.andThen, Nat.or_assoc]

/-- What a derivation of each nonterminal begins with, for trees lighter
than `size`. -/
def NodesAccounted (nodes : Nonterminal → Lookahead) (dialect : Dialect)
    (size : Nat) : Prop :=
  ∀ nonterminal input rest tree, tree.walkWeight < size →
    Derives dialect nonterminal input rest tree → (nodes nonterminal).Accounts input rest

/-- A derivation of an item list begins with one of its first shapes or
reads nothing, where every node it derives does. -/
theorem DerivesItems.accounted {nodes : Nonterminal → Lookahead}
    {dialect : Dialect} {size : Nat} (accountedNodes : NodesAccounted nodes dialect size) :
    {items : List Item} → {input rest : List GrammarToken} → {children : DerivationForest} →
      DerivesItems dialect items input rest children →
        (∀ child ∈ children.toList, child.walkWeight < size) →
          (itemsLookahead nodes items).Accounts input rest
  | _, _, _, _, .done, _ => .inr ⟨rfl, rfl⟩
  | _, _, _, _, .terminal matched _, _ =>
    Lookahead.andThen_head (by simpa [Item.lookahead] using terminalStarts_of_matches matched)
  | _, _, _, _, .symbol derives later, small => by
    have head := accountedNodes _ _ _ _ (small _ (List.mem_cons_self ..)) derives
    have laterAccounted := DerivesItems.accounted accountedNodes later
      (fun child member => small child (List.mem_cons_of_mem _ member))
    rcases head with first | ⟨nullable, same⟩
    · exact Lookahead.andThen_head (by simpa [Item.lookahead] using first)
    · rw [← same] at laterAccounted
      exact Lookahead.andThen_later (by simpa [Item.lookahead] using nullable) laterAccounted
  | _, _, _, _, .optionalPresent present later, small => by
    rw [DerivationForest.toList_append] at small
    have inner := DerivesItems.accounted accountedNodes present
      (fun child member => small child (List.mem_append_left _ member))
    have laterAccounted := DerivesItems.accounted accountedNodes later
      (fun child member => small child (List.mem_append_right _ member))
    rcases inner with first | ⟨_, same⟩
    · exact Lookahead.andThen_head (by simpa [Item.lookahead] using first)
    · rw [← same] at laterAccounted
      exact Lookahead.andThen_later (by simp [Item.lookahead]) laterAccounted
  | _, _, _, _, .optionalAbsent later, small
  | _, _, _, _, .manyDone later, small =>
    Lookahead.andThen_later (by simp [Item.lookahead])
      (DerivesItems.accounted accountedNodes later small)
  | _, _, _, _, .manyMore (inner := inner) (items := items) again, small => by
    have whole := DerivesItems.accounted accountedNodes again small
    rw [itemsLookahead_append, itemsLookahead] at whole
    simp only [itemsLookahead]
    rcases whole with first | ⟨nullable, same⟩
    · left
      simp only [Lookahead.andThen, Item.lookahead, ite_true] at first ⊢
      split at first <;> simp_all [ShapeSet.has_or]
    · right
      simp only [Lookahead.andThen, Item.lookahead, Bool.true_and, Bool.and_eq_true] at nullable ⊢
      exact ⟨nullable.2, same⟩
  | _, _, _, _, .choiceFirst (first := chosen) (others := others) (items := items) picked,
      small => by
    have whole := DerivesItems.accounted accountedNodes picked small
    rw [itemsLookahead_append] at whole
    simp only [itemsLookahead, Item.lookahead, alternativesLookahead]
    rcases whole with first | ⟨nullable, same⟩
    · left
      simp only [Lookahead.andThen, Lookahead.or] at first ⊢
      rcases Bool.eq_false_or_eq_true (itemsLookahead nodes chosen).nullable with one | one <;>
        rcases Bool.eq_false_or_eq_true (alternativesLookahead nodes others).nullable
          with other | other <;>
        simp_all [ShapeSet.has_or] <;> (try rcases first with first | first) <;> simp_all
    · right
      simp only [Lookahead.andThen, Lookahead.or, Bool.and_eq_true, Bool.or_eq_true] at nullable ⊢
      exact ⟨⟨.inl nullable.1, nullable.2⟩, same⟩
  | _, _, _, _, .choiceLater (first := chosen) (others := others) (items := items) picked,
      small => by
    have whole := DerivesItems.accounted accountedNodes picked small
    simp only [itemsLookahead, Item.lookahead, alternativesLookahead] at whole ⊢
    rcases whole with first | ⟨nullable, same⟩
    · left
      simp only [Lookahead.andThen, Lookahead.or] at first ⊢
      rcases Bool.eq_false_or_eq_true (itemsLookahead nodes chosen).nullable with one | one <;>
        rcases Bool.eq_false_or_eq_true (alternativesLookahead nodes others).nullable
          with other | other <;>
        simp_all [ShapeSet.has_or] <;> (try rcases first with first | first) <;> simp_all
    · right
      simp only [Lookahead.andThen, Lookahead.or, Bool.and_eq_true, Bool.or_eq_true] at nullable ⊢
      exact ⟨⟨.inr nullable.1, nullable.2⟩, same⟩
  | _, _, _, _, .touching (inner := inner) (items := items) _ later, small => by
    have whole := DerivesItems.accounted accountedNodes later small
    rw [itemsLookahead_append] at whole
    simpa [itemsLookahead, Item.lookahead] using whole
termination_by structural _ _ _ _ derivation => derivation

/-- What a derivation of each nonterminal may begin with, in either
dialect: the least solution of both dialects' alternatives, computed
once and checked closed under every constructor of `Derives`
(`derives_accounted`). One table serves both dialects, so that a fact
about it holds whatever the dialect. -/
def relationLookahead : Nonterminal → Lookahead
  | .compilationUnit => ⟨1012184017258283006, false⟩
  | .languageId => ⟨1008806317537755134, false⟩
  | .classCategory => ⟨3377699720527872, false⟩
  | .classDeclaration => ⟨1006632960, false⟩
  | .inheritanceListAndOrBody => ⟨1008806335791366142, false⟩
  | .inheritanceClause => ⟨1008806317537755134, false⟩
  | .inheritancePrefix => ⟨28, false⟩
  | .message => ⟨1008840402431639550, false⟩
  | .mixinApplications => ⟨70368744177664, false⟩
  | .classBody => ⟨18253611008, false⟩
  | .classHeader => ⟨1017684896531087358, true⟩
  | .instanceSide => ⟨1008840402431639550, true⟩
  | .nestedClass => ⟨1006632960, false⟩
  | .classSide => ⟨1008840402431639550, true⟩
  | .slotSection => ⟨3298534883328, false⟩
  | .slotDefinition => ⟨1008806317537755134, false⟩
  | .slotName => ⟨1008806317537755134, false⟩
  | .lazySlot => ⟨939524128, false⟩
  | .method => ⟨1008840402431639550, false⟩
  | .messagePattern => ⟨1008840402431639550, false⟩
  | .keywordPattern => ⟨1008806317554532350, false⟩
  | .binaryPattern => ⟨34084877107200, false⟩
  | .unaryPattern => ⟨1008806317537755134, false⟩
  | .parameter => ⟨1008806317537755134, false⟩
  | .returnType => ⟨68719476736, false⟩
  | .type => ⟨8796093022208, false⟩
  | .typeExpr => ⟨1008806340086333438, false⟩
  | .typeTerm => ⟨1008806340086333438, false⟩
  | .typeFactor => ⟨1008806340086333438, false⟩
  | .typePrimary => ⟨1008806317537755134, false⟩
  | .typeArguments => ⟨4294967296, false⟩
  | .tupleType => ⟨17179869184, false⟩
  | .blockType => ⟨4294967296, false⟩
  | .nonEmptyBlockArgList => ⟨549755813888, false⟩
  | .blockArgTypes => ⟨1008806340103110654, false⟩
  | .keywordTerm => ⟨1008806340103110654, false⟩
  | .blockReturnType => ⟨1008806340086333438, false⟩
  | .classTypeParameters => ⟨8800387989504, false⟩
  | .typeParameterDecl => ⟨4294967296, false⟩
  | .typeParameter => ⟨1008806317537755134, false⟩
  | .selectorTypeParameters => ⟨4294967296, false⟩
  | .whereClause => ⟨64, false⟩
  | .whereClauseEntry => ⟨1008806317571309566, false⟩
  | .setterBound => ⟨1008806340119887870, false⟩
  | .setterTerm => ⟨1008806340119887870, false⟩
  | .inferenceExpr => ⟨1008840402431639550, false⟩
  | .argInferenceExpr => ⟨128, false⟩
  | .receiverTypeInferenceExpr => ⟨512, false⟩
  | .returnTypeInferenceExpr => ⟨1024, false⟩
  | .messageInferenceExpr => ⟨1008840402431639550, false⟩
  | .messageSelector => ⟨1008840402431639550, false⟩
  | .genericKeyword => ⟨1008806317537755134, false⟩
  | .genericKeywordMessage => ⟨1008947055026110462, false⟩
  | .genericKeywordPattern => ⟨1008806317537755134, false⟩
  | .keywordArgument => ⟨1017540860457517054, false⟩
  | .codeBody => ⟨1017684965250564094, true⟩
  | .statements => ⟨1017681666715680766, true⟩
  | .expression => ⟨1017681597996204030, false⟩
  | .sendExpression => ⟨1017681597962649598, false⟩
  | .messages => ⟨1008981139919994878, false⟩
  | .unaryMessage => ⟨1008947055026110462, false⟩
  | .binaryMessage => ⟨174822365462528, false⟩
  | .keywordMessage => ⟨1008947055042887678, false⟩
  | .binaryOperator => ⟨34084877107200, false⟩
  | .doubleBarSelector => ⟨2199023255552, false⟩
  | .specialToken => ⟨34084877107200, false⟩
  | .cascade => ⟨274877906944, false⟩
  | .primary => ⟨1017540860457517054, false⟩
  | .literal => ⟨8734541846048768, false⟩
  | .number => ⟨844424930263040, false⟩
  | .outerSend => ⟨4, false⟩
  | .tuple => ⟨21474836480, false⟩
  | .block => ⟨21474836480, false⟩
  | .pattern => ⟨8796093022208, false⟩
  | .patternLiteral => ⟨8725745752997888, false⟩
  | .patternValue => ⟨8734541846315008, false⟩
  | .objectLiteral => ⟨1008806335791366142, false⟩
  | .classFactory => ⟨1008840402431639550, false⟩
  | .clauseUnaryMessage => ⟨1008947055026110462, false⟩
  | .clauseBinaryMessage => ⟨174822365462528, false⟩
  | .clauseKeywordArgument => ⟨1017540860457517054, false⟩

/-- A node whose items' lookahead is within its nonterminal's begins as
its nonterminal may. -/
theorem node_accounted {nodes : Nonterminal → Lookahead} {dialect : Dialect}
    {size : Nat} (accountedNodes : NodesAccounted nodes dialect size)
    {nonterminal : Nonterminal} {alternative : Nat} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (light : (DerivationTree.node nonterminal alternative children).walkWeight ≤ size)
    (derived : DerivesItems dialect items input rest children)
    (within : (itemsLookahead nodes items).within (nodes nonterminal) = true) :
    (nodes nonterminal).Accounts input rest :=
  Lookahead.accounts_of_within within (DerivesItems.accounted accountedNodes derived
    (small_of_node light))

/-- Every derivation of a nonterminal begins as `relationLookahead`
says: the kernel checks the table closed under each constructor. -/
theorem derives_accounted (dialect : Dialect) :
    ∀ size, NodesAccounted relationLookahead dialect size := by
  intro size
  cases dialect <;> induction size with
  | zero => intro _ _ _ _ small; omega
  | succ size inductionHypothesis =>
    intro nonterminal input rest tree small derived
    cases derived <;>
      first
        | exact .inr ⟨by decide, rfl⟩
        | exact node_accounted inductionHypothesis (Nat.le_of_lt_succ small)
            ‹DerivesItems _ _ _ _ _› (by decide)

/-- A derivation of an item list begins with one of its first shapes, or
reads nothing. -/
theorem DerivesItems.lookahead {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect items input rest children) :
    (itemsLookahead relationLookahead items).Accounts input rest :=
  DerivesItems.accounted (derives_accounted dialect (children.walkWeight + 1)) derived
    (fun child member => by
      have below := DerivationForest.walkWeight_lt_of_mem children member
      omega)

/-! ## Where a nonterminal stands -/

/-- Where `called` stands in `expression`, with the items after it in
its alternative, `after`, and its placement there, as `Sites` walks the
expression with the items `later` after it, placed by `placement`: the
nonterminals it calls through every operator but the predicates, which
read nothing the relation keeps. -/
inductive OccursIn : PegExpression → List Item → Placement → Nonterminal → List Item → Placement →
    Prop where
  | nonterminal {called : Nonterminal} {later : List Item} {placement : Placement} :
      OccursIn (.nonterminal called) later placement called later placement
  | sequenceHead {part : PegExpression} {parts : List PegExpression}
      {later after : List Item} {placement placed : Placement} {called : Nonterminal}
      (inner : OccursIn part (PegExpression.itemsOfSequence parts ++ later) placement called after
        placed) :
      OccursIn (.sequence (part :: parts)) later placement called after placed
  | sequenceTail {part : PegExpression} {parts : List PegExpression}
      {later after : List Item} {placement placed : Placement} {called : Nonterminal}
      (inner : OccursIn (.sequence parts) later (placement.after part) called after placed) :
      OccursIn (.sequence (part :: parts)) later placement called after placed
  | choice {alternative : PegExpression} {alternatives : List PegExpression}
      {later after : List Item} {placement placed : Placement} {called : Nonterminal}
      (member : alternative ∈ alternatives)
      (inner : OccursIn alternative later placement called after placed) :
      OccursIn (.choice alternatives) later placement called after placed
  | labeledChoice {alternative : PegExpression} {alternatives : List PegExpression}
      {later after : List Item} {placement placed : Placement} {called : Nonterminal}
      (member : alternative ∈ alternatives)
      (inner : OccursIn alternative later placement called after placed) :
      OccursIn (.labeledChoice alternatives) later placement called after placed
  | star {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal}
      (within : OccursIn inner (.many inner.items :: later) (placement.after inner) called after
        placed) :
      OccursIn (.star inner) later placement called after placed
  | plus {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal}
      (within : OccursIn inner (.many inner.items :: later) (placement.after inner) called after
        placed) :
      OccursIn (.plus inner) later placement called after placed
  | optional {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal} (within : OccursIn inner later placement called after placed) :
      OccursIn (.optional inner) later placement called after placed
  | throwing {inner : PegExpression} {rule : RefusalRule} {later after : List Item}
      {placement placed : Placement} {called : Nonterminal}
      (within : OccursIn inner later placement called after placed) :
      OccursIn (.throwing inner rule) later placement called after placed
  | touching {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal} (within : OccursIn inner later placement called after placed) :
      OccursIn (.touching inner) later placement called after placed
  | level {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal} (within : OccursIn inner later placement.deeper called after placed) :
      OccursIn (.level inner) later placement called after placed
  | opensLevel {inner : PegExpression} {later after : List Item} {placement placed : Placement}
      {called : Nonterminal} (within : OccursIn inner later placement called after placed) :
      OccursIn (.opensLevel inner) later placement called after placed

mutual

/-- Every place a nonterminal stands in an expression, with the items
after it, as `OccursIn` finds them. -/
def occurrencesIn : PegExpression → List Item → List (Nonterminal × List Item)
  | .nonterminal called, later => [(called, later)]
  | .sequence parts, later => occurrencesInSequence parts later
  | .choice alternatives, later => occurrencesInAlternatives alternatives later
  | .labeledChoice alternatives, later => occurrencesInAlternatives alternatives later
  | .star inner, later => occurrencesIn inner (.many inner.items :: later)
  | .plus inner, later => occurrencesIn inner (.many inner.items :: later)
  | .optional inner, later => occurrencesIn inner later
  | .throwing inner _, later => occurrencesIn inner later
  | .touching inner, later => occurrencesIn inner later
  | .level inner, later => occurrencesIn inner later
  | .opensLevel inner, later => occurrencesIn inner later
  | _, _ => []

/-- The places in a sequence's parts. -/
def occurrencesInSequence : List PegExpression → List Item → List (Nonterminal × List Item)
  | [], _ => []
  | part :: parts, later =>
    occurrencesIn part (PegExpression.itemsOfSequence parts ++ later) ++
      occurrencesInSequence parts later

/-- The places in a choice's alternatives. -/
def occurrencesInAlternatives : List PegExpression → List Item →
    List (Nonterminal × List Item)
  | [], _ => []
  | alternative :: alternatives, later =>
    occurrencesIn alternative later ++ occurrencesInAlternatives alternatives later

end

theorem occurrencesInAlternatives_mem {alternative : PegExpression} {later : List Item}
    {place : Nonterminal × List Item} :
    {alternatives : List PegExpression} → alternative ∈ alternatives →
      place ∈ occurrencesIn alternative later → place ∈ occurrencesInAlternatives alternatives later
  | _ :: _, .head _, found => List.mem_append_left _ found
  | _ :: _, .tail _ member, found =>
    List.mem_append_right _ (occurrencesInAlternatives_mem member found)

/-- `occurrencesIn` lists every place `OccursIn` finds. -/
theorem OccursIn.listed {expression : PegExpression} {later after : List Item}
    {placement placed : Placement} {called : Nonterminal}
    (occurs : OccursIn expression later placement called after placed) :
    (called, after) ∈ occurrencesIn expression later := by
  induction occurs with
  | nonterminal => simp [occurrencesIn]
  | sequenceHead _ inductionHypothesis =>
    simp only [occurrencesIn, occurrencesInSequence]
    exact List.mem_append_left _ inductionHypothesis
  | sequenceTail _ inductionHypothesis =>
    simp only [occurrencesIn, occurrencesInSequence] at inductionHypothesis ⊢
    exact List.mem_append_right _ inductionHypothesis
  | choice member _ inductionHypothesis =>
    exact occurrencesInAlternatives_mem member inductionHypothesis
  | labeledChoice member _ inductionHypothesis =>
    exact occurrencesInAlternatives_mem member inductionHypothesis
  | star _ inductionHypothesis | plus _ inductionHypothesis | optional _ inductionHypothesis
    | throwing _ inductionHypothesis | touching _ inductionHypothesis
    | level _ inductionHypothesis | opensLevel _ inductionHypothesis =>
    simpa [occurrencesIn] using inductionHypothesis

mutual

/-- The places a nonterminal stands in an item, with the items after it,
`later` after the item. -/
def occurrencesInItem : Item → List Item → List (Nonterminal × List Item)
  | .symbol called, later => [(called, later)]
  | .optional inner, later => occurrencesInItems inner later
  | .many inner, later => occurrencesInItems inner (.many inner :: later)
  | .choice alternatives, later => occurrencesInItemAlternatives alternatives later
  | .touching inner, later => occurrencesInItems inner later
  | _, _ => []

/-- The places in an item list, `later` after it. -/
def occurrencesInItems : List Item → List Item → List (Nonterminal × List Item)
  | [], _ => []
  | item :: items, later => occurrencesInItem item (items ++ later) ++ occurrencesInItems items later

/-- The places in a choice's alternatives, `later` after it. -/
def occurrencesInItemAlternatives : List (List Item) → List Item →
    List (Nonterminal × List Item)
  | [], _ => []
  | alternative :: alternatives, later =>
    occurrencesInItems alternative later ++ occurrencesInItemAlternatives alternatives later

end

/-- The items of the constructors of `Derives` at the PEG points, where
the relation states the PEG's decision as a premise of its own: the
places their nonterminals stand are what `Follows` follows there.

Written by hand, they are kept in step with those constructors --
`compilationUnitWithLanguageId`, `compilationUnitWithoutLanguageId`,
`classDeclarationWithoutFactory`, `inheritanceClausePlain`,
`instanceSide`, `slotSectionSequential`, `slotDefinitionWithModifier`,
`slotDefinitionWithoutModifier`, `lazySlotAlone`, `lazySlotLazyFirst`,
`lazySlotModifierFirst`, `methodWithModifier`,
`methodWithoutModifier`, `methodWithModifierNext`,
`methodWithoutModifierNext`, `primaryName`, `primaryNameNext`,
`primarySuper`, `doubleBarSelector`, `classFactory`,
`classFactoryExtends`, `messageWithNext` and `clauseUnaryMessageWith` --
whenever one changes: a place missing here leaves `Follows` without
an input `PointComplete` needs there, and its hypothesis false. -/
def pointItems : Dialect → Nonterminal → List (List Item)
  | _, .compilationUnit =>
    [[.rule .languageId, .optional [.rule .classCategory], .rule .classDeclaration],
      [.optional [.rule .classCategory], .rule .classDeclaration]]
  | .newspeak3, .classDeclaration =>
    [[.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
      .optional [.rule .classTypeParameters], .token .equals, .rule .inheritanceListAndOrBody]]
  | _, .classFactory => [[.rule .messagePattern], [.word "extends"]]
  | _, .inheritanceClause =>
    [[.terminal .name, .optional [.rule .typeArguments], .optional [.rule .message]]]
  | _, .instanceSide =>
    [[.many [.choice [[.rule .nestedClass], [.choice [[.rule .lazySlot], [.rule .method]]]]]]]
  | _, .slotSection =>
    [[.terminal .expectedBar, .many [.rule .slotDefinition], .terminal .expectedBar]]
  | _, .slotDefinition =>
    [[.terminal .accessModifier, .rule .slotName, .slotInitializer],
      [.rule .slotName, .slotInitializer]]
  | _, .lazySlot =>
    [[.word "lazy", .rule .slotName, .choice [[.token .equals], [.token .colonColonEquals]],
        .rule .expression, .token .dot],
      [.word "lazy", .terminal .accessModifier, .rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot],
      [.terminal .accessModifier, .word "lazy", .rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot]]
  | .newspeak3, .method =>
    [[.terminal .accessModifier, .rule .messagePattern, .token .equals,
        .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis],
      [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
        .token .rightParenthesis]]
  | .newspeakNext, .method =>
    [[.terminal .accessModifier, .rule .messagePattern, .token .leftBrace, .rule .codeBody,
        .token .rightBrace],
      [.rule .messagePattern, .token .leftBrace, .rule .codeBody, .token .rightBrace]]
  | _, .primary =>
    [[.terminal .nameButNotReserved, .optional [.rule .typeArguments]],
      [.word "super", .optional [.rule .typeArguments]]]
  | .newspeakNext, .message => [[.word "with"]]
  | _, .clauseUnaryMessage => [[.optional [.token .eventualSendOperator], .word "with"]]
  | _, .doubleBarSelector => [[.token .doubleBar, .many [.touching [.rule .specialToken]]]]
  | _, _ => []

/-! ## The follow -/

/-- Where a nonterminal stands in a PEG point's constructor, against the
depth the point's nonterminal was entered at: the type arguments after
`super` inside its level, every other one at the point's own depth. -/
def pointPlacement : Nonterminal → Placement
  | .primary => ⟨1, false⟩
  | _ => Placement.entry

/-- The inputs a reading through the first alternative of the class
declaration or the slot section may be followed by where the negative
premise consults it (`FirstAlternativeTooDeep`): every input after a
slot section, whose alternatives end at a bar, and every input after a
class declaration that does not begin with `:`, where its last class
body would read a class side. -/
def seedShapes : Nonterminal → ShapeSet
  | .slotSection => ShapeSet.everything
  | .classDeclaration => ShapeSet.everything - 2 ^ 39
  | _ => 0

/-- `Follows dialect start nonterminal depth rest`: a derivation of
`nonterminal` entered at `depth` may leave `rest` -- the start symbol,
entered at depth 0, the end of input, and a nonterminal standing in an
alternative what the items after it derive from there, nesting within
the limit from the alternative's depth, followed by what the
alternative's own nonterminal may leave from that depth, the
nonterminal entered where its placement puts it, and what a derivation
entered deeper may leave, a derivation entered shallower may leave too:
nesting within the limit from a depth, it does from every shallower
one. The follow strong completeness is asked under
(`CompletenessObligations`). -/
inductive Follows (dialect : Dialect) (start : Nonterminal) :
    Nonterminal → Nat → List GrammarToken → Prop where
  | atEnd {last : GrammarToken} (isEnd : last.kind = .endOfInput) :
      Follows dialect start start 0 [last]
  | plain {owner called : Nonterminal} {alternative : Nat} {expression : PegExpression}
      {later : List Item} {placement : Placement} {middle rest : List GrammarToken}
      {children : DerivationForest} {ownerDepth depth : Nat}
      (found : (grammarTable dialect owner).alternativesOf.1[alternative]? = some expression)
      (notPoint : pegPoint owner alternative = false)
      (occurs : OccursIn expression [] Placement.entry called later placement)
      (derived : DerivesItems dialect later middle rest children)
      (shallow : ShallowAt ownerDepth children.toList)
      (follows : Follows dialect start owner ownerDepth rest)
      (allows : placement.Allows ownerDepth depth) :
      Follows dialect start called depth middle
  | point {owner called : Nonterminal} {items later : List Item}
      {middle rest : List GrammarToken} {children : DerivationForest} {ownerDepth depth : Nat}
      (listed : items ∈ pointItems dialect owner)
      (occurs : (called, later) ∈ occurrencesInItems items [])
      (derived : DerivesItems dialect later middle rest children)
      (shallow : ShallowAt ownerDepth children.toList)
      (follows : Follows dialect start owner ownerDepth rest)
      (allows : (pointPlacement owner).Allows ownerDepth depth) :
      Follows dialect start called depth middle
  | shallower {called : Nonterminal} {depth : Nat} {middle : List GrammarToken}
      (deeper : Follows dialect start called (depth + 1) middle) :
      Follows dialect start called depth middle
  | seed {called : Nonterminal} {depth : Nat} {middle : List GrammarToken}
      (seeded : (seedShapes called).has (headShape middle) = true) :
      Follows dialect start called depth middle

/-- `relationFollow`'s table in Newspeak3. -/
def relationFollowNewspeak3 : Nonterminal → ShapeSet
  | .compilationUnit => 9007199254740992
  | .languageId => 3377700727160832
  | .classCategory => 1006632960
  | .classDeclaration => 1152920954851033087
  | .inheritanceListAndOrBody => 1152920954851033087
  | .inheritanceClause => 70524436742144
  | .inheritancePrefix => 1008806317537755134
  | .message => 70524436742144
  | .mixinApplications => 1152920954851033087
  | .classBody => 1152920954851033087
  | .classHeader => 2147483648
  | .instanceSide => 2147483648
  | .nestedClass => 1008840404579123198
  | .classSide => 2147483648
  | .slotSection => 1152921504606846975
  | .slotDefinition => 1008809616072638462
  | .slotName => 1008849335930191870
  | .lazySlot => 1008840404579123198
  | .method => 1008840404579123198
  | .messagePattern => 4398046511104
  | .keywordPattern => 4466765987904
  | .binaryPattern => 4466765987904
  | .unaryPattern => 4466765987904
  | .parameter => 8315073462336
  | .returnType => 4398046511168
  | .type => 1008849954422259710
  | .typeExpr => 18324482686976
  | .typeTerm => 19698873270272
  | .typeFactor => 1008826016461357054
  | .typePrimary => 1008826016461357054
  | .typeArguments => 1018059733375909886
  | .tupleType => 1008826016461357054
  | .blockType => 1008826016461357054
  | .nonEmptyBlockArgList => 8589934592
  | .blockArgTypes => 1108101562368
  | .keywordTerm => 1008806340103110654
  | .blockReturnType => 8589934592
  | .classTypeParameters => 1008840402431639550
  | .typeParameterDecl => 1008840402431639550
  | .typeParameter => 8590458880
  | .selectorTypeParameters => 4466765987904
  | .whereClause => 4398046511104
  | .whereClauseEntry => 34360262656
  | .setterBound => 1008840402431639550
  | .setterTerm => 1008840402431639550
  | .inferenceExpr => 36507746304
  | .argInferenceExpr => 36507746304
  | .receiverTypeInferenceExpr => 36507746304
  | .returnTypeInferenceExpr => 36507746304
  | .messageInferenceExpr => 36507746304
  | .messageSelector => 2048
  | .genericKeyword => 1017540860457517054
  | .genericKeywordMessage => 9007674922369024
  | .genericKeywordPattern => 4466765987904
  | .keywordArgument => 9078043683323904
  | .codeBody => 9007209992159232
  | .statements => 9007209992159232
  | .expression => 9007381790851072
  | .sendExpression => 9007381790851072
  | .messages => 9007381790851072
  | .unaryMessage => 1018059183586541566
  | .binaryMessage => 1018059183586541566
  | .keywordMessage => 9007674922369024
  | .binaryOperator => 1017540860457517054
  | .doubleBarSelector => 1017540860457517054
  | .specialToken => 1017566149241470974
  | .cascade => 9007381790851072
  | .primary => 1018059183586541566
  | .literal => 1018059183586541566
  | .number => 1018059183586541566
  | .outerSend => 1018059183586541566
  | .tuple => 1018059183586541566
  | .block => 1018059183586541566
  | .pattern => 1018059183586541566
  | .patternLiteral => 17592207015936
  | .patternValue => 17592207015936
  | .objectLiteral => 0
  | .classFactory => 0
  | .clauseUnaryMessage => 1008981139903217662
  | .clauseBinaryMessage => 174822365462528
  | .clauseKeywordArgument => 0

/-- `relationFollow`'s table in NewspeakNext. -/
def relationFollowNewspeakNext : Nonterminal → ShapeSet
  | .compilationUnit => 9007199254740992
  | .languageId => 3377700727160832
  | .classCategory => 1006632960
  | .classDeclaration => 1152920954851033087
  | .inheritanceListAndOrBody => 1152920954851033087
  | .inheritanceClause => 288300900588453888
  | .inheritancePrefix => 1008806317537755134
  | .message => 288300900588453888
  | .mixinApplications => 0
  | .classBody => 1152920954851033087
  | .classHeader => 34359738368
  | .instanceSide => 34359738368
  | .nestedClass => 1008840436791377918
  | .classSide => 34359738368
  | .slotSection => 1152921504606846975
  | .slotDefinition => 1008809616072638462
  | .slotName => 1008849335930191870
  | .lazySlot => 1008840436791377918
  | .method => 1008840436791377918
  | .messagePattern => 1008806335791366142
  | .keywordPattern => 1008806404510842878
  | .binaryPattern => 1008806404510842878
  | .unaryPattern => 1008806404510842878
  | .parameter => 1008810252818317310
  | .returnType => 1008806335791366142
  | .type => 1008849972675870718
  | .typeExpr => 18324482686976
  | .typeTerm => 19698873270272
  | .typeFactor => 1008826016461357054
  | .typePrimary => 1008826016461357054
  | .typeArguments => 1018059733375909886
  | .tupleType => 1008826016461357054
  | .blockType => 1008826016461357054
  | .nonEmptyBlockArgList => 8589934592
  | .blockArgTypes => 1108101562368
  | .keywordTerm => 1008806340103110654
  | .blockReturnType => 8589934592
  | .classTypeParameters => 1008840420685250558
  | .typeParameterDecl => 1008840420685250558
  | .typeParameter => 8590458880
  | .selectorTypeParameters => 1008806404510842878
  | .whereClause => 1008806335791366142
  | .whereClauseEntry => 34360262656
  | .setterBound => 1008840402431639550
  | .setterTerm => 1008840402431639550
  | .inferenceExpr => 36507746304
  | .argInferenceExpr => 36507746304
  | .receiverTypeInferenceExpr => 36507746304
  | .returnTypeInferenceExpr => 36507746304
  | .messageInferenceExpr => 36507746304
  | .messageSelector => 2048
  | .genericKeyword => 1017540860457517054
  | .genericKeywordMessage => 9007674922369024
  | .genericKeywordPattern => 1008806404510842878
  | .keywordArgument => 9007674939146240
  | .codeBody => 9007233614479360
  | .statements => 9007233614479360
  | .expression => 9007381790851072
  | .sendExpression => 9007381790851072
  | .messages => 9007381790851072
  | .unaryMessage => 1017988814842363902
  | .binaryMessage => 1017988814842363902
  | .keywordMessage => 9007674922369024
  | .binaryOperator => 1017540860457517054
  | .doubleBarSelector => 1017540860457517054
  | .specialToken => 1017566149241470974
  | .cascade => 9007381790851072
  | .primary => 1018059183586541566
  | .literal => 1018059183586541566
  | .number => 1018059183586541566
  | .outerSend => 1018059183586541566
  | .tuple => 1018059183586541566
  | .block => 1018059183586541566
  | .pattern => 1018059183586541566
  | .patternLiteral => 17592207015936
  | .patternValue => 17592207015936
  | .objectLiteral => 0
  | .classFactory => 1008806335791366142
  | .clauseUnaryMessage => 1009051664356737022
  | .clauseBinaryMessage => 288475722970693632
  | .clauseKeywordArgument => 288300900605231104

/-- What a derivation of each nonterminal may leave begins with one of
these shapes: the least solution over every place a nonterminal stands
in a dialect's alternatives and constructors, both start symbols' end
included, computed once a dialect and checked closed
(`follows_accounted`). A dialect's follow is its own, since a closing
bracket of one ends a code body the other's predicates do not stop
at. -/
def relationFollow : Dialect → Nonterminal → ShapeSet
  | .newspeak3 => relationFollowNewspeak3
  | .newspeakNext => relationFollowNewspeakNext

/-- The shapes an input may begin with where `later` derives from it,
in an alternative of `owner`, and `owner`'s follow holds after. -/
def lookaheadSet (dialect : Dialect) (owner : Nonterminal) (later : List Item) : ShapeSet :=
  if (itemsLookahead relationLookahead later).nullable then
    (itemsLookahead relationLookahead later).first ||| relationFollow dialect owner
  else (itemsLookahead relationLookahead later).first

/-- Whether the follow table is closed at a place `called` stands in an
alternative of `owner`, `after` the items after it. -/
def placeClosed (dialect : Dialect) (owner : Nonterminal) (place : Nonterminal × List Item) :
    Bool :=
  (lookaheadSet dialect owner place.2).within (relationFollow dialect place.1)

/-- Whether the follow table is closed at every place in an alternative
that is no PEG point and in a PEG point's constructor. -/
def followClosed (dialect : Dialect) : Bool :=
  allNonterminals.all fun owner =>
    let alternatives := (grammarTable dialect owner).alternativesOf.1
    ((List.range alternatives.length).all fun index =>
      pegPoint owner index ||
        match alternatives[index]? with
        | some expression => (occurrencesIn expression []).all (placeClosed dialect owner)
        | none => true) &&
      (pointItems dialect owner).all fun items =>
        (occurrencesInItems items []).all (placeClosed dialect owner)

theorem followClosed_holds : followClosed .newspeak3 = true ∧ followClosed .newspeakNext = true :=
  by decide

theorem followClosed_plain {dialect : Dialect} {owner : Nonterminal} {alternative : Nat}
    {expression : PegExpression}
    (found : (grammarTable dialect owner).alternativesOf.1[alternative]? = some expression)
    (notPoint : pegPoint owner alternative = false) {place : Nonterminal × List Item}
    (member : place ∈ occurrencesIn expression []) : placeClosed dialect owner place = true := by
  have closed : followClosed dialect = true := by
    cases dialect
    · exact followClosed_holds.1
    · exact followClosed_holds.2
  unfold followClosed at closed
  have atOwner := List.all_eq_true.mp closed owner
    (List.mem_of_getElem? (allNonterminals_index owner))
  simp only [Bool.and_eq_true] at atOwner
  have inside := (List.getElem?_eq_some_iff.mp found).1
  have atIndex := List.all_eq_true.mp atOwner.1 alternative (List.mem_range.mpr inside)
  rw [notPoint, Bool.false_or, found] at atIndex
  exact List.all_eq_true.mp atIndex place member

/-- The follow table holds every input a seed allows. -/
theorem followClosed_seed (dialect : Dialect) (called : Nonterminal) :
    (seedShapes called).within (relationFollow dialect called) = true := by
  cases dialect <;> cases called <;> decide

theorem followClosed_point {dialect : Dialect} {owner : Nonterminal} {items : List Item}
    (listed : items ∈ pointItems dialect owner) {place : Nonterminal × List Item}
    (member : place ∈ occurrencesInItems items []) : placeClosed dialect owner place = true := by
  have closed : followClosed dialect = true := by
    cases dialect
    · exact followClosed_holds.1
    · exact followClosed_holds.2
  unfold followClosed at closed
  have atOwner := List.all_eq_true.mp closed owner
    (List.mem_of_getElem? (allNonterminals_index owner))
  simp only [Bool.and_eq_true] at atOwner
  exact List.all_eq_true.mp (List.all_eq_true.mp atOwner.2 items listed) place member

/-- Where the items after a place derive from `middle` and the owner's
follow holds after them, `middle` begins with a shape of the place's
lookahead set. -/
theorem lookaheadSet_has {dialect : Dialect} {owner : Nonterminal}
    {later : List Item} {middle rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect later middle rest children)
    (follows : (relationFollow dialect owner).has (headShape rest) = true) :
    (lookaheadSet dialect owner later).has (headShape middle) = true := by
  unfold lookaheadSet
  rcases DerivesItems.lookahead derived with first | ⟨nullable, same⟩
  · split <;> simp [ShapeSet.has_or, first]
  · subst same
    simp [nullable, ShapeSet.has_or, follows]

/-- Whatever a nonterminal may leave begins with a shape of
`relationFollow`, where the start symbol's end is among its shapes. -/
theorem follows_accounted {dialect : Dialect} {start : Nonterminal}
    (startEnds : (relationFollow dialect start).has 53 = true) {nonterminal : Nonterminal}
    {depth : Nat} {rest : List GrammarToken}
    (follows : Follows dialect start nonterminal depth rest) :
    (relationFollow dialect nonterminal).has (headShape rest) = true := by
  induction follows with
  | atEnd isEnd => simpa [headShape, shapeOf, isEnd, otherShape] using startEnds
  | plain found notPoint occurs derived _ _ _ inductionHypothesis =>
    have closed := followClosed_plain found notPoint occurs.listed
    exact ShapeSet.has_of_within closed (lookaheadSet_has derived inductionHypothesis)
  | point listed occurs derived _ _ _ inductionHypothesis =>
    have closed := followClosed_point (dialect := dialect) listed occurs
    exact ShapeSet.has_of_within closed (lookaheadSet_has derived inductionHypothesis)
  | shallower _ inductionHypothesis => exact inductionHypothesis
  | @seed called _ _ seeded => exact ShapeSet.has_of_within (followClosed_seed dialect called) seeded

/-- What a derivation entered at one depth may leave, it may leave
entered at every shallower depth. -/
theorem Follows.shallower_of_le {dialect : Dialect} {start called : Nonterminal}
    {middle : List GrammarToken} {depth : Nat} :
    (deeper : Nat) → depth ≤ deeper → Follows dialect start called deeper middle →
      Follows dialect start called depth middle
  | deeper, below, follows => by
    induction deeper with
    | zero => rw [Nat.le_zero.mp below]; exact follows
    | succ deeper inductionHypothesis =>
      rcases Nat.lt_or_eq_of_le below with lower | same
      · exact inductionHypothesis (by omega) (.shallower follows)
      · rw [same]; exact follows

/-- Both start symbols' follow holds the end of input. -/
theorem relationFollow_start_ends {dialect : Dialect} {start : Nonterminal}
    (startSymbol : isStartSymbol start = true) :
    (relationFollow dialect start).has 53 = true := by
  cases dialect <;> cases start <;> first | decide | simp [isStartSymbol] at startSymbol

/-- Where what follows a place goes on, under `Follows`, its input
begins with a shape of the place's lookahead set. -/
theorem Continued.lookaheadSet {dialect : Dialect} {start owner : Nonterminal}
    (startEnds : (relationFollow dialect start).has 53 = true) {later : List Item}
    {middle : List GrammarToken} {ownerDepth : Nat}
    (continued : Continued dialect (Follows dialect start) owner later middle
      ownerDepth) :
    (lookaheadSet dialect owner later).has (headShape middle) = true := by
  obtain ⟨rest, children, derived, -, follows⟩ := continued
  exact lookaheadSet_has derived (follows_accounted startEnds follows)

end FormalModel.Grammar
