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
  | .compilationUnit => ⟨4470948531078823934, false⟩
  | .languageId => ⟨4467570831358296062, false⟩
  | .classCategory => ⟨3377699720527872, false⟩
  | .classDeclaration => ⟨1006632960, false⟩
  | .inheritanceListAndOrBody => ⟨4467570849611907070, false⟩
  | .inheritanceClause => ⟨4467570831358296062, false⟩
  | .inheritancePrefix => ⟨28, false⟩
  | .message => ⟨4467604916252180478, false⟩
  | .mixinApplications => ⟨70368744177664, false⟩
  | .classBody => ⟨18253611008, false⟩
  | .classHeader => ⟨4494463808861110270, true⟩
  | .instanceSide => ⟨4467604916252180478, true⟩
  | .nestedClass => ⟨1006632960, false⟩
  | .classSide => ⟨4467604916252180478, true⟩
  | .slotSection => ⟨3298534883328, false⟩
  | .slotDefinition => ⟨4467570831358296062, false⟩
  | .slotName => ⟨4467570831358296062, false⟩
  | .lazySlot => ⟨939524128, false⟩
  | .method => ⟨4467604916252180478, false⟩
  | .messagePattern => ⟨4467604916252180478, false⟩
  | .keywordPattern => ⟨4467570831375073278, false⟩
  | .binaryPattern => ⟨34084877107200, false⟩
  | .unaryPattern => ⟨4467570831358296062, false⟩
  | .parameter => ⟨4467570831358296062, false⟩
  | .returnType => ⟨68721573888, false⟩
  | .type => ⟨8796093022208, false⟩
  | .typeExpr => ⟨4467570853906874366, false⟩
  | .typeTerm => ⟨4467570853906874366, false⟩
  | .typeFactor => ⟨4467570853906874366, false⟩
  | .typePrimary => ⟨4467570831358296062, false⟩
  | .typeArguments => ⟨4294967296, false⟩
  | .tupleType => ⟨21474836480, false⟩
  | .blockType => ⟨21474836480, false⟩
  | .nonEmptyBlockArgList => ⟨549755813888, false⟩
  | .blockArgTypes => ⟨4467570853923651582, false⟩
  | .keywordTerm => ⟨4467570853923651582, false⟩
  | .blockReturnType => ⟨4467570853906874366, false⟩
  | .classTypeParameters => ⟨8800387989504, false⟩
  | .typeParameterDecl => ⟨4294967296, false⟩
  | .typeParameter => ⟨4467570831358296062, false⟩
  | .selectorTypeParameters => ⟨4294967296, false⟩
  | .whereClause => ⟨64, false⟩
  | .whereClauseEntry => ⟨4467570831391850494, false⟩
  | .setterBound => ⟨4467570853940428798, false⟩
  | .setterTerm => ⟨4467570853940428798, false⟩
  | .inferenceExpr => ⟨4467604916252180478, false⟩
  | .argInferenceExpr => ⟨128, false⟩
  | .receiverTypeInferenceExpr => ⟨512, false⟩
  | .returnTypeInferenceExpr => ⟨1024, false⟩
  | .messageInferenceExpr => ⟨4467604916252180478, false⟩
  | .messageSelector => ⟨4467604916252180478, false⟩
  | .genericKeyword => ⟨4467570831358296062, false⟩
  | .genericKeywordMessage => ⟨4467711568846651390, false⟩
  | .genericKeywordPattern => ⟨4467570831358296062, false⟩
  | .keywordArgument => ⟨4494319772787539966, false⟩
  | .codeBody => ⟨4494463877580587006, true⟩
  | .statements => ⟨4494460579045703678, true⟩
  | .expression => ⟨4494460510326226942, false⟩
  | .sendExpression => ⟨4494460510292672510, false⟩
  | .messages => ⟨4467745653740535806, false⟩
  | .unaryMessage => ⟨4467711568846651390, false⟩
  | .binaryMessage => ⟨174822365462528, false⟩
  | .keywordMessage => ⟨4467711568863428606, false⟩
  | .binaryOperator => ⟨34084877107200, false⟩
  | .doubleBarSelector => ⟨2199023255552, false⟩
  | .specialToken => ⟨34084877107200, false⟩
  | .cascade => ⟨274877906944, false⟩
  | .primary => ⟨4494319772787539966, false⟩
  | .literal => ⟨8734541846048768, false⟩
  | .number => ⟨844424930263040, false⟩
  | .outerSend => ⟨4, false⟩
  | .tuple => ⟨21474836480, false⟩
  | .block => ⟨21474836480, false⟩
  | .pattern => ⟨8796093022208, false⟩
  | .patternLiteral => ⟨8725745752997888, false⟩
  | .patternValue => ⟨8734541846315008, false⟩
  | .objectLiteral => ⟨4467570849611907070, false⟩
  | .classFactory => ⟨4467604916252180478, false⟩
  | .clauseUnaryMessage => ⟨4467711568846651390, false⟩
  | .clauseBinaryMessage => ⟨174822365462528, false⟩
  | .clauseKeywordArgument => ⟨4494319772787539966, false⟩
  | .interpolation => ⟨18014398509481984, false⟩
  | .receiverClause => ⟨4467570832432037886, false⟩
  | .implicitKeywordMessage => ⟨2161868559649705954, false⟩
  | .implicitGenericKeyword => ⟨2161727822144573410, false⟩

/-- What a derivation of each nonterminal may begin with in Newspeak3:
the least solution of its alternatives alone (`dialectLookahead`). -/
def relationLookaheadNewspeak3 : Nonterminal → Lookahead
  | .compilationUnit => ⟨4470948531078823934, false⟩
  | .languageId => ⟨4467570831358296062, false⟩
  | .classCategory => ⟨3377699720527872, false⟩
  | .classDeclaration => ⟨1006632960, false⟩
  | .inheritanceListAndOrBody => ⟨4467570832432037886, false⟩
  | .inheritanceClause => ⟨4467570831358296062, false⟩
  | .inheritancePrefix => ⟨28, false⟩
  | .message => ⟨4467604916252180478, false⟩
  | .mixinApplications => ⟨70368744177664, false⟩
  | .classBody => ⟨1073741824, false⟩
  | .classHeader => ⟨4476449410351628286, true⟩
  | .instanceSide => ⟨4467604916252180478, true⟩
  | .nestedClass => ⟨1006632960, false⟩
  | .classSide => ⟨4467604916252180478, true⟩
  | .slotSection => ⟨3298534883328, false⟩
  | .slotDefinition => ⟨4467570831358296062, false⟩
  | .slotName => ⟨4467570831358296062, false⟩
  | .lazySlot => ⟨939524128, false⟩
  | .method => ⟨4467604916252180478, false⟩
  | .messagePattern => ⟨4467604916252180478, false⟩
  | .keywordPattern => ⟨4467570831375073278, false⟩
  | .binaryPattern => ⟨34084877107200, false⟩
  | .unaryPattern => ⟨4467570831358296062, false⟩
  | .parameter => ⟨4467570831358296062, false⟩
  | .returnType => ⟨68719476736, false⟩
  | .type => ⟨8796093022208, false⟩
  | .typeExpr => ⟨4467570853906874366, false⟩
  | .typeTerm => ⟨4467570853906874366, false⟩
  | .typeFactor => ⟨4467570853906874366, false⟩
  | .typePrimary => ⟨4467570831358296062, false⟩
  | .typeArguments => ⟨4294967296, false⟩
  | .tupleType => ⟨17179869184, false⟩
  | .blockType => ⟨4294967296, false⟩
  | .nonEmptyBlockArgList => ⟨549755813888, false⟩
  | .blockArgTypes => ⟨4467570853923651582, false⟩
  | .keywordTerm => ⟨4467570853923651582, false⟩
  | .blockReturnType => ⟨4467570853906874366, false⟩
  | .classTypeParameters => ⟨8800387989504, false⟩
  | .typeParameterDecl => ⟨4294967296, false⟩
  | .typeParameter => ⟨4467570831358296062, false⟩
  | .selectorTypeParameters => ⟨4294967296, false⟩
  | .whereClause => ⟨64, false⟩
  | .whereClauseEntry => ⟨4467570831391850494, false⟩
  | .setterBound => ⟨4467570853940428798, false⟩
  | .setterTerm => ⟨4467570853940428798, false⟩
  | .inferenceExpr => ⟨4467604916252180478, false⟩
  | .argInferenceExpr => ⟨128, false⟩
  | .receiverTypeInferenceExpr => ⟨512, false⟩
  | .returnTypeInferenceExpr => ⟨1024, false⟩
  | .messageInferenceExpr => ⟨4467604916252180478, false⟩
  | .messageSelector => ⟨4467604916252180478, false⟩
  | .genericKeyword => ⟨4467570831358296062, false⟩
  | .genericKeywordMessage => ⟨4467711568846651390, false⟩
  | .genericKeywordPattern => ⟨4467570831358296062, false⟩
  | .keywordArgument => ⟨4476305374278057982, false⟩
  | .codeBody => ⟨4476449479071105022, true⟩
  | .statements => ⟨4476446180536221694, true⟩
  | .expression => ⟨4476446111816744958, false⟩
  | .sendExpression => ⟨4476446111783190526, false⟩
  | .messages => ⟨4467745653740535806, false⟩
  | .unaryMessage => ⟨4467711568846651390, false⟩
  | .binaryMessage => ⟨174822365462528, false⟩
  | .keywordMessage => ⟨4467711568863428606, false⟩
  | .binaryOperator => ⟨34084877107200, false⟩
  | .doubleBarSelector => ⟨2199023255552, false⟩
  | .specialToken => ⟨34084877107200, false⟩
  | .cascade => ⟨274877906944, false⟩
  | .primary => ⟨4476305374278057982, false⟩
  | .literal => ⟨8734537551081472, false⟩
  | .number => ⟨844424930263040, false⟩
  | .outerSend => ⟨4, false⟩
  | .tuple => ⟨17179869184, false⟩
  | .block => ⟨4294967296, false⟩
  | .pattern => ⟨8796093022208, false⟩
  | .patternLiteral => ⟨8725741458030592, false⟩
  | .patternValue => ⟨8734537551347712, false⟩
  | .objectLiteral => ⟨4467570832432037886, false⟩
  | .classFactory => ⟨4467604916252180478, false⟩
  | .clauseUnaryMessage => ⟨4467711568846651390, false⟩
  | .clauseBinaryMessage => ⟨174822365462528, false⟩
  | .clauseKeywordArgument => ⟨4476305374278057982, false⟩
  | .interpolation => ⟨18014398509481984, false⟩
  | .receiverClause => ⟨4467570831358296062, false⟩
  | .implicitKeywordMessage => ⟨2161868559649705954, false⟩
  | .implicitGenericKeyword => ⟨2161727822144573410, false⟩

/-- What a derivation of each nonterminal may begin with in
NewspeakNext: the least solution of its alternatives alone
(`dialectLookahead`). -/
def relationLookaheadNewspeakNext : Nonterminal → Lookahead
  | .compilationUnit => ⟨4470948531078823934, false⟩
  | .languageId => ⟨4467570831358296062, false⟩
  | .classCategory => ⟨3377699720527872, false⟩
  | .classDeclaration => ⟨1006632960, false⟩
  | .inheritanceListAndOrBody => ⟨144115205255725056, false⟩
  | .inheritanceClause => ⟨4467570831358296062, false⟩
  | .inheritancePrefix => ⟨28, false⟩
  | .message => ⟨4467604916252180478, false⟩
  | .mixinApplications => ⟨70368744177664, false⟩
  | .classBody => ⟨17179869184, false⟩
  | .classHeader => ⟨2188620799647416318, true⟩
  | .instanceSide => ⟨1006698528, true⟩
  | .nestedClass => ⟨1006632960, false⟩
  | .classSide => ⟨939589632, true⟩
  | .slotSection => ⟨3298534883328, false⟩
  | .slotDefinition => ⟨4467570831358296062, false⟩
  | .slotName => ⟨4467570831358296062, false⟩
  | .lazySlot => ⟨939524128, false⟩
  | .method => ⟨939589632, false⟩
  | .messagePattern => ⟨4467604916252180478, false⟩
  | .keywordPattern => ⟨4467570831375073278, false⟩
  | .binaryPattern => ⟨34084877107200, false⟩
  | .unaryPattern => ⟨4467570831358296062, false⟩
  | .parameter => ⟨4467570831358296062, false⟩
  | .returnType => ⟨2097152, false⟩
  | .type => ⟨8796093022208, false⟩
  | .typeExpr => ⟨4467570853906874366, false⟩
  | .typeTerm => ⟨4467570853906874366, false⟩
  | .typeFactor => ⟨4467570853906874366, false⟩
  | .typePrimary => ⟨4467570831358296062, false⟩
  | .typeArguments => ⟨4294967296, false⟩
  | .tupleType => ⟨4294967296, false⟩
  | .blockType => ⟨17179869184, false⟩
  | .nonEmptyBlockArgList => ⟨549755813888, false⟩
  | .blockArgTypes => ⟨4467570853923651582, false⟩
  | .keywordTerm => ⟨4467570853923651582, false⟩
  | .blockReturnType => ⟨4467570853906874366, false⟩
  | .classTypeParameters => ⟨8800387989504, false⟩
  | .typeParameterDecl => ⟨4294967296, false⟩
  | .typeParameter => ⟨4467570831358296062, false⟩
  | .selectorTypeParameters => ⟨4294967296, false⟩
  | .whereClause => ⟨64, false⟩
  | .whereClauseEntry => ⟨4467570831391850494, false⟩
  | .setterBound => ⟨4467570853940428798, false⟩
  | .setterTerm => ⟨4467570853940428798, false⟩
  | .inferenceExpr => ⟨4467604916252180478, false⟩
  | .argInferenceExpr => ⟨128, false⟩
  | .receiverTypeInferenceExpr => ⟨512, false⟩
  | .returnTypeInferenceExpr => ⟨1024, false⟩
  | .messageInferenceExpr => ⟨4467604916252180478, false⟩
  | .messageSelector => ⟨4467604916252180478, false⟩
  | .genericKeyword => ⟨4467570831358296062, false⟩
  | .genericKeywordMessage => ⟨4467711568846651390, false⟩
  | .genericKeywordPattern => ⟨4467570831358296062, false⟩
  | .keywordArgument => ⟨2188476763573846014, false⟩
  | .codeBody => ⟨4494463808861110270, true⟩
  | .statements => ⟨4494460510326226942, true⟩
  | .expression => ⟨2188617501112532990, false⟩
  | .sendExpression => ⟨2188617501078978558, false⟩
  | .messages => ⟨4467745653740535806, false⟩
  | .unaryMessage => ⟨4467711568846651390, false⟩
  | .binaryMessage => ⟨174822365462528, false⟩
  | .keywordMessage => ⟨4467711568863428606, false⟩
  | .binaryOperator => ⟨34084877107200, false⟩
  | .doubleBarSelector => ⟨2199023255552, false⟩
  | .specialToken => ⟨34084877107200, false⟩
  | .cascade => ⟨274877906944, false⟩
  | .primary => ⟨2188476763573846014, false⟩
  | .literal => ⟨8734524666179584, false⟩
  | .number => ⟨844424930263040, false⟩
  | .outerSend => ⟨4, false⟩
  | .tuple => ⟨4294967296, false⟩
  | .block => ⟨17179869184, false⟩
  | .pattern => ⟨8796093022208, false⟩
  | .patternLiteral => ⟨8725728573128704, false⟩
  | .patternValue => ⟨8734524666445824, false⟩
  | .objectLiteral => ⟨576460752303423488, false⟩
  | .classFactory => ⟨4467604916252180478, false⟩
  | .clauseUnaryMessage => ⟨4467711568846651390, false⟩
  | .clauseBinaryMessage => ⟨174822365462528, false⟩
  | .clauseKeywordArgument => ⟨2188476763573846014, false⟩
  | .interpolation => ⟨18014398509481984, false⟩
  | .receiverClause => ⟨4467570832432037886, false⟩
  | .implicitKeywordMessage => ⟨2161868559649705954, false⟩
  | .implicitGenericKeyword => ⟨2161727822144573410, false⟩

/-- What a derivation of each nonterminal may begin with in a dialect,
computed once a dialect and checked closed under every constructor of
`Derives` (`dialect_derives_accounted`). A dialect's first shapes are
its own where a word one reserves is a name in the other: NewspeakNext's
`return` begins no expression, Newspeak3's may
(`r[syntax.next.return]`). -/
def dialectLookahead : Dialect → Nonterminal → Lookahead
  | .newspeak3 => relationLookaheadNewspeak3
  | .newspeakNext => relationLookaheadNewspeakNext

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

/-- Every derivation of a nonterminal in a dialect begins as
`dialectLookahead` says: the kernel checks each dialect's table closed
under each constructor. -/
theorem dialect_derives_accounted (dialect : Dialect) :
    ∀ size, NodesAccounted (dialectLookahead dialect) dialect size := by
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

/-- A derivation of an item list in a dialect begins with one of its
first shapes in that dialect, or reads nothing. -/
theorem DerivesItems.dialectAccounted {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect items input rest children) :
    (itemsLookahead (dialectLookahead dialect) items).Accounts input rest :=
  DerivesItems.accounted (dialect_derives_accounted dialect (children.walkWeight + 1)) derived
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
    [[.terminal .accessModifier, .word "method", .rule .messagePattern, .token .leftBrace,
        .rule .codeBody, .token .rightBrace],
      [.word "method", .rule .messagePattern, .token .leftBrace, .rule .codeBody,
        .token .rightBrace]]
  | dialect, .primary =>
    [[.terminal (primaryNameTerminal dialect), .optional [.rule .typeArguments]],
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
  | .classDeclaration => 4611685468671574015
  | .inheritanceListAndOrBody => 4611685468671574015
  | .inheritanceClause => 70507256872960
  | .inheritancePrefix => 4467570831358296062
  | .message => 70507256872960
  | .mixinApplications => 4611685468671574015
  | .classBody => 4611685468671574015
  | .classHeader => 2147483648
  | .instanceSide => 2147483648
  | .nestedClass => 4467604918399664126
  | .classSide => 2147483648
  | .slotSection => 4611686018427387903
  | .slotDefinition => 4467574129893179390
  | .slotName => 4467613849750732798
  | .lazySlot => 4467604918399664126
  | .method => 4467604918399664126
  | .messagePattern => 4398046511104
  | .keywordPattern => 4466765987904
  | .binaryPattern => 4466765987904
  | .unaryPattern => 4466765987904
  | .parameter => 8315073462336
  | .returnType => 4398046511168
  | .type => 4467614468242800638
  | .typeExpr => 18324482686976
  | .typeTerm => 19698873270272
  | .typeFactor => 4467590530281897982
  | .typePrimary => 4467590530281897982
  | .typeArguments => 4584910621073473534
  | .tupleType => 4467590530281897982
  | .blockType => 4467590530281897982
  | .nonEmptyBlockArgList => 8589934592
  | .blockArgTypes => 1108101562368
  | .keywordTerm => 4467570853923651582
  | .blockReturnType => 8589934592
  | .classTypeParameters => 4467604916252180478
  | .typeParameterDecl => 4467604916252180478
  | .typeParameter => 8590458880
  | .selectorTypeParameters => 4466765987904
  | .whereClause => 4398046511104
  | .whereClauseEntry => 34360262656
  | .setterBound => 4467604916252180478
  | .setterTerm => 4467604916252180478
  | .inferenceExpr => 36507746304
  | .argInferenceExpr => 36507746304
  | .receiverTypeInferenceExpr => 36507746304
  | .returnTypeInferenceExpr => 36507746304
  | .messageInferenceExpr => 36507746304
  | .messageSelector => 2048
  | .genericKeyword => 4476305374278057982
  | .genericKeywordMessage => 117094048799391744
  | .genericKeywordPattern => 4466765987904
  | .keywordArgument => 117164417560346624
  | .codeBody => 9007209992159232
  | .statements => 9007209992159232
  | .expression => 117093772847742976
  | .sendExpression => 117093772847742976
  | .messages => 117093772847742976
  | .unaryMessage => 4584910071284105214
  | .binaryMessage => 4584910071284105214
  | .keywordMessage => 117094048799391744
  | .binaryOperator => 4476305374278057982
  | .doubleBarSelector => 4476305374278057982
  | .specialToken => 4476330663062011902
  | .cascade => 117093772847742976
  | .primary => 4584910071284105214
  | .literal => 4584910071284105214
  | .number => 4584910071284105214
  | .outerSend => 4584910071284105214
  | .tuple => 4584910071284105214
  | .block => 4584910071284105214
  | .pattern => 4584910071284105214
  | .patternLiteral => 17592207015936
  | .patternValue => 17592207015936
  | .objectLiteral => 0
  | .classFactory => 0
  | .clauseUnaryMessage => 4467745653723758590
  | .clauseBinaryMessage => 174822365462528
  | .clauseKeywordArgument => 0
  | .interpolation => 0
  | .receiverClause => 0
  | .implicitKeywordMessage => 0
  | .implicitGenericKeyword => 4476305374278057982

/-- `relationFollow`'s table in NewspeakNext. -/
def relationFollowNewspeakNext : Nonterminal → ShapeSet
  | .compilationUnit => 9007199254740992
  | .languageId => 3377700727160832
  | .classCategory => 1006632960
  | .classDeclaration => 4611685468671574015
  | .inheritanceListAndOrBody => 4611685468671574015
  | .inheritanceClause => 288300899514712064
  | .inheritancePrefix => 4467570831358296062
  | .message => 288300899514712064
  | .mixinApplications => 0
  | .classBody => 4611685468671574015
  | .classHeader => 34359738368
  | .instanceSide => 34359738368
  | .nestedClass => 35366436896
  | .classSide => 34359738368
  | .slotSection => 4611686018427387903
  | .slotDefinition => 4467574129893179390
  | .slotName => 4467613849750732798
  | .lazySlot => 35366436896
  | .method => 35366436896
  | .messagePattern => 144115205255725056
  | .keywordPattern => 144115205257822272
  | .binaryPattern => 144115205257822272
  | .unaryPattern => 144115205257822272
  | .parameter => 144119053565296704
  | .returnType => 144115205255725120
  | .type => 4467614416705290238
  | .typeExpr => 18324482686976
  | .typeTerm => 19698873270272
  | .typeFactor => 4467590530281897982
  | .typePrimary => 4467590530281897982
  | .typeArguments => 4584910637179600894
  | .tupleType => 4467590530281897982
  | .blockType => 4467590530281897982
  | .nonEmptyBlockArgList => 34359738368
  | .blockArgTypes => 1133871366144
  | .keywordTerm => 4467570853923651582
  | .blockReturnType => 34359738368
  | .classTypeParameters => 4467604933432049662
  | .typeParameterDecl => 4467604933432049662
  | .typeParameter => 8590458880
  | .selectorTypeParameters => 144115205257822272
  | .whereClause => 144115205255725056
  | .whereClauseEntry => 34360262656
  | .setterBound => 4467604916252180478
  | .setterTerm => 4467604916252180478
  | .inferenceExpr => 36507746304
  | .argInferenceExpr => 36507746304
  | .receiverTypeInferenceExpr => 36507746304
  | .returnTypeInferenceExpr => 36507746304
  | .messageInferenceExpr => 36507746304
  | .messageSelector => 2048
  | .genericKeyword => 4494319772787539966
  | .genericKeywordMessage => 117094047725649920
  | .genericKeywordPattern => 144115205257822272
  | .keywordArgument => 117094047742427136
  | .codeBody => 9007233614479360
  | .statements => 9007233614479360
  | .expression => 117093772847742976
  | .sendExpression => 117093772847742976
  | .messages => 117093772847742976
  | .unaryMessage => 4584839701466185726
  | .binaryMessage => 4584839701466185726
  | .keywordMessage => 117094047725649920
  | .binaryOperator => 4494319772787539966
  | .doubleBarSelector => 4494319772787539966
  | .specialToken => 4494345061571493886
  | .cascade => 117093772847742976
  | .primary => 4584910087390232574
  | .literal => 4584910087390232574
  | .number => 4584910087390232574
  | .outerSend => 4584910087390232574
  | .tuple => 4584910087390232574
  | .block => 4584910087390232574
  | .pattern => 4584910087390232574
  | .patternLiteral => 17592207015936
  | .patternValue => 17592207015936
  | .objectLiteral => 0
  | .classFactory => 144115205255725056
  | .clauseUnaryMessage => 4467816177103536126
  | .clauseBinaryMessage => 288475721896951808
  | .clauseKeywordArgument => 288300899531489280
  | .interpolation => 4584910087390232574
  | .receiverClause => 288230530770534400
  | .implicitKeywordMessage => 117093772847742976
  | .implicitGenericKeyword => 2188476763573846014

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
  if (itemsLookahead (dialectLookahead dialect) later).nullable then
    (itemsLookahead (dialectLookahead dialect) later).first ||| relationFollow dialect owner
  else (itemsLookahead (dialectLookahead dialect) later).first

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
  rcases DerivesItems.dialectAccounted derived with first | ⟨nullable, same⟩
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
