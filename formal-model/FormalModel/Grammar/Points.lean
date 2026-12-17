import FormalModel.Grammar.SiteCheck

/-!
# Completeness at the PEG points

At a PEG point the relation states the PEG's decision as a premise of
its own constructor, so that the decision holds for the derivation at
hand rather than for every input the follow allows: the obligations of
`Sites`, asked of every such input, do not fit it. Each point is proved
here from its constructor: the parts that need no decision through the
flat reading of `Grammar/Completeness.lean`, the decision from the
premise (`PointComplete`). A flat part whose obligations the site check
settles takes them from `sites_of_point`, its places listed by a
constructor's items, and the node is read through its alternative by
`EvaluatesNode.of_alternative`.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

section Repetition

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {dialect : Dialect} {follow : Follow} {owner : Nonterminal}

/-- A repetition reads every iteration the relation derives, each
reading something, and stops where its expression fails at the input
the derivation leaves: the stop asked only there, where a point's
constructor states it, and each iteration's children `admitted` where
the constructor's premise says so of every child. -/
theorem EvaluatesStar.complete_until (closed : NullableClosed table (nullableNonterminals table))
    {depth : Nat} {inner : PegExpression} {admitted : DerivationTree → Prop}
    (readsSomething : inner.nullableWith (nullableNonterminals table) = false)
    {later : List Item} {ownerDepth weight size : Nat} {middle : List GrammarToken}
    (innerComplete : ∀ input after children position, inputWeight input ≤ weight →
      DerivesItems dialect inner.items input after children →
        Continued dialect follow owner (.many inner.items :: later) after ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            (∀ child ∈ children.toList, admitted child) →
            ShallowAt depth children.toList →
            ChildrenStand tokens dialect depth input children.toList →
            position.input tokens = input →
              ∃ rest, Evaluates table tokens dialect inner position depth
                (.success children.toList.reverse rest depth) ∧ rest.input tokens = after)
    (stops : ∀ position, position.input tokens = middle →
      Evaluates table tokens dialect inner position depth .failure) :
    ∀ measure input children position accumulated, inputWeight input ≤ measure →
      inputWeight input ≤ weight →
      DerivesItems dialect [.many inner.items] input middle children →
        Continued dialect follow owner later middle ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            (∀ child ∈ children.toList, admitted child) →
            ShallowAt depth children.toList → ShallowAt ownerDepth children.toList →
            ChildrenStand tokens dialect depth input children.toList →
              position.input tokens = input →
              ∃ rest, EvaluatesStar table tokens dialect inner position depth accumulated
                (.success (children.toList.reverse ++ accumulated) rest depth) ∧
                rest.input tokens = middle := by
  intro measure
  induction measure using Nat.strongRecOn with
  | _ measure lighterHypothesis =>
    intro input children position accumulated light heavy derived continued small admittedChildren
      shallow ownerShallow standing placed
    cases derived with
    | manyDone final =>
      cases final
      exact ⟨position, .fails (stops position placed), placed⟩
    | manyMore again =>
      obtain ⟨afterFirst, firstChildren, laterChildren, initial, final, rfl⟩ :=
        DerivesItems.split again inner.items [.many inner.items] rfl
      rw [DerivationForest.toList_append] at small admittedChildren shallow ownerShallow standing
      obtain ⟨firstStanding, laterStanding⟩ := ChildrenStand.split initial standing
      obtain ⟨firstRest, firstEvaluated, firstPlaced⟩ :=
        innerComplete input afterFirst firstChildren position heavy initial
          (Continued.append final
            (fun child member => ownerShallow child (List.mem_append_right _ member)) continued)
          (fun child member => small child (List.mem_append_left _ member))
          (fun child member => admittedChildren child (List.mem_append_left _ member))
          (fun child member => shallow child (List.mem_append_left _ member)) firstStanding placed
      have consumed := Evaluates.consumes closed readsSomething firstEvaluated
      have lighterInput : inputWeight afterFirst < measure := by
        simp only [weightAt] at consumed
        rw [firstPlaced, placed] at consumed
        omega
      obtain ⟨rest, more, restPlaced⟩ :=
        lighterHypothesis _ lighterInput afterFirst laterChildren
          firstRest (firstChildren.toList.reverse ++ accumulated) (Nat.le_refl _)
          (Nat.le_trans (DerivesItems.lighter initial) heavy) final continued
          (fun child member => small child (List.mem_append_right _ member))
          (fun child member => admittedChildren child (List.mem_append_right _ member))
          (fun child member => shallow child (List.mem_append_right _ member))
          (fun child member => ownerShallow child (List.mem_append_right _ member)) laterStanding
          firstPlaced
      refine ⟨rest, ?_, restPlaced⟩
      rw [DerivationForest.toList_append, List.reverse_append, List.append_assoc]
      exact .more firstEvaluated consumed more

end Repetition

section Shared

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

theorem PegExpression.flat_of_mem : {parts : List PegExpression} → PegExpression.flatAll parts = true →
    ∀ {part : PegExpression}, part ∈ parts → part.flat = true
  | _ :: _, flat, _, .head _ => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact flat.1
  | _ :: _, flat, _, .tail _ member => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    exact PegExpression.flat_of_mem flat.2 member

/-- In a flat expression every nonterminal stands where the expression
does. -/
theorem OccursIn.placed_of_flat {expression : PegExpression} {later after : List Item}
    {placement placed : Placement} {called : Nonterminal}
    (occurs : OccursIn expression later placement called after placed)
    (flat : expression.flat = true) : placed = placement := by
  induction occurs with
  | nonterminal => rfl
  | sequenceHead _ inductionHypothesis =>
    simp only [PegExpression.flat, PegExpression.flatAll, Bool.and_eq_true] at flat
    exact inductionHypothesis flat.1
  | sequenceTail _ inductionHypothesis =>
    rename_i part parts _ _ _ _ _
    simp only [PegExpression.flat, PegExpression.flatAll, Bool.and_eq_true] at flat
    rw [inductionHypothesis flat.2, Placement.after_flat flat.1]
  | choice member _ inductionHypothesis | labeledChoice member _ inductionHypothesis =>
    exact inductionHypothesis (PegExpression.flat_of_mem flat member)
  | star _ inductionHypothesis | plus _ inductionHypothesis =>
    simp only [PegExpression.flat] at flat
    rw [inductionHypothesis flat, Placement.after_flat flat]
  | optional _ inductionHypothesis | throwing _ inductionHypothesis
    | touching _ inductionHypothesis =>
    exact inductionHypothesis (by simpa [PegExpression.flat] using flat)
  | level | opensLevel => simp [PegExpression.flat] at flat

/-- A flat part of a point's alternative whose places a constructor's
items list: `Follows.point` follows every one. -/
theorem placesFollowed_of_point {owner : Nonterminal} {root : PegExpression} {items : List Item}
    (listed : items ∈ pointItems dialect owner) (entry : pointPlacement owner = Placement.entry)
    (flat : root.flat = true)
    (covered : ∀ place ∈ occurrencesIn root [], place ∈ occurrencesInItems items []) :
    PlacesFollowed dialect start owner root := by
  intro called after placed occurs middle rest children ownerDepth depth derived shallow follows
    allows
  have same := OccursIn.placed_of_flat occurs flat
  subst same
  exact .point listed (covered _ occurs.listed) derived shallow follows (by rw [entry]; exact allows)

/-- A flat part of a point's alternative that the first token settles:
its places stand where one of the constructor's item lists has them,
and the residue of its obligations is empty. -/
theorem sites_of_point (startEnds : (relationFollow dialect start).has 53 = true)
    {owner : Nonterminal} {root : PegExpression} {items : List Item}
    (listed : items ∈ pointItems dialect owner) (entry : pointPlacement owner = Placement.entry)
    (flat : root.flat = true)
    (covered : ∀ place ∈ occurrencesIn root [], place ∈ occurrencesInItems items [])
    (empty : residue dialect owner Placement.entry root [] = []) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start) owner Placement.entry
      root [] :=
  sites_of_residue startEnds (placesFollowed_of_point listed entry flat covered) Placement.entry
    root [] (fun _ _ _ occurs => occurs) (fun _ _ member => by simp [occurrencesInItems] at member)
    (by rw [empty]; simp)

/-- The places of a point's part listed by a constructor's items:
`sites_of_point`'s `covered`, both lists computed. -/
macro "places_listed" : tactic => `(tactic| (
  set_option linter.unusedSimpArgs false in
  simp [occurrencesIn, occurrencesInSequence, occurrencesInAlternatives,
    PegExpression.itemsOfSequence, PegExpression.items, PegExpression.itemsOfAlternatives,
    initializerOperator, occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives]))

/-- A node read through one of its alternatives, every earlier one
declining. -/
theorem EvaluatesNode.of_alternative {nonterminal : Nonterminal} {target : Nat}
    {chosen : PegExpression} {read : List DerivationTree} {children : DerivationForest}
    {position rest : Position} {depth newDepth : Nat}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[target]? = some chosen)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect chosen position depth
      (.success read rest newDepth))
    (declined : ∀ earlier earlierExpression, earlier < target →
      (grammarTable dialect nonterminal).alternativesOf.1[earlier]? = some earlierExpression →
        ∃ result, Evaluates (grammarTable dialect) tokens dialect earlierExpression position depth
            result ∧ Declines (grammarTable dialect nonterminal).alternativesOf.2 result)
    (same : read = children.toList.reverse := by
      simp [DerivationForest.toList_append, DerivationForest.toList]) :
    EvaluatesNode (grammarTable dialect) tokens dialect nonterminal position depth
      (.success (.node nonterminal target children) rest) := by
  subst same
  have reached := EvaluatesAlternatives.reach (nonterminal := nonterminal) found evaluated declined
    target 0 none (Nat.zero_add target)
  rw [DerivationForest.ofReversed_reverse_toList] at reached
  exact reached

/-- A node read through its first alternative. -/
theorem EvaluatesNode.of_first {nonterminal : Nonterminal} {chosen : PegExpression}
    {read : List DerivationTree} {children : DerivationForest} {position rest : Position}
    {depth newDepth : Nat}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[0]? = some chosen)
    (evaluated : Evaluates (grammarTable dialect) tokens dialect chosen position depth
      (.success read rest newDepth))
    (same : read = children.toList.reverse := by
      simp [DerivationForest.toList_append, DerivationForest.toList]) :
    EvaluatesNode (grammarTable dialect) tokens dialect nonterminal position depth
      (.success (.node nonterminal 0 children) rest) :=
  EvaluatesNode.of_alternative found evaluated (fun _ _ below => absurd below (Nat.not_lt_zero _))
    same

end Shared

section DoubleBar

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- `~ specialToken` fails where no special token stands joined: the
stop `doubleBarSelector`'s constructor states. -/
theorem joinedSpecialToken_fails {position : Position} {depth : Nat}
    (ends : beginsWithJoinedSpecialToken (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.touching (.rule .specialToken)) position depth
      .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.touching (.rule .specialToken)) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown rule =>
    exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    cases evaluated with
    | touching joined inner =>
      obtain ⟨tree, node, _⟩ := Evaluates.nonterminal_success inner rfl
      obtain ⟨alternative, expression, alternativeChildren, alternativeDepth, _, found,
        alternativeEvaluated, _, _⟩ := EvaluatesAlternatives.success_alternative node rfl
      simp only [grammarTable, PegExpression.alternativesOf] at found
      have joinedInput := beginsTouching_joined joined
      rcases alternative with _ | _ | _ | _ | _ | _ | alternative <;>
        simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq,
          List.getElem?_nil, reduceCtorEq] at found <;>
        subst found <;>
        obtain ⟨token, inputIs, accepted⟩ :=
          Evaluates.terminal_whole (by decide) alternativeEvaluated <;>
        rw [inputIs] at ends joinedInput <;>
        simp_all [beginsWithJoinedSpecialToken, beginsJoined, Terminal.accepts,
          TokenCondition.isSpecialToken, TokenCondition.isSelectorButNotMinus]

/-- A `||` selector: the PEG reads the joined special tokens the
relation derives and stops where its constructor says none stands
joined. -/
-- spec: syntax.double-bar-selector
theorem doubleBarSelector_pointComplete :
    PointComplete dialect tokens (Follows dialect start) .doubleBarSelector 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | doubleBarSelector items ends =>
    obtain ⟨afterBar, barChildren, starChildren, barPart, starPart, rfl⟩ :=
      DerivesItems.split items [.token .doubleBar] [.many [.touching [.rule .specialToken]]] rfl
    have small := small_of_node light
    have shallow := shallow_of_flat_node bound
    have childrenStanding := Placed.flat_children standing rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨barStanding, starStanding⟩ := ChildrenStand.split barPart childrenStanding
    have starContinued : Continued dialect (Follows dialect start) .doubleBarSelector
        [.many [.touching [.rule .specialToken]]] afterBar depth :=
      ⟨rest, starChildren, starPart,
        fun child member => shallow child (List.mem_append_right _ member), follows⟩
    obtain ⟨barRest, barEvaluated, barPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .token .doubleBar) rfl rfl trivial barPart heavy starContinued
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) barStanding placed
    obtain ⟨starRest, starEvaluated, starPlaced⟩ :=
      EvaluatesStar.complete_until (owner := .doubleBarSelector) (later := [])
        (admitted := fun _ => True) closed
        (by cases dialect <;> decide)
        (fun innerInput after innerChildren innerPosition innerHeavy innerDerived innerContinued
          innerSmall _ innerShallow innerStanding innerPlaced =>
          Evaluates.complete_flat calls closed within (ownerDepth := depth)
            (placement := Placement.entry) (Placement.entry_allows depth)
            (expression := .touching (.rule .specialToken)) rfl (by cases dialect <;> decide)
            (fun middle ownerDepth calledDepth allows ⟨placeRest, placeChildren, placeDerived,
              placeShallow, placeFollows⟩ =>
              .point (owner := .doubleBarSelector)
                (items := [.token .doubleBar, .many [.touching [.rule .specialToken]]])
                (by simp [pointItems])
                (by simp [occurrencesInItems, occurrencesInItem, PegExpression.items])
                placeDerived placeShallow placeFollows (by simpa [pointPlacement] using allows))
            innerDerived innerHeavy innerContinued innerSmall innerShallow innerStanding
            innerPlaced)
        (fun stopPosition stopPlaced => joinedSpecialToken_fails (by rw [stopPlaced]; exact ends))
        (inputWeight afterBar) afterBar starChildren barRest [] (Nat.le_refl _)
        (Nat.le_trans (DerivesItems.lighter barPart) heavy) starPart (Continued.ofFollow follows)
        (fun child member => small child (List.mem_append_right _ member))
        (fun _ _ => trivial)
        (fun child member => shallow child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member)) starStanding barPlaced
    exact ⟨starRest, EvaluatesNode.of_first (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons barEvaluated (.cons (.star starEvaluated) .nil))), starPlaced⟩

end DoubleBar

section LanguageId

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- A choice that never throws succeeds where one of its alternatives
does: it cannot fail, since each alternative would. -/
theorem choice_succeeds {alternatives : List PegExpression} {alternative : PegExpression}
    (member : alternative ∈ alternatives)
    (never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.choice alternatives)).mayThrow = false)
    {position : Position} {depth : Nat} {children : List DerivationTree} {rest : Position}
    {newDepth : Nat}
    (succeeded : Evaluates (grammarTable dialect) tokens dialect alternative position depth
      (.success children rest newDepth)) :
    ∃ choiceChildren choiceRest choiceDepth, Evaluates (grammarTable dialect) tokens dialect
      (.choice alternatives) position depth (.success choiceChildren choiceRest choiceDepth) := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.choice alternatives) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | success => exact ⟨_, _, _, evaluated⟩
  | thrown => exact (obeys.never never).elim
  | failure =>
    have failed := Evaluates.choice_failure evaluated rfl alternative member
    cases Evaluates.deterministic failed succeeded

/-- `("class" | accessModifier)` fails where neither begins the input. -/
theorem classOrModifier_fails {position : Position} {depth : Nat}
    (notWord : beginsWithClassOrAccessModifier (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect
      (.choice [.token .classWord, .terminal .accessModifier]) position depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.choice [.token .classWord, .terminal .accessModifier]) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown => exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    exfalso
    rcases EvaluatesChoice.cons_success (Evaluates.choice_success evaluated rfl) rfl with
      classRead | ⟨_, more⟩
    · obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) classRead
      rw [inputIs] at notWord
      simp_all [beginsWithClassOrAccessModifier, Terminal.accepts]
    · rcases EvaluatesChoice.cons_success more rfl with modifierRead | ⟨_, none⟩
      · obtain ⟨token, inputIs, accepted⟩ := Evaluates.terminal_whole (by decide) modifierRead
        rw [inputIs] at notWord
        simp_all [beginsWithClassOrAccessModifier, Terminal.accepts]
      · exact EvaluatesChoice.nil_success none rfl

/-- `&(classCategory | [accessModifier] "class" name)` succeeds where
`languageIdFollows` holds. -/
theorem languageIdFollows_succeeds {position : Position} {depth : Nat}
    (follows : languageIdFollows (position.input tokens) = true) :
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect
      (.choice [.rule .classCategory,
        .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name]])
      position depth (.success children rest newDepth) := by
  have never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.choice [.rule .classCategory,
        .sequence [.optional (.terminal .accessModifier), .token .classWord,
          .terminal .name]])).mayThrow = false := by cases dialect <;> decide
  cases placed : position.input tokens with
  | nil => rw [placed] at follows; cases follows
  | cons first later =>
    rw [placed] at follows
    simp only [languageIdFollows, Bool.or_eq_true] at follows
    rcases follows with (string | declaration) | classFirst
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .string) (depth := depth) placed (by simpa [Terminal.accepts] using string)
      have node := EvaluatesAlternatives.reach (nonterminal := .classCategory)
        (table := grammarTable dialect)
        (alternatives := (grammarTable dialect .classCategory).alternativesOf.1)
        (labeled := (grammarTable dialect .classCategory).alternativesOf.2) (target := 0)
        (by simp [grammarTable, PegExpression.alternativesOf]) read
        (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
      exact choice_succeeds (.head _) never (Evaluates.nonterminal node)
    · rcases later with _ | ⟨classToken, _ | ⟨name, others⟩⟩ <;>
        simp only [Bool.and_eq_true, beq_iff_eq, Bool.false_eq_true] at declaration
      obtain ⟨⟨modifier, classWord⟩, named⟩ := declaration
      obtain ⟨afterModifier, modifierRead, modifierPlaced⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .accessModifier)
          (depth := depth) placed (by simpa [Terminal.accepts] using modifier)
      obtain ⟨afterClass, classRead, classPlaced⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .kind .classWord)
          (depth := depth) modifierPlaced (by simpa [Terminal.accepts] using classWord)
      obtain ⟨_, nameRead, _⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .name)
          (depth := depth) classPlaced (by simpa [Terminal.accepts] using named)
      have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
          (.optional (.terminal .accessModifier)) position depth
          (.success [.leaf first] afterModifier depth) := Evaluates.optional modifierRead
      exact choice_succeeds (.tail _ (.head _)) never
        (Evaluates.sequence (.cons modifierOptional (.cons classRead (.cons nameRead .nil))))
    · rcases later with _ | ⟨name, others⟩ <;>
        simp only [Bool.and_eq_true, beq_iff_eq, Bool.false_eq_true] at classFirst
      obtain ⟨classWord, named⟩ := classFirst
      obtain ⟨afterFirst, found, _⟩ := Position.next_of_input placed
      have modifierFails : Evaluates (grammarTable dialect) tokens dialect
          (.terminal .accessModifier) position depth .failure :=
        .terminalFails (by
          simp [readAt, found, Terminal.accepts, Terminal.split,
            TokenCondition.isAccessModifier, classWord])
      obtain ⟨afterClass, classRead, classPlaced⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .kind .classWord)
          (depth := depth) placed (by simpa [Terminal.accepts] using classWord)
      obtain ⟨_, nameRead, _⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .name)
          (depth := depth) classPlaced (by simpa [Terminal.accepts] using named)
      have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
          (.optional (.terminal .accessModifier)) position depth (.success [] position depth) :=
        Evaluates.optional modifierFails
      exact choice_succeeds (.tail _ (.head _)) never
        (Evaluates.sequence (.cons modifierOptional (.cons classRead (.cons nameRead .nil))))

/-- `"class"` fails where an access modifier stands: the exclusion in
`("class" | accessModifier)`. -/
theorem classWord_excluded {follow : Follow} {owner : Nonterminal} {placement : Placement}
    {later : List Item} :
    Excludes (grammarTable dialect) tokens dialect follow owner placement false
      (.token .classWord) (.terminal .accessModifier) later := by
  intro _ _ _ input middle children position _ _ _ _ _ _ _ derived _ _ _ _ placed _ _
  cases derived with
  | terminal matched _ =>
    cases matched with
    | whole accepted =>
      obtain ⟨_, found, _⟩ := Position.next_of_input placed
      refine ⟨.failure, .terminalFails ?_, rfl⟩
      simp only [Terminal.accepts, TokenCondition.isAccessModifier, Bool.or_eq_true,
        beq_iff_eq] at accepted
      rcases accepted with (same | same) | same <;>
        simp [readAt, found, Terminal.accepts, Terminal.split, same]

/-- A language id spelled `class` or an access modifier: the PEG reads
the word and the `&` the constructor's `languageIdFollows` passes. -/
-- spec: syntax.language-id
theorem languageId_word_pointComplete :
    PointComplete dialect tokens (Follows dialect start) .languageId 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | languageIdWord items wordFollows =>
    have wordSites : Sites (grammarTable dialect) tokens dialect (Follows dialect start)
        .languageId Placement.entry (.choice [.token .classWord, .terminal .accessModifier]) [] := by
      refine ⟨trivial, by simp, trivial, ?_, trivial⟩
      intro previous member
      simp only [List.nil_append, List.mem_singleton] at member
      subst member
      exact classWord_excluded
    obtain ⟨wordRest, wordEvaluated, wordPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .choice [.token .classWord, .terminal .accessModifier]) rfl
        (by cases dialect <;> decide) wordSites items heavy (Continued.ofFollow follows) (small_of_node light)
        (shallow_of_flat_node bound) (Placed.flat_children standing rfl) placed
    obtain ⟨_, _, _, aheadEvaluated⟩ := languageIdFollows_succeeds (dialect := dialect)
      (depth := depth) (by rw [wordPlaced]; exact wordFollows)
    exact ⟨wordRest, EvaluatesNode.of_first (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons wordEvaluated (.cons (Evaluates.followedBy aheadEvaluated) .nil))),
      wordPlaced⟩

/-- A language id spelled as a name: the `!` passes, since neither
`class` nor an access modifier begins it, and the first alternative
fails there. -/
-- spec: syntax.language-id
theorem languageId_name_pointComplete :
    PointComplete dialect tokens (Follows dialect start) .languageId 1 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | languageIdName items notWord =>
    obtain ⟨nameRest, nameEvaluated, namePlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .terminal .name) rfl rfl trivial items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    have wordFails := classOrModifier_fails (dialect := dialect) (tokens := tokens)
      (depth := depth) (position := position) (by rw [placed]; exact notWord)
    refine ⟨nameRest, EvaluatesNode.of_alternative
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons (Evaluates.notFollowedBy wordFails) (.cons nameEvaluated .nil)))
      (fun earlier earlierExpression below earlierFound => ?_), namePlaced⟩
    obtain rfl : earlier = 0 := by omega
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at earlierFound
    subst earlierFound
    exact ⟨.failure, Evaluates.sequence (.stops wordFails rfl), rfl⟩

end LanguageId

section SlotsAndMethods

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- A method's parts after its access modifier: `messagePattern "="
"(" codeBody ")"` in Newspeak3, `messagePattern "{" codeBody "}"` in
NewspeakNext (`r[syntax.next.method]`). -/
def methodBodyParts : Dialect → List PegExpression
  | .newspeak3 =>
    [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
      .throwing (.token .rightParenthesis) .method]
  | .newspeakNext =>
    [.rule .messagePattern, .token .leftBrace, .rule .codeBody,
      .throwing (.token .rightBrace) .nextMethod]

/-- The items of `methodBodyParts`, as the method's constructors read
them. -/
def methodBodyItems : Dialect → List Item
  | .newspeak3 =>
    [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
      .token .rightParenthesis]
  | .newspeakNext => [.rule .messagePattern, .token .leftBrace, .rule .codeBody, .token .rightBrace]

theorem methodBodyItems_of_parts (dialect : Dialect) :
    methodBodyItems dialect = PegExpression.itemsOfSequence (methodBodyParts dialect) := by
  cases dialect <;> rfl

/-- The obligations of a method's parts after its access modifier: its
two nonterminals stand where `pointItems` lists them. -/
theorem method_body_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    SitesSequence (grammarTable dialect) tokens dialect (Follows dialect start) .method
      Placement.entry (methodBodyParts dialect) [] := by
  cases dialect
  · exact sites_of_point startEnds (root := .sequence _) (items := methodBodyItems .newspeak3)
      (by simp [pointItems, methodBodyItems]) rfl rfl
      (by simp only [methodBodyParts, methodBodyItems]; places_listed) (by decide)
  · exact sites_of_point startEnds (root := .sequence _) (items := methodBodyItems .newspeakNext)
      (by simp [pointItems, methodBodyItems]) rfl rfl
      (by simp only [methodBodyParts, methodBodyItems]; places_listed) (by decide)

/-- An access modifier's terminal fails where none begins the input. -/
theorem accessModifier_fails {position : Position} {depth : Nat}
    (noModifier : beginsWithAccessModifier (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.terminal .accessModifier) position depth
        .failure := by
  refine .terminalFails ?_
  cases placed : position.input tokens with
  | nil =>
    cases found : position.next tokens with
    | none => simp [readAt, found]
    | some pair =>
      have input := Position.next_input found
      rw [placed] at input
      cases input
  | cons first later =>
    rw [placed] at noModifier
    obtain ⟨_, found, _⟩ := Position.next_of_input placed
    simp only [beginsWithAccessModifier] at noModifier
    simp [readAt, found, Terminal.accepts, Terminal.split, noModifier]

/-- A method's derivation reads its access modifier and its parts after
it, or its parts alone where no access modifier begins it, in either
dialect. -/
theorem method_derives_cases {input rest : List GrammarToken} {children : DerivationForest}
    (derived : Derives dialect .method input rest (.node .method 0 children)) :
    DerivesItems dialect (.terminal .accessModifier :: methodBodyItems dialect) input rest
        children ∨
      (DerivesItems dialect (methodBodyItems dialect) input rest children ∧
        beginsWithAccessModifier input = false) := by
  cases derived with
  | methodWithModifier items | methodWithModifierNext items => exact .inl items
  | methodWithoutModifier items noModifier | methodWithoutModifierNext items noModifier =>
    exact .inr ⟨items, noModifier⟩

/-- A method: the PEG's optional access modifier takes the one the
constructor reads, and none where it says none stands first. -/
-- spec: syntax.method
theorem method_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .method 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have childrenStanding := Placed.flat_children standing rfl
  have body := fun {bodyInput : List GrammarToken} {bodyChildren : DerivationForest}
      {bodyPosition : Position} {accumulated : List DerivationTree}
      (bodyDerived : DerivesItems dialect (methodBodyItems dialect) bodyInput rest
        bodyChildren)
      (bodyHeavy : inputWeight bodyInput ≤ weight)
      (bodySmall : ∀ child ∈ bodyChildren.toList, child.walkWeight < size)
      (bodyShallow : ShallowAt depth bodyChildren.toList)
      (bodyStanding : ChildrenStand tokens dialect depth bodyInput bodyChildren.toList)
      (bodyPlaced : bodyPosition.input tokens = bodyInput) =>
    EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (parts := methodBodyParts dialect) (by cases dialect <;> rfl) (by cases dialect <;> decide)
      (method_body_sites startEnds) (methodBodyItems_of_parts dialect ▸ bodyDerived) bodyHeavy (Continued.ofFollow follows) bodySmall
      bodyShallow bodyStanding bodyPlaced (accumulated := accumulated)
  rcases method_derives_cases derived with items | ⟨items, noModifier⟩
  · obtain ⟨afterModifier, modifierChildren, bodyChildren, modifierPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier] (methodBodyItems dialect) rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨-, bodyStanding⟩ := ChildrenStand.split modifierPart childrenStanding
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter modifierPart) heavy
    cases modifierPart with
    | terminal matched final =>
      cases final
      cases matched with
      | whole accepted =>
        rename_i modifierToken
        obtain ⟨modifierRest, modifierRead, modifierPlaced⟩ :=
          Evaluates.terminal_accepts (table := grammarTable dialect) (depth := depth) placed
            accepted
        have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
            (.optional (.terminal .accessModifier)) position depth
            (.success [.leaf modifierToken] modifierRest depth) := Evaluates.optional modifierRead
        obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart
          bodyHeavy
          (fun child member => small child (List.mem_append_right _ member))
          (fun child member => shallow child (List.mem_append_right _ member)) bodyStanding
          modifierPlaced (accumulated := [.leaf modifierToken])
        exact ⟨restPosition, EvaluatesNode.of_first
          (by cases dialect <;> simp [grammarTable, PegExpression.alternativesOf, methodBodyParts])
          (Evaluates.sequence (.cons modifierOptional bodyEvaluated)), restPlaced⟩
  · have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
        (.optional (.terminal .accessModifier)) position depth (.success [] position depth) :=
      Evaluates.optional (accessModifier_fails (by rw [placed]; exact noModifier))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body items heavy small shallow
      childrenStanding placed
      (accumulated := [])
    exact ⟨restPosition, EvaluatesNode.of_first
      (by cases dialect <;> simp [grammarTable, PegExpression.alternativesOf, methodBodyParts])
      (Evaluates.sequence (.cons modifierOptional bodyEvaluated)), restPlaced⟩

/-- One terminal fails where another, read whole and accepting no token
the first accepts, derives: the exclusion in a choice of terminals. -/
theorem terminal_excluded {follow : Follow} {owner : Nonterminal} {placement : Placement}
    {later : List Item} {earlier chosen : Terminal}
    (earlierWhole : ∀ token, earlier.split dialect token = none)
    (chosenWhole : chosen ≠ .closingAngle ∧ chosen ≠ .expectedBar)
    (disjoint : ∀ token, chosen.accepts token = true → earlier.accepts token = false) :
    Excludes (grammarTable dialect) tokens dialect follow owner placement false
      (.terminal earlier) (.terminal chosen) later := by
  intro _ _ _ input middle children position _ _ _ _ _ _ _ derived _ _ _ _ placed _ _
  cases derived with
  | terminal matched _ =>
    cases matched with
    | whole accepted =>
      obtain ⟨_, found, _⟩ := Position.next_of_input placed
      exact ⟨.failure, .terminalFails (by
        simp [readAt, found, disjoint _ accepted, earlierWhole]), rfl⟩
    | closingAngleSplit => exact absurd rfl chosenWhole.1
    | expectedBarSplit => exact absurd rfl chosenWhole.2

/-- The obligations of `("=" | "::=")`: `=` fails where `::=` stands. -/
theorem initializerOperator_sites {follow : Follow} {owner : Nonterminal} {placement : Placement}
    {later : List Item} :
    Sites (grammarTable dialect) tokens dialect follow owner placement initializerOperator
      later := by
  refine ⟨trivial, by simp, trivial, ?_, trivial⟩
  intro previous member
  simp only [List.nil_append, List.mem_singleton] at member
  subst member
  exact terminal_excluded (fun _ => rfl) (by decide) (fun token accepted => by
    simp_all [Terminal.accepts])

/-- The obligations of a lazy slot's parts after its words. -/
theorem lazySlot_body_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    SitesSequence (grammarTable dialect) tokens dialect (Follows dialect start)
      .lazySlot Placement.entry
      [.rule .slotName, .throwing initializerOperator .lazySlot,
        .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot] [] :=
  sites_of_point startEnds (root := .sequence _) (items := [.word "lazy", .rule .slotName,
    .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot])
    (by simp [pointItems]) rfl rfl (by places_listed) (by cases dialect <;> decide)

/-- A terminal reads the token a derivation of it alone matched whole. -/
theorem terminal_of_derived {terminal : Terminal} {input after : List GrammarToken}
    {children : DerivationForest} {position : Position} {depth : Nat}
    (whole : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar)
    (derived : DerivesItems dialect [.terminal terminal] input after children)
    (placed : position.input tokens = input) :
    ∃ token rest, children = .cons (.leaf token) .nil ∧
      Evaluates (grammarTable dialect) tokens dialect (.terminal terminal) position depth
        (.success [.leaf token] rest depth) ∧ rest.input tokens = after ∧
      input = token :: after := by
  cases derived with
  | terminal matched final =>
    cases final
    cases matched with
    | whole accepted =>
      obtain ⟨rest, read, restPlaced⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (depth := depth) placed accepted
      exact ⟨_, rest, rfl, read, restPlaced, rfl⟩
    | closingAngleSplit => exact absurd rfl whole.1
    | expectedBarSplit => exact absurd rfl whole.2

/-- A lazy slot: the PEG's choice of word orders reads the words the
constructor reads, its optional access modifier none where the
constructor says none follows `lazy`. -/
-- spec: syntax.lazy-slot
theorem lazySlot_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .lazySlot 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have childrenStanding := Placed.flat_children standing rfl
  have body := fun {bodyInput : List GrammarToken} {bodyChildren : DerivationForest}
      {bodyPosition : Position} {accumulated : List DerivationTree}
      (bodyDerived : DerivesItems dialect [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot]
        bodyInput rest bodyChildren)
      (bodyHeavy : inputWeight bodyInput ≤ weight)
      (bodySmall : ∀ child ∈ bodyChildren.toList, child.walkWeight < size)
      (bodyShallow : ShallowAt depth bodyChildren.toList)
      (bodyStanding : ChildrenStand tokens dialect depth bodyInput bodyChildren.toList)
      (bodyPlaced : bodyPosition.input tokens = bodyInput) =>
    EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (parts := [.rule .slotName, .throwing initializerOperator .lazySlot,
        .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot]) rfl
      (by cases dialect <;> decide)
      (lazySlot_body_sites startEnds) bodyDerived bodyHeavy (Continued.ofFollow follows) bodySmall
      bodyShallow bodyStanding bodyPlaced (accumulated := accumulated)
  have finish := fun {headChildren bodyChildren : DerivationForest} {headRest restPosition : Position}
      (headEvaluated : Evaluates (grammarTable dialect) tokens dialect
        (.choice [.sequence [.word "lazy", .optional (.terminal .accessModifier)],
          .sequence [.terminal .accessModifier, .word "lazy"]]) position depth
        (.success headChildren.toList.reverse headRest depth))
      (bodyEvaluated : EvaluatesSequence (grammarTable dialect) tokens dialect
        [.rule .slotName, .throwing initializerOperator .lazySlot,
          .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot] headRest depth
        headChildren.toList.reverse
        (.success (bodyChildren.toList.reverse ++ headChildren.toList.reverse) restPosition depth))
      =>
    EvaluatesNode.of_first (nonterminal := .lazySlot) (children := headChildren.append bodyChildren)
      (read := (headChildren.append bodyChildren).toList.reverse)
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons headEvaluated (by
        simpa [DerivationForest.toList_append] using bodyEvaluated)) :
        Evaluates (grammarTable dialect) tokens dialect (grammarTable dialect .lazySlot) position
          depth (.success (headChildren.append bodyChildren).toList.reverse restPosition depth)) rfl
  have lazyWhole : (Terminal.word "lazy") ≠ .closingAngle ∧ (Terminal.word "lazy") ≠ .expectedBar :=
    by decide
  have modifierWhole : Terminal.accessModifier ≠ .closingAngle ∧
      Terminal.accessModifier ≠ .expectedBar := by decide
  cases derived with
  | lazySlotAlone items noModifier =>
    obtain ⟨afterLazy, lazyChildren, bodyChildren, lazyPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.word "lazy"] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨-, bodyStanding⟩ := ChildrenStand.split lazyPart childrenStanding
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter lazyPart) heavy
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, inputIs⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart placed
    rw [List.cons.injEq] at inputIs
    rw [inputIs.2] at noModifier
    have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
        (.optional (.terminal .accessModifier)) lazyRest depth (.success [] lazyRest depth) :=
      Evaluates.optional (accessModifier_fails (by rw [lazyPlaced]; exact noModifier))
    have first : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.word "lazy", .optional (.terminal .accessModifier)]) position depth
        (.success [.leaf lazyToken] lazyRest depth) :=
      Evaluates.sequence (.cons lazyRead (.cons modifierOptional .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) bodyStanding
      lazyPlaced (accumulated := [.leaf lazyToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf lazyToken) .nil)
      (Evaluates.choice (.decided first (by simp [Result.failed]))) bodyEvaluated, restPlaced⟩
  | lazySlotLazyFirst items =>
    obtain ⟨afterWords, wordChildren, bodyChildren, wordPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.word "lazy", .terminal .accessModifier] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨-, bodyStanding⟩ := ChildrenStand.split wordPart childrenStanding
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter wordPart) heavy
    obtain ⟨afterLazy, lazyChildren, modifierChildren, lazyPart, modifierPart, rfl⟩ :=
      DerivesItems.split wordPart [.word "lazy"] [.terminal .accessModifier] rfl
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, _⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart placed
    obtain ⟨modifierToken, modifierRest, rfl, modifierRead, modifierPlaced, _⟩ :=
      terminal_of_derived (depth := depth) modifierWhole modifierPart lazyPlaced
    have modifierOptional : Evaluates (grammarTable dialect) tokens dialect
        (.optional (.terminal .accessModifier)) lazyRest depth
        (.success [.leaf modifierToken] modifierRest depth) := Evaluates.optional modifierRead
    have first : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.word "lazy", .optional (.terminal .accessModifier)]) position depth
        (.success [.leaf modifierToken, .leaf lazyToken] modifierRest depth) :=
      Evaluates.sequence (.cons lazyRead (.cons modifierOptional .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) bodyStanding
      modifierPlaced (accumulated := [.leaf modifierToken, .leaf lazyToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf lazyToken)
      (.cons (.leaf modifierToken) .nil))
      (Evaluates.choice (.decided first (by simp [Result.failed]))) bodyEvaluated, restPlaced⟩
  | lazySlotModifierFirst items =>
    obtain ⟨afterWords, wordChildren, bodyChildren, wordPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier, .word "lazy"] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨-, bodyStanding⟩ := ChildrenStand.split wordPart childrenStanding
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter wordPart) heavy
    obtain ⟨afterModifier, modifierChildren, lazyChildren, modifierPart, lazyPart, rfl⟩ :=
      DerivesItems.split wordPart [.terminal .accessModifier] [.word "lazy"] rfl
    obtain ⟨modifierToken, modifierRest, rfl, modifierRead, modifierPlaced, inputIs⟩ :=
      terminal_of_derived (depth := depth) modifierWhole modifierPart placed
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, _⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart modifierPlaced
    have lazyFails : Evaluates (grammarTable dialect) tokens dialect (.word "lazy") position depth
        .failure := by
      obtain ⟨_, found, _⟩ := Position.next_of_input (inputIs ▸ placed)
      have accepted := Evaluates.terminal_whole modifierWhole modifierRead
      obtain ⟨_, firstIs, modifierAccepted⟩ := accepted
      rw [placed, inputIs, List.cons.injEq] at firstIs
      obtain ⟨rfl, _⟩ := firstIs
      refine .terminalFails ?_
      simp only [Terminal.accepts, TokenCondition.isAccessModifier, Bool.or_eq_true,
        beq_iff_eq] at modifierAccepted
      rcases modifierAccepted with (same | same) | same <;>
        simp [readAt, found, Terminal.accepts, Terminal.split, TokenCondition.isWord, same]
    have second : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.terminal .accessModifier, .word "lazy"]) position depth
        (.success [.leaf lazyToken, .leaf modifierToken] lazyRest depth) :=
      Evaluates.sequence (.cons modifierRead (.cons lazyRead .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) bodyStanding
      lazyPlaced (accumulated := [.leaf lazyToken, .leaf modifierToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf modifierToken)
      (.cons (.leaf lazyToken) .nil))
      (Evaluates.choice (.failed (Evaluates.sequence (.stops lazyFails rfl))
        (.decided second (by simp [Result.failed])))) bodyEvaluated, restPlaced⟩

/-- The PEG's optional initializer of a slot definition. -/
abbrev slotInitializerExpression : PegExpression :=
  .optional (.choice [.sequence [initializerOperator, .throwing (.rule .expression) .slotDefinition,
    .throwing (.token .dot) .slotDefinition], .token .dot])

/-- The obligations of a slot definition's initializer, which the first
token settles. -/
theorem slotInitializer_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start)
      .slotDefinition Placement.entry slotInitializerExpression [] :=
  sites_of_point startEnds (root := slotInitializerExpression)
    (items := [.rule .slotName, .slotInitializer])
    (by simp [pointItems]) rfl rfl (by places_listed) (by cases dialect <;> decide)

/-- A slot definition: the PEG's first alternative reads the access
modifier the constructor reads, and fails where it says none stands,
where the second reads the slot's name. -/
-- spec: syntax.slot-definition
theorem slotDefinition_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .slotDefinition 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have childrenStanding := Placed.flat_children standing rfl
  have nameSite : ∀ {later : List Item}, (later = [.slotInitializer]) →
      Sites (grammarTable dialect) tokens dialect (Follows dialect start)
        .slotDefinition Placement.entry (.rule .slotName) later := by
    intro later isLater middle ownerDepth calledDepth allows ⟨placeRest, placeChildren,
      placeDerived, placeShallow, placeFollows⟩
    subst isLater
    exact .point (owner := .slotDefinition) (later := [.slotInitializer])
      (items := [.rule .slotName, .slotInitializer]) (by simp [pointItems])
      (by simp [occurrencesInItems, occurrencesInItem]) placeDerived placeShallow placeFollows
      (by simpa [pointPlacement] using allows)
  have finish := fun {headChildren tailChildren : DerivationForest}
      {headRest restPosition : Position} {headDepth : Nat}
      (headEvaluated : Evaluates (grammarTable dialect) tokens dialect
        (.choice [
          .sequence [.terminal .accessModifier, .throwing (.rule .slotName) .slotDefinition],
          .sequence [.notFollowedBy (.terminal .accessModifier), .rule .slotName]]) position depth
        (.success headChildren.toList.reverse headRest depth))
      (tailEvaluated : Evaluates (grammarTable dialect) tokens dialect slotInitializerExpression
        headRest depth (.success tailChildren.toList.reverse restPosition headDepth)) =>
    EvaluatesNode.of_first (nonterminal := .slotDefinition)
      (children := headChildren.append tailChildren)
      (read := (headChildren.append tailChildren).toList.reverse)
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons headEvaluated (.cons tailEvaluated (by
        simpa [DerivationForest.toList_append] using EvaluatesSequence.nil))) :
        Evaluates (grammarTable dialect) tokens dialect (grammarTable dialect .slotDefinition)
          position depth
          (.success (headChildren.append tailChildren).toList.reverse restPosition headDepth))
      rfl
  have modifierWhole : Terminal.accessModifier ≠ .closingAngle ∧
      Terminal.accessModifier ≠ .expectedBar := by decide
  have tailFor := fun {tailInput : List GrammarToken} {tailChildren : DerivationForest}
      {tailPosition : Position}
      (tailDerived : DerivesItems dialect [.slotInitializer] tailInput rest tailChildren)
      (tailHeavy : inputWeight tailInput ≤ weight)
      (tailSmall : ∀ child ∈ tailChildren.toList, child.walkWeight < size)
      (tailShallow : ShallowAt depth tailChildren.toList)
      (tailStanding : ChildrenStand tokens dialect depth tailInput tailChildren.toList)
      (tailPlaced : tailPosition.input tokens = tailInput) =>
    Evaluates.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (expression := slotInitializerExpression) rfl (by cases dialect <;> decide)
      (slotInitializer_sites startEnds) tailDerived tailHeavy (Continued.ofFollow follows)
      tailSmall tailShallow tailStanding tailPlaced
  cases derived with
  | slotDefinitionWithModifier items =>
    obtain ⟨afterHead, headChildren, tailChildren, headPart, tailPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier, .rule .slotName] [.slotInitializer] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨headStanding, tailStanding⟩ := ChildrenStand.split headPart childrenStanding
    have tailContinued : Continued dialect (Follows dialect start) .slotDefinition
        [.slotInitializer] afterHead depth :=
      ⟨rest, tailChildren, tailPart,
        fun child member => shallow child (List.mem_append_right _ member), follows⟩
    obtain ⟨headRest, headSequence, headPlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (parts := [.terminal .accessModifier, .throwing (.rule .slotName) .slotDefinition]) rfl
        (by cases dialect <;> decide) ⟨trivial, nameSite rfl, trivial⟩ headPart heavy
        tailContinued (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) headStanding placed
        (accumulated := [])
    obtain ⟨restPosition, tailEvaluated, restPlaced⟩ := tailFor tailPart
      (Nat.le_trans (DerivesItems.lighter headPart) heavy)
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) tailStanding
      headPlaced
    exact ⟨restPosition, finish (Evaluates.choice (.decided (Evaluates.sequence (by
      simpa using headSequence)) (by simp [Result.failed]))) tailEvaluated, restPlaced⟩
  | slotDefinitionWithoutModifier items noModifier =>
    obtain ⟨afterHead, headChildren, tailChildren, headPart, tailPart, rfl⟩ :=
      DerivesItems.split items [.rule .slotName] [.slotInitializer] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨headStanding, tailStanding⟩ := ChildrenStand.split headPart childrenStanding
    have tailContinued : Continued dialect (Follows dialect start) .slotDefinition
        [.slotInitializer] afterHead depth :=
      ⟨rest, tailChildren, tailPart,
        fun child member => shallow child (List.mem_append_right _ member), follows⟩
    have modifierFails := accessModifier_fails (dialect := dialect) (tokens := tokens)
      (depth := depth) (position := position) (by rw [placed]; exact noModifier)
    obtain ⟨headRest, headSequence, headPlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (parts := [.rule .slotName]) rfl (by cases dialect <;> decide) ⟨nameSite rfl, trivial⟩
        headPart heavy tailContinued
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) headStanding placed
        (accumulated := [])
    obtain ⟨restPosition, tailEvaluated, restPlaced⟩ := tailFor tailPart
      (Nat.le_trans (DerivesItems.lighter headPart) heavy)
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) tailStanding
      headPlaced
    have second : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.notFollowedBy (.terminal .accessModifier), .rule .slotName]) position depth
        (.success headChildren.toList.reverse headRest depth) :=
      Evaluates.sequence (.cons (Evaluates.notFollowedBy modifierFails) (by
        simpa [notFollowedByResult] using headSequence))
    exact ⟨restPosition, finish (Evaluates.choice (.failed
      (Evaluates.sequence (.stops modifierFails rfl))
      (.decided second (by simp [Result.failed])))) tailEvaluated, restPlaced⟩

end SlotsAndMethods

section Inheritance

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- A word's terminal reads only its word. -/
theorem word_read_begins {text : String} {position rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens dialect (.word text) position depth
      (.success children rest newDepth)) :
    ∃ token after, position.input tokens = token :: after ∧ TokenCondition.isWord text token :=
  by
  obtain ⟨token, inputIs, accepted⟩ :=
    Evaluates.terminal_whole (by simp) evaluated
  exact ⟨token, _, inputIs, by simpa [Terminal.accepts] using accepted⟩

/-- `inheritancePrefix` fails where no prefix word begins the input: it
reads only `outer`, `self` or `super` first, and throws only after
`outer`. -/
theorem inheritancePrefix_fails {position : Position} {depth : Nat}
    (noPrefix : beginsWithInheritancePrefix (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.rule .inheritancePrefix) position depth
        .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.rule .inheritancePrefix) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown rule =>
    exfalso
    have within : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
        (.rule .inheritancePrefix)).throws.within (terminalSure (.word "outer")) = true := by
      cases dialect <;> decide
    cases throwsHere : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
        (.rule .inheritancePrefix)).throws.has (shapeAt tokens position) with
    | false => exact obeys.throws throwsHere
    | true =>
      have sure := ShapeSet.has_of_within within throwsHere
      cases inputIs : position.input tokens with
      | nil =>
        rw [shapeAt, inputIs, headShape, terminalSure_not_end] at sure
        cases sure
      | cons token after =>
        rw [shapeAt, inputIs, headShape] at sure
        have accepted := accepts_of_terminalSure sure
        rw [inputIs] at noPrefix
        simp_all [beginsWithInheritancePrefix, Terminal.accepts]
  | success children rest newDepth =>
    exfalso
    obtain ⟨_, node, _⟩ := Evaluates.nonterminal_success evaluated rfl
    obtain ⟨alternative, expression, _, _, _, found, alternativeEvaluated, _, _⟩ :=
      EvaluatesAlternatives.success_alternative node rfl
    simp only [grammarTable, PegExpression.alternativesOf] at found
    rcases alternative with _ | _ | _ | alternative <;>
      simp only [List.getElem?_cons_succ, List.getElem?_cons_zero, Option.some.injEq,
        List.getElem?_nil, reduceCtorEq] at found <;>
      subst found
    · obtain ⟨_, _, _, outerRead, _⟩ :=
        EvaluatesSequence.cons_success (Evaluates.sequence_success alternativeEvaluated) rfl
      obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins outerRead
      rw [inputIs] at noPrefix
      simp_all [beginsWithInheritancePrefix]
    all_goals
      obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins alternativeEvaluated
      rw [inputIs] at noPrefix
      simp_all [beginsWithInheritancePrefix]

/-- `("outer" | "self" | "super")` fails where no prefix word begins
the input. -/
theorem prefixWords_fail {position : Position} {depth : Nat}
    (noPrefix : beginsWithInheritancePrefix (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect
      (.choice [.word "outer", .word "self", .word "super"]) position depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.choice [.word "outer", .word "self", .word "super"]) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown => exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    exfalso
    rcases EvaluatesChoice.cons_success (Evaluates.choice_success evaluated rfl) rfl with
      read | ⟨_, more⟩
    · obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins read
      rw [inputIs] at noPrefix
      simp_all [beginsWithInheritancePrefix]
    rcases EvaluatesChoice.cons_success more rfl with read | ⟨_, more⟩
    · obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins read
      rw [inputIs] at noPrefix
      simp_all [beginsWithInheritancePrefix]
    rcases EvaluatesChoice.cons_success more rfl with read | ⟨_, none⟩
    · obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins read
      rw [inputIs] at noPrefix
      simp_all [beginsWithInheritancePrefix]
    · exact EvaluatesChoice.nil_success none rfl

/-- The PEG's superclass clause without a prefix after its `!`. -/
abbrev plainClauseTail : PegExpression :=
  .sequence [.terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)]

/-- The obligations of a superclass clause's name, type arguments and
message, which the first token settles. -/
theorem plainClauseTail_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start)
      .inheritanceClause Placement.entry plainClauseTail [] :=
  sites_of_point startEnds (root := plainClauseTail)
    (items := [.terminal .name, .optional [.rule .typeArguments], .optional [.rule .message]])
    (by simp [pointItems]) rfl rfl (by places_listed) (by cases dialect <;> decide)

/-- A superclass clause without a prefix: the `!` passes and the first
alternative fails, since no prefix word begins it. -/
-- spec: syntax.inheritance-clause
theorem inheritanceClause_plain_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .inheritanceClause 1 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | inheritanceClausePlain items noPrefix =>
    obtain ⟨tailRest, tailEvaluated, tailPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := plainClauseTail) rfl (by cases dialect <;> decide)
        (plainClauseTail_sites startEnds) items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    have wordsFail := prefixWords_fail (dialect := dialect) (tokens := tokens) (depth := depth)
      (position := position) (by rw [placed]; exact noPrefix)
    have prefixFails := inheritancePrefix_fails (dialect := dialect) (tokens := tokens)
      (depth := depth) (position := position) (by rw [placed]; exact noPrefix)
    refine ⟨tailRest, ?_, tailPlaced⟩
    have tailSequence : EvaluatesSequence (grammarTable dialect) tokens dialect
        [.terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)] position
        depth [] (.success children.toList.reverse tailRest depth) := by
      cases tailEvaluated with
      | sequence evaluated => exact evaluated
    have evaluated : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.notFollowedBy (.choice [.word "outer", .word "self", .word "super"]),
          .terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)])
        position depth (.success children.toList.reverse tailRest depth) :=
      Evaluates.sequence (.cons (Evaluates.notFollowedBy wordsFail) (by simpa using tailSequence))
    refine EvaluatesNode.of_alternative (by simp [grammarTable, PegExpression.alternativesOf])
      evaluated (fun earlier earlierExpression below earlierFound => ?_) rfl
    obtain rfl : earlier = 0 := by omega
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at earlierFound
    subst earlierFound
    exact ⟨.failure, Evaluates.sequence (.stops prefixFails rfl), rfl⟩

/-- `"extends"` fails where the input does not begin with it. -/
theorem extendsWord_fails {position : Position} {depth : Nat}
    (noExtends : beginsWithExtends (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.word "extends") position depth .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.word "extends") position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown => exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    exfalso
    obtain ⟨token, after, inputIs, isWord⟩ := word_read_begins evaluated
    rw [inputIs] at noExtends
    simp_all [beginsWithExtends]

/-- The PEG's class factory after its `!`. -/
abbrev classFactoryTail : PegExpression := .sequence [.rule .messagePattern]

/-- The obligations of a class factory's message pattern, which the
first token settles. -/
theorem classFactoryTail_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start)
      .classFactory Placement.entry classFactoryTail [] :=
  sites_of_point startEnds (root := classFactoryTail) (items := [.rule .messagePattern])
    (by simp [pointItems]) rfl rfl (by places_listed) (by cases dialect <;> decide)

/-- A NewspeakNext class's factory pattern: the `!` passes, since
`extends` does not begin it. -/
-- spec: syntax.next.class-declaration
theorem classFactory_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .classFactory 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | classFactory items noExtends =>
    obtain ⟨tailRest, tailEvaluated, tailPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := classFactoryTail) rfl (by cases dialect <;> decide)
        (classFactoryTail_sites startEnds) items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    have wordFails := extendsWord_fails (dialect := dialect) (tokens := tokens) (depth := depth)
      (position := position) (by rw [placed]; exact noExtends)
    refine ⟨tailRest, ?_, tailPlaced⟩
    have tailSequence : EvaluatesSequence (grammarTable dialect) tokens dialect
        [.rule .messagePattern] position depth [] (.success children.toList.reverse tailRest depth) := by
      cases tailEvaluated with
      | sequence evaluated => exact evaluated
    have evaluated : Evaluates (grammarTable dialect) tokens dialect
        (.sequence [.notFollowedBy (.word "extends"), .rule .messagePattern])
        position depth (.success children.toList.reverse tailRest depth) :=
      Evaluates.sequence (.cons (Evaluates.notFollowedBy wordFails) (by simpa using tailSequence))
    refine EvaluatesNode.of_alternative (by simp [grammarTable, PegExpression.alternativesOf])
      evaluated (fun earlier earlierExpression below earlierFound => ?_) rfl
    omega

end Inheritance

section InstanceSide

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- Whether an item is a terminal. -/
def Item.isTerminal : Item → Bool
  | .terminal _ => true
  | _ => false

/-- Whether an item reads a terminal wherever it derives: a terminal, or
a choice each of whose alternatives names one outright. -/
def Item.readsSurely : Item → Bool
  | .terminal _ => true
  | .choice alternatives => alternatives.all fun alternative => alternative.any Item.isTerminal
  | _ => false

/-- A choice whose alternatives each name a terminal outright reads one
in each alternative: the alternative names at least one item that reads
surely. -/
theorem readsSurely_first {first : List Item} {others : List (List Item)}
    (surely : (Item.choice (first :: others)).readsSurely = true) :
    1 ≤ first.countP Item.readsSurely := by
  simp only [Item.readsSurely, List.all_cons, Bool.and_eq_true, List.any_eq_true] at surely
  obtain ⟨⟨item, member, isTerminal⟩, _⟩ := surely
  refine List.countP_pos_iff.mpr ⟨item, member, ?_⟩
  cases item <;> simp_all [Item.readsSurely, Item.isTerminal]

theorem readsSurely_others {first : List Item} {others : List (List Item)}
    (surely : (Item.choice (first :: others)).readsSurely = true) :
    (Item.choice others).readsSurely = true := by
  simp only [Item.readsSurely, List.all_cons, Bool.and_eq_true] at surely ⊢
  exact surely.2

/-- Every item that reads surely reads a terminal of the frontier: a
derivation's frontier holds at least as many terminals as its items
read surely. -/
theorem DerivesItems.readsSurely_le {items : List Item} {input rest : List GrammarToken}
    {children : DerivationForest}
    (derived : DerivesItems dialect items input rest children) :
    items.countP Item.readsSurely ≤ children.frontier.length :=
  match derived with
  | .done => by simp
  | .terminal _ later => by
    have below := DerivesItems.readsSurely_le later
    simp only [List.countP_cons, Item.readsSurely, DerivationForest.frontier,
      DerivationTree.frontier, List.length_append, List.length_singleton]
    simp
    omega
  | .symbol _ later => by
    have below := DerivesItems.readsSurely_le later
    simp only [List.countP_cons, Item.readsSurely, DerivationForest.frontier, List.length_append]
    simp
    omega
  | .optionalPresent _ later => by
    have below := DerivesItems.readsSurely_le later
    simp only [List.countP_cons, Item.readsSurely, DerivationForest.frontier_append,
      List.length_append]
    simp
    omega
  | .optionalAbsent later
  | .manyDone later => by
    have below := DerivesItems.readsSurely_le later
    simp only [List.countP_cons, Item.readsSurely]
    simpa using below
  | .manyMore again => by
    have below := DerivesItems.readsSurely_le again
    simp only [List.countP_cons, List.countP_append, Item.readsSurely] at below ⊢
    simp at below ⊢
    omega
  | .choiceFirst (first := first) (others := others) chosen => by
    have below := DerivesItems.readsSurely_le chosen
    rw [List.countP_append] at below
    rw [List.countP_cons]
    cases surely : (Item.choice (first :: others)).readsSurely with
    | false => simp; omega
    | true =>
      have atLeast := readsSurely_first surely
      simp
      omega
  | .choiceLater (first := first) (others := others) chosen => by
    have below := DerivesItems.readsSurely_le chosen
    rw [List.countP_cons] at below ⊢
    cases surely : (Item.choice (first :: others)).readsSurely with
    | false => simp at below ⊢; omega
    | true =>
      rw [readsSurely_others surely] at below
      simpa using below
  | .touching _ later => by
    have below := DerivesItems.readsSurely_le later
    simp only [List.countP_cons, List.countP_append, Item.readsSurely] at below ⊢
    simp at below ⊢
    omega
termination_by structural derived

/-- A method without an access modifier in NewspeakNext reads three
terminals at least -- its pattern reads one, then `{` and `}` -- or
begins with its `{` where its pattern read nothing, which no class head
begins. -/
theorem method_next_frontier_long {input rest : List GrammarToken}
    {children : DerivationForest}
    (items : DerivesItems dialect
      [.rule .messagePattern, .token .leftBrace, .rule .codeBody, .token .rightBrace] input rest
      children) :
    3 ≤ children.frontier.length ∨ beginsWithClassHead input = false := by
  obtain ⟨middle, patternChildren, bodyChildren, patternPart, bodyPart, rfl⟩ :=
    DerivesItems.split items [.rule .messagePattern]
      [.token .leftBrace, .rule .codeBody, .token .rightBrace] rfl
  have bodyLong : 2 ≤ bodyChildren.frontier.length :=
    Nat.le_trans (by decide) (DerivesItems.readsSurely_le bodyPart)
  rw [DerivationForest.frontier_append, List.length_append]
  cases patternFrontier : patternChildren.frontier with
  | cons first later =>
    left
    simp only [List.length_cons]
    omega
  | nil =>
    right
    have consumed := DerivesItems.consumes patternPart
    rw [patternFrontier] at consumed
    simp only [consumeAll, Option.some.injEq] at consumed
    subst consumed
    cases bodyPart with
    | terminal matched _ =>
      cases matched with
      | whole accepted =>
        simp only [Terminal.accepts, beq_iff_eq] at accepted
        unfold beginsWithClassHead
        split <;> simp_all [TokenCondition.isAccessModifier]

/-- A lazy slot or a method reads at least three terminals, or no class
head begins its input (`method_next_frontier_long`). -/
theorem member_frontier_long {nonterminal : Nonterminal} {input rest : List GrammarToken}
    {tree : DerivationTree} (which : nonterminal = .lazySlot ∨ nonterminal = .method)
    (derives : Derives dialect nonterminal input rest tree) :
    3 ≤ tree.frontier.length ∨ beginsWithClassHead input = false := by
  rcases which with rfl | rfl <;> cases derives
  case methodWithoutModifierNext =>
    simp only [DerivationTree.frontier]
    exact method_next_frontier_long ‹DerivesItems _ _ _ _ _›
  all_goals
    left
    simp only [DerivationTree.frontier]
    refine Nat.le_trans ?_ (DerivesItems.readsSurely_le ‹DerivesItems _ _ _ _ _›)
    decide

/-- A token no split applies to is read whole, as the terminal it is. -/
theorem consumeTerminal_unsplit {first terminal : GrammarToken} {later after : List GrammarToken}
    (consumed : consumeTerminal dialect (first :: later) terminal = some after)
    (notSelector : first.kind ≠ .binarySelector) (notDoubleBar : first.kind ≠ .doubleBar) :
    terminal = first ∧ after = later := by
  by_cases same : first = terminal
  · subst same
    simp only [consumeTerminal, ↓reduceIte, Option.some.injEq] at consumed
    exact ⟨rfl, consumed.symm⟩
  · have angle : splitClosingAngle dialect first = none := by
      simp [splitClosingAngle, notSelector]
    have bar : splitDoubleBar dialect first = none := by
      simp [splitDoubleBar, notDoubleBar]
    simp [consumeTerminal, same, angle, bar] at consumed

theorem isName_unsplit {token : GrammarToken} (named : TokenCondition.isName token = true) :
    token.kind ≠ .binarySelector ∧ token.kind ≠ .doubleBar := by
  simp only [TokenCondition.isName, Bool.or_eq_true, beq_iff_eq] at named
  constructor <;> intro kindIs <;> rw [kindIs] at named <;> simp at named

theorem isAccessModifier_unsplit {token : GrammarToken}
    (modifier : TokenCondition.isAccessModifier token = true) :
    token.kind ≠ .binarySelector ∧ token.kind ≠ .doubleBar := by
  simp only [TokenCondition.isAccessModifier, Bool.or_eq_true, beq_iff_eq] at modifier
  constructor <;> intro kindIs <;> rw [kindIs] at modifier <;> simp at modifier

/-- An input that begins as a nested class begins with words no split
applies to, so terminals a derivation read from it, three at least,
begin so too: the converse of `beginsWithClassHead_of_consumed`. -/
theorem beginsWithClassHead_of_reading {input after terminals : List GrammarToken}
    (consumed : consumeAll dialect input terminals = some after) (long : 3 ≤ terminals.length)
    (head : beginsWithClassHead input = true) : beginsWithClassHead terminals = true := by
  obtain ⟨one, two, three, more, rfl⟩ :
      ∃ one two three more, terminals = one :: two :: three :: more := by
    match terminals, long with
    | one :: two :: three :: more, _ => exact ⟨one, two, three, more, rfl⟩
    | [], long => simp at long
    | [_], long => simp at long
    | [_, _], long => simp at long
  match input, head with
  | first :: second :: later, head =>
    simp only [consumeAll, Option.bind_eq_some_iff] at consumed
    obtain ⟨afterOne, oneConsumed, afterOneStep⟩ := consumed
    obtain ⟨afterTwo, twoConsumed, afterTwoStep⟩ := afterOneStep
    obtain ⟨afterThree, threeConsumed, _⟩ := afterTwoStep
    have classUnsplit : ∀ token : GrammarToken, token.kind = .classWord →
        token.kind ≠ .binarySelector ∧ token.kind ≠ .doubleBar := fun token kindIs => by
      rw [kindIs]; exact ⟨by decide, by decide⟩
    simp only [beginsWithClassHead, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at head
    rcases head with ⟨firstClass, secondName⟩ | ⟨⟨firstModifier, secondClass⟩, laterName⟩
    · obtain ⟨rfl, rfl⟩ := consumeTerminal_unsplit oneConsumed (classUnsplit _ firstClass).1
        (classUnsplit _ firstClass).2
      obtain ⟨rfl, rfl⟩ := consumeTerminal_unsplit twoConsumed (isName_unsplit secondName).1
        (isName_unsplit secondName).2
      simp [beginsWithClassHead, firstClass, secondName]
    · match later, laterName with
      | name :: _, named =>
        obtain ⟨rfl, rfl⟩ := consumeTerminal_unsplit oneConsumed
          (isAccessModifier_unsplit firstModifier).1 (isAccessModifier_unsplit firstModifier).2
        obtain ⟨rfl, rfl⟩ := consumeTerminal_unsplit twoConsumed (classUnsplit _ secondClass).1
          (classUnsplit _ secondClass).2
        obtain ⟨rfl, rfl⟩ := consumeTerminal_unsplit threeConsumed (isName_unsplit named).1
          (isName_unsplit named).2
        simp [beginsWithClassHead, firstModifier, secondClass, named]

/-- A committed lazy slot or method stands where no class head begins
the input: its frontier begins otherwise, and is three terminals long
at least, read whole wherever a class head stood. -/
theorem committed_member_not_head {nonterminal : Nonterminal} {input rest : List GrammarToken}
    {tree : DerivationTree} (which : nonterminal = .lazySlot ∨ nonterminal = .method)
    (derives : Derives dialect nonterminal input rest tree)
    (committed : memberCommitted tree = true) : beginsWithClassHead input = false := by
  cases headIs : beginsWithClassHead input with
  | false => rfl
  | true =>
    rcases member_frontier_long which derives with long | notHead
    · have frontierHead := beginsWithClassHead_of_reading (Derives.consumes derives) long headIs
      rcases which with rfl | rfl <;> cases derives <;> simp_all [memberCommitted]
    · rw [notHead] at headIs
      cases headIs

/-- The class head's parts succeed only where a class head begins the
input. -/
theorem classHead_success_begins {table : Nonterminal → PegExpression} {position rest : Position}
    {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates table tokens dialect (.sequence classHeadParts) position depth
      (.success children rest newDepth)) :
    beginsWithClassHead (position.input tokens) = true := by
  obtain ⟨_, optionalRest, _, optionalEvaluated, afterOptional⟩ :=
    EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
  obtain ⟨_, classRest, _, classEvaluated, afterClass⟩ :=
    EvaluatesSequence.cons_success afterOptional rfl
  obtain ⟨_, _, _, nameEvaluated, _⟩ := EvaluatesSequence.cons_success afterClass rfl
  obtain ⟨classToken, classRead, _⟩ := Evaluates.terminal_success classEvaluated rfl
  obtain ⟨nameToken, nameRead, _⟩ := Evaluates.terminal_success nameEvaluated rfl
  obtain ⟨classInput, classAccepted⟩ := readAt_some_whole (by decide) classRead
  obtain ⟨nameInput, nameAccepted⟩ := readAt_some_whole (by decide) nameRead
  simp only [Terminal.accepts, beq_iff_eq] at classAccepted nameAccepted
  rcases Evaluates.optional_success optionalEvaluated rfl with present | ⟨_, _, restIs, _⟩
  · obtain ⟨modifier, modifierRead, _⟩ := Evaluates.terminal_success present rfl
    obtain ⟨modifierInput, modifierAccepted⟩ := readAt_some_whole (by decide) modifierRead
    simp only [Terminal.accepts] at modifierAccepted
    rw [modifierInput, classInput, nameInput]
    simp [beginsWithClassHead, modifierAccepted, classAccepted, nameAccepted]
  · rw [restIs] at classInput
    rw [classInput, nameInput]
    simp [beginsWithClassHead, classAccepted, nameAccepted]

/-- The class head's parts fail where no class head begins the input:
they throw nothing. -/
theorem classHead_fails {position : Position} {depth : Nat}
    (absent : beginsWithClassHead (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.sequence classHeadParts) position depth
        .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.sequence classHeadParts) position depth
  cases result with
  | failure => exact evaluated
  | success =>
    rw [classHead_success_begins evaluated] at absent
    cases absent
  | thrown =>
    have obeys := Evaluates.obeys (grammarStarts_closed dialect)
      (grammarTable_admits dialect).closed evaluated
    exact (obeys.never (by cases dialect <;> decide)).elim

/-- `nestedClass` fails plainly where no class head begins the input:
its lookahead fails. -/
theorem nestedClass_fails {position : Position} {depth : Nat}
    (absent : beginsWithClassHead (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect (.rule .nestedClass) position depth
        .failure := by
  have lookFailed : Evaluates (grammarTable dialect) tokens dialect
      (.followedBy (.sequence classHeadParts)) position depth .failure :=
    Evaluates.followedBy (classHead_fails absent)
  have node : EvaluatesAlternatives (grammarTable dialect) tokens dialect .nestedClass
      (grammarTable dialect .nestedClass).alternativesOf.1
      (grammarTable dialect .nestedClass).alternativesOf.2 0 none position depth .failure :=
    .fails (levelResult := none)
      (expression := .sequence [.followedBy (.sequence classHeadParts),
        .level (.rule .classDeclaration)])
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.stops lookFailed rfl)) rfl rfl
  exact Evaluates.nonterminal node

/-- The obligation the instance side's completeness rests on, at the
place its labeled choice stands: the lazy slot declines wherever the
method behind it derives. A lazy slot may throw where a method
derives -- `lazy where {` throws `syntax.lazy-slot` at `{`, where the
method `lazy where { T :: receiverType } = ( ^1 )` derives -- so the
first token does not settle it. -/
def instanceSideExclusion : Obligation :=
  .excludes Placement.entry true (.rule .lazySlot) (.rule .method) [.many instanceMember.items]

/-- The lockstep clause settles the instance side's exclusion: where the
method derives, the lazy slot's PEG fails or throws step by step against
the method's derivation. -/
theorem instanceSideExclusion_holds (startEnds : (relationFollow dialect start).has 53 = true) :
    instanceSideExclusion.Holds dialect tokens start .instanceSide := by
  have places : PlacesFollowed dialect start .instanceSide (.star instanceMember) :=
    placesFollowed_of_point (items := [.many instanceMember.items])
      (by simp [pointItems, PegExpression.items, PegExpression.itemsOfAlternatives,
        PegExpression.itemsOfSequence]) rfl (by decide) (by
        intro place member
        simp [occurrencesIn, occurrencesInSequence, occurrencesInAlternatives, PegExpression.items,
          PegExpression.itemsOfAlternatives, PegExpression.itemsOfSequence] at member
        simp only [occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives,
          PegExpression.items, PegExpression.itemsOfAlternatives, PegExpression.itemsOfSequence]
        rcases member with same | same | same <;>
          simp [same, occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives])
  have placedIn : PlacedIn (.star instanceMember)
      ((PegExpression.rule .method).items ++ [.many instanceMember.items]) := by
    intro called after member
    apply OccursIn.of_items (placement := Placement.entry) (.star instanceMember)
    simp only [occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives,
      PegExpression.items, PegExpression.itemsOfAlternatives, PegExpression.itemsOfSequence,
      List.mem_cons, List.append_nil, List.nil_append, List.cons_append,
      List.not_mem_nil, or_false] at member ⊢
    simp only [Prod.mk.injEq] at member ⊢
    rcases member with same | same | same | same <;> simp only [same, and_self, true_or, or_true]
  exact excludes_of_lockstep startEnds places placedIn (by cases dialect <;> decide)

/-- An instance side: the PEG reads every member the relation derives --
a nested class by the induction, a lazy slot or a method, which begins
with no class head by the constructor's premise, behind `nestedClass`'s
plain failure and `!([accessModifier] "class" name)` -- and stops at
the `)` that follows, given the lazy slot's exclusion by the method. -/
-- spec: syntax.instance-side
theorem instanceSide_pointComplete (startEnds : (relationFollow dialect start).has 53 = true)
    (exclusion : instanceSideExclusion.Holds dialect tokens start .instanceSide) :
    PointComplete dialect tokens (Follows dialect start) .instanceSide 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have childrenStanding := Placed.flat_children standing rfl
  have sitesOf : ∀ called, called = .nestedClass ∨ called = .lazySlot ∨ called = .method →
      Sites (grammarTable dialect) tokens dialect (Follows dialect start) .instanceSide
        Placement.entry (.rule called) [.many instanceMember.items] :=
    fun called member _ _ _ allows ⟨_, _, placeDerived, placeShallow, placeFollows⟩ =>
      .point (owner := .instanceSide) (items := [.many instanceMember.items])
        (by simp [pointItems, PegExpression.items, PegExpression.itemsOfAlternatives,
          PegExpression.itemsOfSequence])
        (by rcases member with rfl | rfl | rfl <;>
          simp [occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives,
            PegExpression.items, PegExpression.itemsOfAlternatives,
            PegExpression.itemsOfSequence])
        placeDerived placeShallow placeFollows (by simpa [pointPlacement] using allows)
  cases derived with
  | instanceSide items committed =>
    have admitted : ∀ child ∈ children.toList, memberCommitted child = true := by
      simpa [membersCommitted, List.all_eq_true] using committed
    obtain ⟨starRest, starEvaluated, starPlaced⟩ :=
      EvaluatesStar.complete_until (owner := .instanceSide) (later := []) (inner := instanceMember)
        (admitted := fun child => memberCommitted child = true) closed
        (by cases dialect <;> decide)
        (fun memberInput after memberChildren memberPosition memberHeavy memberDerived
          memberContinued memberSmall memberAdmitted memberShallow memberStanding
          memberPlaced => by
          cases memberDerived with
          | choiceFirst chosen =>
            obtain ⟨nestedRest, nestedEvaluated, nestedPlaced⟩ :=
              Evaluates.complete_flat calls closed within (ownerDepth := depth)
                (placement := Placement.entry) (Placement.entry_allows depth)
                (expression := .rule .nestedClass) rfl rfl (sitesOf _ (.inl rfl)) chosen
                memberHeavy memberContinued memberSmall memberShallow memberStanding
                memberPlaced
            exact ⟨nestedRest, .choice (.decided nestedEvaluated (by simp [Result.failed])),
              nestedPlaced⟩
          | choiceLater chosen =>
            cases chosen with
            | choiceLater more => cases more
            | choiceFirst inner =>
              have absent : beginsWithClassHead memberInput = false := by
                cases inner with
                | choiceFirst lazyChosen =>
                  cases lazyChosen with
                  | symbol derives final =>
                    cases final
                    exact committed_member_not_head (.inl rfl) derives
                      (memberAdmitted _ (by simp [DerivationForest.toList]))
                | choiceLater methodChosen =>
                  cases methodChosen with
                  | choiceLater exhausted => cases exhausted
                  | choiceFirst methodItems =>
                    cases methodItems with
                    | symbol derives final =>
                      cases final
                      exact committed_member_not_head (.inr rfl) derives
                        (memberAdmitted _ (by simp [DerivationForest.toList]))
              rw [← memberPlaced] at absent
              obtain ⟨labeledRest, labeledEvaluated, labeledPlaced⟩ :=
                Evaluates.complete_flat calls closed within (ownerDepth := depth)
                  (placement := Placement.entry) (Placement.entry_allows depth)
                  (expression := .labeledChoice [.rule .lazySlot, .rule .method]) rfl
                  (by cases dialect <;> decide)
                  (by
                    refine ⟨sitesOf _ (Or.inr (Or.inl rfl)), (fun _ member => by cases member), ?_⟩
                    refine ⟨sitesOf _ (Or.inr (Or.inr rfl)), ?_, trivial⟩
                    intro previous member
                    simp only [List.nil_append, List.mem_singleton] at member
                    subst member
                    exact exclusion)
                  inner memberHeavy memberContinued memberSmall memberShallow memberStanding
                  memberPlaced
              have guarded : Evaluates (grammarTable dialect) tokens dialect
                  (.sequence [.notFollowedBy (.sequence classHeadParts),
                    .labeledChoice [.rule .lazySlot, .rule .method]]) memberPosition depth
                  (.success memberChildren.toList.reverse labeledRest depth) := by
                refine Evaluates.sequence (.cons (Evaluates.notFollowedBy (classHead_fails absent))
                  (.cons labeledEvaluated ?_))
                simpa using (EvaluatesSequence.nil (table := grammarTable dialect)
                  (tokens := tokens) (input := labeledRest) (depth := depth)
                  (accumulated := memberChildren.toList.reverse))
              exact ⟨labeledRest, .choice (.failed (nestedClass_fails absent)
                (.decided guarded (by simp [Result.failed]))), labeledPlaced⟩)
        (fun stopPosition stopPlaced =>
          failsBefore_of_checked (owner := .instanceSide) (placement := Placement.entry) startEnds
            (by cases dialect <;> decide) weight size calls rest stopPosition depth depth
            (Nat.le_trans (DerivesItems.lighter items) heavy) (Placement.entry_allows depth)
            within (Continued.ofFollow follows) stopPlaced)
        (inputWeight input) input children position [] (Nat.le_refl _) heavy items
        (Continued.ofFollow follows) small admitted shallow shallow childrenStanding placed
    exact ⟨starRest, EvaluatesNode.of_first (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.star starEvaluated), starPlaced⟩

end InstanceSide

section SuperSend

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- A level around a flat part of a point's alternative whose places a
constructor's items list, at a point whose nonterminals stand inside
that level: `Follows.point` follows every place. -/
theorem placesFollowed_of_level_point {owner : Nonterminal} {inner : PegExpression}
    {items : List Item} (listed : items ∈ pointItems dialect owner)
    (deeper : pointPlacement owner = Placement.entry.deeper) (flat : inner.flat = true)
    (covered : ∀ place ∈ occurrencesIn inner [], place ∈ occurrencesInItems items []) :
    PlacesFollowed dialect start owner (.level inner) := by
  intro called after placed occurs middle rest children ownerDepth depth derived shallow follows
    allows
  cases occurs with
  | level within =>
    have same := OccursIn.placed_of_flat within flat
    subst same
    exact .point listed (covered _ within.listed) derived shallow follows
      (by rw [deeper]; exact allows)

/-- A repetition never fails: it ends where its part does not go on. -/
theorem EvaluatesStar.not_failure {table : Nonterminal → PegExpression} {inner : PegExpression}
    {input : Position} {depth : Nat} {accumulated : List DerivationTree} {result : Result}
    (evaluated : EvaluatesStar table tokens dialect inner input depth accumulated result) :
    result ≠ .failure :=
  match evaluated with
  | .more _ _ again => EvaluatesStar.not_failure again
  | .unconsumed .. => nofun
  | .fails _ => nofun
  | .throws _ => nofun
termination_by structural evaluated

/-- `operandBegins` succeeds where `beginsWithOperand` holds. -/
theorem operandBegins_succeeds {position : Position} {depth : Nat}
    (begins : beginsWithOperand (position.input tokens) = true) :
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect operandBegins position
      depth (.success children rest newDepth) := by
  have never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      operandBegins).mayThrow = false := by cases dialect <;> decide
  unfold operandBegins at never ⊢
  cases placed : position.input tokens with
  | nil => rw [placed] at begins; cases begins
  | cons first later =>
    rw [placed] at begins
    simp only [beginsWithOperand, Bool.or_eq_true, Bool.and_eq_true, beq_iff_eq] at begins
    rcases begins with ((((((((((name | string) | decimal) | radix) | symbol) | head) |
      parenthesis) | bracket) | brace) | angle) | ⟨⟨minus, spelled⟩, number⟩)
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .name) (depth := depth) placed (by simpa [Terminal.accepts] using name)
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .string) (depth := depth) placed (by simpa [Terminal.accepts] using string)
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .decimalNumber) (depth := depth) placed
        (by simp [Terminal.accepts, decimal])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .radixNumber) (depth := depth) placed
        (by simp [Terminal.accepts, radix])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .symbol) (depth := depth) placed (by simp [Terminal.accepts, symbol])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .stringHead) (depth := depth) placed
        (by simp [Terminal.accepts, head])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .leftParenthesis) (depth := depth) placed
        (by simp [Terminal.accepts, parenthesis])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .leftBracket) (depth := depth) placed
        (by simp [Terminal.accepts, bracket])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .leftBrace) (depth := depth) placed
        (by simp [Terminal.accepts, brace])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .lessThan) (depth := depth) placed
        (by simp [Terminal.accepts, angle])
      exact choice_succeeds (by simp) never read
    · cases later with
      | nil => simp at number
      | cons numberToken others =>
        simp only [Bool.and_eq_true, beq_iff_eq] at number
        obtain ⟨joined, isDecimal⟩ := number
        obtain ⟨minusRest, minusRead, minusPlaced⟩ := Evaluates.terminal_accepts
          (table := grammarTable dialect) (terminal := .selector "-") (depth := depth) placed
          (by simp [Terminal.accepts, minus, spelled])
        obtain ⟨_, numberRead, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
          (terminal := .kind .decimalNumber) (depth := depth) minusPlaced
          (by simp [Terminal.accepts, isDecimal])
        have touched : beginsTouching tokens minusRest = true := by
          obtain ⟨_, found, _⟩ := Position.next_of_input minusPlaced
          simp [beginsTouching, found, joined]
        exact choice_succeeds (by simp) never
          (Evaluates.sequence (.cons minusRead (.cons (Evaluates.touching touched numberRead) .nil)))

/-- `(binarySelector | "=" | "<" | ">" | "|")`, the binary operators
`messageBegins` reads as one token. -/
abbrev singleOperator : PegExpression :=
  .choice [.token .binarySelector, .token .equals, .token .lessThan, .token .greaterThan,
    .token .bar]

/-- `messageBegins` after its optional `<-:`. -/
abbrev messageAfterOperator : PegExpression :=
  .choice [.terminal .name, .token .keyword, .sequence [singleOperator, operandBegins],
    .sequence [.token .doubleBar, .star (.touching (.rule .specialToken)),
      .notFollowedBy (.touching (.rule .specialToken)), operandBegins]]

/-- `messageBegins` after its optional `<-:` succeeds where
`beginsWithMessageAfterOperator` holds. -/
theorem messageAfterOperator_succeeds {position : Position} {depth : Nat}
    (begins : beginsWithMessageAfterOperator (position.input tokens) = true) :
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect messageAfterOperator
      position depth (.success children rest newDepth) := by
  have never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      messageAfterOperator).mayThrow = false := by cases dialect <;> decide
  have starNever : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.star (.touching (.rule .specialToken)))).mayThrow = false := by
    cases dialect <;> decide
  cases placed : position.input tokens with
  | nil => rw [placed] at begins; cases begins
  | cons first later =>
    rw [placed] at begins
    simp only [beginsWithMessageAfterOperator, Bool.or_eq_true, Bool.and_eq_true,
      beq_iff_eq] at begins
    rcases begins with ((name | keyword) | ⟨selector, operand⟩) | ⟨bar, operand⟩
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .name) (depth := depth) placed (by simpa [Terminal.accepts] using name)
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
        (terminal := .kind .keyword) (depth := depth) placed
        (by simp [Terminal.accepts, keyword])
      exact choice_succeeds (by simp) never read
    · obtain ⟨_, selectorRest, selectorDepth, selectorEvaluated⟩ :
          ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect singleOperator
            position depth (.success children rest newDepth) := by
        have selectorNever : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
            singleOperator).mayThrow = false := by cases dialect <;> decide
        rcases selector with (((same | same) | same) | same) | same <;>
          obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
            (terminal := .kind first.kind) (depth := depth) placed (by simp [Terminal.accepts]) <;>
          rw [same] at read <;>
          exact choice_succeeds (by simp) selectorNever read
      have selectorPlaced : selectorRest.input tokens = later := by
        obtain ⟨alternative, member, read⟩ :=
          EvaluatesChoice.decided_member (Evaluates.choice_success selectorEvaluated rfl) nofun
        simp only [List.mem_cons, List.not_mem_nil, or_false] at member
        rcases member with rfl | rfl | rfl | rfl | rfl <;>
          obtain ⟨_, inputIs, _⟩ := Evaluates.terminal_whole (by decide) read <;>
          rw [placed] at inputIs <;>
          exact (List.cons.inj inputIs).2.symm
      obtain ⟨_, _, _, operandEvaluated⟩ := operandBegins_succeeds (dialect := dialect)
        (depth := selectorDepth) (by rw [selectorPlaced]; exact operand)
      exact choice_succeeds (by simp) never
        (Evaluates.sequence (.cons selectorEvaluated (.cons operandEvaluated .nil)))
    · obtain ⟨barRest, barRead, barPlaced⟩ := Evaluates.terminal_accepts
        (table := grammarTable dialect) (terminal := .kind .doubleBar) (depth := depth) placed
        (by simp [Terminal.accepts, bar])
      obtain ⟨starResult, starEvaluated⟩ := Evaluates.total (tokens := tokens)
        (dialect := dialect) (grammarTable_admits dialect)
        (.star (.touching (.rule .specialToken))) barRest depth
      cases starResult with
      | failure =>
        cases starEvaluated with
        | star starred => exact absurd rfl (EvaluatesStar.not_failure starred)
      | thrown =>
        exact ((Evaluates.obeys (grammarStarts_closed dialect)
          (grammarTable_admits dialect).closed starEvaluated).never starNever).elim
      | success starChildren starRest starDepth =>
        have starPlaced : starRest.input tokens = afterJoinedSpecialTokens later := by
          cases starEvaluated with
          | star starred => rw [EvaluatesStar.joinedSpecialTokens_rest starred rfl rfl, barPlaced]
        obtain ⟨_, _, _, operandEvaluated⟩ := operandBegins_succeeds (dialect := dialect)
          (depth := starDepth) (by rw [starPlaced]; exact operand)
        have stopped : Evaluates (grammarTable dialect) tokens dialect
            (.notFollowedBy (.touching (.rule .specialToken))) starRest starDepth
            (.success [] starRest starDepth) :=
          Evaluates.notFollowedBy (joinedSpecialToken_fails
            (by rw [starPlaced]; exact afterJoinedSpecialTokens_ends later))
        exact choice_succeeds (by simp) never
          (Evaluates.sequence (.cons barRead (.cons starEvaluated
            (.cons stopped (.cons operandEvaluated .nil)))))

/-- `messageBegins` succeeds where `beginsWithMessage` holds. -/
theorem messageBegins_succeeds {position : Position} {depth : Nat}
    (begins : beginsWithMessage (position.input tokens) = true) :
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect messageBegins position
      depth (.success children rest newDepth) := by
  cases placed : position.input tokens with
  | nil => rw [placed] at begins; cases begins
  | cons first later =>
    rw [placed] at begins
    simp only [beginsWithMessage] at begins
    by_cases operator : first.kind = .eventualSendOperator
    · simp only [operator, beq_self_eq_true, ↓reduceIte] at begins
      obtain ⟨operatorRest, operatorRead, operatorPlaced⟩ := Evaluates.terminal_accepts
        (table := grammarTable dialect) (terminal := .kind .eventualSendOperator) (depth := depth)
        placed (by simp [Terminal.accepts, operator])
      obtain ⟨_, _, _, afterEvaluated⟩ := messageAfterOperator_succeeds (dialect := dialect)
        (depth := depth) (by rw [operatorPlaced]; exact begins)
      have optionalRead : Evaluates (grammarTable dialect) tokens dialect
          (.optional (.token .eventualSendOperator)) position depth
          (.success [.leaf first] operatorRest depth) := Evaluates.optional operatorRead
      exact ⟨_, _, _, Evaluates.sequence (.cons optionalRead (.cons afterEvaluated .nil))⟩
    · have notOperator : (first.kind == .eventualSendOperator) = false := by simpa using operator
      simp only [notOperator, Bool.false_eq_true, ↓reduceIte] at begins
      obtain ⟨_, found, _⟩ := Position.next_of_input placed
      have operatorFails : Evaluates (grammarTable dialect) tokens dialect
          (.token .eventualSendOperator) position depth .failure :=
        .terminalFails (by simp [readAt, found, Terminal.accepts, Terminal.split, operator])
      obtain ⟨_, _, _, afterEvaluated⟩ := messageAfterOperator_succeeds (dialect := dialect)
        (depth := depth) (by rw [placed]; exact begins)
      have optionalRead : Evaluates (grammarTable dialect) tokens dialect
          (.optional (.token .eventualSendOperator)) position depth (.success [] position depth) :=
        Evaluates.optional operatorFails
      exact ⟨_, _, _, Evaluates.sequence (.cons optionalRead (.cons afterEvaluated .nil))⟩

/-- `"super" [typeArguments]`, which the primary reads inside its
level. -/
abbrev superWithTypeArguments : PegExpression :=
  .sequence [.word "super", .optional (.rule .typeArguments)]

/-- The primary's alternatives before `super`'s: each a level whose
inside fails at `super`. -/
theorem primary_earlier_level {earlier : Nat} {earlierExpression : PegExpression}
    (below : earlier < 5)
    (earlierFound : (grammarTable dialect .primary).alternativesOf.1[earlier]? =
      some earlierExpression) :
    ∃ inner, earlierExpression = .level inner ∧
      (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
        inner).mayNotFail.has (identifierShape "super") = false := by
  cases dialect <;>
  rcases earlier with _ | _ | _ | _ | _ | earlier <;>
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      List.getElem?_cons_succ, Option.some.injEq] at earlierFound <;>
  first
    | omega
    | (subst earlierFound; exact ⟨_, rfl, by decide⟩)

/-- A `super` send's primary: the PEG reads `super` and its type
arguments inside the level the primary opens, and the `&` the
constructor's `beginsWithMessage` passes; the earlier alternatives fail
at `super`, which none of them begins with. -/
-- spec: syntax.super
theorem primary_super_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .primary 5 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  cases derived with
  | primarySuper items begins =>
    have superShape : shapeAt tokens position = identifierShape "super" := by
      match items with
      | .terminal (.whole accepted) _ =>
        simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true,
          beq_iff_eq] at accepted
        simp [shapeAt, placed, headShape, shapeOf, accepted]
    have opened : nestingWeight .primary 5 children = 1 := rfl
    have shallow := shallow_of_wrapped_node (by decide) opened bound
    have wrappedStanding := Placed.wrapped_children standing (by decide) opened
    have deep := nestingWeight_le_nestingDepth .primary 5 children
    rw [opened] at deep
    have within : ¬ nestingLimit ≤ depth := by omega
    have superSites : Sites (grammarTable dialect) tokens dialect (Follows dialect start)
        .primary Placement.entry.deeper superWithTypeArguments [] :=
      sites_of_residue startEnds
        (placesFollowed_of_level_point (items := [.word "super", .optional [.rule .typeArguments]])
          (by simp [pointItems]) rfl rfl (by places_listed))
        Placement.entry.deeper superWithTypeArguments [] (fun _ _ _ occurs => .level occurs)
        (fun _ _ member => by simp [occurrencesInItems] at member) (by
          rw [show residue dialect .primary Placement.entry.deeper superWithTypeArguments [] = [] by
            cases dialect <;> decide]
          simp)
    obtain ⟨superRest, superEvaluated, superPlaced⟩ :=
      Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth)
        (placement := Placement.entry.deeper)
        (by simp [Placement.Allows, Placement.deeper, Placement.entry])
        (expression := superWithTypeArguments) rfl (by cases dialect <;> decide) superSites
        (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using items) heavy
        (Continued.ofFollow follows) (small_of_node light) shallow wrappedStanding placed
    obtain ⟨_, _, _, aheadEvaluated⟩ := messageBegins_succeeds (dialect := dialect)
      (depth := depth) (by rw [superPlaced]; exact begins)
    refine ⟨superRest, ?_, superPlaced⟩
    have levelEvaluated := Evaluates.level within superEvaluated
    have aheadThrowing := Evaluates.throwing (rule := .super) (Evaluates.followedBy aheadEvaluated)
    simp only [levelResult, followedByResult, throwingResult] at levelEvaluated aheadThrowing
    have evaluated := Evaluates.sequence (.cons levelEvaluated (.cons aheadThrowing .nil))
    refine EvaluatesNode.of_alternative
      (by cases dialect <;> simp [grammarTable, PegExpression.alternativesOf])
      evaluated (fun earlier earlierExpression below earlierFound => ?_)
    obtain ⟨inner, rfl, innerFails⟩ := primary_earlier_level below earlierFound
    obtain ⟨innerResult, innerEvaluated⟩ := Evaluates.total (tokens := tokens)
      (grammarTable_admits dialect) inner position (depth + 1)
    have failed : innerResult = .failure :=
      (Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
        innerEvaluated).mayNotFail (by rw [superShape]; exact innerFails)
    subst failed
    refine ⟨_, Evaluates.level within innerEvaluated, ?_⟩
    cases dialect <;> simp [levelResult, Declines, grammarTable, PegExpression.alternativesOf]

end SuperSend

section UnreservedWords

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- `&"{"` succeeds where a `{` begins the input. -/
theorem leftBrace_succeeds {position : Position} {depth : Nat}
    (brace : beginsWithLeftBrace (position.input tokens) = true) :
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens dialect
      (.token .leftBrace) position depth (.success children rest newDepth) := by
  cases placed : position.input tokens with
  | nil => rw [placed] at brace; cases brace
  | cons token after =>
    rw [placed] at brace
    obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable dialect)
      (dialect := dialect) (terminal := .kind .leftBrace) (depth := depth) placed
      (by simpa [Terminal.accepts, beginsWithLeftBrace] using brace)
    exact ⟨_, _, _, read⟩

/-- `"object" ("{" | "extends")` fails where no object literal begins
the input. -/
theorem objectLiteralBegins_fails {position : Position} {depth : Nat}
    (noObject : beginsWithObjectLiteral (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens dialect objectLiteralBegins position depth
      .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    objectLiteralBegins position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  cases result with
  | failure => exact evaluated
  | thrown => exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    exfalso
    obtain ⟨_, objectRest, _, objectEvaluated, more⟩ :=
      EvaluatesSequence.cons_success (Evaluates.sequence_success evaluated) rfl
    obtain ⟨_, _, _, secondEvaluated, _⟩ := EvaluatesSequence.cons_success more rfl
    obtain ⟨objectToken, objectIs, objectAccepted⟩ :=
      Evaluates.terminal_whole (by decide) objectEvaluated
    simp only [Terminal.accepts] at objectAccepted
    rcases EvaluatesChoice.cons_success (Evaluates.choice_success secondEvaluated rfl) rfl with
      braceEvaluated | ⟨_, others⟩
    · obtain ⟨braceToken, braceIs, braceAccepted⟩ :=
        Evaluates.terminal_whole (by decide) braceEvaluated
      simp only [Terminal.accepts] at braceAccepted
      rw [objectIs, braceIs] at noObject
      simp_all [beginsWithObjectLiteral]
    · rcases EvaluatesChoice.cons_success others rfl with extendsEvaluated | ⟨_, none⟩
      · obtain ⟨extendsToken, extendsIs, extendsAccepted⟩ :=
          Evaluates.terminal_whole (by decide) extendsEvaluated
        simp only [Terminal.accepts] at extendsAccepted
        rw [objectIs, extendsIs] at noObject
        simp_all [beginsWithObjectLiteral]
      · exact EvaluatesChoice.nil_success none rfl

/-- A class's factory pattern `extends`: the PEG reads the word and the
`&"{"` the constructor's `beginsWithLeftBrace` passes; the first
alternative's `!"extends"` fails there. -/
-- spec: syntax.next.unreserved-word
theorem classFactory_extends_pointComplete :
    PointComplete dialect tokens (Follows dialect start) .classFactory 1 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | classFactoryExtends items brace =>
    obtain ⟨wordRest, wordEvaluated, wordPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .word "extends") rfl rfl trivial items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    obtain ⟨_, _, _, braceEvaluated⟩ := leftBrace_succeeds (dialect := dialect) (depth := depth)
      (by rw [wordPlaced]; exact brace)
    refine ⟨wordRest, EvaluatesNode.of_alternative
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons wordEvaluated (.cons (Evaluates.followedBy braceEvaluated) .nil)))
      (fun earlier earlierExpression below earlierFound => ?_), wordPlaced⟩
    obtain rfl : earlier = 0 := by omega
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at earlierFound
    subst earlierFound
    have refused := Evaluates.notFollowedBy (input := position) wordEvaluated
    simp only [notFollowedByResult] at refused
    exact ⟨.failure, Evaluates.sequence (.stops refused rfl), rfl⟩

/-- Type arguments, which begin with `[`, fail at a `{`. -/
theorem typeArguments_fail_at_brace (dialect : Dialect) :
    (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.rule .typeArguments)).mayNotFail.has (otherShape .leftBrace) = false := by
  cases dialect <;> decide

/-- A generic keyword fails where a name stands before a `{`: its type
arguments, which begin with `[`, fail at the `{`. -/
theorem genericKeyword_fails_at_brace {position : Position} {depth : Nat}
    {token : GrammarToken} {after : List GrammarToken}
    (placed : position.input tokens = token :: after)
    (named : TokenCondition.isName token = true) (brace : beginsWithLeftBrace after = true) :
    Evaluates (grammarTable dialect) tokens dialect (.rule .genericKeyword) position depth
      .failure := by
  obtain ⟨nameRest, nameRead, namePlaced⟩ := Evaluates.terminal_accepts
    (table := grammarTable dialect) (dialect := dialect) (terminal := .name) (depth := depth)
    placed (by simpa [Terminal.accepts] using named)
  have braceShape : shapeAt tokens nameRest = otherShape .leftBrace := by
    cases after with
    | nil => cases brace
    | cons second _ =>
      simp only [beginsWithLeftBrace, beq_iff_eq] at brace
      simp [shapeAt, namePlaced, headShape, shapeOf, brace]
  obtain ⟨argumentsResult, argumentsEvaluated⟩ := Evaluates.total (tokens := tokens)
    (grammarTable_admits dialect) (.rule .typeArguments) nameRest depth
  have argumentsFailed : argumentsResult = .failure :=
    (Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
      argumentsEvaluated).mayNotFail (by rw [braceShape]; exact typeArguments_fail_at_brace dialect)
  subst argumentsFailed
  have alternativeFails : Evaluates (grammarTable dialect) tokens dialect
      (.sequence [.terminal .name, .rule .typeArguments, .token .colon]) position depth
      .failure := Evaluates.sequence (.cons nameRead (.stops argumentsEvaluated rfl))
  have node : EvaluatesAlternatives (grammarTable dialect) tokens dialect .genericKeyword
      (grammarTable dialect .genericKeyword).alternativesOf.1
      (grammarTable dialect .genericKeyword).alternativesOf.2 0 none position depth
      (.ofFailure none) :=
    .fails (expression := .sequence [.terminal .name, .rule .typeArguments, .token .colon])
      (by simp [grammarTable, PegExpression.alternativesOf]) alternativeFails rfl
      (by simp [grammarTable, PegExpression.alternativesOf, afterFailure])
  exact .nonterminal node

/-- A NewspeakNext superclass clause's unary message `with`: the PEG
reads the word and the `&"{"` the constructor's `beginsWithLeftBrace`
passes; every earlier alternative fails at `with`. -/
-- spec: syntax.next.unreserved-word
theorem message_with_pointComplete :
    PointComplete dialect tokens (Follows dialect start) .message 4 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  cases dialect
  · cases derived
  have closed := (grammarTable_admits .newspeakNext).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | messageWithNext items brace =>
    have withShape : shapeAt tokens position = identifierShape "with" := by
      match items with
      | .terminal (.whole accepted) _ =>
        simp only [Terminal.accepts, TokenCondition.isWord, Bool.and_eq_true,
          beq_iff_eq] at accepted
        simp [shapeAt, placed, headShape, shapeOf, accepted]
    obtain ⟨wordRest, wordEvaluated, wordPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .word "with") rfl rfl trivial items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    obtain ⟨_, _, _, braceEvaluated⟩ := leftBrace_succeeds (dialect := .newspeakNext)
      (depth := depth) (by rw [wordPlaced]; exact brace)
    refine ⟨wordRest, EvaluatesNode.of_alternative
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons wordEvaluated (.cons (Evaluates.followedBy braceEvaluated) .nil)))
      (fun earlier earlierExpression below earlierFound => ?_), wordPlaced⟩
    -- A generic keyword reads `with` as its name, and fails only at the
    -- `{` after it.
    by_cases generic : earlier = 2
    · subst generic
      simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
        List.getElem?_cons_succ, Option.some.injEq] at earlierFound
      subst earlierFound
      obtain ⟨withToken, withRest, withIs, withRead, restIs⟩ :
          ∃ token after, input = token :: after ∧ TokenCondition.isWord "with" token ∧
            after = rest := by
        match items with
        | .terminal (.whole accepted) .done =>
          exact ⟨_, _, rfl, by simpa [Terminal.accepts] using accepted, rfl⟩
      subst withIs
      subst restIs
      simp only [TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at withRead
      have genericFails := genericKeyword_fails_at_brace (dialect := .newspeakNext)
        (depth := depth) placed (by simp [TokenCondition.isName, withRead]) brace
      exact ⟨.failure, Evaluates.sequence (.stops genericFails rfl), rfl⟩
    have earlierFails : (startsOf grammarStarts (nullableNonterminals
        (grammarTable .newspeakNext)) earlierExpression).mayNotFail.has
          (identifierShape "with") = false := by
      rcases earlier with _ | _ | _ | _ | earlier <;>
        simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
          List.getElem?_cons_succ, Option.some.injEq] at earlierFound
      all_goals first
        | omega
        | (subst earlierFound; decide)
    obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens)
      (grammarTable_admits .newspeakNext) earlierExpression position depth
    have failed : result = .failure :=
      (Evaluates.obeys (grammarStarts_closed .newspeakNext)
        (grammarTable_admits .newspeakNext).closed evaluated).mayNotFail
        (by rw [withShape]; exact earlierFails)
    subst failed
    exact ⟨_, evaluated, by simp [Declines, grammarTable, PegExpression.alternativesOf]⟩

/-- The PEG's unary message `with` in a superclass clause's message,
before its `&"{"`. -/
abbrev clauseWithWord : PegExpression :=
  .sequence [.optional (.token .eventualSendOperator), .word "with"]

/-- The obligations of the unary message `with`, which the first token
settles. -/
theorem clauseWithWord_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start)
      .clauseUnaryMessage Placement.entry clauseWithWord [] :=
  sites_of_point startEnds (root := clauseWithWord)
    (items := [.optional [.token .eventualSendOperator], .word "with"])
    (by simp [pointItems]) rfl rfl (by places_listed) (by cases dialect <;> decide)

/-- The unary message `with` in a superclass clause's message: the PEG
reads the optional `<-:`, the word and the `&"{"` the constructor's
`beginsWithLeftBrace` passes; the first alternative reads the same `<-:`
and fails at `with`, which no `(name but not "with")` is. -/
-- spec: syntax.next.unreserved-word
theorem clauseUnaryMessage_with_pointComplete
    (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .clauseUnaryMessage 1 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | clauseUnaryMessageWith items brace =>
    obtain ⟨wordRest, wordEvaluated, wordPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := clauseWithWord) rfl (by cases dialect <;> decide)
        (clauseWithWord_sites startEnds) items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) (Placed.flat_children standing rfl)
        placed
    obtain ⟨_, _, _, braceEvaluated⟩ := leftBrace_succeeds (dialect := dialect) (depth := depth)
      (by rw [wordPlaced]; exact brace)
    have wordSequence : EvaluatesSequence (grammarTable dialect) tokens dialect
        [.optional (.token .eventualSendOperator), .word "with"] position depth []
        (.success children.toList.reverse wordRest depth) := by
      cases wordEvaluated with
      | sequence evaluated => exact evaluated
    obtain ⟨operatorChildren, operatorRest, operatorDepth, operatorEvaluated, afterOperator⟩ :=
      EvaluatesSequence.cons_success wordSequence rfl
    obtain ⟨withChildren, withRest, withDepth, withEvaluated, ended⟩ :=
      EvaluatesSequence.cons_success afterOperator rfl
    obtain ⟨childrenIs, restIs, depthIs⟩ := EvaluatesSequence.nil_success ended rfl
    subst restIs
    subst depthIs
    obtain ⟨withToken, after, withIs, isWith⟩ := word_read_begins withEvaluated
    refine ⟨wordRest, EvaluatesNode.of_alternative
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons operatorEvaluated (.cons withEvaluated
        (.cons (Evaluates.followedBy braceEvaluated) .nil))))
      (fun earlier earlierExpression below earlierFound => ?_) (by simp [childrenIs]),
      wordPlaced⟩
    obtain rfl : earlier = 0 := by omega
    simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
      Option.some.injEq] at earlierFound
    subst earlierFound
    obtain ⟨_, found, _⟩ := Position.next_of_input withIs
    simp only [TokenCondition.isWord, Bool.and_eq_true, beq_iff_eq] at isWith
    have nameFails : Evaluates (grammarTable dialect) tokens dialect (.terminal .nameButNotWith)
        operatorRest operatorDepth .failure :=
      .terminalFails (by
        simp [readAt, found, Terminal.accepts, Terminal.split, TokenCondition.isNameButNotWith,
          isWith])
    exact ⟨.failure, Evaluates.sequence (.cons operatorEvaluated (.stops nameFails rfl)), rfl⟩

/-- `(name but not reservedWord) [typeArguments]`, which the primary
reads inside its level. -/
abbrev nameWithTypeArguments : PegExpression :=
  .sequence [.terminal .nameButNotReserved, .optional (.rule .typeArguments)]

/-- The inside of the primary's first alternative's level: in
NewspeakNext the refusal of an object literal before the name. -/
def primaryNameInner : Dialect → PegExpression
  | .newspeak3 => nameWithTypeArguments
  | .newspeakNext =>
    .sequence [objectLiteralRefused, .terminal .nameButNotReserved,
      .optional (.rule .typeArguments)]

theorem primaryNameInner_found :
    (grammarTable dialect .primary).alternativesOf.1[0]? =
      some (.level (primaryNameInner dialect)) := by
  cases dialect <;> rfl

/-- A primary name's derivation: its items, and in NewspeakNext no
object literal at its start. -/
theorem Derives.primaryName_parts {input rest : List GrammarToken}
    {children : DerivationForest}
    (derived : Derives dialect .primary input rest (.node .primary 0 children)) :
    DerivesItems dialect [.terminal .nameButNotReserved, .optional [.rule .typeArguments]]
        input rest children ∧
      (dialect = .newspeakNext → beginsWithObjectLiteral input = false) := by
  cases dialect <;> cases derived
  · exact ⟨by assumption, fun same => by cases same⟩
  · exact ⟨by assumption, fun _ => by assumption⟩

/-- The obligations of a primary's name and type arguments, which the
first token settles. -/
theorem nameWithTypeArguments_sites (startEnds : (relationFollow dialect start).has 53 = true) :
    Sites (grammarTable dialect) tokens dialect (Follows dialect start)
      .primary Placement.entry.deeper nameWithTypeArguments [] :=
  sites_of_residue startEnds
    (placesFollowed_of_level_point (inner := primaryNameInner dialect)
      (items := [.terminal .nameButNotReserved, .optional [.rule .typeArguments]])
      (by cases dialect <;> simp [pointItems]) rfl
      (by cases dialect <;> rfl)
      (by cases dialect <;>
        (simp only [primaryNameInner, objectLiteralRefused, objectLiteralBegins]; places_listed)))
    Placement.entry.deeper nameWithTypeArguments []
    (fun _ _ _ occurs => match dialect with
      | .newspeak3 => .level occurs
      | .newspeakNext => .level (.sequenceTail occurs))
    (fun _ _ member => by simp [occurrencesInItems] at member) (by
      rw [show residue dialect .primary Placement.entry.deeper nameWithTypeArguments [] = [] by
        cases dialect <;> decide]
      simp)

/-- A primary name: the PEG reads the name and its type arguments inside
the level the primary opens, in NewspeakNext after the `!` the
constructor's `beginsWithObjectLiteral` passes
(`r[syntax.next.unreserved-word]`). -/
-- spec: syntax.next.unreserved-word
theorem primary_name_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .primary 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have opened : nestingWeight .primary 0 children = 1 := rfl
  have shallow := shallow_of_wrapped_node (by decide) opened bound
  have wrappedStanding := Placed.wrapped_children standing (by decide) opened
  have deep := nestingWeight_le_nestingDepth .primary 0 children
  rw [opened] at deep
  have within : ¬ nestingLimit ≤ depth := by omega
  obtain ⟨items, noObject⟩ := derived.primaryName_parts
  obtain ⟨nameRest, nameEvaluated, namePlaced⟩ :=
    Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth)
      (placement := Placement.entry.deeper)
      (by simp [Placement.Allows, Placement.deeper, Placement.entry])
      (expression := nameWithTypeArguments) rfl (by cases dialect <;> decide)
      (nameWithTypeArguments_sites startEnds)
      (by simpa [PegExpression.items, PegExpression.itemsOfSequence] using items) heavy
      (Continued.ofFollow follows) (small_of_node light) shallow wrappedStanding placed
  have nameSequence : EvaluatesSequence (grammarTable dialect) tokens dialect
      [.terminal .nameButNotReserved, .optional (.rule .typeArguments)] position (depth + 1) []
      (.success children.toList.reverse nameRest (depth + 1)) := by
    cases nameEvaluated with
    | sequence evaluated => exact evaluated
  have innerEvaluated : Evaluates (grammarTable dialect) tokens dialect
      (primaryNameInner dialect) position (depth + 1)
      (.success children.toList.reverse nameRest (depth + 1)) := by
    match dialect, noObject with
    | .newspeak3, _ => exact nameEvaluated
    | .newspeakNext, noObject =>
      have failing := objectLiteralBegins_fails (dialect := .newspeakNext) (tokens := tokens)
        (depth := depth + 1) (by rw [placed]; exact noObject rfl)
      have refused := Evaluates.throwing (rule := .gapObjectLiteral)
        (Evaluates.notFollowedBy failing)
      simp only [notFollowedByResult, throwingResult] at refused
      exact Evaluates.sequence (.cons refused (by simpa using nameSequence))
  have levelEvaluated := Evaluates.level within innerEvaluated
  simp only [levelResult] at levelEvaluated
  exact ⟨nameRest, EvaluatesNode.of_first primaryNameInner_found levelEvaluated, namePlaced⟩

end UnreservedWords

section CompilationUnit

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- The guard the compilation unit begins with: in Newspeak3 no
`NewspeakNext`, in NewspeakNext that word. -/
def unitGuard : Dialect → PegExpression
  | .newspeak3 => .notFollowedBy (.word "NewspeakNext")
  | .newspeakNext => .followedBy (.word "NewspeakNext")

theorem grammarTable_compilationUnit :
    grammarTable dialect .compilationUnit = .sequence [unitGuard dialect,
      .optional (.rule .languageId), .optional (.rule .classCategory),
      .rule .classDeclaration] := by
  cases dialect <;> rfl

/-- What a derivation of a class declaration, a class category before
it or not, begins with: a string, `class` or an access modifier. -/
theorem unitBody_begins {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.optional [.rule .classCategory], .rule .classDeclaration]
      input rest children) :
    ∃ first after, input = first :: after ∧
      (TokenCondition.isString first = true ∨ first.kind = .classWord ∨
        TokenCondition.isAccessModifier first = true) := by
  have declarationBegins : ∀ {input rest : List GrammarToken} {tree : DerivationTree},
      Derives dialect .classDeclaration input rest tree →
        ∃ first after, input = first :: after ∧
          (first.kind = .classWord ∨ TokenCondition.isAccessModifier first = true) := by
    intro input rest tree derives
    cases derives with
    | classDeclarationWithFactory items
    | classDeclarationWithoutFactory items
    | classDeclarationNext items =>
      cases items with
      | optionalPresent present _ =>
        cases present with
        | terminal matched _ =>
          cases matched with
          | whole accepted => exact ⟨_, _, rfl, .inr accepted⟩
      | optionalAbsent later =>
        cases later with
        | terminal matched _ =>
          cases matched with
          | whole accepted => exact ⟨_, _, rfl, .inl (by simpa [Terminal.accepts] using accepted)⟩
  cases derived with
  | optionalPresent present _ =>
    cases present with
    | symbol derives _ =>
      cases derives with
      | classCategory items =>
        cases items with
        | terminal matched _ =>
          cases matched with
          | whole accepted => exact ⟨_, _, rfl, .inl accepted⟩
  | optionalAbsent later =>
    cases later with
    | symbol derives _ =>
      obtain ⟨first, after, rfl, begins⟩ := declarationBegins derives
      exact ⟨first, after, rfl, .inr begins⟩

/-- The language id fails where none begins and a class declaration
follows, a class category before it or not: the compilation unit's
optional language id left out where its constructor says no language
id begins. -/
theorem languageId_fails {position : Position} {depth : Nat} {rest : List GrammarToken}
    {children : DerivationForest}
    (noLanguageId : languageIdBegins (position.input tokens) = false)
    (derived : DerivesItems dialect [.optional [.rule .classCategory], .rule .classDeclaration]
      (position.input tokens) rest children) :
    Evaluates (grammarTable dialect) tokens dialect (.rule .languageId) position depth
        .failure := by
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    (.rule .languageId) position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  obtain ⟨first, after, inputIs, begins⟩ := unitBody_begins derived
  cases result with
  | failure => exact evaluated
  | thrown => exact (obeys.never (by cases dialect <;> decide)).elim
  | success children rest newDepth =>
    exfalso
    obtain ⟨tree, node, _⟩ := Evaluates.nonterminal_success evaluated rfl
    have derives := evaluatesNode_derives node
    rw [inputIs] at derives noLanguageId
    cases derives with
    | languageIdWord items follows =>
      cases items with
      | choiceFirst chosen =>
        cases chosen with
        | terminal matched final =>
          cases final
          cases matched with
          | whole accepted =>
            simp_all [languageIdBegins, beginsWithClassOrAccessModifier, Terminal.accepts]
      | choiceLater chosen =>
        cases chosen with
        | choiceFirst chosen =>
          cases chosen with
          | terminal matched final =>
            cases final
            cases matched with
            | whole accepted =>
              simp_all [languageIdBegins, beginsWithClassOrAccessModifier, Terminal.accepts]
        | choiceLater exhausted => cases exhausted
    | languageIdName items notWord =>
      cases items with
      | terminal matched _ =>
        cases matched with
        | whole accepted =>
          simp only [beginsWithClassOrAccessModifier, Bool.or_eq_false_iff, beq_eq_false_iff_ne,
            ne_eq] at notWord
          simp only [Terminal.accepts, TokenCondition.isName, Bool.or_eq_true, beq_iff_eq]
            at accepted
          simp only [TokenCondition.isString, TokenCondition.isAccessModifier, Bool.or_eq_true,
            beq_iff_eq] at begins notWord
          rcases begins with (string | string) | classWord | (modifier | modifier) | modifier <;>
            rcases accepted with (((name | name) | name) | name) | name <;>
            simp_all

/-- The compilation unit's sequence reaches its one alternative: the
guard passes, the optional language id answers, and the rest reads
on. -/
theorem compilationUnit_reached {position lidRest rest : Position} {depth : Nat}
    {lidChildren children : List DerivationTree}
    (guardPasses : Evaluates (grammarTable dialect) tokens dialect (unitGuard dialect) position
      depth (.success [] position depth))
    (lidPart : Evaluates (grammarTable dialect) tokens dialect (.optional (.rule .languageId))
      position depth (.success lidChildren lidRest depth))
    (later : EvaluatesSequence (grammarTable dialect) tokens dialect
      [.optional (.rule .classCategory), .rule .classDeclaration] lidRest depth lidChildren
      (.success children rest depth)) :
    EvaluatesNode (grammarTable dialect) tokens dialect .compilationUnit position depth
      (.success (.node .compilationUnit 0 (.ofReversed children .nil)) rest) := by
  have evaluated : Evaluates (grammarTable dialect) tokens dialect
      (grammarTable dialect .compilationUnit) position depth (.success children rest depth) := by
    rw [grammarTable_compilationUnit]
    exact Evaluates.sequence (.cons guardPasses (.cons lidPart (by simpa using later)))
  exact EvaluatesAlternatives.reach (nonterminal := .compilationUnit)
    (table := grammarTable dialect)
    (alternatives := (grammarTable dialect .compilationUnit).alternativesOf.1)
    (labeled := (grammarTable dialect .compilationUnit).alternativesOf.2) (target := 0)
    (by rw [grammarTable_compilationUnit]; rfl) evaluated
    (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl

/-- A compilation unit: the guard passes by the dialect the language id
selects or, without one, by the first token of the class declaration,
the language id is read where the constructor reads one and fails where
it says none begins, and the class category and the class declaration
read on. -/
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
theorem compilationUnit_pointComplete (startEnds : (relationFollow dialect start).has 53 = true) :
    PointComplete dialect tokens (Follows dialect start) .compilationUnit 0 := by
  intro weight size bounded calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have childrenStanding := Placed.flat_children standing rfl
  have sitesOf : ∀ items called later, items ∈ pointItems dialect .compilationUnit →
      (called, later) ∈ occurrencesInItems items [] →
      Sites (grammarTable dialect) tokens dialect (Follows dialect start) .compilationUnit
        Placement.entry (.rule called) later :=
    fun _ _ _ listed occurs _ _ _ allows ⟨_, _, placeDerived, placeShallow, placeFollows⟩ =>
      .point listed occurs placeDerived placeShallow placeFollows
        (by simpa [pointPlacement] using allows)
  have laterSites : ∀ items, items ∈ pointItems dialect .compilationUnit →
      (.classCategory, [.rule .classDeclaration]) ∈ occurrencesInItems items [] →
      (.classDeclaration, []) ∈ occurrencesInItems items [] →
      SitesSequence (grammarTable dialect) tokens dialect (Follows dialect start)
        .compilationUnit Placement.entry
        [.optional (.rule .classCategory), .rule .classDeclaration] [] :=
    fun items listed categoryOccurs declarationOccurs =>
      ⟨⟨sitesOf items _ _ listed (by simpa [PegExpression.itemsOfSequence,
          PegExpression.items] using categoryOccurs),
        failsBefore_of_checked startEnds (by cases dialect <;> decide)⟩,
        sitesOf items _ _ listed (by simpa [PegExpression.itemsOfSequence] using declarationOccurs),
        trivial⟩
  cases derived with
  | @compilationUnitWithLanguageId _ identifier after _ _ items selects =>
    obtain ⟨middle, lidChildren, laterChildren, lidItems, laterItems, rfl⟩ :=
      DerivesItems.split items [.rule .languageId]
        [.optional [.rule .classCategory], .rule .classDeclaration] rfl
    rw [DerivationForest.toList_append] at small shallow childrenStanding
    obtain ⟨lidStanding, laterStanding⟩ := ChildrenStand.split lidItems childrenStanding
    have listed : [.rule .languageId, .optional [.rule .classCategory], .rule .classDeclaration]
        ∈ pointItems dialect .compilationUnit := by simp [pointItems]
    obtain ⟨lidRest, lidEvaluated, lidPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .rule .languageId) rfl rfl
        (sitesOf _ _ _ listed (by simp [occurrencesInItems, occurrencesInItem]))
        lidItems heavy
        ⟨rest, laterChildren, laterItems,
          fun child member => shallow child (List.mem_append_right _ member), follows⟩
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) lidStanding placed
    obtain ⟨sequenceRest, sequenceEvaluated, sequencePlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (Placement.entry_allows depth)
        (parts := [.optional (.rule .classCategory), .rule .classDeclaration]) rfl
        (by cases dialect <;> decide)
        (laterSites _ listed (by simp [occurrencesInItems, occurrencesInItem])
          (by simp [occurrencesInItems, occurrencesInItem]))
        (by simpa [PegExpression.itemsOfSequence, PegExpression.items] using laterItems)
        (Nat.le_trans (DerivesItems.lighter lidItems) heavy) (Continued.ofFollow follows)
        (fun child member => small child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member)) laterStanding
        lidPlaced (accumulated := lidChildren.toList.reverse)
    have guardPasses : Evaluates (grammarTable dialect) tokens dialect (unitGuard dialect) position
        depth (.success [] position depth) := by
      obtain ⟨afterFirst, found, _⟩ := Position.next_of_input placed
      cases dialect with
      | newspeak3 =>
        have notNext : TokenCondition.isWord "NewspeakNext" identifier = false := by
          simpa [selectedDialect] using selects
        exact Evaluates.notFollowedBy (.terminalFails (by
          simp [readAt, found, Terminal.accepts, Terminal.split, notNext]))
      | newspeakNext =>
        have isNext : TokenCondition.isWord "NewspeakNext" identifier = true := by
          simpa [selectedDialect] using selects
        obtain ⟨_, read, _⟩ := Evaluates.terminal_accepts (table := grammarTable .newspeakNext)
          (terminal := .word "NewspeakNext") (depth := depth) placed isNext
        exact Evaluates.followedBy read
    refine ⟨sequenceRest, ?_, sequencePlaced⟩
    have reached := compilationUnit_reached guardPasses (Evaluates.optional lidEvaluated)
      sequenceEvaluated
    rw [← List.reverse_append, ← DerivationForest.toList_append,
      DerivationForest.ofReversed_reverse_toList] at reached
    exact reached
  | compilationUnitWithoutLanguageId items noLanguageId =>
    have listed : [.optional [.rule .classCategory], .rule .classDeclaration]
        ∈ pointItems .newspeak3 .compilationUnit := by simp [pointItems]
    obtain ⟨sequenceRest, sequenceEvaluated, sequencePlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (Placement.entry_allows depth)
        (parts := [.optional (.rule .classCategory), .rule .classDeclaration]) rfl rfl
        (laterSites _ listed (by simp [occurrencesInItems, occurrencesInItem])
          (by simp [occurrencesInItems, occurrencesInItem]))
        (by simpa [PegExpression.itemsOfSequence, PegExpression.items] using items)
        heavy (Continued.ofFollow follows) small shallow childrenStanding placed
        (accumulated := [])
    have guardPasses := failsBefore_of_checked (dialect := .newspeak3) (tokens := tokens)
      (owner := .compilationUnit) (placement := Placement.entry)
      (expression := .word "NewspeakNext")
      (later := [.optional [.rule .classCategory], .rule .classDeclaration]) startEnds
      (by decide) weight size calls input position depth depth heavy
      (Placement.entry_allows depth) within ⟨rest, children, items, shallow, follows⟩ placed
    have lidFails := languageId_fails (depth := depth) (by rw [placed]; exact noLanguageId)
      (by rw [placed]; exact items)
    refine ⟨sequenceRest, ?_, sequencePlaced⟩
    have reached := compilationUnit_reached (dialect := .newspeak3)
      (Evaluates.notFollowedBy guardPasses) (Evaluates.optional lidFails)
      (by simpa using sequenceEvaluated)
    rw [DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

end CompilationUnit

section NegativePremises

variable {dialect : Dialect} {tokens : Array GrammarToken} {start : Nonterminal}

/-- The soundness of the first alternatives the negative premises
consult, on every input lighter than `bound`: wherever the PEG's first
alternative of the class declaration or of the slot section succeeds,
entered within the limit, its tree is a reading `Valid`'s premises
consult (`validReadings`), placed where it is entered, and nests within
the limit. Completeness at a second alternative rests on it, since its
node's negative premise says no such reading nests within the limit;
the induction on the input's weight proves it
(`Exclusion.lean`, `firstAlternativesSound`).

It is asked only where the input is no heavier than the tokens, the
inputs the parse of the tokens reaches: the readings are taken one
level above the tokens' weight (`validReadings`), which bounds the
consultations below a reading only on such an input. -/
def FirstAlternativesSoundBelow (dialect : Dialect) (tokens : Array GrammarToken) (bound : Nat) :
    Prop :=
  ∀ nonterminal first position depth children rest newDepth,
    hasNegativePremise nonterminal 1 = true →
    (grammarTable dialect nonterminal).alternativesOf.1[0]? = some first →
    inputWeight (position.input tokens) ≤ inputWeight tokens.toList →
    inputWeight (position.input tokens) < bound →
    depth ≤ nestingLimit →
    Evaluates (grammarTable dialect) tokens dialect first position depth
      (.success children rest newDepth) →
    validReadings tokens dialect nonterminal (position.input tokens) (rest.input tokens)
        (.node nonterminal 0 (.ofReversed children .nil)) depth ∧
      depth + nestingDepth (.node nonterminal 0 (.ofReversed children .nil)) ≤ nestingLimit

/-- Soundness below one bound is soundness below every lower one. -/
theorem FirstAlternativesSoundBelow.mono {bound lower : Nat}
    (sound : FirstAlternativesSoundBelow dialect tokens bound) (below : lower ≤ bound) :
    FirstAlternativesSoundBelow dialect tokens lower :=
  fun nonterminal first position depth children rest newDepth negative found heavy light =>
    sound nonterminal first position depth children rest newDepth negative found heavy
      (Nat.lt_of_lt_of_le light below)

/-- A second alternative with a negative premise: its node stands where
no reading through the first alternative nests within the limit, so
the first alternative, whose success would be one
(`FirstAlternativesSoundBelow`), fails or throws a label the labeled choice
catches, and the second reads what the relation derives. -/
theorem secondAlternative_pointComplete {bound : Nat}
    (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
    (bounded : bound ≤ inputWeight tokens.toList)
    {nonterminal : Nonterminal} {first second : PegExpression}
    (negative : hasNegativePremise nonterminal 1 = true)
    (labeled : (grammarTable dialect nonterminal).alternativesOf.2 = true)
    (firstFound : (grammarTable dialect nonterminal).alternativesOf.1[0]? = some first)
    (secondFound : (grammarTable dialect nonterminal).alternativesOf.1[1]? = some second)
    (flat : second.flat = true)
    (repetitions : second.repetitionsRead (nullableNonterminals (grammarTable dialect)) = true)
    (sites : Sites (grammarTable dialect) tokens dialect (Follows dialect start) nonterminal
      Placement.entry second [])
    (itemsOf : ∀ {input rest children},
      Derives dialect nonterminal input rest (.node nonterminal 1 children) →
        DerivesItems dialect second.items input rest children)
    (opensNone : ∀ children, nestingWeight nonterminal 1 children = 0) :
    PointCompleteUpTo dialect tokens (Follows dialect start) bound nonterminal 1 := by
  intro weight size belowBound calls input rest children position depth heavy light derived follows
    bound
    standing placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have tooDeep := standing.1 negative
  obtain ⟨secondRest, secondEvaluated, secondPlaced⟩ :=
    Evaluates.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth) flat repetitions sites
      (itemsOf derived) heavy (Continued.ofFollow follows) (small_of_node light)
      (shallow_of_flat_node bound) (Placed.flat_children standing (opensNone children)) placed
  refine ⟨secondRest, EvaluatesNode.of_alternative secondFound secondEvaluated
    (fun earlier earlierExpression below earlierFound => ?_) rfl, secondPlaced⟩
  have zero : earlier = 0 := by omega
  subst zero
  rw [firstFound, Option.some.injEq] at earlierFound
  subst earlierFound
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens)
    (grammarTable_admits dialect) first position depth
  refine ⟨result, evaluated, ?_⟩
  rw [labeled]
  cases result with
  | failure => simp [Declines, Result.failed]
  | thrown => simp [Declines, Result.failed]
  | success firstChildren firstRest firstDepth =>
    exfalso
    obtain ⟨reading, shallow⟩ := sound nonterminal first position depth firstChildren
      firstRest firstDepth negative firstFound (by rw [placed]; omega) (by rw [placed]; omega)
      within evaluated
    rw [placed] at reading
    have deep := tooDeep _ _ reading
    omega

/-- The class declaration's second alternative as the PEG writes it. -/
abbrev declarationWithoutFactory : PegExpression :=
  .sequence [.optional (.terminal .accessModifier), .token .classWord, .terminal .name,
    .optional (.rule .classTypeParameters), .throwing (.token .equals) .classDeclaration,
    .throwing (.rule .inheritanceListAndOrBody) .classDeclaration]

/-- A class declaration without a message pattern, where no declaration
with one nests within the limit from where it stands. -/
-- spec: syntax.class-declaration
theorem classDeclaration_second_pointComplete (startEnds : (relationFollow dialect start).has 53 = true)
    {bound : Nat} (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
    (bounded : bound ≤ inputWeight tokens.toList) :
    PointCompleteUpTo dialect tokens (Follows dialect start) bound .classDeclaration 1 := by
  cases dialect
  · exact secondAlternative_pointComplete sound bounded (second := declarationWithoutFactory) rfl
      rfl rfl rfl rfl (by decide)
      (sites_of_point startEnds (root := declarationWithoutFactory)
        (items := [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .token .equals, .rule .inheritanceListAndOrBody])
        (by simp [pointItems]) rfl rfl (by places_listed) (by decide))
      (fun derived => by cases derived with | classDeclarationWithoutFactory items => exact items)
      (fun _ => rfl)
  · -- NewspeakNext's class declaration has one alternative, its first.
    intro _ _ _ _ _ _ _ _ _ _ _ derived
    cases derived

/-- The slot section's second alternative as the PEG writes it in
`dialect`, its closing bar labeled with the dialect's rule. -/
abbrev sequentialSection (dialect : Dialect) : PegExpression :=
  .sequence [.terminal .expectedBar, .star (.rule .slotDefinition),
    .throwing (.terminal .expectedBar)
      (match dialect with | .newspeak3 => .slotSection | .newspeakNext => .nextSlotSection)]

/-- A sequential slot section, where no simultaneous one nests within
the limit from where it stands. -/
-- spec: syntax.slot-section
-- spec: syntax.next.slot-section
theorem slotSection_second_pointComplete (startEnds : (relationFollow dialect start).has 53 = true)
    {bound : Nat} (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
    (bounded : bound ≤ inputWeight tokens.toList) :
    PointCompleteUpTo dialect tokens (Follows dialect start) bound .slotSection 1 := by
  cases dialect
  · exact secondAlternative_pointComplete sound bounded (second := sequentialSection .newspeak3) rfl
      rfl rfl rfl rfl (by decide)
      (sites_of_point startEnds (root := sequentialSection .newspeak3)
        (items := [.terminal .expectedBar, .many [.rule .slotDefinition], .terminal .expectedBar])
        (by simp [pointItems]) rfl rfl (by places_listed) (by decide))
      (fun derived => by cases derived with | slotSectionSequential items => exact items)
      (fun _ => rfl)
  · exact secondAlternative_pointComplete sound bounded (second := sequentialSection .newspeakNext) rfl
      rfl rfl rfl rfl (by decide)
      (sites_of_point startEnds (root := sequentialSection .newspeakNext)
        (items := [.terminal .expectedBar, .many [.rule .slotDefinition], .terminal .expectedBar])
        (by simp [pointItems]) rfl rfl (by places_listed) (by decide))
      (fun derived => by cases derived with | slotSectionSequential items => exact items)
      (fun _ => rfl)

end NegativePremises

section Remaining

variable {dialect : Dialect} {tokens : Array GrammarToken} {follow : Follow}

/-- Completeness at one alternative is completeness at every alternative
a derivation of the nonterminal can take, where it takes only that one. -/
theorem pointComplete_of_only {nonterminal : Nonterminal} {chosen bound : Nat}
    (only : ∀ input rest alternative children,
      Derives dialect nonterminal input rest (.node nonterminal alternative children) →
        alternative = chosen)
    (complete : PointCompleteUpTo dialect tokens follow bound nonterminal chosen)
    (alternative : Nat) :
    PointCompleteUpTo dialect tokens follow bound nonterminal alternative := by
  intro weight size bounded calls input rest children position depth heavy light derived
  have same := only _ _ _ _ derived
  subst same
  exact complete weight size bounded calls input rest children position depth heavy light derived

/-- Completeness at every PEG point on inputs no heavier than `bound`,
given the soundness of the first alternatives the negative premises
consult on those inputs (`FirstAlternativesSoundBelow`).

`PointComplete` asks of the node that it stand where it is entered
(`Placed`), so that the class declaration's and the slot section's
second alternatives are asked only of a node whose negative premise
holds there: every reading through the first alternative that the
readings `Valid` consults (`validReadings`) give from the node's input
nests beyond the limit from the node's depth
(`FirstAlternativeTooDeep`, decision 39) -- where the PEG's first
alternative, whose success would be such a reading within the limit,
does not succeed. -/
-- spec: syntax.peg
theorem points_upTo {dialect : Dialect} {start : Nonterminal} {tokens : Array GrammarToken}
    (startEnds : (relationFollow dialect start).has 53 = true) {bound : Nat}
    (sound : FirstAlternativesSoundBelow dialect tokens (bound + 1))
    (bounded : bound ≤ inputWeight tokens.toList) :
    ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
      PointCompleteUpTo dialect tokens (Follows dialect start) bound nonterminal alternative := by
  intro nonterminal alternative point
  cases nonterminal <;> simp only [pegPoint, reduceCtorEq] at point
  case compilationUnit =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      ((compilationUnit_pointComplete startEnds).mono bounded) alternative
  case languageId =>
    rcases alternative with _ | _ | alternative
    · exact languageId_word_pointComplete.mono bounded
    · exact languageId_name_pointComplete.mono bounded
    · intro _ _ _ _ _ _ _ _ _ _ _ derived
      cases derived
  case classDeclaration =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact classDeclaration_second_pointComplete startEnds sound bounded
  case inheritanceClause =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact (inheritanceClause_plain_pointComplete startEnds).mono bounded
  case slotSection =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact slotSection_second_pointComplete startEnds sound bounded
  case instanceSide =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived; rfl)
      ((instanceSide_pointComplete startEnds (instanceSideExclusion_holds startEnds)).mono
        bounded) alternative
  case slotDefinition =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      ((slotDefinition_pointComplete startEnds).mono bounded) alternative
  case lazySlot =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      ((lazySlot_pointComplete startEnds).mono bounded) alternative
  case method =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      ((method_pointComplete startEnds).mono bounded) alternative
  case primary =>
    rcases alternative with _ | _ | _ | _ | _ | _ | alternative <;> simp at point
    · exact (primary_name_pointComplete startEnds).mono bounded
    · exact (primary_super_pointComplete startEnds).mono bounded
  case doubleBarSelector =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      (doubleBarSelector_pointComplete.mono bounded) alternative
  case classFactory =>
    rcases alternative with _ | _ | alternative
    · exact (classFactory_pointComplete startEnds).mono bounded
    · exact classFactory_extends_pointComplete.mono bounded
    · intro _ _ _ _ _ _ _ _ _ _ _ derived
      cases derived
  case message =>
    obtain rfl : alternative = 4 := by
      rcases alternative with _ | _ | _ | _ | _ | alternative <;> simp_all
    exact message_with_pointComplete.mono bounded
  case clauseUnaryMessage =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact (clauseUnaryMessage_with_pointComplete startEnds).mono bounded

end Remaining

end FormalModel.Grammar
