import FormalModel.Grammar.Exclusion

/-!
# What the reference parser's two directions give

`docs/design/formal-model.md`, "The reference parser's theorems": from
`parse_sound` and `parse_complete` and the PEG's determinism, the
grammar is unambiguous (`valid_unique`), the labels change no module's
derivation (`labels_change_no_derivation`), and a refusal is sound
(`parse_refusal_sound`): no valid tree exists, and where the tokens
derive within the limit, its rule is the condition their tree breaks
first in the text.
-/

namespace FormalModel.Grammar

/-- The grammar is unambiguous (`r[syntax.peg]`): tokens have at most
one valid tree from a start symbol, since `parse` accepts each valid
tree and answers one result. -/
-- spec: syntax.peg
theorem valid_unique {dialect : Dialect} {start : Nonterminal} {tokens : List GrammarToken}
    {first second : DerivationTree} (firstValid : Valid dialect start tokens first)
    (secondValid : Valid dialect start tokens second) : first = second := by
  obtain ⟨_, _, firstAccepted⟩ := parse_complete firstValid
  obtain ⟨_, _, secondAccepted⟩ := parse_complete secondValid
  rw [firstAccepted] at secondAccepted
  cases secondAccepted
  rfl

/-- The labels change no module's derivation, only the rule a refusal
names (`r[syntax.peg]`): `Valid` is the declarative relation, which
knows no labels -- every throw `x^r` read as `x`, every labeled choice
as a choice -- and `parse`, with its labels, accepts exactly its valid
trees. -/
-- spec: syntax.peg
theorem labels_change_no_derivation {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {tree : DerivationTree}
    (startSymbol : isStartSymbol start = true) :
    (parse dialect start tokens).Accepted tree ↔ Valid dialect start tokens tree :=
  ⟨parse_sound startSymbol, parse_complete⟩

/-- The condition a walk finds is the one it was handed, or one a node
of a forest still to visit breaks. -/
theorem firstConditionWalk_refuses (pending : List DerivationForest)
    (best : Option (Nat × RefusalRule)) {found : Nat × RefusalRule}
    (walked : firstConditionWalk dialect pending best = some found) :
    best = some found ∨ ∃ forest ∈ pending, RefusesAmong dialect forest ⟨found.2⟩ := by
  fun_induction firstConditionWalk dialect pending best with
  | case1 best => exact .inl walked
  | case2 later best inductionHypothesis =>
    rcases inductionHypothesis walked with kept | ⟨forest, member, refused⟩
    · exact .inl kept
    · exact .inr ⟨forest, List.mem_cons_of_mem _ member, refused⟩
  | case3 token tail later best inductionHypothesis =>
    rcases inductionHypothesis walked with kept | ⟨forest, member, refused⟩
    · exact .inl kept
    · rcases List.mem_cons.mp member with rfl | inLater
      · exact .inr ⟨_, List.mem_cons_self .., .tail refused⟩
      · exact .inr ⟨forest, List.mem_cons_of_mem _ inLater, refused⟩
  | case4 nonterminal alternative children tail later best kept inductionHypothesis =>
    have folded : ∀ (rules : List RefusalRule) (start : Option (Nat × RefusalRule)),
        rules.foldl (fun kept rule => earlierCondition kept
          (conditionOffset dialect nonterminal alternative children rule, rule)) start = some found →
        start = some found ∨ found.2 ∈ rules := by
      intro rules
      induction rules with
      | nil => exact fun _ same => .inl same
      | cons rule others inductionHypothesis =>
        intro start result
        rcases inductionHypothesis _ result with earlier | member
        · cases start with
          | none =>
            simp only [earlierCondition, Option.some.injEq] at earlier
            exact .inr (earlier ▸ List.mem_cons_self ..)
          | some held =>
            simp only [earlierCondition] at earlier
            split at earlier
            · cases earlier
              exact .inr (List.mem_cons_self ..)
            · exact .inl earlier
        · exact .inr (List.mem_cons_of_mem _ member)
    have node : ∀ refusal, RefusesAmong dialect children refusal ∨
        refusal.rule ∈ localRefusals dialect nonterminal alternative children →
        RefusesAmong dialect (.cons (.node nonterminal alternative children) tail) refusal :=
      fun _ either => .head (either.elim .within .here)
    rcases inductionHypothesis walked with fromKept | ⟨forest, member, refused⟩
    · rcases folded _ _ fromKept with earlier | broken
      · exact .inl earlier
      · exact .inr ⟨_, List.mem_cons_self .., node ⟨found.2⟩ (.inr broken)⟩
    · simp only [List.mem_cons] at member
      rcases member with rfl | rfl | inLater
      · exact .inr ⟨_, List.mem_cons_self .., node ⟨found.2⟩ (.inl refused)⟩
      · exact .inr ⟨_, List.mem_cons_self .., .tail refused⟩
      · exact .inr ⟨forest, List.mem_cons_of_mem _ inLater, refused⟩

/-- The first condition of a tree is a condition the tree breaks. -/
theorem firstCondition_refuses {tree : DerivationTree} {rule : RefusalRule}
    (found : firstCondition dialect tree = some rule) : Refuses dialect tree ⟨rule⟩ := by
  unfold firstCondition at found
  cases walked : firstConditionWalk dialect [.cons tree .nil] none with
  | none => rw [walked] at found; cases found
  | some pair =>
    rw [walked] at found
    cases found
    rcases firstConditionWalk_refuses _ _ walked with absent | ⟨forest, member, refused⟩
    · cases absent
    · simp only [List.mem_singleton] at member
      subst member
      cases refused with
      | head refusedHere => exact refusedHere
      | tail refusedTail => cases refusedTail

/-- Soundness of the reference parser's refusals (`r[syntax.peg]`,
decision 37): where `parse` refuses the tokens from a start symbol, no
valid tree exists -- no derivation within the limit -- and every
derivation of the tokens that stands at depth 0 and nests within the
limit breaks the refusal's condition, the one its tree breaks first in
the text. So a refusal's rule is a condition the tokens break, or no
derivation within the limit exists. -/
-- spec: syntax.peg
-- spec: syntax.nesting-limit
theorem parse_refusal_sound {dialect : Dialect} {start : Nonterminal}
    {tokens : List GrammarToken} {rule : RefusalRule}
    (startSymbol : isStartSymbol start = true)
    (refused : parse dialect start tokens = .thrown rule) :
    (∀ tree, ¬ Valid dialect start tokens tree) ∧
      ∀ tree last, last.kind = .endOfInput → Derives dialect start tokens [last] tree →
        Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree →
        nestingDepth tree ≤ nestingLimit →
        firstCondition dialect tree = some rule ∧ Refuses dialect tree ⟨rule⟩ := by
  refine ⟨fun tree valid => ?_, fun tree last isEnd derived placedTree shallow => ?_⟩
  · obtain ⟨_, _, accepted⟩ := parse_complete valid
    rw [accepted] at refused
    cases refused
  · unfold parse at refused
    rw [parseNonterminal_complete startSymbol isEnd derived placedTree shallow] at refused
    simp only [isEnd, beq_self_eq_true, ↓reduceIte] at refused
    cases condition : firstCondition dialect tree with
    | none => rw [condition] at refused; cases refused
    | some broken =>
      rw [condition] at refused
      cases refused
      exact ⟨rfl, firstCondition_refuses condition⟩

end FormalModel.Grammar
