import FormalModel.Grammar.Conditions
import FormalModel.Grammar.Levels

/-!
# The levels of readings agree above the input's weight

`docs/design/formal-model.md`, "The negative premises answered": a
negative premise consults the readings one level down
(`readingsBelow`), and those readings' own premises the level below
that. Every reading a premise consults goes through the first
alternative of the class declaration or the slot section, whose first
child is a terminal, so every premise inside it stands on a strictly
lighter input. The levels therefore agree wherever both lie above the
input's weight (`placed_levels_agree`): which level a premise consults
matters only below the input's weight.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-- An optional part made of one terminal, then a terminal: whatever the
derivation does with the optional part, its first child is a leaf. -/
theorem DerivesItems.leaf_head_of_optional_terminal {dialect : Dialect}
    {optionalTerminal terminal : Terminal} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derived : DerivesItems dialect
      (.optional [.terminal optionalTerminal] :: .terminal terminal :: items) input rest children) :
    ∃ token tail, children = .cons (.leaf token) tail := by
  cases derived with
  | optionalPresent present later =>
    cases present with
    | terminal matched done =>
      cases done
      exact ⟨_, _, rfl⟩
  | optionalAbsent later =>
    cases later with
    | terminal matched _ => exact ⟨_, _, rfl⟩

/-- A reading through the first alternative of a nonterminal with a
negative premise begins with a terminal: the class declaration's access
modifier or `class`, the slot section's bar. -/
theorem Derives.first_alternative_leaf_head {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {children : DerivationForest}
    (negative : hasNegativePremise nonterminal 1 = true)
    (derived : Derives dialect nonterminal input rest (.node nonterminal 0 children)) :
    ∃ token tail, children = .cons (.leaf token) tail := by
  cases nonterminal <;> simp only [hasNegativePremise, reduceCtorEq] at negative
  · cases derived with
    | classDeclarationWithFactory items => exact DerivesItems.leaf_head_of_optional_terminal items
    | classDeclarationNext items => exact DerivesItems.leaf_head_of_optional_terminal items
  · cases derived with
    | slotSectionSimultaneous items =>
      cases items with
      | terminal _ _ => exact ⟨_, _, rfl⟩
    | slotSectionSimultaneousNext items =>
      cases items with
      | terminal _ _ => exact ⟨_, _, rfl⟩

/-- What follows a leading leaf is strictly lighter than the input it
was consumed from. -/
theorem consumeAll_leaf_lighter {input rest : List GrammarToken} {token : GrammarToken}
    (consumed : consumeAll dialect input (DerivationTree.leaf token).frontier = some rest) :
    inputWeight rest < inputWeight input := by
  simp only [DerivationTree.frontier, consumeAll] at consumed
  cases terminalConsumed : consumeTerminal dialect input token with
  | none => rw [terminalConsumed] at consumed; cases consumed
  | some afterToken =>
    rw [terminalConsumed] at consumed
    simp only [Option.bind_some, Option.some.injEq] at consumed
    subst consumed
    exact consumeTerminal_lighter terminalConsumed

/-- What agreeing levels give at an input no heavier than `bound`: the
placement over one level of readings is the placement over another,
for a tree and for a forest, wherever both levels lie above `bound`. -/
def LevelsAgree (bound : Nat) : Prop :=
  ∀ level otherLevel, bound < level → bound < otherLevel →
    (∀ dialect depth input tree, inputWeight input ≤ bound →
      Placed (readingsBelow level) dialect depth input tree →
        Placed (readingsBelow otherLevel) dialect depth input tree) ∧
    (∀ dialect insideDepth outsideDepth inside input children, inputWeight input ≤ bound →
      PlacedChildren (readingsBelow level) dialect insideDepth outsideDepth inside input children →
        PlacedChildren (readingsBelow otherLevel) dialect insideDepth outsideDepth inside input
          children)

section Agree

variable {bound level otherLevel : Nat}

/-- A premise's consultation agrees between the levels: a reading through
the first alternative is placed over the level below the one, given
agreement at every lighter bound, exactly when over the level below the
other, since every child after its first leaf stands strictly lighter. -/
theorem firstAlternativeTooDeep_agree (lighter : ∀ smaller < bound, LevelsAgree smaller)
    (above : bound < level) (otherAbove : bound < otherLevel) {dialect : Dialect}
    {nonterminal : Nonterminal} {depth : Nat} {input : List GrammarToken}
    (light : inputWeight input ≤ bound) (negative : hasNegativePremise nonterminal 1 = true)
    (tooDeep : FirstAlternativeTooDeep (readingsBelow level) dialect nonterminal depth input) :
    FirstAlternativeTooDeep (readingsBelow otherLevel) dialect nonterminal depth input := by
  intro after children reading
  obtain ⟨otherBelow, rfl⟩ : ∃ below, otherLevel = below + 1 := ⟨otherLevel - 1, by omega⟩
  obtain ⟨below, rfl⟩ : ∃ below, level = below + 1 := ⟨level - 1, by omega⟩
  obtain ⟨derived, placed⟩ := reading
  apply tooDeep after children
  refine ⟨derived, fun premise => absurd premise (by
    cases nonterminal <;> simp [hasNegativePremise]), ?_⟩
  obtain ⟨token, tail, rfl⟩ := derived.first_alternative_leaf_head negative
  obtain ⟨-, rest, consumed, tailPlaced⟩ := placed.2
  have restLighter := consumeAll_leaf_lighter consumed
  exact ⟨trivial, rest, consumed,
    ((lighter (inputWeight rest) (by omega)) otherBelow below (by omega) (by omega)).2 _ _ _ _
      _ _ (Nat.le_refl _) tailPlaced⟩

mutual

/-- A tree's placement agrees between the levels. -/
theorem Placed.agree (lighter : ∀ smaller < bound, LevelsAgree smaller)
    (above : bound < level) (otherAbove : bound < otherLevel) {dialect : Dialect} :
    (depth : Nat) → (input : List GrammarToken) → (tree : DerivationTree) →
      inputWeight input ≤ bound →
      Placed (readingsBelow level) dialect depth input tree →
        Placed (readingsBelow otherLevel) dialect depth input tree
  | _, _, .leaf _, _, _ => trivial
  | depth, input, .node nonterminal alternative children, light, ⟨premise, childrenPlaced⟩ =>
    ⟨fun negative => by
      have firstNegative : hasNegativePremise nonterminal 1 = true := by
        cases nonterminal <;> cases alternative <;> simp_all [hasNegativePremise]
      exact firstAlternativeTooDeep_agree lighter above otherAbove light firstNegative
        (premise negative),
      PlacedChildren.agree lighter above otherAbove _ _ _ input children light childrenPlaced⟩

/-- A forest's placement agrees between the levels. -/
theorem PlacedChildren.agree (lighter : ∀ smaller < bound, LevelsAgree smaller)
    (above : bound < level) (otherAbove : bound < otherLevel) {dialect : Dialect} :
    (insideDepth outsideDepth inside : Nat) → (input : List GrammarToken) →
      (children : DerivationForest) → inputWeight input ≤ bound →
      PlacedChildren (readingsBelow level) dialect insideDepth outsideDepth inside input children →
        PlacedChildren (readingsBelow otherLevel) dialect insideDepth outsideDepth inside input
          children
  | _, _, _, _, .nil, _, _ => trivial
  | insideDepth, outsideDepth, inside, input, .cons head tail, light,
      ⟨headPlaced, after, consumed, tailPlaced⟩ =>
    ⟨Placed.agree lighter above otherAbove _ input head light headPlaced, after, consumed,
      PlacedChildren.agree lighter above otherAbove insideDepth outsideDepth (inside - 1) after
        tail (Nat.le_trans (consumeAll_lighter _ consumed) light) tailPlaced⟩

end

end Agree

/-- The levels of readings agree at every bound. -/
theorem levelsAgree : ∀ bound, LevelsAgree bound := by
  intro bound
  induction bound using Nat.strongRecOn with
  | _ bound lighter =>
    intro level otherLevel above otherAbove
    exact ⟨fun _ depth input tree light placed =>
        Placed.agree lighter above otherAbove depth input tree light placed,
      fun _ insideDepth outsideDepth inside input children light placed =>
        PlacedChildren.agree lighter above otherAbove insideDepth outsideDepth inside input
          children light placed⟩

/-- A reading through the first alternative of a nonterminal with a
negative premise, placed over a level no lower than its input's weight,
is placed over every other such level: its children after the first
leaf stand strictly lighter. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
theorem placed_levels_agree {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {children : DerivationForest} {depth level otherLevel : Nat}
    (negative : hasNegativePremise nonterminal 1 = true)
    (derived : Derives dialect nonterminal input rest (.node nonterminal 0 children))
    (above : inputWeight input ≤ level) (otherAbove : inputWeight input ≤ otherLevel)
    (placed : Placed (readingsBelow level) dialect depth input (.node nonterminal 0 children)) :
    Placed (readingsBelow otherLevel) dialect depth input (.node nonterminal 0 children) := by
  refine ⟨fun premise => absurd premise (by cases nonterminal <;> simp [hasNegativePremise]), ?_⟩
  obtain ⟨token, tail, rfl⟩ := derived.first_alternative_leaf_head negative
  obtain ⟨-, rest, consumed, tailPlaced⟩ := placed.2
  have restLighter := consumeAll_leaf_lighter consumed
  exact ⟨trivial, rest, consumed,
    (levelsAgree (inputWeight rest) level otherLevel (by omega) (by omega)).2 _ _ _ _ _ _
      (Nat.le_refl _) tailPlaced⟩

end FormalModel.Grammar
