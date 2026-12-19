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

/-- The name a setter keyword assigns: its text without `::`. -/
def setterTarget (token : GrammarToken) : String :=
  String.ofList (token.text.toList.reverse.dropWhile (· == ':')).reverse

/-- The reserved word a node's reserved-word condition finds, the token
its refusal points at (`r[syntax.reserved-word]`): a reserved word
naming a parameter, a block parameter, a slot or a temporary
(`slotName`), a class, a superclass -- the name after a NewspeakNext
clause's parenthesized receiver among them --, an enclosing class after
`outer` in a superclass clause or an outer send, a type parameter or a
method (a unary message pattern's selector), assigned by a setter
keyword, or standing as a unary message's selector, a superclass
clause's among them -- in NewspeakNext a `clauseUnaryMessage`.
The places of a type -- a type primary's name, a where clause entry's
name and its message form's unary selector -- and a generic keyword's
name take one, and `primary`'s name never derives one. The condition
and the place its refusal is ordered by are this one function, so that
neither names a token the other does not. A name place takes the words
`dialect` reserves, NewspeakNext's `return` among them; a selector's
place the six alone, so that `e return` sends `return`
(`r[syntax.next.return]`). -/
def reservedWordToken (dialect : Dialect) : Nonterminal → Nat → DerivationForest →
    Option GrammarToken
  | .parameter, _, children => children.firstLeaf.filter (TokenCondition.isReservedWordOf dialect)
  | .slotName, _, children => children.firstLeaf.filter (TokenCondition.isReservedWordOf dialect)
  | .classDeclaration, _, children =>
    children.leafAfterClass.filter (TokenCondition.isReservedWordOf dialect)
  | .inheritanceClause, _, children =>
    children.firstLeaf.filter (TokenCondition.isReservedWordOf dialect)
  | .receiverClause, 1, children =>
    children.leaves[2]?.filter (TokenCondition.isReservedWordOf dialect)
  | .inheritancePrefix, 0, children =>
    children.leaves[1]?.filter (TokenCondition.isReservedWordOf dialect)
  | .typeParameter, _, children =>
    children.firstLeaf.filter (TokenCondition.isReservedWordOf dialect)
  | .classTypeParameters, 0, children =>
    children.leaves.find? (TokenCondition.isReservedWordOf dialect)
  | .selectorTypeParameters, _, children =>
    children.leaves.find? (TokenCondition.isReservedWordOf dialect)
  | .unaryPattern, _, children => children.firstLeaf.filter TokenCondition.isReservedWord
  | .outerSend, _, children => children.leaves[1]?.filter (TokenCondition.isReservedWordOf dialect)
  | .expression, _, children =>
    children.leaves.find? fun token =>
      token.kind == .setterKeyword && (Lexical.reservedWordsOf dialect).contains (setterTarget token)
  | .unaryMessage, _, children =>
    children.leaves.find? fun token =>
      token.kind != .eventualSendOperator && TokenCondition.isReservedWord token
  | .clauseUnaryMessage, _, children =>
    children.leaves.find? fun token =>
      token.kind != .eventualSendOperator && TokenCondition.isReservedWord token
  | .message, 0, children => children.leaves.find? TokenCondition.isReservedWord
  | _, _, _ => none

/-- Whether a node breaks the reserved-word condition
(`r[syntax.reserved-word]`): `reservedWordToken` finds a reserved word. -/
-- spec: syntax.reserved-word
def reservedWordRefused (dialect : Dialect) (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) : Bool :=
  (reservedWordToken dialect nonterminal alternative children).isSome

/-- Whether the language id of a compilation unit names no dialect
(`r[syntax.language-id.unknown]`). -/
-- spec: syntax.language-id.unknown
def languageIdRefused (children : DerivationForest) : Bool :=
  match children.childAt 0 with
  | some (.node .languageId _ idChildren) =>
    match idChildren.firstLeaf with
    | some identifier =>
      (dialectOfLanguageId (some identifier.text)).isNone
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
def localRefusals (dialect : Dialect) (nonterminal : Nonterminal) (alternative : Nat)
    (children : DerivationForest) : List RefusalRule :=
  (if reservedWordRefused dialect nonterminal alternative children then [.reservedWord] else []) ++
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
message sent to it. Counted by structure: `outer`, then the nodes
before the next leaf -- its type arguments --, as the PEG's
`level ("outer" [typeArguments])` reads them, whatever the leaves
spell. -/
-- spec: syntax.nesting-limit
def insideCount (nonterminal : Nonterminal) (alternative : Nat)
    (children : List DerivationTree) : Nat :=
  match nonterminal, alternative, children with
  | .outerSend, _, [] => 0
  | .outerSend, _, _ :: later => (later.takeWhile fun child => child.leafToken.isNone).length + 1
  | _, _, _ => children.length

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
inductive Refuses (dialect : Dialect) : DerivationTree → Refusal → Prop where
  | here {nonterminal : Nonterminal} {alternative : Nat} {children : DerivationForest}
      {rule : RefusalRule}
      (broken : rule ∈ localRefusals dialect nonterminal alternative children) :
      Refuses dialect (.node nonterminal alternative children) ⟨rule⟩
  | within {nonterminal : Nonterminal} {alternative : Nat} {children : DerivationForest}
      {refusal : Refusal}
      (inside : RefusesAmong dialect children refusal) :
      Refuses dialect (.node nonterminal alternative children) refusal
  | tooDeep {tree : DerivationTree}
      (deep : nestingLimit < nestingDepth tree) :
      Refuses dialect tree ⟨.nestingLimit⟩

/-- Some tree of the forest breaks the condition `refusal` names. -/
inductive RefusesAmong (dialect : Dialect) : DerivationForest → Refusal → Prop where
  | head {head : DerivationTree} {tail : DerivationForest} {refusal : Refusal}
      (refused : Refuses dialect head refusal) :
      RefusesAmong dialect (.cons head tail) refusal
  | tail {head : DerivationTree} {tail : DerivationForest} {refusal : Refusal}
      (refused : RefusesAmong dialect tail refusal) :
      RefusesAmong dialect (.cons head tail) refusal

end

/-- A tree that breaks no condition: no reserved word where a name
stands, no access modifier on the module's class, no unknown language
id, every literal's number a number, no deeper nesting than the limit,
and no gap. -/
-- spec: syntax.reserved-word
-- spec: syntax.module-class-access
-- spec: syntax.nesting-limit
-- spec: syntax.gap.object-literal
inductive WellFormed (dialect : Dialect) : DerivationTree → Prop where
  | intro {tree : DerivationTree} (unrefused : ∀ refusal, ¬ Refuses dialect tree refusal) :
      WellFormed dialect tree

/-- A well-formed tree has no gap anywhere in it: so a function over
well-formed trees eliminates a gap's node by contradiction, as the
abstract syntax, which has no gap, needs (decision 14). -/
-- spec: syntax.gap.object-literal
theorem WellFormed.no_object_literal {dialect : Dialect} {children : DerivationForest}
    {alternative : Nat}
    (wellFormed : WellFormed dialect (.node .objectLiteral alternative children)) : False := by
  cases wellFormed with
  | intro unrefused =>
    exact unrefused ⟨.gapObjectLiteral⟩ (.here (by simp [localRefusals]))

/-- A tree of a forest that breaks a condition makes the forest break
it. -/
theorem RefusesAmong.of_mem {dialect : Dialect} {child : DerivationTree} {refusal : Refusal}
    (refused : Refuses dialect child refusal) :
    (children : DerivationForest) → child ∈ children.toList → RefusesAmong dialect children refusal
  | .nil, absent => by cases absent
  | .cons _ others, present => by
    cases present with
    | head => exact .head refused
    | tail _ later => exact .tail (RefusesAmong.of_mem refused others later)

/-- The children of a well-formed node are well formed, so that a
function over well-formed trees recurses with the proof. -/
theorem WellFormed.child {dialect : Dialect} {nonterminal : Nonterminal} {alternative : Nat}
    {children : DerivationForest} {child : DerivationTree}
    (wellFormed : WellFormed dialect (.node nonterminal alternative children))
    (member : child ∈ children.toList) : WellFormed dialect child := by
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
def DerivationTree.unrefusedNodes (dialect : Dialect) : DerivationTree → Bool
  | .leaf _ => true
  | .node nonterminal alternative children =>
    (localRefusals dialect nonterminal alternative children).isEmpty &&
      children.unrefusedNodes dialect

/-- Whether no node of a forest's trees breaks a condition by itself. -/
def DerivationForest.unrefusedNodes (dialect : Dialect) : DerivationForest → Bool
  | .nil => true
  | .cons head tail => head.unrefusedNodes dialect && tail.unrefusedNodes dialect

end

mutual

/-- A tree no node of which breaks a condition by itself, nesting no
deeper than the limit, breaks no condition. -/
theorem Refuses.excluded {dialect : Dialect} {tree : DerivationTree} {refusal : Refusal} :
    Refuses dialect tree refusal → tree.unrefusedNodes dialect = true →
      nestingDepth tree ≤ nestingLimit → False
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
theorem RefusesAmong.excluded {dialect : Dialect} {children : DerivationForest}
    {refusal : Refusal} :
    RefusesAmong dialect children refusal → children.unrefusedNodes dialect = true →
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
theorem WellFormed.of_check {dialect : Dialect} {tree : DerivationTree}
    (unrefused : tree.unrefusedNodes dialect = true)
    (shallow : nestingDepth tree ≤ nestingLimit) : WellFormed dialect tree :=
  .intro fun _ refused => Refuses.excluded refused unrefused shallow

/-! ## The placement

The class declaration's reading without a message pattern and the
sequential slot section are the PEG's second alternatives, which it
reaches only where its first neither succeeds nor throws past them:
where no reading through the first alternative nests within the limit
from where the node stands (decision 39). Such a premise asks about the
relation itself and about the node's depth, which a derivation does not
carry, so it is checked on the derived tree: `Placed` walks the tree,
placing each node at its depth -- its parent's, and the levels its
parent opens around it (`nestingWeight`, `insideCount`), as
`nestingDepth` counts them -- and at its input, what its earlier
siblings' terminals leave of its parent's (`consumeAll`). The readings
a premise consults are themselves placed, one level down
(`readingsBelow`): every reading a premise consults stands on an input
that its own node's first terminal, or a terminal before it, lightened,
so the levels end below the input's weight. -/

/-- What a negative premise consults: the readings of `nonterminal`
from an input, leaving a rest, as a tree, placed at a depth. -/
abbrev Readings :=
  Dialect → Nonterminal → List GrammarToken → List GrammarToken → DerivationTree → Nat → Prop

/-- Whether a node's alternative is a second alternative the PEG reaches
only where no reading through the first nests within the limit: the
class declaration's without a message pattern and the sequential slot
section. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
def hasNegativePremise : Nonterminal → Nat → Bool
  | .classDeclaration, 1 => true
  | .slotSection, 1 => true
  | _, _ => false

/-- The negative premise at a node of `nonterminal` standing at `depth`
on `input` (decision 39): every reading through the first alternative
that `readings` has from there nests beyond the limit from `depth` -- a
declaration with a message pattern from any prefix of the tokens from
the declaration's start on, a simultaneous slot section from the
section's start. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
-- spec: syntax.nesting-limit
def FirstAlternativeTooDeep (readings : Readings) (dialect : Dialect)
    (nonterminal : Nonterminal) (depth : Nat) (input : List GrammarToken) : Prop :=
  ∀ after children, readings dialect nonterminal input after (.node nonterminal 0 children) depth →
    nestingLimit < depth + nestingDepth (.node nonterminal 0 children)

/-- The premise a node of `nonterminal` through `alternative` carries,
standing at `depth` on `input`: `FirstAlternativeTooDeep` at a second
alternative with a negative premise, nothing at any other. -/
def NegativePremise (readings : Readings) (dialect : Dialect) (nonterminal : Nonterminal)
    (alternative depth : Nat) (input : List GrammarToken) : Prop :=
  hasNegativePremise nonterminal alternative = true →
    FirstAlternativeTooDeep readings dialect nonterminal depth input

mutual

/-- `Placed readings dialect depth input tree`: every node of `tree`,
standing at `depth` on `input`, holds its negative premise where it
stands (`NegativePremise`), its children placed inside the levels it
opens or beside them, each on what its earlier siblings' terminals
leave. -/
-- spec: syntax.class-declaration
-- spec: syntax.slot-section
-- spec: syntax.nesting-limit
def Placed (readings : Readings) (dialect : Dialect) (depth : Nat)
    (input : List GrammarToken) : DerivationTree → Prop
  | .leaf _ => True
  | .node nonterminal alternative children =>
    NegativePremise readings dialect nonterminal alternative depth input ∧
      PlacedChildren readings dialect (depth + nestingWeight nonterminal alternative children)
        depth (insideCount nonterminal alternative children.toList) input children

/-- The trees of a forest placed one after another from `input`, the
first `inside` of them at `insideDepth`, the others at `outsideDepth`,
each on what the terminals of those before it leave. -/
def PlacedChildren (readings : Readings) (dialect : Dialect) (insideDepth outsideDepth inside : Nat)
    (input : List GrammarToken) : DerivationForest → Prop
  | .nil => True
  | .cons head tail =>
    Placed readings dialect (if inside = 0 then outsideDepth else insideDepth) input head ∧
      ∃ after, consumeAll dialect input head.frontier = some after ∧
        PlacedChildren readings dialect insideDepth outsideDepth (inside - 1) after tail

end

/-- The readings `level` levels deep: at the bottom none; each level
above a derivation placed where it stands, its negative premises
consulting the level below. -/
-- spec: syntax.peg
def readingsBelow : Nat → Readings
  | 0 => fun _ _ _ _ _ _ => False
  | level + 1 => fun dialect nonterminal input rest tree depth =>
    Derives dialect nonterminal input rest tree ∧
      Placed (readingsBelow level) dialect depth input tree

/-! ## Checking a placement

A tree whose nodes with a negative premise stand where no reading
through the first alternative derives at all is placed at every depth:
the check computes where they stand. -/

mutual

/-- Where the nodes with a negative premise of a tree read from `input`
stand, each with its nonterminal, in the order of the walk, a split
token's rest read in `dialect`; none where a tree's terminals are not
what the input begins with. -/
def DerivationTree.premiseSites (dialect : Dialect) (input : List GrammarToken) :
    DerivationTree → Option (List (Nonterminal × List GrammarToken))
  | .leaf _ => some []
  | .node nonterminal alternative children =>
    (children.premiseSites dialect input).map fun sites =>
      if hasNegativePremise nonterminal alternative then (nonterminal, input) :: sites else sites

/-- Where the nodes with a negative premise of a forest's trees stand,
the trees read one after another from `input`. -/
def DerivationForest.premiseSites (dialect : Dialect) (input : List GrammarToken) :
    DerivationForest → Option (List (Nonterminal × List GrammarToken))
  | .nil => some []
  | .cons head tail =>
    match head.premiseSites dialect input, consumeAll dialect input head.frontier with
    | some headSites, some after => (tail.premiseSites dialect after).map (headSites ++ ·)
    | _, _ => none

end

mutual

/-- A tree whose nodes with a negative premise stand where no
derivation through the first alternative begins is placed, at every
depth, over readings that are derivations. -/
theorem Placed.of_premiseSites {readings : Readings} {dialect : Dialect}
    (derivations : ∀ nonterminal input rest tree depth,
      readings dialect nonterminal input rest tree depth →
        Derives dialect nonterminal input rest tree) :
    (tree : DerivationTree) → (input : List GrammarToken) → (depth : Nat) →
      (sites : List (Nonterminal × List GrammarToken)) →
      tree.premiseSites dialect input = some sites →
      (∀ site ∈ sites, ∀ after children,
        ¬ Derives dialect site.1 site.2 after (.node site.1 0 children)) →
      Placed readings dialect depth input tree
  | .leaf _, _, _, _, _, _ => trivial
  | .node nonterminal alternative children, input, depth, sites, found, absent => by
    simp only [DerivationTree.premiseSites] at found
    cases childrenFound : children.premiseSites dialect input with
    | none => rw [childrenFound] at found; cases found
    | some childSites =>
      rw [childrenFound] at found
      simp only [Option.map_some, Option.some.injEq] at found
      have childrenNone : ∀ site ∈ childSites, ∀ after children,
          ¬ Derives dialect site.1 site.2 after (.node site.1 0 children) := by
        intro site member
        apply absent site
        rw [← found]
        split
        · exact List.mem_cons_of_mem _ member
        · exact member
      refine ⟨fun premise after firstChildren reading => ?_,
        PlacedChildren.of_premiseSites derivations children input _ _ _ childSites childrenFound
          childrenNone⟩
      have own : (nonterminal, input) ∈ sites := by
        rw [← found, premise]
        exact List.mem_cons_self ..
      exact absurd (derivations _ _ _ _ _ reading) (absent _ own after firstChildren)

/-- A forest whose nodes with a negative premise stand where no
derivation through the first alternative begins is placed. -/
theorem PlacedChildren.of_premiseSites {readings : Readings} {dialect : Dialect}
    (derivations : ∀ nonterminal input rest tree depth,
      readings dialect nonterminal input rest tree depth →
        Derives dialect nonterminal input rest tree) :
    (children : DerivationForest) → (input : List GrammarToken) →
      (insideDepth outsideDepth inside : Nat) →
      (sites : List (Nonterminal × List GrammarToken)) →
      children.premiseSites dialect input = some sites →
      (∀ site ∈ sites, ∀ after children,
        ¬ Derives dialect site.1 site.2 after (.node site.1 0 children)) →
      PlacedChildren readings dialect insideDepth outsideDepth inside input children
  | .nil, _, _, _, _, _, _, _ => trivial
  | .cons head tail, input, insideDepth, outsideDepth, inside, sites, found, absent => by
    simp only [DerivationForest.premiseSites] at found
    cases headFound : head.premiseSites dialect input with
    | none => rw [headFound] at found; cases found
    | some headSites =>
      cases consumed : consumeAll dialect input head.frontier with
      | none => rw [headFound, consumed] at found; cases found
      | some after =>
        rw [headFound, consumed] at found
        dsimp only at found
        cases tailFound : tail.premiseSites dialect after with
        | none => rw [tailFound] at found; cases found
        | some tailSites =>
          rw [tailFound] at found
          simp only [Option.map_some, Option.some.injEq] at found
          subst found
          exact ⟨Placed.of_premiseSites derivations head input _ headSites headFound
              fun site member => absent site (List.mem_append_left _ member),
            after, consumed,
            PlacedChildren.of_premiseSites derivations tail after insideDepth outsideDepth
              (inside - 1) tailSites tailFound
              fun site member => absent site (List.mem_append_right _ member)⟩

end

/-- The readings of every level are derivations. -/
theorem readingsBelow_derives {level : Nat} {dialect : Dialect} {nonterminal : Nonterminal}
    {input rest : List GrammarToken} {tree : DerivationTree} {depth : Nat}
    (reading : readingsBelow level dialect nonterminal input rest tree depth) :
    Derives dialect nonterminal input rest tree := by
  cases level with
  | zero => cases reading
  | succ level => exact reading.1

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
`tree`, every node of the tree holds its negative premise where it
stands, at depth 0 on the tokens, its premises consulting the readings
one level above the tokens' weight (`Placed`, decision 39), and the
tree breaks no side condition. For a module the dialect
is the one its language id selects (`compilationUnitWithLanguageId`);
for a code body it is given. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.code-body
-- spec: syntax.dialect
def Valid (dialect : Dialect) (start : Nonterminal) (tokens : List GrammarToken)
    (tree : DerivationTree) : Prop :=
  isStartSymbol start = true ∧
    ∃ last, last.kind = .endOfInput ∧ Derives dialect start tokens [last] tree ∧
      Placed (readingsBelow (inputWeight tokens + 1)) dialect 0 tokens tree ∧
        WellFormed dialect tree

end FormalModel.Grammar
