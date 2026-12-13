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
both call by the induction's hypothesis (`CallsComplete`), stepping
out through the places a nonterminal stands where the items run out
(`callerPlaces`, `Follows.callSite`) and taking a state met again as
proved at lighter inputs, until the PEG surely fails, declines or
succeeds (`lockstep`, `lockstep_sound`).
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

theorem Evaluates.nonterminal_inverse {nonterminal : Nonterminal} {input : Position} {depth : Nat}
    {result : Result}
    (evaluated : Evaluates table tokens (.nonterminal nonterminal) input depth result) :
    ∃ node, EvaluatesNode table tokens nonterminal input depth node ∧ result = node.lift depth := by
  cases evaluated with
  | nonterminal node => exact ⟨_, node, rfl⟩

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


/-! ## Runs whose parts may begin shallower -/

/-- A run of expressions one after another, each entered no deeper than
the one before it left: what a sequence of the PEG does, and what a
level's inside followed by the parts after the level does, the level
closing in between. `failed` is what the run answers, as
`Result.failed` says it. -/
inductive EvaluatesLoose (table : Nonterminal → PegExpression) (tokens : Array GrammarToken) :
    List PegExpression → Position → Nat → Option (Option RefusalRule) → Prop where
  | nil {position : Position} {depth : Nat} : EvaluatesLoose table tokens [] position depth none
  | cons {part : PegExpression} {parts : List PegExpression} {position rest : Position}
      {depth start newDepth : Nat} {children : List DerivationTree}
      {failed : Option (Option RefusalRule)} (lower : start ≤ depth)
      (first : Evaluates table tokens part position start (.success children rest newDepth))
      (more : EvaluatesLoose table tokens parts rest newDepth failed) :
      EvaluatesLoose table tokens (part :: parts) position depth failed
  | stops {part : PegExpression} {parts : List PegExpression} {position : Position}
      {depth start : Nat} {result : Result} (lower : start ≤ depth)
      (first : Evaluates table tokens part position start result)
      (notRead : result.failed ≠ none) :
      EvaluatesLoose table tokens (part :: parts) position depth result.failed

/-- A run allowed to begin at one depth is allowed at a deeper one. -/
theorem EvaluatesLoose.mono {parts : List PegExpression} {position : Position}
    {depth deeper : Nat} {failed : Option (Option RefusalRule)}
    (run : EvaluatesLoose table tokens parts position depth failed) (le : depth ≤ deeper) :
    EvaluatesLoose table tokens parts position deeper failed := by
  cases run with
  | nil => exact .nil
  | cons lower first more => exact .cons (by omega) first more
  | stops lower first notRead => exact .stops (by omega) first notRead

/-- A run's first part, entered no deeper than the run: it succeeds and
the rest runs on, or it fails or throws and the run answers so. -/
theorem EvaluatesLoose.cons_cases {part : PegExpression} {parts : List PegExpression}
    {position : Position} {depth : Nat} {failed : Option (Option RefusalRule)}
    (run : EvaluatesLoose table tokens (part :: parts) position depth failed) :
    ∃ start result, start ≤ depth ∧ Evaluates table tokens part position start result ∧
      ((∃ children rest newDepth, result = .success children rest newDepth ∧
          EvaluatesLoose table tokens parts rest newDepth failed) ∨
        (result.failed ≠ none ∧ failed = result.failed)) := by
  cases run with
  | cons lower first more => exact ⟨_, _, lower, first, .inl ⟨_, _, _, rfl, more⟩⟩
  | stops lower first notRead => exact ⟨_, _, lower, first, .inr ⟨notRead, rfl⟩⟩

/-- A run whose first part answers as `cons_cases` says. -/
theorem EvaluatesLoose.of_cases {part : PegExpression} {parts : List PegExpression}
    {position : Position} {depth start : Nat} {result : Result}
    {failed : Option (Option RefusalRule)} (lower : start ≤ depth)
    (first : Evaluates table tokens part position start result)
    (outcome : (∃ children rest newDepth, result = .success children rest newDepth ∧
          EvaluatesLoose table tokens parts rest newDepth failed) ∨
        (result.failed ≠ none ∧ failed = result.failed)) :
    EvaluatesLoose table tokens (part :: parts) position depth failed := by
  rcases outcome with ⟨_, _, _, rfl, more⟩ | ⟨notRead, rfl⟩
  · exact .cons lower first more
  · exact .stops lower first notRead

/-- One expression's run answers as the expression does. -/
theorem EvaluatesLoose.single {part : PegExpression} {position : Position} {depth : Nat}
    {result : Result} (evaluated : Evaluates table tokens part position depth result) :
    EvaluatesLoose table tokens [part] position depth result.failed := by
  cases result with
  | success => exact .cons (Nat.le_refl _) evaluated .nil
  | failure => exact .stops (Nat.le_refl _) evaluated (by simp [Result.failed])
  | thrown => exact .stops (Nat.le_refl _) evaluated (by simp [Result.failed])

/-- A sequence's parts, then a run from where they leave: one run. -/
theorem EvaluatesSequence.loose_append {more : List PegExpression}
    {failed : Option (Option RefusalRule)} :
    {parts : List PegExpression} → {position : Position} → {depth : Nat} →
    {accumulated : List DerivationTree} → {result : Result} →
    EvaluatesSequence table tokens parts position depth accumulated result →
    (∀ children rest newDepth, result = .success children rest newDepth →
      EvaluatesLoose table tokens more rest newDepth failed) →
    (result.failed ≠ none → failed = result.failed) →
    EvaluatesLoose table tokens (parts ++ more) position depth failed
  | _, _, _, _, _, .nil, after, _ => after _ _ _ rfl
  | _, _, _, _, _, .cons first rest, after, stopped =>
    .cons (Nat.le_refl _) first (EvaluatesSequence.loose_append rest after stopped)
  | _, _, _, _, _, .stops first notRead, _, stopped => by
    rw [stopped (by simp [notRead])]
    exact .stops (Nat.le_refl _) first (by simp [notRead])

end Steps

/-! ## Where a nonterminal stands and what follows it -/

mutual

/-- The places `OccursIn` finds in an expression, each with the items
after it and its placement, `later` after the expression and the
expression placed by `placement`. -/
def placementsIn : PegExpression → List Item → Placement →
    List (Nonterminal × List Item × Placement)
  | .nonterminal called, later, placement => [(called, later, placement)]
  | .sequence parts, later, placement => placementsInSequence parts later placement
  | .choice alternatives, later, placement => placementsInAlternatives alternatives later placement
  | .labeledChoice alternatives, later, placement =>
    placementsInAlternatives alternatives later placement
  | .star inner, later, placement =>
    placementsIn inner (.many inner.items :: later) (placement.after inner)
  | .plus inner, later, placement =>
    placementsIn inner (.many inner.items :: later) (placement.after inner)
  | .optional inner, later, placement => placementsIn inner later placement
  | .throwing inner _, later, placement => placementsIn inner later placement
  | .touching inner, later, placement => placementsIn inner later placement
  | .level inner, later, placement => placementsIn inner later placement.deeper
  | .opensLevel inner, later, placement => placementsIn inner later placement
  | _, _, _ => []

/-- The places in a sequence's parts, each part placed after the ones
before it. -/
def placementsInSequence : List PegExpression → List Item → Placement →
    List (Nonterminal × List Item × Placement)
  | [], _, _ => []
  | part :: parts, later, placement =>
    placementsIn part (PegExpression.itemsOfSequence parts ++ later) placement ++
      placementsInSequence parts later (placement.after part)

/-- The places in a choice's alternatives. -/
def placementsInAlternatives : List PegExpression → List Item → Placement →
    List (Nonterminal × List Item × Placement)
  | [], _, _ => []
  | alternative :: alternatives, later, placement =>
    placementsIn alternative later placement ++
      placementsInAlternatives alternatives later placement

end

theorem placementsInAlternatives_mem {alternative : PegExpression} {later : List Item}
    {placement : Placement} {place : Nonterminal × List Item × Placement} :
    {alternatives : List PegExpression} → alternative ∈ alternatives →
      place ∈ placementsIn alternative later placement →
        place ∈ placementsInAlternatives alternatives later placement
  | _ :: _, .head _, found => List.mem_append_left _ found
  | _ :: _, .tail _ member, found =>
    List.mem_append_right _ (placementsInAlternatives_mem member found)

/-- `placementsIn` lists every place `OccursIn` finds, with its
placement. -/
theorem OccursIn.placements_listed {expression : PegExpression} {later after : List Item}
    {placement placed : Placement} {called : Nonterminal}
    (occurs : OccursIn expression later placement called after placed) :
    (called, after, placed) ∈ placementsIn expression later placement := by
  induction occurs with
  | nonterminal => simp [placementsIn]
  | sequenceHead _ inductionHypothesis =>
    simp only [placementsIn, placementsInSequence]
    exact List.mem_append_left _ inductionHypothesis
  | sequenceTail _ inductionHypothesis =>
    simp only [placementsIn, placementsInSequence] at inductionHypothesis ⊢
    exact List.mem_append_right _ inductionHypothesis
  | choice member _ inductionHypothesis =>
    exact placementsInAlternatives_mem member inductionHypothesis
  | labeledChoice member _ inductionHypothesis =>
    exact placementsInAlternatives_mem member inductionHypothesis
  | star _ inductionHypothesis | plus _ inductionHypothesis | optional _ inductionHypothesis
    | throwing _ inductionHypothesis | touching _ inductionHypothesis
    | level _ inductionHypothesis | opensLevel _ inductionHypothesis =>
    simpa [placementsIn] using inductionHypothesis

mutual

/-- Every place after a place among an item's places is a place among
them or among what follows the item. -/
theorem occurrencesInItem_after {called : Nonterminal} {after : List Item}
    {place : Nonterminal × List Item} : (item : Item) → (later : List Item) →
      (called, after) ∈ occurrencesInItem item later → place ∈ occurrencesInItems after [] →
        place ∈ occurrencesInItem item later ∨ place ∈ occurrencesInItems later []
  | .terminal _, _, member, _ => by simp [occurrencesInItem] at member
  | .followedBy _, _, member, _ => by simp [occurrencesInItem] at member
  | .symbol _, _, member, inside => by
    simp only [occurrencesInItem, List.mem_singleton, Prod.mk.injEq] at member
    obtain ⟨rfl, rfl⟩ := member
    exact .inr inside
  | .optional inner, later, member, inside => occurrencesInItems_after inner later member inside
  | .touching inner, later, member, inside => occurrencesInItems_after inner later member inside
  | .choice alternatives, later, member, inside =>
    occurrencesInItemAlternatives_after alternatives later member inside
  | .many inner, later, member, inside => by
    rcases occurrencesInItems_after inner (.many inner :: later) member inside with
      found | following
    · exact .inl found
    · simp only [occurrencesInItems, List.append_nil, List.mem_append] at following
      exact following

/-- Every place after a place among items' places is a place among them
or among what follows them. -/
theorem occurrencesInItems_after {called : Nonterminal} {after : List Item}
    {place : Nonterminal × List Item} : (items : List Item) → (later : List Item) →
      (called, after) ∈ occurrencesInItems items later → place ∈ occurrencesInItems after [] →
        place ∈ occurrencesInItems items later ∨ place ∈ occurrencesInItems later []
  | [], _, member, _ => by simp [occurrencesInItems] at member
  | item :: items, later, member, inside => by
    simp only [occurrencesInItems, List.mem_append] at member ⊢
    rcases member with head | tail
    · rcases occurrencesInItem_after item (items ++ later) head inside with found | following
      · exact .inl (.inl found)
      · rw [occurrencesInItems_append, List.append_nil, List.mem_append] at following
        rcases following with inItems | inLater
        · exact .inl (.inr inItems)
        · exact .inr inLater
    · rcases occurrencesInItems_after items later tail inside with found | following
      · exact .inl (.inr found)
      · exact .inr following

/-- Every place after a place among a choice's places is a place among
them or among what follows the choice. -/
theorem occurrencesInItemAlternatives_after {called : Nonterminal} {after : List Item}
    {place : Nonterminal × List Item} : (alternatives : List (List Item)) → (later : List Item) →
      (called, after) ∈ occurrencesInItemAlternatives alternatives later →
        place ∈ occurrencesInItems after [] →
          place ∈ occurrencesInItemAlternatives alternatives later ∨
            place ∈ occurrencesInItems later []
  | [], _, member, _ => by simp [occurrencesInItemAlternatives] at member
  | alternative :: alternatives, later, member, inside => by
    simp only [occurrencesInItemAlternatives, List.mem_append] at member ⊢
    rcases member with head | tail
    · rcases occurrencesInItems_after alternative later head inside with found | following
      · exact .inl (.inl found)
      · exact .inr following
    · rcases occurrencesInItemAlternatives_after alternatives later tail inside with
        found | following
      · exact .inl (.inr found)
      · exact .inr following

end

theorem itemsOfAlternatives_mem {alternative : PegExpression} :
    {alternatives : List PegExpression} → alternative ∈ alternatives →
      alternative.items ∈ PegExpression.itemsOfAlternatives alternatives
  | _ :: _, .head _ => .head _
  | _ :: _, .tail _ member => .tail _ (itemsOfAlternatives_mem member)

/-- A place `OccursIn` finds is a place among the expression's
items. -/
theorem OccursIn.items_listed {expression : PegExpression} {later after : List Item}
    {placement placed : Placement} {called : Nonterminal}
    (occurs : OccursIn expression later placement called after placed) :
    (called, after) ∈ occurrencesInItems expression.items later := by
  induction occurs with
  | nonterminal => simp [PegExpression.items, occurrencesInItems, occurrencesInItem]
  | sequenceHead _ inductionHypothesis =>
    simp only [PegExpression.items, PegExpression.itemsOfSequence] at inductionHypothesis ⊢
    rw [occurrencesInItems_append]
    exact List.mem_append_left _ inductionHypothesis
  | sequenceTail _ inductionHypothesis =>
    simp only [PegExpression.items, PegExpression.itemsOfSequence] at inductionHypothesis ⊢
    rw [occurrencesInItems_append]
    exact List.mem_append_right _ inductionHypothesis
  | choice member _ inductionHypothesis | labeledChoice member _ inductionHypothesis =>
    simp only [PegExpression.items, occurrencesInItems, occurrencesInItem, List.append_nil]
    exact occurrencesInItemAlternatives_mem (itemsOfAlternatives_mem member) inductionHypothesis
  | star _ inductionHypothesis =>
    simpa [PegExpression.items, occurrencesInItems, occurrencesInItem] using inductionHypothesis
  | plus _ inductionHypothesis =>
    simp only [PegExpression.items]
    rw [occurrencesInItems_append]
    exact List.mem_append_left _ (by simpa using inductionHypothesis)
  | optional _ inductionHypothesis | touching _ inductionHypothesis =>
    simpa [PegExpression.items, occurrencesInItems, occurrencesInItem] using inductionHypothesis
  | throwing _ inductionHypothesis | level _ inductionHypothesis
    | opensLevel _ inductionHypothesis =>
    simpa [PegExpression.items] using inductionHypothesis

/-- Where each nonterminal stands: every place in an alternative that is
no PEG point and in a point's constructor, with its nonterminal, the
items after it and whether it stands at its alternative's own depth. -/
def callerPlaces (dialect : Dialect) (owner : Nonterminal) :
    List (Nonterminal × List Item × Bool) :=
  allNonterminals.flatMap fun caller =>
    let alternatives := (grammarTable dialect caller).alternativesOf.1
    ((List.range alternatives.length).flatMap fun index =>
      if pegPoint caller index then [] else
      match alternatives[index]? with
      | some expression =>
        ((placementsIn expression [] Placement.entry).filter (·.1 == owner)).map fun place =>
          (caller, place.2.1, place.2.2 == Placement.entry)
      | none => []) ++
    ((pointItems caller).flatMap fun items =>
      ((occurrencesInItems items []).filter (·.1 == owner)).map fun place =>
        (caller, place.2, pointPlacement caller == Placement.entry))

/-- What follows a nonterminal: the end of input after the start symbol,
or a place it stands, from `callerPlaces`, the items after it deriving
what follows up to where the place's own nonterminal's follow goes on,
every place among them followed; the place's alternative entered no
shallower where the place stands at its depth. -/
theorem Follows.callSite {dialect : Dialect} {start owner : Nonterminal} {depth : Nat}
    {final : List GrammarToken} (follows : Follows dialect start owner depth final) :
    (owner = start ∧ ∃ last, final = [last] ∧ last.kind = .endOfInput) ∨
      ∃ caller after flat callerDepth rest children,
        (caller, after, flat) ∈ callerPlaces dialect owner ∧
          DerivesItems dialect after final rest children ∧
          ShallowAt callerDepth children.toList ∧ Follows dialect start caller callerDepth rest ∧
          (flat = true → depth ≤ callerDepth) ∧ Followed dialect start callerDepth rest after := by
  induction follows with
  | atEnd isEnd => exact .inl ⟨rfl, _, rfl, isEnd⟩
  | @plain caller _ alternative expression after placement _ _ _ callerDepth _ found notPoint
      occurs derived shallow follows allows =>
    refine .inr ⟨caller, after, placement == Placement.entry, callerDepth, _, _, ?_, derived,
      shallow, follows, fun flat => ?_, ?_⟩
    · have inside := (List.getElem?_eq_some_iff.mp found).1
      refine List.mem_flatMap.mpr ⟨caller, List.mem_of_getElem? (allNonterminals_index caller),
        List.mem_append_left _ (List.mem_flatMap.mpr ⟨alternative, List.mem_range.mpr inside, ?_⟩)⟩
      simp only [notPoint, Bool.false_eq_true, ↓reduceIte, found]
      exact List.mem_map.mpr ⟨_, List.mem_filter.mpr ⟨occurs.placements_listed, by simp⟩, rfl⟩
    · have same : placement = Placement.entry := by simpa using flat
      subst same
      simp [Placement.Allows, Placement.entry] at allows
      omega
    · intro called later member middle laterChildren laterDerived laterShallow
      have listed := occurrencesInItems_after expression.items [] occurs.items_listed member
      simp only [occurrencesInItems, List.not_mem_nil, or_false] at listed
      obtain ⟨placed, placedOccurs⟩ := OccursIn.of_items (placement := Placement.entry) expression
        listed
      exact Follows.shallower_of_le _ (Nat.le_add_right _ _)
        (.plain found notPoint placedOccurs laterDerived laterShallow follows
          (placed.allows_levels callerDepth))
  | @point caller _ items after _ _ _ callerDepth _ listed occurs derived shallow follows allows =>
    refine .inr ⟨caller, after, pointPlacement caller == Placement.entry, callerDepth, _, _, ?_,
      derived, shallow, follows, fun flat => ?_, ?_⟩
    · refine List.mem_flatMap.mpr ⟨caller, List.mem_of_getElem? (allNonterminals_index caller),
        List.mem_append_right _ (List.mem_flatMap.mpr ⟨items, listed, ?_⟩)⟩
      exact List.mem_map.mpr ⟨_, List.mem_filter.mpr ⟨occurs, by simp⟩, rfl⟩
    · have same : pointPlacement caller = Placement.entry := by simpa using flat
      rw [same] at allows
      simp [Placement.Allows, Placement.entry] at allows
      omega
    · intro called later member middle laterChildren laterDerived laterShallow
      have found := occurrencesInItems_after items [] occurs member
      simp only [occurrencesInItems, List.not_mem_nil, or_false] at found
      exact Follows.shallower_of_le _ (Nat.le_add_right _ _)
        (.point listed found laterDerived laterShallow follows
          ((pointPlacement caller).allows_levels callerDepth))
  | shallower _ inductionHypothesis =>
    rcases inductionHypothesis with atEnd | ⟨caller, after, flat, callerDepth, rest, children,
      member, derived, shallow, follows, deeper, followed⟩
    · exact .inl atEnd
    · exact .inr ⟨caller, after, flat, callerDepth, rest, children, member, derived, shallow,
        follows, fun isFlat => by have := deeper isFlat; omega, followed⟩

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

mutual

/-- Whether two expressions are one. -/
def PegExpression.same : PegExpression → PegExpression → Bool
  | .terminal first, .terminal second => first == second
  | .nonterminal first, .nonterminal second => first == second
  | .sequence first, .sequence second => PegExpression.sameAll first second
  | .choice first, .choice second => PegExpression.sameAll first second
  | .labeledChoice first, .labeledChoice second => PegExpression.sameAll first second
  | .star first, .star second => first.same second
  | .plus first, .plus second => first.same second
  | .optional first, .optional second => first.same second
  | .notFollowedBy first, .notFollowedBy second => first.same second
  | .followedBy first, .followedBy second => first.same second
  | .throwing first rule, .throwing second other => first.same second && rule == other
  | .touching first, .touching second => first.same second
  | .level first, .level second => first.same second
  | .opensLevel first, .opensLevel second => first.same second
  | _, _ => false

/-- Whether two lists of expressions are one. -/
def PegExpression.sameAll : List PegExpression → List PegExpression → Bool
  | [], [] => true
  | first :: firsts, second :: seconds =>
    first.same second && PegExpression.sameAll firsts seconds
  | _, _ => false

end

mutual

/-- Whether two items are one. -/
def Item.same : Item → Item → Bool
  | .terminal first, .terminal second => first == second
  | .symbol first, .symbol second => first == second
  | .optional first, .optional second => Item.sameAll first second
  | .many first, .many second => Item.sameAll first second
  | .choice first, .choice second => Item.sameAlternatives first second
  | .touching first, .touching second => Item.sameAll first second
  | .followedBy first, .followedBy second => first == second
  | _, _ => false

/-- Whether two lists of items are one. -/
def Item.sameAll : List Item → List Item → Bool
  | [], [] => true
  | first :: firsts, second :: seconds => first.same second && Item.sameAll firsts seconds
  | _, _ => false

/-- Whether two lists of alternatives are one. -/
def Item.sameAlternatives : List (List Item) → List (List Item) → Bool
  | [], [] => true
  | first :: firsts, second :: seconds =>
    Item.sameAll first second && Item.sameAlternatives firsts seconds
  | _, _ => false

end

theorem PegExpression.eq_of_same :
    (first second : PegExpression) → first.same second = true → first = second :=
  PegExpression.same.induct (motive_1 := fun first second => first.same second = true → first = second)
    (motive_2 := fun first second => PegExpression.sameAll first second = true → first = second)
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by intros; simp_all [PegExpression.same]) (by intros; simp_all [PegExpression.same])
    (by
      intro first second _ _ _ _ _ _ _ _ _ _ throwingCase _ _ _ same
      cases first <;> cases second <;>
        first
          | (simp_all [PegExpression.same]; done)
          | exact (throwingCase _ _ _ _ rfl rfl).elim)
    (by intros; simp_all [PegExpression.sameAll]) (by intros; simp_all [PegExpression.sameAll])
    (by intros; simp_all [PegExpression.sameAll])

theorem PegExpression.eq_of_sameAll :
    (first second : List PegExpression) → PegExpression.sameAll first second = true → first = second
  | [], [], _ => rfl
  | first :: firsts, second :: seconds, same => by
    simp only [PegExpression.sameAll, Bool.and_eq_true] at same
    rw [PegExpression.eq_of_same first second same.1,
      PegExpression.eq_of_sameAll firsts seconds same.2]
  | [], _ :: _, same | _ :: _, [], same => by simp [PegExpression.sameAll] at same

theorem Item.eq_of_sameAll :
    (first second : List Item) → Item.sameAll first second = true → first = second :=
  Item.sameAll.induct (motive_1 := fun first second => first.same second = true → first = second)
    (motive_2 := fun first second => Item.sameAlternatives first second = true → first = second)
    (motive_3 := fun first second => Item.sameAll first second = true → first = second)
    (by intros; simp_all [Item.same]) (by intros; simp_all [Item.same])
    (by intros; simp_all [Item.same]) (by intros; simp_all [Item.same])
    (by intros; simp_all [Item.same]) (by intros; simp_all [Item.same])
    (by intros; simp_all [Item.same])
    (by
      intro first second _ _ _ _ _ _ _ same
      cases first <;> cases second <;> simp_all [Item.same])
    (by intros; simp_all [Item.sameAll]) (by intros; simp_all [Item.sameAll])
    (by intros; simp_all [Item.sameAll])
    (by intros; simp_all [Item.sameAlternatives]) (by intros; simp_all [Item.sameAlternatives])
    (by intros; simp_all [Item.sameAlternatives])

/-- A state of the clause: the PEG expressions still to run, at an
alternative of `owner`, against the items `chosen` and then `later`
still to derive, what they are to answer (`aim`), and what is known of
the depth -- below the limit (`headroom`), no deeper than the
alternative's (`shared`) -- and whether a token was read since the
obligation's place (`consumed`). -/
structure Goal where
  owner : Nonterminal
  aim : Aim
  headroom : Bool
  shared : Bool
  consumed : Bool
  expressions : List PegExpression
  chosen : List Item
  later : List Item

/-- Whether two states are one. -/
def Goal.same (goal other : Goal) : Bool :=
  goal.owner == other.owner && goal.aim == other.aim && goal.headroom == other.headroom &&
    goal.shared == other.shared && goal.consumed == other.consumed &&
    PegExpression.sameAll goal.expressions other.expressions &&
    Item.sameAll goal.chosen other.chosen && Item.sameAll goal.later other.later

theorem Goal.eq_of_same {goal other : Goal} (same : goal.same other = true) : goal = other := by
  cases goal
  cases other
  simp only [Goal.same, Bool.and_eq_true, beq_iff_eq] at same
  obtain ⟨⟨⟨⟨⟨⟨⟨rfl, rfl⟩, rfl⟩, rfl⟩, rfl⟩, expressions⟩, chosen⟩, later⟩ := same
  rw [PegExpression.eq_of_sameAll _ _ expressions, Item.eq_of_sameAll _ _ chosen,
    Item.eq_of_sameAll _ _ later]

/-- The clause one step further: what it answers of a state, given the
states it may take as proved -- `armed`, at every input no heavier than
now, and `pending`, at every lighter one. -/
abbrev Lockstep : Type := List Goal → List Goal → Goal → Bool

/-- A step of the derivation: its first item unfolded, every way it may
derive (`headSteps`). -/
def itemStep (dialect : Dialect) (next : Lockstep) (armed pending : List Goal) (goal : Goal) :
    Bool :=
  match (goal.chosen ++ goal.later).head? with
  | some head =>
    match headSteps dialect head with
    | some replacements => replacements.all fun replaced =>
        next armed pending { goal with
          chosen := if goal.chosen.isEmpty then [] else replaced ++ goal.chosen.tail
          later := if goal.chosen.isEmpty then replaced ++ goal.later.tail else goal.later }
    | none => false
  | none => false

/-- Whether the first expression surely fails at the end of input. -/
def endChecked (dialect : Dialect) (goal : Goal) : Bool :=
  goal.aim != .succeeds &&
    match goal.expressions with
    | part :: _ =>
      ShapeSet.disjoint
        (startsOf grammarStarts (nullableNonterminals (grammarTable dialect)) part).mayNotFail
        (ShapeSet.ofList [53])
    | [] => false

/-- A step out of the items, where they run out: the end of input, if
the owner may end it, and every place the owner stands
(`callerPlaces`), the items after it next, at its nonterminal. -/
def callerStep (dialect : Dialect) (next : Lockstep) (armed pending : List Goal) (goal : Goal) :
    Bool :=
  (goal.chosen ++ goal.later).isEmpty &&
    (!(relationFollow goal.owner).has 53 || endChecked dialect goal) &&
    (callerPlaces dialect goal.owner).all fun (caller, after, flat) =>
      next armed pending
        { goal with owner := caller, shared := goal.shared && flat, chosen := [], later := after }

/-- A step of the PEG: its first expression run against the items, a
terminal read where the derivation reads one, a type read by the
induction's hypothesis where the derivation derives it -- after a token
both read, or in `chosen`, below the measure --, a nonterminal of the
PEG unfolded, and each operator taken apart, a level's inside run on
into what follows the level, from then on at a depth the clause no
longer knows. -/
def pegStep (dialect : Dialect) (next : Lockstep) (armed pending : List Goal) (goal : Goal)
    (part : PegExpression) (rest : List PegExpression) : Bool :=
  let items := goal.chosen ++ goal.later
  let tailLater := if goal.chosen.isEmpty then goal.later.drop 1 else goal.later
  let aim := goal.aim
  let running := fun expressions => { goal with expressions := expressions }
  match part with
  | .sequence parts => next armed pending (running (parts ++ rest))
  | .choice alternatives =>
    aim != .succeeds && alternatives.all fun alternative =>
      next armed pending (running (alternative :: rest))
  | .optional inner =>
    (aim != .succeeds && next armed pending (running (inner :: rest)) &&
        (next armed pending (running rest) ||
          next armed pending { goal with aim := .succeeds, headroom := false, expressions := [inner] })) ||
      (failsChecked dialect goal.owner inner items && next armed pending (running rest)) ||
      (aim == .succeeds && next armed pending (running (inner :: rest)))
  | .star inner =>
    !inner.nullableWith (nullableNonterminals (grammarTable dialect)) &&
      ((failsChecked dialect goal.owner inner items && next armed pending (running rest)) ||
        (next armed pending (running (inner :: part :: rest)) &&
          (next armed pending (running rest) ||
            next armed pending { goal with aim := .succeeds, expressions := [inner] })))
  | .plus inner =>
    !inner.nullableWith (nullableNonterminals (grammarTable dialect)) &&
      next armed pending (running (inner :: .star inner :: rest))
  | .followedBy inner =>
    next armed pending (running rest) &&
      (aim == .declines || next armed pending { goal with aim := .succeeds, expressions := [inner] })
  | .throwing inner _ => aim != .fails && next armed pending (running (inner :: rest))
  | .level inner =>
    (aim == .declines || goal.headroom) && inner.keepsDepth &&
      next armed pending { goal with headroom := false, shared := false, expressions := inner :: rest }
  | .terminal terminal =>
    match items.head? with
    | some (.terminal read) =>
      terminal.readsWhole && read.readsWhole && (aim != .succeeds || terminal == read) &&
        next (armed ++ pending) []
          { goal with consumed := true, expressions := rest, chosen := goal.chosen.drop 1,
                      later := tailLater }
    | _ => false
  | .nonterminal called =>
    (match items.head? with
      | some (.symbol derived) =>
        goal.shared && called == derived && sharedNonterminals.contains called &&
          !(PegExpression.nonterminal called).nullableWith
            (nullableNonterminals (grammarTable dialect)) &&
          (goal.consumed || !goal.chosen.isEmpty) &&
          next (armed ++ pending) []
            { goal with expressions := rest, chosen := goal.chosen.drop 1, later := tailLater }
      | _ => false) ||
      (aim != .succeeds && PegExpression.allKeepDepth (grammarTable dialect called).alternativesOf.1 &&
        (grammarTable dialect called).alternativesOf.1.all fun alternative =>
          next armed pending (running (alternative :: rest)))
  | _ => false

/-- Whether a PEG expression may begin a loop the clause meets again: a
repetition or a nonterminal, where the clause takes its state as
proved at lighter inputs. -/
def loopHead : PegExpression → Bool
  | .star _ | .nonterminal _ => true
  | _ => false

/-- Whether an expression is an operator the PEG's step takes apart. -/
def PegExpression.isOperator : PegExpression → Bool
  | .terminal _ | .nonterminal _ => false
  | _ => true

/-- Which side the clause steps. -/
inductive Side where
  | peg
  | item
  | both

/-- Which side steps where the PEG's first expression meets the
derivation's first item: the derivation where its item is an operator
or a nonterminal the PEG reaches only by unfolding it, the PEG where
the two read alike or the PEG's nonterminal is no type, both where two
types differ. -/
def stepSide (part : PegExpression) (head : Item) : Side :=
  match part, head with
  | _, .optional _ | _, .many _ | _, .choice _ | _, .touching _ | _, .followedBy _ => .item
  | .terminal _, .terminal _ => .peg
  | .terminal _, .symbol _ => .item
  | .nonterminal called, .symbol derived =>
    if called == derived && sharedNonterminals.contains called then .peg
    else if sharedNonterminals.contains called && sharedNonterminals.contains derived then .both
    else if sharedNonterminals.contains called && unfoldable derived then .item
    else .peg
  | .nonterminal _, .terminal _ => .peg
  | _, .symbol derived =>
    if unfoldable derived && !sharedNonterminals.contains derived then .item else .peg
  | _, .terminal _ => .peg

/-- The lockstep clause: whether the PEG expressions of `goal`, run one
after another at an alternative of its owner, surely answer as its aim
asks where its items derive -- a state taken as proved met again after a
token, the first token, or a step of the PEG, of the derivation or out
of the items and the clause again, `fuel` steps at most. -/
def lockstep (dialect : Dialect) : Nat → Lockstep
  | 0, _, _, _ => false
  | fuel + 1, armed, pending, goal =>
    match goal.expressions with
    | [] => goal.aim == .succeeds
    | part :: rest =>
      (loopHead part && armed.any goal.same) ||
      (goal.aim != .succeeds && failsChecked dialect goal.owner part (goal.chosen ++ goal.later)) ||
      (let pushed := if loopHead part then goal :: pending else pending
       match (goal.chosen ++ goal.later).head? with
       | none =>
         (part.isOperator && pegStep dialect (lockstep dialect fuel) armed pushed goal part rest) ||
           callerStep dialect (lockstep dialect fuel) armed pushed goal
       | some head =>
         match stepSide part head with
         | .peg => pegStep dialect (lockstep dialect fuel) armed pushed goal part rest
         | .item => itemStep dialect (lockstep dialect fuel) armed pushed goal
         | .both => pegStep dialect (lockstep dialect fuel) armed pushed goal part rest ||
             itemStep dialect (lockstep dialect fuel) armed pushed goal)

/-! ## The clause is sound -/

/-- What a state states at an input: under the induction's hypothesis
at `weight` and `size`, wherever its items derive from the input as
`Laid` knows them, its expressions, run one after another from a depth
its flags allow, answer as its aim asks. -/
def HoldsAt (dialect : Dialect) (tokens : Array GrammarToken) (start : Nonterminal)
    (weight size : Nat) (goal : Goal) (input : List GrammarToken) : Prop :=
  ∀ final position depth ownerDepth,
    inputWeight input ≤ weight → (goal.consumed = true → inputWeight input < weight) →
    (goal.headroom = true → depth < nestingLimit) → (goal.shared = true → depth ≤ ownerDepth) →
    Laid dialect start goal.owner size ownerDepth goal.chosen goal.later input final →
    position.input tokens = input →
    ∀ failed, EvaluatesLoose (grammarTable dialect) tokens goal.expressions position depth failed →
      goal.aim.Holds failed

/-- What a state states at every input lighter than `bound`. -/
def GoalHolds (dialect : Dialect) (tokens : Array GrammarToken) (start : Nonterminal)
    (weight size : Nat) (goal : Goal) (bound : Nat) : Prop :=
  ∀ input, inputWeight input < bound → HoldsAt dialect tokens start weight size goal input

/-- What the clause answers of a state, given the states it takes as
proved: at every input, the armed ones holding at no heavier inputs and
the pending ones at lighter ones, the state holds. -/
def GoalSound (dialect : Dialect) (tokens : Array GrammarToken) (start : Nonterminal)
    (armed pending : List Goal) (goal : Goal) : Prop :=
  ∀ weight size, CallsComplete (grammarTable dialect) tokens dialect (Follows dialect start) weight size →
  ∀ input, (∀ hypothesis ∈ armed,
      GoalHolds dialect tokens start weight size hypothesis (inputWeight input + 1)) →
    (∀ hypothesis ∈ pending, GoalHolds dialect tokens start weight size hypothesis (inputWeight input)) →
    HoldsAt dialect tokens start weight size goal input

/-- That every check the clause runs one step further is sound. -/
abbrev NextSound (dialect : Dialect) (tokens : Array GrammarToken) (start : Nonterminal)
    (next : Lockstep) : Prop :=
  ∀ armed pending goal, next armed pending goal = true → GoalSound dialect tokens start armed pending goal

section Soundness

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}
  {next : Lockstep} {armed pending : List Goal} {goal : Goal}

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

theorem GoalHolds.mono {weight size bound smaller : Nat}
    (holds : GoalHolds dialect tokens start weight size goal bound) (le : smaller ≤ bound) :
    GoalHolds dialect tokens start weight size goal smaller :=
  fun input light => holds input (by omega)

/-- A token read: what was pending is armed. -/
theorem GoalSound.armed_after {other : Goal}
    (sound : GoalSound dialect tokens start (armed ++ pending) [] other) {weight size : Nat}
    (calls : CallsComplete (grammarTable dialect) tokens dialect (Follows dialect start) weight size)
    {input after : List GrammarToken} (lighter : inputWeight after < inputWeight input)
    (armedHold : ∀ hypothesis ∈ armed,
      GoalHolds dialect tokens start weight size hypothesis (inputWeight input + 1))
    (pendingHold : ∀ hypothesis ∈ pending,
      GoalHolds dialect tokens start weight size hypothesis (inputWeight input)) :
    HoldsAt dialect tokens start weight size other after :=
  sound weight size calls after (fun hypothesis member => by
    rcases List.mem_append.mp member with inArmed | inPending
    · exact (armedHold hypothesis inArmed).mono (by omega)
    · exact (pendingHold hypothesis inPending).mono (by omega))
    (fun _ member => by cases member)

/-- A state taken as proved and met again holds. -/
theorem closure_sound (met : armed.any goal.same = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size _ input armedHold _
  obtain ⟨hypothesis, member, same⟩ := List.any_eq_true.mp met
  rw [Goal.eq_of_same same]
  exact armedHold hypothesis member input (Nat.lt_succ_self _)

/-- A state taken as proved at every lighter input while it is checked
holds: the clause's induction on the input's weight. -/
theorem pushed_sound (sound : GoalSound dialect tokens start armed (goal :: pending) goal) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls
  suffices bounded : ∀ bound input, inputWeight input < bound →
      (∀ hypothesis ∈ armed,
        GoalHolds dialect tokens start weight size hypothesis (inputWeight input + 1)) →
      (∀ hypothesis ∈ pending,
        GoalHolds dialect tokens start weight size hypothesis (inputWeight input)) →
      HoldsAt dialect tokens start weight size goal input from
    fun input => bounded _ input (Nat.lt_succ_self _)
  intro bound
  induction bound with
  | zero => intro _ below; omega
  | succ bound inductionHypothesis =>
    intro input below armedHold pendingHold
    refine sound weight size calls input armedHold (fun hypothesis member => ?_)
    rcases List.mem_cons.mp member with rfl | inPending
    · intro lighter lighterWeight
      exact inductionHypothesis lighter (by omega)
        (fun hypothesis member => (armedHold hypothesis member).mono (by omega))
        (fun hypothesis member => (pendingHold hypothesis member).mono (by omega))
    · exact pendingHold hypothesis inPending

/-- The first token settles it. -/
theorem firstToken_sound (startEnds : (relationFollow start).has 53 = true) {part : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = part :: rest)
    (notSucceeds : (goal.aim != .succeeds) = true)
    (checked : failsChecked dialect goal.owner part (goal.chosen ++ goal.later) = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro _ _ _ input _ _ _ position _ _ _ _ _ _ laid placed failed evaluated
  rw [headed] at evaluated
  have member := laid.lookahead startEnds
  rw [← placed] at member
  obtain ⟨partStart, partResult, -, partEvaluated, outcome⟩ := evaluated.cons_cases
  have fails := fails_of_checked_at (tokens := tokens) (depth := partStart) checked member
  cases Evaluates.deterministic partEvaluated fails
  rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
  · cases same
  · exact Aim.holds_failure notSucceeds

theorem sequence_sound (sound : NextSound dialect tokens start next) {parts rest : List PegExpression}
    (headed : goal.expressions = .sequence parts :: rest)
    (checked : next armed pending { goal with expressions := parts ++ rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | sequence inner =>
    have run : EvaluatesLoose (grammarTable dialect) tokens (parts ++ rest) position partStart
        failed := by
      rcases outcome with ⟨_, _, _, rfl, more⟩ | ⟨notRead, rfl⟩
      · exact inner.loose_append (fun _ _ _ same => by cases same; exact more)
          (fun notRead => by simp [Result.failed] at notRead)
      · exact inner.loose_append (fun _ _ _ same => by simp [same, Result.failed] at notRead)
          (fun _ => rfl)
    exact sound _ _ _ checked weight size calls input armedHold pendingHold final position partStart
      ownerDepth light consumedBelow (fun roomy => by have := headroomBelow roomy; omega)
      (fun sharing => by have := sharedBelow sharing; omega) laid placed failed run

theorem choice_sound (sound : NextSound dialect tokens start next)
    {alternatives rest : List PegExpression}
    (headed : goal.expressions = .choice alternatives :: rest)
    (notSucceeds : (goal.aim != .succeeds) = true)
    (each : ∀ alternative ∈ alternatives,
      next armed pending { goal with expressions := alternative :: rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | choice choiceEvaluated =>
    by_cases isFailure : partResult = Result.failure
    · subst isFailure
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · exact Aim.holds_failure notSucceeds
    · obtain ⟨alternative, member, alternativeEvaluated⟩ :=
        choiceEvaluated.decided_member isFailure
      exact sound _ _ _ (each alternative member) weight size calls input armedHold pendingHold
        final position depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed
        failed (EvaluatesLoose.of_cases lower alternativeEvaluated outcome)

theorem optional_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = .optional inner :: rest)
    (checked :
      ((goal.aim != .succeeds) = true ∧
          next armed pending { goal with expressions := inner :: rest } = true ∧
        (next armed pending { goal with expressions := rest } = true ∨
          next armed pending { goal with aim := .succeeds, headroom := false, expressions := [inner] }
            = true)) ∨
      (failsChecked dialect goal.owner inner (goal.chosen ++ goal.later) = true ∧
        next armed pending { goal with expressions := rest } = true) ∨
      ((goal.aim == .succeeds) = true ∧
        next armed pending { goal with expressions := inner :: rest } = true)) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨innerResult, innerEvaluated, rfl⟩ := partEvaluated.optional_inverse
  have headroomStart : goal.headroom = true → partStart < nestingLimit := fun roomy => by
    have := headroomBelow roomy; omega
  have sharedStart : goal.shared = true → partStart ≤ ownerDepth := fun sharing => by
    have := sharedBelow sharing; omega
  have apply := fun (other : Goal) (checked : next armed pending other = true) =>
    sound _ _ _ checked weight size calls input armedHold pendingHold final position partStart
      ownerDepth light
  cases innerResult with
  | failure =>
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
    · simp only [optionalResult, Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      have stopped : EvaluatesLoose (grammarTable dialect) tokens (inner :: rest) position partStart
          (some none) := .stops (Nat.le_refl _) innerEvaluated (by simp [Result.failed])
      rcases checked with ⟨_, _, afterRest | innerSucceeds⟩ | ⟨_, afterRest⟩ |
        ⟨isSucceeds, wholeChecked⟩
      · exact apply _ afterRest consumedBelow headroomStart sharedStart laid placed failed more
      · have holds := apply _ innerSucceeds consumedBelow (fun absurd => by cases absurd)
          sharedStart laid placed _ (EvaluatesLoose.single innerEvaluated)
        simp [Aim.Holds, Result.failed] at holds
      · exact apply _ afterRest consumedBelow headroomStart sharedStart laid placed failed more
      · have holds := apply _ wholeChecked consumedBelow headroomStart sharedStart laid placed _
          stopped
        have isSucceeds : goal.aim = .succeeds := by simpa using isSucceeds
        simp [isSucceeds, Aim.Holds] at holds
    · simp [optionalResult, Result.failed] at notRead
  | success children innerRest innerDepth =>
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
    · simp only [optionalResult] at same
      rw [same] at innerEvaluated
      have run : EvaluatesLoose (grammarTable dialect) tokens (inner :: rest) position partStart
          failed := .cons (Nat.le_refl _) innerEvaluated more
      rcases checked with ⟨_, wholeChecked, _⟩ | ⟨innerFails, _⟩ | ⟨_, wholeChecked⟩
      · exact apply _ wholeChecked consumedBelow headroomStart sharedStart laid placed failed run
      · have member := laid.lookahead startEnds
        rw [← placed] at member
        cases Evaluates.deterministic innerEvaluated
          (fails_of_checked_at (tokens := tokens) (depth := partStart) innerFails member)
      · exact apply _ wholeChecked consumedBelow headroomStart sharedStart laid placed failed run
    · simp [optionalResult, Result.failed] at notRead
  | thrown rule =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · simp [optionalResult] at same
    · have run : EvaluatesLoose (grammarTable dialect) tokens (inner :: rest) position partStart
          (Result.thrown rule).failed := .stops (Nat.le_refl _) innerEvaluated (by simp [Result.failed])
      rcases checked with ⟨_, wholeChecked, _⟩ | ⟨innerFails, _⟩ | ⟨_, wholeChecked⟩
      · exact apply _ wholeChecked consumedBelow headroomStart sharedStart laid placed _ run
      · have member := laid.lookahead startEnds
        rw [← placed] at member
        cases Evaluates.deterministic innerEvaluated
          (fails_of_checked_at (tokens := tokens) (depth := partStart) innerFails member)
      · exact apply _ wholeChecked consumedBelow headroomStart sharedStart laid placed _ run

/-- A run whose first part's result, handed other children, answers
alike. -/
theorem outcome_of_bare {parts : List PegExpression} {failed : Option (Option RefusalRule)}
    {result other : Result} (same : other.bare = result.bare)
    (outcome : (∃ children rest newDepth, result = .success children rest newDepth ∧
          EvaluatesLoose (grammarTable dialect) tokens parts rest newDepth failed) ∨
        (result.failed ≠ none ∧ failed = result.failed)) :
    (∃ children rest newDepth, other = .success children rest newDepth ∧
          EvaluatesLoose (grammarTable dialect) tokens parts rest newDepth failed) ∨
        (other.failed ≠ none ∧ failed = other.failed) := by
  rcases outcome with ⟨children, rest, newDepth, rfl, more⟩ | ⟨notRead, rfl⟩
  · cases other <;> simp only [Result.bare] at same <;> cases same
    exact .inl ⟨_, _, _, rfl, more⟩
  · cases result <;> cases other <;> simp_all [Result.bare, Result.failed]

theorem star_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = .star inner :: rest)
    (readsSomething : inner.nullableWith (nullableNonterminals (grammarTable dialect)) = false)
    (checked :
      (failsChecked dialect goal.owner inner (goal.chosen ++ goal.later) = true ∧
        next armed pending { goal with expressions := rest } = true) ∨
      (next armed pending { goal with expressions := inner :: .star inner :: rest } = true ∧
        (next armed pending { goal with expressions := rest } = true ∨
          next armed pending { goal with aim := .succeeds, expressions := [inner] } = true))) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  have apply := fun (other : Goal) (checked : next armed pending other = true) =>
    sound _ _ _ checked weight size calls input armedHold pendingHold final position depth
      ownerDepth light
  have member := laid.lookahead startEnds
  rw [← placed] at member
  cases partEvaluated with
  | star repeated =>
    cases repeated with
    | more first consumed again =>
      obtain ⟨otherResult, reaccumulated, same⟩ := again.reaccumulate []
      rcases checked with ⟨innerFails, _⟩ | ⟨wholeChecked, _⟩
      · cases Evaluates.deterministic first
          (fails_of_checked_at (tokens := tokens) (depth := partStart) innerFails member)
      · exact apply _ wholeChecked consumedBelow headroomBelow sharedBelow laid placed failed (.cons lower first
          (EvaluatesLoose.of_cases (Nat.le_refl _) (.star reaccumulated)
            (outcome_of_bare same outcome)))
    | unconsumed first notConsumed =>
      exact absurd (Evaluates.consumes (grammarTable_admits dialect).closed readsSomething first)
        notConsumed
    | fails first =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
      · simp only [Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        have afterRest := fun (checked : next armed pending { goal with expressions := rest } = true)
          => apply _ checked consumedBelow headroomBelow sharedBelow laid placed failed (more.mono lower)
        rcases checked with ⟨_, restChecked⟩ | ⟨_, restChecked | innerSucceeds⟩
        · exact afterRest restChecked
        · exact afterRest restChecked
        · have holds := apply _ innerSucceeds consumedBelow headroomBelow sharedBelow laid placed _ (EvaluatesLoose.stops lower first
            (by simp [Result.failed]))
          simp [Aim.Holds, Result.failed] at holds
      · simp [Result.failed] at notRead
    | throws first =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · rcases checked with ⟨innerFails, _⟩ | ⟨wholeChecked, _⟩
        · cases Evaluates.deterministic first
            (fails_of_checked_at (tokens := tokens) (depth := partStart) innerFails member)
        · exact apply _ wholeChecked consumedBelow headroomBelow sharedBelow laid placed _
            (.stops lower first (by simp [Result.failed]))

theorem plus_sound (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = .plus inner :: rest)
    (readsSomething : inner.nullableWith (nullableNonterminals (grammarTable dialect)) = false)
    (checked : next armed pending { goal with expressions := inner :: .star inner :: rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  have apply := sound _ _ _ checked weight size calls input armedHold pendingHold final position
    depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed failed
  cases partEvaluated with
  | plusMore first _ more =>
    obtain ⟨otherResult, reaccumulated, same⟩ := more.reaccumulate []
    exact apply (.cons lower first (EvaluatesLoose.of_cases (Nat.le_refl _) (.star reaccumulated)
      (outcome_of_bare same outcome)))
  | plusOnce first unconsumed =>
    exact absurd (Evaluates.consumes (grammarTable_admits dialect).closed readsSomething first)
      unconsumed
  | plusFails first notRead =>
    rcases outcome with ⟨_, _, _, rfl, _⟩ | ⟨_, rfl⟩
    · simp [Result.failed] at notRead
    · exact apply (.stops lower first (by simp [notRead]))

theorem followedBy_sound (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = .followedBy inner :: rest)
    (restChecked : next armed pending { goal with expressions := rest } = true)
    (innerChecked : (goal.aim == .declines) = true ∨
      next armed pending { goal with aim := .succeeds, expressions := [inner] } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  have apply := fun (other : Goal) (checked : next armed pending other = true) =>
    sound _ _ _ checked weight size calls input armedHold pendingHold final position depth
      ownerDepth light
  cases partEvaluated with
  | followedBy innerEvaluated =>
    rename_i innerResult
    have declined : innerResult.failed ≠ none → goal.aim.Holds innerResult.failed := by
      intro notRead
      rcases innerChecked with isDeclines | innerSucceeds
      · have isDeclines : goal.aim = .declines := by simpa using isDeclines
        rw [isDeclines]
        exact notRead
      · have holds := apply _ innerSucceeds consumedBelow headroomBelow sharedBelow laid placed _
          (EvaluatesLoose.stops lower innerEvaluated notRead)
        exact absurd holds notRead
    cases innerResult with
    | success =>
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
      · simp only [followedByResult, Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        exact apply _ restChecked consumedBelow headroomBelow sharedBelow laid placed failed
          (more.mono lower)
      · simp [followedByResult, Result.failed] at notRead
    | failure =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · exact declined (by simp [Result.failed])
    | thrown =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · exact declined (by simp [Result.failed])

theorem throwing_sound (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rule : RefusalRule} {rest : List PegExpression}
    (headed : goal.expressions = .throwing inner rule :: rest) (notFails : (goal.aim != .fails) = true)
    (checked : next armed pending { goal with expressions := inner :: rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  have apply := sound _ _ _ checked weight size calls input armedHold pendingHold final position
    depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed
  obtain ⟨innerResult, innerEvaluated, rfl⟩ := partEvaluated.throwing_inverse
  cases innerResult with
  | success =>
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, rfl⟩
    · simp only [throwingResult] at same
      rw [same] at innerEvaluated
      exact apply failed (.cons lower innerEvaluated more)
    · simp [throwingResult, Result.failed] at notRead
  | failure =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · simp [throwingResult] at same
    · have holds := apply _ (.stops lower innerEvaluated (by simp [Result.failed]))
      cases aim : goal.aim <;> simp_all [Aim.Holds, Result.failed, throwingResult]
  | thrown =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · simp [throwingResult] at same
    · exact apply _ (.stops lower innerEvaluated (by simp [Result.failed, throwingResult]))

/-- A level: too deep it throws, and otherwise its inside runs one level
deeper and what follows the level goes on where the level leaves, at the
depth it was entered at, which a run from one level deeper allows. -/
theorem level_sound (sound : NextSound dialect tokens start next) {inner : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = .level inner :: rest)
    (bounded : (goal.aim == .declines) = true ∨ goal.headroom = true)
    (keeps : inner.keepsDepth = true)
    (checked : next armed pending
      { goal with headroom := false, shared := false, expressions := inner :: rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  have apply := sound _ _ _ checked weight size calls input armedHold pendingHold final position
    (depth + 1) ownerDepth light consumedBelow (fun absurd => by cases absurd)
    (fun absurd => by cases absurd) laid placed
  cases partEvaluated with
  | levelTooDeep deep =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
    · cases same
    · rcases bounded with isDeclines | roomy
      · have isDeclines : goal.aim = .declines := by simpa using isDeclines
        simp [isDeclines, Aim.Holds, Result.failed]
      · have := headroomBelow roomy
        omega
  | level within innerEvaluated =>
    rename_i innerResult
    cases innerResult with
    | success children innerRest innerDepth =>
      have kept := Evaluates.keeps innerEvaluated keeps _ _ _ rfl
      subst kept
      rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
      · simp only [levelResult, Result.success.injEq] at same
        obtain ⟨rfl, rfl, rfl⟩ := same
        exact apply failed (.cons (by omega) innerEvaluated (more.mono (Nat.le_succ _)))
      · simp [levelResult, Result.failed] at notRead
    | failure =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · exact apply _ (.stops (by omega) innerEvaluated (by simp [Result.failed, levelResult]))
    | thrown =>
      rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
      · cases same
      · exact apply _ (.stops (by omega) innerEvaluated (by simp [Result.failed, levelResult]))

theorem terminal_sound (sound : NextSound dialect tokens start next) {terminal read : Terminal}
    {rest : List PegExpression} (headed : goal.expressions = .terminal terminal :: rest)
    (headItem : (goal.chosen ++ goal.later).head? = some (.terminal read))
    (whole : terminal.readsWhole = true) (readWhole : read.readsWhole = true)
    (same : (goal.aim != .succeeds || terminal == read) = true)
    (checked : next (armed ++ pending) []
      { goal with consumed := true, expressions := rest, chosen := goal.chosen.drop 1,
                  later := if goal.chosen.isEmpty then goal.later.drop 1 else goal.later } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light _
    headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨after, token, matched, laidAfter⟩ := laid.terminal headItem
  have shape : input = token :: after ∧ read.accepts token = true := by
    cases matched with
    | whole accepted => exact ⟨rfl, accepted⟩
    | closingAngleSplit _ => simp [Terminal.readsWhole] at readWhole
    | expectedBarSplit _ => simp [Terminal.readsWhole] at readWhole
  obtain ⟨rfl, accepted⟩ := shape
  have lighter : inputWeight after < inputWeight (token :: after) := by
    simp only [inputWeight, tokenWeight]
    omega
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  cases partEvaluated with
  | terminal found =>
    obtain ⟨rfl, restPlaced⟩ := readAt_whole (Terminal.split_of_readsWhole whole) placed found
    rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
    · simp only [Result.success.injEq] at same
      obtain ⟨rfl, rfl, rfl⟩ := same
      exact GoalSound.armed_after (sound _ _ _ checked) calls lighter armedHold pendingHold final _
        depth ownerDepth (by omega) (fun _ => by omega) headroomBelow sharedBelow laidAfter
        restPlaced failed (more.mono lower)
    · simp [Result.failed] at notRead
  | terminalFails unread =>
    rcases outcome with ⟨_, _, _, same, _⟩ | ⟨-, rfl⟩
    · cases same
    · cases aim : goal.aim with
      | succeeds =>
        simp only [aim, bne_self_eq_false, Bool.false_or, beq_iff_eq] at same
        subst same
        obtain ⟨_, found, _⟩ := Position.next_of_input placed
        simp [readAt, found, accepted] at unread
      | fails | declines => simp [Aim.Holds, Result.failed]

theorem nonterminalShared_sound (sound : NextSound dialect tokens start next)
    {called : Nonterminal} {rest : List PegExpression}
    (headed : goal.expressions = .nonterminal called :: rest)
    (headItem : (goal.chosen ++ goal.later).head? = some (.symbol called))
    (sharing : goal.shared = true) (member : called ∈ sharedNonterminals)
    (readsSomething :
      (PegExpression.nonterminal called).nullableWith (nullableNonterminals (grammarTable dialect))
        = false)
    (measured : goal.consumed = true ∨ goal.chosen ≠ [])
    (checked : next (armed ++ pending) []
      { goal with expressions := rest, chosen := goal.chosen.drop 1,
                  later := if goal.chosen.isEmpty then goal.later.drop 1 else goal.later } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  obtain ⟨after, tree, derives, treeLight, nesting, follows, laidAfter⟩ := laid.symbol headItem
  have measure : inputWeight input < weight ∨
      inputWeight input ≤ weight ∧ tree.walkWeight < size := by
    rcases measured with consumedTrue | nonEmpty
    · exact .inl (consumedBelow consumedTrue)
    · exact .inr ⟨light, treeLight nonEmpty⟩
  have deeper := sharedBelow sharing
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
  obtain ⟨nodeRest, node, nodePlaced⟩ := calls called input after tree position partStart measure
    derives (Follows.shallower_of_le _ (by omega) follows) (by omega)
    (derives.stands tokens partStart member) placed
  have evaluatedCalled : Evaluates (grammarTable dialect) tokens (.nonterminal called) position
      partStart (.success [tree] nodeRest partStart) := .nonterminal node
  have consumedNow := Evaluates.consumes (grammarTable_admits dialect).closed readsSomething
    evaluatedCalled
  have lighter : inputWeight after < inputWeight input := by
    simpa only [weightAt, nodePlaced, placed] using consumedNow
  cases Evaluates.deterministic partEvaluated evaluatedCalled
  rcases outcome with ⟨_, _, _, same, more⟩ | ⟨notRead, _⟩
  · simp only [Result.success.injEq] at same
    obtain ⟨rfl, rfl, rfl⟩ := same
    exact GoalSound.armed_after (sound _ _ _ checked) calls lighter armedHold pendingHold final
      nodeRest depth ownerDepth (by omega)
      (fun consumedTrue => by
        rcases measured with _ | _ <;> first | (have := consumedBelow consumedTrue; omega) | omega)
      headroomBelow sharedBelow laidAfter nodePlaced failed (more.mono lower)
  · simp [Result.failed] at notRead

theorem unfold_sound (sound : NextSound dialect tokens start next) {called : Nonterminal}
    {rest : List PegExpression} (headed : goal.expressions = .nonterminal called :: rest)
    (notSucceeds : (goal.aim != .succeeds) = true)
    (keeps : PegExpression.allKeepDepth (grammarTable dialect called).alternativesOf.1 = true)
    (each : ∀ alternative ∈ (grammarTable dialect called).alternativesOf.1,
      next armed pending { goal with expressions := alternative :: rest } = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  rw [headed] at evaluated
  have apply := fun alternative (member : alternative ∈ (grammarTable dialect called).alternativesOf.1)
    => sound _ _ _ (each alternative member) weight size calls input armedHold pendingHold final
      position depth ownerDepth light consumedBelow headroomBelow sharedBelow laid placed
  obtain ⟨partStart, partResult, lower, partEvaluated, outcome⟩ := evaluated.cons_cases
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
      exact apply expression member failed (.cons lower alternativeEvaluated more)
    | failure => cases same
    | thrown => cases same
  · cases node with
    | success => simp [NodeResult.lift, Result.failed] at notRead
    | failure => exact Aim.holds_failure notSucceeds
    | thrown rule =>
      rcases throws rule rfl with pendingRule | ⟨alternative, expression, thrown, found,
        alternativeEvaluated⟩
      · exact absurd rfl pendingRule
      · have holds := apply expression (List.mem_of_getElem? found) _
          (.stops lower alternativeEvaluated (by simp [Result.failed]))
        cases aim : goal.aim <;> simp_all [Aim.Holds, Result.failed, NodeResult.lift]

theorem itemStep_sound (sound : NextSound dialect tokens start next)
    (checked : itemStep dialect next armed pending goal = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  unfold itemStep at checked
  split at checked
  · rename_i head headItem
    split at checked
    · rename_i replacements steps
      obtain ⟨replaced, member, stepped⟩ := laid.step headItem steps
      exact sound _ _ _ (List.all_eq_true.mp checked replaced member) weight size calls input
        armedHold pendingHold final position depth ownerDepth light consumedBelow headroomBelow
        sharedBelow stepped placed failed evaluated
    · cases checked
  · cases checked

/-- At the end of input, a first expression `endChecked` checks fails. -/
theorem fails_at_end {part : PegExpression} {rest : List PegExpression}
    {position : Position} {depth : Nat} {last : GrammarToken}
    (headed : goal.expressions = part :: rest) (checked : endChecked dialect goal = true)
    (placed : position.input tokens = [last]) (isEnd : last.kind = .endOfInput) :
    Evaluates (grammarTable dialect) tokens part position depth .failure := by
  simp only [endChecked, headed, Bool.and_eq_true] at checked
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    part position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  have atEnd : (ShapeSet.ofList [53]).has (shapeAt tokens position) = true := by
    rw [ShapeSet.has_ofList, shapeAt, placed, headShape]
    simp [shapeOf, isEnd, otherShape]
  rw [← obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked.2 atEnd)]
  exact evaluated

/-- Out of the items, through every place the owner stands: the end of
input, where the owner is the start symbol, ends a run whose first
expression fails there, and at a place the run goes on against the items
after it, at the place's nonterminal, the depth no shallower where the
place stands at its alternative's depth. -/
theorem callerStep_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start next)
    (checked : callerStep dialect next armed pending goal = true) :
    GoalSound dialect tokens start armed pending goal := by
  intro weight size calls input armedHold pendingHold final position depth ownerDepth light
    consumedBelow headroomBelow sharedBelow laid placed failed evaluated
  simp only [callerStep, Bool.and_eq_true, List.isEmpty_iff, List.append_eq_nil_iff] at checked
  obtain ⟨⟨⟨noChosen, noLater⟩, ended⟩, each⟩ := checked
  obtain ⟨middle, chosenChildren, laterChildren, chosenDerived, _, _, laterDerived, _, follows,
    _⟩ := laid
  rw [noChosen] at chosenDerived
  rw [noLater] at laterDerived
  cases chosenDerived
  cases laterDerived
  rcases follows.callSite with ⟨rfl, last, rfl, isEnd⟩ |
    ⟨caller, after, flat, callerDepth, rest, children, member, derived, shallow, callerFollows,
      deeper, followed⟩
  · rcases Bool.or_eq_true _ _ |>.mp ended with notEnds | endFails
    · simp [startEnds] at notEnds
    · cases headed : goal.expressions with
      | nil => simp [endChecked, headed] at endFails
      | cons part rest =>
        rw [headed] at evaluated
        obtain ⟨partStart, partResult, -, partEvaluated, outcome⟩ := evaluated.cons_cases
        cases Evaluates.deterministic partEvaluated (fails_at_end headed endFails placed isEnd)
        rcases outcome with ⟨_, _, _, same, _⟩ | ⟨_, rfl⟩
        · cases same
        · simp only [endChecked, headed, Bool.and_eq_true] at endFails
          exact Aim.holds_failure endFails.1
  · exact sound _ _ _ (List.all_eq_true.mp each _ member) weight size calls input armedHold
      pendingHold rest position depth callerDepth light consumedBelow headroomBelow
      (fun sharing => by
        simp only [Bool.and_eq_true] at sharing
        have := sharedBelow sharing.1
        have := deeper sharing.2
        omega)
      ⟨input, .nil, children, .done, by simp [DerivationForest.toList],
        by simp [ShallowAt, DerivationForest.toList], derived, shallow, callerFollows,
        by simpa using followed⟩
      placed failed evaluated

theorem pegStep_sound (startEnds : (relationFollow start).has 53 = true)
    (sound : NextSound dialect tokens start next) {part : PegExpression}
    {rest : List PegExpression} (headed : goal.expressions = part :: rest)
    (checked : pegStep dialect next armed pending goal part rest = true) :
    GoalSound dialect tokens start armed pending goal := by
  cases part with
  | sequence parts =>
    simp only [pegStep] at checked
    exact sequence_sound sound headed checked
  | choice alternatives =>
    simp only [pegStep, Bool.and_eq_true, List.all_eq_true] at checked
    exact choice_sound sound headed checked.1 checked.2
  | optional inner =>
    simp only [pegStep, Bool.or_eq_true, Bool.and_eq_true] at checked
    exact optional_sound startEnds sound headed (by
      rcases checked with (⟨⟨notSucceeds, whole⟩, after⟩ | ⟨innerFails, afterRest⟩) |
        ⟨isSucceeds, whole⟩
      · exact .inl ⟨notSucceeds, whole, after⟩
      · exact .inr (.inl ⟨innerFails, afterRest⟩)
      · exact .inr (.inr ⟨isSucceeds, whole⟩))
  | star inner =>
    simp only [pegStep, Bool.and_eq_true, Bool.or_eq_true, Bool.not_eq_true'] at checked
    exact star_sound startEnds sound headed checked.1 checked.2
  | plus inner =>
    simp only [pegStep, Bool.and_eq_true, Bool.not_eq_true'] at checked
    exact plus_sound sound headed checked.1 checked.2
  | followedBy inner =>
    simp only [pegStep, Bool.and_eq_true, Bool.or_eq_true] at checked
    exact followedBy_sound sound headed checked.1 checked.2
  | throwing inner rule =>
    simp only [pegStep, Bool.and_eq_true] at checked
    exact throwing_sound sound headed checked.1 checked.2
  | level inner =>
    simp only [pegStep, Bool.and_eq_true, Bool.or_eq_true] at checked
    exact level_sound sound headed checked.1.1 checked.1.2 checked.2
  | terminal terminal =>
    simp only [pegStep] at checked
    split at checked
    · rename_i read headItem
      simp only [Bool.and_eq_true] at checked
      obtain ⟨⟨⟨whole, readWhole⟩, same⟩, after⟩ := checked
      exact terminal_sound sound headed headItem whole readWhole same after
    · cases checked
  | nonterminal called =>
    simp only [pegStep, Bool.or_eq_true] at checked
    rcases checked with matched | unfolded
    · split at matched
      · rename_i derived headItem
        simp only [Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq, List.contains_iff_mem,
          Bool.not_eq_true', List.isEmpty_eq_false_iff] at matched
        obtain ⟨⟨⟨⟨⟨sharing, rfl⟩, member⟩, readsSomething⟩, measured⟩, after⟩ := matched
        exact nonterminalShared_sound sound headed headItem sharing member readsSomething measured
          after
      · cases matched
    · simp only [Bool.and_eq_true, List.all_eq_true] at unfolded
      exact unfold_sound sound headed unfolded.1.1 unfolded.1.2 unfolded.2
  | labeledChoice | notFollowedBy | touching | opensLevel =>
    simp [pegStep] at checked

/-- A step checked with the state taken as proved at lighter inputs,
where its first expression may begin a loop: the state holds. -/
theorem loopStep_sound {part : PegExpression}
    (stepped : GoalSound dialect tokens start armed
      (if loopHead part then goal :: pending else pending) goal) :
    GoalSound dialect tokens start armed pending goal := by
  split at stepped
  · exact pushed_sound stepped
  · exact stepped

/-- The lockstep clause is sound, at every fuel. -/
theorem lockstep_sound (startEnds : (relationFollow start).has 53 = true) :
    ∀ fuel, NextSound dialect tokens start (lockstep dialect fuel)
  | 0, _, _, _, checked => by simp [lockstep] at checked
  | fuel + 1, armed, pending, goal, checked => by
    have inner := lockstep_sound startEnds fuel
    cases headed : goal.expressions with
    | nil =>
      simp only [lockstep, headed, beq_iff_eq] at checked
      intro _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ evaluated
      rw [headed] at evaluated
      cases evaluated
      rw [checked]
      rfl
    | cons part rest =>
      unfold lockstep at checked
      rw [headed] at checked
      simp only [Bool.or_eq_true, Bool.and_eq_true] at checked
      rcases checked with (⟨_, met⟩ | ⟨notSucceeds, firstFails⟩) | stepped
      · exact closure_sound met
      · exact firstToken_sound startEnds headed notSucceeds firstFails
      · apply loopStep_sound (part := part)
        split at stepped
        · simp only [Bool.or_eq_true, Bool.and_eq_true] at stepped
          rcases stepped with ⟨_, pegStepped⟩ | followed
          · exact pegStep_sound startEnds inner headed pegStepped
          · exact callerStep_sound startEnds inner followed
        · split at stepped
          · exact pegStep_sound startEnds inner headed stepped
          · exact itemStep_sound inner stepped
          · simp only [Bool.or_eq_true] at stepped
            rcases stepped with pegStepped | itemStepped
            · exact pegStep_sound startEnds inner headed pegStepped
            · exact itemStep_sound inner itemStepped

end Soundness

end FormalModel.Grammar
