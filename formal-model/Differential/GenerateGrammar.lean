import Lean
import FormalModel.Grammar.Lookaheads
import FormalModel.Lexical.ProductionsEquivalence

/-!
# `generate-grammar`

`lake exe generate-grammar` prints the book's grammar blocks
(`docs/spec/language/grammar.md`) and its lexical blocks
(`docs/spec/language/lexical-structure.md`) from the model, which is
both chapters' one source (`docs/design/formal-model.md`, "The book",
decisions 9 and 45). Each lexical rule with productions holds one
region of one `text` block, its productions printed from
`Lexical/Productions.lean`'s `production`, each proved equal to the
relation of the segmentation it states (`ProductionsEquivalence.lean`).
For
each rule of the book that has productions it prints one region, between
`<!-- generated: <rule> -->` and `<!-- end generated -->`, of two `text`
blocks:

- the grammar: each production's alternatives as the constructors of
  `Derives` state them, one alternative a constructor, in the
  constructors' order, its premises -- the points where the PEG's order,
  a predicate or a greedy part is a rule of the language -- written as
  the predicates `!x` and `&x` where they read the tokens;
- the PEG beside it, `grammarTable`'s production, with its labels, its
  throws and the nesting limit's levels.

A production the two dialects state alike is printed once; one they
state differently is printed for each dialect, marked with its name.
The named predicates `messageBegins` and `operandBegins` are defined in
both blocks, under `r[syntax.super]`.

The constructors are read off the relation itself when this module is
elaborated (`derives_constructors%`), so that what the book prints is
what the relation states, and an alternative added, removed or changed
in `Derivation.lean` changes the book's text at the next run. The
predicate printed for a premise is the expression proved, in
`Grammar/Lookaheads.lean`, to ask what the premise's function answers
in both of the book's readings (`PremisePredicate`), taken by the
function's name from the predicate's type (`premise_predicates%`); a
premise that asks something else is written through the predicate its
`DialectPremise` or `MemberPremise` pairs it with, by the theorem the
pairing carries (`translated_premises%`); a premise whose function has
no such predicate or pairing, or is no bare constant, or that stands where the
generator cannot place it, fails the elaboration, naming the
constructor. The `lean` gate compares the regions with the book's and
fails naming each that differs; `cargo xtask grammar-blocks` writes them
(`xtask/src/grammar_blocks.rs`).
-/

open Lean Elab Term Meta FormalModel FormalModel.Lexical FormalModel.Grammar

namespace GenerateGrammar

/-! ## The relation's constructors as data -/

/-- Which tokens a premise of a constructor reads: those from the
derivation's start, its first token, those after its first token,
those after the derivation, or the children it derived. -/
inductive Reading where
  | input
  | head
  | tail
  | rest
  | children
  deriving BEq, Repr

/-- A premise of a constructor: a Boolean function of the tokens it
reads, asked to answer `holds`, or, for a dialect premise, to answer
the constructor's dialect. -/
structure Premise where
  function : String
  reading : Reading
  holds : Bool

/-- One constructor of `Derives`: the nonterminal it derives, the
alternative of the book's production it numbers, the dialect it holds
in -- every dialect where it holds in any --, its items and its premises. -/
structure Constructor where
  name : String
  nonterminal : Nonterminal
  alternative : Nat
  dialect : Option Dialect
  items : List Item
  premises : List Premise

/-- A name's last component, the constructor's or the function's own
name. -/
def lastComponent : Name → String
  | .str _ text => text
  | other => other.toString

/-- Where a premise's argument stands among the conclusion's arguments
`input`, `rest` and `tree`. -/
def readingOf (input rest tree argument : Expr) : MetaM Name := do
  if argument == input then return ``Reading.input
  if argument == rest then return ``Reading.rest
  if input.isAppOfArity ``List.cons 3 then
    if argument == input.getArg! 1 then return ``Reading.head
    if argument == input.getArg! 2 then return ``Reading.tail
  if tree.isAppOfArity ``DerivationTree.node 3 && argument == tree.getArg! 2 then
    return ``Reading.children
  throwError "a premise reads {argument}, which is neither the input, its first token, \
    the tokens after it, the rest nor the children"

/-- `derives_constructors%`, a `List Constructor`: every constructor of
`Derives`, in order, read off its type. A hypothesis that is no
`DerivesItems` and no premise of the form `function variable = value`
fails the elaboration, so that a constructor of another shape cannot be
printed wrong. -/
elab "derives_constructors%" : term => do
  let inductiveInfo ← getConstInfoInduct ``Derives
  let mut entries : Array Expr := #[]
  for constructor in inductiveInfo.ctors do
    let constructorInfo ← getConstInfoCtor constructor
    let entry ← forallTelescope constructorInfo.type fun parameters conclusion => do
      let arguments := conclusion.getAppArgs
      unless arguments.size == 5 do
        throwError "{constructor}: its conclusion is not `Derives` applied to five arguments"
      let dialect := arguments[0]!
      let nonterminal := arguments[1]!
      let input := arguments[2]!
      let rest := arguments[3]!
      let tree := arguments[4]!
      unless tree.isAppOfArity ``DerivationTree.node 3 do
        throwError "{constructor}: its tree is not a node"
      let alternative := tree.getArg! 1
      let dialectEntry :=
        if dialect.isFVar then mkApp (mkConst ``Option.none [Level.zero]) (mkConst ``Dialect)
        else mkApp2 (mkConst ``Option.some [Level.zero]) (mkConst ``Dialect) dialect
      let mut items : Option Expr := none
      let mut premises : Array Expr := #[]
      for parameter in parameters do
        let type ← inferType parameter
        unless ← isProp type do continue
        if type.isAppOf ``DerivesItems then
          let listed := type.getArg! 1
          if listed.hasFVar then
            throwError "{constructor}: its items depend on its variables"
          items := some listed
        else if type.isAppOfArity ``Eq 3 then
          let function := type.getArg! 1
          let value := type.getArg! 2
          -- The function must be a bare constant applied to one
          -- argument: a premise through a partially applied or a
          -- composite function would be printed as its head's
          -- predicate, which says something else.
          unless function.isApp && function.appFn!.isConst do
            throwError "{constructor}: a premise of no bare named function, {type}"
          let name := function.appFn!.constName!
          let reading ← readingOf input rest tree function.appArg!
          let holds ←
            if value.isConstOf ``Bool.true then pure true
            else if value.isConstOf ``Bool.false then pure false
            else if value == dialect then pure true
            else throwError "{constructor}: a premise asking for {value}"
          premises := premises.push (mkApp3 (mkConst ``Premise.mk)
            (mkStrLit (lastComponent name)) (mkConst reading) (toExpr holds))
        else
          throwError "{constructor}: a hypothesis the generator cannot print, {type}"
      -- An alternative that reads nothing, `empty`, states no items:
      -- it leaves its input and derives no children.
      let found ← match items with
        | some found => pure found
        | none =>
          if rest == input && (tree.getArg! 2).isConstOf ``DerivationForest.nil then
            pure (mkApp (mkConst ``List.nil [Level.zero]) (mkConst ``Item))
          else throwError "{constructor}: no `DerivesItems` hypothesis"
      return mkAppN (mkConst ``Constructor.mk)
        #[mkStrLit (lastComponent constructor), nonterminal, alternative, dialectEntry,
          found, ← mkListLit (mkConst ``Premise) premises.toList]
    entries := entries.push entry
  mkListLit (mkConst ``Constructor) entries.toList

/-- Every constructor of `Derives`, in order. -/
def derivesConstructors : List Constructor := derives_constructors%

/-! ## The notation -/

/-- A nonterminal's name, its constructor's. -/
def nonterminalName (nonterminal : Nonterminal) : String :=
  ((repr nonterminal).pretty.splitOn ".").getLastD ""

/-- A token's spelling in quotes. -/
def quoted (text : String) : String := "\"" ++ text ++ "\""

/-- A token kind as the book writes it: a punctuation or a word with a
token of its own in quotes, every other kind by its name in
[Lexical structure](lexical-structure.md), the end of input `end`. -/
def tokenKindText : TokenKind → String
  | .identifier => "identifier"
  | .keyword => "keyword"
  | .setterKeyword => "setterKeyword"
  | .binarySelector => "binarySelector"
  | .classWord => quoted "class"
  | .publicWord => quoted "public"
  | .protectedWord => quoted "protected"
  | .privateWord => quoted "private"
  | .leftParenthesis => quoted "("
  | .rightParenthesis => quoted ")"
  | .leftBracket => quoted "["
  | .rightBracket => quoted "]"
  | .leftBrace => quoted "{"
  | .rightBrace => quoted "}"
  | .caret => quoted "^"
  | .dot => quoted "."
  | .semicolon => quoted ";"
  | .colon => quoted ":"
  | .bar => quoted "|"
  | .doubleBar => quoted "||"
  | .equals => quoted "="
  | .lessThan => quoted "<"
  | .greaterThan => quoted ">"
  | .colonColonEquals => quoted "::="
  | .mixinOperator => quoted "<:"
  | .eventualSendOperator => quoted "<-:"
  | .decimalNumber => "decimalNumber"
  | .radixNumber => "radixNumber"
  | .singleQuotedString => "singleQuotedString"
  | .doubleQuotedString => "doubleQuotedString"
  | .symbol => "symbol"
  | .stringHead => "stringHead"
  | .stringMiddle => "stringMiddle"
  | .stringTail => "stringTail"
  | .endOfInput => "end"

/-- A terminal as the book writes it. -/
def terminalText : Terminal → String
  | .kind kind => tokenKindText kind
  | .name => "name"
  | .nameButNotReserved => "(name but not reservedWord)"
  | .accessModifier => "accessModifier"
  | .string => "string"
  | .word text => quoted text
  | .selector text => quoted text
  | .selectorButNotMinus => "(binarySelector but not minusSelector)"
  | .closingAngle => "closingAngle"
  | .expectedBar => "expectedBar"
  | .nameButNotWith => "(name but not \"with\")"
  -- NewspeakNext's reserved words are seven, `return` among them
  -- (`lex.next.reserved-words`): the book names them
  -- `nextReservedWord`, so that its blocks show `return` excluded.
  | .nameButNotReservedNext => "(name but not nextReservedWord)"
  | .nameButNotReturn => "(name but not \"return\")"

/-- The predicates the PEG writes once and names, so that both blocks
name them where they stand (`r[syntax.super]`). -/
def namedExpressions : List (String × PegExpression) :=
  [("messageBegins", messageBegins), ("operandBegins", operandBegins)]

/-- The name of a named predicate `expression` is, compared by its
structure as `Repr` writes it. -/
def nameOf (expression : PegExpression) : Option String :=
  let written := reprStr expression
  (namedExpressions.find? fun (_, named) => reprStr named == written).map (·.1)

/-- How tightly a printed expression binds, loosest first: a choice, a
sequence, a throw or a repetition, a predicate or a join, and an atom --
a terminal, a nonterminal, an optional part, a level or a parenthesized
expression. An operator's operand is parenthesized where it binds
looser than the operator asks: a repetition and a predicate take an
atom, a throw a predicate too, so that `!x^r` is `(!x)^r` as the book
writes it. -/
inductive Binding where
  | choice
  | sequence
  | postfix
  | prefix
  | atom
  deriving BEq, Inhabited

/-- How tightly `binding` binds, as a number. -/
def Binding.strength : Binding → Nat
  | .choice => 0
  | .sequence => 1
  | .postfix => 2
  | .prefix => 3
  | .atom => 4

/-- `text`, bound as `binding`, parenthesized where it binds looser than
`required`. -/
def bracketed (required : Binding) (text : String) (binding : Binding) : String :=
  if binding.strength < required.strength then "(" ++ text ++ ")" else text

mutual

/-- An expression printed, with how tightly it binds; a named predicate
by its name unless `named` is false, which prints a name's own
definition. -/
partial def printExpression (expression : PegExpression) (named : Bool := true) :
    String × Binding :=
  match (if named then nameOf expression else none) with
  | some name => (name, .atom)
  | none =>
    match expression with
    | .terminal terminal => (terminalText terminal, .atom)
    | .nonterminal nonterminal => (nonterminalName nonterminal, .atom)
    | .sequence [] => ("empty", .atom)
    | .sequence [single] => printExpression single
    | .sequence parts => (" ".intercalate (parts.map (printAs .sequence)), .sequence)
    | .choice alternatives => (" | ".intercalate (alternatives.map (printAs .sequence)), .choice)
    | .labeledChoice alternatives =>
      (" /{L} ".intercalate (alternatives.map (printAs .sequence)), .choice)
    | .star inner => (printAs .atom inner ++ "*", .postfix)
    | .plus inner => (printAs .atom inner ++ "+", .postfix)
    | .optional inner => ("[" ++ printAs .choice inner ++ "]", .atom)
    | .notFollowedBy inner => ("!" ++ printAs .atom inner, .prefix)
    | .followedBy inner => ("&" ++ printAs .atom inner, .prefix)
    | .throwing inner rule => (printAs .prefix inner ++ "^" ++ rule.identifier, .postfix)
    | .touching inner => ("~ " ++ printAs .atom inner, .prefix)
    | .level inner => ("level(" ++ printAs .choice inner ++ ")", .atom)
    | .opensLevel inner => ("opensLevel(" ++ printAs .choice inner ++ ")", .atom)

/-- An expression printed where `required` binds. -/
partial def printAs (required : Binding) (expression : PegExpression) : String :=
  let (text, binding) := printExpression expression
  bracketed required text binding

end

/-! ## The relation's alternatives as expressions -/

/-- An empty sequence, which the recursive printers below need of the
type they answer. -/
instance : Inhabited PegExpression := ⟨.sequence []⟩

/-- `parts` as one expression: the part itself where there is one. -/
def sequenceOf : List PegExpression → PegExpression
  | [single] => single
  | parts => .sequence parts

/-- The parts of an expression read as a sequence. -/
def partsOf : PegExpression → List PegExpression
  | .sequence parts => parts
  | other => [other]

/-- `parts` with every `x x*` written `x+`, as the book writes a
repetition taken at least once, which the relation states as the items
and their repetition after them. -/
def withPlus (parts : List PegExpression) : List PegExpression :=
  parts.foldl (fun built part =>
    match part with
    | .star inner =>
      let repeated := partsOf inner
      let count := repeated.length
      if count ≤ built.length &&
          (built.drop (built.length - count)).map reprStr == repeated.map reprStr then
        built.take (built.length - count) ++ [.plus inner]
      else built ++ [part]
    | other => built ++ [other]) []

mutual

/-- An item as an expression, its inner lists as sequences. -/
partial def itemExpression : Item → PegExpression
  | .terminal terminal => .terminal terminal
  | .symbol nonterminal => .nonterminal nonterminal
  | .optional inner => .optional (itemsExpression inner)
  | .many inner => .star (itemsExpression inner)
  | .choice alternatives => .choice (alternatives.map itemsExpression)
  | .touching inner => .touching (itemsExpression inner)

/-- Items as one expression, `x x*` written `x+`. -/
partial def itemsExpression (items : List Item) : PegExpression :=
  sequenceOf (withPlus (items.map itemExpression))

end

/-- `premise_predicates% [predicate, …]`, a `List (String × PegExpression)`:
each `PremisePredicate function`'s expression, under the name of the
function its type names, so that a predicate is listed under the very
function it is proved for and under no other. -/
elab "premise_predicates%" "[" predicates:term,* "]" : term => do
  let mut entries : Array Expr := #[]
  for predicate in predicates.getElems do
    let value ← elabTerm predicate none
    let type ← whnfR (← inferType value)
    unless type.isAppOfArity ``PremisePredicate 1 do
      throwError "{predicate} is no `PremisePredicate`, but of the type {type}"
    let function := type.appArg!
    -- Only a bare constant names the premise function the predicate is
    -- listed under; an applied or composite one would pair the
    -- predicate with its head, for which nothing is proved.
    unless function.isConst do
      throwError "{predicate} is proved for no bare named function, {function}"
    let name := function.constName!
    let expression := mkApp2 (mkConst ``PremisePredicate.expression) function value
    entries := entries.push (mkApp4 (mkConst ``Prod.mk [Level.zero, Level.zero])
      (mkConst ``String) (mkConst ``PegExpression) (mkStrLit (lastComponent name)) expression)
  mkListLit (mkApp2 (mkConst ``Prod [Level.zero, Level.zero]) (mkConst ``String)
    (mkConst ``PegExpression)) entries.toList

/-- The predicate each premise function is written as, each proved, in
both of the book's readings, to ask what the function answers
(`Grammar/Lookaheads.lean`). -/
def premisePredicates : List (String × PegExpression) :=
  premise_predicates% [accessModifierPredicate, newspeakNextPredicate,
    classOrAccessModifierPredicate, inheritancePrefixPredicate, joinedSpecialTokenPredicate,
    languageIdFollowsPredicate, languageIdBeginsPredicate, classHeadPredicate,
    messageBeginsPredicate, extendsPredicate, leftBracePredicate, objectLiteralPredicate]

/-- The predicate proved for `function`. -/
def predicateOf (function : String) : Except String PegExpression :=
  match premisePredicates.find? (·.1 == function) with
  | some (_, expression) => .ok expression
  | none => .error s!"no predicate is proved for the premise {function}"

/-- How a premise written through another function's predicate is
written: a dialect premise's `&e` in the dialect it selects and `!e` in
the other, or a member premise's `!e` before each lazy slot and
method. -/
inductive Translation where
  | dialect (selected : Dialect) (expression : PegExpression)
  | members (expression : PegExpression)

/-- `translated_premises% [premise, …]`, a `List (String × Translation)`:
each `DialectPremise` or `MemberPremise`, under the name of the premise
function its type names, with the predicate and the dialect it carries,
so that a premise is written through the predicate its value is proved
to agree with, and through no other. -/
elab "translated_premises%" "[" premises:term,* "]" : term => do
  let mut entries : Array Expr := #[]
  for premise in premises.getElems do
    let value ← elabTerm premise none
    let type ← whnfR (← inferType value)
    -- The type is checked first, so that a value of another type is
    -- refused by its own message rather than by `mkAppM`'s.
    let dialectPremise := type.isAppOfArity ``DialectPremise 1
    unless dialectPremise || type.isAppOfArity ``MemberPremise 1 do
      throwError "{premise} is no `DialectPremise` and no `MemberPremise`, but {type}"
    let function := type.appArg!
    unless function.isConst do
      throwError "{premise} is proved for no bare named premise function, {function}"
    let name := mkStrLit (lastComponent function.constName!)
    let expression ← mkAppM ``PremisePredicate.expression
      #[← mkAppM (if dialectPremise then ``DialectPremise.predicate
        else ``MemberPremise.predicate) #[value]]
    let translation ←
      if dialectPremise then
        pure (mkApp2 (mkConst ``Translation.dialect)
          (← mkAppM ``DialectPremise.selected #[value]) expression)
      else
        pure (mkApp (mkConst ``Translation.members) expression)
    entries := entries.push (mkApp4 (mkConst ``Prod.mk [Level.zero, Level.zero])
      (mkConst ``String) (mkConst ``Translation) name translation)
  mkListLit (mkApp2 (mkConst ``Prod [Level.zero, Level.zero]) (mkConst ``String)
    (mkConst ``Translation)) entries.toList

/-- The premises written through another function's predicate, each
with the theorem that pairs them (`Grammar/Lookaheads.lean`). -/
def translatedPremises : List (String × Translation) :=
  translated_premises% [selectedDialectPremise, membersCommittedPremise]

/-- What a premise asks, as the predicate the book writes for it: a
translated premise as its `Translation` says, where it reads the tokens
its pairing speaks of -- a dialect premise its first token, a member
premise the children --, and every other premise its function's own
predicate, `&e` where it asks the function to hold and `!e` where it
asks it not to. A premise of another shape fails, naming the
constructor. -/
def premiseExpression (dialect : Dialect) (constructor : Constructor) (premise : Premise) :
    Except String PegExpression := do
  let asked (expression : PegExpression) : PegExpression :=
    if premise.holds then .followedBy expression else .notFollowedBy expression
  match translatedPremises.find? (·.1 == premise.function), premise.reading with
  | some (_, .dialect selected expression), .head =>
    unless premise.holds do
      throw s!"{constructor.name}: `{premise.function}` asked for another dialect than its own"
    return if dialect == selected then .followedBy expression else .notFollowedBy expression
  | some (_, .members expression), .children =>
    unless premise.holds do
      throw s!"{constructor.name}: `{premise.function}` asked not to hold"
    return .notFollowedBy expression
  | some (_, .dialect _ _), _ =>
    throw s!"{constructor.name}: `{premise.function}` reads other tokens than the first"
  | some (_, .members _), _ =>
    throw s!"{constructor.name}: `{premise.function}` reads other than the children"
  | none, .children =>
    throw s!"{constructor.name}: the premise {premise.function} reads the children"
  | none, _ => return asked (← predicateOf premise.function)

/-- A member premise's predicate placed where it asks: before every
member of the instance side's repetition that is a lazy slot or a
method, and before no nested class -- the one shape `MemberPremise`'s
`agrees` and `nested` speak of, a repetition of a choice of a nested
class, a lazy slot and a method. -/
def committedMembers (constructor : Constructor) (predicate : PegExpression) :
    List PegExpression → Except String (List PegExpression)
  | [.star (.choice alternatives)] => do
    let placed ← alternatives.mapM fun alternative =>
      match alternative with
      | .nonterminal .nestedClass => pure alternative
      | .nonterminal .lazySlot | .nonterminal .method => pure (.sequence [predicate, alternative])
      | .choice members =>
        if members.all fun member =>
            member matches .nonterminal .lazySlot | .nonterminal .method then
          pure (.sequence [predicate, alternative])
        else throw s!"{constructor.name}: a member the member premise does not speak of"
      | _ => throw s!"{constructor.name}: a member the member premise does not speak of"
    return [.star (.choice placed)]
  | _ => throw s!"{constructor.name}: a member premise on items that are no repetition \
      of members"

/-- Whether an item's expression reads exactly one token as it stands:
a terminal no split applies to, or a choice of such terminals -- where a
premise on the tokens after the first token stands after it. -/
def readsOneToken : PegExpression → Bool
  | .terminal terminal => terminal != .closingAngle && terminal != .expectedBar
  | .choice alternatives => !alternatives.isEmpty && alternatives.all fun alternative =>
    match alternative with
    | .terminal terminal => terminal != .closingAngle && terminal != .expectedBar
    | _ => false
  | _ => false

/-- A constructor's alternative in `dialect`, its premises placed where
they read the tokens: one on the input or its first token before the
alternative, one on the tokens after the first token after the first
item, which must read exactly that token, one on the rest after the
alternative, and a member premise inside the repetition it speaks of.
A premise that fits none of these fails, naming the constructor. -/
def alternativeExpression (dialect : Dialect) (constructor : Constructor) :
    Except String PegExpression := do
  let mut parts := partsOf (itemsExpression constructor.items)
  let mut before : List PegExpression := []
  let mut afterFirst : List PegExpression := []
  let mut after : List PegExpression := []
  for premise in constructor.premises do
    let predicate ← premiseExpression dialect constructor premise
    match premise.reading with
    | .input | .head => before := before ++ [predicate]
    | .tail =>
      match parts with
      | first :: _ =>
        unless readsOneToken first do
          throw s!"{constructor.name}: a premise on the tokens after the first token, whose \
            first item reads other than one token"
      | [] => throw s!"{constructor.name}: a premise on the tokens after the first token of \
          an alternative that reads none"
      afterFirst := afterFirst ++ [predicate]
    | .rest => after := after ++ [predicate]
    | .children => parts ← committedMembers constructor predicate parts
  let placed := match parts with
    | first :: later => before ++ first :: afterFirst ++ later ++ after
    | [] => before ++ afterFirst ++ after
  return sequenceOf placed

/-! ## Productions -/

/-- The dialects, Newspeak3 first. -/
def dialects : List Dialect := [.newspeak3, .newspeakNext]

/-- A dialect's name, as the language id spells it. -/
def dialectName : Dialect → String
  | .newspeak3 => "Newspeak3"
  | .newspeakNext => "NewspeakNext"

/-- A production's lines: `left arrow first`, then each later
alternative under the first, after `|` beneath the arrow or, for a
labeled choice, `/{L}` beneath the first alternative. -/
def productionLines (left arrow : String) (alternatives : List String) (labeled : Bool) :
    Except String (List String) :=
  match alternatives with
  | [] => .error s!"{left} has no alternative"
  | first :: later =>
    let margin := String.ofList (List.replicate (left.length + 1) ' ')
    .ok (s!"{left} {arrow} {first}" :: later.map fun alternative =>
      if labeled then s!"{margin}  /\{L} {alternative}" else s!"{margin}| {alternative}")

/-- A production for each dialect, or one where both state it alike. -/
def perDialect (name arrow : String) (alternatives : Dialect → List String × Bool) :
    Except String (List String) :=
  let first := alternatives .newspeak3
  if dialects.all fun dialect => alternatives dialect == first then
    productionLines name arrow first.1 first.2
  else
    dialects.flatMapM fun dialect =>
      let (listed, labeled) := alternatives dialect
      productionLines s!"{name} ({dialectName dialect})" arrow listed labeled

/-- A nonterminal's production in the grammar: its constructors'
alternatives in each dialect they hold in. -/
def relationProduction (nonterminal : Nonterminal) : Except String (List String) := do
  let constructors := derivesConstructors.filter (·.nonterminal == nonterminal)
  let mut printed : List (Dialect × List String) := []
  for dialect in dialects do
    let holding := constructors.filter fun constructor =>
      constructor.dialect.all (· == dialect)
    let alternatives ← holding.mapM fun constructor =>
      return printAs .sequence (← alternativeExpression dialect constructor)
    printed := printed ++ [(dialect, alternatives)]
  let alternativesIn (dialect : Dialect) : List String × Bool :=
    (((printed.find? (·.1 == dialect)).map (·.2)).getD [], false)
  perDialect (nonterminalName nonterminal) "→" alternativesIn

/-- A nonterminal's production in the PEG, in each dialect. -/
def pegProduction (nonterminal : Nonterminal) : Except String (List String) :=
  perDialect (nonterminalName nonterminal) "←" fun dialect =>
    let (alternatives, labeled) := (grammarTable dialect nonterminal).alternativesOf
    (alternatives.map (printAs .sequence), labeled)

/-- A named predicate's definition with `arrow`, a choice's
alternatives a line each, as a production's are, and its own name not
used for it. The grammar and the PEG define it alike: the predicate is
proved to ask the same in both readings (`messageBegins_reads`,
`messageBegins_succeeds`, `messageBegins_success`). -/
def namedDefinition (arrow name : String) (expression : PegExpression) :
    Except String (List String) :=
  match expression with
  | .choice alternatives => productionLines name arrow (alternatives.map (printAs .sequence)) false
  | other => productionLines name arrow [(printExpression other (named := false)).1] false

/-! ## The book's blocks -/

/-- The book's rules with productions, in the book's order, and the
nonterminals each states -- every nonterminal under one rule -- or the
named predicates it defines. -/
def bookBlocks : List (String × List Nonterminal × List String) :=
  [("syntax.compilation-unit", [.compilationUnit, .languageId, .classCategory], []),
    ("syntax.class-declaration", [.classDeclaration, .inheritanceListAndOrBody], []),
    ("syntax.inheritance-clause", [.inheritanceClause, .inheritancePrefix, .message], []),
    ("syntax.mixin-application", [.mixinApplications], []),
    ("syntax.next.class-declaration", [.classFactory], []),
    ("syntax.next.inheritance-clause",
      [.clauseUnaryMessage, .clauseBinaryMessage, .clauseKeywordArgument], []),
    ("syntax.next.inheritance-clause.parenthesized", [.receiverClause], []),
    ("syntax.next.interpolation", [.interpolation], []),
    ("syntax.class-body", [.classBody], []),
    ("syntax.class-header", [.classHeader], []),
    ("syntax.instance-side", [.instanceSide, .nestedClass], []),
    ("syntax.class-side", [.classSide], []),
    ("syntax.slot-section", [.slotSection], []),
    ("syntax.slot-definition", [.slotDefinition, .slotName], []),
    ("syntax.lazy-slot", [.lazySlot], []),
    ("syntax.method", [.method], []),
    ("syntax.message-pattern",
      [.messagePattern, .keywordPattern, .binaryPattern, .unaryPattern, .parameter], []),
    ("syntax.type-annotation", [.returnType], []),
    ("syntax.type",
      [.type, .typeExpr, .typeTerm, .typeFactor, .typePrimary, .typeArguments, .tupleType,
        .blockType, .nonEmptyBlockArgList, .blockArgTypes, .keywordTerm, .blockReturnType], []),
    ("syntax.type-parameters",
      [.classTypeParameters, .typeParameterDecl, .typeParameter, .selectorTypeParameters], []),
    ("syntax.where-clause",
      [.whereClause, .whereClauseEntry, .setterBound, .setterTerm, .inferenceExpr,
        .argInferenceExpr, .receiverTypeInferenceExpr, .returnTypeInferenceExpr,
        .messageInferenceExpr, .messageSelector], []),
    ("syntax.generic-keyword",
      [.genericKeyword, .genericKeywordMessage, .genericKeywordPattern, .keywordArgument], []),
    ("syntax.code-body", [.codeBody], []),
    ("syntax.statements", [.statements], []),
    ("syntax.next.return", [.implicitKeywordMessage, .implicitGenericKeyword], []),
    ("syntax.expression", [.expression, .sendExpression], []),
    ("syntax.precedence", [.messages, .unaryMessage, .binaryMessage, .keywordMessage], []),
    ("syntax.binary-operator", [.binaryOperator], []),
    ("syntax.double-bar-selector", [.doubleBarSelector, .specialToken], []),
    ("syntax.cascade", [.cascade], []),
    ("syntax.primary", [.primary, .literal], []),
    ("syntax.super", [], ["messageBegins", "operandBegins"]),
    ("syntax.outer.alone", [.outerSend], []),
    ("syntax.literal.number", [.number], []),
    ("syntax.tuple", [.tuple], []),
    ("syntax.block", [.block], []),
    ("syntax.pattern", [.pattern, .patternLiteral, .patternValue], []),
    ("syntax.gap.object-literal", [.objectLiteral], [])]

/- Every nonterminal is stated under exactly one rule, so that none is
left out of the book and none printed twice. -/
#guard ((bookBlocks.flatMap (·.2.1)).map nonterminalName).mergeSort ==
  (allNonterminals.map nonterminalName).mergeSort

/- Every named predicate is defined under exactly one rule. -/
#guard (bookBlocks.flatMap (·.2.2)).mergeSort == (namedExpressions.map (·.1)).mergeSort

/- The constructors number the book's alternatives as the PEG's table
does: in each dialect, each nonterminal has a constructor, and the
constructors that hold in it, in order, number its alternatives from 0
without a gap, as many as the table's production has in that dialect. -/
#guard allNonterminals.all fun nonterminal => dialects.all fun dialect =>
  let numbers := (derivesConstructors.filter fun constructor =>
    constructor.nonterminal == nonterminal && constructor.dialect.all (· == dialect)).map
      (·.alternative)
  let distinct := numbers.eraseDups
  !numbers.isEmpty && distinct == List.range distinct.length && numbers.mergeSort == numbers &&
    (grammarTable dialect nonterminal).alternativesOf.1.length == distinct.length

/- Every premise of every constructor is printed: its function has a
proved predicate, and it stands where the generator can place it. -/
#guard (derivesConstructors.all fun constructor =>
  dialects.all fun dialect => (alternativeExpression dialect constructor).toBool)

/-- A `text` block of `lines`. -/
def textBlock (lines : List String) : String :=
  "```text\n" ++ "\n".intercalate lines ++ "\n```\n"

/-- One rule's region: its marker, the grammar's block, the PEG's block
-- each with the rule's nonterminals' productions and its named
predicates' definitions -- and the end marker. -/
def region (rule : String) (nonterminals : List Nonterminal) (named : List String) :
    Except String String := do
  let definitions (arrow : String) : Except String (List String) :=
    named.flatMapM fun name =>
      match namedExpressions.find? (·.1 == name) with
      | some (_, expression) => namedDefinition arrow name expression
      | none => .error s!"{rule}: no named predicate {name}"
  let relation := (← nonterminals.flatMapM relationProduction) ++ (← definitions "→")
  let peg := (← nonterminals.flatMapM pegProduction) ++ (← definitions "←")
  let blocks := [textBlock relation, textBlock peg]
  return s!"<!-- generated: {rule} -->\n" ++ "\n".intercalate blocks ++ "<!-- end generated -->\n"

/-- Every region, in the book's order, a blank line between two. -/
def regions : Except String String := do
  let printed ← bookBlocks.mapM fun (rule, nonterminals, named) => region rule nonterminals named
  return "\n".intercalate printed

/-! ## The lexical chapter -/

/-- How tightly a lexical expression binds: a range between a sequence
and a predicate, so that it stands bare as an alternative and in
parentheses as a sequence's item. -/
inductive LexicalBinding where
  | choice
  | sequence
  | range
  | prefix
  | postfix
  | atom
  deriving Inhabited

/-- How tightly `binding` binds, as a number. -/
def LexicalBinding.strength : LexicalBinding → Nat
  | .choice => 0
  | .sequence => 1
  | .range => 2
  | .prefix => 3
  | .postfix => 4
  | .atom => 5

/-- A character as the book writes it inside a quoted spelling. -/
def escaped (character : Char) : String :=
  match character with
  | '\n' => "\\n"
  | '\r' => "\\r"
  | '\t' => "\\t"
  | '"' => "\\\""
  | '\\' => "\\\\"
  | other => other.toString

/-- A spelling as the book quotes it. -/
def quotedSpelling (spelling : List Char) : String :=
  "\"" ++ String.join (spelling.map escaped) ++ "\""

mutual

/-- A lexical expression printed, with how tightly it binds. -/
partial def printLexical : CharacterExpression → String × LexicalBinding
  | .literal spelling => (quotedSpelling spelling, .atom)
  | .range low high => (quotedSpelling [low] ++ " - " ++ quotedSpelling [high], .range)
  | .any => ("any", .atom)
  | .characterClass name _ => (name, .atom)
  | .rule name => (name.spelling, .atom)
  | .sequence [single] => printLexical single
  | .sequence items => (" ".intercalate (items.map (printLexicalAs .prefix)), .sequence)
  | .choice alternatives =>
    (" | ".intercalate (alternatives.map (printLexicalAs .sequence)), .choice)
  | .star inner => (printLexicalAs .atom inner ++ "*", .postfix)
  | .plus inner => (printLexicalAs .atom inner ++ "+", .postfix)
  | .optional inner => (printLexicalAs .atom inner ++ "?", .postfix)
  | .notFollowedBy inner => ("!" ++ printLexicalAs .atom inner, .prefix)
  | .followedBy inner => ("&" ++ printLexicalAs .atom inner, .prefix)
  | .capture name captured body =>
    let items := match body with
      | .sequence items => items
      | other => [other]
    (" ".intercalate ((name ++ ":" ++ printLexicalAs .postfix captured) ::
      items.map (printLexicalAs .prefix)), .sequence)
  | .reference name => (name, .atom)

/-- A lexical expression printed where `required` binds. -/
partial def printLexicalAs (required : LexicalBinding) (expression : CharacterExpression) :
    String :=
  let (text, binding) := printLexical expression
  if binding.strength < required.strength then "(" ++ text ++ ")" else text

end

/-- The rules of the lexical chapter with productions, in the book's
order, each with its productions' names in theirs. -/
def lexicalBlocks : List (String × List LexicalName) :=
  LexicalName.all.foldl (fun blocks name =>
    match blocks.getLast? with
    | some (rule, names) =>
      if rule == name.bookRule then blocks.dropLast ++ [(rule, names ++ [name])]
      else blocks ++ [(name.bookRule, [name])]
    | none => [(name.bookRule, [name])]) []

/- Every production is printed once: the names the blocks print are
every name, each once. -/
#guard (lexicalBlocks.flatMap (·.2)).length == LexicalName.all.length

/- No rule's productions are split across two blocks. -/
#guard (lexicalBlocks.map (·.1)).eraseDups.length == lexicalBlocks.length

/-- One lexical rule's region: its marker, one `text` block of its
productions and the end marker. -/
def lexicalRegion (rule : String) (names : List LexicalName) : String :=
  let lines := names.map fun name =>
    name.spelling ++ " ← " ++ (printLexical (production name)).1
  s!"<!-- generated: {rule} -->\n" ++ textBlock lines ++ "<!-- end generated -->\n"

/-- Every lexical region, in the book's order, a blank line between
two. -/
def lexicalRegions : String :=
  "\n".intercalate (lexicalBlocks.map fun (rule, names) => lexicalRegion rule names)

end GenerateGrammar

open GenerateGrammar in
def main (arguments : List String) : IO UInt32 := do
  unless arguments.isEmpty do
    IO.eprintln "usage: generate-grammar"
    return 2
  match regions with
  | .ok text =>
    IO.print (text ++ "\n" ++ lexicalRegions)
    return 0
  | .error failure =>
    IO.eprintln s!"generate-grammar: {failure}"
    return 1
