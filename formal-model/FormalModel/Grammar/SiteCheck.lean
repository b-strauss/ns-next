import FormalModel.Grammar.Lockstep

/-!
# The obligations at the choice points the first tokens settle

`docs/design/formal-model.md`, "Completeness reduced to its obligations": the
follow `Follows` instantiates, and the obligations of every alternative
that is no PEG point checked against the lookahead the relation allows
(`lookaheadSet`) and what the PEG may do by the first token
(`grammarStarts`). An obligation the first token settles is discharged
here once for all, and so is an exclusion the headroom clause settles:
where the chosen alternative enters a level before it reads anything,
its success shows the depth below the limit, so that the earlier
alternative's first level is entered too and only what it holds
decides, by the first token (`excludesChecked`,
`excludes_of_excludesChecked`). At an alternative's entry the lockstep
clause (`Lockstep.lean`) settles more: the obligation's expression runs
against the derivation of what follows, every place in which stands in
the alternative (`PlacedIn`), so that `Follows` follows it
(`failsSettled`, `succeedsSettled`, `excludesSettled` and their
theorems). What they leave, `nodeResidue`, is stated as it is
(`nodeSites_of_residue`), and the kernel checks it empty for every
nonterminal in both dialects (`nodeResidue_empty_check`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical


/-! ## The obligations the first token and the headroom settle -/

/-- An obligation of `Sites` the first token may not settle. -/
inductive Obligation where
  | fails (placement : Placement) (expression : PegExpression) (later : List Item)
  | succeeds (placement : Placement) (expression : PegExpression) (later : List Item)
  | excludes (placement : Placement) (labeled : Bool) (earlier chosen : PegExpression)
      (later : List Item)

/-- What an obligation states, at an alternative of `owner`, under the
follow `Follows`. -/
def Obligation.Holds (dialect : Dialect) (tokens : Array GrammarToken)
    (start owner : Nonterminal) : Obligation → Prop
  | .fails placement expression later =>
    FailsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later
  | .succeeds placement expression later =>
    SucceedsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later
  | .excludes placement labeled earlier chosen later =>
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later

/-- Whether `expression` surely succeeds wherever `later` may go on. -/
def succeedsChecked (dialect : Dialect) (owner : Nonterminal) (expression : PegExpression)
    (later : List Item) : Bool :=
  (lookaheadSet dialect owner later).within (sureOf expression)

/-- Whether an expression enters a level before it does anything else:
a level, or a sequence whose first part does. -/
def PegExpression.entersLevelFirstPlain : PegExpression → Bool
  | .level _ => true
  | .sequence (first :: _) => first.entersLevelFirstPlain
  | _ => false

/-- Whether an expression enters a level first, a nonterminal unfolded
once: every alternative of its production does. -/
def PegExpression.entersLevelFirst (table : Nonterminal → PegExpression) :
    PegExpression → Bool
  | .nonterminal called =>
    (table called).alternativesOf.1.all PegExpression.entersLevelFirstPlain
  | other => other.entersLevelFirstPlain

/-- Whether `expression`, entered below the limit, surely fails wherever
`later` may go on: a level is entered there, so only what it holds
decides, by the first token; a sequence fails where its first part
does. -/
def failsCheckedBelow (dialect : Dialect) (owner : Nonterminal) :
    PegExpression → List Item → Bool
  | .level inner, later => failsChecked dialect owner inner later
  | .sequence (first :: _), later => failsCheckedBelow dialect owner first later
  | other, later => failsChecked dialect owner other later

/-- Whether the alternative `earlier`, before `chosen` in a choice of
`owner` with `later` after it, surely fails wherever `chosen` succeeds
and `later` goes on: by the first token, or, where `chosen` enters a
level first and so shows the depth below the limit, by the first token
of what `earlier`'s own first level holds (the headroom clause). -/
def excludesChecked (dialect : Dialect) (owner : Nonterminal) (earlier chosen : PegExpression)
    (later : List Item) : Bool :=
  failsChecked dialect owner earlier (chosen.items ++ later) ||
    (chosen.entersLevelFirst (grammarTable dialect) &&
      failsCheckedBelow dialect owner earlier (chosen.items ++ later))

/-- The fuel the lockstep clause runs with: the steps the longest
obligation it settles takes, with room to spare. -/
def lockstepFuel : Nat := 40

/-- Whether `expression`, placed by `placement`, surely fails wherever
`later` may go on: by the first token, or, at an alternative's entry, by
the lockstep clause. -/
def failsSettled (dialect : Dialect) (owner : Nonterminal) (placement : Placement)
    (expression : PegExpression) (later : List Item) : Bool :=
  failsChecked dialect owner expression later ||
    (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, .fails, false, true, false, [expression], [], later⟩)

/-- Whether `expression`, placed by `placement`, surely succeeds
wherever `later` may go on: by the first token, or, at an alternative's
entry, by the lockstep clause. -/
def succeedsSettled (dialect : Dialect) (owner : Nonterminal) (placement : Placement)
    (expression : PegExpression) (later : List Item) : Bool :=
  succeedsChecked dialect owner expression later ||
    (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, .succeeds, false, true, false, [expression], [], later⟩)

/-- Whether the alternative `earlier` surely declines wherever `chosen`
derives and `later` goes on: by `excludesChecked`, or, at an
alternative's entry, by the lockstep clause, which may count on the
depth below the limit where `chosen` enters a level first. -/
def excludesSettled (dialect : Dialect) (owner : Nonterminal) (placement : Placement)
    (labeled : Bool) (earlier chosen : PegExpression) (later : List Item) : Bool :=
  excludesChecked dialect owner earlier chosen later ||
    (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, if labeled then .declines else .fails,
          chosen.entersLevelFirst (grammarTable dialect), true, false, [earlier], chosen.items,
          later⟩)

/-- `[obligation]` unless the check settles it. -/
def unlessChecked (checked : Bool) (obligation : Obligation) : List Obligation :=
  if checked then [] else [obligation]

mutual

/-- The obligations of `Sites` at `expression`, placed by `placement`,
`later` after it in an alternative of `owner`, the first token does not
settle. -/
def residue (dialect : Dialect) (owner : Nonterminal) (placement : Placement) :
    PegExpression → List Item → List Obligation
  | .terminal _, _ => []
  | .nonterminal _, _ => []
  | .sequence parts, later => residueSequence dialect owner placement parts later
  | .choice alternatives, later => residueChoice dialect owner placement false [] alternatives later
  | .labeledChoice alternatives, later =>
    residueChoice dialect owner placement true [] alternatives later
  | .star inner, later
  | .plus inner, later =>
    residue dialect owner (placement.after inner) inner (.many inner.items :: later) ++
      unlessChecked (failsSettled dialect owner (placement.after inner) inner later)
        (.fails (placement.after inner) inner later)
  | .optional inner, later =>
    residue dialect owner placement inner later ++
      unlessChecked (failsSettled dialect owner placement inner later) (.fails placement inner later)
  | .notFollowedBy inner, later =>
    unlessChecked (failsSettled dialect owner placement inner later) (.fails placement inner later)
  | .followedBy inner, later =>
    unlessChecked (succeedsSettled dialect owner placement inner later)
      (.succeeds placement inner later)
  | .throwing inner _, later => residue dialect owner placement inner later
  | .touching inner, later => residue dialect owner placement inner later
  | .level inner, later => residue dialect owner placement.deeper inner later
  | .opensLevel inner, later => residue dialect owner placement inner later

/-- A sequence's parts' residue, each with the parts after it. -/
def residueSequence (dialect : Dialect) (owner : Nonterminal) (placement : Placement) :
    List PegExpression → List Item → List Obligation
  | [], _ => []
  | part :: parts, later =>
    residue dialect owner placement part (PegExpression.itemsOfSequence parts ++ later) ++
      residueSequence dialect owner (placement.after part) parts later

/-- A choice's alternatives' residue, each excluded by every one before
it. -/
def residueChoice (dialect : Dialect) (owner : Nonterminal) (placement : Placement) (labeled :
  Bool) :
    List PegExpression → List PegExpression → List Item → List Obligation
  | _, [], _ => []
  | earlier, alternative :: alternatives, later =>
    residue dialect owner placement alternative later ++
      earlier.flatMap (fun previous =>
        unlessChecked (excludesSettled dialect owner placement labeled previous alternative later)
          (.excludes placement labeled previous alternative later)) ++
      residueChoice dialect owner placement labeled (earlier ++ [alternative]) alternatives later

end

/-- The residue of a nonterminal's alternatives that are no PEG point:
each alternative's own, and its exclusion by every alternative before
it. -/
def nodeResidue (dialect : Dialect) (owner : Nonterminal) : List Obligation :=
  let alternatives := (grammarTable dialect owner).alternativesOf.1
  (List.range alternatives.length).flatMap fun index =>
    if pegPoint owner index then [] else
    match alternatives[index]? with
    | some expression =>
      residue dialect owner Placement.entry expression [] ++
        (List.range index).flatMap fun earlier =>
          match alternatives[earlier]? with
          | some earlierExpression =>
            unlessChecked (excludesSettled dialect owner Placement.entry
                (grammarTable dialect owner).alternativesOf.2 earlierExpression expression [])
              (.excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
                earlierExpression
                expression [])
          | none => []
    | none => []

/-! ## What the checks settle -/

section Checks

variable {dialect : Dialect} {tokens : Array GrammarToken} {start owner : Nonterminal}

/-- The checked failure is a failure the PEG reads. -/
theorem failsBefore_of_checked (startEnds : (relationFollow dialect start).has 53 = true)
    {placement : Placement} {expression : PegExpression} {later : List Item}
    (checked : failsChecked dialect owner expression later = true) :
    FailsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  intro _ _ _ middle position _ depth _ _ _ continued placed
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  have member := Continued.lookaheadSet startEnds continued
  rw [← placed] at member
  rw [← obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)]
  exact evaluated

/-- The checked success is a success the PEG reads. -/
theorem succeedsBefore_of_checked (startEnds : (relationFollow dialect start).has 53 = true)
    {placement : Placement} {expression : PegExpression} {later : List Item}
    (checked : succeedsChecked dialect owner expression later = true) :
    SucceedsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  intro _ _ _ middle position _ depth _ _ _ continued placed
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have member := Continued.lookaheadSet startEnds continued
  rw [← placed] at member
  obtain ⟨children, rest, newDepth, succeeded⟩ :=
    Evaluates.success_of_sure evaluated (ShapeSet.has_of_within checked member)
  exact ⟨children, rest, newDepth, succeeded ▸ evaluated⟩

/-- The checked exclusion holds: the earlier alternative fails wherever
the chosen one derives and the rest goes on. -/
theorem excludes_of_checked (startEnds : (relationFollow dialect start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (checked : failsChecked dialect owner earlier (chosen.items ++ later) = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  intro _ _ _ input middle children position _ depth rest newDepth _ _ _ derived _ _ _ continued
    placed
    _ _
  obtain ⟨final, finalChildren, derivedLater, -, follows⟩ := continued
  have member := lookaheadSet_has (derived.append derivedLater) (follows_accounted startEnds follows)
  rw [← placed] at member
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    earlier position depth
  have obeys := Evaluates.obeys (grammarStarts_closed dialect) (grammarTable_admits dialect).closed
    evaluated
  have failed := obeys.mayNotFail (ShapeSet.not_has_of_disjoint checked member)
  subst failed
  refine ⟨_, evaluated, ?_⟩
  cases labeled
  · rfl
  · simp [Declines, Result.failed]

/-- A sequence that did not fail ran its first part without failing. -/
theorem Evaluates.head_of_sequence {table : Nonterminal → PegExpression}
    {first : PegExpression} {parts : List PegExpression} {position : Position} {depth : Nat}
    {result : Result}
    (evaluated : Evaluates table tokens dialect (.sequence (first :: parts)) position depth result)
    (succeeded : result.failed = none) :
    ∃ headResult, Evaluates table tokens dialect first position depth headResult ∧
      headResult.failed = none := by
  cases evaluated with
  | sequence items =>
    cases items with
    | cons head _ => exact ⟨_, head, rfl⟩
    | stops _ notRead => cases result <;> simp [Result.failed] at succeeded notRead

/-- A success of an expression that enters a level first was entered
below the limit: a level entered at the limit throws. -/
theorem Evaluates.below_of_entersLevelFirstPlain {table : Nonterminal → PegExpression} :
    (expression : PegExpression) → {position : Position} → {depth : Nat} → {result : Result} →
    expression.entersLevelFirstPlain = true →
    Evaluates table tokens dialect expression position depth result → result.failed = none →
      depth < nestingLimit
  | .level _, _, _, _, _, evaluated, succeeded => by
    cases evaluated with
    | levelTooDeep => simp [Result.failed] at succeeded
    | level within _ => unfold nestingLimit at *; omega
  | .sequence (first :: _), _, _, _, enters, evaluated, succeeded => by
    obtain ⟨_, head, headSucceeded⟩ := Evaluates.head_of_sequence evaluated succeeded
    exact Evaluates.below_of_entersLevelFirstPlain first enters head headSucceeded
  | .terminal _, _, _, _, enters, _, _
  | .nonterminal _, _, _, _, enters, _, _
  | .sequence [], _, _, _, enters, _, _
  | .choice _, _, _, _, enters, _, _
  | .labeledChoice _, _, _, _, enters, _, _
  | .star _, _, _, _, enters, _, _
  | .plus _, _, _, _, enters, _, _
  | .optional _, _, _, _, enters, _, _
  | .notFollowedBy _, _, _, _, enters, _, _
  | .followedBy _, _, _, _, enters, _, _
  | .throwing _ _, _, _, _, enters, _, _
  | .touching _, _, _, _, enters, _, _
  | .opensLevel _, _, _, _, enters, _, _ => by
    simp [PegExpression.entersLevelFirstPlain] at enters

/-- A success among the alternatives of a production that all enter a
level first was entered below the limit. -/
theorem EvaluatesAlternatives.below_of_all {table : Nonterminal → PegExpression}
    {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool}
    {pending : Option RefusalRule} {position : Position} {depth : Nat} {tree : DerivationTree}
    {rest : Position}
    (all : alternatives.all PegExpression.entersLevelFirstPlain = true) :
    {alternative : Nat} → {result : NodeResult} →
    EvaluatesAlternatives table tokens dialect nonterminal alternatives labeled alternative pending
      position depth result → result = .success tree rest →
      depth < nestingLimit
  | _, _, .outside _, equal => by cases equal
  | _, _, .succeeded found evaluated, _ =>
    Evaluates.below_of_entersLevelFirstPlain _
      (List.all_eq_true.mp all _ (List.mem_of_getElem? found)) evaluated rfl
  | _, _, .next _ _ _ _ more, equal => EvaluatesAlternatives.below_of_all all more equal
  | _, _, .fails (levelResult := levelResult) _ _ _ _, equal => by
    cases levelResult <;> simp [NodeResult.ofFailure] at equal

/-- A success of an expression that enters a level first, a nonterminal
unfolded once, was entered below the limit. -/
theorem Evaluates.below_of_entersLevelFirst {table : Nonterminal → PegExpression}
    {expression : PegExpression} {position : Position} {depth : Nat} {result : Result}
    (enters : expression.entersLevelFirst table = true)
    (evaluated : Evaluates table tokens dialect expression position depth result)
    (succeeded : result.failed = none) :
    depth < nestingLimit := by
  cases expression with
  | nonterminal called =>
    cases evaluated with
    | nonterminal node =>
      rename_i nodeResult
      cases nodeResult with
      | success tree rest => exact EvaluatesAlternatives.below_of_all enters node rfl
      | failure => simp [NodeResult.lift, Result.failed] at succeeded
      | thrown => simp [NodeResult.lift, Result.failed] at succeeded
  | _ => exact Evaluates.below_of_entersLevelFirstPlain _ enters evaluated succeeded

/-- What the headroom clause's check settles at a shape of the
lookahead, below the limit: the first level is entered, and what it
holds fails by the first token. -/
theorem fails_of_checkedBelow :
    (expression : PegExpression) → {later : List Item} → {position : Position} → {depth : Nat} →
    failsCheckedBelow dialect owner expression later = true →
    (lookaheadSet dialect owner later).has (shapeAt tokens position) = true → depth < nestingLimit →
      Evaluates (grammarTable dialect) tokens dialect expression position depth .failure
  | .level inner, _, _, depth, checked, member, below => by
    have inside : Evaluates (grammarTable dialect) tokens dialect inner _ (depth + 1) .failure :=
      fails_of_checked_at (owner := owner) checked member
    have entered := Evaluates.level (tokens := tokens) (table := grammarTable dialect)
      (by unfold nestingLimit at *; omega) inside
    simpa [levelResult] using entered
  | .sequence (first :: _), _, _, _, checked, member, below =>
    .sequence (.stops (fails_of_checkedBelow first checked member below) rfl)
  | .terminal _, _, _, _, checked, member, _
  | .nonterminal _, _, _, _, checked, member, _
  | .sequence [], _, _, _, checked, member, _
  | .choice _, _, _, _, checked, member, _
  | .labeledChoice _, _, _, _, checked, member, _
  | .star _, _, _, _, checked, member, _
  | .plus _, _, _, _, checked, member, _
  | .optional _, _, _, _, checked, member, _
  | .notFollowedBy _, _, _, _, checked, member, _
  | .followedBy _, _, _, _, checked, member, _
  | .throwing _ _, _, _, _, checked, member, _
  | .touching _, _, _, _, checked, member, _
  | .opensLevel _, _, _, _, checked, member, _ =>
    fails_of_checked_at checked member

/-- The headroom clause: where the chosen alternative enters a level
first, its success shows the depth below the limit, so the earlier
alternative fails wherever the chosen one succeeds and the rest goes on
if what the earlier one's first level holds cannot begin there. -/
theorem excludes_of_checkedBelow (startEnds : (relationFollow dialect start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (enters : chosen.entersLevelFirst (grammarTable dialect) = true)
    (checked : failsCheckedBelow dialect owner earlier (chosen.items ++ later) = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  intro _ _ _ input middle children position _ depth rest newDepth _ _ _ derived _ _ _ continued
    placed chosenSucceeds _
  obtain ⟨final, finalChildren, derivedLater, -, follows⟩ := continued
  have member := lookaheadSet_has (derived.append derivedLater) (follows_accounted startEnds follows)
  rw [← placed] at member
  refine ⟨_, fails_of_checkedBelow _ checked member
    (Evaluates.below_of_entersLevelFirst enters chosenSucceeds rfl), ?_⟩
  cases labeled
  · rfl
  · simp [Declines, Result.failed]

/-- An exclusion `excludesChecked` settles holds. -/
theorem excludes_of_excludesChecked (startEnds : (relationFollow dialect start).has 53 = true)
    {placement : Placement} {labeled : Bool} {earlier chosen : PegExpression} {later : List Item}
    (checked : excludesChecked dialect owner earlier chosen later = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  simp only [excludesChecked, Bool.or_eq_true, Bool.and_eq_true] at checked
  rcases checked with plain | ⟨enters, below⟩
  · exact excludes_of_checked startEnds plain
  · exact excludes_of_checkedBelow startEnds enters below

/-- An obligation the check leaves holds where the check settles it, and
otherwise where it is given. -/
theorem holds_of_unlessChecked {checked : Bool} {obligation : Obligation}
    (settled : checked = true → obligation.Holds dialect tokens start owner)
    (given : ∀ listed ∈ unlessChecked checked obligation,
      listed.Holds dialect tokens start owner) :
    obligation.Holds dialect tokens start owner := by
  cases checked
  · exact given obligation (by simp [unlessChecked])
  · exact settled rfl

variable {root : PegExpression}

/-- Every place a nonterminal stands in `root`, an alternative of
`owner`, is a place `Follows` follows: what the items after it derive,
followed by what `owner` may leave. -/
def PlacesFollowed (dialect : Dialect) (start owner : Nonterminal)
    (root : PegExpression) : Prop :=
  ∀ called after placed, OccursIn root [] Placement.entry called after placed →
    ∀ middle rest children ownerDepth depth, DerivesItems dialect after middle rest children →
      ShallowAt ownerDepth children.toList → Follows dialect start owner ownerDepth rest →
        placed.Allows ownerDepth depth → Follows dialect start called depth middle

/-- At an alternative that is no PEG point, `Follows` follows every
place. -/
theorem placesFollowed_of_plain {alternative : Nat}
    (found : (grammarTable dialect owner).alternativesOf.1[alternative]? = some root)
    (notPoint : pegPoint owner alternative = false) :
    PlacesFollowed dialect start owner root :=
  fun _ _ _ occurs _ _ _ _ _ derived shallow follows allows =>
    .plain found notPoint occurs derived shallow follows allows

/-- Every place among `items` stands in `root`, at some placement. -/
def PlacedIn (root : PegExpression) (items : List Item) : Prop :=
  ∀ called after, (called, after) ∈ occurrencesInItems items [] →
    ∃ placed, OccursIn root [] Placement.entry called after placed

/-- Items placed before items placed are placed. -/
theorem PlacedIn.append {first later : List Item}
    (into : ∀ called after, (called, after) ∈ occurrencesInItems first later →
      ∃ placed, OccursIn root [] Placement.entry called after placed)
    (placedIn : PlacedIn root later) : PlacedIn root (first ++ later) := by
  intro called after member
  rw [occurrencesInItems_append, List.append_nil, List.mem_append] at member
  rcases member with inside | outside
  · exact into _ _ inside
  · exact placedIn _ _ outside

/-- A repetition placed before items placed is placed. -/
theorem PlacedIn.many {inner : PegExpression} {later : List Item}
    (into : ∀ called after,
      (called, after) ∈ occurrencesInItems inner.items (.many inner.items :: later) →
        ∃ placed, OccursIn root [] Placement.entry called after placed)
    (placedIn : PlacedIn root later) : PlacedIn root (.many inner.items :: later) :=
  PlacedIn.append (first := [.many inner.items])
    (fun called after member => into called after (by
      simpa [occurrencesInItems, occurrencesInItem] using member))
    placedIn

/-- Where every place among the items stands in an alternative whose
places `Follows` follows, every place among them is followed. -/
theorem followed_of_placedIn (places : PlacesFollowed dialect start owner root)
    {items : List Item} (placedIn : PlacedIn root items) {ownerDepth : Nat}
    {final : List GrammarToken} (follows : Follows dialect start owner ownerDepth final) :
    Followed dialect start ownerDepth final items := by
  intro called after member middle children derived shallow
  obtain ⟨placed, occurs⟩ := placedIn called after member
  exact Follows.shallower_of_le _ (Nat.le_add_right _ _)
    (places called after placed occurs middle final children ownerDepth _ derived shallow follows
      (placed.allows_levels ownerDepth))

theorem Placement.Allows.entry_depth {ownerDepth depth : Nat}
    (allows : Placement.entry.Allows ownerDepth depth) : depth = ownerDepth := by
  simpa [Placement.Allows, Placement.entry] using allows

/-- A failure the lockstep clause settles at an alternative's entry is a
failure the PEG reads. -/
theorem failsBefore_of_lockstep (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement}
    {expression : PegExpression} {later : List Item} (placedIn : PlacedIn root later)
    (checked : (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, .fails, false, true, false, [expression], [], later⟩) = true) :
    FailsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  simp only [Bool.and_eq_true, beq_iff_eq] at checked
  obtain ⟨rfl, checked⟩ := checked
  intro weight size calls middle position ownerDepth depth light allows _ continued placed
  have same := allows.entry_depth
  subst same
  obtain ⟨final, children, derived, shallow, follows⟩ := continued
  have laid : Laid dialect start owner size depth [] later middle final :=
    ⟨middle, .nil, children, .done, by simp [DerivationForest.toList],
      by simp [ShallowAt, DerivationForest.toList], derived, shallow, follows,
      followed_of_placedIn places placedIn follows⟩
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have holds := lockstep_sound startEnds lockstepFuel [] [] _ checked weight size calls middle
    (fun _ absurd => by cases absurd) (fun _ absurd => by cases absurd) final position depth depth
    light (fun absurd => by cases absurd) (fun absurd => by cases absurd) (fun _ => Nat.le_refl _)
    laid placed _ (EvaluatesLoose.single evaluated)
  cases result with
  | failure => exact evaluated
  | success => simp [Aim.Holds, Result.failed] at holds
  | thrown => simp [Aim.Holds, Result.failed] at holds

/-- A success the lockstep clause settles at an alternative's entry is a
success the PEG reads. -/
theorem succeedsBefore_of_lockstep (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement}
    {expression : PegExpression} {later : List Item} (placedIn : PlacedIn root later)
    (checked : (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, .succeeds, false, true, false, [expression], [], later⟩) = true) :
    SucceedsBefore (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement expression later := by
  simp only [Bool.and_eq_true, beq_iff_eq] at checked
  obtain ⟨rfl, checked⟩ := checked
  intro weight size calls middle position ownerDepth depth light allows _ continued placed
  have same := allows.entry_depth
  subst same
  obtain ⟨final, children, derived, shallow, follows⟩ := continued
  have laid : Laid dialect start owner size depth [] later middle final :=
    ⟨middle, .nil, children, .done, by simp [DerivationForest.toList],
      by simp [ShallowAt, DerivationForest.toList], derived, shallow, follows,
      followed_of_placedIn places placedIn follows⟩
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    expression position depth
  have holds := lockstep_sound startEnds lockstepFuel [] [] _ checked weight size calls middle
    (fun _ absurd => by cases absurd) (fun _ absurd => by cases absurd) final position depth depth
    light (fun absurd => by cases absurd) (fun absurd => by cases absurd) (fun _ => Nat.le_refl _)
    laid placed _ (EvaluatesLoose.single evaluated)
  cases result with
  | success children rest newDepth => exact ⟨children, rest, newDepth, evaluated⟩
  | failure => simp [Aim.Holds, Result.failed] at holds
  | thrown => simp [Aim.Holds, Result.failed] at holds

/-- An exclusion the lockstep clause settles at an alternative's entry
holds: the earlier alternative declines wherever the chosen one derives,
the PEG reads it so, and the rest goes on. -/
theorem excludes_of_lockstep (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement} {labeled : Bool}
    {earlier chosen : PegExpression} {later : List Item}
    (placedIn : PlacedIn root (chosen.items ++ later))
    (checked : (placement == Placement.entry &&
      lockstep dialect lockstepFuel [] []
        ⟨owner, if labeled then .declines else .fails,
          chosen.entersLevelFirst (grammarTable dialect), true, false, [earlier], chosen.items,
          later⟩)
        = true) :
    Excludes (grammarTable dialect) tokens dialect (Follows dialect start) owner
      placement labeled earlier chosen later := by
  simp only [Bool.and_eq_true, beq_iff_eq] at checked
  obtain ⟨rfl, checked⟩ := checked
  intro weight size calls input middle children position ownerDepth depth _ _ light allows _
    derived lighter shallow _ continued placed chosenSucceeds _
  have same := allows.entry_depth
  subst same
  obtain ⟨final, laterChildren, derivedLater, shallowLater, follows⟩ := continued
  have laid : Laid dialect start owner size depth chosen.items later input final :=
    ⟨middle, children, laterChildren, derived, lighter, shallow, derivedLater, shallowLater, follows,
      followed_of_placedIn places placedIn follows⟩
  obtain ⟨result, evaluated⟩ := Evaluates.total (tokens := tokens) (grammarTable_admits dialect)
    earlier position depth
  have holds := lockstep_sound startEnds lockstepFuel [] [] _ checked weight size calls input
    (fun _ absurd => by cases absurd) (fun _ absurd => by cases absurd) final position depth depth
    light (fun absurd => by cases absurd)
    (fun enters => Evaluates.below_of_entersLevelFirst enters chosenSucceeds rfl)
    (fun _ => Nat.le_refl _) laid placed _ (EvaluatesLoose.single evaluated)
  refine ⟨result, evaluated, ?_⟩
  cases labeled
  · cases result with
    | failure => rfl
    | success => simp [Aim.Holds, Result.failed] at holds
    | thrown => simp [Aim.Holds, Result.failed] at holds
  · simpa [Declines, Aim.Holds] using holds

theorem failsBefore_of_settled (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement}
    {expression : PegExpression} {later : List Item} (placedIn : PlacedIn root later)
    (checked : failsSettled dialect owner placement expression later = true) :
    (Obligation.fails placement expression later).Holds dialect tokens start owner := by
  simp only [failsSettled, Bool.or_eq_true] at checked
  rcases checked with plain | stepped
  · exact failsBefore_of_checked startEnds plain
  · exact failsBefore_of_lockstep startEnds places placedIn stepped

theorem succeedsBefore_of_settled (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement}
    {expression : PegExpression} {later : List Item} (placedIn : PlacedIn root later)
    (checked : succeedsSettled dialect owner placement expression later = true) :
    (Obligation.succeeds placement expression later).Holds dialect tokens start owner := by
  simp only [succeedsSettled, Bool.or_eq_true] at checked
  rcases checked with plain | stepped
  · exact succeedsBefore_of_checked startEnds plain
  · exact succeedsBefore_of_lockstep startEnds places placedIn stepped

theorem excludes_of_settled (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) {placement : Placement} {labeled : Bool}
    {earlier chosen : PegExpression} {later : List Item}
    (placedIn : PlacedIn root (chosen.items ++ later))
    (checked : excludesSettled dialect owner placement labeled earlier chosen later = true) :
    (Obligation.excludes placement labeled earlier chosen later).Holds dialect tokens start owner
    := by
  simp only [excludesSettled, Bool.or_eq_true] at checked
  rcases checked with plain | stepped
  · exact excludes_of_excludesChecked startEnds plain
  · exact excludes_of_lockstep startEnds places placedIn stepped

mutual

/-- An expression's obligations, where everything the check leaves
holds: `wrap` places it in an alternative whose places `Follows`
follows, and every place after it stands there too. -/
theorem sites_of_residue (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement) :
    (expression : PegExpression) → (later : List Item) →
      (∀ called after placed, OccursIn expression later placement called after placed →
        OccursIn root [] Placement.entry called after placed) →
      PlacedIn root later →
      (∀ obligation ∈ residue dialect owner placement expression later,
        obligation.Holds dialect tokens start owner) →
      Sites (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement expression later
  | .terminal _, _, _, _, _ => trivial
  | .nonterminal _, _, wrap, _, _ => fun _ _ _ allows ⟨_, _, derived, shallow, follows⟩ =>
    places _ _ _ (wrap _ _ _ .nonterminal) _ _ _ _ _ derived shallow follows allows
  | .sequence parts, later, wrap, placedIn, given =>
    sitesSequence_of_residue startEnds places placement parts later wrap placedIn given
  | .choice alternatives, later, wrap, placedIn, given =>
    sitesChoice_of_residue startEnds places placement false [] alternatives later
      (fun _ _ _ _ member occurs => wrap _ _ _ (.choice member occurs)) placedIn given
  | .labeledChoice alternatives, later, wrap, placedIn, given =>
    sitesChoice_of_residue startEnds places placement true [] alternatives later
      (fun _ _ _ _ member occurs => wrap _ _ _ (.labeledChoice member occurs)) placedIn given
  | .star inner, later, wrap, placedIn, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places _ inner _
        (fun _ _ _ occurs => wrap _ _ _ (.star occurs))
        (PlacedIn.many (fun _ _ inside =>
          let ⟨placed, occurs⟩ := OccursIn.of_items (placement := placement.after inner) inner inside
          ⟨placed, wrap _ _ _ (.star occurs)⟩) placedIn)
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails (placement.after inner) inner later)
        (failsBefore_of_settled startEnds places placedIn)
        (fun obligation member => given obligation (.inr member))⟩
  | .plus inner, later, wrap, placedIn, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places _ inner _
        (fun _ _ _ occurs => wrap _ _ _ (.plus occurs))
        (PlacedIn.many (fun _ _ inside =>
          let ⟨placed, occurs⟩ := OccursIn.of_items (placement := placement.after inner) inner inside
          ⟨placed, wrap _ _ _ (.plus occurs)⟩) placedIn)
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails (placement.after inner) inner later)
        (failsBefore_of_settled startEnds places placedIn)
        (fun obligation member => given obligation (.inr member))⟩
  | .optional inner, later, wrap, placedIn, given => by
    simp only [residue, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places placement inner _
        (fun _ _ _ occurs => wrap _ _ _ (.optional occurs)) placedIn
        (fun obligation member => given obligation (.inl member)),
      holds_of_unlessChecked (obligation := .fails placement inner later)
        (failsBefore_of_settled startEnds places placedIn)
        (fun obligation member => given obligation (.inr member))⟩
  | .notFollowedBy inner, later, _, placedIn, given =>
    holds_of_unlessChecked (obligation := .fails placement inner later)
      (failsBefore_of_settled startEnds places placedIn) given
  | .followedBy inner, later, _, placedIn, given =>
    holds_of_unlessChecked (obligation := .succeeds placement inner later)
      (succeedsBefore_of_settled startEnds places placedIn) given
  | .throwing inner _, later, wrap, placedIn, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.throwing occurs)) placedIn given
  | .touching inner, later, wrap, placedIn, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.touching occurs)) placedIn given
  | .level inner, later, wrap, placedIn, given =>
    sites_of_residue startEnds places placement.deeper inner later
      (fun _ _ _ occurs => wrap _ _ _ (.level occurs)) placedIn given
  | .opensLevel inner, later, wrap, placedIn, given =>
    sites_of_residue startEnds places placement inner later
      (fun _ _ _ occurs => wrap _ _ _ (.opensLevel occurs)) placedIn given

/-- A sequence's parts' obligations, where everything the check leaves
holds. -/
theorem sitesSequence_of_residue (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement) :
    (parts : List PegExpression) → (later : List Item) →
      (∀ called after placed, OccursIn (.sequence parts) later placement called after placed →
        OccursIn root [] Placement.entry called after placed) →
      PlacedIn root later →
      (∀ obligation ∈ residueSequence dialect owner placement parts later,
        obligation.Holds dialect tokens start owner) →
      SitesSequence (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement parts later
  | [], _, _, _, _ => trivial
  | part :: parts, later, wrap, placedIn, given => by
    simp only [residueSequence, List.mem_append] at given
    exact ⟨sites_of_residue startEnds places placement part _
        (fun _ _ _ occurs => wrap _ _ _ (.sequenceHead occurs))
        (PlacedIn.append (fun _ _ inside =>
          let ⟨placed, occurs⟩ :=
            OccursIn.of_itemsOfSequence (placement := placement.after part) parts inside
          ⟨placed, wrap _ _ _ (.sequenceTail occurs)⟩) placedIn)
        (fun obligation member => given obligation (.inl member)),
      sitesSequence_of_residue startEnds places (placement.after part) parts later
        (fun _ _ _ occurs => wrap _ _ _ (.sequenceTail occurs)) placedIn
        (fun obligation member => given obligation (.inr member))⟩

/-- A choice's alternatives' obligations, where everything the check
leaves holds. -/
theorem sitesChoice_of_residue (startEnds : (relationFollow dialect start).has 53 = true)
    (places : PlacesFollowed dialect start owner root) (placement : Placement)
    (labeled : Bool) :
    (earlier alternatives : List PegExpression) → (later : List Item) →
      (∀ called after placed chosen, chosen ∈ alternatives →
        OccursIn chosen later placement called after placed →
          OccursIn root [] Placement.entry called after placed) →
      PlacedIn root later →
      (∀ obligation ∈ residueChoice dialect owner placement labeled earlier alternatives later,
        obligation.Holds dialect tokens start owner) →
      SitesChoice (grammarTable dialect) tokens dialect (Follows dialect start) owner
        placement labeled earlier alternatives later
  | _, [], _, _, _, _ => trivial
  | earlier, chosen :: alternatives, later, wrap, placedIn, given => by
    simp only [residueChoice, List.mem_append, List.mem_flatMap] at given
    refine ⟨sites_of_residue startEnds places placement chosen later
        (fun _ _ _ occurs => wrap _ _ _ _ (.head _) occurs) placedIn
        (fun obligation member => given obligation (.inl (.inl member))),
      fun previous member => holds_of_unlessChecked
        (obligation := .excludes placement labeled previous chosen later)
        (excludes_of_settled startEnds places (PlacedIn.append (fun _ _ inside =>
          let ⟨placed, occurs⟩ := OccursIn.of_items (placement := placement) chosen inside
          ⟨placed, wrap _ _ _ _ (.head _) occurs⟩) placedIn))
        (fun obligation listed => given obligation (.inl (.inr ⟨previous, member, listed⟩))),
      sitesChoice_of_residue startEnds places placement labeled _ alternatives later
        (fun _ _ _ _ member occurs => wrap _ _ _ _ (.tail _ member) occurs) placedIn
        (fun obligation member => given obligation (.inr member))⟩

end

end Checks

/-- A nonterminal's obligations at its alternatives that are no PEG
point, where everything the check leaves of them holds. -/
theorem nodeSites_of_residue {dialect : Dialect} {tokens : Array GrammarToken}
    {start owner : Nonterminal} (startEnds : (relationFollow dialect start).has 53 = true)
    (given : ∀ obligation ∈ nodeResidue dialect owner,
      obligation.Holds dialect tokens start owner) :
    NodeSites dialect tokens (Follows dialect start) owner := by
  intro alternative expression found notPoint
  have inside := (List.getElem?_eq_some_iff.mp found).1
  have atIndex : ∀ obligation, obligation ∈ residue dialect owner Placement.entry expression [] ++
      (List.range alternative).flatMap (fun earlier =>
        match (grammarTable dialect owner).alternativesOf.1[earlier]? with
        | some earlierExpression =>
          unlessChecked (excludesSettled dialect owner Placement.entry
              (grammarTable dialect owner).alternativesOf.2 earlierExpression expression [])
            (.excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
              earlierExpression
              expression [])
        | none => []) → obligation.Holds dialect tokens start owner := by
    intro obligation member
    apply given
    unfold nodeResidue
    simp only [List.mem_flatMap, List.mem_range]
    refine ⟨alternative, inside, ?_⟩
    rw [notPoint, found]
    exact member
  have places := placesFollowed_of_plain (start := start) found notPoint
  have nothingAfter : PlacedIn expression [] := fun _ _ member => by
    simp [occurrencesInItems] at member
  refine ⟨sites_of_residue startEnds places Placement.entry expression []
    (fun _ _ _ occurs => occurs) nothingAfter
    (fun obligation member => atIndex obligation (List.mem_append_left _ member)), ?_⟩
  intro earlier earlierExpression before earlierFound
  refine holds_of_unlessChecked
    (obligation := .excludes Placement.entry (grammarTable dialect owner).alternativesOf.2
      earlierExpression expression [])
    (excludes_of_settled startEnds places (PlacedIn.append (fun _ _ inside =>
      OccursIn.of_items (placement := Placement.entry) expression inside) nothingAfter))
    (fun obligation member => atIndex obligation ?_)
  refine List.mem_append_right _ (List.mem_flatMap.mpr ⟨earlier, List.mem_range.mpr before, ?_⟩)
  rw [earlierFound]
  exact member

/-- The kernel's check that the checks settle every obligation: no
nonterminal's alternatives that are no PEG point leave one, in either
dialect. -/
theorem nodeResidue_empty_check (dialect : Dialect) :
    (allNonterminals.all fun owner => (nodeResidue dialect owner).isEmpty) = true := by
  -- a quarter of the nonterminals at a time, each its own evaluation:
  -- the kernel keeps what one evaluation computes until it ends, so
  -- that all of them at once would take gigabytes
  cases dialect <;>
  · rw [← List.take_append_drop 22 allNonterminals, List.all_append, Bool.and_eq_true]
    refine ⟨by decide +kernel, ?_⟩
    rw [← List.take_append_drop 22 (List.drop 22 allNonterminals), List.all_append,
      Bool.and_eq_true]
    refine ⟨by decide +kernel, ?_⟩
    rw [← List.take_append_drop 22 (List.drop 22 (List.drop 22 allNonterminals)),
      List.all_append, Bool.and_eq_true]
    exact ⟨by decide +kernel, by decide +kernel⟩

/-- Every nonterminal's obligations the checks settle. -/
theorem nodeResidue_empty (dialect : Dialect) (owner : Nonterminal) :
    nodeResidue dialect owner = [] := by
  have atOwner := List.all_eq_true.mp (nodeResidue_empty_check dialect) owner
    (List.mem_of_getElem? (allNonterminals_index owner))
  simpa using atOwner

/-! ## Strong completeness from the PEG points -/

/-- The obligations at every alternative that is no PEG point, under
the follow `Follows` from a start symbol whose follow holds the end of
input: the checks settle every one (`nodeResidue_empty`). -/
theorem nodeSites_of_start {dialect : Dialect} {tokens : Array GrammarToken}
    {start : Nonterminal} (startEnds : (relationFollow dialect start).has 53 = true) :
    ∀ owner, NodeSites dialect tokens (Follows dialect start) owner :=
  fun _ => nodeSites_of_residue startEnds (fun obligation member => by
    rw [nodeResidue_empty] at member
    cases member)

/-- The obligations strong completeness needs, under the follow
`Follows` from a start symbol whose follow holds the end of input, from
completeness at every PEG point (`nodeSites_of_start`). -/
theorem completenessObligations_of_points {dialect : Dialect} {tokens : Array GrammarToken}
    {start : Nonterminal} (startEnds : (relationFollow dialect start).has 53 = true)
    (points : ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
      PointComplete dialect tokens (Follows dialect start) nonterminal alternative) :
    CompletenessObligations dialect tokens (Follows dialect start) :=
  ⟨nodeSites_of_start startEnds, points⟩

/-- Strong completeness of a start symbol's run, given completeness at
every PEG point: where the start symbol derives the tokens up to their
end-of-input token, as a tree that stands at depth 0 and nests within
the limit, `parseNonterminal` reads them with it. -/
-- spec: syntax.peg
theorem parseNonterminal_complete_of_points {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree} {last : GrammarToken}
    (startSymbol : isStartSymbol start = true)
    (points : ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
      PointComplete dialect tokens.toArray
        (Follows dialect start) nonterminal alternative)
    (isEnd : last.kind = .endOfInput)
    (derived : Derives dialect start tokens [last] tree)
    (placedTree : Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree)
    (shallow : nestingDepth tree ≤ nestingLimit) :
    parseNonterminal dialect start tokens = .success tree [last] :=
  parseNonterminal_complete_of
    (completenessObligations_of_points (relationFollow_start_ends startSymbol)
      points)
    (.atEnd isEnd) derived placedTree shallow

end FormalModel.Grammar
