import FormalModel.Grammar.SiteCheck

/-!
# Completeness at the PEG points

At a PEG point the relation states the PEG's decision as a premise of
its own constructor, so that the decision holds for the derivation at
hand rather than for every input the follow allows: the obligations of
`Sites`, asked of every such input, do not fit it. Each point is proved
here from its constructor: the parts that need no decision through the
flat reading of `Grammar/Completeness.lean`, the decision from the
premise (`PointComplete`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

section Repetition

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken} {lower : Lower}
  {dialect : Dialect} {follow : Follow} {owner : Nonterminal}

/-- A repetition reads every iteration the relation derives, each
reading something, and stops where its expression fails at the input
the derivation leaves: the stop asked only there, where a point's
constructor states it. -/
theorem EvaluatesStar.complete_until (closed : NullableClosed table (nullableNonterminals table))
    {depth : Nat} {inner : PegExpression}
    (readsSomething : inner.nullableWith (nullableNonterminals table) = false)
    {later : List Item} {ownerDepth weight size : Nat} {middle : List GrammarToken}
    (innerComplete : ∀ input after children position, inputWeight input ≤ weight →
      DerivesItems lower dialect inner.items input after children →
        Continued lower dialect follow owner (.many inner.items :: later) after ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            ShallowAt depth children.toList → position.input tokens = input →
              ∃ rest, Evaluates table tokens inner position depth
                (.success children.toList.reverse rest depth) ∧ rest.input tokens = after)
    (stops : ∀ position, position.input tokens = middle →
      Evaluates table tokens inner position depth .failure) :
    ∀ measure input children position accumulated, inputWeight input ≤ measure →
      inputWeight input ≤ weight →
      DerivesItems lower dialect [.many inner.items] input middle children →
        Continued lower dialect follow owner later middle ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            ShallowAt depth children.toList → ShallowAt ownerDepth children.toList →
              position.input tokens = input →
              ∃ rest, EvaluatesStar table tokens inner position depth accumulated
                (.success (children.toList.reverse ++ accumulated) rest depth) ∧
                rest.input tokens = middle := by
  intro measure
  induction measure using Nat.strongRecOn with
  | _ measure lighterHypothesis =>
    intro input children position accumulated light heavy derived continued small shallow
      ownerShallow placed
    cases derived with
    | manyDone final =>
      cases final
      exact ⟨position, .fails (stops position placed), placed⟩
    | manyMore again =>
      obtain ⟨afterFirst, firstChildren, laterChildren, initial, final, rfl⟩ :=
        DerivesItems.split again inner.items [.many inner.items] rfl
      rw [DerivationForest.toList_append] at small shallow ownerShallow
      obtain ⟨firstRest, firstEvaluated, firstPlaced⟩ :=
        innerComplete input afterFirst firstChildren position heavy initial
          (Continued.append final
            (fun child member => ownerShallow child (List.mem_append_right _ member)) continued)
          (fun child member => small child (List.mem_append_left _ member))
          (fun child member => shallow child (List.mem_append_left _ member)) placed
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
          (fun child member => shallow child (List.mem_append_right _ member))
          (fun child member => ownerShallow child (List.mem_append_right _ member)) firstPlaced
      refine ⟨rest, ?_, restPlaced⟩
      rw [DerivationForest.toList_append, List.reverse_append, List.append_assoc]
      exact .more firstEvaluated consumed more

end Repetition

section Reading

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}

/-- The terminal at a position whose input begins with a token. -/
theorem Position.next_of_input {position : Position} {token : GrammarToken}
    {after : List GrammarToken} (placed : position.input tokens = token :: after) :
    ∃ rest, position.next tokens = some (token, rest) ∧ rest.input tokens = after := by
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found] at placed
    cases placed
  | some pair =>
    obtain ⟨first, rest⟩ := pair
    have input := Position.next_input found
    rw [placed, List.cons.injEq] at input
    obtain ⟨rfl, same⟩ := input
    exact ⟨rest, rfl, same.symm⟩

/-- A terminal reads a token it accepts whole. -/
theorem Evaluates.terminal_accepts {terminal : Terminal} {position : Position} {depth : Nat}
    {token : GrammarToken} {after : List GrammarToken}
    (placed : position.input tokens = token :: after) (accepted : terminal.accepts token = true) :
    ∃ rest, Evaluates table tokens (.terminal terminal) position depth
      (.success [.leaf token] rest depth) ∧ rest.input tokens = after := by
  obtain ⟨rest, found, restPlaced⟩ := Position.next_of_input placed
  exact ⟨rest, .terminal (by simp [readAt, found, accepted]), restPlaced⟩

end Reading

section DoubleBar

variable {dialect : Dialect} {tokens : Array GrammarToken} {lower : Lower} {start : Nonterminal}

/-- `~ specialToken` fails where no special token stands joined: the
stop `doubleBarSelector`'s constructor states. -/
theorem joinedSpecialToken_fails {position : Position} {depth : Nat}
    (ends : beginsWithJoinedSpecialToken (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens (.touching (.rule .specialToken)) position depth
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
    PointComplete dialect tokens lower (Follows lower dialect start) .doubleBarSelector 0 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | doubleBarSelector items ends =>
    obtain ⟨afterBar, barChildren, starChildren, barPart, starPart, rfl⟩ :=
      DerivesItems.split items [.token .doubleBar] [.many [.touching [.rule .specialToken]]] rfl
    have small := small_of_node light
    have shallow := shallow_of_flat_node bound
    rw [DerivationForest.toList_append] at small shallow
    have starContinued : Continued lower dialect (Follows lower dialect start) .doubleBarSelector
        [.many [.touching [.rule .specialToken]]] afterBar depth :=
      ⟨rest, starChildren, starPart,
        fun child member => shallow child (List.mem_append_right _ member), follows⟩
    obtain ⟨barRest, barEvaluated, barPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .token .doubleBar) rfl rfl trivial barPart heavy starContinued
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) placed
    obtain ⟨starRest, starEvaluated, starPlaced⟩ :=
      EvaluatesStar.complete_until (owner := .doubleBarSelector) (later := []) closed
        (by cases dialect <;> decide)
        (fun innerInput after innerChildren innerPosition innerHeavy innerDerived innerContinued
          innerSmall innerShallow innerPlaced =>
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
            innerDerived innerHeavy innerContinued innerSmall innerShallow innerPlaced)
        (fun stopPosition stopPlaced => joinedSpecialToken_fails (by rw [stopPlaced]; exact ends))
        (inputWeight afterBar) afterBar starChildren barRest [] (Nat.le_refl _)
        (Nat.le_trans (DerivesItems.lighter barPart) heavy) starPart (Continued.ofFollow follows)
        (fun child member => small child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member)) barPlaced
    refine ⟨starRest, ?_, starPlaced⟩
    have evaluated := Evaluates.sequence (.cons barEvaluated (.cons (.star starEvaluated) .nil))
    have reached := EvaluatesAlternatives.reach (nonterminal := .doubleBarSelector)
      (table := grammarTable dialect) (alternatives := (grammarTable dialect
        .doubleBarSelector).alternativesOf.1) (labeled := (grammarTable dialect
        .doubleBarSelector).alternativesOf.2) (target := 0)
      (by simp [grammarTable, PegExpression.alternativesOf]) evaluated
      (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
    simp only [List.append_nil] at reached
    rw [show starChildren.toList.reverse ++ barChildren.toList.reverse =
        (barChildren.append starChildren).toList.reverse by
        simp [DerivationForest.toList_append], DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

end DoubleBar

section LanguageId

variable {dialect : Dialect} {tokens : Array GrammarToken} {lower : Lower} {start : Nonterminal}

/-- A choice that never throws succeeds where one of its alternatives
does: it cannot fail, since each alternative would. -/
theorem choice_succeeds {alternatives : List PegExpression} {alternative : PegExpression}
    (member : alternative ∈ alternatives)
    (never : (startsOf grammarStarts (nullableNonterminals (grammarTable dialect))
      (.choice alternatives)).mayThrow = false)
    {position : Position} {depth : Nat} {children : List DerivationTree} {rest : Position}
    {newDepth : Nat}
    (succeeded : Evaluates (grammarTable dialect) tokens alternative position depth
      (.success children rest newDepth)) :
    ∃ choiceChildren choiceRest choiceDepth, Evaluates (grammarTable dialect) tokens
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
    Evaluates (grammarTable dialect) tokens (.choice [.token .classWord, .terminal .accessModifier])
      position depth .failure := by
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
    ∃ children rest newDepth, Evaluates (grammarTable dialect) tokens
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
      have modifierOptional : Evaluates (grammarTable dialect) tokens
          (.optional (.terminal .accessModifier)) position depth
          (.success [.leaf first] afterModifier depth) := Evaluates.optional modifierRead
      exact choice_succeeds (.tail _ (.head _)) never
        (Evaluates.sequence (.cons modifierOptional (.cons classRead (.cons nameRead .nil))))
    · rcases later with _ | ⟨name, others⟩ <;>
        simp only [Bool.and_eq_true, beq_iff_eq, Bool.false_eq_true] at classFirst
      obtain ⟨classWord, named⟩ := classFirst
      obtain ⟨afterFirst, found, _⟩ := Position.next_of_input placed
      have modifierFails : Evaluates (grammarTable dialect) tokens (.terminal .accessModifier)
          position depth .failure :=
        .terminalFails (by
          simp [readAt, found, Terminal.accepts, Terminal.split,
            TokenCondition.isAccessModifier, classWord])
      obtain ⟨afterClass, classRead, classPlaced⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .kind .classWord)
          (depth := depth) placed (by simpa [Terminal.accepts] using classWord)
      obtain ⟨_, nameRead, _⟩ :=
        Evaluates.terminal_accepts (table := grammarTable dialect) (terminal := .name)
          (depth := depth) classPlaced (by simpa [Terminal.accepts] using named)
      have modifierOptional : Evaluates (grammarTable dialect) tokens
          (.optional (.terminal .accessModifier)) position depth (.success [] position depth) :=
        Evaluates.optional modifierFails
      exact choice_succeeds (.tail _ (.head _)) never
        (Evaluates.sequence (.cons modifierOptional (.cons classRead (.cons nameRead .nil))))

/-- `"class"` fails where an access modifier stands: the exclusion in
`("class" | accessModifier)`. -/
theorem classWord_excluded {follow : Follow} {owner : Nonterminal} {placement : Placement}
    {later : List Item} :
    Excludes (grammarTable dialect) tokens lower dialect follow owner placement false
      (.token .classWord) (.terminal .accessModifier) later := by
  intro _ _ _ input middle children position _ _ _ _ _ _ _ derived _ _ _ placed _ _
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
    PointComplete dialect tokens lower (Follows lower dialect start) .languageId 0 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | languageIdWord items wordFollows =>
    have wordSites : Sites (grammarTable dialect) tokens lower dialect (Follows lower dialect start)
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
        (shallow_of_flat_node bound) placed
    obtain ⟨_, _, _, aheadEvaluated⟩ := languageIdFollows_succeeds (dialect := dialect)
      (depth := depth) (by rw [wordPlaced]; exact wordFollows)
    refine ⟨wordRest, ?_, wordPlaced⟩
    have evaluated := Evaluates.sequence (.cons wordEvaluated
      (.cons (Evaluates.followedBy aheadEvaluated) .nil))
    have reached := EvaluatesAlternatives.reach (nonterminal := .languageId)
      (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .languageId).alternativesOf.1)
      (labeled := (grammarTable dialect .languageId).alternativesOf.2) (target := 0)
      (by simp [grammarTable, PegExpression.alternativesOf]) evaluated
      (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
    simp only [List.append_nil, List.nil_append] at reached
    rw [DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

/-- A language id spelled as a name: the `!` passes, since neither
`class` nor an access modifier begins it, and the first alternative
fails there. -/
-- spec: syntax.language-id
theorem languageId_name_pointComplete :
    PointComplete dialect tokens lower (Follows lower dialect start) .languageId 1 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | languageIdName items notWord =>
    obtain ⟨nameRest, nameEvaluated, namePlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := .terminal .name) rfl rfl trivial items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) placed
    have wordFails := classOrModifier_fails (dialect := dialect) (tokens := tokens)
      (depth := depth) (position := position) (by rw [placed]; exact notWord)
    refine ⟨nameRest, ?_, namePlaced⟩
    have evaluated := Evaluates.sequence (.cons (Evaluates.notFollowedBy wordFails)
      (.cons nameEvaluated .nil))
    have reached := EvaluatesAlternatives.reach (nonterminal := .languageId)
      (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .languageId).alternativesOf.1)
      (labeled := (grammarTable dialect .languageId).alternativesOf.2) (target := 1)
      (by simp [grammarTable, PegExpression.alternativesOf]) evaluated
      (fun earlier earlierExpression below earlierFound => by
        have zero : earlier = 0 := by omega
        subst zero
        simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
          Option.some.injEq] at earlierFound
        subst earlierFound
        exact ⟨.failure, Evaluates.sequence (.stops wordFails rfl), rfl⟩) 1 0 none rfl
    simp only [List.append_nil] at reached
    rw [DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

end LanguageId

end FormalModel.Grammar
