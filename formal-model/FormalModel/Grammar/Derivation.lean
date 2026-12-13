import FormalModel.Grammar.Syntax

/-!
# The grammar as a declarative derivation relation

The book's grammar (`docs/spec/language/grammar.md`) over the grammar's
terminals (`Alphabet.lean`): which token sequences derive which
derivation trees (`docs/design/formal-model.md`, "The grammar as a
declarative relation"). `Derives` has one constructor for every
alternative of every production, each the alternative's right-hand side
written as data (`Item`), its optional parts, repetitions and inner
choices read by `DerivesItems` as a context-free grammar reads them:
an optional part present or absent, a repetition taken any number of
times, any alternative of a group. It knows no order between
alternatives and no labels: the book's PEG decides by its order and its
labels which derivation it answers and which rule a refusal names, and
the PEG as data, the reference parser's, is not built yet.

The relation reads a prefix of its input and leaves the rest
(`Derives lower dialect nonterminal input rest tree`), for two reasons
the book's grammar gives. The two splits of decision 28 read one token
as the closing `>` or the expected `|` and leave the rest of its
characters to whatever follows, however far out (`| count <Integer>| … |`
closes the slot section with the `|` the type's `>|` leaves); and where
the PEG's order or its greedy commitment is a rule of the language --
the class declaration's two readings, the slot section's two forms --
the relation states it as a
premise over the tokens from the position on, past what the derivation
reads. Each such premise is stated where the PEG decides it, and only
there; where the PEG's order and commitment choose among derivations
none of which could go on to a module, the relation leaves them out:
`formal-model.md` names each point and why.

A premise that no derivation of another alternative exists from the
position is about the same relation, which an inductive definition
cannot name negatively. It names `lower`, the relation one level down:
`derivesBelow` builds the levels, and `Derived` takes one more than the
input weighs (`inputWeight`, each terminal the square of its width and
one). A split can leave more terminals than it read (`>|||`), but every
terminal read leaves a lighter input, so a derivation a negative premise
consults (the nested class declarations after a declaration's `class`,
the slot sections in a section's initializers after its first bar)
stands on a lighter input than the premise's, and a chain of negative
premises is no longer than the input's weight.

`Levels.lean` proves the two consequences the reference parser's
theorem needs: **level stabilization** (`derivesBelow_stable`), every
two levels above an input's weight giving the same relation on it, and
**prefix-level completeness** (`derived_at_any_level`), the derivation
at the whole text's level being the one at the input's own level.
-/

namespace FormalModel.Grammar

open FormalModel.Lexical

/-! ## The nonterminals -/

/-- The productions of the book's grammar, one constructor each, the
canonical type grammar's among them, and two the model adds: `number`,
a number token or a `-` joined to a decimal number (decision 2,
`r[syntax.literal.number]`), and `objectLiteral`, Bracha §5.1.10's
production, which, as the book states it, no other production reaches
(`r[syntax.gap.object-literal]`). The words the book defines in prose --
`name`, `reservedWord`, `accessModifier`, `unarySelector`,
`minusSelector` and the tokens -- are terminals (`Terminal`). -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.gap.object-literal
-- spec: syntax.literal.number
inductive Nonterminal where
  | compilationUnit
  | languageId
  | classCategory
  | classDeclaration
  | inheritanceListAndOrBody
  | inheritanceClause
  | inheritancePrefix
  | message
  | mixinApplications
  | classBody
  | classHeader
  | instanceSide
  | nestedClass
  | classSide
  | slotSection
  | slotDefinition
  | slotName
  | lazySlot
  | method
  | messagePattern
  | keywordPattern
  | binaryPattern
  | unaryPattern
  | parameter
  | returnType
  | type
  | typeExpr
  | typeTerm
  | typeFactor
  | typePrimary
  | typeArguments
  | tupleType
  | blockType
  | nonEmptyBlockArgList
  | blockArgTypes
  | keywordTerm
  | blockReturnType
  | classTypeParameters
  | typeParameterDecl
  | typeParameter
  | selectorTypeParameters
  | whereClause
  | whereClauseEntry
  | setterBound
  | setterTerm
  | inferenceExpr
  | argInferenceExpr
  | receiverTypeInferenceExpr
  | returnTypeInferenceExpr
  | messageInferenceExpr
  | messageSelector
  | genericKeyword
  | genericKeywordMessage
  | genericKeywordPattern
  | keywordArgument
  | codeBody
  | statements
  | expression
  | sendExpression
  | messages
  | unaryMessage
  | binaryMessage
  | keywordMessage
  | binaryOperator
  | doubleBarSelector
  | specialToken
  | cascade
  | primary
  | literal
  | number
  | outerSend
  | tuple
  | block
  | pattern
  | patternLiteral
  | patternValue
  | objectLiteral
  deriving DecidableEq, Repr

/-! ## Derivation trees -/

mutual

/-- A derivation tree: a terminal the derivation read, or a nonterminal
with the index of the production's alternative it took -- its place
among the alternatives of the book's production, from 0, an inner
choice's being told apart by the children -- and its children, each
terminal and each nonterminal its alternative read, in order. A split
terminal is a leaf of the token the split made (the closing `>`, the
expected `|`), and the terminals the rest of the split token is read as
are leaves where they are read; a joined `-` and its number are two
leaves, and so are a `||` and each special token joined to it. Its
children are a list of their own, `DerivationForest`, rather than a
`List DerivationTree`, so that the type is not nested and its equality
is derived by structural recursion, which `decide +kernel` evaluates. -/
inductive DerivationTree where
  | leaf (token : GrammarToken)
  | node (nonterminal : Nonterminal) (alternative : Nat) (children : DerivationForest)

/-- The children of a node, in order. -/
inductive DerivationForest where
  | nil
  | cons (head : DerivationTree) (tail : DerivationForest)

end

deriving instance DecidableEq for DerivationTree
deriving instance Repr for DerivationTree

/-- One forest after the other. -/
def DerivationForest.append : DerivationForest → DerivationForest → DerivationForest
  | .nil, later => later
  | .cons head tail, later => .cons head (tail.append later)

/-- The forest of a list of trees. -/
def DerivationForest.ofList : List DerivationTree → DerivationForest
  | [] => .nil
  | head :: tail => .cons head (DerivationForest.ofList tail)

/-- The trees of a forest, in order. -/
def DerivationForest.toList : DerivationForest → List DerivationTree
  | .nil => []
  | .cons head tail => head :: tail.toList

mutual

/-- Every terminal a tree read, in order: its leaves and its nodes'
leaves, a split's pieces as the derivation read them. -/
def DerivationTree.frontier : DerivationTree → List GrammarToken
  | .leaf token => [token]
  | .node _ _ children => children.frontier

/-- Every terminal a forest's trees read, in order. -/
def DerivationForest.frontier : DerivationForest → List GrammarToken
  | .nil => []
  | .cons head tail => head.frontier ++ tail.frontier

end

/-! ## The conditions on a terminal

`ECMA-262`'s "but not": the token-local side conditions, each a
predicate on one terminal (`formal-model.md`, decision 4). They refuse
nothing: a terminal that fails one is no terminal of the class, so a
derivation reads it elsewhere or not at all. The reserved words where a
name stands are no such condition but one on the derived tree
(`Conditions.lean`), and so are a radix number's radix and digits. -/

namespace TokenCondition

/-- A name: an identifier -- a reserved word or `lazy` among them --
or one of the four words with tokens of their own, which are names
wherever the grammar takes an identifier (`r[syntax.unreserved-word]`). -/
-- spec: syntax.unreserved-word
def isName (token : GrammarToken) : Bool :=
  token.kind == .identifier || token.kind == .classWord || token.kind == .publicWord ||
    token.kind == .protectedWord || token.kind == .privateWord

/-- A reserved word: an identifier spelled as one of the six
(`r[syntax.reserved-word]`, `lex.reserved-words`). -/
-- spec: syntax.reserved-word
def isReservedWord (token : GrammarToken) : Bool :=
  token.kind == .identifier && Lexical.isReservedWord token.text

/-- `name but not reservedWord`, the name of `primary`, which routes
`self`, `super`, `outer`, `true`, `false` and `nil` to the alternatives
that spell them and refuses nothing (`r[syntax.primary]`). -/
-- spec: syntax.primary
def isNameButNotReserved (token : GrammarToken) : Bool :=
  isName token && !isReservedWord token

/-- An access modifier: `public`, `protected` or `private`
(`r[syntax.access-modifier]`). -/
-- spec: syntax.access-modifier
def isAccessModifier (token : GrammarToken) : Bool :=
  token.kind == .publicWord || token.kind == .protectedWord || token.kind == .privateWord

/-- A word taken by its text: an identifier spelled `text` -- `lazy`,
`where`, `arg`, `of`, `receiverType`, `returnType`, `message`, `_` and
the reserved words where the grammar spells them
(`r[syntax.lazy-slot]`, `r[syntax.where-clause]`). -/
-- spec: syntax.lazy-slot
-- spec: syntax.where-clause
def isWord (text : String) (token : GrammarToken) : Bool :=
  token.kind == .identifier && token.text == text

/-- A string: single- or double-quoted. -/
-- spec: syntax.compilation-unit
def isString (token : GrammarToken) : Bool :=
  token.kind == .singleQuotedString || token.kind == .doubleQuotedString

/-- A token of special characters alone but `-`'s: a binary selector
that does not begin with `-` (`binarySelector but not minusSelector`,
`r[syntax.double-bar-selector]`), since `-` begins a selector but
continues none. -/
-- spec: syntax.double-bar-selector
def isSelectorButNotMinus (token : GrammarToken) : Bool :=
  token.kind == .binarySelector && !token.text.startsWith "-"

/-- A token of special characters alone (`specialToken`): `=`, `<`,
`>`, `|`, `||` or a binary selector that does not begin with `-`. -/
-- spec: syntax.double-bar-selector
def isSpecialToken (token : GrammarToken) : Bool :=
  isSelectorButNotMinus token || token.kind == .equals || token.kind == .lessThan ||
    token.kind == .greaterThan || token.kind == .bar || token.kind == .doubleBar

/-- The value of a digit of a radix number's mantissa: `0` to `9`, then
`A` to `Z` -- and `a` to `z`, which no radix number holds -- from 10. -/
def digitValue (character : Char) : Option Nat :=
  if '0' ≤ character ∧ character ≤ '9' then some (character.toNat - '0'.toNat)
  else if 'A' ≤ character ∧ character ≤ 'Z' then some (character.toNat - 'A'.toNat + 10)
  else if 'a' ≤ character ∧ character ≤ 'z' then some (character.toNat - 'a'.toNat + 10)
  else none

/-- The number decimal digits spell. -/
def decimalValue (digits : List Char) : Nat :=
  digits.foldl (fun value digit => value * 10 + (digit.toNat - '0'.toNat)) 0

/-- Whether a number token denotes a number (`r[syntax.literal.number]`):
a decimal number always; a radix number when its radix -- the digits
before its `r` -- is between 2 and 36 and every digit of its mantissa --
the letters and digits after the `r` up to its exponent's `e` -- is less
than the radix: `37r1` and `2r12` denote none. -/
-- spec: syntax.literal.number
def radixWellFormed (text : String) : Bool :=
  match text.toList.span (· != 'r') with
  | (radixDigits, _ :: afterRadix) =>
    let radix := decimalValue radixDigits
    let mantissa := afterRadix.takeWhile (· != 'e')
    2 ≤ radix && radix ≤ 36 &&
      mantissa.all fun character =>
        !character.isAlphanum || (digitValue character).any (· < radix)
  | (_, []) => true

/-- Whether a number token denotes a number (`r[syntax.literal.number]`). -/
-- spec: syntax.literal.number
def isNumberWellFormed (token : GrammarToken) : Bool :=
  token.kind != .radixNumber || radixWellFormed token.text

end TokenCondition

/-! ## Terminals and items -/

/-- A class of terminals the grammar reads at one place. `closingAngle`
and `expectedBar` are the two places a token is split (decision 28):
besides the `>` or the `|` itself, a binary selector that begins with
`>` is read as its `>` (`r[syntax.closing-angle]`) and a `||` as its
first `|` (`r[syntax.vertical-bar]`), the rest left to what follows
(`Matches`). -/
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.whitespace-free
inductive Terminal where
  /-- A token of exactly this kind. -/
  | kind (kind : TokenKind)
  | name
  | nameButNotReserved
  | accessModifier
  | string
  /-- An identifier spelled so (`TokenCondition.isWord`). -/
  | word (text : String)
  /-- A binary selector spelled so: `-`, `?`, `,` and `/`. -/
  | selector (text : String)
  | selectorButNotMinus
  /-- Where a `>` closes a type, a class's type parameters in Bracha
  §6's form or a pattern literal. -/
  | closingAngle
  /-- Where a `|` is expected: a block's parameters' end and a slot
  section's delimiters. -/
  | expectedBar
  deriving DecidableEq, Repr

/-- Whether a terminal of the class is the token as it stands, unsplit. -/
def Terminal.accepts : Terminal → GrammarToken → Bool
  | .kind expected, token => token.kind == expected
  | .name, token => TokenCondition.isName token
  | .nameButNotReserved, token => TokenCondition.isNameButNotReserved token
  | .accessModifier, token => TokenCondition.isAccessModifier token
  | .string, token => TokenCondition.isString token
  | .word text, token => TokenCondition.isWord text token
  | .selector text, token => token.kind == .binarySelector && token.text == text
  | .selectorButNotMinus, token => TokenCondition.isSelectorButNotMinus token
  | .closingAngle, token => token.kind == .greaterThan
  | .expectedBar, token => token.kind == .bar

/-- A part of an alternative's right-hand side: a terminal, a
nonterminal, an optional part `[x]`, a repetition `x*`, an inner choice
`(a | b)`, a joined part `~ x`, whose first token touches the token
before it, and a lookahead `&x`, which reads nothing but only derives
where `x` derives from where it stands. A repetition `x+` is `x`
followed by `x*`. -/
-- spec: syntax.peg
inductive Item where
  | terminal (terminal : Terminal)
  | symbol (nonterminal : Nonterminal)
  | optional (items : List Item)
  | many (items : List Item)
  | choice (alternatives : List (List Item))
  | touching (items : List Item)
  | followedBy (nonterminal : Nonterminal)

/-- A token of exactly this kind. -/
@[reducible] def Item.token (kind : TokenKind) : Item := .terminal (.kind kind)

/-- A nonterminal. -/
@[reducible] def Item.rule (nonterminal : Nonterminal) : Item := .symbol nonterminal

/-- An identifier taken by its text. -/
@[reducible] def Item.word (text : String) : Item := .terminal (.word text)

/-- The `,` between type arguments, type parameters and where entries. -/
@[reducible] def Item.comma : Item := .terminal (.selector ",")

/-- A terminal read whole or split (`Terminal.closingAngle`,
`Terminal.expectedBar`): the token the derivation reads it as and the
input left after it. -/
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
inductive Matches : Terminal → List GrammarToken → List GrammarToken → GrammarToken → Prop where
  | whole {terminal : Terminal} {token : GrammarToken} {rest : List GrammarToken}
      (accepted : terminal.accepts token = true) :
      Matches terminal (token :: rest) rest token
  | closingAngleSplit {token first : GrammarToken} {more rest : List GrammarToken}
      (split : splitClosingAngle token = some (first, more)) :
      Matches .closingAngle (token :: rest) (more ++ rest) first
  | expectedBarSplit {token first : GrammarToken} {more rest : List GrammarToken}
      (split : splitDoubleBar token = some (first, more)) :
      Matches .expectedBar (token :: rest) (more ++ rest) first

/-- The input left after a derivation read `terminal` from `input`: the
token itself, or the first piece of a split (`Matches`), the pieces
after it left in front of the input. A split's piece is a `>` or a `|`,
of a kind the token it splits never has, so the two never meet. -/
def consumeTerminal : List GrammarToken → GrammarToken → Option (List GrammarToken)
  | [], _ => none
  | token :: later, terminal =>
    if token = terminal then some later
    else
      match splitClosingAngle token with
      | some (first, more) => if first = terminal then some (more ++ later) else none
      | none =>
        match splitDoubleBar token with
        | some (first, more) => if first = terminal then some (more ++ later) else none
        | none => none

/-- The input left after a derivation read `terminals` from `input`, one
after another (`consumeTerminal`). -/
def consumeAll : List GrammarToken → List GrammarToken → Option (List GrammarToken)
  | input, [] => some input
  | input, terminal :: later => (consumeTerminal input terminal).bind (consumeAll · later)

/-! ## The lookaheads a premise reads

Each is a Boolean function of the tokens from a position on, the PEG's
predicate or its greedy commitment where it is a rule of the language,
and decided by evaluation. -/

/-- Whether the tokens begin with an access modifier. -/
def beginsWithAccessModifier : List GrammarToken → Bool
  | token :: _ => TokenCondition.isAccessModifier token
  | [] => false

/-- Whether the tokens begin with `class` or an access modifier, the
words that are a language id only before a module's class
(`r[syntax.language-id]`). -/
def beginsWithClassOrAccessModifier : List GrammarToken → Bool
  | token :: _ => token.kind == .classWord || TokenCondition.isAccessModifier token
  | [] => false

/-- `&(classCategory | [accessModifier] "class" name)`: what follows a
language id spelled `class` or an access modifier. -/
-- spec: syntax.language-id
def languageIdFollows : List GrammarToken → Bool
  | first :: later =>
    TokenCondition.isString first ||
      (match first :: later with
        | modifier :: classToken :: name :: _ =>
          TokenCondition.isAccessModifier modifier && classToken.kind == .classWord &&
            TokenCondition.isName name
        | _ => false) ||
      (match later with
        | name :: _ => first.kind == .classWord && TokenCondition.isName name
        | [] => false)
  | [] => false

/-- `[accessModifier] "class" name` at the tokens' start: what begins a
nested class (`nestedClass`'s lookahead), an access modifier taken
whenever one stands first. A member of an instance side that begins so
is a nested class, so that `class where { T :: receiverType } = ( ^1 )`
is no method (`r[syntax.instance-side]`). -/
-- spec: syntax.instance-side
def beginsWithClassHead : List GrammarToken → Bool
  | first :: second :: later =>
    (first.kind == .classWord && TokenCondition.isName second) ||
      (TokenCondition.isAccessModifier first && second.kind == .classWord &&
        match later with
        | name :: _ => TokenCondition.isName name
        | [] => false)
  | _ => false

/-- Whether a member of an instance side is a nested class or begins
otherwise than one (`beginsWithClassHead`): the commitment of
`nestedClass`'s lookahead, which the instance side's other members are
tried behind (`r[syntax.instance-side]`). -/
-- spec: syntax.instance-side
def memberCommitted : DerivationTree → Bool
  | .node .nestedClass _ _ => true
  | member => !beginsWithClassHead member.frontier

/-- Whether every member of an instance side is committed
(`memberCommitted`). -/
-- spec: syntax.instance-side
def membersCommitted (children : DerivationForest) : Bool :=
  children.toList.all memberCommitted

/-- Whether a language id begins the tokens: a leading `class` or access
modifier is the language id exactly when a class category or a class
declaration follows it, and begins the class declaration otherwise
(`r[syntax.language-id]`). -/
-- spec: syntax.language-id
def languageIdBegins (tokens : List GrammarToken) : Bool :=
  beginsWithClassOrAccessModifier tokens && languageIdFollows tokens.tail

/-- `("outer" | "self" | "super")` at the tokens' start, the words an
inheritance prefix begins with (`r[syntax.inheritance-clause]`): a
clause beginning with one is a prefixed clause or none, whether a name
follows `outer` or not, so that `outer[T] B` derives no superclass clause
and `class A = p = outer[T] B () ()` sends `=` to `p`. -/
-- spec: syntax.inheritance-clause
def beginsWithInheritancePrefix : List GrammarToken → Bool
  | first :: _ =>
    TokenCondition.isWord "self" first || TokenCondition.isWord "super" first ||
      TokenCondition.isWord "outer" first
  | [] => false

/-- Whether the tokens begin with a special token joined to the token
before it, which a `||` selector reads as its own
(`r[syntax.double-bar-selector]`). -/
-- spec: syntax.double-bar-selector
def beginsWithJoinedSpecialToken : List GrammarToken → Bool
  | token :: _ => token.joined && TokenCondition.isSpecialToken token
  | [] => false

/-- Whether the tokens begin with a token joined to the one before it. -/
def beginsJoined : List GrammarToken → Bool
  | token :: _ => token.joined
  | [] => false

/-- The dialect a language id selects for the module's class
(`r[syntax.dialect]`): the identifier `NewspeakNext` the dialect
NewspeakNext, every other id Newspeak3 -- an unknown one derived so and
refused by the tree's condition (`r[syntax.language-id.unknown]`). It
asks for an identifier, as the table's guard `&"NewspeakNext"` does: a
word with a token of its own, which a language id can be, is never
spelled `NewspeakNext` by the lexer. -/
-- spec: syntax.dialect
-- spec: syntax.language-id
def selectedDialect (identifier : GrammarToken) : Dialect :=
  if TokenCondition.isWord "NewspeakNext" identifier then .newspeakNext else .newspeak3

/-! ## The relation -/

/-- A relation of the shape of `Derives`: what a negative premise
consults (`derivesBelow`). -/
abbrev Lower :=
  Dialect → Nonterminal → List GrammarToken → List GrammarToken → DerivationTree → Prop

/-- The parts of an alternative that follow a slot's or a lazy slot's
name, and a few groups several alternatives share. -/
@[reducible] def Item.slotInitializer : Item :=
  .optional [.choice [[.choice [[.token .equals], [.token .colonColonEquals]],
    .rule .expression, .token .dot], [.token .dot]]]

/-- `("|" | ";" | "/")`, a type expression's operators. -/
@[reducible] def Item.typeOperator : Item :=
  .choice [[.token .bar], [.token .semicolon], [.terminal (.selector "/")]]

/-- A keyword message's part after its first: a keyword and its
argument, a primary with its unary and binary messages. -/
@[reducible] def Item.keywordPart : List Item :=
  [.token .keyword, .rule .primary, .many [.rule .unaryMessage], .many [.rule .binaryMessage]]

/-- `(keywordMessage | binaryMessage | unaryMessage)`, a cascade's
message. -/
@[reducible] def Item.cascadeMessage : Item :=
  .choice [[.rule .keywordMessage], [.rule .binaryMessage], [.rule .unaryMessage]]

mutual

/-- `Derives lower dialect nonterminal input rest tree`: `nonterminal`
derives the tokens of `input` before `rest`, as `tree`, in `dialect`.
One constructor for each alternative of each production of the book, in
the book's order, named by the production and the alternative; every
alternative holds in both dialects until a production says otherwise
(`r[syntax.dialect]`). Where the book's PEG decides between derivations
by its order or its commitment and the decision is a rule of the
language, the constructor carries it as a premise:

- the module's language id, which a leading `class` or access modifier
  is exactly when a class category or a class declaration follows it
  (`compilationUnitWithoutLanguageId`, `languageIdName`);
- the class declaration's reading without a message pattern, only where
  no reading with one derives from the declaration's start
  (`classDeclarationWithoutFactory`, decision 25);
- an inheritance clause without a prefix only where it begins with none
  of `outer`, `self` and `super`, whatever follows them
  (`!("outer" | "self" | "super")`, `beginsWithInheritancePrefix`);
- the sequential slot section only where no simultaneous one derives from
  its start;
- an access modifier's commitment: a slot, a lazy slot's name after
  `lazy` and a method begin with no access modifier unless they take it
  as theirs (`!accessModifier`, `"lazy" [accessModifier]`,
  `[accessModifier] messagePattern`);
- a nested class's commitment: a member of an instance side that begins
  `[accessModifier] "class" name` is a nested class
  (`&([accessModifier] "class" name)`, `membersCommitted`);
- a `||` selector's greedy join.

`super` is followed by a message, which the primary does not read: the
messages after it are any primary's, its cascade included
(`primarySuper`'s lookahead, `&message`).
-/
-- spec: syntax.peg
-- spec: syntax.dialect
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
-- spec: syntax.class-declaration
-- spec: syntax.inheritance-clause
-- spec: syntax.mixin-application
-- spec: syntax.class-body
-- spec: syntax.class-header
-- spec: syntax.instance-side
-- spec: syntax.class-side
-- spec: syntax.access-modifier
-- spec: syntax.slot-section
-- spec: syntax.slot-definition
-- spec: syntax.lazy-slot
-- spec: syntax.method
-- spec: syntax.message-pattern
-- spec: syntax.type-annotation
-- spec: syntax.type
-- spec: syntax.type-parameters
-- spec: syntax.where-clause
-- spec: syntax.generic-keyword
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.code-body
-- spec: syntax.statements
-- spec: syntax.expression
-- spec: syntax.implicit-keyword-send
-- spec: syntax.precedence
-- spec: syntax.binary-operator
-- spec: syntax.double-bar-selector
-- spec: syntax.cascade
-- spec: syntax.eventual-send
-- spec: syntax.primary
-- spec: syntax.self
-- spec: syntax.super
-- spec: syntax.outer.send
-- spec: syntax.outer.alone
-- spec: syntax.literal
-- spec: syntax.literal.number
-- spec: syntax.tuple
-- spec: syntax.block
-- spec: syntax.pattern
-- spec: syntax.gap.object-literal
inductive Derives (lower : Lower) :
    Dialect → Nonterminal → List GrammarToken → List GrammarToken → DerivationTree → Prop where
  /-- `compilationUnit → [languageId] [classCategory] classDeclaration`,
  with a language id, whose text selects the dialect the module's class
  is derived in. -/
  | compilationUnitWithLanguageId {dialect : Dialect} {identifier : GrammarToken}
      {after rest : List GrammarToken} {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .languageId, .optional [.rule .classCategory], .rule .classDeclaration]
        (identifier :: after) rest children)
      (selects : selectedDialect identifier = dialect) :
      Derives lower dialect .compilationUnit (identifier :: after) rest
        (.node .compilationUnit 0 children)
  /-- Without a language id: only where none begins, and in Newspeak3. -/
  | compilationUnitWithoutLanguageId {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower .newspeak3
        [.optional [.rule .classCategory], .rule .classDeclaration] input rest children)
      (noLanguageId : languageIdBegins input = false) :
      Derives lower .newspeak3 .compilationUnit input rest (.node .compilationUnit 0 children)
  /-- `languageId → ("class" | accessModifier) &(classCategory |
  [accessModifier] "class" name)`. -/
  | languageIdWord {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.choice [[.token .classWord], [.terminal .accessModifier]]] input rest children)
      (follows : languageIdFollows rest = true) :
      Derives lower dialect .languageId input rest (.node .languageId 0 children)
  /-- `languageId → !("class" | accessModifier) name`. -/
  | languageIdName {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .name] input rest children)
      (notWord : beginsWithClassOrAccessModifier input = false) :
      Derives lower dialect .languageId input rest (.node .languageId 1 children)
  /-- `classCategory → string`. -/
  | classCategory {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .string] input rest children) :
      Derives lower dialect .classCategory input rest (.node .classCategory 0 children)
  /-- `classDeclaration → [accessModifier] "class" name
  [classTypeParameters] messagePattern "=" inheritanceListAndOrBody`. -/
  | classDeclarationWithFactory {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .rule .messagePattern, .token .equals,
          .rule .inheritanceListAndOrBody] input rest children) :
      Derives lower dialect .classDeclaration input rest (.node .classDeclaration 0 children)
  /-- `classDeclaration → [accessModifier] "class" name
  [classTypeParameters] "=" inheritanceListAndOrBody`, only where no
  declaration with a message pattern derives from any prefix of the
  tokens from the declaration's start on (decision 25). -/
  | classDeclarationWithoutFactory {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .token .equals,
          .rule .inheritanceListAndOrBody] input rest children)
      (noFactoryReading : ¬ ∃ after factoryChildren,
        lower dialect .classDeclaration input after
          (.node .classDeclaration 0 factoryChildren)) :
      Derives lower dialect .classDeclaration input rest (.node .classDeclaration 1 children)
  /-- `inheritanceListAndOrBody → classBody`. -/
  | inheritanceListAndOrBodyBody {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .classBody] input rest children) :
      Derives lower dialect .inheritanceListAndOrBody input rest
        (.node .inheritanceListAndOrBody 0 children)
  /-- `inheritanceListAndOrBody → inheritanceClause (classBody |
  mixinApplications)`. -/
  | inheritanceListAndOrBodyClause {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .inheritanceClause, .choice [[.rule .classBody], [.rule .mixinApplications]]]
        input rest children) :
      Derives lower dialect .inheritanceListAndOrBody input rest
        (.node .inheritanceListAndOrBody 1 children)
  /-- `inheritanceClause → inheritancePrefix name [typeArguments]
  [message]`. -/
  | inheritanceClausePrefixed {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .inheritancePrefix, .terminal .name, .optional [.rule .typeArguments],
          .optional [.rule .message]] input rest children) :
      Derives lower dialect .inheritanceClause input rest (.node .inheritanceClause 0 children)
  /-- `inheritanceClause → !("outer" | "self" | "super") name
  [typeArguments] [message]`. -/
  | inheritanceClausePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .optional [.rule .typeArguments], .optional [.rule .message]]
        input rest children)
      (noPrefix : beginsWithInheritancePrefix input = false) :
      Derives lower dialect .inheritanceClause input rest (.node .inheritanceClause 1 children)
  /-- `inheritancePrefix → "outer" name`. -/
  | inheritancePrefixOuter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "outer", .terminal .name] input rest children) :
      Derives lower dialect .inheritancePrefix input rest (.node .inheritancePrefix 0 children)
  /-- `inheritancePrefix → "self"`. -/
  | inheritancePrefixSelf {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "self"] input rest children) :
      Derives lower dialect .inheritancePrefix input rest (.node .inheritancePrefix 1 children)
  /-- `inheritancePrefix → "super"`. -/
  | inheritancePrefixSuper {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "super"] input rest children) :
      Derives lower dialect .inheritancePrefix input rest (.node .inheritancePrefix 2 children)
  /-- `message → unaryMessage`. -/
  | messageUnary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .unaryMessage] input rest children) :
      Derives lower dialect .message input rest (.node .message 0 children)
  /-- `message → binaryMessage`. -/
  | messageBinary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .binaryMessage] input rest children) :
      Derives lower dialect .message input rest (.node .message 1 children)
  /-- `message → keywordMessage`. -/
  | messageKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .keywordMessage] input rest children) :
      Derives lower dialect .message input rest (.node .message 2 children)
  /-- `mixinApplications → ("<:" inheritanceClause)+ ("." | classBody)`. -/
  | mixinApplications {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .mixinOperator, .rule .inheritanceClause,
          .many [.token .mixinOperator, .rule .inheritanceClause],
          .choice [[.token .dot], [.rule .classBody]]] input rest children) :
      Derives lower dialect .mixinApplications input rest (.node .mixinApplications 0 children)
  /-- `classBody → "(" classHeader ")" "(" instanceSide ")" [":" "("
  classSide ")"]`. -/
  | classBody {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftParenthesis, .rule .classHeader, .token .rightParenthesis,
          .token .leftParenthesis, .rule .instanceSide, .token .rightParenthesis,
          .optional [.token .colon, .token .leftParenthesis, .rule .classSide,
            .token .rightParenthesis]] input rest children) :
      Derives lower dialect .classBody input rest (.node .classBody 0 children)
  /-- `classHeader → [slotSection] [expression ("." expression)* ["."]]`. -/
  | classHeader {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.rule .slotSection],
          .optional [.rule .expression, .many [.token .dot, .rule .expression],
            .optional [.token .dot]]] input rest children) :
      Derives lower dialect .classHeader input rest (.node .classHeader 0 children)
  /-- `instanceSide → (nestedClass | (lazySlot /{L} method))*`, where a
  member that begins `[accessModifier] "class" name` is a nested class
  (`nestedClass`'s lookahead). -/
  | instanceSide {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.many [.choice [[.rule .nestedClass], [.choice [[.rule .lazySlot], [.rule .method]]]]]]
        input rest children)
      (committed : membersCommitted children = true) :
      Derives lower dialect .instanceSide input rest (.node .instanceSide 0 children)
  /-- `nestedClass → classDeclaration`. -/
  | nestedClass {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .classDeclaration] input rest children) :
      Derives lower dialect .nestedClass input rest (.node .nestedClass 0 children)
  /-- `classSide → method*`. -/
  | classSide {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.many [.rule .method]] input rest children) :
      Derives lower dialect .classSide input rest (.node .classSide 0 children)
  /-- `slotSection → "|" "|" slotDefinition* "|" "|"`, the simultaneous
  form, each `|` possibly half of a `||`. -/
  | slotSectionSimultaneous {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .expectedBar, .terminal .expectedBar, .many [.rule .slotDefinition],
          .terminal .expectedBar, .terminal .expectedBar] input rest children) :
      Derives lower dialect .slotSection input rest (.node .slotSection 0 children)
  /-- `slotSection → "|" slotDefinition* "|"`, the sequential form, only
  where no simultaneous section derives from its start. -/
  | slotSectionSequential {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .expectedBar, .many [.rule .slotDefinition], .terminal .expectedBar]
        input rest children)
      (noSimultaneousReading : ¬ ∃ after simultaneousChildren,
        lower dialect .slotSection input after (.node .slotSection 0 simultaneousChildren)) :
      Derives lower dialect .slotSection input rest (.node .slotSection 1 children)
  /-- `slotDefinition → accessModifier slotName [("=" | "::=") expression
  "." | "."]`. -/
  | slotDefinitionWithModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .accessModifier, .rule .slotName, .slotInitializer] input rest children) :
      Derives lower dialect .slotDefinition input rest (.node .slotDefinition 0 children)
  /-- `slotDefinition → !accessModifier slotName [("=" | "::=")
  expression "." | "."]`. -/
  | slotDefinitionWithoutModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .slotName, .slotInitializer]
        input rest children)
      (noModifier : beginsWithAccessModifier input = false) :
      Derives lower dialect .slotDefinition input rest (.node .slotDefinition 0 children)
  /-- `slotName → name [type]`. -/
  | slotName {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .name, .optional [.rule .type]]
        input rest children) :
      Derives lower dialect .slotName input rest (.node .slotName 0 children)
  /-- `lazySlot → "lazy" slotName ("=" | "::=") expression "."`, where
  `"lazy" [accessModifier]` takes an access modifier after `lazy`
  whenever one stands there. -/
  | lazySlotAlone {dialect : Dialect} {lazyToken : GrammarToken}
      {after rest : List GrammarToken} {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "lazy", .rule .slotName, .choice [[.token .equals], [.token .colonColonEquals]],
          .rule .expression, .token .dot] (lazyToken :: after) rest children)
      (noModifier : beginsWithAccessModifier after = false) :
      Derives lower dialect .lazySlot (lazyToken :: after) rest (.node .lazySlot 0 children)
  /-- `lazySlot → "lazy" accessModifier slotName ("=" | "::=") expression
  "."`. -/
  | lazySlotLazyFirst {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "lazy", .terminal .accessModifier, .rule .slotName,
          .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression,
          .token .dot] input rest children) :
      Derives lower dialect .lazySlot input rest (.node .lazySlot 0 children)
  /-- `lazySlot → accessModifier "lazy" slotName ("=" | "::=") expression
  "."`. -/
  | lazySlotModifierFirst {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .accessModifier, .word "lazy", .rule .slotName,
          .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression,
          .token .dot] input rest children) :
      Derives lower dialect .lazySlot input rest (.node .lazySlot 0 children)
  /-- `method → accessModifier messagePattern "=" "(" codeBody ")"`. -/
  | methodWithModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .accessModifier, .rule .messagePattern, .token .equals,
          .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis]
        input rest children) :
      Derives lower dialect .method input rest (.node .method 0 children)
  /-- `method → messagePattern "=" "(" codeBody ")"`, where
  `[accessModifier]` takes an access modifier whenever one stands
  first. -/
  | methodWithoutModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
          .token .rightParenthesis] input rest children)
      (noModifier : beginsWithAccessModifier input = false) :
      Derives lower dialect .method input rest (.node .method 0 children)
  /-- `messagePattern → (keywordPattern | binaryPattern | unaryPattern)
  [returnType] [whereClause]`. -/
  | messagePattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.choice [[.rule .keywordPattern], [.rule .binaryPattern], [.rule .unaryPattern]],
          .optional [.rule .returnType], .optional [.rule .whereClause]] input rest children) :
      Derives lower dialect .messagePattern input rest (.node .messagePattern 0 children)
  /-- `keywordPattern → genericKeywordPattern`. -/
  | keywordPatternGeneric {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .genericKeywordPattern] input rest children) :
      Derives lower dialect .keywordPattern input rest (.node .keywordPattern 0 children)
  /-- `keywordPattern → (keyword parameter)+`. -/
  | keywordPatternPlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .keyword, .rule .parameter, .many [.token .keyword, .rule .parameter]]
        input rest children) :
      Derives lower dialect .keywordPattern input rest (.node .keywordPattern 1 children)
  /-- `binaryPattern → binaryOperator parameter`. -/
  | binaryPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .binaryOperator, .rule .parameter]
        input rest children) :
      Derives lower dialect .binaryPattern input rest (.node .binaryPattern 0 children)
  /-- `unaryPattern → name [selectorTypeParameters]`. -/
  | unaryPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .optional [.rule .selectorTypeParameters]] input rest children) :
      Derives lower dialect .unaryPattern input rest (.node .unaryPattern 0 children)
  /-- `parameter → name [type]`. -/
  | parameter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .name, .optional [.rule .type]]
        input rest children) :
      Derives lower dialect .parameter input rest (.node .parameter 0 children)
  /-- `returnType → "^" type`. -/
  | returnType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .caret, .rule .type] input rest children) :
      Derives lower dialect .returnType input rest (.node .returnType 0 children)
  /-- `type → "<" typeExpr ">"`, the `>` possibly the first character of
  a binary selector (`r[syntax.closing-angle]`). -/
  | type {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .lessThan, .rule .typeExpr, .terminal .closingAngle] input rest children) :
      Derives lower dialect .type input rest (.node .type 0 children)
  /-- `typeExpr → typeTerm [("|" | ";" | "/") typeExpr]`. -/
  | typeExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .typeTerm, .optional [.typeOperator, .rule .typeExpr]] input rest children) :
      Derives lower dialect .typeExpr input rest (.node .typeExpr 0 children)
  /-- `typeTerm → typeFactor typePrimary*`. -/
  | typeTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .typeFactor, .many [.rule .typePrimary]]
        input rest children) :
      Derives lower dialect .typeTerm input rest (.node .typeTerm 0 children)
  /-- `typeFactor → typePrimary`. -/
  | typeFactorPrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .typePrimary] input rest children) :
      Derives lower dialect .typeFactor input rest (.node .typeFactor 0 children)
  /-- `typeFactor → blockType`. -/
  | typeFactorBlock {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .blockType] input rest children) :
      Derives lower dialect .typeFactor input rest (.node .typeFactor 1 children)
  /-- `typeFactor → tupleType`. -/
  | typeFactorTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .tupleType] input rest children) :
      Derives lower dialect .typeFactor input rest (.node .typeFactor 2 children)
  /-- `typeFactor → "(" typeExpr ")"`. -/
  | typeFactorParenthesized {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftParenthesis, .rule .typeExpr, .token .rightParenthesis]
        input rest children) :
      Derives lower dialect .typeFactor input rest (.node .typeFactor 3 children)
  /-- `typePrimary → name [typeArguments]`. -/
  | typePrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .optional [.rule .typeArguments]] input rest children) :
      Derives lower dialect .typePrimary input rest (.node .typePrimary 0 children)
  /-- `typeArguments → "[" typeExpr ("," typeExpr)* "]"`. -/
  | typeArguments {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBracket, .rule .typeExpr, .many [.comma, .rule .typeExpr],
          .token .rightBracket] input rest children) :
      Derives lower dialect .typeArguments input rest (.node .typeArguments 0 children)
  /-- `tupleType → "{" [typeExpr ("." typeExpr)*] "}"`. -/
  | tupleType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBrace, .optional [.rule .typeExpr, .many [.token .dot, .rule .typeExpr]],
          .token .rightBrace] input rest children) :
      Derives lower dialect .tupleType input rest (.node .tupleType 0 children)
  /-- `blockType → "[" (nonEmptyBlockArgList | [blockReturnType]) "]"`. -/
  | blockType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBracket,
          .choice [[.rule .nonEmptyBlockArgList], [.optional [.rule .blockReturnType]]],
          .token .rightBracket] input rest children) :
      Derives lower dialect .blockType input rest (.node .blockType 0 children)
  /-- `nonEmptyBlockArgList → ":" blockArgTypes ["|" blockReturnType]`. -/
  | nonEmptyBlockArgList {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .colon, .rule .blockArgTypes, .optional [.token .bar, .rule .blockReturnType]]
        input rest children) :
      Derives lower dialect .nonEmptyBlockArgList input rest
        (.node .nonEmptyBlockArgList 0 children)
  /-- `blockArgTypes → keywordTerm blockArgTypes`. -/
  | blockArgTypesKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .keywordTerm, .rule .blockArgTypes]
        input rest children) :
      Derives lower dialect .blockArgTypes input rest (.node .blockArgTypes 0 children)
  /-- `blockArgTypes → typeTerm [":" blockArgTypes]`. -/
  | blockArgTypesTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .typeTerm, .optional [.token .colon, .rule .blockArgTypes]] input rest children) :
      Derives lower dialect .blockArgTypes input rest (.node .blockArgTypes 1 children)
  /-- `keywordTerm → keyword`. -/
  | keywordTermKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .keyword] input rest children) :
      Derives lower dialect .keywordTerm input rest (.node .keywordTerm 0 children)
  /-- `keywordTerm → typeFactor typePrimary* keyword`. -/
  | keywordTermTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .typeFactor, .many [.rule .typePrimary], .token .keyword] input rest children) :
      Derives lower dialect .keywordTerm input rest (.node .keywordTerm 1 children)
  /-- `blockReturnType → typeExpr`. -/
  | blockReturnType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .typeExpr] input rest children) :
      Derives lower dialect .blockReturnType input rest (.node .blockReturnType 0 children)
  /-- `classTypeParameters → "<" "[" name ("," name)* "]" ">"`, Bracha
  §6's form. -/
  | classTypeParametersAngled {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .lessThan, .token .leftBracket, .terminal .name,
          .many [.comma, .terminal .name], .token .rightBracket, .terminal .closingAngle]
        input rest children) :
      Derives lower dialect .classTypeParameters input rest
        (.node .classTypeParameters 0 children)
  /-- `classTypeParameters → typeParameterDecl`. -/
  | classTypeParametersBracketed {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .typeParameterDecl] input rest children) :
      Derives lower dialect .classTypeParameters input rest
        (.node .classTypeParameters 1 children)
  /-- `typeParameterDecl → "[" typeParameter ("," typeParameter)* "]"`. -/
  | typeParameterDecl {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBracket, .rule .typeParameter, .many [.comma, .rule .typeParameter],
          .token .rightBracket] input rest children) :
      Derives lower dialect .typeParameterDecl input rest (.node .typeParameterDecl 0 children)
  /-- `typeParameter → name ["<:" typeExpr]`. -/
  | typeParameter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .optional [.token .mixinOperator, .rule .typeExpr]]
        input rest children) :
      Derives lower dialect .typeParameter input rest (.node .typeParameter 0 children)
  /-- `selectorTypeParameters → "[" name ("," name)* "]"`. -/
  | selectorTypeParameters {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBracket, .terminal .name, .many [.comma, .terminal .name],
          .token .rightBracket] input rest children) :
      Derives lower dialect .selectorTypeParameters input rest
        (.node .selectorTypeParameters 0 children)
  /-- `whereClause → "where" "{" whereClauseEntry ("," whereClauseEntry)*
  "}"`. -/
  | whereClause {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "where", .token .leftBrace, .rule .whereClauseEntry,
          .many [.comma, .rule .whereClauseEntry], .token .rightBrace] input rest children) :
      Derives lower dialect .whereClause input rest (.node .whereClause 0 children)
  /-- `whereClauseEntry → name "<:" setterBound inferenceExpr`. -/
  | whereClauseEntrySetterBound {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .token .mixinOperator, .rule .setterBound, .rule .inferenceExpr]
        input rest children) :
      Derives lower dialect .whereClauseEntry input rest (.node .whereClauseEntry 0 children)
  /-- `whereClauseEntry → name ["<:" typeExpr] ":" ~ ":" inferenceExpr`. -/
  | whereClauseEntryColons {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .optional [.token .mixinOperator, .rule .typeExpr], .token .colon,
          .touching [.token .colon], .rule .inferenceExpr] input rest children) :
      Derives lower dialect .whereClauseEntry input rest (.node .whereClauseEntry 1 children)
  /-- `whereClauseEntry → setterKeyword inferenceExpr`. -/
  | whereClauseEntrySetterKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .setterKeyword, .rule .inferenceExpr]
        input rest children) :
      Derives lower dialect .whereClauseEntry input rest (.node .whereClauseEntry 2 children)
  /-- `setterBound → setterTerm`. -/
  | setterBoundTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .setterTerm] input rest children) :
      Derives lower dialect .setterBound input rest (.node .setterBound 0 children)
  /-- `setterBound → typeTerm ("|" | ";" | "/") setterBound`. -/
  | setterBoundOperator {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .typeTerm, .typeOperator, .rule .setterBound] input rest children) :
      Derives lower dialect .setterBound input rest (.node .setterBound 1 children)
  /-- `setterTerm → setterKeyword`. -/
  | setterTermKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .setterKeyword] input rest children) :
      Derives lower dialect .setterTerm input rest (.node .setterTerm 0 children)
  /-- `setterTerm → typeFactor typePrimary* setterKeyword`. -/
  | setterTermTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .typeFactor, .many [.rule .typePrimary], .token .setterKeyword]
        input rest children) :
      Derives lower dialect .setterTerm input rest (.node .setterTerm 1 children)
  /-- `inferenceExpr → messageInferenceExpr`. -/
  | inferenceExprMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .messageInferenceExpr] input rest children) :
      Derives lower dialect .inferenceExpr input rest (.node .inferenceExpr 0 children)
  /-- `inferenceExpr → argInferenceExpr`. -/
  | inferenceExprArgument {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .argInferenceExpr] input rest children) :
      Derives lower dialect .inferenceExpr input rest (.node .inferenceExpr 1 children)
  /-- `inferenceExpr → receiverTypeInferenceExpr`. -/
  | inferenceExprReceiverType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .receiverTypeInferenceExpr]
        input rest children) :
      Derives lower dialect .inferenceExpr input rest (.node .inferenceExpr 2 children)
  /-- `inferenceExpr → returnTypeInferenceExpr`. -/
  | inferenceExprReturnType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .returnTypeInferenceExpr]
        input rest children) :
      Derives lower dialect .inferenceExpr input rest (.node .inferenceExpr 3 children)
  /-- `argInferenceExpr → "arg" number ["of" "(" inferenceExpr ")"]`. -/
  | argInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "arg", .rule .number,
          .optional [.word "of", .token .leftParenthesis, .rule .inferenceExpr,
            .token .rightParenthesis]] input rest children) :
      Derives lower dialect .argInferenceExpr input rest (.node .argInferenceExpr 0 children)
  /-- `receiverTypeInferenceExpr → "receiverType"`. -/
  | receiverTypeInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "receiverType"] input rest children) :
      Derives lower dialect .receiverTypeInferenceExpr input rest
        (.node .receiverTypeInferenceExpr 0 children)
  /-- `returnTypeInferenceExpr → "returnType" "of" "(" inferenceExpr
  ")"`. -/
  | returnTypeInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "returnType", .word "of", .token .leftParenthesis, .rule .inferenceExpr,
          .token .rightParenthesis] input rest children) :
      Derives lower dialect .returnTypeInferenceExpr input rest
        (.node .returnTypeInferenceExpr 0 children)
  /-- `messageInferenceExpr → messageSelector "message" "of" "("
  inferenceExpr ")"`. -/
  | messageInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .messageSelector, .word "message", .word "of", .token .leftParenthesis,
          .rule .inferenceExpr, .token .rightParenthesis] input rest children) :
      Derives lower dialect .messageInferenceExpr input rest
        (.node .messageInferenceExpr 0 children)
  /-- `messageSelector → keyword+`. -/
  | messageSelectorKeywords {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .keyword, .many [.token .keyword]]
        input rest children) :
      Derives lower dialect .messageSelector input rest (.node .messageSelector 0 children)
  /-- `messageSelector → binaryOperator`. -/
  | messageSelectorBinary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .binaryOperator] input rest children) :
      Derives lower dialect .messageSelector input rest (.node .messageSelector 1 children)
  /-- `messageSelector → unarySelector`. -/
  | messageSelectorUnary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .name] input rest children) :
      Derives lower dialect .messageSelector input rest (.node .messageSelector 2 children)
  /-- `genericKeyword → name typeArguments ":"`. -/
  | genericKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .name, .rule .typeArguments, .token .colon] input rest children) :
      Derives lower dialect .genericKeyword input rest (.node .genericKeyword 0 children)
  /-- `genericKeywordMessage → ["<-:"] genericKeyword keywordArgument
  (keyword keywordArgument)*`. -/
  | genericKeywordMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.token .eventualSendOperator], .rule .genericKeyword,
          .rule .keywordArgument, .many [.token .keyword, .rule .keywordArgument]]
        input rest children) :
      Derives lower dialect .genericKeywordMessage input rest
        (.node .genericKeywordMessage 0 children)
  /-- `genericKeywordPattern → genericKeyword parameter (keyword
  parameter)*`. -/
  | genericKeywordPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .genericKeyword, .rule .parameter, .many [.token .keyword, .rule .parameter]]
        input rest children) :
      Derives lower dialect .genericKeywordPattern input rest
        (.node .genericKeywordPattern 0 children)
  /-- `keywordArgument → primary unaryMessage* binaryMessage*`. -/
  | keywordArgument {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .primary, .many [.rule .unaryMessage], .many [.rule .binaryMessage]]
        input rest children) :
      Derives lower dialect .keywordArgument input rest (.node .keywordArgument 0 children)
  /-- `codeBody → [slotSection] statements`. -/
  | codeBody {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.optional [.rule .slotSection], .rule .statements]
        input rest children) :
      Derives lower dialect .codeBody input rest (.node .codeBody 0 children)
  /-- `statements → "^" expression ["."]`. -/
  | statementsReturn {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .caret, .rule .expression, .optional [.token .dot]] input rest children) :
      Derives lower dialect .statements input rest (.node .statements 0 children)
  /-- `statements → expression ["." statements]`. -/
  | statementsExpression {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .expression, .optional [.token .dot, .rule .statements]] input rest children) :
      Derives lower dialect .statements input rest (.node .statements 1 children)
  /-- `statements → !"."`: no statement. -/
  | statementsNone {dialect : Dialect} {input : List GrammarToken} :
      Derives lower dialect .statements input input (.node .statements 2 .nil)
  /-- `expression → setterKeyword* sendExpression`. -/
  | expression {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.many [.token .setterKeyword], .rule .sendExpression] input rest children) :
      Derives lower dialect .expression input rest (.node .expression 0 children)
  /-- `sendExpression → keywordMessage`, sent to the implicit receiver
  and never cascaded (`r[syntax.implicit-keyword-send]`). -/
  | sendExpressionImplicit {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .keywordMessage] input rest children) :
      Derives lower dialect .sendExpression input rest (.node .sendExpression 0 children)
  /-- `sendExpression → primary [messages]`. -/
  | sendExpressionPrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .primary, .optional [.rule .messages]]
        input rest children) :
      Derives lower dialect .sendExpression input rest (.node .sendExpression 1 children)
  /-- `messages → unaryMessage+ binaryMessage* [keywordMessage]
  [cascade]`. -/
  | messagesUnary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .unaryMessage, .many [.rule .unaryMessage], .many [.rule .binaryMessage],
          .optional [.rule .keywordMessage], .optional [.rule .cascade]] input rest children) :
      Derives lower dialect .messages input rest (.node .messages 0 children)
  /-- `messages → binaryMessage+ [keywordMessage] [cascade]`. -/
  | messagesBinary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .binaryMessage, .many [.rule .binaryMessage], .optional [.rule .keywordMessage],
          .optional [.rule .cascade]] input rest children) :
      Derives lower dialect .messages input rest (.node .messages 1 children)
  /-- `messages → keywordMessage [cascade]`. -/
  | messagesKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.rule .keywordMessage, .optional [.rule .cascade]] input rest children) :
      Derives lower dialect .messages input rest (.node .messages 2 children)
  /-- `unaryMessage → ["<-:"] unarySelector [typeArguments]`. -/
  | unaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.token .eventualSendOperator], .terminal .name,
          .optional [.rule .typeArguments]] input rest children) :
      Derives lower dialect .unaryMessage input rest (.node .unaryMessage 0 children)
  /-- `binaryMessage → ["<-:"] binaryOperator primary unaryMessage*`. -/
  | binaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.token .eventualSendOperator], .rule .binaryOperator, .rule .primary,
          .many [.rule .unaryMessage]] input rest children) :
      Derives lower dialect .binaryMessage input rest (.node .binaryMessage 0 children)
  /-- `keywordMessage → genericKeywordMessage`. -/
  | keywordMessageGeneric {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .genericKeywordMessage] input rest children) :
      Derives lower dialect .keywordMessage input rest (.node .keywordMessage 0 children)
  /-- `keywordMessage → ["<-:"] (keyword primary unaryMessage*
  binaryMessage*)+`. -/
  | keywordMessagePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        ([.optional [.token .eventualSendOperator]] ++ Item.keywordPart ++
          [.many Item.keywordPart]) input rest children) :
      Derives lower dialect .keywordMessage input rest (.node .keywordMessage 1 children)
  /-- `binaryOperator → binarySelector`. -/
  | binaryOperatorSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .binarySelector] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 0 children)
  /-- `binaryOperator → "="`. -/
  | binaryOperatorEquals {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .equals] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 1 children)
  /-- `binaryOperator → "<"`. -/
  | binaryOperatorLessThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .lessThan] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 2 children)
  /-- `binaryOperator → ">"`. -/
  | binaryOperatorGreaterThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .greaterThan] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 3 children)
  /-- `binaryOperator → "|"`. -/
  | binaryOperatorBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .bar] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 4 children)
  /-- `binaryOperator → doubleBarSelector`. -/
  | binaryOperatorDoubleBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .doubleBarSelector] input rest children) :
      Derives lower dialect .binaryOperator input rest (.node .binaryOperator 5 children)
  /-- `doubleBarSelector → "||" (~ specialToken)*`, which takes every
  special token joined after it (`r[syntax.double-bar-selector]`). -/
  | doubleBarSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .doubleBar, .many [.touching [.rule .specialToken]]] input rest children)
      (ends : beginsWithJoinedSpecialToken rest = false) :
      Derives lower dialect .doubleBarSelector input rest (.node .doubleBarSelector 0 children)
  /-- `specialToken → binarySelector but not minusSelector`. -/
  | specialTokenSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .selectorButNotMinus] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 0 children)
  /-- `specialToken → "="`. -/
  | specialTokenEquals {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .equals] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 1 children)
  /-- `specialToken → "<"`. -/
  | specialTokenLessThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .lessThan] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 2 children)
  /-- `specialToken → ">"`. -/
  | specialTokenGreaterThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .greaterThan] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 3 children)
  /-- `specialToken → "|"`. -/
  | specialTokenBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .bar] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 4 children)
  /-- `specialToken → "||"`. -/
  | specialTokenDoubleBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .doubleBar] input rest children) :
      Derives lower dialect .specialToken input rest (.node .specialToken 5 children)
  /-- `cascade → (";" (keywordMessage | binaryMessage | unaryMessage))+`. -/
  | cascade {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .semicolon, .cascadeMessage, .many [.token .semicolon, .cascadeMessage]]
        input rest children) :
      Derives lower dialect .cascade input rest (.node .cascade 0 children)
  /-- `primary → (name but not reservedWord) [typeArguments]`. -/
  | primaryName {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal .nameButNotReserved, .optional [.rule .typeArguments]] input rest children) :
      Derives lower dialect .primary input rest (.node .primary 0 children)
  /-- `primary → "self" [typeArguments]`. -/
  | primarySelf {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "self", .optional [.rule .typeArguments]]
        input rest children) :
      Derives lower dialect .primary input rest (.node .primary 1 children)
  /-- `primary → literal`. -/
  | primaryLiteral {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .literal] input rest children) :
      Derives lower dialect .primary input rest (.node .primary 2 children)
  /-- `primary → block`. -/
  | primaryBlock {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .block] input rest children) :
      Derives lower dialect .primary input rest (.node .primary 3 children)
  /-- `primary → "(" expression ")"`. -/
  | primaryParenthesized {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftParenthesis, .rule .expression, .token .rightParenthesis]
        input rest children) :
      Derives lower dialect .primary input rest (.node .primary 4 children)
  /-- `primary → "super" [typeArguments] &message`: a message follows,
  which the primary leaves to the messages after it, as after any
  primary (`r[syntax.super]`). -/
  | primarySuper {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "super", .optional [.rule .typeArguments], .followedBy .message]
        input rest children) :
      Derives lower dialect .primary input rest (.node .primary 5 children)
  /-- `primary → outerSend`. -/
  | primaryOuter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .outerSend] input rest children) :
      Derives lower dialect .primary input rest (.node .primary 6 children)
  /-- `literal → number`. -/
  | literalNumber {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .number] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 0 children)
  /-- `literal → string`. -/
  | literalString {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .string] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 1 children)
  /-- `literal → symbol`. -/
  | literalSymbol {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .symbol] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 2 children)
  /-- `literal → tuple`. -/
  | literalTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .tuple] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 3 children)
  /-- `literal → pattern`. -/
  | literalPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .pattern] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 4 children)
  /-- `literal → ("true" | "false" | "nil") [typeArguments]`. -/
  | literalWord {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.choice [[.word "true"], [.word "false"], [.word "nil"]],
          .optional [.rule .typeArguments]] input rest children) :
      Derives lower dialect .literal input rest (.node .literal 5 children)
  /-- `number → decimalNumber`. -/
  | numberDecimal {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .decimalNumber] input rest children) :
      Derives lower dialect .number input rest (.node .number 0 children)
  /-- `number → radixNumber`. -/
  | numberRadix {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .radixNumber] input rest children) :
      Derives lower dialect .number input rest (.node .number 1 children)
  /-- `number → "-" ~ decimalNumber`, a negative number: the sign and the
  digits joined (decision 2, `lex.number.sign`). -/
  | numberNegative {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.terminal (.selector "-"), .touching [.token .decimalNumber]] input rest children) :
      Derives lower dialect .number input rest (.node .number 2 children)
  /-- `outerSend → "outer" [typeArguments] name [typeArguments]`, the
  receiver the messages after it go to, as after any primary
  (`r[syntax.outer.send]`, `r[syntax.outer.alone]`). -/
  | outerSend {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.word "outer", .optional [.rule .typeArguments], .terminal .name,
          .optional [.rule .typeArguments]] input rest children) :
      Derives lower dialect .outerSend input rest (.node .outerSend 0 children)
  /-- `tuple → "{" [expression ("." expression)* ["."]] "}"`. -/
  | tuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBrace,
          .optional [.rule .expression, .many [.token .dot, .rule .expression],
            .optional [.token .dot]], .token .rightBrace] input rest children) :
      Derives lower dialect .tuple input rest (.node .tuple 0 children)
  /-- `block → "[" [(":" parameter)+ "|"] codeBody "]"`, the `|` possibly
  half of a `||` (`r[syntax.vertical-bar]`). -/
  | block {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .leftBracket,
          .optional [.token .colon, .rule .parameter, .many [.token .colon, .rule .parameter],
            .terminal .expectedBar], .rule .codeBody, .token .rightBracket] input rest children) :
      Derives lower dialect .block input rest (.node .block 0 children)
  /-- `pattern → "<" ("_" | patternLiteral | (keyword [patternValue])+)
  ">"`, the `>` possibly the first character of a binary selector. -/
  | pattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.token .lessThan,
          .choice [[.word "_"], [.rule .patternLiteral],
            [.token .keyword, .optional [.rule .patternValue],
              .many [.token .keyword, .optional [.rule .patternValue]]]],
          .terminal .closingAngle] input rest children) :
      Derives lower dialect .pattern input rest (.node .pattern 0 children)
  /-- `patternLiteral → number`. -/
  | patternLiteralNumber {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .number] input rest children) :
      Derives lower dialect .patternLiteral input rest (.node .patternLiteral 0 children)
  /-- `patternLiteral → symbol`. -/
  | patternLiteralSymbol {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.token .symbol] input rest children) :
      Derives lower dialect .patternLiteral input rest (.node .patternLiteral 1 children)
  /-- `patternLiteral → string`. -/
  | patternLiteralString {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal .string] input rest children) :
      Derives lower dialect .patternLiteral input rest (.node .patternLiteral 2 children)
  /-- `patternLiteral → tuple`. -/
  | patternLiteralTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .tuple] input rest children) :
      Derives lower dialect .patternLiteral input rest (.node .patternLiteral 3 children)
  /-- `patternValue → "_"`. -/
  | patternValueWildcard {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.word "_"] input rest children) :
      Derives lower dialect .patternValue input rest (.node .patternValue 0 children)
  /-- `patternValue → patternLiteral`. -/
  | patternValueLiteral {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .patternLiteral] input rest children) :
      Derives lower dialect .patternValue input rest (.node .patternValue 1 children)
  /-- `patternValue → "?" name`. -/
  | patternValueBinding {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.terminal (.selector "?"), .terminal .name]
        input rest children) :
      Derives lower dialect .patternValue input rest (.node .patternValue 2 children)
  /-- `patternValue → pattern`. -/
  | patternValueNested {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect [.rule .pattern] input rest children) :
      Derives lower dialect .patternValue input rest (.node .patternValue 3 children)
  /-- `objectLiteral → [identifier [keywordMsg]] classBody`, Bracha
  §5.1.10's production, which no other production reaches; a gap
  (`r[syntax.gap.object-literal]`). -/
  | objectLiteral {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems lower dialect
        [.optional [.terminal .name, .optional [.rule .keywordMessage]], .rule .classBody]
        input rest children) :
      Derives lower dialect .objectLiteral input rest (.node .objectLiteral 0 children)

/-- `DerivesItems lower dialect items input rest children`: the parts
`items` derive the tokens of `input` before `rest`, as `children`, as a
context-free grammar reads them -- an optional part present or absent,
a repetition any number of times, any alternative of a choice --, a
joined part only where its first token touches the one before it, and
a lookahead only where its nonterminal derives, reading nothing. -/
-- spec: syntax.peg
-- spec: syntax.whitespace-free
inductive DerivesItems (lower : Lower) :
    Dialect → List Item → List GrammarToken → List GrammarToken → DerivationForest → Prop where
  | done {dialect : Dialect} {input : List GrammarToken} :
      DerivesItems lower dialect [] input input .nil
  | terminal {dialect : Dialect} {terminal : Terminal} {items : List Item}
      {input after rest : List GrammarToken} {token : GrammarToken}
      {children : DerivationForest}
      (matched : Matches terminal input after token)
      (later : DerivesItems lower dialect items after rest children) :
      DerivesItems lower dialect (.terminal terminal :: items) input rest
        (.cons (.leaf token) children)
  | symbol {dialect : Dialect} {nonterminal : Nonterminal} {items : List Item}
      {input after rest : List GrammarToken} {tree : DerivationTree}
      {children : DerivationForest}
      (derives : Derives lower dialect nonterminal input after tree)
      (later : DerivesItems lower dialect items after rest children) :
      DerivesItems lower dialect (.symbol nonterminal :: items) input rest (.cons tree children)
  | optionalPresent {dialect : Dialect} {inner items : List Item}
      {input after rest : List GrammarToken} {innerChildren children : DerivationForest}
      (present : DerivesItems lower dialect inner input after innerChildren)
      (later : DerivesItems lower dialect items after rest children) :
      DerivesItems lower dialect (.optional inner :: items) input rest
        (innerChildren.append children)
  | optionalAbsent {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (later : DerivesItems lower dialect items input rest children) :
      DerivesItems lower dialect (.optional inner :: items) input rest children
  | manyMore {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (again : DerivesItems lower dialect (inner ++ .many inner :: items) input rest children) :
      DerivesItems lower dialect (.many inner :: items) input rest children
  | manyDone {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (later : DerivesItems lower dialect items input rest children) :
      DerivesItems lower dialect (.many inner :: items) input rest children
  | choiceFirst {dialect : Dialect} {first : List Item} {others : List (List Item)}
      {items : List Item} {input rest : List GrammarToken} {children : DerivationForest}
      (chosen : DerivesItems lower dialect (first ++ items) input rest children) :
      DerivesItems lower dialect (.choice (first :: others) :: items) input rest children
  | choiceLater {dialect : Dialect} {first : List Item} {others : List (List Item)}
      {items : List Item} {input rest : List GrammarToken} {children : DerivationForest}
      (chosen : DerivesItems lower dialect (.choice others :: items) input rest children) :
      DerivesItems lower dialect (.choice (first :: others) :: items) input rest children
  | touching {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (joined : beginsJoined input = true)
      (later : DerivesItems lower dialect (inner ++ items) input rest children) :
      DerivesItems lower dialect (.touching inner :: items) input rest children
  | followedBy {dialect : Dialect} {nonterminal : Nonterminal} {items : List Item}
      {input after rest : List GrammarToken} {aheadTree : DerivationTree}
      {children : DerivationForest}
      (ahead : Derives lower dialect nonterminal input after aheadTree)
      (later : DerivesItems lower dialect items input rest children) :
      DerivesItems lower dialect (.followedBy nonterminal :: items) input rest children

end

/-! ## The levels -/

/-- A terminal's weight: the square of its byte width, and one, so that
reading any terminal lowers the input's weight, and a split, whose
pieces after the first cover the token's other bytes, each at least one,
lowers it too. -/
def tokenWeight (token : GrammarToken) : Nat :=
  (token.stop - token.start) * (token.stop - token.start) + 1

/-- The weight of a list of terminals: the measure of the levels below
(`Derived`) and of the reference parser's termination (`Peg.lean`). -/
def inputWeight : List GrammarToken → Nat
  | [] => 0
  | token :: rest => tokenWeight token + inputWeight rest

/-- The relation `level` levels deep: at the bottom, nothing derives;
each level above is `Derives` with the level below as what its negative
premises consult. Every two levels above an input's weight give the
same relation on it (`Levels.lean`, `derivesBelow_stable`). -/
def derivesBelow : Nat → Lower
  | 0 => fun _ _ _ _ _ => False
  | level + 1 => Derives (derivesBelow level)

/-- `nonterminal` derives the tokens of `input` before `rest` as `tree`,
in `dialect`: `Derives` with one level more below it than `input` weighs
(`inputWeight`), which bounds the chains of negative premises from
`input`'s start, each link standing on a lighter input than the one
before it. Every level above the weight gives the same relation, and so
does the level of any text `input` stands in (`Levels.lean`,
`derivesBelow_stable`, `derived_at_any_level`). -/
-- spec: syntax.peg
def Derived (dialect : Dialect) (nonterminal : Nonterminal) (input rest : List GrammarToken)
    (tree : DerivationTree) : Prop :=
  Derives (derivesBelow (inputWeight input + 1)) dialect nonterminal input rest tree

end FormalModel.Grammar
