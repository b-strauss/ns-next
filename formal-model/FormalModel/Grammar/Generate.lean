import Plausible.Gen
import FormalModel.Lexical.Generate
import FormalModel.Grammar.Composition
import FormalModel.Grammar.Tables

/-!
# Generated programs

The grammar's differential run (`Differential/Syntax.lean`) compares
`ns-syntax`'s parser with the reference parser over the repository's
sources and fixtures; this module writes the programs no source has
(`docs/design/formal-model.md`, "The differential run"), the grammar's
counterpart of the lexer's generated texts (`Lexical/Generate.lean`),
in three families:

- random derivations of the book's grammar, drawn with Plausible's
  `Gen` by walking the PEG table (`grammarTable`) as a grammar --
  every alternative, optional part and repetition chosen at random,
  depth-bounded, the predicates left to the check below -- each
  program headed by `Newspeak3`, by `NewspeakNext` or by no language
  id and walked over the table of the dialect its header selects
  (`Header`), so that a production one dialect has of its own is
  drawn in that dialect's programs, two of every run's programs
  holding a chain of messages as long
  as [issue 277](../../../docs/issues/0277-valid-method-whose-body-is-one-long-chain.md)'s;
  each derivation is printed as the lexical catalogue's atoms, and in
  NewspeakNext an interpolated string's parts (`programAtomsOf`), with
  whitespace or a comment between two tokens, of one line inside a
  one-line string's interpolation, and kept only where the
  reference parser reads the printed tokens back as exactly the tree
  the walk derived (`claimCheck`), so that every program written is
  one `parseText_print` speaks of (`GenerateProofs.lean`);
- near misses of each program: a token deleted, two neighbouring
  tokens swapped, a reserved word where a name stands, and a header no
  dialect has -- `class`, an access modifier or another name as the
  language id -- about which nothing is claimed; no program the walk
  draws is so headed, since such a language id selects no dialect and
  the text is refused (`r[syntax.language-id.unknown]`), so these
  headers stand among the near misses, beside the fixtures that pin
  each (`formal-model/fixtures/syntax/README.md`, "The headers");
- every sequence of tokens up to a length over a reduced token
  alphabet, one token for each class the grammar tells apart
  (`tokenAlphabet`), printed with the separators `arrange` puts, in
  a code body, which the run reads in both dialects, and in a class
  declaration's head, a class header and an instance side of a module
  of each dialect, each in the dialect's own brackets.

Every function the run applies to a whole program's atoms or children
is a loop, so that a chain of any length is never recursed along: the
walk recurses as deep as the derivation nests, which its bound limits,
a chain's messages are built by one loop (`chainLoop`), the reading of
the printed atoms is a loop (`readingFrom_eq_readingFromLoop`), and two
trees are compared by a loop over a list of pending pairs
(`forestsAgree`).
-/

namespace FormalModel.Grammar

open FormalModel.Lexical Plausible

/-! ## The reading of printed atoms, as a loop -/

/-- `readingFrom` with the pieces read so far kept, last first: one loop
over the atoms. -/
def readingOnto : List Piece → Option Piece → Nat → List Atom → List Piece
  | done, previous, position, [] =>
    (Piece.token ⟨.endOfInput, position, position, joins previous⟩ :: done).reverse
  | done, previous, position, atom :: rest =>
    readingOnto (atom.pieceAt position (joins previous) :: done)
      (some (atom.pieceAt position (joins previous))) (position + bytesOf atom.spelling) rest

theorem readingOnto_eq (done : List Piece) (previous : Option Piece) (position : Nat)
    (atoms : List Atom) :
    readingOnto done previous position atoms = done.reverse ++ readingFrom previous position atoms := by
  induction atoms generalizing done previous position with
  | nil => simp [readingOnto, readingFrom]
  | cons atom rest inductionHypothesis => simp [readingOnto, readingFrom, inductionHypothesis]

/-- `readingFrom` as one loop. -/
def readingFromLoop (previous : Option Piece) (position : Nat) (atoms : List Atom) :
    List Piece :=
  readingOnto [] previous position atoms

/-- The reading of a generated program's atoms runs as a loop, so that
a chain of any length is read without recursing along it. -/
@[csimp] theorem readingFrom_eq_readingFromLoop : @readingFrom = @readingFromLoop := by
  funext previous position atoms
  simp [readingFromLoop, readingOnto_eq]

/-! ## Two trees compared by a loop -/

/-- Whether every pair of forests is one forest twice, compared node by
node through a list of the pairs still to compare: a loop, never a
recursion along a forest's siblings or a tree's depth. -/
def forestsAgree : List (DerivationForest × DerivationForest) → Bool
  | [] => true
  | (.nil, .nil) :: rest => forestsAgree rest
  | (.cons (.leaf token) tail, .cons (.leaf other) otherTail) :: rest =>
    token == other && forestsAgree ((tail, otherTail) :: rest)
  | (.cons (.node nonterminal alternative children) tail,
      .cons (.node otherNonterminal otherAlternative otherChildren) otherTail) :: rest =>
    nonterminal == otherNonterminal && alternative == otherAlternative &&
      forestsAgree ((children, otherChildren) :: (tail, otherTail) :: rest)
  | _ :: _ => false
termination_by pairs => (pairs.map fun pair => sizeOf pair.1).sum
decreasing_by all_goals simp_wf <;> omega

theorem forestsAgree_iff (pairs : List (DerivationForest × DerivationForest)) :
    forestsAgree pairs = true ↔ ∀ pair ∈ pairs, pair.1 = pair.2 := by
  induction pairs using forestsAgree.induct with
  | case1 => simp [forestsAgree]
  | case2 rest inductionHypothesis =>
    rw [forestsAgree, inductionHypothesis]
    simp
  | case3 token tail other otherTail rest inductionHypothesis =>
    rw [forestsAgree, Bool.and_eq_true, inductionHypothesis]
    simp only [beq_iff_eq, List.mem_cons, forall_eq_or_imp, DerivationForest.cons.injEq,
      DerivationTree.leaf.injEq, and_assoc]
  | case4 nonterminal alternative children tail otherNonterminal otherAlternative otherChildren
      otherTail rest inductionHypothesis =>
    rw [forestsAgree, Bool.and_eq_true, Bool.and_eq_true, inductionHypothesis]
    simp only [beq_iff_eq, List.mem_cons, forall_eq_or_imp, DerivationForest.cons.injEq,
      DerivationTree.node.injEq, and_assoc]
  | case5 head rest notNil notLeaf notNode =>
    rw [forestsAgree.eq_5 head rest notNil notLeaf notNode]
    simp only [Bool.false_eq_true, List.mem_cons, forall_eq_or_imp, false_iff, not_and]
    intro same
    obtain ⟨first, second⟩ := head
    simp only at same
    subst same
    cases first with
    | nil => exact absurd rfl notNil
    | cons tree tail =>
      cases tree with
      | leaf token => exact absurd rfl (notLeaf token tail token tail)
      | node nonterminal alternative children =>
        exact absurd rfl (notNode nonterminal alternative children tail nonterminal alternative
          children tail)

/-- Whether two trees are one, compared by `forestsAgree`. -/
def treesAgree (tree other : DerivationTree) : Bool :=
  forestsAgree [(.cons tree .nil, .cons other .nil)]

theorem treesAgree_iff (tree other : DerivationTree) : treesAgree tree other = true ↔ tree = other := by
  rw [treesAgree, forestsAgree_iff]
  simp

/-- Whether the reference parser's answer accepts its tokens with exactly
`tree`, decided by a loop. -/
def acceptsTree (result : ParseResult) (tree : DerivationTree) : Bool :=
  match result with
  | .success found [last] => last.kind == .endOfInput && treesAgree found tree
  | _ => false

theorem acceptsTree_accepted {result : ParseResult} {tree : DerivationTree}
    (accepts : acceptsTree result tree = true) : result.Accepted tree := by
  unfold acceptsTree at accepts
  split at accepts
  · rename_i found last
    rw [Bool.and_eq_true, beq_iff_eq, treesAgree_iff] at accepts
    exact ⟨last, accepts.1, by rw [accepts.2]⟩
  · cases accepts

/-! ## A generated program and its claim -/

/-- A generated program: the atoms it prints as -- tokens of the lexical
catalogue with whitespace or a comment between them -- and the
derivation tree the walk built, its leaves the tokens the printed text
reads as. -/
structure GeneratedProgram where
  atoms : List Atom
  tree : DerivationTree

/-- The text a program prints as. -/
def GeneratedProgram.text (program : GeneratedProgram) : String :=
  print program.atoms

/-- The terminals the program's atoms are read as, by the reading the
lexical generator proves (`lex_print`). -/
def GeneratedProgram.tokens (program : GeneratedProgram) : List GrammarToken :=
  tokensOf program.text (reading program.atoms)

/-- What a written program is claimed to be: atoms a program of the
dialect its text is read in prints (`programAtomsOf`), every two
neighbours of which may touch and every interpolation of which closes
in order (`interpolationsClose`), a text within the lexer's bound, and
terminals the reference parser accepts with exactly the program's tree. -/
def GeneratedProgram.Claimed (program : GeneratedProgram) : Prop :=
  (∀ atom ∈ program.atoms, atom ∈ programAtomsOf (dialectOfText program.text)) ∧
    chainJoinable program.atoms = true ∧
    interpolationsClose program.atoms = true ∧
    program.text.utf8ByteSize ≤ maximumSourceBytes ∧
    (parseModule program.tokens).Accepted program.tree

/-- The claim, decided: each part computed, two trees compared by a
loop. -/
def claimCheck (program : GeneratedProgram) : Bool :=
  -- The dialect is decided once: the text is as long as the program.
  let dialect := dialectOfText program.text
  program.atoms.all (fun atom => decide (atom ∈ programAtomsOf dialect)) &&
    chainJoinable program.atoms &&
    interpolationsClose program.atoms &&
    decide (program.text.utf8ByteSize ≤ maximumSourceBytes) &&
    acceptsTree (parseModule program.tokens) program.tree

theorem claimCheck_claimed {program : GeneratedProgram} (checked : claimCheck program = true) :
    program.Claimed := by
  unfold claimCheck at checked
  simp only [Bool.and_eq_true, List.all_eq_true, decide_eq_true_eq] at checked
  exact ⟨checked.1.1.1.1, checked.1.1.1.2, checked.1.1.2, checked.1.2,
    acceptsTree_accepted checked.2⟩

/-- A program that holds its claim, the only kind the generator yields. -/
abbrev ClaimedProgram := { program : GeneratedProgram // program.Claimed }

/-- The program with its claim, where the check holds. -/
def claimed? (program : GeneratedProgram) : Option ClaimedProgram :=
  if checked : claimCheck program = true then some ⟨program, claimCheck_claimed checked⟩
  else none

/-! ## The terminals' atoms -/

/-- The catalogue's token atoms of a kind, in its order. -/
def atomsOfKind (kind : TokenKind) : List Atom :=
  catalogue.filter fun atom => atom.kind == .token kind

/-- The token atoms of a kind a program of `dialect` may hold, in the
order of the atoms it prints (`programAtomsOf`): Newspeak3's `||` and
`<:`, NewspeakNext's `||`, the selectors its bars begin and an
interpolated string's heads, middles and tails. -/
def atomsOfKindIn (dialect : Dialect) (kind : TokenKind) : List Atom :=
  (programAtomsOf dialect).filter fun atom => atom.kind == .token kind

/-- The catalogue's identifier spelled `spelling`, none where it has
none. -/
def identifierAtom (spelling : String) : List Atom :=
  catalogue.filter fun atom => atom.kind == .token .identifier && atom.spelling == spelling.toList

/-- The catalogue's binary selector spelled `spelling`. -/
def selectorAtom (spelling : String) : List Atom :=
  catalogue.filter fun atom =>
    atom.kind == .token .binarySelector && atom.spelling == spelling.toList

/-- The names a generated program uses: identifiers no rule reads by
their text where a name stands -- no reserved word, which a name's place
refuses, not `lazy`, `where` or `_`, which begin a lazy slot, a where
clause and a wildcard, and not `extends` or `with`, which begin a
NewspeakNext superclass clause and mixin application -- so that a draw
reads as it was derived. -/
def nameAtoms : List Atom :=
  ["a", "zA9_", "r", "e", "rFF", "e1", "classy", "arg", "of", "message", "receiverType",
    "returnType"].flatMap identifierAtom

/-- The reserved words, which a near miss puts where a name stands. -/
def reservedAtoms : List Atom :=
  reservedWords.flatMap identifierAtom

/-- The numbers of a kind a program of `dialect` may hold: the
catalogue's, and NewspeakNext's own in a NewspeakNext program
(`catalogueOf`). -/
def numberAtomsIn (dialect : Dialect) (kind : TokenKind) : List Atom :=
  (catalogueOf dialect).filter fun atom => atom.kind == .token kind

/-- The radix numbers whose digits are below their radix
(`r[syntax.literal.number]`), so that a draw is not refused for its
number. -/
def wellFormedRadixAtoms (dialect : Dialect) : List Atom :=
  (numberAtomsIn dialect .radixNumber).filter fun atom =>
    TokenCondition.isNumberWellFormed ⟨.radixNumber, String.ofList atom.spelling, 0, 0, false⟩

/-- The atoms a terminal may be printed as in a program of `dialect`. -/
def terminalAtoms (dialect : Dialect) : Terminal → List Atom
  | .kind .identifier => nameAtoms
  | .kind .radixNumber => wellFormedRadixAtoms dialect
  | .kind .decimalNumber => numberAtomsIn dialect .decimalNumber
  | .kind kind => atomsOfKindIn dialect kind
  | .name => nameAtoms
  | .nameButNotReserved => nameAtoms
  | .nameButNotWith => nameAtoms
  | .nameButNotReservedNext => nameAtoms
  | .nameButNotReturn => nameAtoms
  | .accessModifier =>
    atomsOfKind .publicWord ++ atomsOfKind .protectedWord ++ atomsOfKind .privateWord
  | .string => atomsOfKind .singleQuotedString ++ atomsOfKind .doubleQuotedString
  | .word text => identifierAtom text
  | .selector text => selectorAtom text
  | .selectorButNotMinus =>
    (atomsOfKindIn dialect .binarySelector).filter fun atom => atom.spelling != ['-']
  | .closingAngle => atomsOfKind .greaterThan
  | .expectedBar => atomsOfKind .bar

/-! ## The printed atoms, as the walk emits them -/

/-- A chain of messages a program is to hold: its length, and whether its
messages are unary or binary. -/
structure ChainRequest where
  length : Nat
  binary : Bool

/-- How a random program is headed: by the language id of a dialect, or
by none, which selects Newspeak3 (`r[syntax.dialect]`). -/
inductive Header where
  | newspeak3
  | newspeakNext
  | none
  deriving DecidableEq, Repr

/-- The dialect a header selects, whose table the walk reads. -/
def Header.dialect : Header → Dialect
  | .newspeakNext => .newspeakNext
  | _ => .newspeak3

/-- The headers a program is drawn with, each as often. -/
def Header.all : List Header :=
  [.newspeak3, .newspeakNext, .none]

/-- What the walk has printed: the atoms, last first, the bytes they
take, whether the last one is a token, how many tokens there are,
whether the next token touches the one before, the chain still to
place, whether the walk ran out of fuel, whether the module's
class has not begun, whose access modifier is refused
(`r[syntax.module-class-access]`), the program's header, and the quotes
of the interpolated strings open, innermost first. -/
structure Emission where
  reversedAtoms : List Atom := []
  position : Nat := 0
  afterToken : Bool := false
  tokenCount : Nat := 0
  touchNext : Bool := false
  chain : Option ChainRequest := none
  failed : Bool := false
  beforeModuleClass : Bool := true
  header : Header := .none
  interpolations : List Char := []

/-- The emission with `atom` printed after it. -/
def Emission.emit (emission : Emission) (atom : Atom) : Emission :=
  { emission with
    reversedAtoms := atom :: emission.reversedAtoms
    position := emission.position + bytesOf atom.spelling
    afterToken := match atom.kind with
      | .token _ => true
      | _ => false }

/-- The emission with the token atom `atom` printed after it, and the
terminal the printed text reads it as: its kind, its spelling, its
offsets and whether it touches the token before (`tokenOf`). -/
def Emission.emitToken (emission : Emission) (atom : Atom) : Emission × GrammarToken :=
  let kind := match atom.kind with
    | .token kind => kind
    | _ => .identifier
  let token : GrammarToken := ⟨kind, String.ofList atom.spelling, emission.position,
    emission.position + bytesOf atom.spelling, emission.afterToken⟩
  let interpolations :=
    match kind, atom.spelling.head?, emission.interpolations with
    | .stringHead, some quote, strings => quote :: strings
    | .stringTail, _, _ :: outer => outer
    | _, _, strings => strings
  ({ emission.emit atom with
      tokenCount := emission.tokenCount + 1, touchNext := false,
      beforeModuleClass := emission.beforeModuleClass && kind != .classWord,
      interpolations }, token)

/-- The separators a draw may put between two tokens, from the
catalogue: whitespace of three kinds, a comment, the empty comment, and
a line comment with the line break that ends it. -/
def separatorChoices : List (List Atom) :=
  [[whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom " "],
    [whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom "\n"],
    [whitespaceAtom "\n"], [whitespaceAtom "\t"], [commentAtom false "(* x *)"],
    [commentAtom false "(**)"], [lineCommentAtom "/// x", whitespaceAtom "\n"]]

/-- The separators a draw may put between two tokens inside a one-line
string's interpolation, which holds no line break
(`r[lex.next.string.interpolation]`): a space, a tab and the comments
of one line. -/
def separatorChoicesOnOneLine : List (List Atom) :=
  [[whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom " "], [whitespaceAtom " "],
    [whitespaceAtom "\t"], [commentAtom false "(* x *)"], [commentAtom false "(**)"]]

/-- The emission with `separator` printed where the last token allows its
first character, a space otherwise, which every token allows. -/
def Emission.separate (emission : Emission) (separator : List Atom) : Emission :=
  let chosen :=
    match emission.reversedAtoms, separator with
    | last :: _, first :: _ => if joinable last first then separator else [whitespaceAtom " "]
    | _, _ => [whitespaceAtom " "]
  chosen.foldl Emission.emit emission

/-- The walk's state over Plausible's generator. -/
abbrev Draw := StateT Emission Gen

/-- A token printed: after nothing at the text's start or where it must
touch the token before, after a separator drawn otherwise. -/
def drawToken (atom : Atom) : Draw GrammarToken := do
  let emission ← get
  let separated ←
    if emission.reversedAtoms.isEmpty || emission.touchNext then pure emission
    else if emission.interpolations.isEmpty then do
      let index ← (Gen.chooseNatLt 0 separatorChoices.length (by decide) : Gen _)
      pure (emission.separate (separatorChoices.getD index.val []))
    else do
      let index ← (Gen.chooseNatLt 0 separatorChoicesOnOneLine.length (by decide) : Gen _)
      pure (emission.separate (separatorChoicesOnOneLine.getD index.val []))
  let (next, token) := separated.emitToken atom
  set next
  return token

/-- A random element of a list, none where it is empty. -/
def drawElement {α : Type} (elements : List α) : Gen (Option α) := do
  match elements with
  | [] => return none
  | first :: rest =>
    let index ← Gen.chooseNatLt 0 (rest.length + 1) (by omega)
    return (first :: rest)[index.val]?

/-! ## The least derivations -/

/-- A cost no derivation reaches: what a production without one costs. -/
def unreachableCost : Nat := 1000000

/-- The fewest tokens an expression derives, the nonterminals' costs
taken from `costs`. -/
def expressionCost (costs : Array Nat) : PegExpression → Nat
  | .terminal _ => 1
  | .nonterminal nonterminal => lookupTable unreachableCost costs nonterminal
  | .sequence items => sequenceCost costs items
  | .choice alternatives => choiceCost costs alternatives
  | .labeledChoice alternatives => choiceCost costs alternatives
  | .star _ => 0
  | .plus inner => expressionCost costs inner
  | .optional _ => 0
  | .notFollowedBy _ => 0
  | .followedBy _ => 0
  | .throwing inner _ => expressionCost costs inner
  | .touching inner => expressionCost costs inner
  | .level inner => expressionCost costs inner
  | .opensLevel inner => expressionCost costs inner
where
  sequenceCost (costs : Array Nat) : List PegExpression → Nat
    | [] => 0
    | item :: rest => min unreachableCost (expressionCost costs item + sequenceCost costs rest)
  choiceCost (costs : Array Nat) : List PegExpression → Nat
    | [] => unreachableCost
    | alternative :: rest => min (expressionCost costs alternative) (choiceCost costs rest)

/-- Every nonterminal's fewest tokens in a dialect, its least fixed
point. -/
def costsOf (dialect : Dialect) : Array Nat :=
  iterateTable (fun costs => tabulate fun nonterminal =>
      expressionCost costs (grammarTable dialect nonterminal))
    tableRounds (tabulate fun _ => unreachableCost)

/-- Newspeak3's costs, computed once. -/
def newspeak3Costs : Array Nat := costsOf .newspeak3

/-- NewspeakNext's costs, computed once. -/
def newspeakNextCosts : Array Nat := costsOf .newspeakNext

/-- Every nonterminal's fewest tokens in the dialect the walk reads. -/
def nonterminalCosts : Dialect → Array Nat
  | .newspeak3 => newspeak3Costs
  | .newspeakNext => newspeakNextCosts

/-- The index of the first alternative of least cost. -/
def leastAlternative (dialect : Dialect) (alternatives : List PegExpression) : Nat :=
  let costs := alternatives.map (expressionCost (nonterminalCosts dialect))
  let least := costs.foldl min unreachableCost
  costs.findIdx (· == least)

/-! ## The walk -/

/-- How far a draw goes before it takes the least derivations: the
nonterminals nested, those nested within a type, and the tokens
printed. -/
structure Bounds where
  depth : Nat := 48
  typeDepth : Nat := 8
  tokens : Nat := 160

/-- Where the walk stands: how many nonterminals it has entered, and how
many of them since it entered a type -- 0 outside one -- so that the
type grammar, which every class and message pattern may begin with and
which nests within itself at every turn, does not take a draw's whole
bound. -/
structure Place where
  depth : Nat := 0
  typeDepth : Nat := 0

/-- The nonterminals that begin a type. -/
def beginsType : Nonterminal → Bool
  | .type | .typeArguments | .classTypeParameters | .selectorTypeParameters | .whereClause =>
    true
  | _ => false

/-- The place one nonterminal further in. -/
def Place.enter (place : Place) (nonterminal : Nonterminal) : Place :=
  { depth := place.depth + 1,
    typeDepth := if place.typeDepth > 0 || beginsType nonterminal then place.typeDepth + 1 else 0 }

/-- Whether an optional part begins a type, which a draw takes one time
in six rather than one in two. -/
def optionalType : PegExpression → Bool
  | .nonterminal nonterminal => beginsType nonterminal || nonterminal == .returnType
  | _ => false

/-- The fuel of a walk: the nonterminals it may nest, beyond its bound's
depth enough for every least derivation. -/
def walkFuel (bounds : Bounds) : Nat := bounds.depth + 200

/-- Whether the walk takes the least derivations from here. -/
def leastFrom (bounds : Bounds) (place : Place) : Draw Bool := do
  return bounds.depth ≤ place.depth || bounds.typeDepth ≤ place.typeDepth ||
    bounds.tokens ≤ (← get).tokenCount

/-- An alternative drawn among those that derive something, or the
least one. -/
def drawAlternative (bounds : Bounds) (place : Place) (alternatives : List PegExpression) :
    Draw Nat := do
  let dialect := (← get).header.dialect
  if ← leastFrom bounds place then return leastAlternative dialect alternatives
  let reachable := (List.range alternatives.length).filter fun index =>
    expressionCost (nonterminalCosts dialect) (alternatives.getD index (.sequence [])) <
      unreachableCost
  return (← (drawElement reachable : Gen _)).getD 0

/-- How often a repetition repeats: none or once for the least
derivation, up to twice more otherwise. -/
def drawRepetitions (bounds : Bounds) (place : Place) (atLeast : Nat) : Draw Nat := do
  if ← leastFrom bounds place then return atLeast
  let more ← (Gen.chooseNatLt 0 3 (by decide) : Gen _)
  return atLeast + more.val

/-- The program's language id, printed: `Newspeak3` or `NewspeakNext`,
the dialect its header selects (`r[syntax.dialect]`). -/
def drawLanguageId : Draw (List DerivationTree) := do
  let atom := match (← get).header with
    | .newspeak3 => (identifierAtom "Newspeak3").head?
    | .newspeakNext => (identifierAtom "NewspeakNext").head?
    | .none => none
  match atom with
  | some atom =>
    let token ← drawToken atom
    return [.node .languageId 1 (.cons (.leaf token) .nil)]
  | none =>
    modify fun emission => { emission with failed := true }
    return []

/-- A name's or a number's primary for a chain's binary message: the
nonterminals the book derives it through. -/
def operandTree (token : GrammarToken) : DerivationTree :=
  if token.kind == .decimalNumber then
    .node .primary 2 (.cons (.node .literal 0 (.cons (.node .number 0 (.cons (.leaf token) .nil))
      .nil)) .nil)
  else .node .primary 0 (.cons (.leaf token) .nil)

/-- The operators of a chain's binary messages. -/
def chainOperators : List Atom :=
  ["+", "-", "*", "->", ","].flatMap selectorAtom

/-- The operands of a chain's binary messages: names and decimal
numbers. -/
def chainOperands : List Atom :=
  nameAtoms ++ atomsOfKind .decimalNumber

/-- The atom drawn from a list by a random number, the first where the
list is empty -- which none of the chain's lists is. -/
def pickAtom (atoms : List Atom) (generator : StdGen) : Atom × StdGen :=
  let (index, next) := randNat generator 0 (atoms.length - 1)
  (atoms.getD index (whitespaceAtom " "), next)

/-- `count` more messages of a chain printed after `emission`, each after
a space, the messages built so far given last first: one loop, so that a
chain of any length is built without recursing along it. -/
def chainLoop (binary : Bool) :
    Nat → Emission → List DerivationTree → StdGen → Emission × List DerivationTree
  | 0, emission, built, _ => (emission, built)
  | count + 1, emission, built, generator =>
    if binary then
      let (operator, afterOperator) := pickAtom chainOperators generator
      let (operand, afterOperand) := pickAtom chainOperands afterOperator
      let (withOperator, operatorToken) := (emission.separate [whitespaceAtom " "]).emitToken operator
      let (withOperand, operandToken) := (withOperator.separate [whitespaceAtom " "]).emitToken operand
      let message := DerivationTree.node .binaryMessage 0
        (.cons (.node .binaryOperator 0 (.cons (.leaf operatorToken) .nil))
          (.cons (operandTree operandToken) .nil))
      chainLoop binary count withOperand (message :: built) afterOperand
    else
      let (name, afterName) := pickAtom nameAtoms generator
      let (withName, nameToken) := (emission.separate [whitespaceAtom " "]).emitToken name
      let message := DerivationTree.node .unaryMessage 0 (.cons (.leaf nameToken) .nil)
      chainLoop binary count withName (message :: built) afterName

/-- The chain a program was asked to hold, printed as its `messages`
node: the first alternative's unary messages, or the second's binary
ones. -/
def drawChain (request : ChainRequest) : Draw (List DerivationTree) := do
  let seed ← (Gen.chooseNatLt 0 1000000000 (by decide) : Gen _)
  let emission ← get
  let (printed, built) :=
    chainLoop request.binary request.length { emission with chain := none } [] (mkStdGen seed.val)
  set printed
  let alternative := if request.binary then 1 else 0
  return [.node .messages alternative (.ofReversed built .nil)]

mutual

/-- The children an expression derives, drawn: a terminal one of its
atoms, a nonterminal a node of the alternative drawn, every optional
part, repetition and inner choice drawn, the predicates deriving
nothing. `fuel` bounds the nonterminals nested; `place` counts them for
the bounds past which the least derivations are taken. -/
def walk (bounds : Bounds) (fuel : Nat) (place : Place) (expression : PegExpression) :
    Draw (List DerivationTree) :=
  match expression with
  | .terminal terminal => do
    let emission ← get
    -- A tail closes the innermost interpolation, so it is of its quote.
    let atoms := (terminalAtoms emission.header.dialect terminal).filter fun atom =>
      atom.kind != .token .stringTail || atom.spelling.getLast? == emission.interpolations.head?
    match ← (drawElement atoms : Gen _) with
    | some atom => return [.leaf (← drawToken atom)]
    | none =>
      modify fun emission => { emission with failed := true }
      return []
  | .nonterminal nonterminal =>
    match fuel with
    | 0 => do
      modify fun emission => { emission with failed := true }
      return []
    | remaining + 1 => do
      let emission ← get
      match nonterminal, emission.chain with
      | .messages, some request => drawChain request
      | .languageId, _ => drawLanguageId
      | _, _ =>
        let alternatives := (grammarTable emission.header.dialect nonterminal).alternativesOf.1
        let index ← drawAlternative bounds place alternatives
        let children ← walk bounds remaining (place.enter nonterminal) (alternatives.getD index (.sequence []))
        return [.node nonterminal index (.ofReversed children.reverse .nil)]
  | .sequence items => walkItems bounds fuel place items
  | .choice alternatives => do
    let index ← drawAlternative bounds place alternatives
    walkChosen bounds fuel place index alternatives
  | .labeledChoice alternatives => do
    let index ← drawAlternative bounds place alternatives
    walkChosen bounds fuel place index alternatives
  | .star inner => do
    let count ← drawRepetitions bounds place 0
    walkRepeated bounds fuel place count inner
  | .plus inner => do
    let count ← drawRepetitions bounds place 1
    walkRepeated bounds fuel place count inner
  | .optional inner => do
    -- The language id stands where the header asks for one, and only
    -- there.
    if inner matches .nonterminal .languageId then
      if (← get).header == .none then return [] else return ← walk bounds fuel place inner
    if ← leastFrom bounds place then return []
    if inner matches .terminal .accessModifier then
      if (← get).beforeModuleClass then return []
    let present ← (Gen.chooseNatLt 0 6 (by decide) : Gen _)
    if present.val < (if optionalType inner then 1 else 3) then walk bounds fuel place inner else return []
  | .notFollowedBy _ => return []
  | .followedBy _ => return []
  | .throwing inner _ => walk bounds fuel place inner
  | .touching inner => do
    modify fun emission => { emission with touchNext := true }
    walk bounds fuel place inner
  | .level inner => walk bounds fuel place inner
  | .opensLevel inner => walk bounds fuel place inner
termination_by (fuel, sizeOf expression, 0)
decreasing_by all_goals (simp_wf; first | (apply Prod.Lex.left; omega) |
  (apply Prod.Lex.right; apply Prod.Lex.left; omega))

/-- A sequence's items, each walked after the one before. -/
def walkItems (bounds : Bounds) (fuel : Nat) (place : Place) (items : List PegExpression) :
    Draw (List DerivationTree) :=
  match items with
  | [] => return []
  | item :: rest => do
    let first ← walk bounds fuel place item
    let later ← walkItems bounds fuel place rest
    return first ++ later
termination_by (fuel, sizeOf items, 0)
decreasing_by all_goals (simp_wf; apply Prod.Lex.right; apply Prod.Lex.left; omega)

/-- The alternative at `index`, walked. -/
def walkChosen (bounds : Bounds) (fuel : Nat) (place : Place) (index : Nat) (alternatives : List PegExpression) :
    Draw (List DerivationTree) :=
  match alternatives, index with
  | [], _ => return []
  | alternative :: _, 0 => walk bounds fuel place alternative
  | _ :: rest, next + 1 => walkChosen bounds fuel place next rest
termination_by (fuel, sizeOf alternatives, 0)
decreasing_by all_goals (simp_wf; apply Prod.Lex.right; apply Prod.Lex.left; omega)

/-- An expression walked `count` times, one after another. -/
def walkRepeated (bounds : Bounds) (fuel : Nat) (place : Place) (count : Nat) (inner : PegExpression) :
    Draw (List DerivationTree) :=
  match count with
  | 0 => return []
  | more + 1 => do
    let first ← walk bounds fuel place inner
    let later ← walkRepeated bounds fuel place more inner
    return first ++ later
termination_by (fuel, sizeOf inner, count)
decreasing_by all_goals (simp_wf; apply Prod.Lex.right; first | (apply Prod.Lex.left; omega) |
  (apply Prod.Lex.right; omega))

end

/-- One draft of a program headed by `header`: the compilation unit
walked from an empty emission, holding `chain` where one is asked. None
where the walk ran out of fuel, or did not reach a chain's place. -/
def draftProgram (bounds : Bounds) (header : Header) (chain : Option ChainRequest) :
    Gen (Option GeneratedProgram) := do
  let (children, emission) ←
    (walk bounds (walkFuel bounds) {} (.nonterminal .compilationUnit)).run { chain, header }
  match children, emission.failed, emission.chain with
  | [tree], false, none => return some ⟨emission.reversedAtoms.reverse, tree⟩
  | _, _, _ => return none

/-! ## Near misses -/

/-- The indices of a program's token atoms. -/
def tokenIndices (atoms : Array Atom) : Array Nat :=
  (Array.range atoms.size).filter fun index =>
    match atoms[index]?.map Atom.kind with
    | some (.token _) => true
    | _ => false

/-- The text of atoms, as an array. -/
def spellingOfArray (atoms : Array Atom) : List Char :=
  atoms.foldr (fun atom rest => atom.spelling ++ rest) []

/-- The language ids a program's header may print. -/
def languageIdAtoms : List Atom :=
  identifierAtom "Newspeak3" ++ identifierAtom "NewspeakNext"

/-- The language ids no dialect has that a header near miss prints: the
class word and the access modifiers, which a language id's first
alternative reads before a category or a class (`r[syntax.language-id]`),
and a name no dialect is called. -/
def unknownHeaderAtoms : List Atom :=
  atomsOfKind .classWord ++ atomsOfKind .publicWord ++ atomsOfKind .protectedWord ++
    atomsOfKind .privateWord ++ identifierAtom "zA9_"

/-- The near misses of a program, each drawn afresh: a token deleted, a
token swapped with the next one, a reserved word in place of a name, a
language id no dialect has in place of the program's own or before its
first token where it has none, an interpolation left open -- its string's
last tail deleted, or a head put before a token where no string
interpolates -- and an interpolation's `)` dropped -- a middle's or a
tail's, or else a `)` token deleted; nothing is claimed about them. -/
def nearMisses (atoms : List Atom) : Gen (List Mutation) := do
  let array := atoms.toArray
  let tokens := tokenIndices array
  let deletedAt ← drawElement tokens.toList
  let deleted := match deletedAt with
    | some index => array.eraseIdxIfInBounds index
    | none => array
  let swappedAt ← drawElement (List.range (tokens.size - 1))
  let swapped := match swappedAt with
    | some position =>
      let first := tokens.getD position 0
      let second := tokens.getD (position + 1) 0
      (array.set! first (array.getD second (whitespaceAtom " "))).set! second
        (array.getD first (whitespaceAtom " "))
    | none => array
  let names := tokens.toList.filter fun index => (array.getD index (whitespaceAtom " ")) ∈ nameAtoms
  let namedAt ← drawElement names
  let word ← drawElement reservedAtoms
  let reserved := match namedAt, word with
    | some index, some word => array.set! index word
    | _, _ => array
  let header ← drawElement unknownHeaderAtoms
  let headed := match header, tokens[0]? with
    | some header, some first =>
      if array.getD first (whitespaceAtom " ") ∈ languageIdAtoms then array.set! first header
      else (array.toList.take first ++ [header, whitespaceAtom " "] ++ array.toList.drop first).toArray
    | _, _ => array
  let kindAt := fun (kind : TokenKind) =>
    tokens.toList.filter fun index => (array.getD index (whitespaceAtom " ")).kind == .token kind
  let tails := kindAt .stringTail
  let insertedAt ← drawElement tokens.toList
  let unclosed := match tails.getLast?, insertedAt with
    | some index, _ => array.eraseIdxIfInBounds index
    | none, some index =>
      (array.toList.take index ++ (InterpolationShape.head '"' []).atom :: array.toList.drop index).toArray
    | none, none => array
  let closers ← drawElement (kindAt .stringMiddle ++ tails)
  let parenthesisAt ← drawElement (kindAt .rightParenthesis)
  let dropped := match closers, parenthesisAt with
    | some index, _ =>
      let closer := array.getD index (whitespaceAtom " ")
      array.set! index { closer with spelling := closer.spelling.drop 1 }
    | none, some index => array.eraseIdxIfInBounds index
    | none, none => array
  return [⟨"deleted", spellingOfArray deleted⟩, ⟨"swapped", spellingOfArray swapped⟩,
    ⟨"reserved", spellingOfArray reserved⟩, ⟨"header", spellingOfArray headed⟩,
    ⟨"unclosed", spellingOfArray unclosed⟩, ⟨"dropped", spellingOfArray dropped⟩]

/-- How many near misses `nearMisses` makes of each program. -/
def nearMissesPerProgram : Nat := 6

/-! ## Random programs -/

/-- How many drafts a program may take before the generator gives up on
it, which fails the run (`generate-syntax`). -/
def maximumDrafts : Nat := 400

/-- A draft headed by `header` that holds its claim, drawn among at most
`remaining` more, with how many were drawn in all. The header stays the
same across the drafts, so that a header whose drafts are refused more
often -- a NewspeakNext walk that reaches a `<:` -- is not made rarer
among the programs. -/
def claimedDraft (bounds : Bounds) (header : Header) (chain : Option ChainRequest) :
    Nat → Nat → Gen (Option (ClaimedProgram × Nat))
  | 0, _ => return none
  | remaining + 1, drawn => do
    match (← draftProgram bounds header chain).bind claimed? with
    | some program => return some (program, drawn + 1)
    | none => claimedDraft bounds header chain remaining (drawn + 1)

/-- The chains the first programs of a run hold: issue 277's length, of
unary and of binary messages. -/
def chainRequests : List ChainRequest :=
  [⟨20000, false⟩, ⟨20000, true⟩]

/-- A random program, its near misses, and how many drafts it took. -/
structure RandomProgram where
  program : ClaimedProgram
  nearMisses : List Mutation
  drafts : Nat

/-- Up to `count` random programs, the first ones holding the long
chains; a program none of whose drafts held its claim left out, which
the executable counts as a failure. -/
def randomPrograms (bounds : Bounds) (count : Nat) : Gen (List RandomProgram) := do
  let drawn ← (List.range count).mapM fun index => do
    let header := (← drawElement Header.all).getD .none
    match ← claimedDraft bounds header chainRequests[index]? maximumDrafts 0 with
    | some (program, drafts) =>
      return some ⟨program, ← nearMisses program.val.atoms, drafts⟩
    | none => return none
  return drawn.filterMap id

/-- How large Plausible's size is for a run: none of the walk's draws
reads it. -/
def generatorSize : Nat := 100

/-- `count` random programs drawn from `seed`: the same on every platform
and run, so that a seed the log printed repeats a failing run. -/
def randomProgramsFrom (seed count : Nat) : Except String (List RandomProgram) :=
  match ReaderT.run (StateT.run (randomPrograms {} count) (ULift.up (mkStdGen seed)))
      ⟨generatorSize⟩ with
  | .ok (programs, _) => .ok programs
  | .error (.genError message) => .error message

/-! ## Every short token sequence over a reduced alphabet -/

/-- Newspeak3's catalogue's token atom of a kind spelled so, as a list of
at most one: the alphabet holds `||` and `<:`, which a NewspeakNext frame
reads as its own lexer reads them. -/
def tokenAtomOf (kind : TokenKind) (spelling : String) : List Atom :=
  (catalogueOf .newspeak3).filter fun atom =>
    atom.kind == .token kind && atom.spelling == spelling.toList

/-- The reduced token alphabet: one token for each class of tokens the
grammar tells apart, so that every short sequence over it meets every
choice a short sequence can reach. -/
def tokenAlphabet : List Atom :=
  -- A name: an identifier no rule reads by its text.
  tokenAtomOf .identifier "a" ++
  -- The reserved words a production spells: `self` a primary of its own
  -- and an inheritance prefix, `super` a primary a message must follow,
  -- `outer` an outer send and a prefix, and `nil` a literal, read as
  -- `true` and `false` are.
  tokenAtomOf .identifier "self" ++ tokenAtomOf .identifier "super" ++
  tokenAtomOf .identifier "outer" ++ tokenAtomOf .identifier "nil" ++
  -- The words the grammar reads by their text beside them: `lazy`, which
  -- begins a lazy slot, `_`, a pattern's wildcard, and `where`, which
  -- begins a message pattern's where clause, `a where {` three tokens in
  -- the instance side. The words read only inside a where clause --
  -- `arg`, `of`, `message`, `receiverType` and `returnType` -- stand
  -- after its `{`, four tokens and more into a sequence, which no frame
  -- reaches within the gate's three; and the language ids `Newspeak3`
  -- and `NewspeakNext` stand only before a module's class, where no
  -- frame puts a sequence, so they read as any name there.
  tokenAtomOf .identifier "lazy" ++ tokenAtomOf .identifier "_" ++
  tokenAtomOf .identifier "where" ++
  -- NewspeakNext's contextual words, each a name in Newspeak3: `extends`,
  -- which begins a superclass clause or is a unary pattern before a `{`,
  -- `with`, which begins a mixin application or is a clause's unary
  -- message before a `{`, `object`, which begins an object literal
  -- before a `{` or `extends`, and `satisfies`, a bound's word after a
  -- type parameter's name; `method`, which begins a method after its
  -- access modifier, `method a {` three tokens in the instance side; and
  -- `return`, which begins a return, reserved where a name stands.
  tokenAtomOf .identifier "extends" ++ tokenAtomOf .identifier "with" ++
  tokenAtomOf .identifier "object" ++ tokenAtomOf .identifier "satisfies" ++
  tokenAtomOf .identifier "method" ++ tokenAtomOf .identifier "return" ++
  -- `class`, which begins a class declaration and may be a language id.
  tokenAtomOf .classWord "class" ++
  -- An access modifier, the three read alike.
  tokenAtomOf .publicWord "public" ++
  -- A keyword, and a setter keyword.
  tokenAtomOf .keyword "a:" ++ tokenAtomOf .setterKeyword "x::" ++
  -- A string, the two kinds read alike, and a symbol.
  tokenAtomOf .singleQuotedString "'a'" ++ tokenAtomOf .symbol "#a" ++
  -- A decimal number, which a `-` joined before it signs, and a radix
  -- number, which none does.
  tokenAtomOf .decimalNumber "0" ++ tokenAtomOf .radixNumber "16r1F" ++
  -- The binary selectors a production spells: `-`, a number's sign and
  -- the one selector a `||` never joins; `,` between type arguments; `/`
  -- a type operator; `?` before a pattern's name; and `+`, a selector
  -- with no other role; and `->`, NewspeakNext's return type's arrow.
  tokenAtomOf .binarySelector "-" ++ tokenAtomOf .binarySelector "," ++
  tokenAtomOf .binarySelector "->" ++
  tokenAtomOf .binarySelector "/" ++ tokenAtomOf .binarySelector "?" ++
  tokenAtomOf .binarySelector "+" ++
  -- Every punctuation token, each its own terminal: `=`, `::=`, `<` and
  -- `>`, `|` and `||`, the brackets, `^`, `.`, `;`, `:`, `<:` and `<-:`.
  tokenAtomOf .equals "=" ++ tokenAtomOf .colonColonEquals "::=" ++
  tokenAtomOf .lessThan "<" ++ tokenAtomOf .greaterThan ">" ++ tokenAtomOf .bar "|" ++
  tokenAtomOf .doubleBar "||" ++ tokenAtomOf .leftParenthesis "(" ++
  tokenAtomOf .rightParenthesis ")" ++ tokenAtomOf .leftBracket "[" ++
  tokenAtomOf .rightBracket "]" ++ tokenAtomOf .leftBrace "{" ++ tokenAtomOf .rightBrace "}" ++
  tokenAtomOf .caret "^" ++ tokenAtomOf .dot "." ++ tokenAtomOf .semicolon ";" ++
  tokenAtomOf .colon ":" ++ tokenAtomOf .mixinOperator "<:" ++
  tokenAtomOf .eventualSendOperator "<-:"

/-- The alphabet's size, which `docs/design/formal-model.md` and
`xtask/src/generated_programs.rs` state: a token added or removed fails
this line, so that both are corrected with it. -/
theorem tokenAlphabet_length : tokenAlphabet.length = 46 := by decide +kernel

/-- Where an exhaustive sequence stands: a code body alone, which the run
reads in each dialect, or in a module of each dialect -- headed by no
language id, which selects Newspeak3, or by `NewspeakNext` -- a class
declaration's head between the class's name and its body, its
superclass clause and mixin applications among what stands there, a
class header's slots and expressions, or an instance side's members,
each in the dialect's own brackets, so that a production one dialect
has of its own meets every short sequence. The class side's members are
the instance side's production, and its opening, `) : (` or `} : {`, a
sequence the instance side's frame reaches. -/
inductive ExhaustiveFrame where
  | codeBody
  | classDeclaration (dialect : Dialect)
  | classHeader (dialect : Dialect)
  | instanceSide (dialect : Dialect)
  deriving DecidableEq, Repr

/-- Every frame, each the name of its directory. -/
def ExhaustiveFrame.all : List (ExhaustiveFrame × String) :=
  [(.codeBody, "code-body"), (.classDeclaration .newspeak3, "class-declaration"),
    (.classHeader .newspeak3, "class-header"),
    (.instanceSide .newspeak3, "instance-side"),
    (.classDeclaration .newspeakNext, "class-declaration-newspeaknext"),
    (.classHeader .newspeakNext, "class-header-newspeaknext"),
    (.instanceSide .newspeakNext, "instance-side-newspeaknext")]

/-- The header of a module frame in a dialect: none for Newspeak3, which
no language id selects, and `NewspeakNext` for its own. -/
def frameHeader : Dialect → List Atom
  | .newspeak3 => []
  | .newspeakNext => tokenAtomOf .identifier "NewspeakNext"

/-- The class declaration a module frame's sequence stands in, up to
its body: `class a`. -/
def frameClass : List Atom :=
  tokenAtomOf .classWord "class" ++ tokenAtomOf .identifier "a"

/-- What opens a class body's group in a dialect, the header's and the
instance side's: Newspeak3's `(`, NewspeakNext's `{`. -/
def frameOpen : Dialect → List Atom
  | .newspeak3 => tokenAtomOf .leftParenthesis "("
  | .newspeakNext => tokenAtomOf .leftBrace "{"

/-- What closes a class body's group in a dialect: Newspeak3's `)`,
NewspeakNext's `}`. -/
def frameClose : Dialect → List Atom
  | .newspeak3 => tokenAtomOf .rightParenthesis ")"
  | .newspeakNext => tokenAtomOf .rightBrace "}"

/-- What stands between a class declaration's head and its body in a
dialect: Newspeak3's `=`, and nothing in NewspeakNext. -/
def frameEquals : Dialect → List Atom
  | .newspeak3 => tokenAtomOf .equals "="
  | .newspeakNext => []

/-- A sequence in its frame after the dialect's header -- `class a … = ( ) ( )`,
`class a = ( … ) ( )` or `class a = ( ) ( … )` in Newspeak3, `class a … { } { }`,
`class a { … } { }` or `class a { } { … }` in NewspeakNext -- or nothing. -/
def ExhaustiveFrame.wrap (frame : ExhaustiveFrame) (sequence : List Atom) : List Atom :=
  let group (dialect : Dialect) (inside : List Atom) :=
    frameOpen dialect ++ inside ++ frameClose dialect
  match frame with
  | .codeBody => sequence
  | .classDeclaration dialect =>
    frameHeader dialect ++ frameClass ++ sequence ++ frameEquals dialect ++ group dialect [] ++
      group dialect []
  | .classHeader dialect =>
    frameHeader dialect ++ frameClass ++ frameEquals dialect ++ group dialect sequence ++
      group dialect []
  | .instanceSide dialect =>
    frameHeader dialect ++ frameClass ++ frameEquals dialect ++ group dialect [] ++
      group dialect sequence

/-- The token sequence of exactly `length` tokens numbered `index` over
the alphabet: the index's digits in base the alphabet's size, the first
token the most significant. -/
def exhaustiveSequence (length index : Nat) : List Atom :=
  (List.range length).foldl
    (fun (rest, sequence) _ =>
      (rest / tokenAlphabet.length,
        tokenAlphabet.getD (rest % tokenAlphabet.length) (whitespaceAtom " ") :: sequence))
    (index, []) |>.2

/-- The text of a sequence in its frame, printed with the separators
`arrange` puts where two tokens may not touch. -/
def exhaustiveProgram (frame : ExhaustiveFrame) (length index : Nat) : List Char :=
  spellingOf (arrange (frame.wrap (exhaustiveSequence length index)))

end FormalModel.Grammar
