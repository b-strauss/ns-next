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

section SlotsAndMethods

variable {dialect : Dialect} {tokens : Array GrammarToken} {lower : Lower} {start : Nonterminal}

/-- The obligations of a method's parts after its access modifier: its
two nonterminals stand where `pointItems` lists them. -/
theorem method_body_sites :
    SitesSequence (grammarTable dialect) tokens lower dialect (Follows lower dialect start) .method
      Placement.entry
      [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
        .throwing (.token .rightParenthesis) .method] [] := by
  refine ⟨?_, trivial, trivial, ?_, trivial, trivial⟩
  · intro middle ownerDepth depth allows ⟨rest, children, derived, shallow, follows⟩
    exact .point (owner := .method)
      (later := [.token .equals, .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis])
      (items := [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
        .token .rightParenthesis])
      (by simp [pointItems]) (by simp [occurrencesInItems, occurrencesInItem])
      (by simpa [PegExpression.itemsOfSequence, PegExpression.items] using derived) shallow
      follows (by simpa [pointPlacement, Placement.after, PegExpression.keepsDepth] using allows)
  · intro middle ownerDepth depth allows ⟨rest, children, derived, shallow, follows⟩
    exact .point (owner := .method) (later := [.token .rightParenthesis])
      (items := [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
        .token .rightParenthesis])
      (by simp [pointItems]) (by simp [occurrencesInItems, occurrencesInItem])
      (by simpa [PegExpression.itemsOfSequence, PegExpression.items] using derived) shallow
      follows (by simpa [pointPlacement, Placement.after, PegExpression.keepsDepth] using allows)

/-- An access modifier's terminal fails where none begins the input. -/
theorem accessModifier_fails {position : Position} {depth : Nat}
    (noModifier : beginsWithAccessModifier (position.input tokens) = false) :
    Evaluates (grammarTable dialect) tokens (.terminal .accessModifier) position depth .failure := by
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

/-- A method: the PEG's optional access modifier takes the one the
constructor reads, and none where it says none stands first. -/
-- spec: syntax.method
theorem method_pointComplete :
    PointComplete dialect tokens lower (Follows lower dialect start) .method 0 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have body := fun {bodyInput : List GrammarToken} {bodyChildren : DerivationForest}
      {bodyPosition : Position} {accumulated : List DerivationTree}
      (bodyDerived : DerivesItems lower dialect [.rule .messagePattern, .token .equals,
        .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis] bodyInput rest
        bodyChildren)
      (bodyHeavy : inputWeight bodyInput ≤ weight)
      (bodySmall : ∀ child ∈ bodyChildren.toList, child.walkWeight < size)
      (bodyShallow : ShallowAt depth bodyChildren.toList)
      (bodyPlaced : bodyPosition.input tokens = bodyInput) =>
    EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (parts := [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
        .throwing (.token .rightParenthesis) .method]) rfl (by cases dialect <;> decide)
      method_body_sites bodyDerived bodyHeavy (Continued.ofFollow follows) bodySmall bodyShallow
      bodyPlaced (accumulated := accumulated)
  have reach := fun {treeChildren : DerivationForest} {restPosition : Position}
      (evaluated : Evaluates (grammarTable dialect) tokens
        (grammarTable dialect .method) position depth
        (.success treeChildren.toList.reverse restPosition depth)) =>
    EvaluatesAlternatives.reach (nonterminal := .method) (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .method).alternativesOf.1)
      (labeled := (grammarTable dialect .method).alternativesOf.2) (target := 0)
      (by simp [grammarTable, PegExpression.alternativesOf]) evaluated
      (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
  cases derived with
  | methodWithModifier items =>
    obtain ⟨afterModifier, modifierChildren, bodyChildren, modifierPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier] [.rule .messagePattern, .token .equals,
        .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis] rfl
    rw [DerivationForest.toList_append] at small shallow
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
        have modifierOptional : Evaluates (grammarTable dialect) tokens
            (.optional (.terminal .accessModifier)) position depth
            (.success [.leaf modifierToken] modifierRest depth) := Evaluates.optional modifierRead
        obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart
          bodyHeavy
          (fun child member => small child (List.mem_append_right _ member))
          (fun child member => shallow child (List.mem_append_right _ member)) modifierPlaced
          (accumulated := [.leaf modifierToken])
        refine ⟨restPosition, ?_, restPlaced⟩
        have reached := reach (treeChildren := (DerivationForest.cons (.leaf modifierToken)
          .nil).append bodyChildren) (restPosition := restPosition) (by
          refine Evaluates.sequence (.cons modifierOptional ?_)
          simpa [DerivationForest.toList_append, DerivationForest.toList] using bodyEvaluated)
        rw [DerivationForest.ofReversed_reverse_toList] at reached
        exact reached
  | methodWithoutModifier items noModifier =>
    have modifierOptional : Evaluates (grammarTable dialect) tokens
        (.optional (.terminal .accessModifier)) position depth (.success [] position depth) :=
      Evaluates.optional (accessModifier_fails (by rw [placed]; exact noModifier))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body items heavy small shallow placed
      (accumulated := [])
    refine ⟨restPosition, ?_, restPlaced⟩
    have reached := reach (treeChildren := children) (restPosition := restPosition) (by
      refine Evaluates.sequence (.cons modifierOptional ?_)
      simpa using bodyEvaluated)
    rw [DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

/-- One terminal fails where another, read whole and accepting no token
the first accepts, derives: the exclusion in a choice of terminals. -/
theorem terminal_excluded {follow : Follow} {owner : Nonterminal} {placement : Placement}
    {later : List Item} {earlier chosen : Terminal}
    (earlierWhole : ∀ token, earlier.split token = none)
    (chosenWhole : chosen ≠ .closingAngle ∧ chosen ≠ .expectedBar)
    (disjoint : ∀ token, chosen.accepts token = true → earlier.accepts token = false) :
    Excludes (grammarTable dialect) tokens lower dialect follow owner placement false
      (.terminal earlier) (.terminal chosen) later := by
  intro _ _ _ input middle children position _ _ _ _ _ _ _ derived _ _ _ placed _ _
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
    Sites (grammarTable dialect) tokens lower dialect follow owner placement initializerOperator
      later := by
  refine ⟨trivial, by simp, trivial, ?_, trivial⟩
  intro previous member
  simp only [List.nil_append, List.mem_singleton] at member
  subst member
  exact terminal_excluded (fun _ => rfl) (by decide) (fun token accepted => by
    simp_all [Terminal.accepts])

/-- The obligations of a lazy slot's parts after its words. -/
theorem lazySlot_body_sites :
    SitesSequence (grammarTable dialect) tokens lower dialect (Follows lower dialect start)
      .lazySlot Placement.entry
      [.rule .slotName, .throwing initializerOperator .lazySlot,
        .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot] [] := by
  refine ⟨?_, initializerOperator_sites, ?_, trivial, trivial⟩
  · intro middle ownerDepth depth allows ⟨rest, children, derived, shallow, follows⟩
    exact .point (owner := .lazySlot)
      (later := [.choice [[.token .equals], [.token .colonColonEquals]], .rule .expression,
        .token .dot])
      (items := [.word "lazy", .rule .slotName, .choice [[.token .equals],
        [.token .colonColonEquals]], .rule .expression, .token .dot])
      (by simp [pointItems]) (by simp [occurrencesInItems, occurrencesInItem])
      (by simpa [PegExpression.itemsOfSequence, PegExpression.items, initializerOperator,
        PegExpression.itemsOfAlternatives] using derived) shallow
      follows (by simpa [pointPlacement] using allows)
  · intro middle ownerDepth depth allows ⟨rest, children, derived, shallow, follows⟩
    exact .point (owner := .lazySlot) (later := [.token .dot])
      (items := [.word "lazy", .rule .slotName, .choice [[.token .equals],
        [.token .colonColonEquals]], .rule .expression, .token .dot])
      (by simp [pointItems]) (by simp [occurrencesInItems, occurrencesInItem])
      (by simpa [PegExpression.itemsOfSequence, PegExpression.items] using derived) shallow
      follows (by simpa [pointPlacement, Placement.after, PegExpression.keepsDepth,
        initializerOperator, PegExpression.allKeepDepth] using allows)

/-- A terminal reads the token a derivation of it alone matched whole. -/
theorem terminal_of_derived {terminal : Terminal} {input after : List GrammarToken}
    {children : DerivationForest} {position : Position} {depth : Nat}
    (whole : terminal ≠ .closingAngle ∧ terminal ≠ .expectedBar)
    (derived : DerivesItems lower dialect [.terminal terminal] input after children)
    (placed : position.input tokens = input) :
    ∃ token rest, children = .cons (.leaf token) .nil ∧
      Evaluates (grammarTable dialect) tokens (.terminal terminal) position depth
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
theorem lazySlot_pointComplete :
    PointComplete dialect tokens lower (Follows lower dialect start) .lazySlot 0 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have body := fun {bodyInput : List GrammarToken} {bodyChildren : DerivationForest}
      {bodyPosition : Position} {accumulated : List DerivationTree}
      (bodyDerived : DerivesItems lower dialect [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot]
        bodyInput rest bodyChildren)
      (bodyHeavy : inputWeight bodyInput ≤ weight)
      (bodySmall : ∀ child ∈ bodyChildren.toList, child.walkWeight < size)
      (bodyShallow : ShallowAt depth bodyChildren.toList)
      (bodyPlaced : bodyPosition.input tokens = bodyInput) =>
    EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (parts := [.rule .slotName, .throwing initializerOperator .lazySlot,
        .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot]) rfl
      (by cases dialect <;> decide)
      lazySlot_body_sites bodyDerived bodyHeavy (Continued.ofFollow follows) bodySmall
      bodyShallow bodyPlaced (accumulated := accumulated)
  have finish := fun {headChildren bodyChildren : DerivationForest} {headRest restPosition : Position}
      (headEvaluated : Evaluates (grammarTable dialect) tokens
        (.choice [.sequence [.word "lazy", .optional (.terminal .accessModifier)],
          .sequence [.terminal .accessModifier, .word "lazy"]]) position depth
        (.success headChildren.toList.reverse headRest depth))
      (bodyEvaluated : EvaluatesSequence (grammarTable dialect) tokens
        [.rule .slotName, .throwing initializerOperator .lazySlot,
          .throwing (.rule .expression) .lazySlot, .throwing (.token .dot) .lazySlot] headRest depth
        headChildren.toList.reverse
        (.success (bodyChildren.toList.reverse ++ headChildren.toList.reverse) restPosition depth))
      =>
    have reached := EvaluatesAlternatives.reach (nonterminal := .lazySlot)
      (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .lazySlot).alternativesOf.1)
      (labeled := (grammarTable dialect .lazySlot).alternativesOf.2) (target := 0)
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons headEvaluated (by
        simpa [DerivationForest.toList_append] using bodyEvaluated)) :
        Evaluates (grammarTable dialect) tokens (grammarTable dialect .lazySlot) position depth
          (.success (headChildren.append bodyChildren).toList.reverse restPosition depth))
      (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
    by rw [DerivationForest.ofReversed_reverse_toList] at reached; exact reached
  have lazyWhole : (Terminal.word "lazy") ≠ .closingAngle ∧ (Terminal.word "lazy") ≠ .expectedBar :=
    by decide
  have modifierWhole : Terminal.accessModifier ≠ .closingAngle ∧
      Terminal.accessModifier ≠ .expectedBar := by decide
  cases derived with
  | lazySlotAlone items noModifier =>
    obtain ⟨afterLazy, lazyChildren, bodyChildren, lazyPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.word "lazy"] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter lazyPart) heavy
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, inputIs⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart placed
    rw [List.cons.injEq] at inputIs
    rw [inputIs.2] at noModifier
    have modifierOptional : Evaluates (grammarTable dialect) tokens
        (.optional (.terminal .accessModifier)) lazyRest depth (.success [] lazyRest depth) :=
      Evaluates.optional (accessModifier_fails (by rw [lazyPlaced]; exact noModifier))
    have first : Evaluates (grammarTable dialect) tokens
        (.sequence [.word "lazy", .optional (.terminal .accessModifier)]) position depth
        (.success [.leaf lazyToken] lazyRest depth) :=
      Evaluates.sequence (.cons lazyRead (.cons modifierOptional .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) lazyPlaced
      (accumulated := [.leaf lazyToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf lazyToken) .nil)
      (Evaluates.choice (.decided first (by simp [Result.failed]))) bodyEvaluated, restPlaced⟩
  | lazySlotLazyFirst items =>
    obtain ⟨afterWords, wordChildren, bodyChildren, wordPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.word "lazy", .terminal .accessModifier] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter wordPart) heavy
    obtain ⟨afterLazy, lazyChildren, modifierChildren, lazyPart, modifierPart, rfl⟩ :=
      DerivesItems.split wordPart [.word "lazy"] [.terminal .accessModifier] rfl
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, _⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart placed
    obtain ⟨modifierToken, modifierRest, rfl, modifierRead, modifierPlaced, _⟩ :=
      terminal_of_derived (depth := depth) modifierWhole modifierPart lazyPlaced
    have modifierOptional : Evaluates (grammarTable dialect) tokens
        (.optional (.terminal .accessModifier)) lazyRest depth
        (.success [.leaf modifierToken] modifierRest depth) := Evaluates.optional modifierRead
    have first : Evaluates (grammarTable dialect) tokens
        (.sequence [.word "lazy", .optional (.terminal .accessModifier)]) position depth
        (.success [.leaf modifierToken, .leaf lazyToken] modifierRest depth) :=
      Evaluates.sequence (.cons lazyRead (.cons modifierOptional .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) modifierPlaced
      (accumulated := [.leaf modifierToken, .leaf lazyToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf lazyToken)
      (.cons (.leaf modifierToken) .nil))
      (Evaluates.choice (.decided first (by simp [Result.failed]))) bodyEvaluated, restPlaced⟩
  | lazySlotModifierFirst items =>
    obtain ⟨afterWords, wordChildren, bodyChildren, wordPart, bodyPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier, .word "lazy"] [.rule .slotName,
        .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression, .token .dot] rfl
    rw [DerivationForest.toList_append] at small shallow
    have bodyHeavy := Nat.le_trans (DerivesItems.lighter wordPart) heavy
    obtain ⟨afterModifier, modifierChildren, lazyChildren, modifierPart, lazyPart, rfl⟩ :=
      DerivesItems.split wordPart [.terminal .accessModifier] [.word "lazy"] rfl
    obtain ⟨modifierToken, modifierRest, rfl, modifierRead, modifierPlaced, inputIs⟩ :=
      terminal_of_derived (depth := depth) modifierWhole modifierPart placed
    obtain ⟨lazyToken, lazyRest, rfl, lazyRead, lazyPlaced, _⟩ :=
      terminal_of_derived (depth := depth) lazyWhole lazyPart modifierPlaced
    have lazyFails : Evaluates (grammarTable dialect) tokens (.word "lazy") position depth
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
    have second : Evaluates (grammarTable dialect) tokens
        (.sequence [.terminal .accessModifier, .word "lazy"]) position depth
        (.success [.leaf lazyToken, .leaf modifierToken] lazyRest depth) :=
      Evaluates.sequence (.cons modifierRead (.cons lazyRead .nil))
    obtain ⟨restPosition, bodyEvaluated, restPlaced⟩ := body bodyPart bodyHeavy
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) lazyPlaced
      (accumulated := [.leaf lazyToken, .leaf modifierToken])
    exact ⟨restPosition, finish (headChildren := .cons (.leaf modifierToken)
      (.cons (.leaf lazyToken) .nil))
      (Evaluates.choice (.failed (Evaluates.sequence (.stops lazyFails rfl))
        (.decided second (by simp [Result.failed])))) bodyEvaluated, restPlaced⟩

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
    (listed : items ∈ pointItems owner) (entry : pointPlacement owner = Placement.entry)
    (flat : root.flat = true)
    (covered : ∀ place ∈ occurrencesIn root [], place ∈ occurrencesInItems items []) :
    PlacesFollowed lower dialect start owner root := by
  intro called after placed occurs middle rest children ownerDepth depth derived shallow follows
    allows
  have same := OccursIn.placed_of_flat occurs flat
  subst same
  exact .point listed (covered _ occurs.listed) derived shallow follows (by rw [entry]; exact allows)

/-- The PEG's optional initializer of a slot definition. -/
abbrev slotInitializerExpression : PegExpression :=
  .optional (.choice [.sequence [initializerOperator, .throwing (.rule .expression) .slotDefinition,
    .throwing (.token .dot) .slotDefinition], .token .dot])

/-- The obligations of a slot definition's initializer, which the first
token settles. -/
theorem slotInitializer_sites (startEnds : (relationFollow start).has 53 = true) :
    Sites (grammarTable dialect) tokens lower dialect (Follows lower dialect start)
      .slotDefinition Placement.entry slotInitializerExpression [] :=
  sites_of_residue startEnds
    (placesFollowed_of_point (items := [.rule .slotName, .slotInitializer]) (by simp [pointItems])
      rfl rfl (by
        intro place member
        simp [occurrencesIn, occurrencesInSequence, occurrencesInAlternatives,
          initializerOperator, PegExpression.itemsOfSequence, PegExpression.items] at member
        simp only [occurrencesInItems, occurrencesInItem, occurrencesInItemAlternatives]
        simp [member]))
    Placement.entry slotInitializerExpression [] (fun _ _ _ occurs => occurs) (by
      have empty : residue dialect .slotDefinition Placement.entry slotInitializerExpression [] =
          [] := by cases dialect <;> decide
      rw [empty]
      simp)

/-- A slot definition: the PEG's first alternative reads the access
modifier the constructor reads, and fails where it says none stands,
where the second reads the slot's name. -/
-- spec: syntax.slot-definition
theorem slotDefinition_pointComplete (startEnds : (relationFollow start).has 53 = true) :
    PointComplete dialect tokens lower (Follows lower dialect start) .slotDefinition 0 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  have small := small_of_node light
  have shallow := shallow_of_flat_node bound
  have nameSite : ∀ {later : List Item}, (later = [.slotInitializer]) →
      Sites (grammarTable dialect) tokens lower dialect (Follows lower dialect start)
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
      (headEvaluated : Evaluates (grammarTable dialect) tokens
        (.choice [
          .sequence [.terminal .accessModifier, .throwing (.rule .slotName) .slotDefinition],
          .sequence [.notFollowedBy (.terminal .accessModifier), .rule .slotName]]) position depth
        (.success headChildren.toList.reverse headRest depth))
      (tailEvaluated : Evaluates (grammarTable dialect) tokens slotInitializerExpression headRest
        depth (.success tailChildren.toList.reverse restPosition headDepth)) =>
    have reached := EvaluatesAlternatives.reach (nonterminal := .slotDefinition)
      (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .slotDefinition).alternativesOf.1)
      (labeled := (grammarTable dialect .slotDefinition).alternativesOf.2) (target := 0)
      (by simp [grammarTable, PegExpression.alternativesOf])
      (Evaluates.sequence (.cons headEvaluated (.cons tailEvaluated (by
        simpa [DerivationForest.toList_append] using EvaluatesSequence.nil))) :
        Evaluates (grammarTable dialect) tokens (grammarTable dialect .slotDefinition) position
          depth (.success (headChildren.append tailChildren).toList.reverse restPosition headDepth))
      (fun _ _ below => absurd below (Nat.not_lt_zero _)) 0 0 none rfl
    by rw [DerivationForest.ofReversed_reverse_toList] at reached; exact reached
  have modifierWhole : Terminal.accessModifier ≠ .closingAngle ∧
      Terminal.accessModifier ≠ .expectedBar := by decide
  have tailFor := fun {tailInput : List GrammarToken} {tailChildren : DerivationForest}
      {tailPosition : Position}
      (tailDerived : DerivesItems lower dialect [.slotInitializer] tailInput rest tailChildren)
      (tailHeavy : inputWeight tailInput ≤ weight)
      (tailSmall : ∀ child ∈ tailChildren.toList, child.walkWeight < size)
      (tailShallow : ShallowAt depth tailChildren.toList)
      (tailPlaced : tailPosition.input tokens = tailInput) =>
    Evaluates.complete_flat calls closed within (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (expression := slotInitializerExpression) rfl (by cases dialect <;> decide)
      (slotInitializer_sites startEnds) tailDerived tailHeavy (Continued.ofFollow follows)
      tailSmall tailShallow tailPlaced
  cases derived with
  | slotDefinitionWithModifier items =>
    obtain ⟨afterHead, headChildren, tailChildren, headPart, tailPart, rfl⟩ :=
      DerivesItems.split items [.terminal .accessModifier, .rule .slotName] [.slotInitializer] rfl
    rw [DerivationForest.toList_append] at small shallow
    have tailContinued : Continued lower dialect (Follows lower dialect start) .slotDefinition
        [.slotInitializer] afterHead depth :=
      ⟨rest, tailChildren, tailPart,
        fun child member => shallow child (List.mem_append_right _ member), follows⟩
    obtain ⟨headRest, headSequence, headPlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (parts := [.terminal .accessModifier, .throwing (.rule .slotName) .slotDefinition]) rfl
        (by cases dialect <;> decide) ⟨trivial, nameSite rfl, trivial⟩ headPart heavy
        tailContinued (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) placed
        (accumulated := [])
    obtain ⟨restPosition, tailEvaluated, restPlaced⟩ := tailFor tailPart
      (Nat.le_trans (DerivesItems.lighter headPart) heavy)
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) headPlaced
    exact ⟨restPosition, finish (Evaluates.choice (.decided (Evaluates.sequence (by
      simpa using headSequence)) (by simp [Result.failed]))) tailEvaluated, restPlaced⟩
  | slotDefinitionWithoutModifier items noModifier =>
    obtain ⟨afterHead, headChildren, tailChildren, headPart, tailPart, rfl⟩ :=
      DerivesItems.split items [.rule .slotName] [.slotInitializer] rfl
    rw [DerivationForest.toList_append] at small shallow
    have tailContinued : Continued lower dialect (Follows lower dialect start) .slotDefinition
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
        (fun child member => shallow child (List.mem_append_left _ member)) placed
        (accumulated := [])
    obtain ⟨restPosition, tailEvaluated, restPlaced⟩ := tailFor tailPart
      (Nat.le_trans (DerivesItems.lighter headPart) heavy)
      (fun child member => small child (List.mem_append_right _ member))
      (fun child member => shallow child (List.mem_append_right _ member)) headPlaced
    have second : Evaluates (grammarTable dialect) tokens
        (.sequence [.notFollowedBy (.terminal .accessModifier), .rule .slotName]) position depth
        (.success headChildren.toList.reverse headRest depth) :=
      Evaluates.sequence (.cons (Evaluates.notFollowedBy modifierFails) (by
        simpa [notFollowedByResult] using headSequence))
    exact ⟨restPosition, finish (Evaluates.choice (.failed
      (Evaluates.sequence (.stops modifierFails rfl))
      (.decided second (by simp [Result.failed])))) tailEvaluated, restPlaced⟩

end SlotsAndMethods

section Inheritance

variable {dialect : Dialect} {tokens : Array GrammarToken} {lower : Lower} {start : Nonterminal}

/-- A word's terminal reads only its word. -/
theorem word_read_begins {text : String} {position rest : Position} {depth newDepth : Nat}
    {children : List DerivationTree}
    (evaluated : Evaluates (grammarTable dialect) tokens (.word text) position depth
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
    Evaluates (grammarTable dialect) tokens (.rule .inheritancePrefix) position depth .failure := by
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
    Evaluates (grammarTable dialect) tokens (.choice [.word "outer", .word "self", .word "super"])
      position depth .failure := by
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
theorem plainClauseTail_sites (startEnds : (relationFollow start).has 53 = true) :
    Sites (grammarTable dialect) tokens lower dialect (Follows lower dialect start)
      .inheritanceClause Placement.entry plainClauseTail [] :=
  sites_of_residue startEnds
    (placesFollowed_of_point (items := [.terminal .name, .optional [.rule .typeArguments],
      .optional [.rule .message]]) (by simp [pointItems]) rfl rfl (by
        intro place member
        simp [occurrencesIn, occurrencesInSequence, PegExpression.itemsOfSequence,
          PegExpression.items] at member
        simp only [occurrencesInItems, occurrencesInItem]
        rcases member with same | same <;> simp [same]))
    Placement.entry plainClauseTail [] (fun _ _ _ occurs => occurs) (by
      have empty : residue dialect .inheritanceClause Placement.entry plainClauseTail [] = [] := by
        cases dialect <;> decide
      rw [empty]
      simp)

/-- A superclass clause without a prefix: the `!` passes and the first
alternative fails, since no prefix word begins it. -/
-- spec: syntax.inheritance-clause
theorem inheritanceClause_plain_pointComplete (startEnds : (relationFollow start).has 53 = true) :
    PointComplete dialect tokens lower (Follows lower dialect start) .inheritanceClause 1 := by
  intro weight size calls input rest children position depth heavy light derived follows bound
    placed
  have closed := (grammarTable_admits dialect).closed
  have within : depth ≤ nestingLimit := by omega
  cases derived with
  | inheritanceClausePlain items noPrefix =>
    obtain ⟨tailRest, tailEvaluated, tailPlaced⟩ :=
      Evaluates.complete_flat calls closed within (ownerDepth := depth)
        (placement := Placement.entry) (Placement.entry_allows depth)
        (expression := plainClauseTail) rfl (by cases dialect <;> decide)
        (plainClauseTail_sites startEnds) items heavy (Continued.ofFollow follows)
        (small_of_node light) (shallow_of_flat_node bound) placed
    have wordsFail := prefixWords_fail (dialect := dialect) (tokens := tokens) (depth := depth)
      (position := position) (by rw [placed]; exact noPrefix)
    have prefixFails := inheritancePrefix_fails (dialect := dialect) (tokens := tokens)
      (depth := depth) (position := position) (by rw [placed]; exact noPrefix)
    refine ⟨tailRest, ?_, tailPlaced⟩
    have tailSequence : EvaluatesSequence (grammarTable dialect) tokens
        [.terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)] position
        depth [] (.success children.toList.reverse tailRest depth) := by
      cases tailEvaluated with
      | sequence evaluated => exact evaluated
    have evaluated : Evaluates (grammarTable dialect) tokens
        (.sequence [.notFollowedBy (.choice [.word "outer", .word "self", .word "super"]),
          .terminal .name, .optional (.rule .typeArguments), .optional (.rule .message)])
        position depth (.success children.toList.reverse tailRest depth) :=
      Evaluates.sequence (.cons (Evaluates.notFollowedBy wordsFail) (by simpa using tailSequence))
    have reached := EvaluatesAlternatives.reach (nonterminal := .inheritanceClause)
      (table := grammarTable dialect)
      (alternatives := (grammarTable dialect .inheritanceClause).alternativesOf.1)
      (labeled := (grammarTable dialect .inheritanceClause).alternativesOf.2) (target := 1)
      (by simp [grammarTable, PegExpression.alternativesOf]) evaluated
      (fun earlier earlierExpression below earlierFound => by
        have zero : earlier = 0 := by omega
        subst zero
        simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
          Option.some.injEq] at earlierFound
        subst earlierFound
        exact ⟨.failure, Evaluates.sequence (.stops prefixFails rfl), rfl⟩) 1 0 none rfl
    rw [DerivationForest.ofReversed_reverse_toList] at reached
    exact reached

end Inheritance

section Remaining

variable {dialect : Dialect} {tokens : Array GrammarToken} {lower : Lower} {follow : Follow}

/-- Completeness at one alternative is completeness at every alternative
a derivation of the nonterminal can take, where it takes only that one. -/
theorem pointComplete_of_only {nonterminal : Nonterminal} {chosen : Nat}
    (only : ∀ input rest alternative children,
      Derives lower dialect nonterminal input rest (.node nonterminal alternative children) →
        alternative = chosen)
    (complete : PointComplete dialect tokens lower follow nonterminal chosen) (alternative : Nat) :
    PointComplete dialect tokens lower follow nonterminal alternative := by
  intro weight size calls input rest children position depth heavy light derived
  have same := only _ _ _ _ derived
  subst same
  exact complete weight size calls input rest children position depth heavy light derived

/-- Strong completeness from a start symbol of the book's, given the
residue's obligations and completeness at the four PEG points not yet
proved: the compilation unit, the class declaration and the slot
section without their first alternatives, and `super`'s send. -/
-- spec: syntax.peg
theorem parse_complete_of_open_points {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree}
    (isStart : start = .compilationUnit ∨ start = .codeBody)
    (residues : ∀ owner, ∀ obligation ∈ nodeResidue dialect owner,
      obligation.Holds dialect tokens.toArray (derivesBelow (inputWeight tokens + 1)) start owner)
    (unit : ∀ alternative, PointComplete dialect tokens.toArray
      (derivesBelow (inputWeight tokens + 1))
      (Follows (derivesBelow (inputWeight tokens + 1)) dialect start) .compilationUnit alternative)
    (declaration : PointComplete dialect tokens.toArray (derivesBelow (inputWeight tokens + 1))
      (Follows (derivesBelow (inputWeight tokens + 1)) dialect start) .classDeclaration 1)
    (slots : PointComplete dialect tokens.toArray (derivesBelow (inputWeight tokens + 1))
      (Follows (derivesBelow (inputWeight tokens + 1)) dialect start) .slotSection 1)
    (superSend : PointComplete dialect tokens.toArray (derivesBelow (inputWeight tokens + 1))
      (Follows (derivesBelow (inputWeight tokens + 1)) dialect start) .primary 5)
    (valid : Valid dialect start tokens tree) :
    ∃ last, parse dialect start tokens = .success tree [last] := by
  have startEnds := relationFollow_start_ends isStart
  refine parse_complete_of_residue isStart residues ?_ valid
  intro nonterminal alternative point
  cases nonterminal <;> simp only [pegPoint, reduceCtorEq] at point
  case compilationUnit => exact unit alternative
  case languageId =>
    rcases alternative with _ | _ | alternative
    · exact languageId_word_pointComplete
    · exact languageId_name_pointComplete
    · intro _ _ _ _ _ _ _ _ _ _ derived
      cases derived
  case classDeclaration =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact declaration
  case inheritanceClause =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact inheritanceClause_plain_pointComplete startEnds
  case slotSection =>
    obtain rfl : alternative = 1 := by
      rcases alternative with _ | _ | alternative <;> simp_all
    exact slots
  case slotDefinition =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      (slotDefinition_pointComplete startEnds) alternative
  case lazySlot =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      lazySlot_pointComplete alternative
  case method =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      method_pointComplete alternative
  case primary =>
    obtain rfl : alternative = 5 := by
      rcases alternative with _ | _ | _ | _ | _ | _ | alternative <;> simp_all
    exact superSend
  case doubleBarSelector =>
    exact pointComplete_of_only (fun _ _ _ _ derived => by cases derived <;> rfl)
      doubleBarSelector_pointComplete alternative

end Remaining

end FormalModel.Grammar
