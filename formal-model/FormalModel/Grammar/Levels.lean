import FormalModel.Grammar.Weight

/-!
# A derivation reads its frontier, each terminal lightening the input

The facts about a derivation's input that the placement and the
reference parser's theorems rest on (`docs/design/formal-model.md`,
"The grammar as a declarative relation"):

- **a terminal read lowers the weight** (`Matches.lighter`): the
  measure is the input's weight (`inputWeight`), each terminal the
  square of its byte width and one; a terminal read whole lowers it by
  its own weight, and a split, whose pieces after the first cover the
  split token's other bytes, each at least one, lowers it too, however
  many terminals the split leaves. So every reading a negative premise
  consults inside a reading stands on a lighter input, and the levels
  of readings (`readingsBelow`) end below the input's weight;
- **a derivation reads its frontier** (`Derives.consumes`): a
  derivation from `input` leaves `rest` after the terminals of its
  tree, read one after another (`consumeAll`), so that the placement's
  walk (`Placed`) stands each child on the input the derivation read it
  from; and it leaves no heavier a rest than its input
  (`Derives.lighter`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## A terminal read lowers the weight -/

/-- Terminals that stand one after another from `position` to `stop`,
each at least one byte wide, weigh at most the square of the bytes they
cover, and the bytes. -/
theorem touchesThrough_weight :
    ∀ {position stop : Nat} {tokens : List GrammarToken},
    touchesThrough position stop tokens = true →
      position ≤ stop ∧
        inputWeight tokens ≤ (stop - position) * (stop - position) + (stop - position)
  | position, stop, [], touches => by
    simp only [touchesThrough, beq_iff_eq] at touches
    subst touches
    simp [inputWeight]
  | position, stop, token :: tokens, touches => by
    simp only [touchesThrough, Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at touches
    obtain ⟨⟨⟨starts, _⟩, longer⟩, rest⟩ := touches
    obtain ⟨ordered, lighter⟩ := touchesThrough_weight rest
    subst starts
    refine ⟨by omega, ?_⟩
    simp only [inputWeight, tokenWeight]
    have whole : stop - token.start = (token.stop - token.start) + (stop - token.stop) := by
      omega
    rw [whole]
    have expand : ((token.stop - token.start) + (stop - token.stop)) *
        ((token.stop - token.start) + (stop - token.stop)) =
        (token.stop - token.start) * (token.stop - token.start) +
          2 * ((token.stop - token.start) * (stop - token.stop)) +
          (stop - token.stop) * (stop - token.stop) := by
      rw [Nat.add_mul, Nat.mul_add, Nat.mul_add, Nat.mul_comm (stop - token.stop)
        (token.stop - token.start)]
      omega
    rw [expand]
    omega

/-- The pieces a split leaves after its first terminal weigh less than
the token it split: they cover the token's bytes after the first, each
at least one byte wide. So the interpreter's check that a split lowers
the weight never refuses a split (`readTerminal`). -/
theorem splitAfterFirst_lighter {kind : TokenKind} {character : Char}
    {token first : GrammarToken} {more : List GrammarToken}
    (split : splitAfterFirst dialect kind character token = some (first, more)) :
    inputWeight more < tokenWeight token := by
  unfold splitAfterFirst at split
  split at split
  · split at split
    · split at split
      · split at split
        · rename_i checks
          simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, madeRest⟩ := split
          subst madeRest
          simp only [Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
            beq_iff_eq] at checks
          obtain ⟨⟨_, touches⟩, _⟩ := checks
          obtain ⟨ordered, lighter⟩ := touchesThrough_weight touches
          unfold tokenWeight
          have width : token.stop - token.start = (token.stop - (token.start + 1)) + 1 := by
            omega
          rw [width, Nat.add_mul, Nat.mul_add, Nat.mul_one, Nat.one_mul]
          omega
        · cases split
      · cases split
    · cases split
  · cases split

/-- A split of either kind weighs less than the token it split. -/
theorem Terminal.split_lighter {terminal : Terminal} {token first : GrammarToken}
    {more : List GrammarToken} (split : terminal.split dialect token = some (first, more)) :
    inputWeight more < tokenWeight token := by
  cases terminal with
  | closingAngle =>
    simp only [Terminal.split, splitClosingAngle] at split
    split at split
    · split at split
      · rename_i made madeRest splitAfter
        split at split
        · simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, rfl⟩ := split
          exact splitAfterFirst_lighter splitAfter
        · cases split
      · cases split
    · cases split
  | expectedBar =>
    simp only [Terminal.split, splitDoubleBar] at split
    split at split
    · split at split
      · rename_i made madeRest splitAfter
        split at split
        · simp only [Option.some.injEq, Prod.mk.injEq] at split
          obtain ⟨_, rfl⟩ := split
          exact splitAfterFirst_lighter splitAfter
        · cases split
      · cases split
    · cases split
  | _ => simp [Terminal.split] at split

/-- A terminal read, whole or split, lowers the input's weight. -/
theorem Matches.lighter {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} :
    Matches dialect terminal input after token → inputWeight after < inputWeight input
  | .whole _ => by
    simp only [inputWeight, tokenWeight]
    omega
  | .closingAngleSplit split => by
    have lighter := Terminal.split_lighter (terminal := .closingAngle) split
    simp only [inputWeight, inputWeight_append]
    omega
  | .expectedBarSplit split => by
    have lighter := Terminal.split_lighter (terminal := .expectedBar) split
    simp only [inputWeight, inputWeight_append]
    omega

/-! ## A derivation reads its frontier -/

/-- A terminal read whole or split leaves what `consumeTerminal`
answers. -/
theorem consumeTerminal_of_matches {terminal : Terminal} {input after : List GrammarToken}
    {token : GrammarToken} : Matches dialect terminal input after token →
      consumeTerminal dialect input token = some after
  | .whole _ => by simp [consumeTerminal]
  | .closingAngleSplit (token := split) (first := first) splitIs => by
    obtain ⟨splitKind, firstKind, _⟩ := splitClosingAngle_covers splitIs
    have differ : split ≠ first := fun same => by
      rw [same, firstKind] at splitKind
      cases splitKind
    simp [consumeTerminal, differ, splitIs]
  | .expectedBarSplit (token := split) (first := first) splitIs => by
    obtain ⟨splitKind, firstKind, _⟩ := splitDoubleBar_covers splitIs
    have differ : split ≠ first := fun same => by
      rw [same, firstKind] at splitKind
      cases splitKind
    have noAngle : splitClosingAngle dialect split = none := by
      simp [splitClosingAngle, splitKind]
    simp [consumeTerminal, differ, noAngle, splitIs]

theorem consumeAll_append (first second : List GrammarToken) :
    ∀ input, consumeAll dialect input (first ++ second) =
      (consumeAll dialect input first).bind (consumeAll dialect · second) := by
  induction first with
  | nil => intro input; rfl
  | cons terminal later inductionHypothesis =>
    intro input
    simp only [List.cons_append, consumeAll]
    cases consumeTerminal dialect input terminal with
    | none => rfl
    | some after => exact inductionHypothesis after

theorem DerivationForest.frontier_append :
    (first second : DerivationForest) → (first.append second).frontier =
      first.frontier ++ second.frontier
  | .nil, _ => rfl
  | .cons head tail, second => by
    simp [DerivationForest.append, DerivationForest.frontier,
      DerivationForest.frontier_append tail second]

/-- A derivation from `input` leaves `rest` after the terminals of its
tree, read one after another: the tree's frontier is what it read. -/
theorem Derives.consumes {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    consumeAll dialect input tree.frontier = some rest := by
  induction derivation using Derives.rec
    (motive_2 := fun dialect _ input rest children _ =>
      consumeAll dialect input children.frontier = some rest)
  case done => rfl
  case terminal matched _ later =>
    simp [DerivationForest.frontier, DerivationTree.frontier, consumeAll,
      consumeTerminal_of_matches matched, later]
  case symbol _ _ derives later =>
    simp [DerivationForest.frontier, consumeAll_append, derives, later]
  case optionalPresent _ _ present later =>
    simp [DerivationForest.frontier_append, consumeAll_append, present, later]
  all_goals first | rfl | assumption | simpa only [DerivationTree.frontier]

/-- The parts of an alternative leave `rest` after their children's
terminals. -/
theorem DerivesItems.consumes {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems dialect items input rest children) :
    consumeAll dialect input children.frontier = some rest := by
  induction derivation using DerivesItems.rec (motive_1 := fun _ _ _ _ _ _ => True)
  case done => rfl
  case terminal matched _ later =>
    simp [DerivationForest.frontier, DerivationTree.frontier, consumeAll,
      consumeTerminal_of_matches matched, later]
  case symbol derives _ _ later =>
    simp [DerivationForest.frontier, consumeAll_append, derives.consumes, later]
  case optionalPresent _ _ present later =>
    simp [DerivationForest.frontier_append, consumeAll_append, present, later]
  all_goals first | trivial | assumption

/-! ## A derivation leaves no heavier a rest -/

/-- What a terminal read leaves weighs less than what it was read from:
the token itself, or the pieces of its split after the first. -/
theorem consumeTerminal_lighter {input after : List GrammarToken} {terminal : GrammarToken}
    (consumed : consumeTerminal dialect input terminal = some after) :
    inputWeight after < inputWeight input := by
  cases input with
  | nil => cases consumed
  | cons token later =>
    simp only [consumeTerminal] at consumed
    split at consumed
    · cases consumed
      simp only [inputWeight, tokenWeight]
      omega
    · split at consumed
      · rename_i first more angle
        split at consumed
        · cases consumed
          have lighter := Terminal.split_lighter (terminal := .closingAngle)
            (by simpa [Terminal.split] using angle)
          simp only [inputWeight, inputWeight_append]
          omega
        · cases consumed
      · split at consumed
        · rename_i first more bar
          split at consumed
          · cases consumed
            have lighter := Terminal.split_lighter (terminal := .expectedBar)
              (by simpa [Terminal.split] using bar)
            simp only [inputWeight, inputWeight_append]
            omega
          · cases consumed
        · cases consumed

/-- What terminals read one after another leave weighs no more than what
they were read from. -/
theorem consumeAll_lighter :
    (terminals : List GrammarToken) → {input rest : List GrammarToken} →
      consumeAll dialect input terminals = some rest → inputWeight rest ≤ inputWeight input
  | [], _, _, consumed => by
    simp only [consumeAll, Option.some.injEq] at consumed
    subst consumed
    exact Nat.le_refl _
  | terminal :: later, input, rest, consumed => by
    simp only [consumeAll] at consumed
    cases first : consumeTerminal dialect input terminal with
    | none => rw [first] at consumed; cases consumed
    | some after =>
      rw [first] at consumed
      exact Nat.le_trans (consumeAll_lighter later consumed)
        (Nat.le_of_lt (consumeTerminal_lighter first))

/-- A derivation leaves no heavier a rest than its input. -/
theorem Derives.lighter {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree}
    (derivation : Derives dialect nonterminal input rest tree) :
    inputWeight rest ≤ inputWeight input :=
  consumeAll_lighter _ (Derives.consumes derivation)

/-- The parts of an alternative leave no heavier a rest than their
input. -/
theorem DerivesItems.lighter {dialect : Dialect} {items : List Item}
    {input rest : List GrammarToken} {children : DerivationForest}
    (derivation : DerivesItems dialect items input rest children) :
    inputWeight rest ≤ inputWeight input :=
  consumeAll_lighter _ (DerivesItems.consumes derivation)

end FormalModel.Grammar
