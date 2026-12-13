import FormalModel.Grammar.Soundness

/-!
# The reference parser's completeness, reduced to its choice points

Strong completeness (`docs/design/formal-model.md`, "What
`parse_complete` still needs"): where the relation derives a nonterminal
from a position, nesting within the limit and standing where it is
entered as a valid tree's subtree does (`Stands`: placed there, decision
39, and breaking no condition by a node of its own), and what follows
the derivation is a continuation its callers allow, the PEG answers the
same tree and leaves the same input. This module proves it by induction on
the tree, from obligations stated at the PEG's choice points, one for
each place where the PEG decides by its order, its greed or a predicate
what the relation leaves open:

- at a choice, every earlier alternative answers a plain failure where
  a later one derives (or, in a labeled choice, no success);
- at a repetition's end and at an optional part left out, the
  expression fails where the rest of the alternative goes on;
- a predicate `!x` fails, and `&x` succeeds, where the rest goes on;
- a nonterminal called inside an alternative is followed by an input
  its own follow allows;
- at a PEG point, where the relation states the PEG's decision as a
  premise of its own, the node reads what the alternative derives
  (`PointComplete`).

The obligations name what follows by the relation itself: the items
after the place in the alternative, derived from there, and the follow
the alternative's own nonterminal is given (`Follow`), so that each is
a statement about one part's evaluation at an input the relation fixes,
never about the run around it, and each only at depths within the
limit, where the induction asks it. At every alternative that is no PEG
point the nesting limit is not among them: a tree that nests within the
limit enters every level the PEG enters below the limit, by the shapes
the kernel checked (`grammarTable_nestingShapes`), which is the nesting
throw's completeness half, obligation (d); at a PEG point it is part of
`PointComplete`.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The relation's items, appended and split -/

section Items

variable {dialect : Dialect}

theorem DerivationForest.append_assoc :
    (first second third : DerivationForest) →
      (first.append second).append third = first.append (second.append third)
  | .nil, _, _ => rfl
  | .cons head tail, second, third => by
    simp only [DerivationForest.append, DerivationForest.append_assoc tail second third]

/-- Two derivations of item lists, one after the other, derive the two
lists one after the other. -/
theorem DerivesItems.append {first second : List Item} {input middle rest : List GrammarToken}
    {firstChildren secondChildren : DerivationForest}
    (initial : DerivesItems dialect first input middle firstChildren)
    (final : DerivesItems dialect second middle rest secondChildren) :
    DerivesItems dialect (first ++ second) input rest
      (firstChildren.append secondChildren) :=
  match initial with
  | .done => final
  | .terminal matched later => .terminal matched (DerivesItems.append later final)
  | .symbol derives later => .symbol derives (DerivesItems.append later final)
  | .optionalPresent present later => by
    rw [DerivationForest.append_assoc]
    exact .optionalPresent present (DerivesItems.append later final)
  | .optionalAbsent later => .optionalAbsent (DerivesItems.append later final)
  | .manyMore again => by
    refine .manyMore ?_
    have whole := DerivesItems.append again final
    simpa only [List.append_assoc, List.cons_append, List.append_eq] using whole
  | .manyDone later => .manyDone (DerivesItems.append later final)
  | .choiceFirst chosen => by
    refine .choiceFirst ?_
    have whole := DerivesItems.append chosen final
    simpa only [List.append_assoc, List.append_eq] using whole
  | .choiceLater chosen => .choiceLater (DerivesItems.append chosen final)
  | .touching joined later => by
    refine .touching joined ?_
    have whole := DerivesItems.append later final
    simpa only [List.append_assoc, List.append_eq] using whole
  | .followedBy ahead later => .followedBy ahead (DerivesItems.append later final)
termination_by structural initial

/-- A derivation of two item lists one after the other splits where the
first ends: a derivation of each, the children the two forests one
after the other. -/
theorem DerivesItems.split : {items : List Item} → {input rest : List GrammarToken} →
    {children : DerivationForest} → DerivesItems dialect items input rest children →
      ∀ (first second : List Item), items = first ++ second →
        ∃ middle firstChildren secondChildren,
          DerivesItems dialect first input middle firstChildren ∧
            DerivesItems dialect second middle rest secondChildren ∧
              children = firstChildren.append secondChildren
  | _, input, _, children, derivation, [], _, shape => by
    subst shape
    exact ⟨input, .nil, children, .done, derivation, rfl⟩
  | _, _, _, _, .done, _ :: _, _, shape => by cases shape
  | _, _, _, _, .terminal (token := token) matched later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, .cons (.leaf token) firstChildren, secondChildren,
      .terminal matched initial, final, rfl⟩
  | _, _, _, _, .symbol (tree := tree) derives later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, .cons tree firstChildren, secondChildren, .symbol derives initial, final,
      rfl⟩
  | _, _, _, _, .optionalPresent (innerChildren := innerChildren) present later, _ :: tail,
      second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, innerChildren.append firstChildren, secondChildren,
      .optionalPresent present initial, final, (DerivationForest.append_assoc _ _ _).symm⟩
  | _, _, _, _, .optionalAbsent later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, firstChildren, secondChildren, .optionalAbsent initial, final, rfl⟩
  | _, _, _, _, .manyMore (inner := inner) again, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split again (inner ++ .many inner :: tail) second
        (by rw [tailIs]; simp)
    exact ⟨middle, firstChildren, secondChildren, .manyMore initial, final, rfl⟩
  | _, _, _, _, .manyDone later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, firstChildren, secondChildren, .manyDone initial, final, rfl⟩
  | _, _, _, _, .choiceFirst (first := chosenItems) chosen, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split chosen (chosenItems ++ tail) second (by rw [tailIs]; simp)
    exact ⟨middle, firstChildren, secondChildren, .choiceFirst initial, final, rfl⟩
  | _, _, _, _, .choiceLater (others := others) chosen, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split chosen (.choice others :: tail) second (by rw [tailIs]; simp)
    exact ⟨middle, firstChildren, secondChildren, .choiceLater initial, final, rfl⟩
  | _, _, _, _, .touching (inner := inner) joined later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later (inner ++ tail) second (by rw [tailIs]; simp)
    exact ⟨middle, firstChildren, secondChildren, .touching joined initial, final, rfl⟩
  | _, _, _, _, .followedBy ahead later, _ :: tail, second, shape => by
    obtain ⟨rfl, tailIs⟩ := List.cons.inj shape
    obtain ⟨middle, firstChildren, secondChildren, initial, final, rfl⟩ :=
      DerivesItems.split later tail second tailIs
    exact ⟨middle, firstChildren, secondChildren, .followedBy ahead initial, final, rfl⟩
termination_by structural _ _ _ _ derivation => derivation

end Items

/-! ## Reading a terminal, as the PEG reads it -/

section Reading

variable {tokens : Array GrammarToken}

/-- A terminal the relation matches on the input at a position is one
the PEG reads there: a token is read whole or split, never both, since
a split takes a binary selector or a `||` and the whole reading a `>`
or a `|`. -/
theorem matches_readAt {terminal : Terminal} {position : Position}
    {after : List GrammarToken} {token : GrammarToken}
    (matched : Matches terminal (position.input tokens) after token) :
    ∃ rest, readAt tokens terminal position = some (token, rest) ∧ rest.input tokens = after := by
  unfold readAt
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found] at matched
    cases matched
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found] at matched
    cases matched with
    | whole accepted => exact ⟨later, by simp [accepted], rfl⟩
    | closingAngleSplit split =>
      have shape := splitClosingAngle_covers split
      have notAccepted : Terminal.accepts .closingAngle first = false := by
        simp [Terminal.accepts, shape.1]
      rename_i more
      refine ⟨⟨more ++ later.pieces, later.index⟩, ?_, by simp [Position.input]⟩
      simp [notAccepted, Terminal.split, split]
    | expectedBarSplit split =>
      have shape := splitDoubleBar_covers split
      have notAccepted : Terminal.accepts .expectedBar first = false := by
        simp [Terminal.accepts, shape.1]
      rename_i more
      refine ⟨⟨more ++ later.pieces, later.index⟩, ?_, by simp [Position.input]⟩
      simp [notAccepted, Terminal.split, split]

/-- The relation's join is the PEG's. -/
theorem joined_beginsTouching {position : Position}
    (joined : beginsJoined (position.input tokens) = true) : beginsTouching tokens position = true := by
  unfold beginsTouching
  cases found : position.next tokens with
  | none =>
    rw [Position.next_none found] at joined
    cases joined
  | some next =>
    obtain ⟨first, later⟩ := next
    rw [Position.next_input found] at joined
    exact joined

end Reading

/-! ## A derivation through an alternative is one of its erased items -/

set_option maxHeartbeats 4000000 in
/-- The converse of `derives_of_items`: a derivation through an
alternative that is no PEG point derives that alternative's erased
items, with the node's children. -/
theorem items_of_derives {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative : Nat} {input rest : List GrammarToken} {children : DerivationForest}
    (derived : Derives dialect nonterminal input rest (.node nonterminal alternative children))
    (plain : pegPoint nonterminal alternative = false) :
    ∃ expression,
      (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression ∧
        DerivesItems dialect expression.items input rest children := by
  cases derived <;> simp only [pegPoint, Bool.true_eq_false] at plain <;>
    first
      | exact ⟨_, rfl, by assumption⟩
      | skip
  case statementsNone => exact ⟨_, rfl, .done⟩
  case sendExpressionPrimary items =>
    refine ⟨_, rfl, ?_⟩
    cases items with
    | symbol derives later =>
      refine .symbol derives ?_
      cases later with
      | optionalPresent present final =>
        cases final
        rw [DerivationForest.append_nil]
        refine .choiceFirst ?_
        simpa [PegExpression.items, PegExpression.itemsOfSequence] using present
      | optionalAbsent final =>
        cases final
        exact .choiceLater (.choiceFirst .done)

/-! ## The obligations at the choice points -/

/-- What each nonterminal may leave, by the depth it is entered at: the
inputs its callers go on from. -/
abbrev Follow := Nonterminal → Nat → List GrammarToken → Prop

/-- Where a part of an alternative runs, against the depth the
alternative's nonterminal was entered at: `levels` levels deeper, or,
`atLeast`, at least that deep, where a part before it may have opened
levels its reading does not close -- the setter keywords before an
expression's send. -/
structure Placement where
  levels : Nat
  atLeast : Bool
  deriving DecidableEq, Repr

/-- The placement of an alternative itself. -/
def Placement.entry : Placement := ⟨0, false⟩

/-- Whether a part so placed, in an alternative entered at
`ownerDepth`, runs at `depth`. -/
def Placement.Allows (placement : Placement) (ownerDepth depth : Nat) : Prop :=
  if placement.atLeast then ownerDepth + placement.levels ≤ depth
  else depth = ownerDepth + placement.levels

/-- Inside one more level. -/
def Placement.deeper (placement : Placement) : Placement :=
  ⟨placement.levels + 1, placement.atLeast⟩

mutual

/-- Whether an expression surely leaves the depth it was entered at: a
flat one, a level, which closes what it opens, and an expression of
those alone; only a part that opens a level and leaves it open
(`opensLevel`) does not. -/
def PegExpression.keepsDepth : PegExpression → Bool
  | .sequence parts => PegExpression.allKeepDepth parts
  | .choice alternatives => PegExpression.allKeepDepth alternatives
  | .labeledChoice alternatives => PegExpression.allKeepDepth alternatives
  | .star inner => inner.keepsDepth
  | .plus inner => inner.keepsDepth
  | .optional inner => inner.keepsDepth
  | .throwing inner _ => inner.keepsDepth
  | .touching inner => inner.keepsDepth
  | .opensLevel _ => false
  | _ => true

/-- Whether every expression of a list surely leaves the depth it was
entered at. -/
def PegExpression.allKeepDepth : List PegExpression → Bool
  | [] => true
  | part :: later => part.keepsDepth && PegExpression.allKeepDepth later

end

/-- After `part`: as deep, where `part` surely leaves the depth it was
entered at -- a flat part or a level --, and otherwise at least as
deep. -/
def Placement.after (placement : Placement) (part : PegExpression) : Placement :=
  if part.keepsDepth then placement else ⟨placement.levels, true⟩

theorem Placement.entry_allows (depth : Nat) : Placement.entry.Allows depth depth := by
  simp [Placement.entry, Placement.Allows]

theorem Placement.Allows.le {placement : Placement} {ownerDepth depth : Nat}
    (allows : placement.Allows ownerDepth depth) : ownerDepth ≤ depth := by
  unfold Placement.Allows at allows
  split at allows <;> omega

theorem Placement.Allows.deeper {placement : Placement} {ownerDepth depth : Nat}
    (allows : placement.Allows ownerDepth depth) : placement.deeper.Allows ownerDepth (depth + 1)
      := by
  unfold Placement.Allows at allows
  unfold Placement.Allows Placement.deeper
  split at allows <;> simp_all <;> omega

theorem Placement.Allows.after {placement : Placement} {ownerDepth depth : Nat}
    (part : PegExpression) (allows : placement.Allows ownerDepth depth) :
    (placement.after part).Allows ownerDepth depth := by
  unfold Placement.after
  split
  · exact allows
  · unfold Placement.Allows at allows ⊢
    split at allows <;> simp_all <;> omega

mutual

theorem PegExpression.keepsDepth_of_flat : (part : PegExpression) → part.flat = true →
    part.keepsDepth = true
  | .terminal _, _ | .nonterminal _, _ | .notFollowedBy _, _ | .followedBy _, _
  | .level _, _ => rfl
  | .sequence parts, flat | .choice parts, flat | .labeledChoice parts, flat =>
    PegExpression.allKeepDepth_of_flatAll parts flat
  | .star inner, flat | .plus inner, flat | .optional inner, flat | .throwing inner _, flat
  | .touching inner, flat => PegExpression.keepsDepth_of_flat inner flat
  | .opensLevel _, flat => by cases flat

theorem PegExpression.allKeepDepth_of_flatAll : (parts : List PegExpression) →
    PegExpression.flatAll parts = true → PegExpression.allKeepDepth parts = true
  | [], _ => rfl
  | part :: later, flat => by
    simp only [PegExpression.flatAll, Bool.and_eq_true] at flat
    simp only [PegExpression.allKeepDepth, PegExpression.keepsDepth_of_flat part flat.1,
      PegExpression.allKeepDepth_of_flatAll later flat.2, Bool.and_self]

end

theorem Placement.after_flat {placement : Placement} {part : PegExpression}
    (flat : part.flat = true) : placement.after part = placement := by
  simp [Placement.after, PegExpression.keepsDepth_of_flat part flat]

theorem Placement.Allows.loose {placement : Placement} {ownerDepth depth : Nat}
    (allows : placement.Allows ownerDepth depth) :
    (⟨placement.levels, true⟩ : Placement).Allows ownerDepth depth := by
  unfold Placement.Allows at allows ⊢
  split at allows <;> simp_all <;> omega

/-- Children that nest within the limit from one depth do from a
shallower one. -/
theorem ShallowAt.mono {shallower depth : Nat} {children : List DerivationTree}
    (below : shallower ≤ depth) (shallow : ShallowAt depth children) :
    ShallowAt shallower children := fun child member => by
  have := shallow child member
  omega

/-- How an alternative that is not taken answers: in a plain choice a
plain failure, in a labeled one anything but a success. -/
def Declines (labeled : Bool) (result : Result) : Prop :=
  match labeled with
  | false => result = .failure
  | true => result.failed ≠ none

/-- The readings the negative premises of a valid tree of `tokens`
consult: one level above the tokens' weight, as `Valid` places the
tree. -/
def validReadings (tokens : Array GrammarToken) : Readings :=
  readingsBelow (inputWeight tokens.toList + 1)

/-- What a valid tree gives of each of its subtrees, standing at
`depth` on `input`: the subtree is placed there (`Placed`, decision 39)
and breaks no condition by a node of its own. -/
def Stands (readings : Readings) (dialect : Dialect) (depth : Nat) (input : List GrammarToken)
    (tree : DerivationTree) : Prop :=
  Placed readings dialect depth input tree ∧ tree.unrefusedNodes = true

/-- Children read one after another from `input`, each standing at
`depth` on what the terminals of those before it leave:
`ChildrenLaid`'s walk, every child beside the levels. -/
abbrev ChildrenStand (tokens : Array GrammarToken) (dialect : Dialect) (depth : Nat)
    (input : List GrammarToken) (children : List DerivationTree) : Prop :=
  ChildrenLaid (Stands (validReadings tokens) dialect) depth depth 0 input children

/-- The depth an alternative of a choice entered at `depth` reads its
children at: one level deeper where it wraps them in a level
(`PegExpression.wrapped`), as a production's alternative may, and
`depth` otherwise. -/
def PegExpression.childDepth (expression : PegExpression) (depth : Nat) : Nat :=
  if expression.wrapped then depth + 1 else depth

/-- What the induction gives for the nonterminals a reading calls, below
the measure `(weight, size)` taken lexicographically: where the relation
derives one from an input lighter than `weight`, or from one no heavier
with a tree weighing less than `size`, the input it leaves allowed by its
follow, the tree nesting within the limit from where it is entered and
standing there as a valid tree's subtree does (`Stands`), the PEG reads
the same tree and leaves the same input. A node's children are below its
own measure, and so is every derivation from an input lighter than the
node's. An obligation is asked at every measure its place's input is no
heavier than, so that all it may rely on is completeness from inputs
strictly lighter than its place's -- what follows the place's first
token, never what begins at the place itself -- and, for an exclusion,
the chosen derivation's children. -/
def CallsComplete (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
    (dialect : Dialect) (follow : Follow) (weight size : Nat) : Prop :=
  ∀ nonterminal input rest tree position depth,
    (inputWeight input < weight ∨ inputWeight input ≤ weight ∧ tree.walkWeight < size) →
      Derives dialect nonterminal input rest tree →
        follow nonterminal depth rest → depth + nestingDepth tree ≤ nestingLimit →
          Stands (validReadings tokens) dialect depth input tree →
          position.input tokens = input →
            ∃ restPosition, EvaluatesNode table tokens nonterminal position depth
              (.success tree restPosition) ∧ restPosition.input tokens = rest

section Obligations

variable (table : Nonterminal → PegExpression) (tokens : Array GrammarToken)
  (dialect : Dialect) (follow : Follow) (owner : Nonterminal)

/-- The rest of an alternative of `owner`, entered at `ownerDepth`,
`later`, derives from `middle` on, nesting within the limit from there,
and leaves an input `owner`'s follow allows at that depth. The children
are asked to nest within the limit from the alternative's own depth,
the shallowest any of them runs at, which is all a reading has of every
part after a place. -/
def Continued (later : List Item) (middle : List GrammarToken) (ownerDepth : Nat) : Prop :=
  ∃ rest children, DerivesItems dialect later middle rest children ∧
    ShallowAt ownerDepth children.toList ∧ follow owner ownerDepth rest

/-- `expression`, placed by `placement`, fails where the rest of the
alternative goes on: a repetition ends there, an optional part is left
out, a `!` passes. Each obligation is asked under the induction's
hypothesis at every measure its input is no heavier than
(`CallsComplete`), so that it may rely on completeness from inputs
strictly lighter than its place's -- a whole type argument list a
unary message reads after its name before it fails. -/
def FailsBefore (placement : Placement) (expression : PegExpression) (later : List Item) : Prop :=
  ∀ weight size, CallsComplete table tokens dialect follow weight size →
  ∀ middle position ownerDepth depth, inputWeight middle ≤ weight →
    placement.Allows ownerDepth depth → depth ≤ nestingLimit →
    Continued dialect follow owner later middle ownerDepth →
      position.input tokens = middle → Evaluates table tokens expression position depth .failure

/-- `expression`, placed by `placement`, succeeds where the rest of the
alternative goes on: a `&` passes. -/
def SucceedsBefore (placement : Placement) (expression : PegExpression) (later : List Item) :
    Prop :=
  ∀ weight size, CallsComplete table tokens dialect follow weight size →
  ∀ middle position ownerDepth depth, inputWeight middle ≤ weight →
    placement.Allows ownerDepth depth → depth ≤ nestingLimit →
    Continued dialect follow owner later middle ownerDepth →
      position.input tokens = middle →
        ∃ children rest newDepth,
          Evaluates table tokens expression position depth (.success children rest newDepth)

/-- An earlier alternative of a choice placed by `placement` declines
where a later one, `chosen`, derives, nesting within the limit from
where it runs, its children standing where it reads them
(`PegExpression.childDepth`), and the PEG reads it so; the chosen
derivation's children are below the hypothesis's measure. -/
def Excludes (placement : Placement) (labeled : Bool) (earlier chosen : PegExpression)
    (later : List Item) : Prop :=
  ∀ weight size, CallsComplete table tokens dialect follow weight size →
  ∀ input middle children position ownerDepth depth rest newDepth, inputWeight input ≤ weight →
    placement.Allows ownerDepth depth → depth ≤ nestingLimit →
      DerivesItems dialect chosen.items input middle children →
        (∀ child ∈ children.toList, child.walkWeight < size) →
        ShallowAt depth children.toList →
        ChildrenStand tokens dialect (chosen.childDepth depth) input children.toList →
          Continued dialect follow owner later middle ownerDepth →
            position.input tokens = input →
              Evaluates table tokens chosen position depth
                (.success children.toList.reverse rest newDepth) →
                rest.input tokens = middle →
                  ∃ result, Evaluates table tokens earlier position depth result ∧
                    Declines labeled result

mutual

/-- The obligations of an expression standing in an alternative of
`owner`, placed by `placement`, the items `later` after it. -/
def Sites (placement : Placement) : PegExpression → List Item → Prop
  | .terminal _, _ => True
  | .nonterminal called, later =>
    ∀ middle ownerDepth depth, placement.Allows ownerDepth depth →
      Continued dialect follow owner later middle ownerDepth → follow called depth middle
  | .sequence parts, later => SitesSequence placement parts later
  | .choice alternatives, later => SitesChoice placement false [] alternatives later
  | .labeledChoice alternatives, later => SitesChoice placement true [] alternatives later
  | .star inner, later =>
    Sites (placement.after inner) inner (.many inner.items :: later) ∧
      FailsBefore table tokens dialect follow owner (placement.after inner) inner later
  | .plus inner, later =>
    Sites (placement.after inner) inner (.many inner.items :: later) ∧
      FailsBefore table tokens dialect follow owner (placement.after inner) inner later
  | .optional inner, later =>
    Sites placement inner later ∧
      FailsBefore table tokens dialect follow owner placement inner later
  | .notFollowedBy inner, later =>
    FailsBefore table tokens dialect follow owner placement inner later
  | .followedBy inner, later =>
    SucceedsBefore table tokens dialect follow owner placement inner later
  | .throwing inner _, later => Sites placement inner later
  | .touching inner, later => Sites placement inner later
  | .level inner, later => Sites placement.deeper inner later
  | .opensLevel inner, later => Sites placement inner later

/-- A sequence's parts' obligations, each with the parts after it, a
part after one that is not flat placed at least as deep. -/
def SitesSequence (placement : Placement) : List PegExpression → List Item → Prop
  | [], _ => True
  | part :: parts, later =>
    Sites placement part (PegExpression.itemsOfSequence parts ++ later) ∧
      SitesSequence (placement.after part) parts later

/-- A choice's alternatives' obligations, each excluded by every one
before it, `earlier`. -/
def SitesChoice (placement : Placement) (labeled : Bool) :
    List PegExpression → List PegExpression → List Item → Prop
  | _, [], _ => True
  | earlier, alternative :: alternatives, later =>
    Sites placement alternative later ∧
      (∀ previous ∈ earlier,
        Excludes table tokens dialect follow owner placement labeled previous alternative
          later) ∧
      SitesChoice placement labeled (earlier ++ [alternative]) alternatives later

end

end Obligations

/-! ## Where the children stand

The placement a valid tree gives, handed down the reading: a node's
children laid inside its levels or beside them (`Stands.children`), as
`calls_kept` lays a run's children, and a forest's split where its
items' derivation splits. -/

section Standing

variable {fact : Nat → List GrammarToken → DerivationTree → Prop}

/-- Children laid one after another split where the terminals of the
first part end, the count inside the levels running on into the
second. -/
theorem ChildrenLaid.split {insideDepth outsideDepth : Nat} :
    (first : DerivationForest) → {second : List DerivationTree} → {inside : Nat} →
      {input middle : List GrammarToken} → consumeAll input first.frontier = some middle →
      ChildrenLaid fact insideDepth outsideDepth inside input (first.toList ++ second) →
      ChildrenLaid fact insideDepth outsideDepth inside input first.toList ∧
        ChildrenLaid fact insideDepth outsideDepth (inside - first.toList.length) middle second
  | .nil, _, _, _, _, consumed, laid => by
    simp only [DerivationForest.frontier, consumeAll, Option.some.injEq] at consumed
    subst consumed
    exact ⟨trivial, by simpa [DerivationForest.toList] using laid⟩
  | .cons head tail, second, inside, input, middle, consumed, laid => by
    simp only [DerivationForest.toList, List.cons_append, ChildrenLaid] at laid
    obtain ⟨holds, after, headConsumed, laid⟩ := laid
    simp only [DerivationForest.frontier, consumeAll_append, headConsumed, Option.bind_some]
      at consumed
    obtain ⟨tailLaid, secondLaid⟩ := ChildrenLaid.split tail consumed laid
    refine ⟨⟨holds, after, headConsumed, tailLaid⟩, ?_⟩
    have counted : inside - 1 - tail.toList.length = inside - (tail.toList.length + 1) := by
      omega
    simpa only [DerivationForest.toList, List.length_cons, counted] using secondLaid

/-- Children laid at one depth inside and beside the levels stand at
it, whatever the count inside. -/
theorem ChildrenLaid.beside {depth : Nat} :
    (inside : Nat) → (input : List GrammarToken) → (children : List DerivationTree) →
      ChildrenLaid fact depth depth inside input children →
      ChildrenLaid fact depth depth 0 input children
  | _, _, [], _ => trivial
  | inside, _, _ :: tail, ⟨holds, after, consumed, laid⟩ =>
    ⟨by simpa using holds, after, consumed, ChildrenLaid.beside (inside - 1) after tail laid⟩

/-- Children laid beside the levels stand at the depth beside them. -/
theorem ChildrenLaid.outside {insideDepth outsideDepth : Nat} :
    (input : List GrammarToken) → (children : List DerivationTree) →
      ChildrenLaid fact insideDepth outsideDepth 0 input children →
      ChildrenLaid fact outsideDepth outsideDepth 0 input children
  | _, [], _ => trivial
  | _, _ :: tail, ⟨holds, after, consumed, laid⟩ =>
    ⟨holds, after, consumed, ChildrenLaid.outside after tail laid⟩

/-- Children laid inside the levels, every one of them, stand at the
depth inside them. -/
theorem ChildrenLaid.inside_all {insideDepth outsideDepth : Nat} :
    (inside : Nat) → (input : List GrammarToken) → (children : List DerivationTree) →
      children.length ≤ inside →
      ChildrenLaid fact insideDepth outsideDepth inside input children →
      ChildrenLaid fact insideDepth insideDepth 0 input children
  | _, _, [], _, _ => trivial
  | inside, _, _ :: tail, long, ⟨holds, after, consumed, laid⟩ => by
    have positive : inside ≠ 0 := by simp at long; omega
    refine ⟨by simpa [positive] using holds, after, consumed, ?_⟩
    exact ChildrenLaid.inside_all (inside - 1) after tail (by simp at long; omega) laid

/-- The first of children laid beside the levels stands there. -/
theorem ChildrenLaid.first {depth : Nat} {input : List GrammarToken} {head : DerivationTree}
    {tail : List DerivationTree} (laid : ChildrenLaid fact depth depth 0 input (head :: tail)) :
    fact depth input head := by
  simpa using laid.1

/-- A placed forest that breaks no condition stands, child by child. -/
theorem ChildrenLaid.of_placed {readings : Readings} {dialect : Dialect}
    {insideDepth outsideDepth : Nat} :
    (children : DerivationForest) → (inside : Nat) → (input : List GrammarToken) →
      PlacedChildren readings dialect insideDepth outsideDepth inside input children →
      children.unrefusedNodes = true →
      ChildrenLaid (Stands readings dialect) insideDepth outsideDepth inside input children.toList
  | .nil, _, _, _, _ => trivial
  | .cons _ tail, inside, _, ⟨placed, after, consumed, laid⟩, unrefused => by
    simp only [DerivationForest.unrefusedNodes, Bool.and_eq_true] at unrefused
    exact ⟨⟨placed, unrefused.1⟩, after, consumed,
      ChildrenLaid.of_placed tail (inside - 1) after laid unrefused.2⟩

/-- A node standing at `depth` on `input`: its children stand inside
its levels or beside them, each on what those before it leave, as
`Placed` lays them. -/
theorem Stands.children {readings : Readings} {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative depth : Nat} {input : List GrammarToken} {children : DerivationForest}
    (standing : Stands readings dialect depth input (.node nonterminal alternative children)) :
    ChildrenLaid (Stands readings dialect) (depth + nestingWeight nonterminal alternative children)
      depth (insideCount nonterminal alternative children.toList) input children.toList := by
  obtain ⟨⟨_, placed⟩, unrefused⟩ := standing
  simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true] at unrefused
  exact ChildrenLaid.of_placed children _ input placed unrefused.2

/-- A node that opens no level: its children stand at its depth. -/
theorem Stands.flat_children {tokens : Array GrammarToken} {dialect : Dialect}
    {nonterminal : Nonterminal} {alternative depth : Nat} {input : List GrammarToken}
    {children : DerivationForest}
    (standing : Stands (validReadings tokens) dialect depth input
      (.node nonterminal alternative children))
    (opensNone : nestingWeight nonterminal alternative children = 0) :
    ChildrenStand tokens dialect depth input children.toList := by
  have laid := Stands.children standing
  rw [opensNone, Nat.add_zero] at laid
  exact ChildrenLaid.beside _ _ _ laid

/-- A node standing somewhere breaks no condition by itself. -/
theorem Stands.local {readings : Readings} {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative depth : Nat} {input : List GrammarToken} {children : DerivationForest}
    (standing : Stands readings dialect depth input (.node nonterminal alternative children)) :
    (localRefusals nonterminal alternative children).isEmpty = true := by
  have unrefused := standing.2
  simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true] at unrefused
  exact unrefused.1

/-- A node that is no outer send and opens one level around its
children: they stand one level deeper. -/
theorem Stands.wrapped_children {tokens : Array GrammarToken} {dialect : Dialect}
    {nonterminal : Nonterminal} {alternative depth : Nat} {input : List GrammarToken}
    {children : DerivationForest}
    (standing : Stands (validReadings tokens) dialect depth input
      (.node nonterminal alternative children))
    (notOuter : nonterminal ≠ .outerSend)
    (opened : nestingWeight nonterminal alternative children = 1) :
    ChildrenStand tokens dialect (depth + 1) input children.toList := by
  have laid := Stands.children standing
  have counted : insideCount nonterminal alternative children.toList = children.toList.length := by
    cases nonterminal <;> simp_all [insideCount]
  rw [opened, counted] at laid
  exact ChildrenLaid.inside_all _ _ _ (Nat.le_refl _) laid

/-- Children standing one after another split where their items'
derivation splits. -/
theorem ChildrenStand.split {tokens : Array GrammarToken} {dialect : Dialect} {depth : Nat}
    {items : List Item} {first : DerivationForest} {second : List DerivationTree}
    {input middle : List GrammarToken} (derived : DerivesItems dialect items input middle first)
    (standing : ChildrenStand tokens dialect depth input (first.toList ++ second)) :
    ChildrenStand tokens dialect depth input first.toList ∧
      ChildrenStand tokens dialect depth middle second := by
  have parts := ChildrenLaid.split first (DerivesItems.consumes derived) standing
  simpa only [Nat.zero_sub] using parts

/-- A flat expression wraps nothing in a level. -/
theorem PegExpression.wrapped_of_flat {expression : PegExpression} (flat : expression.flat = true) :
    expression.wrapped = false := by
  unfold PegExpression.wrapped
  split <;> simp_all [PegExpression.flat, PegExpression.flatAll]

/-- A flat alternative reads its children where the choice runs. -/
theorem PegExpression.childDepth_of_flat {expression : PegExpression} (depth : Nat)
    (flat : expression.flat = true) : expression.childDepth depth = depth := by
  simp [PegExpression.childDepth, PegExpression.wrapped_of_flat flat]

/-- A node through an alternative of the book's PEG that is neither an
expression's nor an outer send's: its children stand where the
alternative reads them, by the shape the kernel checked
(`grammarTable_nestingShape`). -/
theorem Stands.alternative_children {tokens : Array GrammarToken} {dialect : Dialect}
    {nonterminal : Nonterminal} {alternative depth : Nat} {expression : PegExpression}
    {input : List GrammarToken} {children : DerivationForest}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (notExpression : nonterminal ≠ .expression) (notOuter : nonterminal ≠ .outerSend)
    (standing : Stands (validReadings tokens) dialect depth input
      (.node nonterminal alternative children)) :
    ChildrenStand tokens dialect (expression.childDepth depth) input children.toList := by
  have shape := grammarTable_nestingShape dialect found
  simp only [nestingShape, notExpression, notOuter, false_or, Bool.or_eq_true,
    Bool.and_eq_true, beq_iff_eq, decide_false, Bool.false_eq_true] at shape
  rw [← nestingWeight_of_ne_expression children notExpression] at shape
  rcases shape with ⟨opensNone, flat⟩ | ⟨opened, wrapped⟩
  · rw [PegExpression.childDepth_of_flat depth flat]
    exact Stands.flat_children standing opensNone
  · rw [show expression.childDepth depth = depth + 1 by simp [PegExpression.childDepth, wrapped]]
    exact Stands.wrapped_children standing notOuter opened

end Standing

/-! ## A flat expression reads what its items derive -/

section Flat

variable {table : Nonterminal → PegExpression} {tokens : Array GrammarToken}
  {dialect : Dialect} {follow : Follow} {owner : Nonterminal}

theorem DerivationForest.toList_append :
    (first second : DerivationForest) → (first.append second).toList = first.toList ++ second.toList
  | .nil, _ => rfl
  | .cons head tail, second => by
    simp [DerivationForest.append, DerivationForest.toList, DerivationForest.toList_append tail]

theorem Continued.append {later : List Item} {middle after : List GrammarToken}
    {first : List Item} {children : DerivationForest} {ownerDepth : Nat}
    (initial : DerivesItems dialect first middle after children)
    (shallow : ShallowAt ownerDepth children.toList)
    (continued : Continued dialect follow owner later after ownerDepth) :
    Continued dialect follow owner (first ++ later) middle ownerDepth := by
  obtain ⟨rest, laterChildren, final, laterShallow, allowed⟩ := continued
  refine ⟨rest, _, DerivesItems.append initial final, ?_, allowed⟩
  rw [DerivationForest.toList_append]
  exact ShallowAt.append shallow laterShallow

/-- Nothing more of the alternative: its node's own follow. -/
theorem Continued.ofFollow {rest : List GrammarToken} {ownerDepth : Nat}
    (follows : follow owner ownerDepth rest) :
    Continued dialect follow owner [] rest ownerDepth :=
  ⟨rest, .nil, .done, by intro child member; simp [DerivationForest.toList] at member, follows⟩

/-- A repetition reads every iteration the relation derives, each
reading something, since the PEG repeats nothing that can succeed
without reading, and stops where the obligation says its expression
fails. -/
theorem EvaluatesStar.complete (closed : NullableClosed table (nullableNonterminals table))
    {depth ownerDepth : Nat} {placement : Placement} (allows : placement.Allows ownerDepth depth)
    (within : depth ≤ nestingLimit) {inner : PegExpression} (readsSomething : inner.nullableWith
      (nullableNonterminals table) = false)
    {later : List Item} {weight size : Nat}
    (calls : CallsComplete table tokens dialect follow weight size)
    (innerComplete : ∀ input middle children position, inputWeight input ≤ weight →
      DerivesItems dialect inner.items input middle children →
        Continued dialect follow owner (.many inner.items :: later) middle ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            ShallowAt depth children.toList →
            ChildrenStand tokens dialect depth input children.toList →
            position.input tokens = input →
              ∃ rest, Evaluates table tokens inner position depth
                (.success children.toList.reverse rest depth) ∧ rest.input tokens = middle)
    (stops : FailsBefore table tokens dialect follow owner placement inner later) :
    ∀ measure input middle children position accumulated, inputWeight input ≤ measure →
      inputWeight input ≤ weight →
      DerivesItems dialect [.many inner.items] input middle children →
        Continued dialect follow owner later middle ownerDepth →
          (∀ child ∈ children.toList, child.walkWeight < size) →
            ShallowAt depth children.toList →
            ChildrenStand tokens dialect depth input children.toList →
            position.input tokens = input →
              ∃ rest, EvaluatesStar table tokens inner position depth accumulated
                (.success (children.toList.reverse ++ accumulated) rest depth) ∧
                rest.input tokens = middle := by
  intro measure
  induction measure using Nat.strongRecOn with
  | _ measure lighterHypothesis =>
    intro input middle children position accumulated light heavy derived continued small shallow
      standing placed
    cases derived with
    | manyDone final =>
      cases final
      exact ⟨position, .fails (stops weight size calls _ position ownerDepth depth heavy allows
        within continued placed), placed⟩
    | manyMore again =>
      obtain ⟨afterFirst, firstChildren, laterChildren, initial, final, rfl⟩ :=
        DerivesItems.split again inner.items [.many inner.items] rfl
      rw [DerivationForest.toList_append] at small shallow standing
      obtain ⟨firstStanding, laterStanding⟩ := ChildrenStand.split initial standing
      obtain ⟨firstRest, firstEvaluated, firstPlaced⟩ :=
        innerComplete input afterFirst firstChildren position heavy initial
          (Continued.append final (ShallowAt.mono allows.le
            (fun child member => shallow child (List.mem_append_right _ member))) continued)
          (fun child member => small child (List.mem_append_left _ member))
          (fun child member => shallow child (List.mem_append_left _ member)) firstStanding placed
      have consumed : weightAt tokens firstRest < weightAt tokens position := by
        have lighter := Evaluates.lighter firstEvaluated
        simp only [Result.LighterThan] at lighter
        refine Nat.lt_of_le_of_ne lighter fun same => ?_
        have nullable := Evaluates.nullable closed firstEvaluated same
        rw [readsSomething] at nullable
        cases nullable
      have lighterInput : inputWeight afterFirst < measure := by
        simp only [weightAt] at consumed
        rw [firstPlaced, placed] at consumed
        omega
      obtain ⟨rest, more, restPlaced⟩ :=
        lighterHypothesis _ lighterInput afterFirst middle laterChildren
          firstRest (firstChildren.toList.reverse ++ accumulated) (Nat.le_refl _)
          (Nat.le_trans (DerivesItems.lighter initial) heavy) final continued
          (fun child member => small child (List.mem_append_right _ member))
          (fun child member => shallow child (List.mem_append_right _ member)) laterStanding
          firstPlaced
      refine ⟨rest, ?_, restPlaced⟩
      rw [DerivationForest.toList_append, List.reverse_append, List.append_assoc]
      exact .more firstEvaluated consumed more

/-- A success that read nothing comes from an expression the nullable
analysis calls nullable; one that does not read is lighter. -/
theorem Evaluates.consumes (closed : NullableClosed table (nullableNonterminals table))
    {inner : PegExpression} (readsSomething : inner.nullableWith (nullableNonterminals table) = false)
    {position rest : Position} {depth newDepth : Nat} {children : List DerivationTree}
    (evaluated : Evaluates table tokens inner position depth (.success children rest newDepth)) :
    weightAt tokens rest < weightAt tokens position := by
  have lighter := Evaluates.lighter evaluated
  simp only [Result.LighterThan] at lighter
  refine Nat.lt_of_le_of_ne lighter fun same => ?_
  have nullable := Evaluates.nullable closed evaluated same
  rw [readsSomething] at nullable
  cases nullable

variable {weight size depth : Nat}

mutual

/-- A flat expression reads what its erased items derive, where every
obligation of it holds: the same children, at the depth it was entered
at, leaving the same input. -/
theorem Evaluates.complete_flat (calls : CallsComplete table tokens dialect follow weight size)
    (closed : NullableClosed table (nullableNonterminals table)) (within : depth ≤ nestingLimit)
    {ownerDepth : Nat} {placement : Placement} (allows : placement.Allows ownerDepth depth)
      {expression : PegExpression}
    (flat : expression.flat = true)
    (repetitions : expression.repetitionsRead (nullableNonterminals table) = true)
    {later : List Item} (sites : Sites table tokens dialect follow owner placement expression
      later)
    {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect expression.items input middle children)
    (heavy : inputWeight input ≤ weight)
    (continued : Continued dialect follow owner later middle ownerDepth)
    (small : ∀ child ∈ children.toList, child.walkWeight < size)
    (shallow : ShallowAt depth children.toList)
    (standing : ChildrenStand tokens dialect depth input children.toList) {position : Position}
    (placed : position.input tokens = input) :
    ∃ rest, Evaluates table tokens expression position depth
      (.success children.toList.reverse rest depth) ∧ rest.input tokens = middle :=
  match expression, flat, repetitions, sites, derived with
  | .terminal _, _, _, _, derived => by
    cases derived with
    | terminal matched final =>
      cases final
      rw [← placed] at matched
      obtain ⟨rest, read, restPlaced⟩ := matches_readAt matched
      exact ⟨rest, .terminal read, restPlaced⟩
  | .nonterminal called, _, _, sites, derived => by
    cases derived with
    | symbol derives final =>
      cases final
      obtain ⟨rest, node, restPlaced⟩ :=
        calls called input middle _ position depth (.inr ⟨heavy, small _ (List.mem_cons_self ..)⟩)
          derives
          (sites middle ownerDepth depth allows continued) (shallow _ (List.mem_cons_self ..))
            (ChildrenLaid.first (show ChildrenStand tokens dialect depth input [_] from standing))
            placed
      exact ⟨rest, .nonterminal node, restPlaced⟩
  | .sequence parts, flat, repetitions, sites, derived => by
    obtain ⟨rest, evaluated, restPlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within allows flat repetitions sites derived
        heavy continued small
        shallow standing placed (accumulated := [])
    rw [List.append_nil] at evaluated
    exact ⟨rest, .sequence evaluated, restPlaced⟩
  | .choice alternatives, flat, repetitions, sites, derived => by
    obtain ⟨rest, evaluated, restPlaced, _⟩ :=
      EvaluatesChoice.complete_flat calls closed within allows flat repetitions sites derived
        heavy continued small
        shallow standing placed
    exact ⟨rest, .choice evaluated, restPlaced⟩
  | .labeledChoice alternatives, flat, repetitions, sites, derived => by
    obtain ⟨rest, evaluated, restPlaced, _⟩ :=
      EvaluatesLabeled.complete_flat calls closed within allows flat repetitions sites derived
        heavy continued small
        shallow standing placed
    exact ⟨rest, .labeledChoice (evaluated none), restPlaced⟩
  | .star inner, flat, repetitions, sites, derived => by
    simp only [PegExpression.repetitionsRead, Bool.and_eq_true, Bool.not_eq_true'] at repetitions
    obtain ⟨rest, evaluated, restPlaced⟩ :=
      EvaluatesStar.complete closed (allows.after inner) within repetitions.1 calls
        (fun _ _ _ _ innerHeavy innerDerived innerContinued innerSmall innerShallow innerStanding
            innerPlaced =>
          Evaluates.complete_flat calls closed within (allows.after inner) (expression := inner)
            flat repetitions.2 sites.1 innerDerived innerHeavy
            innerContinued innerSmall innerShallow innerStanding innerPlaced)
        sites.2 (inputWeight input) input middle children position [] (Nat.le_refl _) heavy derived
        continued small shallow standing placed
    rw [List.append_nil] at evaluated
    exact ⟨rest, .star evaluated, restPlaced⟩
  | .plus inner, flat, repetitions, sites, derived => by
    simp only [PegExpression.repetitionsRead, Bool.and_eq_true, Bool.not_eq_true'] at repetitions
    obtain ⟨afterFirst, firstChildren, laterChildren, initial, final, rfl⟩ :=
      DerivesItems.split derived inner.items [.many inner.items] rfl
    rw [DerivationForest.toList_append] at small shallow standing
    obtain ⟨firstStanding, laterStanding⟩ := ChildrenStand.split initial standing
    obtain ⟨firstRest, firstEvaluated, firstPlaced⟩ :=
      Evaluates.complete_flat calls closed within (allows.after inner) (expression := inner) flat
        repetitions.2 sites.1 initial heavy
        (Continued.append final (ShallowAt.mono allows.le
          (fun child member => shallow child (List.mem_append_right _ member))) continued)
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) firstStanding placed
    have consumed := Evaluates.consumes closed repetitions.1 firstEvaluated
    obtain ⟨rest, more, restPlaced⟩ :=
      EvaluatesStar.complete closed (allows.after inner) within repetitions.1 calls
        (fun _ _ _ _ innerHeavy innerDerived innerContinued innerSmall innerShallow innerStanding
            innerPlaced =>
          Evaluates.complete_flat calls closed within (allows.after inner) (expression := inner)
            flat repetitions.2 sites.1 innerDerived innerHeavy
            innerContinued innerSmall innerShallow innerStanding innerPlaced)
        sites.2 (inputWeight afterFirst) afterFirst middle laterChildren firstRest
        firstChildren.toList.reverse (Nat.le_refl _)
        (Nat.le_trans (DerivesItems.lighter initial) heavy) final continued
        (fun child member => small child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member)) laterStanding
        firstPlaced
    refine ⟨rest, ?_, restPlaced⟩
    rw [DerivationForest.toList_append, List.reverse_append]
    exact .plusMore firstEvaluated consumed more
  | .optional inner, flat, repetitions, sites, derived => by
    cases derived with
    | optionalPresent present final =>
      cases final
      rw [DerivationForest.append_nil] at small shallow standing ⊢
      obtain ⟨rest, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed within allows (expression := inner) flat repetitions
          sites.1
          (by simpa using present) heavy continued small shallow standing placed
      exact ⟨rest, .optional evaluated, restPlaced⟩
    | optionalAbsent final =>
      cases final
      exact ⟨position, .optional (sites.2 weight size calls _ position ownerDepth depth heavy allows
        within continued placed), placed⟩
  | .notFollowedBy inner, _, _, sites, derived => by
    cases derived
    exact ⟨position, .notFollowedBy (sites weight size calls _ position ownerDepth depth heavy
      allows within continued placed), placed⟩
  | .followedBy inner, _, _, sites, derived => by
    cases derived
    obtain ⟨_, _, _, evaluated⟩ := sites weight size calls _ position ownerDepth depth heavy allows
      within continued placed
    exact ⟨position, .followedBy evaluated, placed⟩
  | .throwing inner _, flat, repetitions, sites, derived => by
    obtain ⟨rest, evaluated, restPlaced⟩ :=
      Evaluates.complete_flat calls closed within allows (expression := inner) flat repetitions
        sites derived heavy
        continued small shallow standing placed
    exact ⟨rest, .throwing evaluated, restPlaced⟩
  | .touching inner, flat, repetitions, sites, derived => by
    cases derived with
    | touching joined final =>
      rw [List.append_nil] at final
      obtain ⟨rest, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed within allows (expression := inner) flat repetitions
          sites final heavy
          continued small shallow standing placed
      rw [← placed] at joined
      exact ⟨rest, .touching (joined_beginsTouching joined) evaluated, restPlaced⟩
  | .level _, flat, _, _, _ => by cases flat
  | .opensLevel _, flat, _, _, _ => by cases flat
termination_by structural expression

/-- A flat sequence reads what its parts' items derive, part after
part. -/
theorem EvaluatesSequence.complete_flat (calls : CallsComplete table tokens dialect follow weight size)
    (closed : NullableClosed table (nullableNonterminals table)) (within : depth ≤ nestingLimit)
    {ownerDepth : Nat} {placement : Placement} (allows : placement.Allows ownerDepth depth) {parts
      : List PegExpression}
    (flat : PegExpression.flatAll parts = true)
    (repetitions : PegExpression.allRepetitionsRead (nullableNonterminals table) parts = true)
    {later : List Item} (sites : SitesSequence table tokens dialect follow owner placement
      parts later)
    {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect (PegExpression.itemsOfSequence parts) input middle children)
    (heavy : inputWeight input ≤ weight)
    (continued : Continued dialect follow owner later middle ownerDepth)
    (small : ∀ child ∈ children.toList, child.walkWeight < size)
    (shallow : ShallowAt depth children.toList)
    (standing : ChildrenStand tokens dialect depth input children.toList) {position : Position}
    (placed : position.input tokens = input) {accumulated : List DerivationTree} :
    ∃ rest, EvaluatesSequence table tokens parts position depth accumulated
      (.success (children.toList.reverse ++ accumulated) rest depth) ∧
      rest.input tokens = middle :=
  match parts, flat, repetitions, sites, derived with
  | [], _, _, _, derived => by
    cases derived
    exact ⟨position, .nil, placed⟩
  | part :: parts, flat, repetitions, sites, derived => by
    simp only [PegExpression.flatAll, PegExpression.allRepetitionsRead, Bool.and_eq_true]
      at flat repetitions
    obtain ⟨afterPart, partChildren, laterChildren, initial, final, rfl⟩ :=
      DerivesItems.split derived part.items (PegExpression.itemsOfSequence parts) rfl
    rw [DerivationForest.toList_append] at small shallow standing
    obtain ⟨partStanding, laterStanding⟩ := ChildrenStand.split initial standing
    obtain ⟨partRest, partEvaluated, partPlaced⟩ :=
      Evaluates.complete_flat calls closed within allows flat.1 repetitions.1 sites.1 initial heavy
        (Continued.append final (ShallowAt.mono allows.le
          (fun child member => shallow child (List.mem_append_right _ member))) continued)
        (fun child member => small child (List.mem_append_left _ member))
        (fun child member => shallow child (List.mem_append_left _ member)) partStanding placed
    obtain ⟨rest, more, restPlaced⟩ :=
      EvaluatesSequence.complete_flat calls closed within (allows.after part) flat.2 repetitions.2
        sites.2 final (Nat.le_trans (DerivesItems.lighter initial) heavy) continued
        (fun child member => small child (List.mem_append_right _ member))
        (fun child member => shallow child (List.mem_append_right _ member)) laterStanding
        partPlaced (accumulated := partChildren.toList.reverse ++ accumulated)
    refine ⟨rest, ?_, restPlaced⟩
    rw [DerivationForest.toList_append, List.reverse_append, List.append_assoc]
    exact .cons partEvaluated more
termination_by structural parts

/-- A flat plain choice reads the alternative its items derive through,
every alternative before it failing, and every alternative before the
choice declines where it does. -/
theorem EvaluatesChoice.complete_flat (calls : CallsComplete table tokens dialect follow weight size)
    (closed : NullableClosed table (nullableNonterminals table)) (within : depth ≤ nestingLimit)
    {ownerDepth : Nat} {placement : Placement} (allows : placement.Allows ownerDepth depth)
    {alternatives earlier : List PegExpression} (flat : PegExpression.flatAll alternatives = true)
    (repetitions : PegExpression.allRepetitionsRead (nullableNonterminals table) alternatives = true)
    {later : List Item}
    (sites : SitesChoice table tokens dialect follow owner placement false earlier
      alternatives later)
    {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.choice (PegExpression.itemsOfAlternatives alternatives)]
      input middle children)
    (heavy : inputWeight input ≤ weight)
    (continued : Continued dialect follow owner later middle ownerDepth)
    (small : ∀ child ∈ children.toList, child.walkWeight < size)
    (shallow : ShallowAt depth children.toList)
    (standing : ChildrenStand tokens dialect depth input children.toList) {position : Position}
    (placed : position.input tokens = input) :
    ∃ rest, EvaluatesChoice table tokens alternatives position depth
      (.success children.toList.reverse rest depth) ∧ rest.input tokens = middle ∧
      ∀ previous ∈ earlier, ∃ result, Evaluates table tokens previous position depth result ∧
        Declines false result :=
  match alternatives, flat, repetitions, sites, derived with
  | [], _, _, _, derived => by cases derived
  | alternative :: alternatives, flat, repetitions, sites, derived => by
    simp only [PegExpression.flatAll, PegExpression.allRepetitionsRead, Bool.and_eq_true]
      at flat repetitions
    obtain ⟨alternativeSites, exclusions, laterSites⟩ := sites
    cases derived with
    | choiceFirst chosen =>
      rw [List.append_nil] at chosen
      obtain ⟨rest, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed within allows flat.1 repetitions.1 alternativeSites
          chosen heavy
          continued small shallow standing placed
      refine ⟨rest, .decided evaluated (by simp [Result.failed]), restPlaced, ?_⟩
      intro previous member
      exact exclusions previous member weight size calls input middle children position ownerDepth
        depth rest depth heavy allows within chosen small shallow
        (by rw [PegExpression.childDepth_of_flat depth flat.1]; exact standing) continued placed
        evaluated restPlaced
    | choiceLater chosen =>
      obtain ⟨rest, evaluated, restPlaced, declined⟩ :=
        EvaluatesChoice.complete_flat calls closed within allows flat.2 repetitions.2 laterSites
          chosen heavy
          continued small shallow standing placed
      obtain ⟨result, alternativeEvaluated, failed⟩ :=
        declined alternative (List.mem_append_right _ (List.mem_singleton_self _))
      simp only [Declines] at failed
      subst failed
      exact ⟨rest, .failed alternativeEvaluated evaluated, restPlaced,
        fun previous member => declined previous (List.mem_append_left _ member)⟩
termination_by structural alternatives

/-- A flat labeled choice reads the alternative its items derive
through, every alternative before it failing or throwing, whatever
label it holds. -/
theorem EvaluatesLabeled.complete_flat (calls : CallsComplete table tokens dialect follow weight size)
    (closed : NullableClosed table (nullableNonterminals table)) (within : depth ≤ nestingLimit)
    {ownerDepth : Nat} {placement : Placement} (allows : placement.Allows ownerDepth depth)
    {alternatives earlier : List PegExpression} (flat : PegExpression.flatAll alternatives = true)
    (repetitions : PegExpression.allRepetitionsRead (nullableNonterminals table) alternatives = true)
    {later : List Item}
    (sites : SitesChoice table tokens dialect follow owner placement true earlier
      alternatives later)
    {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.choice (PegExpression.itemsOfAlternatives alternatives)]
      input middle children)
    (heavy : inputWeight input ≤ weight)
    (continued : Continued dialect follow owner later middle ownerDepth)
    (small : ∀ child ∈ children.toList, child.walkWeight < size)
    (shallow : ShallowAt depth children.toList)
    (standing : ChildrenStand tokens dialect depth input children.toList) {position : Position}
    (placed : position.input tokens = input) :
    ∃ rest, (∀ pending, EvaluatesLabeled table tokens alternatives position depth pending
      (.success children.toList.reverse rest depth)) ∧ rest.input tokens = middle ∧
      ∀ previous ∈ earlier, ∃ result, Evaluates table tokens previous position depth result ∧
        Declines true result :=
  match alternatives, flat, repetitions, sites, derived with
  | [], _, _, _, derived => by cases derived
  | alternative :: alternatives, flat, repetitions, sites, derived => by
    simp only [PegExpression.flatAll, PegExpression.allRepetitionsRead, Bool.and_eq_true]
      at flat repetitions
    obtain ⟨alternativeSites, exclusions, laterSites⟩ := sites
    cases derived with
    | choiceFirst chosen =>
      rw [List.append_nil] at chosen
      obtain ⟨rest, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed within allows flat.1 repetitions.1 alternativeSites
          chosen heavy
          continued small shallow standing placed
      refine ⟨rest, fun _ => .succeeded evaluated, restPlaced, ?_⟩
      intro previous member
      exact exclusions previous member weight size calls input middle children position ownerDepth
        depth rest depth heavy allows within chosen small shallow
        (by rw [PegExpression.childDepth_of_flat depth flat.1]; exact standing) continued placed
        evaluated restPlaced
    | choiceLater chosen =>
      obtain ⟨rest, evaluated, restPlaced, declined⟩ :=
        EvaluatesLabeled.complete_flat calls closed within allows flat.2 repetitions.2 laterSites
          chosen heavy
          continued small shallow standing placed
      obtain ⟨result, alternativeEvaluated, failed⟩ :=
        declined alternative (List.mem_append_right _ (List.mem_singleton_self _))
      refine ⟨rest, fun pending => ?_, restPlaced,
        fun previous member => declined previous (List.mem_append_left _ member)⟩
      cases result with
      | success => simp [Declines, Result.failed] at failed
      | failure => exact .failed alternativeEvaluated (evaluated pending)
      | thrown rule => exact .thrown alternativeEvaluated (evaluated _)
termination_by structural alternatives

end

end Flat

/-! ## The depths a node's children are read at -/

section Depths

/-- A node is at least as deep as the levels it opens. -/
theorem nestingWeight_le_nestingDepth (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) :
    nestingWeight nonterminal alternative children ≤
      nestingDepth (.node nonterminal alternative children) := by
  rw [nestingDepth]
  exact Nat.le_max_left _ _

/-- A child inside a node's levels nests that many levels deeper than
the child alone. -/
theorem nestingDepth_inside_le {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {child : DerivationTree}
    (member : child ∈ children.toList.take (insideCount nonterminal alternative children.toList)) :
    nestingWeight nonterminal alternative children + nestingDepth child ≤
      nestingDepth (.node nonterminal alternative children) := by
  have reached : nestingWeight nonterminal alternative children + nestingDepth child ∈
      contributions (nestingWeight nonterminal alternative children)
        (insideCount nonterminal alternative children.toList) (childDepths children) := by
    unfold contributions
    rw [childDepths_eq_map, ← List.map_take]
    exact List.mem_append_left _ (List.mem_map.mpr ⟨_, List.mem_map_of_mem member, rfl⟩)
  rw [nestingDepth]
  exact Nat.le_trans (le_deepest_of_mem reached) (Nat.le_max_right _ _)

/-- Every node but an outer send's keeps all its children inside its
levels. -/
theorem insideCount_of_ne_outerSend {nonterminal : Nonterminal} (alternative : Nat)
    (children : List DerivationTree) (notOuter : nonterminal ≠ .outerSend) :
    insideCount nonterminal alternative children = children.length := by
  cases nonterminal <;> simp_all [insideCount]

/-- The children of a node that opens no level nest within the limit
from where the node is entered. -/
theorem shallow_of_flat_node {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {depth : Nat}
    (bound : depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit) :
    ShallowAt depth children.toList := fun _ member =>
  Nat.le_trans (Nat.add_le_add_left (nestingDepth_le_of_mem member) depth) bound

/-- The children of a node that opens one level around them all nest
within the limit from one level deeper. -/
theorem shallow_of_wrapped_node {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {depth : Nat} (notOuter : nonterminal ≠ .outerSend)
    (weight : nestingWeight nonterminal alternative children = 1)
    (bound : depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit) :
    ShallowAt (depth + 1) children.toList := by
  intro child member
  have inside := nestingDepth_inside_le (nonterminal := nonterminal) (alternative := alternative)
    (children := children) (child := child)
    (by rw [insideCount_of_ne_outerSend _ _ notOuter, List.take_length]; exact member)
  omega

end Depths

/-! ## The productions' shapes -/

section Shapes

theorem DerivationForest.ofList_toList :
    (children : DerivationForest) → DerivationForest.ofList children.toList = children
  | .nil => rfl
  | .cons head tail => by
    simp only [DerivationForest.toList, DerivationForest.ofList, DerivationForest.ofList_toList tail]

theorem DerivationForest.ofReversed_reverse_toList (children : DerivationForest) :
    DerivationForest.ofReversed children.toList.reverse .nil = children := by
  have general : ∀ (trees : List DerivationTree) (built : DerivationForest),
      DerivationForest.ofReversed trees.reverse built = (DerivationForest.ofList trees).append built := by
    intro trees
    induction trees with
    | nil => intro built; rfl
    | cons head tail inductionHypothesis =>
      intro built
      rw [List.reverse_cons, DerivationForest.ofReversed_append, inductionHypothesis]
      rfl
  rw [general, DerivationForest.append_nil]
  exact DerivationForest.ofList_toList children

/-- The shapes of an alternative that opens one level around all its
children. -/
theorem PegExpression.wrapped_cases {expression : PegExpression} (wrapped : expression.wrapped = true) :
    (∃ inner, expression = .level inner ∧ inner.flat = true) ∨
      (∃ ahead inner, expression = .sequence [.followedBy ahead, .level inner] ∧
        inner.flat = true) ∨
      (∃ inner ahead rule, expression = .sequence [.level inner, .throwing (.followedBy ahead) rule] ∧
        inner.flat = true) := by
  unfold PegExpression.wrapped at wrapped
  split at wrapped <;> simp_all <;> exact ⟨_, _, ⟨rfl, rfl⟩, wrapped⟩

/-- No repetition of the book's PEG repeats what can succeed without
reading. -/
theorem grammarTable_repetitionsRead (dialect : Dialect) (nonterminal : Nonterminal) :
    (grammarTable dialect nonterminal).repetitionsRead (nullableNonterminals (grammarTable dialect)) =
      true := by
  have admissibleTable : admissible (grammarTable dialect) grammarRank = true := by
    cases dialect
    · exact grammarTable_admissible.1
    · exact grammarTable_admissible.2
  unfold admissible at admissibleTable
  have listed := List.all_eq_true.mp admissibleTable nonterminal
    (List.mem_of_getElem? (allNonterminals_index nonterminal))
  simp only [Bool.and_eq_true] at listed
  exact listed.2

theorem PegExpression.allRepetitionsRead_of_mem {nullable : List Nonterminal}
    {expression : PegExpression} :
    {expressions : List PegExpression} → PegExpression.allRepetitionsRead nullable expressions = true →
      expression ∈ expressions → expression.repetitionsRead nullable = true
  | _ :: _, all, .head _ => by
    simp only [PegExpression.allRepetitionsRead, Bool.and_eq_true] at all
    exact all.1
  | _ :: _, all, .tail _ later => by
    simp only [PegExpression.allRepetitionsRead, Bool.and_eq_true] at all
    exact PegExpression.allRepetitionsRead_of_mem all.2 later

/-- Every alternative of the book's PEG repeats nothing that can succeed
without reading. -/
theorem alternative_repetitionsRead {dialect : Dialect} {nonterminal : Nonterminal}
    {alternative : Nat} {expression : PegExpression}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression) :
    expression.repetitionsRead (nullableNonterminals (grammarTable dialect)) = true := by
  have whole := grammarTable_repetitionsRead dialect nonterminal
  have member := List.mem_of_getElem? found
  generalize grammarTable dialect nonterminal = production at whole member
  cases production <;> simp only [PegExpression.alternativesOf, List.mem_singleton] at member <;>
    first
      | (subst member; exact whole)
      | exact PegExpression.allRepetitionsRead_of_mem whole member

end Shapes

/-! ## A node reads what its alternative derives -/

section Node

variable {tokens : Array GrammarToken} {dialect : Dialect} {follow : Follow}
  {weight size depth : Nat}

theorem DerivationForest.walkWeight_lt_of_mem {child : DerivationTree} :
    (children : DerivationForest) → child ∈ children.toList → child.walkWeight < children.walkWeight
  | .nil, absent => by cases absent
  | .cons head tail, member => by
    simp only [DerivationForest.toList, List.mem_cons] at member
    simp only [DerivationForest.walkWeight]
    rcases member with rfl | later
    · have positive := tail.walkWeight_pos
      omega
    · have below := DerivationForest.walkWeight_lt_of_mem tail later
      omega

/-- Every tree the relation derives for a nonterminal is a node of
it. -/
theorem Derives.node_shape {nonterminal : Nonterminal} {input rest : List GrammarToken}
    {tree : DerivationTree} (derived : Derives dialect nonterminal input rest tree) :
    ∃ alternative children, tree = .node nonterminal alternative children := by
  cases derived <;> exact ⟨_, _, rfl⟩

/-- A setter keywords' repetition keeps only setter keywords. -/
theorem setters_counted : ∀ (count : Nat) (input middle : List GrammarToken)
    (children : DerivationForest), children.toList.length = count →
      DerivesItems dialect [.many [.token .setterKeyword]] input middle children →
        ((children.toList.filterMap DerivationTree.leafToken).filter
          (fun token => token.kind == .setterKeyword)).length = count
  := by
    intro count
    induction count with
    | zero =>
      intro input middle children length derived
      cases derived with
      | manyDone final => cases final; rfl
      | manyMore again =>
        cases again with
        | terminal matched later => simp [DerivationForest.toList] at length
    | succ count inductionHypothesis =>
      intro input middle children length derived
      cases derived with
      | manyDone final => cases final; simp [DerivationForest.toList] at length
      | manyMore again =>
        cases again with
        | terminal matched later =>
          rename_i token laterChildren
          have kind : token.kind = .setterKeyword := by
            cases matched with
            | whole accepted => simpa [Terminal.accepts] using accepted
          simp only [DerivationForest.toList, List.length_cons, Nat.add_right_cancel_iff] at length
          have counted := inductionHypothesis _ _ _ length later
          simp [DerivationForest.toList, DerivationTree.leafToken, kind, counted]

/-- A setter keywords' repetition, each keyword opening a level: it
reads every keyword the relation derives, the depth one deeper after
each, and stops where the obligation says. -/
theorem EvaluatesStar.complete_setters {middle : List GrammarToken} {start : Nat}
    (stops : ∀ position depth, start ≤ depth → depth ≤ nestingLimit →
      position.input tokens = middle →
        Evaluates (grammarTable dialect) tokens (.opensLevel (.token .setterKeyword)) position depth
          .failure) :
    ∀ weight input children position depth accumulated, inputWeight input ≤ weight →
      DerivesItems dialect [.many [.token .setterKeyword]] input middle children →
        start ≤ depth → depth + children.toList.length ≤ nestingLimit →
          position.input tokens = input →
          ∃ rest, EvaluatesStar (grammarTable dialect) tokens (.opensLevel (.token .setterKeyword))
            position depth accumulated
            (.success (children.toList.reverse ++ accumulated) rest
              (depth + children.toList.length)) ∧ rest.input tokens = middle := by
  intro weight
  induction weight using Nat.strongRecOn with
  | _ weight lighterHypothesis =>
    intro input children position depth accumulated light derived started bound placed
    cases derived with
    | manyDone final =>
      cases final
      exact ⟨position, .fails (stops position depth started
        (by simp only [DerivationForest.toList, List.length_nil] at bound; omega) placed), placed⟩
    | manyMore again =>
      cases again with
      | terminal matched later =>
        rename_i afterFirst token laterChildren
        rw [← placed] at matched
        obtain ⟨firstRest, read, firstPlaced⟩ := matches_readAt matched
        have consumed := readAt_lighter read
        simp only [DerivationForest.toList, List.length_cons] at bound ⊢
        have within : ¬ nestingLimit ≤ depth := by omega
        have first : Evaluates (grammarTable dialect) tokens (.opensLevel (.token .setterKeyword))
            position depth (.success [.leaf token] firstRest (depth + 1)) := by
          have opened := Evaluates.opensLevel (table := grammarTable dialect) (tokens := tokens)
            (.terminal read (depth := depth))
          simpa [opensLevelResult, within] using opened
        have lighterInput : inputWeight afterFirst < weight := by
          simp only [weightAt] at consumed
          rw [firstPlaced, placed] at consumed
          omega
        obtain ⟨rest, more, restPlaced⟩ :=
          lighterHypothesis _ lighterInput afterFirst laterChildren firstRest (depth + 1)
            ([.leaf token] ++ accumulated) (Nat.le_refl _) later (by omega) (by omega) firstPlaced
        refine ⟨rest, ?_, restPlaced⟩
        have shifted : depth + 1 + laterChildren.toList.length =
            depth + (laterChildren.toList.length + 1) := by omega
        rw [shifted] at more
        simpa using EvaluatesStar.more first consumed more

/-- The node's tree weighs more than each of its children. -/
theorem small_of_node {nonterminal : Nonterminal} {alternative : Nat} {children : DerivationForest}
    (light : (DerivationTree.node nonterminal alternative children).walkWeight ≤ size) :
    ∀ child ∈ children.toList, child.walkWeight < size := by
  intro child member
  have below := DerivationForest.walkWeight_lt_of_mem children member
  simp only [DerivationTree.walkWeight] at light
  omega

/-- An expression's alternative reads what the relation derives: its
setter keywords, each opening a level, then the send at the depth they
leave, the predicates after it passing. -/
theorem expression_complete (calls : CallsComplete (grammarTable dialect) tokens dialect follow weight size)
    {expression : PegExpression}
    (found : (grammarTable dialect .expression).alternativesOf.1[0]? = some expression)
    (sites : Sites (grammarTable dialect) tokens dialect follow .expression Placement.entry
      expression [])
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect expression.items input rest children)
    (heavy : inputWeight input ≤ weight)
    (follows : follow .expression depth rest)
    (light : (DerivationTree.node .expression 0 children).walkWeight ≤ size)
    (bound : depth + nestingDepth (.node .expression 0 children) ≤ nestingLimit)
    (standing : Stands (validReadings tokens) dialect depth input (.node .expression 0 children))
    {position : Position} (placed : position.input tokens = input) :
    ∃ restPosition newDepth, Evaluates (grammarTable dialect) tokens expression position depth
      (.success children.toList.reverse restPosition newDepth) ∧
      restPosition.input tokens = rest := by
  simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
    Option.some.injEq] at found
  subst found
  obtain ⟨afterSetters, setterChildren, sendChildren, setters, send, rfl⟩ :=
    DerivesItems.split derived [.many [.token .setterKeyword]] [.rule .sendExpression] rfl
  cases send with
  | symbol derives final =>
    cases final
    rename_i tree
    simp only [Sites, SitesSequence] at sites
    obtain ⟨⟨_, settersStop⟩, sendFollows, setterAfter, eventualAfter, -⟩ := sites
    have afterContinued : Continued dialect follow .expression [] rest depth :=
      Continued.ofFollow follows
    obtain ⟨treeAlternative, treeChildren, rfl⟩ := Derives.node_shape derives
    have levelsOpened : nestingWeight .expression 0 (setterChildren.append (.cons
        (.node .sendExpression treeAlternative treeChildren) .nil)) =
        setterChildren.toList.length := by
      simp only [nestingWeight, DerivationForest.leaves, DerivationForest.toList_append,
        DerivationForest.toList, List.filterMap_append, List.filterMap_cons,
        DerivationTree.leafToken, List.filterMap_nil, List.append_nil]
      exact setters_counted _ _ _ _ rfl setters
    have weightBound := nestingWeight_le_nestingDepth .expression 0 (setterChildren.append
      (.cons (.node .sendExpression treeAlternative treeChildren) .nil))
    rw [levelsOpened] at weightBound
    have treeMember : DerivationTree.node .sendExpression treeAlternative treeChildren ∈
        (setterChildren.append (.cons (.node .sendExpression treeAlternative treeChildren)
          .nil)).toList := by
      simp [DerivationForest.toList_append, DerivationForest.toList]
    have childrenStanding := Stands.children standing
    rw [insideCount_of_ne_outerSend _ _ (by decide), levelsOpened] at childrenStanding
    have allInside := ChildrenLaid.inside_all _ _ _ (Nat.le_refl _) childrenStanding
    rw [DerivationForest.toList_append] at allInside
    obtain ⟨_, sendStanding⟩ := ChildrenStand.split setters allInside
    have treeInside := nestingDepth_inside_le (nonterminal := .expression) (alternative := 0)
      (by rw [insideCount_of_ne_outerSend _ _ (by decide), List.take_length]; exact treeMember)
    rw [levelsOpened] at treeInside
    have sendContinued : Continued dialect follow .expression [.rule .sendExpression]
        afterSetters depth :=
      ⟨rest, _, .symbol derives .done, fun child member => by
        simp only [DerivationForest.toList, List.mem_singleton] at member
        subst member
        omega, follows⟩
    obtain ⟨settersRest, settersEvaluated, settersPlaced⟩ :=
      EvaluatesStar.complete_setters (start := depth)
        (fun settersPosition settersDepth settersStarted settersWithin settersAt =>
          settersStop weight size calls _ settersPosition depth settersDepth
            (Nat.le_trans (DerivesItems.lighter setters) heavy)
            (by
              simp [Placement.Allows, Placement.after, Placement.entry, PegExpression.keepsDepth]
              omega)
            settersWithin sendContinued settersAt)
        (inputWeight input) input setterChildren position depth [] (Nat.le_refl _) setters
        (Nat.le_refl _) (by omega) placed
    obtain ⟨restPosition, node, restPlaced⟩ :=
      calls .sendExpression afterSetters rest _ settersRest (depth + setterChildren.toList.length)
        (.inr ⟨Nat.le_trans (DerivesItems.lighter setters) heavy,
          small_of_node light _ treeMember⟩) derives
        (sendFollows rest depth _ (by
          simp [Placement.Allows, Placement.after, Placement.entry, PegExpression.keepsDepth])
          afterContinued) (by omega)
        (ChildrenLaid.first (show ChildrenStand tokens dialect
          (depth + setterChildren.toList.length) afterSetters [_] from sendStanding))
        settersPlaced
    have restHeavy : inputWeight rest ≤ weight := Nat.le_trans (DerivesItems.lighter derived) heavy
    have setterFails := setterAfter weight size calls rest restPosition depth
      (depth + setterChildren.toList.length) restHeavy
      (by simp [Placement.Allows, Placement.after, Placement.entry, PegExpression.keepsDepth])
      (by omega) afterContinued restPlaced
    have eventualFails := eventualAfter weight size calls rest restPosition depth
      (depth + setterChildren.toList.length) restHeavy
      (by simp [Placement.Allows, Placement.after, Placement.entry, PegExpression.keepsDepth])
      (by omega) afterContinued restPlaced
    refine ⟨restPosition, depth + setterChildren.toList.length, ?_, restPlaced⟩
    have evaluated := Evaluates.sequence (.cons (.star settersEvaluated)
      (.cons (.nonterminal node)
        (.cons (.throwing (rule := .expression) (.notFollowedBy setterFails))
          (.cons (.throwing (rule := .eventualSend) (.notFollowedBy eventualFails)) .nil))))
    simpa [DerivationForest.toList_append, DerivationForest.toList, NodeResult.lift,
      notFollowedByResult, throwingResult] using evaluated

/-- The children an outer send's level holds are inside its levels: the
word `outer`, and the type arguments after it. -/
theorem outer_children_inside {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.word "outer", .optional [.rule .typeArguments]] input
      middle children) :
    ∀ child ∈ children.toList,
      (!(child.leafToken.any fun token => !TokenCondition.isWord "outer" token)) = true := by
  cases derived with
  | terminal matched later =>
    rename_i token laterChildren
    have word : TokenCondition.isWord "outer" token = true := by
      cases matched with
      | whole accepted => simpa [Terminal.accepts] using accepted
    intro child member
    simp only [DerivationForest.toList, List.mem_cons] at member
    rcases member with rfl | inLater
    · simp [DerivationTree.leafToken, word]
    · cases later with
      | optionalPresent present final =>
        cases final
        cases present with
        | symbol derives final =>
          cases final
          obtain ⟨_, _, rfl⟩ := Derives.node_shape derives
          simp only [DerivationForest.append, DerivationForest.toList, List.mem_singleton]
            at inLater
          subst inLater
          rfl
      | optionalAbsent final =>
        cases final
        cases inLater

theorem takeWhile_length_ge {predicate : DerivationTree → Bool} :
    (first second : List DerivationTree) → (∀ element ∈ first, predicate element = true) →
      first.length ≤ (List.takeWhile predicate (first ++ second)).length
  | [], _, _ => Nat.zero_le _
  | head :: tail, second, all => by
    simp only [List.cons_append, List.takeWhile_cons, all head (List.mem_cons_self ..),
      ite_true, List.length_cons]
    exact Nat.succ_le_succ (takeWhile_length_ge tail second
      (fun element member => all element (List.mem_cons_of_mem _ member)))

theorem mem_take_append {element : DerivationTree} :
    {first second : List DerivationTree} → {count : Nat} → first.length ≤ count →
      element ∈ first → element ∈ (first ++ second).take count
  | [], _, _, _, absent => by cases absent
  | head :: tail, second, count + 1, long, member => by
    simp only [List.cons_append, List.take_succ_cons, List.mem_cons] at member ⊢
    rcases member with same | later
    · exact .inl same
    · exact .inr (mem_take_append (by simp at long; omega) later)
  | _ :: _, _, 0, long, _ => by simp at long

/-- An outer send's level reads one terminal, the word `outer`. -/
theorem outer_leaves {input middle : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect [.word "outer", .optional [.rule .typeArguments]] input
      middle children) :
    ∃ word, children.toList.filterMap DerivationTree.leafToken = [word] := by
  cases derived with
  | terminal matched later =>
    rename_i token laterChildren
    refine ⟨token, ?_⟩
    cases later with
    | optionalPresent present final =>
      cases final
      cases present with
      | symbol derives final =>
        cases final
        obtain ⟨_, _, rfl⟩ := Derives.node_shape derives
        simp [DerivationForest.append, DerivationForest.toList, DerivationTree.leafToken]
    | optionalAbsent final =>
      cases final
      simp [DerivationForest.toList, DerivationTree.leafToken]

/-- An outer send that breaks no condition by itself names a class that
is no reserved word, so that its name ends the level the count of
`insideCount` takes. -/
theorem outer_name_stops {levelChildren typeChildren : DerivationForest} {name word : GrammarToken}
    (levelLeaves : levelChildren.toList.filterMap DerivationTree.leafToken = [word])
    (unrefused : (localRefusals .outerSend 0 (levelChildren.append
      ((DerivationForest.cons (.leaf name) .nil).append typeChildren))).isEmpty = true) :
    (!(DerivationTree.leaf name).leafToken.any fun token =>
      !TokenCondition.isWord "outer" token) = false := by
  have notReserved : TokenCondition.isReservedWord name = false := by
    simp only [localRefusals, List.isEmpty_iff, List.append_eq_nil_iff] at unrefused
    have notRefused := unrefused.1
    split at notRefused
    · cases notRefused
    · rename_i refused
      simp only [reservedWordRefused, DerivationForest.leaves, DerivationForest.toList_append,
        DerivationForest.toList, List.filterMap_append, levelLeaves, List.filterMap_cons,
        DerivationTree.leafToken, List.cons_append, List.nil_append,
        List.getElem?_cons_succ, List.getElem?_cons_zero, reservedName, Option.any_some,
        Bool.not_eq_true] at refused
      exact refused
  have notOuter : TokenCondition.isWord "outer" name = false := by
    simp only [TokenCondition.isReservedWord, Bool.and_eq_false_iff] at notReserved
    simp only [TokenCondition.isWord, Bool.and_eq_false_iff]
    rcases notReserved with kindDiffers | notWord
    · exact .inl kindDiffers
    · right
      simp only [beq_eq_false_iff_ne]
      intro isOuter
      rw [isOuter] at notWord
      simp [Lexical.isReservedWord, reservedWords] at notWord
  simp [DerivationTree.leafToken, notOuter]

/-- An outer send's alternative reads what the relation derives: one
level around `outer` and its type arguments, the class name and its type
arguments beside it. -/
theorem outerSend_complete (calls : CallsComplete (grammarTable dialect) tokens dialect follow weight size)
    {expression : PegExpression}
    (found : (grammarTable dialect .outerSend).alternativesOf.1[0]? = some expression)
    (sites : Sites (grammarTable dialect) tokens dialect follow .outerSend Placement.entry
      expression [])
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect expression.items input rest children)
    (heavy : inputWeight input ≤ weight)
    (follows : follow .outerSend depth rest)
    (light : (DerivationTree.node .outerSend 0 children).walkWeight ≤ size)
    (bound : depth + nestingDepth (.node .outerSend 0 children) ≤ nestingLimit)
    (standing : Stands (validReadings tokens) dialect depth input (.node .outerSend 0 children))
    {position : Position} (placed : position.input tokens = input) :
    ∃ restPosition newDepth, Evaluates (grammarTable dialect) tokens expression position depth
      (.success children.toList.reverse restPosition newDepth) ∧
      restPosition.input tokens = rest := by
  simp only [grammarTable, PegExpression.alternativesOf, List.getElem?_cons_zero,
    Option.some.injEq] at found
  subst found
  have closed := (grammarTable_admits dialect).closed
  obtain ⟨afterLevel, levelChildren, laterChildren, levelPart, laterPart, rfl⟩ :=
    DerivesItems.split derived [.word "outer", .optional [.rule .typeArguments]]
      [.terminal .name, .optional [.rule .typeArguments]] rfl
  obtain ⟨afterName, nameChildren, typeChildren, namePart, typePart, rfl⟩ :=
    DerivesItems.split laterPart [.terminal .name] [.optional [.rule .typeArguments]] rfl
  simp only [Sites, SitesSequence] at sites
  obtain ⟨levelSites, nameSites, typeSites, -⟩ := sites
  have small := small_of_node light
  rw [DerivationForest.toList_append, DerivationForest.toList_append] at small
  have weightBound := nestingWeight_le_nestingDepth .outerSend 0
    (levelChildren.append (nameChildren.append typeChildren))
  simp only [nestingWeight] at weightBound
  have within : ¬ nestingLimit ≤ depth := by omega
  have counted : levelChildren.toList.length ≤ insideCount .outerSend 0
      (levelChildren.append (nameChildren.append typeChildren)).toList := by
    simp only [insideCount, DerivationForest.toList_append]
    exact takeWhile_length_ge _ _ (outer_children_inside levelPart)
  have levelShallow : ShallowAt (depth + 1) levelChildren.toList := by
    intro child member
    have inside := nestingDepth_inside_le (nonterminal := .outerSend) (alternative := 0)
      (children := levelChildren.append (nameChildren.append typeChildren)) (child := child)
      (by
        rw [DerivationForest.toList_append] at counted ⊢
        exact mem_take_append counted member)
    simp only [nestingWeight] at inside
    omega
  have laterShallow : ShallowAt depth (nameChildren.append typeChildren).toList := by
    intro child member
    have below := nestingDepth_le_of_mem (nonterminal := .outerSend) (alternative := 0)
      (children := levelChildren.append (nameChildren.append typeChildren)) (child := child)
      (by rw [DerivationForest.toList_append]; exact List.mem_append_right _ member)
    omega
  rw [DerivationForest.toList_append] at laterShallow
  have counted : insideCount .outerSend 0
      (levelChildren.append (nameChildren.append typeChildren)).toList =
        levelChildren.toList.length := by
    obtain ⟨word, levelLeaves⟩ := outer_leaves levelPart
    have unrefused := Stands.local standing
    cases namePart with
    | terminal matched final =>
      cases final
      have stops := outer_name_stops levelLeaves unrefused
      simp only [insideCount, DerivationForest.toList_append, DerivationForest.toList,
        List.singleton_append]
      exact takeWhile_length_of_stop stops _ _ (outer_children_inside levelPart)
  have childrenStanding := Stands.children standing
  rw [counted] at childrenStanding
  simp only [nestingWeight] at childrenStanding
  rw [DerivationForest.toList_append] at childrenStanding
  obtain ⟨levelLaid, laterLaid⟩ :=
    ChildrenLaid.split levelChildren (DerivesItems.consumes levelPart) childrenStanding
  rw [Nat.sub_self] at laterLaid
  have levelStanding : ChildrenStand tokens dialect (depth + 1) input levelChildren.toList :=
    ChildrenLaid.inside_all _ _ _ (Nat.le_refl _) levelLaid
  have laterStanding := ChildrenLaid.outside _ _ laterLaid
  rw [DerivationForest.toList_append] at laterStanding
  obtain ⟨nameStanding, typeStanding⟩ := ChildrenStand.split namePart laterStanding
  have typeContinued : Continued dialect follow .outerSend [] rest depth :=
    Continued.ofFollow follows
  have nameContinued := Continued.append typePart
    (fun child member => laterShallow child (List.mem_append_right _ member)) typeContinued
  have levelContinued := Continued.append namePart
    (fun child member => laterShallow child (List.mem_append_left _ member)) nameContinued
  obtain ⟨levelRest, levelEvaluated, levelPlaced⟩ :=
    Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth)
      (placement := Placement.entry.deeper)
      (by simp [Placement.Allows, Placement.deeper, Placement.entry])
      (expression := .sequence [.word "outer",
      .optional (.rule .typeArguments)]) rfl rfl levelSites levelPart heavy
      levelContinued
      (fun child member => small child (List.mem_append_left _ member)) levelShallow
      levelStanding placed
  obtain ⟨nameRest, nameEvaluated, namePlaced⟩ :=
    Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (expression := .throwing (.terminal .name) .outerSend)
      rfl rfl nameSites namePart (Nat.le_trans (DerivesItems.lighter levelPart) heavy) nameContinued
      (fun child member => small child (List.mem_append_right _ (List.mem_append_left _ member)))
      (fun child member => laterShallow child (List.mem_append_left _ member)) nameStanding
      levelPlaced
  obtain ⟨typeRest, typeEvaluated, typePlaced⟩ :=
    Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth)
      (placement := Placement.entry) (Placement.entry_allows depth)
      (expression := .optional (.rule .typeArguments))
      rfl rfl typeSites typePart
      (Nat.le_trans (DerivesItems.lighter namePart) (Nat.le_trans (DerivesItems.lighter levelPart)
        heavy)) typeContinued
      (fun child member => small child (List.mem_append_right _ (List.mem_append_right _ member)))
      (fun child member => laterShallow child (List.mem_append_right _ member)) typeStanding
      namePlaced
  refine ⟨typeRest, depth, ?_, typePlaced⟩
  have evaluated := Evaluates.sequence (.cons (.level within levelEvaluated)
    (.cons nameEvaluated (.cons typeEvaluated .nil)))
  simpa [DerivationForest.toList_append, levelResult] using evaluated

/-- An alternative that is no PEG point reads what its erased items
derive, by its shape: flat at the node's depth, one level around a flat
expression, or the expression's and the outer send's own. -/
theorem alternative_complete (calls : CallsComplete (grammarTable dialect) tokens dialect follow weight size)
    {nonterminal : Nonterminal} {alternative : Nat} {expression : PegExpression}
    (found : (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression)
    (sites : Sites (grammarTable dialect) tokens dialect follow nonterminal Placement.entry
      expression [])
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect expression.items input rest children)
    (heavy : inputWeight input ≤ weight)
    (follows : follow nonterminal depth rest)
    (light : (DerivationTree.node nonterminal alternative children).walkWeight ≤ size)
    (bound : depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit)
    (standing : Stands (validReadings tokens) dialect depth input
      (.node nonterminal alternative children))
    {position : Position} (placed : position.input tokens = input) :
    ∃ restPosition newDepth, Evaluates (grammarTable dialect) tokens expression position depth
      (.success children.toList.reverse restPosition newDepth) ∧
      restPosition.input tokens = rest := by
  have closed := (grammarTable_admits dialect).closed
  have repetitions := alternative_repetitionsRead found
  have continued : Continued dialect follow nonterminal [] rest depth :=
    Continued.ofFollow follows
  have small := small_of_node light
  by_cases isExpression : nonterminal = .expression
  · subst isExpression
    have zero : alternative = 0 := by
      rcases alternative with _ | alternative
      · rfl
      · simp [grammarTable, PegExpression.alternativesOf] at found
    subst zero
    exact expression_complete calls found sites derived heavy follows light bound standing placed
  by_cases isOuter : nonterminal = .outerSend
  · subst isOuter
    have zero : alternative = 0 := by
      rcases alternative with _ | alternative
      · rfl
      · simp [grammarTable, PegExpression.alternativesOf] at found
    subst zero
    exact outerSend_complete calls found sites derived heavy follows light bound standing placed
  have shape := grammarTable_nestingShape dialect found
  simp only [nestingShape, isExpression, isOuter, false_or, Bool.or_eq_true,
    Bool.and_eq_true, beq_iff_eq, decide_false, Bool.false_eq_true] at shape
  rw [← nestingWeight_of_ne_expression children isExpression] at shape
  rcases shape with ⟨_, flat⟩ | ⟨opened, wrapped⟩
  · obtain ⟨restPosition, evaluated, restPlaced⟩ :=
      Evaluates.complete_flat calls closed (by omega) (Placement.entry_allows depth) flat
        repetitions
        sites derived heavy continued small
        (shallow_of_flat_node bound) (Stands.flat_children standing (by omega)) placed
    exact ⟨restPosition, depth, evaluated, restPlaced⟩
  · have shallow := shallow_of_wrapped_node isOuter opened bound
    have wrappedStanding := Stands.wrapped_children standing isOuter opened
    have deep := nestingWeight_le_nestingDepth nonterminal alternative children
    rw [opened] at deep
    have within : ¬ nestingLimit ≤ depth := by omega
    rcases PegExpression.wrapped_cases wrapped with
      ⟨inner, rfl, flat⟩ | ⟨ahead, inner, rfl, flat⟩ | ⟨inner, ahead, rule, rfl, flat⟩
    · obtain ⟨restPosition, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth) (by simp
          [Placement.Allows, Placement.deeper, Placement.entry])
          (expression := inner) flat repetitions sites derived heavy
          continued small shallow wrappedStanding placed
      exact ⟨restPosition, depth, by simpa [levelResult] using Evaluates.level within evaluated,
        restPlaced⟩
    · simp only [Sites, SitesSequence] at sites
      obtain ⟨aheadSucceeds, innerSites, -⟩ := sites
      have innerDerived : DerivesItems dialect inner.items input rest children := by
        simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived
      obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated⟩ :=
        aheadSucceeds weight size calls input position depth depth heavy
          (Placement.entry_allows depth) (by omega)
          (Continued.append (first := inner.items ++ []) (by simpa using innerDerived)
            (ShallowAt.mono (Nat.le_succ depth) shallow) continued)
          placed
      simp only [PegExpression.repetitionsRead, PegExpression.allRepetitionsRead,
        Bool.and_eq_true, Bool.and_true] at repetitions
      obtain ⟨restPosition, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth) (by simp
          [Placement.Allows, Placement.after, Placement.deeper, Placement.entry,
          PegExpression.keepsDepth])
          (expression := inner) flat repetitions.2
          innerSites innerDerived heavy continued small shallow wrappedStanding placed
      refine ⟨restPosition, depth, ?_, restPlaced⟩
      have whole := Evaluates.sequence (.cons (.followedBy aheadEvaluated)
        (.cons (.level within evaluated) .nil))
      simpa [followedByResult, levelResult] using whole
    · simp only [Sites, SitesSequence] at sites
      obtain ⟨innerSites, aheadSucceeds, -⟩ := sites
      have innerDerived : DerivesItems dialect inner.items input rest children := by
        simpa [PegExpression.items, PegExpression.itemsOfSequence] using derived
      simp only [PegExpression.repetitionsRead, PegExpression.allRepetitionsRead,
        Bool.and_eq_true, Bool.and_true] at repetitions
      obtain ⟨restPosition, evaluated, restPlaced⟩ :=
        Evaluates.complete_flat calls closed (by omega) (ownerDepth := depth) (by simp
          [Placement.Allows, Placement.deeper, Placement.entry])
          (expression := inner) flat repetitions.1
          innerSites innerDerived heavy continued small shallow wrappedStanding placed
      obtain ⟨aheadChildren, aheadRest, aheadDepth, aheadEvaluated⟩ :=
        aheadSucceeds weight size calls rest restPosition depth depth
          (Nat.le_trans (DerivesItems.lighter innerDerived) heavy) (by simp [Placement.Allows, Placement.after,
          Placement.entry, PegExpression.keepsDepth]) (by omega) continued
          restPlaced
      refine ⟨restPosition, depth, ?_, restPlaced⟩
      have whole := Evaluates.sequence (.cons (.level within evaluated)
        (.cons (.throwing (rule := rule) (.followedBy aheadEvaluated)) .nil))
      simpa [followedByResult, levelResult, throwingResult] using whole

end Node

/-! ## Every node -/

section Calls

variable {tokens : Array GrammarToken} {dialect : Dialect} {follow : Follow}

/-- The obligations at a nonterminal's alternatives that are no PEG
point: each alternative's own, and its exclusion by every alternative
before it. -/
def NodeSites (dialect : Dialect) (tokens : Array GrammarToken) (follow : Follow)
    (nonterminal : Nonterminal) : Prop :=
  ∀ alternative expression,
    (grammarTable dialect nonterminal).alternativesOf.1[alternative]? = some expression →
      pegPoint nonterminal alternative = false →
        Sites (grammarTable dialect) tokens dialect follow nonterminal Placement.entry
            expression [] ∧
          ∀ earlier earlierExpression, earlier < alternative →
            (grammarTable dialect nonterminal).alternativesOf.1[earlier]? = some earlierExpression →
              Excludes (grammarTable dialect) tokens dialect follow nonterminal
                Placement.entry
                (grammarTable dialect nonterminal).alternativesOf.2 earlierExpression expression []

/-- Completeness at a PEG point, where the relation states the PEG's
decision as a premise of its own: the node reads what the relation
derives through the alternative, given completeness below it -- on an
input no heavier than the tokens, the inputs their parse reaches,
where the readings the negative premises consult are bounded
(`validReadings`). -/
def PointComplete (dialect : Dialect) (tokens : Array GrammarToken)
    (follow : Follow) (nonterminal : Nonterminal) (alternative : Nat) : Prop :=
  ∀ weight size, weight ≤ inputWeight tokens.toList →
    CallsComplete (grammarTable dialect) tokens dialect follow weight size →
    ∀ input rest children position depth, inputWeight input ≤ weight →
      (DerivationTree.node nonterminal alternative children).walkWeight ≤ size →
        Derives dialect nonterminal input rest (.node nonterminal alternative children) →
          follow nonterminal depth rest →
            depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit →
              Stands (validReadings tokens) dialect depth input
                (.node nonterminal alternative children) →
              position.input tokens = input →
                ∃ restPosition, EvaluatesNode (grammarTable dialect) tokens nonterminal position
                  depth (.success (.node nonterminal alternative children) restPosition) ∧
                  restPosition.input tokens = rest

/-- What strong completeness still needs: the obligations at every
alternative that is no PEG point, and completeness at every PEG point. -/
structure CompletenessObligations (dialect : Dialect) (tokens : Array GrammarToken)
    (follow : Follow) : Prop where
  sites : ∀ nonterminal, NodeSites dialect tokens follow nonterminal
  points : ∀ nonterminal alternative, pegPoint nonterminal alternative = true →
    PointComplete dialect tokens follow nonterminal alternative

/-- A nonterminal's production reaches the alternative a derivation
takes: every alternative before it declines, as a plain or a labeled
choice hands on. -/
theorem EvaluatesAlternatives.reach {table : Nonterminal → PegExpression}
    {nonterminal : Nonterminal} {alternatives : List PegExpression} {labeled : Bool}
    {position : Position} {depth newDepth : Nat} {target : Nat} {chosen : PegExpression}
    {children : List DerivationTree} {rest : Position}
    (found : alternatives[target]? = some chosen)
    (evaluated : Evaluates table tokens chosen position depth (.success children rest newDepth))
    (declined : ∀ earlier earlierExpression, earlier < target →
      alternatives[earlier]? = some earlierExpression →
        ∃ result, Evaluates table tokens earlierExpression position depth result ∧
          Declines labeled result) :
    ∀ count alternative pending, alternative + count = target →
      EvaluatesAlternatives table tokens nonterminal alternatives labeled alternative pending
        position depth (.success (.node nonterminal target (.ofReversed children .nil)) rest) := by
  intro count
  induction count with
  | zero =>
    intro alternative pending reached
    simp only [Nat.add_zero] at reached
    subst reached
    exact .succeeded found evaluated
  | succ count inductionHypothesis =>
    intro alternative pending reached
    have below : alternative < target := by omega
    have inside : alternative < alternatives.length := by
      have := (List.getElem?_eq_some_iff.mp found).1
      omega
    obtain ⟨earlierExpression, earlierFound⟩ :
        ∃ expression, alternatives[alternative]? = some expression :=
      ⟨_, List.getElem?_eq_getElem inside⟩
    obtain ⟨result, earlierEvaluated, declines⟩ :=
      declined alternative earlierExpression below earlierFound
    have notLast : (alternative + 1 == alternatives.length) = false := by
      have := (List.getElem?_eq_some_iff.mp found).1
      simp only [beq_eq_false_iff_ne]
      omega
    cases labeled with
    | false =>
      simp only [Declines] at declines
      subst declines
      exact .next earlierFound earlierEvaluated rfl (by simp [afterFailure, notLast])
        (inductionHypothesis (alternative + 1) pending (by omega))
    | true =>
      cases failedIs : result.failed with
      | none => exact absurd failedIs declines
      | some failed =>
        exact .next (held := pending.or failed) earlierFound earlierEvaluated failedIs
          (by simp [afterFailure, notLast])
          (inductionHypothesis (alternative + 1) _ (by omega))

/-- A node through an alternative that is no PEG point reads what the
relation derives. -/
theorem node_complete {size depth : Nat}
    (calls : CallsComplete (grammarTable dialect) tokens dialect follow weight size)
    {nonterminal : Nonterminal} (sites : NodeSites dialect tokens follow nonterminal)
    {alternative : Nat} {children : DerivationForest} {input rest : List GrammarToken}
    {position : Position} (plain : pegPoint nonterminal alternative = false)
    (derived : Derives dialect nonterminal input rest (.node nonterminal alternative children))
    (heavy : inputWeight input ≤ weight)
    (follows : follow nonterminal depth rest)
    (light : (DerivationTree.node nonterminal alternative children).walkWeight ≤ size)
    (bound : depth + nestingDepth (.node nonterminal alternative children) ≤ nestingLimit)
    (standing : Stands (validReadings tokens) dialect depth input
      (.node nonterminal alternative children))
    (placed : position.input tokens = input) :
    ∃ restPosition, EvaluatesNode (grammarTable dialect) tokens nonterminal position depth
      (.success (.node nonterminal alternative children) restPosition) ∧
      restPosition.input tokens = rest := by
  obtain ⟨expression, found, items⟩ := items_of_derives derived plain
  have exclusionStanding : ∀ {earlier : Nat}, earlier < alternative →
      ChildrenStand tokens dialect (expression.childDepth depth) input children.toList := by
    intro earlier below
    have notFirst : alternative ≠ 0 := by omega
    have notExpression : nonterminal ≠ .expression := by
      rintro rfl
      rcases alternative with _ | alternative
      · exact notFirst rfl
      · simp [grammarTable, PegExpression.alternativesOf] at found
    have notOuter : nonterminal ≠ .outerSend := by
      rintro rfl
      rcases alternative with _ | alternative
      · exact notFirst rfl
      · simp [grammarTable, PegExpression.alternativesOf] at found
    exact Stands.alternative_children found notExpression notOuter standing
  obtain ⟨alternativeSites, exclusions⟩ := sites alternative expression found plain
  obtain ⟨restPosition, newDepth, evaluated, restPlaced⟩ :=
    alternative_complete calls found alternativeSites items heavy follows light bound standing
      placed
  have reached := EvaluatesAlternatives.reach (nonterminal := nonterminal) found evaluated
    (fun earlier earlierExpression below earlierFound =>
      exclusions earlier earlierExpression below earlierFound weight size calls input rest children
        position depth depth restPosition newDepth heavy (Placement.entry_allows depth) (by omega)
        items (small_of_node light) (shallow_of_flat_node bound) (exclusionStanding below)
        (Continued.ofFollow follows) placed evaluated restPlaced)
    alternative 0 none (Nat.zero_add _)
  rw [DerivationForest.ofReversed_reverse_toList] at reached
  exact ⟨restPosition, reached, restPlaced⟩

/-- Strong completeness, from the obligations: where the relation
derives a nonterminal, leaving an input its follow allows, nesting
within the limit from where it is entered and standing there
(`Stands`), the PEG reads the same tree
and leaves the same input -- by induction on the input's weight, up to
the tokens' own, and within one weight on the tree's. -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
theorem calls_complete (obligations : CompletenessObligations dialect tokens follow) :
    ∀ weight, weight ≤ inputWeight tokens.toList →
      ∀ size, CallsComplete (grammarTable dialect) tokens dialect follow weight size := by
  intro weight
  induction weight using Nat.strongRecOn with
  | _ weight lighterHypothesis =>
    intro bounded size
    induction size with
    | zero =>
      intro nonterminal input rest tree position depth below derived follows bound standing placed
      rcases below with lighter | ⟨_, small⟩
      · exact lighterHypothesis _ lighter (by omega) (tree.walkWeight + 1) nonterminal input rest tree
          position depth (.inr ⟨Nat.le_refl _, Nat.lt_succ_self _⟩) derived follows bound
          standing placed
      · omega
    | succ size inductionHypothesis =>
      intro nonterminal input rest tree position depth below derived follows bound standing placed
      rcases below with lighter | ⟨heavy, small⟩
      · exact lighterHypothesis _ lighter (by omega) (tree.walkWeight + 1) nonterminal input rest tree
          position depth (.inr ⟨Nat.le_refl _, Nat.lt_succ_self _⟩) derived follows bound
          standing placed
      obtain ⟨alternative, children, rfl⟩ := derived.node_shape
      have light : (DerivationTree.node nonterminal alternative children).walkWeight ≤ size := by
        omega
      cases point : pegPoint nonterminal alternative with
      | true =>
        exact obligations.points nonterminal alternative point weight size bounded
          inductionHypothesis
          input rest children position depth heavy light derived follows bound standing placed
      | false =>
        exact node_complete inductionHypothesis (obligations.sites nonterminal) point derived
          heavy follows light bound standing placed

end Calls

/-! ## The reference parser's completeness -/

section Parse

/-- A walk over forests no node of which breaks a condition finds
none. -/
theorem firstConditionWalk_unrefused (pending : List DerivationForest)
    (best : Option (Nat × RefusalRule)) (isNone : best = none)
    (unrefused : ∀ forest ∈ pending, forest.unrefusedNodes = true) :
    firstConditionWalk pending best = none := by
  fun_induction firstConditionWalk pending best with
  | case1 best => exact isNone
  | case2 later best inductionHypothesis =>
    exact inductionHypothesis isNone fun forest member =>
      unrefused forest (List.mem_cons_of_mem _ member)
  | case3 token tail later best inductionHypothesis =>
    refine inductionHypothesis isNone fun forest member => ?_
    cases member with
    | head =>
      have head := unrefused _ (List.mem_cons_self ..)
      simpa [DerivationForest.unrefusedNodes, DerivationTree.unrefusedNodes] using head
    | tail _ inLater => exact unrefused forest (List.mem_cons_of_mem _ inLater)
  | case4 nonterminal alternative children tail later best kept inductionHypothesis =>
    have head := unrefused _ (List.mem_cons_self ..)
    simp only [DerivationForest.unrefusedNodes, DerivationTree.unrefusedNodes,
      Bool.and_eq_true, List.isEmpty_iff] at head
    obtain ⟨⟨noRules, childrenUnrefused⟩, tailUnrefused⟩ := head
    refine inductionHypothesis ?_ fun forest member => ?_
    · simp only [kept, noRules, List.foldl_nil]
      exact isNone
    simp only [List.mem_cons] at member
    rcases member with rfl | rfl | inLater
    · exact childrenUnrefused
    · exact tailUnrefused
    · exact unrefused forest (List.mem_cons_of_mem _ inLater)

mutual

/-- A tree that breaks no condition breaks none by a node of its own. -/
theorem DerivationTree.unrefusedNodes_of_unrefused :
    (tree : DerivationTree) → (∀ refusal, ¬ Refuses tree refusal) → tree.unrefusedNodes = true
  | .leaf _, _ => rfl
  | .node nonterminal alternative children, unrefused => by
    simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true, List.isEmpty_iff]
    refine ⟨?_, DerivationForest.unrefusedNodes_of_unrefused children
      fun refusal refused => unrefused refusal (.within refused)⟩
    cases rules : localRefusals nonterminal alternative children with
    | nil => rfl
    | cons rule _ =>
      exact absurd (.here (rules ▸ List.mem_cons_self ..)) (unrefused ⟨rule⟩)

/-- A forest that breaks no condition breaks none by a node of its
own. -/
theorem DerivationForest.unrefusedNodes_of_unrefused :
    (children : DerivationForest) → (∀ refusal, ¬ RefusesAmong children refusal) →
      children.unrefusedNodes = true
  | .nil, _ => rfl
  | .cons head tail, unrefused => by
    simp only [DerivationForest.unrefusedNodes, Bool.and_eq_true]
    exact ⟨DerivationTree.unrefusedNodes_of_unrefused head
        fun refusal refused => unrefused refusal (.head refused),
      DerivationForest.unrefusedNodes_of_unrefused tail
        fun refusal refused => unrefused refusal (.tail refused)⟩

end

/-- A well-formed tree has no first condition, and nests within the
limit. -/
theorem WellFormed.firstCondition_none {tree : DerivationTree} (wellFormed : WellFormed tree) :
    firstCondition tree = none ∧ nestingDepth tree ≤ nestingLimit := by
  cases wellFormed with
  | intro unrefused =>
    refine ⟨?_, Nat.le_of_not_lt fun deep => unrefused _ (.tooDeep deep)⟩
    unfold firstCondition
    rw [firstConditionWalk_unrefused _ _ rfl]
    · rfl
    intro forest member
    simp only [List.mem_singleton] at member
    subst member
    simp only [DerivationForest.unrefusedNodes, Bool.and_true]
    exact DerivationTree.unrefusedNodes_of_unrefused tree unrefused

/-- Strong completeness of the reference parser, from the obligations:
where the tokens have a valid tree, `parse` accepts them with it. The
obligations are asked of a follow that allows the end-of-input token
after the start symbol. The tree stands at depth 0 on the tokens: the
placement and the nodes' conditions `Valid` gives are handed to
`CallsComplete`, so that `PointComplete` at the class declaration's and
the slot section's second alternatives holds the node's negative
premise (decision 39). -/
-- spec: syntax.peg
theorem parse_complete_of {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {tree : DerivationTree} {follow : Follow}
    (obligations : CompletenessObligations dialect tokens.toArray
      follow)
    (ends : ∀ last : GrammarToken, last.kind = .endOfInput → follow start 0 [last])
    (valid : Valid dialect start tokens tree) :
    ∃ last, parse dialect start tokens = .success tree [last] := by
  obtain ⟨_, last, isEnd, derived, placedTree, wellFormed⟩ := valid
  obtain ⟨noCondition, shallow⟩ := wellFormed.firstCondition_none
  have standing : Stands (validReadings tokens.toArray) dialect 0 tokens tree := by
    refine ⟨by simpa [validReadings] using placedTree, ?_⟩
    cases wellFormed with
    | intro unrefused => exact DerivationTree.unrefusedNodes_of_unrefused tree unrefused
  obtain ⟨restPosition, node, restPlaced⟩ :=
    calls_complete obligations (inputWeight tokens) (by simp) (tree.walkWeight + 1) start tokens
      [last] tree
      ⟨[], 0⟩ 0 (.inr ⟨Nat.le_refl _, Nat.lt_succ_self _⟩) derived (ends last isEnd)
      (by omega) standing (by simp [Position.input])
  have stepped := evaluatesNode_eq_step node
  refine ⟨last, ?_⟩
  unfold parse parseNonterminal
  dsimp only
  generalize step (grammarTable dialect) grammarRank grammarTop tokens.toArray start
      (grammarTable dialect start).alternativesOf.1 (grammarTable dialect start).alternativesOf.2
      (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 = outcome at stepped ⊢
  cases outcome with
  | success parsedTree parsedRest remaining =>
    simp only [NodeOutcome.result, NodeResult.success.injEq] at stepped
    obtain ⟨rfl, rfl⟩ := stepped
    simp [restPlaced, isEnd, noCondition]
  | failure => simp [NodeOutcome.result] at stepped
  | thrown rule => simp [NodeOutcome.result] at stepped

end Parse

end FormalModel.Grammar
