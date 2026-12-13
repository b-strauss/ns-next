import FormalModel.Grammar.FirstFollow
import FormalModel.Grammar.Starts

/-!
# The lockstep clause

`docs/design/formal-model.md`, "The lockstep clause": what the PEG may
do by its first token (`grammarStarts`, `failsChecked`), and the clause
of the residue's check that looks further -- it runs an earlier PEG
alternative, or an expression a repetition, an optional part or a
predicate tries, step by step against the derivation of what follows,
reading every terminal both read and every nonterminal of the types
both call by the induction's hypothesis (`CallsComplete`), until the
PEG surely fails, declines or succeeds (`lockstep`,
`lockstep_sound`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- What each nonterminal of the PEG may do by its first token: the
least solution over both dialects' tables, checked closed
(`grammarStarts_closed`). -/
def grammarStarts : Nonterminal → Starts
  | .compilationUnit => ⟨3377700727291902, 3377700727291902, 3377700727291902, true⟩
  | .languageId => ⟨1006764030, 1006764030, 0, false⟩
  | .classCategory => ⟨3377699720527872, 3377699720527872, 0, false⟩
  | .classDeclaration => ⟨1006632960, 1006632960, 1006632960, true⟩
  | .inheritanceListAndOrBody => ⟨2080505854, 2080505854, 2080505854, true⟩
  | .inheritanceClause => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .inheritancePrefix => ⟨28, 28, 4, true⟩
  | .message => ⟨174823389003774, 174823389003774, 174823389003774, true⟩
  | .mixinApplications => ⟨70368744177664, 70368744177664, 70368744177664, true⟩
  | .classBody => ⟨1073741824, 1073741824, 1073741824, true⟩
  | .classHeader => ⟨18014398509481983, 8878580000096254, 9007059668303871, true⟩
  | .instanceSide => ⟨18014398509481983, 34085900648446, 34085900648446, true⟩
  | .nestedClass => ⟨1006632960, 1006632960, 1006632960, true⟩
  | .classSide => ⟨18014398509481983, 34085900648446, 34085900648446, true⟩
  | .slotSection => ⟨3298534883328, 3298534883328, 3298534883328, true⟩
  | .slotDefinition => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .slotName => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .lazySlot => ⟨939524128, 939524128, 939524128, true⟩
  | .method => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .messagePattern => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .keywordPattern => ⟨1023541246, 1023541246, 1023541246, true⟩
  | .binaryPattern => ⟨34084877107200, 34084877107200, 34084877107200, true⟩
  | .unaryPattern => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .parameter => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .returnType => ⟨68719476736, 68719476736, 68719476736, true⟩
  | .type => ⟨8796093022208, 8796093022208, 8796093022208, true⟩
  | .typeExpr => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typeTerm => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typeFactor => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .typePrimary => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .typeArguments => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .tupleType => ⟨17179869184, 17179869184, 17179869184, true⟩
  | .blockType => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .nonEmptyBlockArgList => ⟨549755813888, 549755813888, 549755813888, true⟩
  | .blockArgTypes => ⟨23572119550, 23572119550, 23572119550, true⟩
  | .keywordTerm => ⟨23572119550, 23572119550, 23555342334, true⟩
  | .blockReturnType => ⟨23555342334, 23555342334, 23555342334, true⟩
  | .classTypeParameters => ⟨8800387989504, 8800387989504, 8800387989504, true⟩
  | .typeParameterDecl => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .typeParameter => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .selectorTypeParameters => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .whereClause => ⟨64, 64, 64, true⟩
  | .whereClauseEntry => ⟨1040318462, 1040318462, 1040318462, true⟩
  | .setterBound => ⟨23588896766, 23588896766, 23555342334, true⟩
  | .setterTerm => ⟨23588896766, 23588896766, 23555342334, true⟩
  | .inferenceExpr => ⟨18014398509481983, 34085900648446, 18014398509481983, true⟩
  | .argInferenceExpr => ⟨128, 128, 128, true⟩
  | .receiverTypeInferenceExpr => ⟨512, 512, 0, false⟩
  | .returnTypeInferenceExpr => ⟨1024, 1024, 1024, true⟩
  | .messageInferenceExpr => ⟨34085900648446, 34085900648446, 34085900648446, true⟩
  | .messageSelector => ⟨34085900648446, 34085900648446, 0, false⟩
  | .genericKeyword => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .genericKeywordMessage => ⟨140738495119358, 140738495119358, 140738495119358, true⟩
  | .genericKeywordPattern => ⟨1006764030, 1006764030, 1006764030, true⟩
  | .keywordArgument => ⟨18014398509481983, 8734543926525950, 18014398509481983, true⟩
  | .codeBody => ⟨18014398509481983, 8878648719572990, 18014398509481983, true⟩
  | .statements => ⟨18014398509481983, 8875350184689662, 18014398509481983, true⟩
  | .expression => ⟨18014398509481983, 8875281465212926, 18014398509481983, true⟩
  | .sendExpression => ⟨18014398509481983, 8875281431658494, 18014398509481983, true⟩
  | .messages => ⟨174823389003774, 174823389003774, 174823389003774, true⟩
  | .unaryMessage => ⟨140738495119358, 140738495119358, 140738495119358, true⟩
  | .binaryMessage => ⟨174822365462528, 174822365462528, 174822365462528, true⟩
  | .keywordMessage => ⟨140738511896574, 140738511896574, 140738511896574, true⟩
  | .binaryOperator => ⟨34084877107200, 34084877107200, 0, false⟩
  | .doubleBarSelector => ⟨2199023255552, 2199023255552, 0, false⟩
  | .specialToken => ⟨34084877107200, 34084877107200, 0, false⟩
  | .cascade => ⟨274877906944, 274877906944, 274877906944, true⟩
  | .primary => ⟨18014398509481983, 8734543926525950, 18014398509481983, true⟩
  | .literal => ⟨8734537551081472, 8734537551081472, 8813272920064, true⟩
  | .number => ⟨844424930263040, 844424930263040, 0, false⟩
  | .outerSend => ⟨18014398509481983, 4, 18014398509481983, true⟩
  | .tuple => ⟨17179869184, 17179869184, 17179869184, true⟩
  | .block => ⟨4294967296, 4294967296, 4294967296, true⟩
  | .pattern => ⟨8796093022208, 8796093022208, 8796093022208, true⟩
  | .patternLiteral => ⟨8725741458030592, 8725741458030592, 17179869184, true⟩
  | .patternValue => ⟨8734537551347712, 8734537551347712, 8813272891392, true⟩
  | .objectLiteral => ⟨2080505854, 2080505854, 2080505854, true⟩

/-- Whether `grammarStarts` is closed under a table's productions. -/
def startsClosedCheck (dialect : Dialect) : Bool :=
  allNonterminals.all fun nonterminal =>
    (alternativesStarts grammarStarts (nullableNonterminals (grammarTable dialect))
      (grammarTable dialect nonterminal).alternativesOf.1).within (grammarStarts nonterminal)

theorem startsClosedCheck_holds :
    startsClosedCheck .newspeak3 = true ∧ startsClosedCheck .newspeakNext = true := by decide

theorem grammarStarts_closed (dialect : Dialect) :
    StartsClosed (grammarTable dialect) grammarStarts (nullableNonterminals (grammarTable dialect)) := by
  intro nonterminal
  have closed : startsClosedCheck dialect = true := by
    cases dialect
    · exact startsClosedCheck_holds.1
    · exact startsClosedCheck_holds.2
  exact List.all_eq_true.mp closed nonterminal (List.mem_of_getElem? (allNonterminals_index nonterminal))

/-- Whether `expression` surely fails wherever the rest of an
alternative of `owner`, `later`, may go on: no shape it may do anything
but fail at begins that rest. -/
def failsChecked (dialect : Dialect) (owner : Nonterminal) (expression : PegExpression)
    (later : List Item) : Bool :=
  ShapeSet.disjoint (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
    expression).mayNotFail
    (lookaheadSet owner later)

/-- What the first-token check settles at a shape of the lookahead, at
any depth. -/
theorem fails_of_checked_at {dialect : Dialect} {tokens : Array GrammarToken} {owner : Nonterminal}
    {expression : PegExpression} {later : List Item}
    {position : Position} {depth : Nat}
    (checked : failsChecked dialect owner expression later = true)
    (member : (lookaheadSet owner later).has (shapeAt tokens position) = true) :
    Evaluates (grammarTable dialect) tokens expression position depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  rw [← obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)]
  exact evaluated


/-! ## Where the items' nonterminals stand -/

theorem occurrencesInItems_append : (first second later : List Item) →
    occurrencesInItems (first ++ second) later =
      occurrencesInItems first (second ++ later) ++ occurrencesInItems second later
  | [], _, _ => by simp [occurrencesInItems]
  | item :: first, second, later => by
    simp only [List.cons_append, occurrencesInItems, occurrencesInItems_append first second later,
      List.append_assoc]

/-- A place found with more after the items: the place found without
it, the more appended to what follows. -/
def shiftPlace (later : List Item) (place : Nonterminal × List Item) : Nonterminal × List Item :=
  (place.1, place.2 ++ later)

mutual

theorem occurrencesInItem_shift : (item : Item) → (after later : List Item) →
    occurrencesInItem item (after ++ later) =
      (occurrencesInItem item after).map (shiftPlace later)
  | .terminal _, _, _ => rfl
  | .symbol _, _, _ => rfl
  | .optional inner, after, later => occurrencesInItems_shift inner after later
  | .many inner, after, later => by
    simp only [occurrencesInItem]
    exact occurrencesInItems_shift inner (.many inner :: after) later
  | .choice alternatives, after, later => occurrencesInItemAlternatives_shift alternatives after later
  | .touching inner, after, later => occurrencesInItems_shift inner after later
  | .followedBy _, _, _ => rfl

theorem occurrencesInItems_shift : (items : List Item) → (after later : List Item) →
    occurrencesInItems items (after ++ later) =
      (occurrencesInItems items after).map (shiftPlace later)
  | [], _, _ => rfl
  | item :: items, after, later => by
    simp only [occurrencesInItems, List.map_append]
    rw [← occurrencesInItem_shift item (items ++ after) later, List.append_assoc,
      occurrencesInItems_shift items after later]

theorem occurrencesInItemAlternatives_shift : (alternatives : List (List Item)) →
    (after later : List Item) →
    occurrencesInItemAlternatives alternatives (after ++ later) =
      (occurrencesInItemAlternatives alternatives after).map (shiftPlace later)
  | [], _, _ => rfl
  | alternative :: alternatives, after, later => by
    simp only [occurrencesInItemAlternatives, List.map_append]
    rw [occurrencesInItems_shift alternative after later,
      occurrencesInItemAlternatives_shift alternatives after later]

end

/-- A place with items after it is a place without them, the items
appended to what follows. -/
theorem occurrencesInItems_later {items later : List Item} {place : Nonterminal × List Item}
    (member : place ∈ occurrencesInItems items later) :
    ∃ found ∈ occurrencesInItems items [], place = shiftPlace later found := by
  have shifted := occurrencesInItems_shift items [] later
  rw [List.nil_append] at shifted
  rw [shifted, List.mem_map] at member
  obtain ⟨found, inside, same⟩ := member
  exact ⟨found, inside, same.symm⟩

theorem occurrencesInItemAlternatives_mem {alternative later : List Item}
    {place : Nonterminal × List Item} :
    {alternatives : List (List Item)} → alternative ∈ alternatives →
      place ∈ occurrencesInItems alternative later →
        place ∈ occurrencesInItemAlternatives alternatives later
  | _ :: _, .head _, found => List.mem_append_left _ found
  | _ :: _, .tail _ member, found =>
    List.mem_append_right _ (occurrencesInItemAlternatives_mem member found)

mutual

/-- Every place among an expression's erased items is a place
`OccursIn` finds, at some placement. -/
theorem OccursIn.of_items : (expression : PegExpression) → {later : List Item} →
    {placement : Placement} → {called : Nonterminal} → {after : List Item} →
    (called, after) ∈ occurrencesInItems expression.items later →
      ∃ placed, OccursIn expression later placement called after placed
  | .terminal _, _, _, _, _, member => by simp [PegExpression.items, occurrencesInItems,
      occurrencesInItem] at member
  | .nonterminal _, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil, List.mem_singleton, Prod.mk.injEq] at member
    obtain ⟨rfl, rfl⟩ := member
    exact ⟨_, .nonterminal⟩
  | .sequence parts, _, _, _, _, member => OccursIn.of_itemsOfSequence parts member
  | .choice alternatives, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil] at member
    obtain ⟨alternative, inside, placed, occurs⟩ :=
      OccursIn.of_itemsOfAlternatives alternatives member
    exact ⟨placed, .choice inside occurs⟩
  | .labeledChoice alternatives, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil] at member
    obtain ⟨alternative, inside, placed, occurs⟩ :=
      OccursIn.of_itemsOfAlternatives alternatives member
    exact ⟨placed, .labeledChoice inside occurs⟩
  | .star inner, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil] at member
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .star occurs⟩
  | .plus inner, later, _, _, _, member => by
    simp only [PegExpression.items] at member
    rw [occurrencesInItems_append] at member
    simp only [occurrencesInItems, occurrencesInItem, List.singleton_append, List.nil_append,
      List.append_nil, List.mem_append, or_self] at member
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .plus occurs⟩
  | .optional inner, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil] at member
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .optional occurs⟩
  | .notFollowedBy _, _, _, _, _, member => by
    simp [PegExpression.items, occurrencesInItems] at member
  | .followedBy _, _, _, _, _, member => by
    simp [PegExpression.items, occurrencesInItems] at member
  | .throwing inner _, _, _, _, _, member => by
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .throwing occurs⟩
  | .touching inner, _, _, _, _, member => by
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.nil_append,
      List.append_nil] at member
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .touching occurs⟩
  | .level inner, _, _, _, _, member => by
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .level occurs⟩
  | .opensLevel inner, _, _, _, _, member => by
    obtain ⟨placed, occurs⟩ := OccursIn.of_items inner member
    exact ⟨placed, .opensLevel occurs⟩

theorem OccursIn.of_itemsOfSequence : (parts : List PegExpression) → {later : List Item} →
    {placement : Placement} → {called : Nonterminal} → {after : List Item} →
    (called, after) ∈ occurrencesInItems (PegExpression.itemsOfSequence parts) later →
      ∃ placed, OccursIn (.sequence parts) later placement called after placed
  | [], _, _, _, _, member => by simp [PegExpression.itemsOfSequence, occurrencesInItems] at member
  | part :: parts, _, _, _, _, member => by
    simp only [PegExpression.itemsOfSequence] at member
    rw [occurrencesInItems_append, List.mem_append] at member
    rcases member with head | tail
    · obtain ⟨placed, occurs⟩ := OccursIn.of_items part head
      exact ⟨placed, .sequenceHead occurs⟩
    · obtain ⟨placed, occurs⟩ := OccursIn.of_itemsOfSequence parts tail
      exact ⟨placed, .sequenceTail occurs⟩

theorem OccursIn.of_itemsOfAlternatives : (alternatives : List PegExpression) →
    {later : List Item} → {placement : Placement} → {called : Nonterminal} →
    {after : List Item} →
    (called, after) ∈ occurrencesInItemAlternatives
      (PegExpression.itemsOfAlternatives alternatives) later →
      ∃ alternative ∈ alternatives, ∃ placed,
        OccursIn alternative later placement called after placed
  | [], _, _, _, _, member => by
    simp [PegExpression.itemsOfAlternatives, occurrencesInItemAlternatives] at member
  | alternative :: alternatives, _, _, _, _, member => by
    simp only [PegExpression.itemsOfAlternatives, occurrencesInItemAlternatives,
      List.mem_append] at member
    rcases member with head | tail
    · obtain ⟨placed, occurs⟩ := OccursIn.of_items alternative head
      exact ⟨alternative, .head _, placed, occurs⟩
    · obtain ⟨other, inside, placed, occurs⟩ := OccursIn.of_itemsOfAlternatives alternatives tail
      exact ⟨other, .tail _ inside, placed, occurs⟩

end

/-! ## What the derivation of the items unfolds to -/

/-- Every place among `items` is one `Follows` follows, the items
deriving up to `final` from `depth` on: what the items after the place
derive, followed by `final`. -/
def Followed (dialect : Dialect) (start : Nonterminal) (depth : Nat) (final : List GrammarToken)
    (items : List Item) : Prop :=
  ∀ called after, (called, after) ∈ occurrencesInItems items [] →
    ∀ middle children, DerivesItems dialect after middle final children →
      ShallowAt depth children.toList → Follows dialect start called depth middle

theorem Followed.of_subset {dialect : Dialect} {start : Nonterminal} {depth : Nat}
    {final : List GrammarToken} {smaller larger : List Item}
    (subset : ∀ place ∈ occurrencesInItems smaller [], place ∈ occurrencesInItems larger [])
    (followed : Followed dialect start depth final larger) :
    Followed dialect start depth final smaller :=
  fun called after member => followed called after (subset _ member)

/-- A part placed `levels` deep runs that deep. -/
theorem Placement.allows_levels (placement : Placement) (depth : Nat) :
    placement.Allows depth (depth + placement.levels) := by
  unfold Placement.Allows
  split <;> omega

/-- Whether a nonterminal has an alternative at a PEG point. -/
def hasPoint : Nonterminal → Bool
  | .compilationUnit | .languageId | .classDeclaration | .inheritanceClause | .slotSection
  | .slotDefinition | .instanceSide | .lazySlot | .method | .primary | .doubleBarSelector => true
  | _ => false

theorem pegPoint_of_hasPoint {nonterminal : Nonterminal} (alternative : Nat)
    (without : hasPoint nonterminal = false) : pegPoint nonterminal alternative = false := by
  cases nonterminal <;> simp_all [hasPoint, pegPoint]

/-- Whether the clause unfolds a derivation of a nonterminal: one with
no PEG point, or one whose points' constructors `pointItems` lists in
full -- a class declaration, a primary, a method and a lazy slot. -/
def unfoldable : Nonterminal → Bool
  | .classDeclaration | .primary | .method | .lazySlot => true
  | nonterminal => !hasPoint nonterminal

/-- The erased items of a nonterminal's alternatives that are no PEG
point. -/
def plainUnfoldings (dialect : Dialect) (nonterminal : Nonterminal) : List (List Item) :=
  let alternatives := (grammarTable dialect nonterminal).alternativesOf.1
  (List.range alternatives.length).filterMap fun index =>
    if pegPoint nonterminal index then none else (alternatives[index]?).map PegExpression.items

/-- What a derivation of a nonterminal unfolds to: the items of an
alternative that is no PEG point, or of a point's constructor. -/
def unfoldings (dialect : Dialect) (nonterminal : Nonterminal) : List (List Item) :=
  plainUnfoldings dialect nonterminal ++ pointItems nonterminal

/-- A derivation of a nonterminal the clause unfolds derives one of its
unfoldings, with the node's children. -/
theorem Derives.unfold {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derived : Derives dialect nonterminal input rest tree)
    (can : unfoldable nonterminal = true) :
    ∃ items ∈ unfoldings dialect nonterminal, ∃ alternative children,
      tree = .node nonterminal alternative children ∧
        DerivesItems dialect items input rest children := by
  obtain ⟨alternative, children, rfl⟩ := derived.node_shape
  cases point : pegPoint nonterminal alternative with
  | false =>
    obtain ⟨expression, found, items⟩ := items_of_derives derived point
    refine ⟨expression.items, List.mem_append_left _ ?_, alternative, children, rfl, items⟩
    have inside := (List.getElem?_eq_some_iff.mp found).1
    exact List.mem_filterMap.mpr ⟨alternative, List.mem_range.mpr inside, by simp [point, found]⟩
  | true =>
    have listed : nonterminal = .classDeclaration ∨ nonterminal = .primary ∨
        nonterminal = .method ∨ nonterminal = .lazySlot := by
      cases nonterminal <;> simp_all [unfoldable, pegPoint_of_hasPoint alternative]
    rcases listed with rfl | rfl | rfl | rfl <;> cases derived <;>
      simp only [pegPoint, Bool.false_eq_true] at point <;>
      (refine ⟨_, List.mem_append_right _ ?_, _, _, rfl, by assumption⟩; simp [pointItems])

/-- Every place among an unfolding is followed: what the items after it
derive, followed by what the nonterminal it unfolds may leave. -/
theorem unfoldings_followed {dialect : Dialect} {start nonterminal called : Nonterminal}
    {items after : List Item} (member : items ∈ unfoldings dialect nonterminal)
    (place : (called, after) ∈ occurrencesInItems items [])
    {depth : Nat} {middle rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect after middle rest children)
    (shallow : ShallowAt depth children.toList)
    (follows : Follows dialect start nonterminal depth rest) :
    Follows dialect start called depth middle := by
  rcases List.mem_append.mp member with plain | point
  · obtain ⟨index, -, found⟩ := List.mem_filterMap.mp plain
    cases notPoint : pegPoint nonterminal index with
    | true => simp [notPoint] at found
    | false =>
      simp only [notPoint, Bool.false_eq_true, ↓reduceIte, Option.map_eq_some_iff] at found
      obtain ⟨expression, expressionFound, rfl⟩ := found
      obtain ⟨placed, occurs⟩ := OccursIn.of_items (placement := Placement.entry) expression place
      exact Follows.shallower_of_le _ (Nat.le_add_right _ _)
        (.plain expressionFound notPoint occurs derived shallow follows
          (placed.allows_levels depth))
  · exact Follows.shallower_of_le _ (Nat.le_add_right _ _)
      (.point point place derived shallow follows ((pointPlacement nonterminal).allows_levels depth))

/-! ## The types both read

The nonterminals of the types, which the clause reads by the
induction's hypothesis: none has a PEG point, a negative premise or a
condition of its own, and they call one another only, so that every
tree derived for one stands wherever it stands (`Derives.stands`). -/

/-- The nonterminals of the types. -/
def sharedNonterminals : List Nonterminal :=
  [.typeExpr, .typeTerm, .typeFactor, .typePrimary, .typeArguments, .tupleType, .blockType,
    .nonEmptyBlockArgList, .blockArgTypes, .keywordTerm, .blockReturnType]

/-- Whether no node of a nonterminal breaks a condition by itself. -/
def refusesNothing : Nonterminal → Bool
  | .parameter | .slotName | .classDeclaration | .inheritanceClause | .inheritancePrefix
  | .typeParameter | .classTypeParameters | .selectorTypeParameters | .unaryPattern
  | .outerSend | .expression | .unaryMessage | .compilationUnit | .objectLiteral | .literal
  | .patternLiteral | .argInferenceExpr => false
  | _ => true

theorem localRefusals_of_refusesNothing {nonterminal : Nonterminal} (alternative : Nat)
    (children : DerivationForest) (nothing : refusesNothing nonterminal = true) :
    localRefusals nonterminal alternative children = [] := by
  cases nonterminal <;> simp_all [refusesNothing, localRefusals, reservedWordRefused, numberRefused]

theorem hasPoint_of_hasNegativePremise {nonterminal : Nonterminal} {alternative : Nat}
    (premise : hasNegativePremise nonterminal alternative = true) : hasPoint nonterminal = true := by
  cases nonterminal <;> simp_all [hasNegativePremise, hasPoint]

/-- Whether the types are closed: each has no PEG point and refuses
nothing by itself, and every nonterminal its unfoldings call is one of
them. -/
def sharedClosedCheck (dialect : Dialect) : Bool :=
  sharedNonterminals.all fun nonterminal =>
    !hasPoint nonterminal && refusesNothing nonterminal &&
      (unfoldings dialect nonterminal).all fun items =>
        (occurrencesInItems items []).all fun place => sharedNonterminals.contains place.1

theorem sharedClosedCheck_holds :
    sharedClosedCheck .newspeak3 = true ∧ sharedClosedCheck .newspeakNext = true := by decide

theorem sharedClosed {dialect : Dialect} {nonterminal : Nonterminal}
    (member : nonterminal ∈ sharedNonterminals) :
    hasPoint nonterminal = false ∧ refusesNothing nonterminal = true ∧
      ∀ items ∈ unfoldings dialect nonterminal, ∀ place ∈ occurrencesInItems items [],
        place.1 ∈ sharedNonterminals := by
  have checked : sharedClosedCheck dialect = true := by
    cases dialect
    · exact sharedClosedCheck_holds.1
    · exact sharedClosedCheck_holds.2
  have atMember := List.all_eq_true.mp checked nonterminal member
  simp only [Bool.and_eq_true, Bool.not_eq_true', List.all_eq_true, List.contains_iff_mem]
    at atMember
  exact ⟨atMember.1.1, atMember.1.2, atMember.2⟩

mutual

/-- Whether every node of a tree is of one of `nonterminals`. -/
def DerivationTree.within (nonterminals : List Nonterminal) : DerivationTree → Bool
  | .leaf _ => true
  | .node nonterminal _ children =>
    nonterminals.contains nonterminal && DerivationForest.within nonterminals children

/-- Whether every node of a forest's trees is of one of
`nonterminals`. -/
def DerivationForest.within (nonterminals : List Nonterminal) : DerivationForest → Bool
  | .nil => true
  | .cons head tail => head.within nonterminals && tail.within nonterminals

end

theorem DerivationForest.within_of_each {nonterminals : List Nonterminal} :
    (forest : DerivationForest) → (∀ tree ∈ forest.toList, tree.within nonterminals = true) →
      forest.within nonterminals = true
  | .nil, _ => rfl
  | .cons head tail, each => by
    simp only [DerivationForest.within, Bool.and_eq_true]
    exact ⟨each head (by simp [DerivationForest.toList]),
      DerivationForest.within_of_each tail fun tree member =>
        each tree (by simp [DerivationForest.toList, member])⟩

/-- Whether a nonterminal stands somewhere among items. -/
def Mentions (items : List Item) (nonterminal : Nonterminal) : Prop :=
  ∃ after, (nonterminal, after) ∈ occurrencesInItems items []

/-- Whether a nonterminal stands somewhere in an item. -/
def MentionsItem (item : Item) (nonterminal : Nonterminal) : Prop :=
  ∃ after, (nonterminal, after) ∈ occurrencesInItem item []

theorem mentions_later {items later : List Item} {nonterminal : Nonterminal} :
    (∃ after, (nonterminal, after) ∈ occurrencesInItems items later) ↔ Mentions items nonterminal := by
  have shifted := occurrencesInItems_shift items [] later
  rw [List.nil_append] at shifted
  simp only [Mentions, shifted, List.mem_map, shiftPlace, Prod.mk.injEq]
  constructor
  · rintro ⟨_, found, inside, rfl, -⟩
    exact ⟨found.2, inside⟩
  · rintro ⟨after, inside⟩
    exact ⟨_, _, inside, rfl, rfl⟩

theorem mentionsItem_later {item : Item} {later : List Item} {nonterminal : Nonterminal} :
    (∃ after, (nonterminal, after) ∈ occurrencesInItem item later) ↔
      MentionsItem item nonterminal := by
  have shifted := occurrencesInItem_shift item [] later
  rw [List.nil_append] at shifted
  simp only [MentionsItem, shifted, List.mem_map, shiftPlace, Prod.mk.injEq]
  constructor
  · rintro ⟨_, found, inside, rfl, -⟩
    exact ⟨found.2, inside⟩
  · rintro ⟨after, inside⟩
    exact ⟨_, _, inside, rfl, rfl⟩

theorem mentions_cons {item : Item} {items : List Item} {nonterminal : Nonterminal} :
    Mentions (item :: items) nonterminal ↔ MentionsItem item nonterminal ∨ Mentions items nonterminal
    := by
  rw [← mentionsItem_later (later := items ++ [])]
  simp only [Mentions, occurrencesInItems, List.mem_append, exists_or]

theorem mentions_append {first second : List Item} {nonterminal : Nonterminal} :
    Mentions (first ++ second) nonterminal ↔ Mentions first nonterminal ∨ Mentions second nonterminal
    := by
  rw [← mentions_later (items := first) (later := second ++ [])]
  simp only [Mentions, occurrencesInItems_append, List.mem_append, exists_or]

/-- Every tree a derivation of items reads is a terminal's leaf or a
derivation of a nonterminal the items mention. -/
theorem DerivesItems.trees {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect items input rest children) :
    ∀ tree ∈ children.toList, (∃ token, tree = .leaf token) ∨
      ∃ nonterminal treeInput treeRest, Mentions items nonterminal ∧
        Derives dialect nonterminal treeInput treeRest tree :=
  match derived with
  | .done => fun _ member => by cases member
  | .terminal _ later => fun tree member => by
    simp only [DerivationForest.toList, List.mem_cons] at member
    rcases member with rfl | inLater
    · exact .inl ⟨_, rfl⟩
    · rcases DerivesItems.trees later tree inLater with leaf | ⟨_, _, _, mentioned, derives⟩
      · exact .inl leaf
      · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .symbol derives later => fun tree member => by
    simp only [DerivationForest.toList, List.mem_cons] at member
    rcases member with rfl | inLater
    · exact .inr ⟨_, _, _, mentions_cons.mpr (.inl ⟨[], by simp [occurrencesInItem]⟩), derives⟩
    · rcases DerivesItems.trees later tree inLater with leaf | ⟨_, _, _, mentioned, derives⟩
      · exact .inl leaf
      · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .optionalPresent present later => fun tree member => by
    rw [DerivationForest.toList_append, List.mem_append] at member
    rcases member with inner | inLater
    · rcases DerivesItems.trees present tree inner with leaf | ⟨_, _, _, mentioned, derives⟩
      · exact .inl leaf
      · exact .inr ⟨_, _, _, mentions_cons.mpr (.inl mentioned), derives⟩
    · rcases DerivesItems.trees later tree inLater with leaf | ⟨_, _, _, mentioned, derives⟩
      · exact .inl leaf
      · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .optionalAbsent later => fun tree member => by
    rcases DerivesItems.trees later tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .followedBy _ later => fun tree member => by
    rcases DerivesItems.trees later tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .manyMore again => fun tree member => by
    rcases DerivesItems.trees again tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · refine .inr ⟨_, _, _, ?_, derives⟩
      rcases mentions_append.mp mentioned with inner | inLater
      · exact mentions_cons.mpr (.inl (mentionsItem_later (later := []).mp
          (mentions_later (later := [.many _]).mpr inner)))
      · exact inLater
  | .manyDone later => fun tree member => by
    rcases DerivesItems.trees later tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · exact .inr ⟨_, _, _, mentions_cons.mpr (.inr mentioned), derives⟩
  | .choiceFirst chosen => fun tree member => by
    rcases DerivesItems.trees chosen tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · refine .inr ⟨_, _, _, ?_, derives⟩
      rcases mentions_append.mp mentioned with ⟨after, inner⟩ | inLater
      · exact mentions_cons.mpr (.inl ⟨after, List.mem_append_left _ inner⟩)
      · exact mentions_cons.mpr (.inr inLater)
  | .choiceLater chosen => fun tree member => by
    rcases DerivesItems.trees chosen tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · refine .inr ⟨_, _, _, ?_, derives⟩
      rcases mentions_cons.mp mentioned with ⟨after, inner⟩ | inLater
      · exact mentions_cons.mpr (.inl ⟨after, List.mem_append_right _ inner⟩)
      · exact mentions_cons.mpr (.inr inLater)
  | .touching _ later => fun tree member => by
    rcases DerivesItems.trees later tree member with leaf | ⟨_, _, _, mentioned, derives⟩
    · exact .inl leaf
    · refine .inr ⟨_, _, _, ?_, derives⟩
      rcases mentions_append.mp mentioned with inner | inLater
      · exact mentions_cons.mpr (.inl inner)
      · exact mentions_cons.mpr (.inr inLater)
termination_by structural derived

/-- Every tree derived for a type has its nodes among the types. -/
theorem Derives.within {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derived : Derives dialect nonterminal input rest tree)
    (member : nonterminal ∈ sharedNonterminals) : tree.within sharedNonterminals = true := by
  suffices bounded : ∀ size nonterminal input rest tree, tree.walkWeight < size →
      nonterminal ∈ sharedNonterminals → Derives dialect nonterminal input rest tree →
        tree.within sharedNonterminals = true from
    bounded _ _ _ _ _ (Nat.lt_succ_self _) member derived
  intro size
  induction size with
  | zero => intro _ _ _ _ light; omega
  | succ size inductionHypothesis =>
    intro nonterminal input rest tree light member derived
    obtain ⟨noPoint, -, closed⟩ := sharedClosed (dialect := dialect) member
    have can : unfoldable nonterminal = true := by
      cases nonterminal <;> simp_all [unfoldable]
    obtain ⟨items, unfolded, alternative, children, rfl, itemsDerived⟩ := derived.unfold can
    simp only [DerivationTree.within, Bool.and_eq_true, List.contains_iff_mem]
    refine ⟨member, DerivationForest.within_of_each children fun child inside => ?_⟩
    have lighter := DerivationForest.walkWeight_lt_of_mem children inside
    simp only [DerivationTree.walkWeight] at light
    rcases itemsDerived.trees child inside with ⟨token, rfl⟩ | ⟨called, _, _, ⟨after, place⟩,
      calledDerived⟩
    · rfl
    · exact inductionHypothesis _ _ _ _ (by omega) (closed items unfolded _ place) calledDerived

mutual

theorem DerivationTree.premiseSites_of_within {nonterminals : List Nonterminal}
    (outside : ∀ nonterminal ∈ nonterminals, hasPoint nonterminal = false) :
    (tree : DerivationTree) → (input : List GrammarToken) →
      tree.within nonterminals = true → consumeAll input tree.frontier ≠ none →
        tree.premiseSites input = some []
  | .leaf _, _, _, _ => rfl
  | .node nonterminal alternative children, input, within, consumed => by
    simp only [DerivationTree.within, Bool.and_eq_true, List.contains_iff_mem] at within
    have noPremise : hasNegativePremise nonterminal alternative = false := by
      cases premise : hasNegativePremise nonterminal alternative
      · rfl
      · have point := hasPoint_of_hasNegativePremise premise
        simp [outside nonterminal within.1] at point
    simp only [DerivationTree.premiseSites,
      DerivationForest.premiseSites_of_within outside children input within.2 consumed,
      noPremise, Bool.false_eq_true, ↓reduceIte, Option.map_some]

theorem DerivationForest.premiseSites_of_within {nonterminals : List Nonterminal}
    (outside : ∀ nonterminal ∈ nonterminals, hasPoint nonterminal = false) :
    (forest : DerivationForest) → (input : List GrammarToken) →
      forest.within nonterminals = true → consumeAll input forest.frontier ≠ none →
        forest.premiseSites input = some []
  | .nil, _, _, _ => rfl
  | .cons head tail, input, within, consumed => by
    simp only [DerivationForest.within, Bool.and_eq_true] at within
    simp only [DerivationForest.frontier, consumeAll_append] at consumed
    cases headConsumed : consumeAll input head.frontier with
    | none => rw [headConsumed] at consumed; exact absurd rfl consumed
    | some after =>
      rw [headConsumed, Option.bind_some] at consumed
      simp only [DerivationForest.premiseSites,
        DerivationTree.premiseSites_of_within outside head input within.1 (by simp [headConsumed]),
        headConsumed, DerivationForest.premiseSites_of_within outside tail after within.2 consumed,
        Option.map_some, List.append_nil]

end

mutual

theorem DerivationTree.unrefusedNodes_of_within {nonterminals : List Nonterminal}
    (nothing : ∀ nonterminal ∈ nonterminals, refusesNothing nonterminal = true) :
    (tree : DerivationTree) → tree.within nonterminals = true → tree.unrefusedNodes = true
  | .leaf _, _ => rfl
  | .node nonterminal alternative children, within => by
    simp only [DerivationTree.within, Bool.and_eq_true, List.contains_iff_mem] at within
    simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true,
      localRefusals_of_refusesNothing alternative children (nothing nonterminal within.1),
      List.isEmpty_nil, true_and]
    exact DerivationForest.unrefusedNodes_of_within nothing children within.2

theorem DerivationForest.unrefusedNodes_of_within {nonterminals : List Nonterminal}
    (nothing : ∀ nonterminal ∈ nonterminals, refusesNothing nonterminal = true) :
    (forest : DerivationForest) → forest.within nonterminals = true → forest.unrefusedNodes = true
  | .nil, _ => rfl
  | .cons head tail, within => by
    simp only [DerivationForest.within, Bool.and_eq_true] at within
    simp only [DerivationForest.unrefusedNodes, Bool.and_eq_true]
    exact ⟨DerivationTree.unrefusedNodes_of_within nothing head within.1,
      DerivationForest.unrefusedNodes_of_within nothing tail within.2⟩

end

/-- Every tree derived for a type stands wherever it stands: none of
its nodes has a negative premise or a condition of its own. -/
theorem Derives.stands {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree} (tokens : Array GrammarToken)
    (depth : Nat) (derived : Derives dialect nonterminal input rest tree)
    (member : nonterminal ∈ sharedNonterminals) :
    Stands (validReadings tokens) dialect depth input tree := by
  have within := derived.within member
  refine ⟨Placed.of_premiseSites (fun _ _ _ _ _ reading => reading.1) tree input depth []
    (DerivationTree.premiseSites_of_within (fun _ inside => (sharedClosed (dialect := dialect)
      inside).1) tree input within (by simp [derived.consumes])) (by simp),
    DerivationTree.unrefusedNodes_of_within (fun _ inside => (sharedClosed (dialect := dialect)
      inside).2.1) tree within⟩

/-! ## A step of the derivation -/

/-- What the clause may unfold the first item of a derivation to: one
of these lists of items, wherever that item derives; none for a
terminal and a nonterminal it does not unfold. -/
def headSteps (dialect : Dialect) : Item → Option (List (List Item))
  | .symbol called => if unfoldable called then some (unfoldings dialect called) else none
  | .optional inner => some [inner, []]
  | .many inner => some [inner ++ [.many inner], []]
  | .choice alternatives => some alternatives
  | .touching inner => some [inner]
  | .followedBy _ => some [[]]
  | .terminal _ => none

/-- A forest whose every tree is no heavier and nests no deeper than
some tree of another. -/
def Smaller (smaller larger : DerivationForest) : Prop :=
  ∀ child ∈ smaller.toList, ∃ tree ∈ larger.toList,
    child.walkWeight ≤ tree.walkWeight ∧ nestingDepth child ≤ nestingDepth tree

theorem Smaller.refl (forest : DerivationForest) : Smaller forest forest :=
  fun child member => ⟨child, member, Nat.le_refl _, Nat.le_refl _⟩

/-- A choice derives one of its alternatives. -/
theorem DerivesItems.choice {dialect : Dialect} {later : List Item}
    {input rest : List GrammarToken} {children : DerivationForest} :
    {alternatives : List (List Item)} →
    DerivesItems dialect (.choice alternatives :: later) input rest children →
      ∃ alternative ∈ alternatives, DerivesItems dialect (alternative ++ later) input rest children
  | _, .choiceFirst chosen => ⟨_, .head _, chosen⟩
  | _, .choiceLater chosen => by
    obtain ⟨alternative, member, derived⟩ := DerivesItems.choice chosen
    exact ⟨alternative, .tail _ member, derived⟩

/-- A derivation of items whose first item the clause unfolds derives
one of its unfoldings in its place, with a forest no heavier and no
deeper. -/
theorem DerivesItems.step {dialect : Dialect} {head : Item} {tail : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    {replacements : List (List Item)}
    (derived : DerivesItems dialect (head :: tail) input rest children)
    (steps : headSteps dialect head = some replacements) :
    ∃ replaced ∈ replacements, ∃ replacedChildren,
      DerivesItems dialect (replaced ++ tail) input rest replacedChildren ∧
        Smaller replacedChildren children := by
  cases derived with
  | terminal => simp [headSteps] at steps
  | symbol derives later =>
    simp only [headSteps] at steps
    split at steps
    · rename_i can
      cases steps
      obtain ⟨items, member, alternative, nodeChildren, rfl, itemsDerived⟩ := derives.unfold can
      rename_i called _ _
      refine ⟨items, member, _, itemsDerived.append later, fun child inside => ?_⟩
      rw [DerivationForest.toList_append, List.mem_append] at inside
      rcases inside with inner | outer
      · have lighter := DerivationForest.walkWeight_lt_of_mem nodeChildren inner
        refine ⟨.node called alternative nodeChildren, by simp [DerivationForest.toList], ?_,
          nestingDepth_le_of_mem inner⟩
        simp only [DerivationTree.walkWeight]
        omega
      · exact ⟨child, by simp [DerivationForest.toList, outer], Nat.le_refl _, Nat.le_refl _⟩
    · cases steps
  | optionalPresent present later =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨_, by simp, _, present.append later, Smaller.refl _⟩
  | optionalAbsent later =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨[], by simp, _, later, Smaller.refl _⟩
  | manyMore again =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    refine ⟨_, List.mem_cons_self .., _, ?_, Smaller.refl _⟩
    simpa only [List.append_assoc, List.singleton_append] using again
  | manyDone later =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨[], by simp, _, later, Smaller.refl _⟩
  | choiceFirst chosen =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨_, .head _, _, chosen, Smaller.refl _⟩
  | choiceLater chosen =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    obtain ⟨alternative, member, alternativeDerived⟩ := DerivesItems.choice chosen
    exact ⟨alternative, .tail _ member, _, alternativeDerived, Smaller.refl _⟩
  | touching _ later =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨_, by simp, _, later, Smaller.refl _⟩
  | followedBy _ later =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    exact ⟨[], by simp, _, later, Smaller.refl _⟩

/-- An unfolding's places are followed where the item it replaces
was. -/
theorem Followed.step {dialect : Dialect} {start : Nonterminal} {depth : Nat}
    {final : List GrammarToken} {head : Item} {rest replaced : List Item}
    {replacements : List (List Item)}
    (steps : headSteps dialect head = some replacements) (member : replaced ∈ replacements)
    (followed : Followed dialect start depth final (head :: rest)) :
    Followed dialect start depth final (replaced ++ rest) := by
  have tail : ∀ place ∈ occurrencesInItems rest [],
      place ∈ occurrencesInItems (head :: rest) [] := fun _ inside =>
    List.mem_append_right _ inside
  cases head with
  | terminal => simp [headSteps] at steps
  | symbol called =>
    simp only [headSteps] at steps
    split at steps
    · cases steps
      intro placed after place middle children derived shallow
      rw [occurrencesInItems_append, List.mem_append] at place
      rcases place with inner | outer
      · obtain ⟨found, inside, same⟩ := occurrencesInItems_later inner
        simp only [shiftPlace, Prod.mk.injEq] at same
        obtain ⟨rfl, rfl⟩ := same
        obtain ⟨between, foundChildren, restChildren, foundDerived, restDerived, rfl⟩ :=
          derived.split _ _ rfl
        rw [DerivationForest.toList_append] at shallow
        have follows := followed called (rest ++ []) (by simp [occurrencesInItems,
          occurrencesInItem]) between restChildren restDerived
          (fun child inside => shallow child (List.mem_append_right _ inside))
        exact unfoldings_followed member inside foundDerived
          (fun child inside => shallow child (List.mem_append_left _ inside)) follows
      · exact followed placed after (tail _ outer) middle children derived shallow
    · cases steps
  | optional inner =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    simp only [List.mem_cons, List.not_mem_nil, or_false] at member
    refine Followed.of_subset (fun place inside => ?_) followed
    rcases member with rfl | rfl
    · rw [occurrencesInItems_append] at inside
      simpa [occurrencesInItems, occurrencesInItem] using inside
    · exact tail _ inside
  | many inner =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    simp only [List.mem_cons, List.not_mem_nil, or_false] at member
    refine Followed.of_subset (fun place inside => ?_) followed
    rcases member with rfl | rfl
    · rw [List.append_assoc, occurrencesInItems_append] at inside
      simp only [List.singleton_append, List.append_nil, List.mem_append] at inside
      simp only [occurrencesInItems, occurrencesInItem, List.append_nil, List.mem_append]
      rcases inside with inner | outer
      · exact .inl inner
      · simpa [occurrencesInItems, occurrencesInItem] using outer
    · exact tail _ inside
  | choice alternatives =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    refine Followed.of_subset (fun place inside => ?_) followed
    rw [occurrencesInItems_append, List.mem_append] at inside
    simp only [occurrencesInItems, occurrencesInItem, List.mem_append]
    rcases inside with inner | outer
    · exact .inl (occurrencesInItemAlternatives_mem member inner)
    · exact .inr outer
  | touching inner =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    simp only [List.mem_cons, List.not_mem_nil, or_false] at member
    subst member
    refine Followed.of_subset (fun place inside => ?_) followed
    rw [occurrencesInItems_append] at inside
    simpa [occurrencesInItems, occurrencesInItem] using inside
  | followedBy _ =>
    simp only [headSteps, Option.some.injEq] at steps
    subst steps
    simp only [List.mem_cons, List.not_mem_nil, or_false] at member
    subst member
    exact Followed.of_subset tail followed

/-! ## What the clause knows of the derivation -/

/-- What the clause knows of the items it runs the PEG against, from
`input` on: `chosen`, derived with children below the measure `size`,
then `later`, derived up to `final`, which the follow of `owner`
allows from `depth`; every tree nesting within the limit from `depth`
and every place followed. -/
def Laid (dialect : Dialect) (start owner : Nonterminal) (size depth : Nat)
    (chosen later : List Item) (input final : List GrammarToken) : Prop :=
  ∃ middle chosenChildren laterChildren,
    DerivesItems dialect chosen input middle chosenChildren ∧
      (∀ child ∈ chosenChildren.toList, child.walkWeight < size) ∧
      ShallowAt depth chosenChildren.toList ∧
      DerivesItems dialect later middle final laterChildren ∧
      ShallowAt depth laterChildren.toList ∧
      Follows dialect start owner depth final ∧
      Followed dialect start depth final (chosen ++ later)

section Laid

variable {dialect : Dialect} {start owner : Nonterminal} {size depth : Nat}
  {chosen later : List Item} {input final : List GrammarToken}

/-- The first shape of the input is one the items' lookahead allows. -/
theorem Laid.lookahead (startEnds : (relationFollow start).has 53 = true)
    (laid : Laid dialect start owner size depth chosen later input final) :
    (lookaheadSet owner (chosen ++ later)).has (headShape input) = true := by
  obtain ⟨_, _, _, chosenDerived, -, -, laterDerived, -, follows, -⟩ := laid
  exact lookaheadSet_has (chosenDerived.append laterDerived) (follows_accounted startEnds follows)

/-- The first item unfolded, in `chosen` while it lasts and in `later`
after it. -/
theorem Laid.step {head : Item} {replacements : List (List Item)}
    (laid : Laid dialect start owner size depth chosen later input final)
    (headed : (chosen ++ later).head? = some head)
    (steps : headSteps dialect head = some replacements) :
    ∃ replaced ∈ replacements,
      Laid dialect start owner size depth (if chosen.isEmpty then [] else replaced ++ chosen.tail)
        (if chosen.isEmpty then replaced ++ later.tail else later) input final := by
  obtain ⟨middle, chosenChildren, laterChildren, chosenDerived, light, chosenShallow,
    laterDerived, laterShallow, follows, followed⟩ := laid
  cases chosen with
  | nil =>
    cases chosenDerived
    cases later with
    | nil => cases headed
    | cons first laterRest =>
      simp only [List.nil_append, List.head?_cons, Option.some.injEq] at headed
      subst headed
      obtain ⟨replaced, member, replacedChildren, replacedDerived, smaller⟩ :=
        laterDerived.step steps
      refine ⟨replaced, member, _, .nil, replacedChildren, .done, by simp [DerivationForest.toList],
        by simp [ShallowAt, DerivationForest.toList], replacedDerived, fun child inside => ?_,
        follows, ?_⟩
      · obtain ⟨tree, treeInside, -, deeper⟩ := smaller child inside
        have := laterShallow tree treeInside
        omega
      · simpa using Followed.step steps member (by simpa using followed)
  | cons first chosenRest =>
    simp only [List.cons_append, List.head?_cons, Option.some.injEq] at headed
    subst headed
    obtain ⟨replaced, member, replacedChildren, replacedDerived, smaller⟩ :=
      chosenDerived.step steps
    refine ⟨replaced, member, middle, replacedChildren, laterChildren, by simpa using replacedDerived,
      fun child inside => ?_, fun child inside => ?_, laterDerived, laterShallow, follows, ?_⟩
    · obtain ⟨tree, treeInside, heavier, -⟩ := smaller child inside
      have := light tree treeInside
      omega
    · obtain ⟨tree, treeInside, -, deeper⟩ := smaller child inside
      have := chosenShallow tree treeInside
      omega
    · simpa using Followed.step (rest := chosenRest ++ later) steps member (by simpa using followed)

/-- The first item, a nonterminal, derived: its tree below the measure
where it stands in `chosen`, nesting within the limit, followed by an
input its follow allows, and the items after it from there on. -/
theorem Laid.symbol {called : Nonterminal}
    (laid : Laid dialect start owner size depth chosen later input final)
    (headed : (chosen ++ later).head? = some (.symbol called)) :
    ∃ after tree, Derives dialect called input after tree ∧
      (chosen ≠ [] → tree.walkWeight < size) ∧ depth + nestingDepth tree ≤ nestingLimit ∧
      Follows dialect start called depth after ∧
      Laid dialect start owner size depth (chosen.drop 1)
        (if chosen.isEmpty then later.drop 1 else later) after final := by
  obtain ⟨middle, chosenChildren, laterChildren, chosenDerived, light, chosenShallow,
    laterDerived, laterShallow, follows, followed⟩ := laid
  cases chosen with
  | nil =>
    cases chosenDerived
    cases later with
    | nil => cases headed
    | cons first laterRest =>
      simp only [List.nil_append, List.head?_cons, Option.some.injEq] at headed
      subst headed
      cases laterDerived with
      | symbol derives restDerived =>
        rename_i after tree restChildren
        have restShallow : ShallowAt depth restChildren.toList := fun child inside =>
          laterShallow child (by simp [DerivationForest.toList, inside])
        refine ⟨after, tree, derives, fun absurd => absurd rfl |>.elim,
          laterShallow tree (by simp [DerivationForest.toList]),
          followed called (laterRest ++ []) (by simp [occurrencesInItems, occurrencesInItem])
            after restChildren (by simpa using restDerived) restShallow,
          after, .nil, restChildren, .done, by simp [DerivationForest.toList],
          by simp [ShallowAt, DerivationForest.toList], by simpa using restDerived, restShallow,
          follows, ?_⟩
        exact Followed.of_subset (fun place inside =>
          List.mem_append_right _ (by simpa using inside)) followed
  | cons first chosenRest =>
    simp only [List.cons_append, List.head?_cons, Option.some.injEq] at headed
    subst headed
    cases chosenDerived with
    | symbol derives restDerived =>
      rename_i after tree restChildren
      have restShallow : ShallowAt depth restChildren.toList := fun child inside =>
        chosenShallow child (by simp [DerivationForest.toList, inside])
      have both := restDerived.append laterDerived
      refine ⟨after, tree, derives, fun _ => light tree (by simp [DerivationForest.toList]),
        chosenShallow tree (by simp [DerivationForest.toList]),
        followed called (chosenRest ++ later ++ []) (by simp [occurrencesInItems, occurrencesInItem])
          after _ (by simpa using both) ?_,
        middle, restChildren, laterChildren, by simpa using restDerived,
        fun child inside => light child (by simp [DerivationForest.toList, inside]), restShallow,
        laterDerived, laterShallow, follows, ?_⟩
      · rw [DerivationForest.toList_append]
        exact fun child inside => (List.mem_append.mp inside).elim (restShallow child)
          (laterShallow child)
      · exact Followed.of_subset (fun place inside =>
          List.mem_append_right _ (by simpa using inside)) followed

/-- The first item, a terminal, read: the token it matches, and the
items after it from where it leaves the input. -/
theorem Laid.terminal {read : Terminal}
    (laid : Laid dialect start owner size depth chosen later input final)
    (headed : (chosen ++ later).head? = some (.terminal read)) :
    ∃ after token, Matches read input after token ∧
      Laid dialect start owner size depth (chosen.drop 1)
        (if chosen.isEmpty then later.drop 1 else later) after final := by
  obtain ⟨middle, chosenChildren, laterChildren, chosenDerived, light, chosenShallow,
    laterDerived, laterShallow, follows, followed⟩ := laid
  cases chosen with
  | nil =>
    cases chosenDerived
    cases later with
    | nil => cases headed
    | cons first laterRest =>
      simp only [List.nil_append, List.head?_cons, Option.some.injEq] at headed
      subst headed
      cases laterDerived with
      | terminal matched restDerived =>
        rename_i after token restChildren
        refine ⟨after, token, matched, after, .nil, restChildren, .done,
          by simp [DerivationForest.toList], by simp [ShallowAt, DerivationForest.toList],
          by simpa using restDerived, fun child inside =>
            laterShallow child (by simp [DerivationForest.toList, inside]), follows, ?_⟩
        exact Followed.of_subset (fun place inside =>
          List.mem_append_right _ (by simpa using inside)) followed
  | cons first chosenRest =>
    simp only [List.cons_append, List.head?_cons, Option.some.injEq] at headed
    subst headed
    cases chosenDerived with
    | terminal matched restDerived =>
      rename_i after token restChildren
      refine ⟨after, token, matched, middle, restChildren, laterChildren, by simpa using restDerived,
        fun child inside => light child (by simp [DerivationForest.toList, inside]),
        fun child inside => chosenShallow child (by simp [DerivationForest.toList, inside]),
        laterDerived, laterShallow, follows, ?_⟩
      exact Followed.of_subset (fun place inside =>
        List.mem_append_right _ (by simpa using inside)) followed

end Laid

/-! ## What the PEG's steps answer -/

section Steps

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- A result without its children: what a sequence or a repetition
answers whatever children it was handed. -/
def Result.bare : Result → Result
  | .success _ rest depth => .success [] rest depth
  | other => other

theorem Result.failed_bare (result : Result) : result.bare.failed = result.failed := by
  cases result <;> rfl

theorem Result.failed_of_bare {result other : Result} (same : other.bare = result.bare) :
    other.failed = result.failed := by
  rw [← Result.failed_bare, same, Result.failed_bare]

/-- Handed other children, a sequence answers alike. -/
theorem EvaluatesSequence.reaccumulate :
    {parts : List PegExpression} → {input : Position} → {depth : Nat} →
    {accumulated : List DerivationTree} → {result : Result} →
    EvaluatesSequence table tokens parts input depth accumulated result →
      ∀ other, ∃ otherResult, EvaluatesSequence table tokens parts input depth other otherResult ∧
        otherResult.bare = result.bare
  | _, _, _, _, _, .nil, _ => ⟨_, .nil, rfl⟩
  | _, _, _, _, _, .cons first more, other => by
    obtain ⟨otherResult, evaluated, same⟩ := EvaluatesSequence.reaccumulate more (_ ++ other)
    exact ⟨otherResult, .cons first evaluated, same⟩
  | _, _, _, _, _, .stops first notRead, _ => ⟨_, .stops first notRead, rfl⟩

/-- Handed other children, a repetition answers alike. -/
theorem EvaluatesStar.reaccumulate :
    {inner : PegExpression} → {input : Position} → {depth : Nat} →
    {accumulated : List DerivationTree} → {result : Result} →
    EvaluatesStar table tokens inner input depth accumulated result →
      ∀ other, ∃ otherResult, EvaluatesStar table tokens inner input depth other otherResult ∧
        otherResult.bare = result.bare
  | _, _, _, _, _, .more first consumed again, other => by
    obtain ⟨otherResult, evaluated, same⟩ := EvaluatesStar.reaccumulate again (_ ++ other)
    exact ⟨otherResult, .more first consumed evaluated, same⟩
  | _, _, _, _, _, .unconsumed first notConsumed, _ => ⟨_, .unconsumed first notConsumed, rfl⟩
  | _, _, _, _, _, .fails first, _ => ⟨_, .fails first, rfl⟩
  | _, _, _, _, _, .throws first, _ => ⟨_, .throws first, rfl⟩

/-- A sequence whose first items succeed goes on with the rest, whatever
children the rest was handed. -/
theorem EvaluatesSequence.append_success_bare {before later : List PegExpression}
    {input middle : Position} {depth middleDepth : Nat}
    {accumulated middleChildren other : List DerivationTree} {result : Result}
    (first : EvaluatesSequence table tokens before input depth accumulated
      (.success middleChildren middle middleDepth))
    (second : EvaluatesSequence table tokens later middle middleDepth other result) :
    ∃ whole, EvaluatesSequence table tokens (before ++ later) input depth accumulated whole ∧
      whole.failed = result.failed := by
  obtain ⟨otherResult, evaluated, same⟩ := second.reaccumulate middleChildren
  exact ⟨otherResult, first.append_success evaluated, Result.failed_of_bare same⟩

/-- A nested sequence answers as its parts spliced in. -/
theorem EvaluatesSequence.flatten {parts later : List PegExpression} {input : Position}
    {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens (.sequence parts :: later) input depth accumulated
      result) :
    ∃ other whole, EvaluatesSequence table tokens (parts ++ later) input depth other whole ∧
      whole.failed = result.failed := by
  cases evaluated with
  | cons first more =>
    cases first with
    | sequence inner =>
      obtain ⟨whole, wholeEvaluated, same⟩ := inner.append_success_bare more
      exact ⟨[], whole, wholeEvaluated, same⟩
  | stops first notRead =>
    cases first with
    | sequence inner => exact ⟨[], _, inner.append_failed notRead, rfl⟩

/-- A one-item sequence fails, throws or succeeds as its item does. -/
theorem EvaluatesSequence.single_failed {item : PegExpression} {input : Position} {depth : Nat}
    {result : Result} (evaluated : Evaluates table tokens item input depth result) :
    ∃ whole, EvaluatesSequence table tokens [item] input depth [] whole ∧
      whole.failed = result.failed := by
  refine ⟨_, EvaluatesSequence.single evaluated, ?_⟩
  cases result <;> rfl

/-- A sequence whose first item fails or throws answers so. -/
theorem EvaluatesSequence.stops_failed {item : PegExpression} {later : List PegExpression}
    {input : Position} {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : Evaluates table tokens item input depth result) (notRead : result.failed ≠ none) :
    EvaluatesSequence table tokens (item :: later) input depth accumulated result := by
  cases result with
  | success => exact absurd rfl notRead
  | failure => exact .stops evaluated rfl
  | thrown => exact .stops evaluated rfl

mutual

/-- A success of an expression that surely keeps its depth leaves the
depth it was entered at. -/
theorem Evaluates.keeps : {expression : PegExpression} → {input : Position} → {depth : Nat} →
    {result : Result} → Evaluates table tokens expression input depth result →
      expression.keepsDepth = true → ∀ children rest newDepth,
        result = .success children rest newDepth → newDepth = depth
  | _, _, _, _, .terminal _, _, _, _, _, same => by cases same; rfl
  | _, _, _, _, .terminalFails _, _, _, _, _, same => by cases same
  | _, _, _, _, .nonterminal (result := nodeResult) _, _, _, _, _, same => by
    cases nodeResult <;> simp only [NodeResult.lift, Result.success.injEq, reduceCtorEq] at same
    exact same.2.2.symm
  | _, _, _, _, .sequence evaluated, keeps, children, rest, newDepth, same =>
    EvaluatesSequence.keeps evaluated keeps children rest newDepth same
  | _, _, _, _, .choice evaluated, keeps, children, rest, newDepth, same =>
    EvaluatesChoice.keeps evaluated keeps children rest newDepth same
  | _, _, _, _, .labeledChoice evaluated, keeps, children, rest, newDepth, same =>
    EvaluatesLabeled.keeps evaluated keeps children rest newDepth same
  | _, _, _, _, .star evaluated, keeps, children, rest, newDepth, same =>
    EvaluatesStar.keeps evaluated keeps children rest newDepth same
  | _, _, _, _, .plusMore first _ more, keeps, children, rest, newDepth, same => by
    have firstDepth := Evaluates.keeps first keeps _ _ _ rfl
    have moreDepth := EvaluatesStar.keeps more keeps children rest newDepth same
    omega
  | _, _, _, _, .plusOnce first _, keeps, children, rest, newDepth, same =>
    Evaluates.keeps first keeps children rest newDepth same
  | _, _, _, _, .plusFails _ notRead, _, _, _, _, same => by
    subst same
    cases notRead
  | _, _, _, _, .optional (result := innerResult) evaluated, keeps, children, rest, newDepth,
      same => by
    have inner := Evaluates.keeps evaluated keeps
    cases innerResult with
    | success => exact inner children rest newDepth same
    | failure =>
      simp only [optionalResult, Result.success.injEq] at same
      exact same.2.2.symm
    | thrown => cases same
  | _, _, _, _, .notFollowedBy (result := innerResult) _, _, _, _, _, same => by
    cases innerResult <;> simp only [notFollowedByResult, Result.success.injEq, reduceCtorEq] at same
    exact same.2.2.symm
  | _, _, _, _, .followedBy (result := innerResult) _, _, _, _, _, same => by
    cases innerResult <;> simp only [followedByResult, Result.success.injEq, reduceCtorEq] at same
    exact same.2.2.symm
  | _, _, _, _, .throwing (result := innerResult) evaluated, keeps, children, rest, newDepth,
      same => by
    have inner := Evaluates.keeps evaluated keeps
    cases innerResult with
    | success => exact inner children rest newDepth same
    | failure => cases same
    | thrown => cases same
  | _, _, _, _, .touching _ evaluated, keeps, children, rest, newDepth, same =>
    Evaluates.keeps evaluated keeps children rest newDepth same
  | _, _, _, _, .touchingFails _, _, _, _, _, same => by cases same
  | _, _, _, _, .levelTooDeep _, _, _, _, _, same => by cases same
  | _, _, _, _, .level (result := innerResult) _ _, _, _, _, _, same => by
    cases innerResult <;> simp only [levelResult, Result.success.injEq, reduceCtorEq] at same
    exact same.2.2.symm
  | _, _, _, _, .opensLevel _, keeps, _, _, _, _ => by cases keeps
termination_by structural _ _ _ _ evaluated => evaluated

theorem EvaluatesSequence.keeps : {parts : List PegExpression} → {input : Position} →
    {depth : Nat} → {accumulated : List DerivationTree} → {result : Result} →
    EvaluatesSequence table tokens parts input depth accumulated result →
      PegExpression.allKeepDepth parts = true → ∀ children rest newDepth,
        result = .success children rest newDepth → newDepth = depth
  | _, _, _, _, _, .nil, _, _, _, _, same => by cases same; rfl
  | _, _, _, _, _, .cons first more, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    have firstDepth := Evaluates.keeps first keeps.1 _ _ _ rfl
    have moreDepth := EvaluatesSequence.keeps more keeps.2 children rest newDepth same
    omega
  | _, _, _, _, _, .stops _ notRead, _, _, _, _, same => by
    subst same
    cases notRead
termination_by structural _ _ _ _ _ evaluated => evaluated

theorem EvaluatesChoice.keeps : {alternatives : List PegExpression} → {input : Position} →
    {depth : Nat} → {result : Result} →
    EvaluatesChoice table tokens alternatives input depth result →
      PegExpression.allKeepDepth alternatives = true → ∀ children rest newDepth,
        result = .success children rest newDepth → newDepth = depth
  | _, _, _, _, .nil, _, _, _, _, same => by cases same
  | _, _, _, _, .failed _ more, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact EvaluatesChoice.keeps more keeps.2 children rest newDepth same
  | _, _, _, _, .decided first _, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact Evaluates.keeps first keeps.1 children rest newDepth same
termination_by structural _ _ _ _ evaluated => evaluated

theorem EvaluatesLabeled.keeps : {alternatives : List PegExpression} → {input : Position} →
    {depth : Nat} → {pending : Option RefusalRule} → {result : Result} →
    EvaluatesLabeled table tokens alternatives input depth pending result →
      PegExpression.allKeepDepth alternatives = true → ∀ children rest newDepth,
        result = .success children rest newDepth → newDepth = depth
  | _, _, _, pending, _, .nil, _, _, _, _, same => by cases pending <;> cases same
  | _, _, _, _, _, .failed _ more, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact EvaluatesLabeled.keeps more keeps.2 children rest newDepth same
  | _, _, _, _, _, .thrown _ more, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact EvaluatesLabeled.keeps more keeps.2 children rest newDepth same
  | _, _, _, _, _, .succeeded first, keeps, children, rest, newDepth, same => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact Evaluates.keeps first keeps.1 children rest newDepth same
termination_by structural _ _ _ _ _ evaluated => evaluated

theorem EvaluatesStar.keeps : {inner : PegExpression} → {input : Position} → {depth : Nat} →
    {accumulated : List DerivationTree} → {result : Result} →
    EvaluatesStar table tokens inner input depth accumulated result →
      inner.keepsDepth = true → ∀ children rest newDepth,
        result = .success children rest newDepth → newDepth = depth
  | _, _, _, _, _, .more first _ again, keeps, children, rest, newDepth, same => by
    have firstDepth := Evaluates.keeps first keeps _ _ _ rfl
    have againDepth := EvaluatesStar.keeps again keeps children rest newDepth same
    omega
  | _, _, _, _, _, .unconsumed _ _, _, _, _, _, same => by cases same; rfl
  | _, _, _, _, _, .fails _, _, _, _, _, same => by cases same; rfl
  | _, _, _, _, _, .throws _, _, _, _, _, same => by cases same
termination_by structural _ _ _ _ _ evaluated => evaluated

end

/-- What a production answers: a success comes from an alternative's,
a throw from an alternative's or from a label held before. -/
theorem EvaluatesAlternatives.outcome {nonterminal : Nonterminal}
    {alternatives : List PegExpression} {labeled : Bool} :
    {start : Nat} → {pending : Option RefusalRule} → {input : Position} → {depth : Nat} →
    {node : NodeResult} →
    EvaluatesAlternatives table tokens nonterminal alternatives labeled start pending input depth
      node →
      (∀ tree rest, node = .success tree rest → ∃ alternative : Nat, ∃ expression children newDepth,
        alternatives[alternative]? = some expression ∧
          Evaluates table tokens expression input depth (.success children rest newDepth)) ∧
      (∀ rule, node = .thrown rule → pending ≠ none ∨ ∃ alternative : Nat, ∃ expression thrown,
        alternatives[alternative]? = some expression ∧
          Evaluates table tokens expression input depth (.thrown thrown))
  | _, _, _, _, _, .outside _ => ⟨fun _ _ same => (by cases same), fun _ same => (by cases same)⟩
  | _, _, _, _, _, .succeeded found evaluated =>
    ⟨fun _ _ same => (by cases same; exact ⟨_, _, _, _, found, evaluated⟩),
      fun _ same => (by cases same)⟩
  | _, pending, _, _, _, .next (result := result) (failed := failed) found evaluated notRead
      decided more => by
    obtain ⟨succeeds, throws⟩ := EvaluatesAlternatives.outcome more
    refine ⟨succeeds, fun rule same => ?_⟩
    rcases throws rule same with held | earlier
    · cases failed with
      | none =>
        left
        intro isNone
        subst isNone
        apply held
        unfold afterFailure at decided
        split at decided <;> (try split at decided) <;> (try split at decided) <;> simp_all
      | some thrownRule =>
        cases result <;> simp only [Result.failed, reduceCtorEq, Option.some.injEq] at notRead
        cases notRead
        exact .inr ⟨_, _, _, found, evaluated⟩
    · exact .inr earlier
  | _, pending, _, _, _, .fails (result := result) (failed := failed) (levelResult := level) found
      evaluated notRead decided => by
    refine ⟨fun _ _ same => (by cases level <;> cases same), fun rule same => ?_⟩
    cases failed with
    | none =>
      left
      intro isNone
      subst isNone
      unfold afterFailure at decided
      cases level with
      | none => cases same
      | some _ => split at decided <;> (try split at decided) <;> (try split at decided) <;> simp_all
    | some thrownRule =>
      cases result <;> simp only [Result.failed, reduceCtorEq, Option.some.injEq] at notRead
      cases notRead
      exact .inr ⟨_, _, _, found, evaluated⟩

/-- A choice that does not fail answers what one of its alternatives
answers. -/
theorem EvaluatesChoice.decided_member :
    {alternatives : List PegExpression} → {input : Position} → {depth : Nat} → {result : Result} →
    EvaluatesChoice table tokens alternatives input depth result → result ≠ .failure →
      ∃ alternative ∈ alternatives, Evaluates table tokens alternative input depth result
  | _, _, _, _, .nil, notFailed => absurd rfl notFailed
  | _, _, _, _, .failed _ more, notFailed => by
    obtain ⟨alternative, member, evaluated⟩ := EvaluatesChoice.decided_member more notFailed
    exact ⟨alternative, .tail _ member, evaluated⟩
  | _, _, _, _, .decided first _, _ => ⟨_, .head _, first⟩

/-- A sequence's first part succeeds and the rest goes on, or the part
fails or throws and the sequence answers so. -/
theorem EvaluatesSequence.cons_cases {part : PegExpression} {later : List PegExpression}
    {input : Position} {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens (part :: later) input depth accumulated result) :
    ∃ partResult, Evaluates table tokens part input depth partResult ∧
      ((∃ children rest newDepth, partResult = .success children rest newDepth ∧
          EvaluatesSequence table tokens later rest newDepth (children ++ accumulated) result) ∨
        (partResult.failed ≠ none ∧ result = partResult)) := by
  cases evaluated with
  | cons first more => exact ⟨_, first, .inl ⟨_, _, _, rfl, more⟩⟩
  | stops first notRead => exact ⟨_, first, .inr ⟨by simp [notRead], rfl⟩⟩

theorem Result.eq_of_bare {result other : Result} (same : other.bare = result.bare)
    (notRead : result.failed ≠ none) : other = result := by
  cases result <;> cases other <;> simp_all [Result.bare, Result.failed]

theorem Evaluates.optional_inverse {inner : PegExpression} {input : Position} {depth : Nat}
    {result : Result} (evaluated : Evaluates table tokens (.optional inner) input depth result) :
    ∃ innerResult, Evaluates table tokens inner input depth innerResult ∧
      result = optionalResult input depth innerResult := by
  cases evaluated with
  | optional inner => exact ⟨_, inner, rfl⟩

theorem Evaluates.throwing_inverse {inner : PegExpression} {rule : RefusalRule} {input : Position}
    {depth : Nat} {result : Result}
    (evaluated : Evaluates table tokens (.throwing inner rule) input depth result) :
    ∃ innerResult, Evaluates table tokens inner input depth innerResult ∧
      result = throwingResult rule innerResult := by
  cases evaluated with
  | throwing inner => exact ⟨_, inner, rfl⟩

theorem Evaluates.level_inverse {inner : PegExpression} {input : Position} {depth : Nat}
    {result : Result} (evaluated : Evaluates table tokens (.level inner) input depth result)
    (below : depth < nestingLimit) :
    ∃ innerResult, Evaluates table tokens inner input (depth + 1) innerResult ∧
      result = levelResult depth innerResult := by
  cases evaluated with
  | levelTooDeep deep => omega
  | level _ inner => exact ⟨_, inner, rfl⟩

theorem Evaluates.nonterminal_inverse {nonterminal : Nonterminal} {input : Position} {depth : Nat}
    {result : Result}
    (evaluated : Evaluates table tokens (.nonterminal nonterminal) input depth result) :
    ∃ node, EvaluatesNode table tokens nonterminal input depth node ∧ result = node.lift depth := by
  cases evaluated with
  | nonterminal node => exact ⟨_, node, rfl⟩

/-- A repetition whose expression reads from where it stands goes on
from where the expression leaves it. -/
theorem EvaluatesStar.after_first {inner : PegExpression} {input rest : Position}
    {depth newDepth : Nat} {children accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens inner input depth accumulated result)
    (first : Evaluates table tokens inner input depth (.success children rest newDepth))
    (consumed : weightAt tokens rest < weightAt tokens input) :
    EvaluatesStar table tokens inner rest newDepth (children ++ accumulated) result := by
  cases evaluated with
  | more first' _ again =>
    cases Evaluates.deterministic first first'
    exact again
  | unconsumed first' notConsumed =>
    cases Evaluates.deterministic first first'
    exact absurd consumed notConsumed
  | fails first' => cases Evaluates.deterministic first first'
  | throws first' => cases Evaluates.deterministic first first'

/-- A sequence led by a repetition whose expression reads from where it
stands answers as the sequence from where the expression leaves it. -/
theorem EvaluatesSequence.star_step {inner : PegExpression} {later : List PegExpression}
    {input rest : Position} {depth newDepth : Nat} {children accumulated : List DerivationTree}
    {result : Result}
    (evaluated : EvaluatesSequence table tokens (.star inner :: later) input depth accumulated result)
    (first : Evaluates table tokens inner input depth (.success children rest newDepth))
    (consumed : weightAt tokens rest < weightAt tokens input) :
    ∃ other whole, EvaluatesSequence table tokens (.star inner :: later) rest newDepth other whole ∧
      whole.failed = result.failed := by
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | star repeated =>
    obtain ⟨starResult, starEvaluated, same⟩ :=
      (repeated.after_first first consumed).reaccumulate []
    rcases outcome with ⟨starChildren, starRest, starDepth, rfl, more⟩ | ⟨notRead, rfl⟩
    · cases starResult with
      | success otherChildren _ _ =>
        simp only [Result.bare, Result.success.injEq, true_and] at same
        obtain ⟨rfl, rfl⟩ := same
        obtain ⟨whole, wholeEvaluated, wholeSame⟩ := more.reaccumulate (otherChildren ++ accumulated)
        exact ⟨accumulated, whole, .cons (.star starEvaluated) wholeEvaluated,
          Result.failed_of_bare wholeSame⟩
      | failure => cases same
      | thrown => cases same
    · rw [Result.eq_of_bare same notRead] at starEvaluated
      exact ⟨accumulated, _, EvaluatesSequence.stops_failed (.star starEvaluated) notRead, rfl⟩

/-- A sequence led by a repetition read once or more answers as the
sequence led by the expression and then its repetition. -/
theorem EvaluatesSequence.plus_split (closed : NullableClosed table (nullableNonterminals table))
    {inner : PegExpression} (readsSomething : inner.nullableWith (nullableNonterminals table) = false)
    {later : List PegExpression} {input : Position} {depth : Nat}
    {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesSequence table tokens (.plus inner :: later) input depth accumulated
      result) :
    ∃ other whole, EvaluatesSequence table tokens (inner :: .star inner :: later) input depth other
      whole ∧ whole.failed = result.failed := by
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | plusMore first _ more =>
    obtain ⟨starResult, starEvaluated, same⟩ := more.reaccumulate []
    rcases outcome with ⟨starChildren, starRest, starDepth, rfl, rest⟩ | ⟨notRead, rfl⟩
    · cases starResult with
      | success otherChildren _ _ =>
        simp only [Result.bare, Result.success.injEq, true_and] at same
        obtain ⟨rfl, rfl⟩ := same
        obtain ⟨whole, wholeEvaluated, wholeSame⟩ := rest.reaccumulate (otherChildren ++ _)
        exact ⟨accumulated, whole, .cons first (.cons (.star starEvaluated) wholeEvaluated),
          Result.failed_of_bare wholeSame⟩
      | failure => cases same
      | thrown => cases same
    · rw [Result.eq_of_bare same notRead] at starEvaluated
      exact ⟨accumulated, _, .cons first (EvaluatesSequence.stops_failed (.star starEvaluated)
        notRead), rfl⟩
  | plusOnce first unconsumed =>
    exact absurd (Evaluates.consumes closed readsSomething first) unconsumed
  | plusFails first notRead =>
    rcases outcome with ⟨_, _, _, rfl, _⟩ | ⟨-, rfl⟩
    · cases notRead
    · exact ⟨accumulated, _, .stops first notRead, rfl⟩

/-- A terminal that is read whole reads the first token or fails. -/
theorem readAt_whole {terminal : Terminal} {position rest : Position} {token read : GrammarToken}
    {after : List GrammarToken} (whole : ∀ token, terminal.split token = none)
    (placed : position.input tokens = token :: after)
    (found : readAt tokens terminal position = some (read, rest)) :
    read = token ∧ rest.input tokens = after := by
  obtain ⟨next, nextFound, nextPlaced⟩ := Position.next_of_input placed
  unfold readAt at found
  rw [nextFound] at found
  simp only at found
  split at found
  · simp only [Option.some.injEq, Prod.mk.injEq] at found
    obtain ⟨rfl, rfl⟩ := found
    exact ⟨rfl, nextPlaced⟩
  · rw [whole] at found
    cases found

end Steps

/-! ## The clause -/

/-- What the clause asks of the PEG: that it fail, that it decline --
fail or throw -- or that it succeed. -/
inductive Aim where
  | fails
  | declines
  | succeeds
  deriving DecidableEq, Repr

/-- Whether a result with this `Result.failed` is what the aim asks. -/
def Aim.Holds : Aim → Option (Option RefusalRule) → Prop
  | .fails, failed => failed = some none
  | .declines, failed => failed ≠ none
  | .succeeds, failed => failed = none

/-- Whether a terminal is read only whole, never as a split's piece. -/
def Terminal.readsWhole : Terminal → Bool
  | .closingAngle | .expectedBar => false
  | _ => true

/-- The clause one step further: what it asks of the PEG expressions
still to run, against the items still to derive. -/
abbrev Lockstep : Type :=
  Aim → Bool → Bool → Bool → List PegExpression → List Item → List Item → Bool

/-- A step of the derivation: its first item unfolded, every way it may
derive (`headSteps`). -/
def itemStep (dialect : Dialect) (next : Lockstep) (aim : Aim) (headroom shared consumed : Bool)
    (expressions : List PegExpression) (chosen later : List Item) : Bool :=
  match (chosen ++ later).head? with
  | some head =>
    match headSteps dialect head with
    | some replacements => replacements.all fun replaced =>
        next aim headroom shared consumed expressions
          (if chosen.isEmpty then [] else replaced ++ chosen.tail)
          (if chosen.isEmpty then replaced ++ later.tail else later)
    | none => false
  | none => false

/-- A step of the PEG: its first expression run against the items, a
terminal read where the derivation reads one, a type read by the
induction's hypothesis where the derivation derives it -- after a token
both read, or in `chosen`, below the measure --, a nonterminal of the
PEG unfolded, and each operator taken apart. -/
def pegStep (dialect : Dialect) (owner : Nonterminal) (next : Lockstep) (aim : Aim)
    (headroom shared consumed : Bool) (part : PegExpression) (rest : List PegExpression)
    (chosen later : List Item) : Bool :=
  let items := chosen ++ later
  let tailLater := if chosen.isEmpty then later.drop 1 else later
  match part with
  | .sequence parts => next aim headroom shared consumed (parts ++ rest) chosen later
  | .choice alternatives =>
    aim != .succeeds && alternatives.all fun alternative =>
      next aim headroom shared consumed (alternative :: rest) chosen later
  | .optional inner =>
    (aim != .succeeds && next aim headroom shared consumed (inner :: rest) chosen later &&
        (next aim headroom shared consumed rest chosen later ||
          next .succeeds false shared consumed [inner] chosen later)) ||
      (failsChecked dialect owner inner items && next aim headroom shared consumed rest chosen later) ||
      (aim == .succeeds && next aim headroom shared consumed (inner :: rest) chosen later)
  | .star inner =>
    !inner.nullableWith (nullableNonterminals (grammarTable dialect)) &&
      ((match inner, items.head? with
        | .nonterminal called, some (.many [.symbol repeated]) =>
          shared && called == repeated && sharedNonterminals.contains called &&
            (consumed || !chosen.isEmpty) &&
            next aim headroom shared consumed (part :: rest) (chosen.drop 1) tailLater
        | _, _ => false) ||
        (failsChecked dialect owner inner items && next aim headroom shared consumed rest chosen later))
  | .plus inner =>
    !inner.nullableWith (nullableNonterminals (grammarTable dialect)) &&
      next aim headroom shared consumed (inner :: .star inner :: rest) chosen later
  | .throwing inner _ => aim != .fails && next aim headroom shared consumed (inner :: rest) chosen later
  | .level inner => aim != .succeeds && headroom && next aim false false consumed [inner] chosen later
  | .terminal terminal =>
    match items.head? with
    | some (.terminal read) =>
      terminal.readsWhole && read.readsWhole && (aim != .succeeds || terminal == read) &&
        next aim headroom shared true rest (chosen.drop 1) tailLater
    | _ => false
  | .nonterminal called =>
    (match items.head? with
      | some (.symbol derived) =>
        shared && called == derived && sharedNonterminals.contains called &&
          (consumed || !chosen.isEmpty) && next aim headroom shared consumed rest (chosen.drop 1) tailLater
      | _ => false) ||
      (aim != .succeeds && PegExpression.allKeepDepth (grammarTable dialect called).alternativesOf.1 &&
        (grammarTable dialect called).alternativesOf.1.all fun alternative =>
          next aim headroom shared consumed (alternative :: rest) chosen later)
  | _ => false

/-- The lockstep clause: whether the PEG expressions `expressions`, run
one after another at an alternative of `owner`, surely answer as `aim`
asks where `chosen` and then `later` derive -- by the first token, or
by a step of the PEG or of the derivation and the clause again, `fuel`
steps at most. `headroom` says the depth is below the limit, `shared`
that the PEG runs no deeper than the derivation's alternative, so that
the induction's hypothesis reads a type both call, and `consumed` that
a token was read since the obligation's place. -/
def lockstep (dialect : Dialect) (owner : Nonterminal) : Nat → Lockstep
  | 0, _, _, _, _, _, _, _ => false
  | _ + 1, aim, _, _, _, [], _, _ => aim == .succeeds
  | fuel + 1, aim, headroom, shared, consumed, part :: rest, chosen, later =>
    (aim != .succeeds && failsChecked dialect owner part (chosen ++ later)) ||
      pegStep dialect owner (lockstep dialect owner fuel) aim headroom shared consumed part rest chosen
        later ||
      itemStep dialect (lockstep dialect owner fuel) aim headroom shared consumed (part :: rest) chosen
        later

/-- What the clause states: under the induction's hypothesis, at every
input the items derive from, as `Laid` knows them, the PEG expressions
run one after another answer as `aim` asks. -/
def LockstepSound (dialect : Dialect) (tokens : Array GrammarToken) (start owner : Nonterminal)
    (aim : Aim) (headroom shared consumed : Bool) (expressions : List PegExpression)
    (chosen later : List Item) : Prop :=
  ∀ weight size, CallsComplete (grammarTable dialect) tokens dialect (Follows dialect start) weight size →
  ∀ input final position depth ownerDepth,
    inputWeight input ≤ weight → (consumed = true → inputWeight input < weight) →
    (headroom = true → depth < nestingLimit) → (shared = true → depth ≤ ownerDepth) →
    Laid dialect start owner size ownerDepth chosen later input final →
    position.input tokens = input →
    ∀ accumulated result, EvaluatesSequence (grammarTable dialect) tokens expressions position depth
      accumulated result → aim.Holds result.failed

/-! ## The clause is sound -/

section Soundness

variable {dialect : Dialect} {tokens : Array GrammarToken} {start owner : Nonterminal}

theorem Aim.holds_failure {aim : Aim} (notSucceeds : (aim != .succeeds) = true) :
    aim.Holds (some none) := by
  cases aim <;> simp_all [Aim.Holds]

theorem Terminal.split_of_readsWhole {terminal : Terminal} (whole : terminal.readsWhole = true) :
    ∀ token, terminal.split token = none := by
  intro token
  cases terminal <;> simp_all [Terminal.readsWhole, Terminal.split]

theorem PegExpression.keepsDepth_of_mem {expression : PegExpression} :
    {expressions : List PegExpression} → PegExpression.allKeepDepth expressions = true →
      expression ∈ expressions → expression.keepsDepth = true
  | _ :: _, keeps, .head _ => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact keeps.1
  | _ :: _, keeps, .tail _ member => by
    simp only [PegExpression.allKeepDepth, Bool.and_eq_true] at keeps
    exact PegExpression.keepsDepth_of_mem keeps.2 member

/-- That every check the clause runs one step further is sound. -/
abbrev NextSound (dialect : Dialect) (tokens : Array GrammarToken) (start owner : Nonterminal)
    (next : Lockstep) : Prop :=
  ∀ aim headroom shared consumed expressions chosen later,
    next aim headroom shared consumed expressions chosen later = true →
      LockstepSound dialect tokens start owner aim headroom shared consumed expressions chosen later

variable {next : Lockstep} {aim : Aim} {headroom shared consumed : Bool}
  {rest : List PegExpression} {chosen later : List Item}

/-- The first token settles it. -/
theorem firstToken_sound (startEnds : (relationFollow start).has 53 = true) {part : PegExpression}
    (notSucceeds : (aim != .succeeds) = true)
    (checked : failsChecked dialect owner part (chosen ++ later) = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (part :: rest) chosen
      later := by
  intro _ _ _ input _ position depth _ _ _ _ _ laid placed _ _ evaluated
  have member := laid.lookahead startEnds
  rw [← placed] at member
  have fails := fails_of_checked_at (tokens := tokens) (depth := depth) checked member
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases Evaluates.deterministic partEvaluated fails
  rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
  · cases same
  · exact Aim.holds_failure notSucceeds

theorem sequence_sound (sound : NextSound dialect tokens start owner next)
    {parts : List PegExpression}
    (checked : next aim headroom shared consumed (parts ++ rest) chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.sequence parts :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed _ _ evaluated
  obtain ⟨other, whole, wholeEvaluated, same⟩ := evaluated.flatten
  rw [← same]
  exact sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed other whole wholeEvaluated

theorem choice_sound (sound : NextSound dialect tokens start owner next)
    {alternatives : List PegExpression} (notSucceeds : (aim != .succeeds) = true)
    (each : ∀ alternative ∈ alternatives,
      next aim headroom shared consumed (alternative :: rest) chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.choice alternatives :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | choice choiceEvaluated =>
    rcases outcome with ⟨_, _, _, rfl, more⟩ | ⟨notRead, rfl⟩
    · obtain ⟨alternative, member, alternativeEvaluated⟩ :=
        choiceEvaluated.decided_member (by simp)
      exact sound _ _ _ _ _ _ _ (each alternative member) weight size calls input final position
        depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed accumulated result
        (.cons alternativeEvaluated more)
    · by_cases isFailure : result = Result.failure
      · subst isFailure
        exact Aim.holds_failure notSucceeds
      · obtain ⟨alternative, member, alternativeEvaluated⟩ :=
          choiceEvaluated.decided_member isFailure
        exact sound _ _ _ _ _ _ _ (each alternative member) weight size calls input final position
          depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed accumulated _
          (EvaluatesSequence.stops_failed alternativeEvaluated notRead)

theorem optional_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start owner next) {inner : PegExpression}
    (checked :
      ((aim != .succeeds) = true ∧ next aim headroom shared consumed (inner :: rest) chosen later = true ∧
        (next aim headroom shared consumed rest chosen later = true ∨
          next .succeeds false shared consumed [inner] chosen later = true)) ∨
      (failsChecked dialect owner inner (chosen ++ later) = true ∧
        next aim headroom shared consumed rest chosen later = true) ∨
      ((aim == .succeeds) = true ∧ next aim headroom shared consumed (inner :: rest) chosen later = true))
    :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.optional inner :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨innerResult, innerEvaluated, rfl⟩ := partEvaluated.optional_inverse
  have apply := fun (aim : Aim) (headroom shared consumed : Bool) expressions
      (checked : next aim headroom shared consumed expressions chosen later = true) =>
    sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth light
  rcases checked with ⟨notSucceeds, whole, after⟩ | ⟨innerFails, afterRest⟩ | ⟨isSucceeds, whole⟩
  · cases innerResult with
    | success =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
      · simp only [optionalResult, Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        exact apply _ _ _ _ _ whole consumedBelow headroomBelow sharedBelow laid placed accumulated
          result (.cons innerEvaluated more)
      · simp [optionalResult, Result.failed] at notRead
    | failure =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
      · simp only [optionalResult, Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        rcases after with afterRest | innerSucceeds
        · exact apply _ _ _ _ _ afterRest consumedBelow headroomBelow sharedBelow laid placed _
            result more
        · have holds := apply _ _ _ _ _ innerSucceeds consumedBelow (fun absurd => by cases absurd)
            sharedBelow laid placed [] _ (.stops innerEvaluated rfl)
          simp [Aim.Holds, Result.failed] at holds
      · simp [optionalResult, Result.failed] at notRead
    | thrown =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · simp [optionalResult] at same
      · exact apply _ _ _ _ _ whole consumedBelow headroomBelow sharedBelow laid placed accumulated _
          (.stops innerEvaluated rfl)
  · have member := laid.lookahead startEnds
    rw [← placed] at member
    cases Evaluates.deterministic innerEvaluated
      (fails_of_checked_at (tokens := tokens) (depth := depth) innerFails member)
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
    · simp only [optionalResult, Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      exact apply _ _ _ _ _ afterRest consumedBelow headroomBelow sharedBelow laid placed _ result
        more
    · simp [optionalResult, Result.failed] at notRead
  · have isSucceeds : aim = .succeeds := by simpa using isSucceeds
    subst isSucceeds
    cases innerResult with
    | success =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
      · simp only [optionalResult, Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        exact apply _ _ _ _ _ whole consumedBelow headroomBelow sharedBelow laid placed accumulated
          result (.cons innerEvaluated more)
      · simp [optionalResult, Result.failed] at notRead
    | failure =>
      have holds := apply _ _ _ _ _ whole consumedBelow headroomBelow sharedBelow laid placed
        accumulated _ (.stops innerEvaluated rfl)
      simp [Aim.Holds, Result.failed] at holds
    | thrown =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · simp [optionalResult] at same
      · exact apply _ _ _ _ _ whole consumedBelow headroomBelow sharedBelow laid placed accumulated _
          (.stops innerEvaluated rfl)

theorem starFails_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start owner next) {inner : PegExpression}
    (innerFails : failsChecked dialect owner inner (chosen ++ later) = true)
    (checked : next aim headroom shared consumed rest chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.star inner :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  have member := laid.lookahead startEnds
  rw [← placed] at member
  have fails := fails_of_checked_at (tokens := tokens) (depth := depth) innerFails member
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | star repeated =>
    cases repeated with
    | more first => cases Evaluates.deterministic first fails
    | unconsumed first => cases Evaluates.deterministic first fails
    | throws first => cases Evaluates.deterministic first fails
    | fails _ =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
      · simp only [Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        exact sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth
          light consumedBelow headroomBelow sharedBelow laid placed _ result more
      · simp [Result.failed] at notRead

/-- A repetition of a type where the derivation repeats it: the
induction's hypothesis reads each of the derivation's, which reads at
least a token, and the repetition goes on after them where the
derivation does. -/
theorem starShared_sound (sound : NextSound dialect tokens start owner next) {called : Nonterminal}
    (member : called ∈ sharedNonterminals)
    (readsSomething :
      (PegExpression.nonterminal called).nullableWith (nullableNonterminals (grammarTable dialect))
        = false)
    (headed : (chosen ++ later).head? = some (.many [.symbol called]))
    (measured : consumed = true ∨ chosen ≠ [])
    (checked : next aim headroom true consumed (.star (.nonterminal called) :: rest) (chosen.drop 1)
      (if chosen.isEmpty then later.drop 1 else later) = true) :
    LockstepSound dialect tokens start owner aim headroom true consumed
      (.star (.nonterminal called) :: rest) chosen later := by
  intro weight size calls
  suffices bounded : ∀ bound input final position depth ownerDepth, inputWeight input < bound →
      inputWeight input ≤ weight → (consumed = true → inputWeight input < weight) →
      (headroom = true → depth < nestingLimit) → (true = true → depth ≤ ownerDepth) →
      Laid dialect start owner size ownerDepth chosen later input final →
      position.input tokens = input →
      ∀ accumulated result, EvaluatesSequence (grammarTable dialect) tokens
        (.star (.nonterminal called) :: rest) position depth accumulated result →
        aim.Holds result.failed from
    fun input final position depth ownerDepth =>
      bounded _ input final position depth ownerDepth (Nat.lt_succ_self _)
  intro bound
  induction bound with
  | zero => intro _ _ _ _ _ below; omega
  | succ bound inductionHypothesis =>
    intro input final position depth ownerDepth below light consumedBelow headroomBelow sharedBelow
      laid placed accumulated result evaluated
    have steps : headSteps dialect (.many [.symbol called]) =
        some [[.symbol called] ++ [.many [.symbol called]], []] := rfl
    obtain ⟨replaced, replacedMember, stepped⟩ := laid.step headed steps
    simp only [List.mem_cons, List.not_mem_nil, or_false] at replacedMember
    rcases replacedMember with rfl | rfl
    · have steppedHead : ((if chosen.isEmpty then [] else
            ([Item.symbol called] ++ [Item.many [Item.symbol called]]) ++ chosen.tail) ++
          (if chosen.isEmpty then ([Item.symbol called] ++ [Item.many [Item.symbol called]]) ++
            later.tail else later)).head? = some (Item.symbol called) := by
        cases chosen <;> simp
      obtain ⟨after, tree, derives, treeLight, nesting, follows, laidAfter⟩ :=
        stepped.symbol steppedHead
      have restored : Laid dialect start owner size ownerDepth chosen later after final := by
        cases chosen with
        | nil =>
          cases later with
          | nil => cases headed
          | cons first laterRest =>
            simp only [List.nil_append, List.head?_cons, Option.some.injEq] at headed
            subst headed
            simpa using laidAfter
        | cons first chosenRest =>
          simp only [List.cons_append, List.head?_cons, Option.some.injEq] at headed
          subst headed
          simpa using laidAfter
      have measure : inputWeight input < weight ∨
          inputWeight input ≤ weight ∧ tree.walkWeight < size := by
        rcases measured with consumedTrue | nonEmpty
        · exact .inl (consumedBelow consumedTrue)
        · refine .inr ⟨light, treeLight ?_⟩
          cases chosen with
          | nil => exact absurd rfl nonEmpty
          | cons => simp
      have deeper := sharedBelow rfl
      obtain ⟨nodeRest, node, nodePlaced⟩ := calls called input after tree position depth measure
        derives (Follows.shallower_of_le _ deeper follows) (by omega)
        (derives.stands tokens depth member) placed
      have evaluatedCalled : Evaluates (grammarTable dialect) tokens (.nonterminal called) position
          depth (.success [tree] nodeRest depth) := .nonterminal node
      have consumedNow := Evaluates.consumes (grammarTable_admits dialect).closed readsSomething
        evaluatedCalled
      obtain ⟨other, whole, wholeEvaluated, same⟩ := evaluated.star_step evaluatedCalled consumedNow
      rw [← same]
      have lighter : inputWeight after < inputWeight input := by
        simpa only [weightAt, nodePlaced, placed] using consumedNow
      exact inductionHypothesis after final nodeRest depth ownerDepth (by omega) (by omega)
        (fun _ => by omega) headroomBelow sharedBelow restored nodePlaced other whole wholeEvaluated
    · have laidTail : Laid dialect start owner size ownerDepth (chosen.drop 1)
          (if chosen.isEmpty then later.drop 1 else later) input final := by
        cases chosen <;> simpa using stepped
      exact sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth light
        consumedBelow headroomBelow sharedBelow laidTail placed accumulated result evaluated

theorem plus_sound (sound : NextSound dialect tokens start owner next) {inner : PegExpression}
    (readsSomething : inner.nullableWith (nullableNonterminals (grammarTable dialect)) = false)
    (checked : next aim headroom shared consumed (inner :: .star inner :: rest) chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.plus inner :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed _ _ evaluated
  obtain ⟨other, whole, wholeEvaluated, same⟩ :=
    evaluated.plus_split (grammarTable_admits dialect).closed readsSomething
  rw [← same]
  exact sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed other whole wholeEvaluated

theorem throwing_sound (sound : NextSound dialect tokens start owner next) {inner : PegExpression}
    {rule : RefusalRule} (notFails : (aim != .fails) = true)
    (checked : next aim headroom shared consumed (inner :: rest) chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed
      (.throwing inner rule :: rest) chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  have apply := sound _ _ _ _ _ _ _ checked weight size calls input final position depth ownerDepth
    light consumedBelow headroomBelow sharedBelow laid placed accumulated
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨innerResult, innerEvaluated, rfl⟩ := partEvaluated.throwing_inverse
  cases innerResult with
  | success =>
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
    · simp only [throwingResult, Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      exact apply result (.cons innerEvaluated more)
    · simp [throwingResult, Result.failed] at notRead
  | failure =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · simp [throwingResult] at same
    · have holds := apply _ (.stops innerEvaluated rfl)
      cases aim <;> simp_all [Aim.Holds, Result.failed, throwingResult]
  | thrown =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · simp [throwingResult] at same
    · exact apply _ (.stops innerEvaluated rfl)

theorem level_sound (sound : NextSound dialect tokens start owner next) {inner : PegExpression}
    (notSucceeds : (aim != .succeeds) = true) (roomy : headroom = true)
    (checked : next aim false false consumed [inner] chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.level inner :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    _ laid placed _ result evaluated
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨innerResult, innerEvaluated, rfl⟩ := partEvaluated.level_inverse (headroomBelow roomy)
  obtain ⟨single, singleEvaluated, singleSame⟩ := EvaluatesSequence.single_failed innerEvaluated
  have holds := sound _ _ _ _ _ _ _ checked weight size calls input final position (depth + 1)
    ownerDepth light consumedBelow (fun absurd => by cases absurd) (fun absurd => by cases absurd)
    laid placed [] single singleEvaluated
  rw [singleSame] at holds
  cases innerResult with
  | success => cases aim <;> simp_all [Aim.Holds, Result.failed]
  | failure =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · cases same
    · exact holds
  | thrown =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · cases same
    · exact holds

theorem terminal_sound (sound : NextSound dialect tokens start owner next) {terminal read : Terminal}
    (headed : (chosen ++ later).head? = some (.terminal read)) (whole : terminal.readsWhole = true)
    (readWhole : read.readsWhole = true) (same : (aim != .succeeds || terminal == read) = true)
    (checked : next aim headroom shared true rest (chosen.drop 1)
      (if chosen.isEmpty then later.drop 1 else later) = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (.terminal terminal :: rest)
      chosen later := by
  intro weight size calls input final position depth ownerDepth light _ headroomBelow sharedBelow
    laid placed _ result evaluated
  obtain ⟨after, token, matched, laidAfter⟩ := laid.terminal headed
  have shape : input = token :: after ∧ read.accepts token = true := by
    cases matched with
    | whole accepted => exact ⟨rfl, accepted⟩
    | closingAngleSplit _ => simp [Terminal.readsWhole] at readWhole
    | expectedBarSplit _ => simp [Terminal.readsWhole] at readWhole
  obtain ⟨rfl, accepted⟩ := shape
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | terminal found =>
    obtain ⟨rfl, restPlaced⟩ := readAt_whole (Terminal.split_of_readsWhole whole) placed found
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
    · simp only [Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      have lighter : inputWeight after < weight := by
        simp only [inputWeight, tokenWeight] at light
        omega
      exact sound _ _ _ _ _ _ _ checked weight size calls after final _ depth ownerDepth (by omega)
        (fun _ => lighter) headroomBelow sharedBelow laidAfter restPlaced _ result more
    · simp [Result.failed] at notRead
  | terminalFails unread =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨-, rfl⟩
    · cases same
    · cases aim with
      | succeeds =>
        simp only [bne_self_eq_false, Bool.false_or, beq_iff_eq] at same
        subst same
        obtain ⟨_, found, _⟩ := Position.next_of_input placed
        simp [readAt, found, accepted] at unread
      | fails | declines => simp [Aim.Holds, Result.failed]

theorem nonterminalShared_sound (sound : NextSound dialect tokens start owner next)
    {called : Nonterminal} (headed : (chosen ++ later).head? = some (.symbol called))
    (sharing : shared = true) (member : called ∈ sharedNonterminals)
    (measured : consumed = true ∨ chosen ≠ [])
    (checked : next aim headroom shared consumed rest (chosen.drop 1)
      (if chosen.isEmpty then later.drop 1 else later) = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed
      (.nonterminal called :: rest) chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed _ result evaluated
  obtain ⟨after, tree, derives, treeLight, nesting, follows, laidAfter⟩ := laid.symbol headed
  have measure : inputWeight input < weight ∨
      inputWeight input ≤ weight ∧ tree.walkWeight < size := by
    rcases measured with consumedTrue | nonEmpty
    · exact .inl (consumedBelow consumedTrue)
    · exact .inr ⟨light, treeLight nonEmpty⟩
  have deeper := sharedBelow sharing
  obtain ⟨nodeRest, node, nodePlaced⟩ := calls called input after tree position depth measure
    derives (Follows.shallower_of_le _ deeper follows) (by omega)
    (derives.stands tokens depth member) placed
  have evaluatedCalled : Evaluates (grammarTable dialect) tokens (.nonterminal called) position
      depth (.success [tree] nodeRest depth) := .nonterminal node
  have lighter := Evaluates.lighter evaluatedCalled
  simp only [Result.LighterThan, weightAt, nodePlaced, placed] at lighter
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases Evaluates.deterministic partEvaluated evaluatedCalled
  rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
  · simp only [Result.success.injEq] at same
    obtain ⟨rfl, rfl, rfl⟩ := same
    exact sound _ _ _ _ _ _ _ checked weight size calls after final nodeRest depth ownerDepth
      (by omega) (fun consumedTrue => by have := consumedBelow consumedTrue; omega) headroomBelow
      sharedBelow laidAfter nodePlaced _ result more
  · simp [Result.failed] at notRead

theorem unfold_sound (sound : NextSound dialect tokens start owner next) {called : Nonterminal}
    (notSucceeds : (aim != .succeeds) = true)
    (keeps : PegExpression.allKeepDepth (grammarTable dialect called).alternativesOf.1 = true)
    (each : ∀ alternative ∈ (grammarTable dialect called).alternativesOf.1,
      next aim headroom shared consumed (alternative :: rest) chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed
      (.nonterminal called :: rest) chosen later := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  have apply := fun alternative (member : alternative ∈ (grammarTable dialect called).alternativesOf.1)
    => sound _ _ _ _ _ _ _ (each alternative member) weight size calls input final position depth
      ownerDepth light consumedBelow headroomBelow sharedBelow laid placed accumulated
  obtain ⟨partResult, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨node, nodeEvaluated, rfl⟩ := partEvaluated.nonterminal_inverse
  obtain ⟨succeeds, throws⟩ := EvaluatesAlternatives.outcome nodeEvaluated
  rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
  · cases node with
    | success tree nodeRest =>
      simp only [NodeResult.lift, Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      obtain ⟨alternative, expression, alternativeChildren, alternativeDepth, found,
        alternativeEvaluated⟩ := succeeds tree nodeRest rfl
      have member := List.mem_of_getElem? found
      have kept := Evaluates.keeps alternativeEvaluated
        (PegExpression.keepsDepth_of_mem keeps member) _ _ _ rfl
      subst kept
      obtain ⟨whole, wholeEvaluated, wholeSame⟩ := more.reaccumulate (alternativeChildren ++ accumulated)
      rw [← Result.failed_of_bare wholeSame]
      exact apply expression member whole (.cons alternativeEvaluated wholeEvaluated)
    | failure => cases same
    | thrown => cases same
  · cases node with
    | success => simp [NodeResult.lift, Result.failed] at notRead
    | failure => exact Aim.holds_failure notSucceeds
    | thrown rule =>
      rcases throws rule rfl with pending | ⟨alternative, expression, thrown, found,
        alternativeEvaluated⟩
      · exact absurd rfl pending
      · have holds := apply expression (List.mem_of_getElem? found) _ (.stops alternativeEvaluated rfl)
        cases aim <;> simp_all [Aim.Holds, Result.failed, NodeResult.lift]

theorem itemStep_sound (sound : NextSound dialect tokens start owner next)
    {expressions : List PegExpression}
    (checked : itemStep dialect next aim headroom shared consumed expressions chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed expressions chosen later
    := by
  intro weight size calls input final position depth ownerDepth light consumedBelow headroomBelow
    sharedBelow laid placed accumulated result evaluated
  unfold itemStep at checked
  split at checked
  · rename_i head headed
    split at checked
    · rename_i replacements steps
      obtain ⟨replaced, member, stepped⟩ := laid.step headed steps
      exact sound _ _ _ _ _ _ _ (List.all_eq_true.mp checked replaced member) weight size calls
        input final position depth ownerDepth light consumedBelow headroomBelow sharedBelow stepped
        placed accumulated result evaluated
    · cases checked
  · cases checked

theorem pegStep_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start owner next) {part : PegExpression}
    (checked : pegStep dialect owner next aim headroom shared consumed part rest chosen later = true) :
    LockstepSound dialect tokens start owner aim headroom shared consumed (part :: rest) chosen later
    := by
  cases part with
  | sequence parts =>
    simp only [pegStep] at checked
    exact sequence_sound sound checked
  | choice alternatives =>
    simp only [pegStep] at checked
    simp only [Bool.and_eq_true, List.all_eq_true] at checked
    exact choice_sound sound checked.1 checked.2
  | optional inner =>
    simp only [pegStep] at checked
    simp only [Bool.or_eq_true, Bool.and_eq_true, and_assoc, or_assoc] at checked
    exact optional_sound startEnds sound checked
  | star inner =>
    simp only [pegStep] at checked
    simp only [Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at checked
    obtain ⟨readsSomething, which⟩ := checked
    rcases which with matched | ⟨innerFails, after⟩
    · split at matched
      · rename_i called repeated headed
        simp only [Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, List.contains_iff_mem,
          Bool.not_eq_true', List.isEmpty_eq_false_iff] at matched
        obtain ⟨⟨⟨⟨sharing, rfl⟩, member⟩, measured⟩, after⟩ := matched
        subst sharing
        exact starShared_sound sound member readsSomething headed measured after
      · cases matched
    · exact starFails_sound startEnds sound innerFails after
  | plus inner =>
    simp only [pegStep] at checked
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at checked
    exact plus_sound sound checked.1 checked.2
  | throwing inner rule =>
    simp only [pegStep] at checked
    simp only [Bool.and_eq_true] at checked
    exact throwing_sound sound checked.1 checked.2
  | level inner =>
    simp only [pegStep] at checked
    simp only [Bool.and_eq_true] at checked
    exact level_sound sound checked.1.1 checked.1.2 checked.2
  | terminal terminal =>
    simp only [pegStep] at checked
    split at checked
    · rename_i read headed
      simp only [Bool.and_eq_true] at checked
      obtain ⟨⟨⟨whole, readWhole⟩, same⟩, after⟩ := checked
      exact terminal_sound sound headed whole readWhole same after
    · cases checked
  | nonterminal called =>
    simp only [pegStep] at checked
    simp only [Bool.or_eq_true] at checked
    rcases checked with matched | unfolded
    · split at matched
      · rename_i derived headed
        simp only [Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, List.contains_iff_mem,
          Bool.not_eq_true', List.isEmpty_eq_false_iff] at matched
        obtain ⟨⟨⟨⟨sharing, rfl⟩, member⟩, measured⟩, after⟩ := matched
        exact nonterminalShared_sound sound headed sharing member measured after
      · cases matched
    · simp only [Bool.and_eq_true, List.all_eq_true] at unfolded
      exact unfold_sound sound unfolded.1.1 unfolded.1.2 unfolded.2
  | labeledChoice | notFollowedBy | followedBy | touching | opensLevel =>
    simp [pegStep] at checked

/-- The lockstep clause is sound, at every fuel. -/
theorem lockstep_sound (startEnds : (relationFollow start).has 53 = true) :
    ∀ fuel, NextSound dialect tokens start owner (lockstep dialect owner fuel)
  | 0, _, _, _, _, _, _, _, checked => by simp [lockstep] at checked
  | fuel + 1, aim, headroom, shared, consumed, [], chosen, later, checked => by
    simp only [lockstep, beq_iff_eq] at checked
    subst checked
    intro _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ evaluated
    cases evaluated
    rfl
  | fuel + 1, aim, headroom, shared, consumed, part :: rest, chosen, later, checked => by
    have expanded : ((aim != .succeeds && failsChecked dialect owner part (chosen ++ later)) ||
        pegStep dialect owner (lockstep dialect owner fuel) aim headroom shared consumed part rest
          chosen later ||
        itemStep dialect (lockstep dialect owner fuel) aim headroom shared consumed (part :: rest)
          chosen later) = true := checked
    simp only [Bool.or_eq_true, Bool.and_eq_true] at expanded
    have inner := lockstep_sound startEnds fuel
    rcases expanded with (⟨notSucceeds, firstFails⟩ | stepped) | itemStepped
    · exact firstToken_sound startEnds notSucceeds firstFails
    · exact pegStep_sound startEnds inner stepped
    · exact itemStep_sound inner itemStepped

end Soundness

end FormalModel.Grammar
