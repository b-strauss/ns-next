import FormalModel.Grammar.Derivation

/-!
# The side conditions on a derived tree, and a valid module

What the grammar refuses after it derived a tree (`docs/design/formal-model.md`,
decisions 4, 14 and 22): a reserved word where a name stands, a module's
class with an access modifier, an unknown language id, a radix number's
radix and digits, the nesting limit, and the gaps. Each is a condition on
the tree that decides no derivation -- the relation derived the tree
without asking it, so a forbidden word is an error, never a reason to read
the tokens another way -- and names its own rule (`Refuses`). A valid
module is a derivation of the start symbol up to the end of input whose
tree breaks no condition (`Valid`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## Reading a tree -/

/-- The token of a leaf, none for a node. -/
def DerivationTree.leafToken : DerivationTree → Option GrammarToken
  | .leaf token => some token
  | .node _ _ _ => none

/-- The nonterminal and the alternative of a node, none for a leaf. -/
def DerivationTree.nodeOf : DerivationTree → Option (Nonterminal × Nat)
  | .leaf _ => none
  | .node nonterminal alternative _ => some (nonterminal, alternative)

/-- The children of a node, none for a leaf. -/
def DerivationTree.childrenOf : DerivationTree → DerivationForest
  | .leaf _ => .nil
  | .node _ _ children => children

/-- The leaves among a forest's trees, in order: the terminals a node
read itself. -/
def DerivationForest.leaves (children : DerivationForest) : List GrammarToken :=
  children.toList.filterMap DerivationTree.leafToken

/-- The first leaf among a forest's trees. -/
def DerivationForest.firstLeaf (children : DerivationForest) : Option GrammarToken :=
  children.leaves.head?

/-- The child at `index`. -/
def DerivationForest.childAt (children : DerivationForest) (index : Nat) :
    Option DerivationTree :=
  children.toList[index]?

/-- The leaf that follows the `class` leaf among a class declaration's
children: the class's name. -/
def DerivationForest.leafAfterClass (children : DerivationForest) : Option GrammarToken :=
  match children.leaves.dropWhile (·.kind != .classWord) with
  | _ :: name :: _ => some name
  | _ => none

/-! ## The conditions at a node -/

/-- Whether a token is a reserved word standing where a name stands. -/
def reservedName (token : Option GrammarToken) : Bool :=
  token.any TokenCondition.isReservedWord

/-- The name a setter keyword assigns: its text without `::`. -/
def setterTarget (token : GrammarToken) : String :=
  String.ofList (token.text.toList.reverse.dropWhile (· == ':')).reverse

/-- The rules of the reserved-word condition a node breaks
(`r[syntax.reserved-word]`): a reserved word naming a parameter, a block
parameter, a slot or a temporary (`slotName`), a class, a superclass, an
enclosing class after `outer` in a superclass clause or an outer send, a
type parameter or a method (a unary message pattern's selector),
assigned by a setter keyword, or standing as a unary message's selector.
The places of a type -- a type primary's name, a where clause entry's
name and its message form's unary selector -- and a generic keyword's
name take one, and `primary`'s name never derives one. -/
-- spec: syntax.reserved-word
def reservedWordRefused : Nonterminal → Nat → DerivationForest → Bool
  | .parameter, _, children => reservedName children.firstLeaf
  | .slotName, _, children => reservedName children.firstLeaf
  | .classDeclaration, _, children => reservedName children.leafAfterClass
  | .inheritanceClause, _, children => reservedName children.firstLeaf
  | .inheritancePrefix, 0, children => reservedName (children.leaves[1]?)
  | .typeParameter, _, children => reservedName children.firstLeaf
  | .classTypeParameters, 0, children => children.leaves.any TokenCondition.isReservedWord
  | .selectorTypeParameters, _, children =>
    children.leaves.any TokenCondition.isReservedWord
  | .unaryPattern, _, children => reservedName children.firstLeaf
  | .outerSend, _, children => reservedName (children.leaves[1]?)
  | .expression, _, children =>
    children.leaves.any fun token =>
      token.kind == .setterKeyword && Lexical.isReservedWord (setterTarget token)
  | .unaryMessage, _, children =>
    children.leaves.any fun token =>
      token.kind != .eventualSendOperator && TokenCondition.isReservedWord token
  | _, _, _ => false

/-- Whether the language id of a compilation unit names no dialect
(`r[syntax.language-id.unknown]`). -/
-- spec: syntax.language-id.unknown
def languageIdRefused (children : DerivationForest) : Bool :=
  match children.childAt 0 with
  | some (.node .languageId _ idChildren) =>
    match idChildren.firstLeaf with
    | some identifier =>
      match dialectOfLanguageId (some identifier.text) with
      | .ok _ => false
      | .error _ => true
    | none => false
  | _ => false

/-- Whether the module's class takes an access modifier
(`r[syntax.module-class-access]`): every class declaration derives one,
and the module's is refused for it. -/
-- spec: syntax.module-class-access
def moduleClassAccessRefused (children : DerivationForest) : Bool :=
  children.toList.any fun child =>
    match child with
    | .node .classDeclaration _ classChildren =>
      classChildren.firstLeaf.any TokenCondition.isAccessModifier
    | _ => false

/-- Whether a number node denotes no number (`r[syntax.literal.number]`):
a radix outside 2 to 36 or a digit not less than it. -/
-- spec: syntax.literal.number
def numberNodeRefused : Option DerivationTree → Bool
  | some (.node .number _ numberChildren) =>
    numberChildren.leaves.any fun token => !TokenCondition.isNumberWellFormed token
  | _ => false

/-- Whether a node's number denotes no number, wherever a number stands
(`r[syntax.literal.number]`): a literal's and a pattern literal's, their
first child, and a where clause's argument index, the child after
`arg`. -/
-- spec: syntax.literal.number
def numberRefused (nonterminal : Nonterminal) (children : DerivationForest) : Bool :=
  match nonterminal with
  | .literal | .patternLiteral => numberNodeRefused (children.childAt 0)
  | .argInferenceExpr => numberNodeRefused (children.childAt 1)
  | _ => false

/-- The rules a node breaks by itself, its children aside: the
conditions above, and a gap's production, which ns-next does not
build (decision 14). -/
-- spec: syntax.reserved-word
-- spec: syntax.language-id.unknown
-- spec: syntax.module-class-access
-- spec: syntax.literal.number
-- spec: syntax.gap.object-literal
def localRefusals (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) : List RefusalRule :=
  (if reservedWordRefused nonterminal alternative children then [.reservedWord] else []) ++
  (match nonterminal with
    | .compilationUnit =>
      (if languageIdRefused children then [.languageIdUnknown] else []) ++
        (if moduleClassAccessRefused children then [.moduleClassAccess] else [])
    | .objectLiteral => [.gapObjectLiteral]
    | _ => if numberRefused nonterminal children then [.literalNumber] else [])

/-! ## The nesting limit -/

/-- How deep primaries, nested class declarations, chains of setter
keywords, pattern literals and types may nest (`r[syntax.nesting-limit]`). -/
-- spec: syntax.nesting-limit
def nestingLimit : Nat := 128

/-- How many levels of nesting a node opens around its children
(`r[syntax.nesting-limit]`): a primary one, a nested class one, a
pattern literal one -- inside the primary it stands in, so a pattern
nests two deep --, a type that is a block type, a tuple type or a type
in parentheses one, type arguments one, an inference expression one,
and an expression one for each setter keyword of its chain. An outer
send opens the one of the primary it is, which itself opens none
there. All kinds nest together on one depth, as `ns-syntax` counts them
on one counter. -/
-- spec: syntax.nesting-limit
def nestingWeight : Nonterminal → Nat → DerivationForest → Nat
  | .primary, alternative, _ => if alternative == 6 then 0 else 1
  | .outerSend, _, _ => 1
  | .nestedClass, _, _ => 1
  | .pattern, _, _ => 1
  | .typeFactor, alternative, _ => if alternative == 0 then 0 else 1
  | .typeArguments, _, _ => 1
  | .inferenceExpr, _, _ => 1
  | .expression, _, children =>
    (children.leaves.filter fun token => token.kind == .setterKeyword).length
  | _, _, _ => 0

/-- How many of a node's children stand inside the levels it opens: all
of them, but for an outer send's class name and its type arguments,
which nest as a unary message after the primary does, outside it, as
`ns-syntax` reads `outer` as the primary and the class's name as the
message sent to it. -/
-- spec: syntax.nesting-limit
def insideCount (nonterminal : Nonterminal) (alternative : Nat)
    (children : List DerivationTree) : Nat :=
  match nonterminal, alternative with
  | .outerSend, _ =>
    (children.takeWhile fun child =>
      !(child.leafToken.any fun token => !TokenCondition.isWord "outer" token)).length
  | _, _ => children.length

/-- The largest of a list of depths. -/
def deepest (depths : List Nat) : Nat :=
  depths.foldl max 0

/-- How deep each child of a node reaches from the node: its own depth,
and the node's levels for those inside them. -/
def contributions (weight inside : Nat) (depths : List Nat) : List Nat :=
  (depths.take inside).map (weight + ·) ++ depths.drop inside

mutual

/-- The nesting depth of a tree (`r[syntax.nesting-limit]`): the levels
its nodes open, summed along the deepest path, each child inside its
parent's levels or beside them (`insideCount`). -/
-- spec: syntax.nesting-limit
def nestingDepth : DerivationTree → Nat
  | .leaf _ => 0
  | .node nonterminal alternative children =>
    let weight := nestingWeight nonterminal alternative children
    max weight
      (deepest (contributions weight (insideCount nonterminal alternative children.toList)
        (childDepths children)))

/-- The nesting depths of a forest's trees, in order. -/
def childDepths : DerivationForest → List Nat
  | .nil => []
  | .cons head tail => nestingDepth head :: childDepths tail

end

theorem le_foldl_max (depths : List Nat) (start : Nat) :
    start ≤ depths.foldl max start := by
  induction depths generalizing start with
  | nil => exact Nat.le_refl start
  | cons head tail inductionHypothesis =>
    exact Nat.le_trans (Nat.le_max_left start head) (inductionHypothesis (max start head))

theorem le_foldl_max_of_mem {depth : Nat} :
    (depths : List Nat) → (start : Nat) → depth ∈ depths → depth ≤ depths.foldl max start
  | [], _, absent => by cases absent
  | head :: tail, start, present => by
    simp only [List.foldl_cons]
    cases present with
    | head => exact Nat.le_trans (Nat.le_max_right start depth) (le_foldl_max tail _)
    | tail _ later => exact le_foldl_max_of_mem tail (max start head) later

theorem le_deepest_of_mem {depth : Nat} {depths : List Nat} (member : depth ∈ depths) :
    depth ≤ deepest depths :=
  le_foldl_max_of_mem depths 0 member

theorem le_contribution {weight inside depth : Nat} {depths : List Nat}
    (member : depth ∈ depths) :
    ∃ reach ∈ contributions weight inside depths, depth ≤ reach := by
  rw [← List.take_append_drop inside depths] at member
  cases List.mem_append.mp member with
  | inl taken =>
    exact ⟨weight + depth, List.mem_append_left _ (List.mem_map_of_mem taken),
      Nat.le_add_left depth weight⟩
  | inr dropped => exact ⟨depth, List.mem_append_right _ dropped, Nat.le_refl depth⟩

theorem childDepths_eq_map :
    (children : DerivationForest) → childDepths children = children.toList.map nestingDepth
  | .nil => rfl
  | .cons head tail => by
    simp [childDepths, DerivationForest.toList, childDepths_eq_map tail]

/-- A child nests no deeper than its parent. -/
theorem nestingDepth_le_of_mem {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {child : DerivationTree}
    (member : child ∈ children.toList) :
    nestingDepth child ≤ nestingDepth (.node nonterminal alternative children) := by
  have depthMember : nestingDepth child ∈ childDepths children := by
    rw [childDepths_eq_map]
    exact List.mem_map_of_mem member
  obtain ⟨reach, reached, below⟩ :=
    le_contribution (weight := nestingWeight nonterminal alternative children)
      (inside := insideCount nonterminal alternative children.toList) depthMember
  rw [nestingDepth]
  exact Nat.le_trans below (Nat.le_trans (le_deepest_of_mem reached) (Nat.le_max_right _ _))

/-! ## Refusal -/

mutual

/-- `Refuses tree refusal`: `tree` breaks the condition `refusal`
names -- at a node, below one, or by nesting deeper than the limit
(decision 36: a side condition names its own rule). The depth is a
property of the tree here; the reference parser realizes it as a throw
at the entry of a 129th level rather than as a condition it checks on a
derived tree, and its theorem relates the two (decision 37). -/
-- spec: syntax.reserved-word
-- spec: syntax.language-id.unknown
-- spec: syntax.module-class-access
-- spec: syntax.literal.number
-- spec: syntax.nesting-limit
-- spec: syntax.gap.object-literal
inductive Refuses : DerivationTree → Refusal → Prop where
  | here {nonterminal : Nonterminal} {alternative : Nat} {children : DerivationForest}
      {rule : RefusalRule}
      (broken : rule ∈ localRefusals nonterminal alternative children) :
      Refuses (.node nonterminal alternative children) ⟨rule⟩
  | within {nonterminal : Nonterminal} {alternative : Nat} {children : DerivationForest}
      {refusal : Refusal}
      (inside : RefusesAmong children refusal) :
      Refuses (.node nonterminal alternative children) refusal
  | tooDeep {tree : DerivationTree}
      (deep : nestingLimit < nestingDepth tree) :
      Refuses tree ⟨.nestingLimit⟩

/-- Some tree of the forest breaks the condition `refusal` names. -/
inductive RefusesAmong : DerivationForest → Refusal → Prop where
  | head {head : DerivationTree} {tail : DerivationForest} {refusal : Refusal}
      (refused : Refuses head refusal) :
      RefusesAmong (.cons head tail) refusal
  | tail {head : DerivationTree} {tail : DerivationForest} {refusal : Refusal}
      (refused : RefusesAmong tail refusal) :
      RefusesAmong (.cons head tail) refusal

end

/-- A tree that breaks no condition: no reserved word where a name
stands, no access modifier on the module's class, no unknown language
id, every literal's number a number, no deeper nesting than the limit,
and no gap. -/
-- spec: syntax.reserved-word
-- spec: syntax.module-class-access
-- spec: syntax.nesting-limit
-- spec: syntax.gap.object-literal
inductive WellFormed : DerivationTree → Prop where
  | intro {tree : DerivationTree} (unrefused : ∀ refusal, ¬ Refuses tree refusal) :
      WellFormed tree

/-- A well-formed tree has no gap anywhere in it: so a function over
well-formed trees eliminates a gap's node by contradiction, as the
abstract syntax, which has no gap, needs (decision 14). -/
-- spec: syntax.gap.object-literal
theorem WellFormed.no_object_literal {children : DerivationForest} {alternative : Nat}
    (wellFormed : WellFormed (.node .objectLiteral alternative children)) : False := by
  cases wellFormed with
  | intro unrefused =>
    exact unrefused ⟨.gapObjectLiteral⟩ (.here (by simp [localRefusals]))

/-- A tree of a forest that breaks a condition makes the forest break
it. -/
theorem RefusesAmong.of_mem {child : DerivationTree} {refusal : Refusal}
    (refused : Refuses child refusal) :
    (children : DerivationForest) → child ∈ children.toList → RefusesAmong children refusal
  | .nil, absent => by cases absent
  | .cons _ others, present => by
    cases present with
    | head => exact .head refused
    | tail _ later => exact .tail (RefusesAmong.of_mem refused others later)

/-- The children of a well-formed node are well formed, so that a
function over well-formed trees recurses with the proof. -/
theorem WellFormed.child {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {child : DerivationTree}
    (wellFormed : WellFormed (.node nonterminal alternative children))
    (member : child ∈ children.toList) : WellFormed child := by
  cases wellFormed with
  | intro unrefused =>
    refine .intro fun refusal refused => unrefused refusal ?_
    cases refused with
    | tooDeep deep =>
      exact .tooDeep (Nat.lt_of_lt_of_le deep (nestingDepth_le_of_mem member))
    | here broken => exact .within (RefusesAmong.of_mem (.here broken) children member)
    | within inside => exact .within (RefusesAmong.of_mem (.within inside) children member)

/-! ## Checking a tree -/

mutual

/-- Whether no node of a tree breaks a condition by itself
(`localRefusals`). -/
def DerivationTree.unrefusedNodes : DerivationTree → Bool
  | .leaf _ => true
  | .node nonterminal alternative children =>
    (localRefusals nonterminal alternative children).isEmpty && children.unrefusedNodes

/-- Whether no node of a forest's trees breaks a condition by itself. -/
def DerivationForest.unrefusedNodes : DerivationForest → Bool
  | .nil => true
  | .cons head tail => head.unrefusedNodes && tail.unrefusedNodes

end

mutual

/-- A tree no node of which breaks a condition by itself, nesting no
deeper than the limit, breaks no condition. -/
theorem Refuses.excluded {tree : DerivationTree} {refusal : Refusal} :
    Refuses tree refusal → tree.unrefusedNodes = true → nestingDepth tree ≤ nestingLimit →
      False
  | .here broken, unrefused, _ => by
    simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true, List.isEmpty_iff] at unrefused
    rw [unrefused.1] at broken
    cases broken
  | .within inside, unrefused, shallow => by
    simp only [DerivationTree.unrefusedNodes, Bool.and_eq_true] at unrefused
    exact RefusesAmong.excluded inside unrefused.2 fun _ member =>
      Nat.le_trans (nestingDepth_le_of_mem member) shallow
  | .tooDeep deep, _, shallow => Nat.lt_irrefl _ (Nat.lt_of_lt_of_le deep shallow)

/-- A forest none of whose trees breaks a condition breaks none. -/
theorem RefusesAmong.excluded {children : DerivationForest} {refusal : Refusal} :
    RefusesAmong children refusal → children.unrefusedNodes = true →
      (∀ child ∈ children.toList, nestingDepth child ≤ nestingLimit) → False
  | .head refused, unrefused, shallow => by
    simp only [DerivationForest.unrefusedNodes, Bool.and_eq_true] at unrefused
    exact Refuses.excluded refused unrefused.1 (shallow _ (List.mem_cons_self ..))
  | .tail refused, unrefused, shallow => by
    simp only [DerivationForest.unrefusedNodes, Bool.and_eq_true] at unrefused
    exact RefusesAmong.excluded refused unrefused.2 fun child member =>
      shallow child (List.mem_cons_of_mem _ member)

end

/-- A tree is well formed when no node of it breaks a condition by
itself and it nests no deeper than the limit: the check a concrete tree
is decided by. -/
theorem WellFormed.of_check {tree : DerivationTree} (unrefused : tree.unrefusedNodes = true)
    (shallow : nestingDepth tree ≤ nestingLimit) : WellFormed tree :=
  .intro fun _ refused => Refuses.excluded refused unrefused shallow

/-! ## A valid module -/

/-- The start symbols (decision 15): a module, `compilationUnit`, whose
language id decides the dialect its class is derived in, and a code body
standing alone, `codeBody`, which the debugger evaluates in the dialect
of the module its frame stands in. -/
-- spec: syntax.compilation-unit
-- spec: syntax.code-body
def isStartSymbol : Nonterminal → Bool
  | .compilationUnit => true
  | .codeBody => true
  | _ => false

/-- `Valid dialect start tokens tree`: `start`, a start symbol, derives
the terminals `tokens` up to their end-of-input token, in `dialect`, as
`tree`, and the tree breaks no side condition. For a module the dialect
is the one its language id selects (`compilationUnitWithLanguageId`);
for a code body it is given. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.code-body
-- spec: syntax.dialect
def Valid (dialect : Dialect) (start : Nonterminal) (tokens : List GrammarToken)
    (tree : DerivationTree) : Prop :=
  isStartSymbol start = true ∧
    ∃ last, last.kind = .endOfInput ∧ Derived dialect start tokens [last] tree ∧
      WellFormed tree

end FormalModel.Grammar
