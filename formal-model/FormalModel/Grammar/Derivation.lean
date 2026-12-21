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
alternatives and no labels: the book's PEG decides by its order which
derivation it answers, and by its labels which rule a refusal names
(`Peg.lean`, `PegTable.lean`).

The relation reads a prefix of its input and leaves the rest
(`Derives dialect nonterminal input rest tree`), for two reasons the
book's grammar gives. The two splits of decision 28 read one token as
the closing `>` or the expected `|` and leave the rest of its
characters to whatever follows, however far out (`| count <Integer>| … |`
closes the slot section with the `|` the type's `>|` leaves); and where
the PEG's order or its greedy commitment is a rule of the language --
the language id's, an access modifier's, a nested class's -- the
relation states it as a premise over the tokens from the position on,
past what the derivation reads. Each such premise is stated where the
PEG decides it, and only there; where the PEG's order and commitment
choose among derivations none of which could go on to a module, the
relation leaves them out: `formal-model.md` names each point and why.

Two decisions of the PEG's order the relation leaves to `Valid`: the
class declaration's reading without a message pattern and the
sequential slot section, which the PEG reaches only where no reading
through the first alternative nests within the limit from where the
node stands (decision 39). Such a premise is about the relation itself
and about the depth the node stands at, which a derivation does not
carry; `Valid` checks it on the derived tree by a walk that places each
node at its depth and its input (`Conditions.lean`, `Placed`).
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
`name`, `reservedWord`, `accessModifier`, `minusSelector` and the
tokens -- are terminals (`Terminal`). -/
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
  | classFactory
  | clauseUnaryMessage
  | clauseBinaryMessage
  | clauseKeywordArgument
  | interpolation
  | receiverClause
  | implicitKeywordMessage
  | implicitGenericKeyword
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

/-- A word `dialect` reserves where a name stands: an identifier
spelled as one of `reservedWordsOf dialect`, NewspeakNext's `return`
among them (`r[syntax.reserved-word]`, `lex.next.reserved-words`). -/
-- spec: syntax.reserved-word
-- spec: lex.next.reserved-words
def isReservedWordOf (dialect : Dialect) (token : GrammarToken) : Bool :=
  token.kind == .identifier && (Lexical.reservedWordsOf dialect).contains token.text

/-- `name but not reservedWord`, the name of NewspeakNext's `primary`,
which takes none of the seven words NewspeakNext reserves: `return` is
no primary (`r[syntax.primary]`, `r[syntax.next.return]`). -/
-- spec: syntax.primary
-- spec: syntax.next.return
def isNameButNotReservedNext (token : GrammarToken) : Bool :=
  isName token && !isReservedWordOf .newspeakNext token

/-- `name but not "with"`, a unary selector of a NewspeakNext superclass
clause's message, where `with` begins the next mixin application
(`r[syntax.next.mixin-application]`). -/
-- spec: syntax.next.mixin-application
def isNameButNotWith (token : GrammarToken) : Bool :=
  isName token && !(token.kind == .identifier && token.text == "with")

/-- `name but not "return"`, the name of a NewspeakNext generic keyword
sent with no receiver before it, where `return` begins a return
(`r[syntax.next.return]`); the other reserved words name such a send as
in Newspeak3. -/
-- spec: syntax.next.return
def isNameButNotReturn (token : GrammarToken) : Bool :=
  isName token && !(token.kind == .identifier && token.text == "return")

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

/-- A number token's spelling as Newspeak3 writes its value: every `_`
left out and a NewspeakNext base prefix written as its radix, `-0x1F` as
`-16r1F` (`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`),
as `ns_syntax::lexer::number_in_radix_form` writes it, so that the check
and the value of a number read one spelling. A Newspeak3 number holds
neither and comes back unchanged: only a NewspeakNext number has a `0`
directly before an `x`, an `o` or a `b`. -/
-- spec: lex.next.number.separator
-- spec: lex.next.number.prefix
def numberInRadixForm (text : String) : String :=
  let (sign, unsigned) : List Char × List Char :=
    match text.toList with
    | '-' :: rest => (['-'], rest)
    | characters => ([], characters)
  let spelled : List Char :=
    match unsigned with
    | '0' :: 'x' :: digits => ['1', '6', 'r'] ++ digits
    | '0' :: 'o' :: digits => ['8', 'r'] ++ digits
    | '0' :: 'b' :: digits => ['2', 'r'] ++ digits
    | other => other
  String.ofList (sign ++ spelled.filter (· != '_'))

/-- Whether a number token denotes a number (`r[syntax.literal.number]`):
a decimal number always; a radix number when its radix -- the digits
before its `r` -- is between 2 and 36 and every digit of its mantissa --
the letters and digits after the `r` up to its exponent's `e` -- is less
than the radix: `37r1` and `2r12` denote none. A NewspeakNext number is
read without its separators, `1_6rF_F` as `16rFF`
(`numberInRadixForm`). -/
-- spec: syntax.literal.number
def radixWellFormed (text : String) : Bool :=
  match (numberInRadixForm text).toList.span (· != 'r') with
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
`>` is read as its `>` in Newspeak3 (`r[syntax.closing-angle]`; never in
NewspeakNext, `r[syntax.next.closing-angle]`) and a `||` as its first
`|` in Newspeak3 (`r[syntax.vertical-bar]`; never in NewspeakNext,
`r[syntax.next.vertical-bar]`), the rest left to what follows
(`Matches`). -/
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
-- spec: syntax.next.vertical-bar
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
  /-- A name but `with`: a unary selector in a NewspeakNext superclass
  clause's message. -/
  | nameButNotWith
  /-- A name but no word NewspeakNext reserves: NewspeakNext's
  primary's name. -/
  | nameButNotReservedNext
  /-- A name but `return`: a NewspeakNext generic keyword sent with no
  receiver before it. -/
  | nameButNotReturn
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
  | .nameButNotWith, token => TokenCondition.isNameButNotWith token
  | .nameButNotReservedNext, token => TokenCondition.isNameButNotReservedNext token
  | .nameButNotReturn, token => TokenCondition.isNameButNotReturn token

/-- The name a dialect's primary reads: Newspeak3's takes no word of the
six it reserves, NewspeakNext's none of the seven, `return` among them
(`r[syntax.next.return]`). -/
@[reducible] def primaryNameTerminal : Dialect → Terminal
  | .newspeak3 => .nameButNotReserved
  | .newspeakNext => .nameButNotReservedNext

/-- A part of an alternative's right-hand side: a terminal, a
nonterminal, an optional part `[x]`, a repetition `x*`, an inner choice
`(a | b)` and a joined part `~ x`, whose first token touches the token
before it. A repetition `x+` is `x` followed by `x*`. The book's
predicates `!x` and `&x` are no items: a constructor states each as a
premise of its own. -/
-- spec: syntax.peg
inductive Item where
  | terminal (terminal : Terminal)
  | symbol (nonterminal : Nonterminal)
  | optional (items : List Item)
  | many (items : List Item)
  | choice (alternatives : List (List Item))
  | touching (items : List Item)

/-- A token of exactly this kind. -/
@[reducible] def Item.token (kind : TokenKind) : Item := .terminal (.kind kind)

/-- A nonterminal. -/
@[reducible] def Item.rule (nonterminal : Nonterminal) : Item := .symbol nonterminal

/-- An identifier taken by its text. -/
@[reducible] def Item.word (text : String) : Item := .terminal (.word text)

/-- The `,` between type arguments, type parameters and where entries. -/
@[reducible] def Item.comma : Item := .terminal (.selector ",")

/-- A terminal read whole or split (`Terminal.closingAngle`,
`Terminal.expectedBar`) in `dialect`, whose lexical rules read a split
token's rest: the token the derivation reads it as and the input left
after it. -/
-- spec: syntax.closing-angle
-- spec: syntax.vertical-bar
inductive Matches (dialect : Dialect) :
    Terminal → List GrammarToken → List GrammarToken → GrammarToken → Prop where
  | whole {terminal : Terminal} {token : GrammarToken} {rest : List GrammarToken}
      (accepted : terminal.accepts token = true) :
      Matches dialect terminal (token :: rest) rest token
  | closingAngleSplit {token first : GrammarToken} {more rest : List GrammarToken}
      (split : splitClosingAngle dialect token = some (first, more)) :
      Matches dialect .closingAngle (token :: rest) (more ++ rest) first
  | expectedBarSplit {token first : GrammarToken} {more rest : List GrammarToken}
      (split : splitDoubleBar dialect token = some (first, more)) :
      Matches dialect .expectedBar (token :: rest) (more ++ rest) first

/-- The input left after a derivation read `terminal` from `input`: the
token itself, or the first piece of a split (`Matches`), the pieces
after it left in front of the input. A split's piece is a `>` or a `|`,
of a kind the token it splits never has, so the two never meet. A split
token's rest is read in `dialect`. -/
def consumeTerminal (dialect : Dialect) :
    List GrammarToken → GrammarToken → Option (List GrammarToken)
  | [], _ => none
  | token :: later, terminal =>
    if token = terminal then some later
    else
      match splitClosingAngle dialect token with
      | some (first, more) => if first = terminal then some (more ++ later) else none
      | none =>
        match splitDoubleBar dialect token with
        | some (first, more) => if first = terminal then some (more ++ later) else none
        | none => none

/-- The input left after a derivation read `terminals` from `input`, one
after another (`consumeTerminal`). -/
def consumeAll (dialect : Dialect) :
    List GrammarToken → List GrammarToken → Option (List GrammarToken)
  | input, [] => some input
  | input, terminal :: later =>
    (consumeTerminal dialect input terminal).bind (consumeAll dialect · later)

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
otherwise than one (`beginsWithClassHead`): the commitment the
instance side's predicate `!([accessModifier] "class" name)` writes
before its other members (`r[syntax.instance-side]`). -/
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

/-- `"extends"` at the tokens' start, which begins a NewspeakNext
superclass clause wherever it follows a class's name or type parameters
and so begins no factory pattern (`r[syntax.next.class-declaration]`). -/
-- spec: syntax.next.class-declaration
def beginsWithExtends : List GrammarToken → Bool
  | first :: _ => TokenCondition.isWord "extends" first
  | [] => false

/-- `"{"` at the tokens' start: what follows `extends` where it is a
class's factory pattern and `with` where it is a superclass clause's
unary message, the words' second token deciding
(`r[syntax.next.unreserved-word]`). -/
-- spec: syntax.next.unreserved-word
def beginsWithLeftBrace : List GrammarToken → Bool
  | first :: _ => first.kind == .leftBrace
  | [] => false

/-- `"object" ("{" | "extends")` at the tokens' start: what begins a
NewspeakNext object literal, which no primary named `object` is
(`r[syntax.next.unreserved-word]`, `r[syntax.gap.object-literal]`). -/
-- spec: syntax.next.unreserved-word
def beginsWithObjectLiteral : List GrammarToken → Bool
  | first :: second :: _ =>
    TokenCondition.isWord "object" first &&
      (second.kind == .leftBrace || TokenCondition.isWord "extends" second)
  | _ => false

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

/-- The tokens after the special tokens joined at their start, which a
`||` selector reads as its own (`r[syntax.double-bar-selector]`). -/
-- spec: syntax.double-bar-selector
def afterJoinedSpecialTokens : List GrammarToken → List GrammarToken
  | first :: later =>
    if first.joined && TokenCondition.isSpecialToken first then afterJoinedSpecialTokens later
    else first :: later
  | [] => []

/-- No special token stands joined after the special tokens joined at
the tokens' start: they are all of them. -/
theorem afterJoinedSpecialTokens_ends :
    ∀ tokens, beginsWithJoinedSpecialToken (afterJoinedSpecialTokens tokens) = false
  | [] => rfl
  | first :: later => by
    unfold afterJoinedSpecialTokens
    split
    · exact afterJoinedSpecialTokens_ends later
    · rename_i notJoined
      simpa [beginsWithJoinedSpecialToken] using notJoined

/-- `&operandBegins` (`PegTable.lean`'s `operandBegins`): whether a
primary's first token begins the tokens -- a name, a string, a number,
a symbol, an interpolated string's head, `(`, `[`, `{` or `<` -- a
number's sign a `-` with the number
joined to it (`r[syntax.super]`). -/
-- spec: syntax.super
def beginsWithOperand : List GrammarToken → Bool
  | first :: later =>
    TokenCondition.isName first || TokenCondition.isString first ||
      first.kind == .decimalNumber || first.kind == .radixNumber || first.kind == .symbol ||
      first.kind == .stringHead || first.kind == .leftParenthesis || first.kind == .leftBracket ||
      first.kind == .leftBrace || first.kind == .lessThan ||
      (first.kind == .binarySelector && first.text == "-" &&
        match later with
        | number :: _ => number.joined && number.kind == .decimalNumber
        | [] => false)
  | [] => false

/-- `messageBegins` after its optional `<-:`: whether a unary, keyword or
binary message's first tokens begin the tokens, a binary operator only
with an operand's first token after it (`r[syntax.super]`). -/
-- spec: syntax.super
def beginsWithMessageAfterOperator : List GrammarToken → Bool
  | first :: later =>
    TokenCondition.isName first || first.kind == .keyword ||
      ((first.kind == .binarySelector || first.kind == .equals || first.kind == .lessThan ||
          first.kind == .greaterThan || first.kind == .bar) && beginsWithOperand later) ||
      (first.kind == .doubleBar && beginsWithOperand (afterJoinedSpecialTokens later))
  | [] => false

/-- `&messageBegins` (`PegTable.lean`'s `messageBegins`): whether a
message's first tokens begin the tokens, after a `<-:` or not -- what
follows `super` (`r[syntax.super]`). -/
-- spec: syntax.super
def beginsWithMessage : List GrammarToken → Bool
  | first :: later =>
    if first.kind == .eventualSendOperator then beginsWithMessageAfterOperator later
    else beginsWithMessageAfterOperator (first :: later)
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

/-- A NewspeakNext superclass clause's keyword message's part: a keyword
and its argument, a primary with its unary and binary messages, none of
them `with` (`r[syntax.next.inheritance-clause]`). -/
@[reducible] def Item.clauseKeywordPart : List Item :=
  [.token .keyword, .rule .primary, .many [.rule .clauseUnaryMessage],
    .many [.rule .clauseBinaryMessage]]

/-- `(keywordMessage | binaryMessage | unaryMessage)`, a cascade's
message. -/
@[reducible] def Item.cascadeMessage : Item :=
  .choice [[.rule .keywordMessage], [.rule .binaryMessage], [.rule .unaryMessage]]

mutual
/-- `Derives dialect nonterminal input rest tree`: `nonterminal`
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
- an inheritance clause without a prefix only where it begins with none
  of `outer`, `self` and `super`, whatever follows them
  (`!("outer" | "self" | "super")`, `beginsWithInheritancePrefix`);
- a NewspeakNext class's factory pattern only where it begins with no
  `extends`, which begins the superclass clause (`!"extends"`,
  `beginsWithExtends`), or the pattern `extends` before a `{`
  (`"extends" &"{"`, `beginsWithLeftBrace`), and a NewspeakNext
  superclass clause's unary message `with` only before a `{`
  (`"with" &"{"`) -- the two tokens deciding the contextual words
  (`r[syntax.next.unreserved-word]`);
- a NewspeakNext primary named `object` only where no `{` or `extends`
  follows it, which begins an object literal
  (`!("object" ("{" | "extends"))`, `beginsWithObjectLiteral`);
- an access modifier's commitment: a slot, a lazy slot's name after
  `lazy` and a method begin with no access modifier unless they take it
  as theirs (`!accessModifier`, `"lazy" [accessModifier]`,
  `[accessModifier] messagePattern`);
- a nested class's commitment: a member of an instance side that begins
  `[accessModifier] "class" name` is a nested class
  (`&([accessModifier] "class" name)`, `membersCommitted`);
- a `||` selector's greedy join;
- a message's first tokens after `super`, a name, a keyword or a binary
  operator with an operand's first token after it (`&messageBegins`,
  `beginsWithMessage`), the message left to the messages after the
  primary, its cascade included.

The class declaration's reading without a message pattern
(`classDeclarationWithoutFactory`, decision 25) and the sequential slot
section (`slotSectionSequential`) carry no premise here: that no
reading through the first alternative nests within the limit from
where the node stands is checked by `Valid` (`Placed`, decision 39).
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
-- spec: syntax.next.class-declaration
-- spec: syntax.next.inheritance-clause
-- spec: syntax.next.mixin-application
-- spec: syntax.next.unreserved-word
-- spec: syntax.next.interpolation
-- spec: syntax.next.inheritance-clause.parenthesized
-- spec: syntax.next.object-literal
inductive Derives :
    Dialect → Nonterminal → List GrammarToken → List GrammarToken → DerivationTree → Prop where
  /-- `compilationUnit → &"NewspeakNext" languageId [classCategory]
  classDeclaration` in NewspeakNext and `!"NewspeakNext" languageId
  [classCategory] classDeclaration` in Newspeak3: with a language id,
  whose text selects the dialect the module's class is derived in. -/
  | compilationUnitWithLanguageId {dialect : Dialect} {identifier : GrammarToken}
      {after rest : List GrammarToken} {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .languageId, .optional [.rule .classCategory], .rule .classDeclaration]
        (identifier :: after) rest children)
      (selects : selectedDialect identifier = dialect) :
      Derives dialect .compilationUnit (identifier :: after) rest
        (.node .compilationUnit 0 children)
  /-- Without a language id: only where none begins, and in Newspeak3. -/
  | compilationUnitWithoutLanguageId {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.optional [.rule .classCategory], .rule .classDeclaration] input rest children)
      (noLanguageId : languageIdBegins input = false) :
      Derives .newspeak3 .compilationUnit input rest (.node .compilationUnit 0 children)
  /-- `languageId → ("class" | accessModifier) &(classCategory |
  [accessModifier] "class" name)`. -/
  | languageIdWord {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.choice [[.token .classWord], [.terminal .accessModifier]]] input rest children)
      (follows : languageIdFollows rest = true) :
      Derives dialect .languageId input rest (.node .languageId 0 children)
  /-- `languageId → !("class" | accessModifier) name`. -/
  | languageIdName {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .name] input rest children)
      (notWord : beginsWithClassOrAccessModifier input = false) :
      Derives dialect .languageId input rest (.node .languageId 1 children)
  /-- `classCategory → string`. -/
  | classCategory {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .string] input rest children) :
      Derives dialect .classCategory input rest (.node .classCategory 0 children)
  /-- `classDeclaration → [accessModifier] "class" name
  [classTypeParameters] messagePattern "=" inheritanceListAndOrBody`, in
  Newspeak3. -/
  | classDeclarationWithFactory {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .rule .messagePattern, .token .equals,
          .rule .inheritanceListAndOrBody] input rest children) :
      Derives .newspeak3 .classDeclaration input rest (.node .classDeclaration 0 children)
  /-- `classDeclaration → [accessModifier] "class" name
  [classTypeParameters] "=" inheritanceListAndOrBody`; that no
  declaration with a message pattern nests within the limit from where
  it stands, from any prefix of the tokens from its start on, is
  `Valid`'s (`Placed`, decisions 25 and 39); in Newspeak3. -/
  | classDeclarationWithoutFactory {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .token .equals,
          .rule .inheritanceListAndOrBody] input rest children) :
      Derives .newspeak3 .classDeclaration input rest (.node .classDeclaration 1 children)
  /-- `classDeclaration → [accessModifier] "class" name
  [classTypeParameters] [classFactory] inheritanceListAndOrBody`, in
  NewspeakNext, whose header writes no `=`
  (`r[syntax.next.class-declaration]`). -/
  | classDeclarationNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.optional [.terminal .accessModifier], .token .classWord, .terminal .name,
          .optional [.rule .classTypeParameters], .optional [.rule .classFactory],
          .rule .inheritanceListAndOrBody] input rest children) :
      Derives .newspeakNext .classDeclaration input rest (.node .classDeclaration 0 children)
  /-- `classFactory → !"extends" messagePattern`: a NewspeakNext class's
  factory pattern, which never begins with `extends`, the superclass
  clause's word (`r[syntax.next.class-declaration]`). -/
  | classFactory {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .messagePattern] input rest children)
      (noExtends : beginsWithExtends input = false) :
      Derives dialect .classFactory input rest (.node .classFactory 0 children)
  /-- `classFactory → "extends" &"{"`: the unary pattern `extends`, which
  a `{` follows, the class body's (`r[syntax.next.unreserved-word]`). -/
  | classFactoryExtends {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "extends"] input rest children)
      (brace : beginsWithLeftBrace rest = true) :
      Derives dialect .classFactory input rest (.node .classFactory 1 children)
  /-- `inheritanceListAndOrBody → classBody`. -/
  | inheritanceListAndOrBodyBody {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .classBody] input rest children) :
      Derives dialect .inheritanceListAndOrBody input rest
        (.node .inheritanceListAndOrBody 0 children)
  /-- `inheritanceListAndOrBody → inheritanceClause (classBody |
  mixinApplications)`, in Newspeak3. -/
  | inheritanceListAndOrBodyClause {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.rule .inheritanceClause, .choice [[.rule .classBody], [.rule .mixinApplications]]]
        input rest children) :
      Derives .newspeak3 .inheritanceListAndOrBody input rest
        (.node .inheritanceListAndOrBody 1 children)
  /-- `inheritanceListAndOrBody → "extends" receiverClause (classBody
  | ("with" receiverClause)+ ("." | classBody))`, in NewspeakNext
  (`r[syntax.next.inheritance-clause]`, `r[syntax.next.mixin-application]`):
  the mixin applications stand here rather than in a production of their
  own, which would stand in Newspeak3's table too (`PegTable.lean`). -/
  | inheritanceListAndOrBodyExtends {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.word "extends", .rule .receiverClause,
          .choice [[.rule .classBody],
            [.word "with", .rule .receiverClause,
              .many [.word "with", .rule .receiverClause],
              .choice [[.token .dot], [.rule .classBody]]]]]
        input rest children) :
      Derives .newspeakNext .inheritanceListAndOrBody input rest
        (.node .inheritanceListAndOrBody 1 children)
  /-- `inheritanceClause → inheritancePrefix name [typeArguments]
  [message]`. -/
  | inheritanceClausePrefixed {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .inheritancePrefix, .terminal .name, .optional [.rule .typeArguments],
          .optional [.rule .message]] input rest children) :
      Derives dialect .inheritanceClause input rest (.node .inheritanceClause 0 children)
  /-- `inheritanceClause → !("outer" | "self" | "super") name
  [typeArguments] [message]`. -/
  | inheritanceClausePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .name, .optional [.rule .typeArguments], .optional [.rule .message]]
        input rest children)
      (noPrefix : beginsWithInheritancePrefix input = false) :
      Derives dialect .inheritanceClause input rest (.node .inheritanceClause 1 children)
  /-- `inheritancePrefix → "outer" name`. -/
  | inheritancePrefixOuter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "outer", .terminal .name] input rest children) :
      Derives dialect .inheritancePrefix input rest (.node .inheritancePrefix 0 children)
  /-- `inheritancePrefix → "self"`. -/
  | inheritancePrefixSelf {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "self"] input rest children) :
      Derives dialect .inheritancePrefix input rest (.node .inheritancePrefix 1 children)
  /-- `inheritancePrefix → "super"`. -/
  | inheritancePrefixSuper {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "super"] input rest children) :
      Derives dialect .inheritancePrefix input rest (.node .inheritancePrefix 2 children)
  /-- `message → name [typeArguments]`, a superclass
  clause's unary message, which no `<-:` begins
  (`r[syntax.inheritance-clause]`), in Newspeak3. -/
  | messageUnary {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3 [.terminal .name, .optional [.rule .typeArguments]]
        input rest children) :
      Derives .newspeak3 .message input rest (.node .message 0 children)
  /-- `message → binaryOperator primary unaryMessage*`, in Newspeak3. -/
  | messageBinary {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.rule .binaryOperator, .rule .primary, .many [.rule .unaryMessage]] input rest children) :
      Derives .newspeak3 .message input rest (.node .message 1 children)
  /-- `message → genericKeyword keywordArgument (keyword
  keywordArgument)*`, in Newspeak3. -/
  | messageGeneric {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.rule .genericKeyword, .rule .keywordArgument,
          .many [.token .keyword, .rule .keywordArgument]] input rest children) :
      Derives .newspeak3 .message input rest (.node .message 2 children)
  /-- `message → (keyword primary unaryMessage* binaryMessage*)+`, in
  Newspeak3. -/
  | messageKeyword {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3 (Item.keywordPart ++ [.many Item.keywordPart])
        input rest children) :
      Derives .newspeak3 .message input rest (.node .message 3 children)
  /-- `message → nameButNotWith [typeArguments]`, a NewspeakNext
  superclass clause's unary message, never `with`
  (`r[syntax.next.inheritance-clause]`). -/
  | messageUnaryNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .nameButNotWith, .optional [.rule .typeArguments]] input rest children) :
      Derives .newspeakNext .message input rest (.node .message 0 children)
  /-- `message → binaryOperator primary clauseUnaryMessage*`, in
  NewspeakNext. -/
  | messageBinaryNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.rule .binaryOperator, .rule .primary, .many [.rule .clauseUnaryMessage]]
        input rest children) :
      Derives .newspeakNext .message input rest (.node .message 1 children)
  /-- `message → genericKeyword clauseKeywordArgument (keyword
  clauseKeywordArgument)*`, in NewspeakNext. -/
  | messageGenericNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.rule .genericKeyword, .rule .clauseKeywordArgument,
          .many [.token .keyword, .rule .clauseKeywordArgument]] input rest children) :
      Derives .newspeakNext .message input rest (.node .message 2 children)
  /-- `message → (keyword primary clauseUnaryMessage*
  clauseBinaryMessage*)+`, in NewspeakNext. -/
  | messageKeywordNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        (Item.clauseKeywordPart ++ [.many Item.clauseKeywordPart]) input rest children) :
      Derives .newspeakNext .message input rest (.node .message 3 children)
  /-- `message → "with" &"{"`, a NewspeakNext superclass clause's unary
  message `with`, which a `{` follows, the class body's
  (`r[syntax.next.unreserved-word]`). -/
  | messageWithNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext [.word "with"] input rest children)
      (brace : beginsWithLeftBrace rest = true) :
      Derives .newspeakNext .message input rest (.node .message 4 children)
  /-- `clauseUnaryMessage → ["<-:"] nameButNotWith [typeArguments]`: a
  unary message in a NewspeakNext superclass clause's message, never
  `with` (`r[syntax.next.inheritance-clause]`). -/
  | clauseUnaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .terminal .nameButNotWith,
          .optional [.rule .typeArguments]] input rest children) :
      Derives dialect .clauseUnaryMessage input rest (.node .clauseUnaryMessage 0 children)
  /-- `clauseUnaryMessage → ["<-:"] "with" &"{"`: the unary message
  `with` in a NewspeakNext superclass clause's message, which a `{`
  follows, the class body's (`r[syntax.next.unreserved-word]`). -/
  | clauseUnaryMessageWith {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.optional [.token .eventualSendOperator], .word "with"]
        input rest children)
      (brace : beginsWithLeftBrace rest = true) :
      Derives dialect .clauseUnaryMessage input rest (.node .clauseUnaryMessage 1 children)
  /-- `clauseBinaryMessage → ["<-:"] binaryOperator primary
  clauseUnaryMessage*`. -/
  | clauseBinaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .rule .binaryOperator, .rule .primary,
          .many [.rule .clauseUnaryMessage]] input rest children) :
      Derives dialect .clauseBinaryMessage input rest (.node .clauseBinaryMessage 0 children)
  /-- `clauseKeywordArgument → primary clauseUnaryMessage*
  clauseBinaryMessage*`. -/
  | clauseKeywordArgument {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .primary, .many [.rule .clauseUnaryMessage], .many [.rule .clauseBinaryMessage]]
        input rest children) :
      Derives dialect .clauseKeywordArgument input rest
        (.node .clauseKeywordArgument 0 children)
  /-- `mixinApplications → ("<:" inheritanceClause)+ ("." | classBody)`. -/
  | mixinApplications {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .mixinOperator, .rule .inheritanceClause,
          .many [.token .mixinOperator, .rule .inheritanceClause],
          .choice [[.token .dot], [.rule .classBody]]] input rest children) :
      Derives dialect .mixinApplications input rest (.node .mixinApplications 0 children)
  /-- `classBody → "(" classHeader ")" "(" instanceSide ")" [":" "("
  classSide ")"]`, in Newspeak3. -/
  | classBody {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .leftParenthesis, .rule .classHeader, .token .rightParenthesis,
          .token .leftParenthesis, .rule .instanceSide, .token .rightParenthesis,
          .optional [.token .colon, .token .leftParenthesis, .rule .classSide,
            .token .rightParenthesis]] input rest children) :
      Derives .newspeak3 .classBody input rest (.node .classBody 0 children)
  /-- `classBody → "{" classHeader "}" "{" instanceSide "}" [":" "{"
  classSide "}"]`, in NewspeakNext (`r[syntax.next.class-body]`). -/
  | classBodyNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftBrace, .rule .classHeader, .token .rightBrace,
          .token .leftBrace, .rule .instanceSide, .token .rightBrace,
          .optional [.token .colon, .token .leftBrace, .rule .classSide,
            .token .rightBrace]] input rest children) :
      Derives .newspeakNext .classBody input rest (.node .classBody 0 children)
  /-- `classHeader → [slotSection] [expression ("." expression)* ["."]]`. -/
  | classHeader {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.rule .slotSection],
          .optional [.rule .expression, .many [.token .dot, .rule .expression],
            .optional [.token .dot]]] input rest children) :
      Derives dialect .classHeader input rest (.node .classHeader 0 children)
  /-- `instanceSide → (nestedClass | !([accessModifier] "class" name)
  (lazySlot | method))*`: a member that begins `[accessModifier]
  "class" name` is a nested class, the predicate a premise over the
  terminals each other member read (`membersCommitted`). -/
  | instanceSide {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.many [.choice [[.rule .nestedClass], [.choice [[.rule .lazySlot], [.rule .method]]]]]]
        input rest children)
      (committed : membersCommitted children = true) :
      Derives dialect .instanceSide input rest (.node .instanceSide 0 children)
  /-- `nestedClass → classDeclaration`, which begins
  `[accessModifier] "class" name` by its own first tokens. -/
  | nestedClass {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .classDeclaration] input rest children) :
      Derives dialect .nestedClass input rest (.node .nestedClass 0 children)
  /-- `classSide → method*`. -/
  | classSide {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.many [.rule .method]] input rest children) :
      Derives dialect .classSide input rest (.node .classSide 0 children)
  /-- `slotSection → expectedBar expectedBar slotDefinition* expectedBar
  expectedBar`, the simultaneous form in Newspeak3, each `expectedBar` a
  `|` or half of a `||`. -/
  | slotSectionSimultaneous {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .expectedBar, .terminal .expectedBar, .many [.rule .slotDefinition],
          .terminal .expectedBar, .terminal .expectedBar] input rest children) :
      Derives .newspeak3 .slotSection input rest (.node .slotSection 0 children)
  /-- `slotSection → "||" slotDefinition* "||"`, the simultaneous form in
  NewspeakNext, whose delimiters are the token `||`
  (`r[syntax.next.slot-section]`). -/
  | slotSectionSimultaneousNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .doubleBar, .many [.rule .slotDefinition], .token .doubleBar]
        input rest children) :
      Derives .newspeakNext .slotSection input rest (.node .slotSection 0 children)
  /-- `slotSection → expectedBar slotDefinition* expectedBar`, the
  sequential form, `expectedBar` in NewspeakNext the token `|` alone
  (`r[syntax.next.vertical-bar]`);
  that no simultaneous section nests within the limit from where it
  stands is `Valid`'s (`Placed`, decision 39). -/
  | slotSectionSequential {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .expectedBar, .many [.rule .slotDefinition], .terminal .expectedBar]
        input rest children) :
      Derives dialect .slotSection input rest (.node .slotSection 1 children)
  /-- `slotDefinition → accessModifier slotName [("=" | "::=") expression
  "." | "."]`. -/
  | slotDefinitionWithModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .accessModifier, .rule .slotName, .slotInitializer] input rest children) :
      Derives dialect .slotDefinition input rest (.node .slotDefinition 0 children)
  /-- `slotDefinition → !accessModifier slotName [("=" | "::=")
  expression "." | "."]`. -/
  | slotDefinitionWithoutModifier {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .slotName, .slotInitializer]
        input rest children)
      (noModifier : beginsWithAccessModifier input = false) :
      Derives dialect .slotDefinition input rest (.node .slotDefinition 0 children)
  /-- `slotName → name [type]`. -/
  | slotName {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .name, .optional [.rule .type]]
        input rest children) :
      Derives dialect .slotName input rest (.node .slotName 0 children)
  /-- `lazySlot → "lazy" !accessModifier slotName ("=" | "::=")
  expression "."`, where
  `"lazy" [accessModifier]` takes an access modifier after `lazy`
  whenever one stands there. -/
  | lazySlotAlone {dialect : Dialect} {lazyToken : GrammarToken}
      {after rest : List GrammarToken} {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "lazy", .rule .slotName, .choice [[.token .equals], [.token .colonColonEquals]],
          .rule .expression, .token .dot] (lazyToken :: after) rest children)
      (noModifier : beginsWithAccessModifier after = false) :
      Derives dialect .lazySlot (lazyToken :: after) rest (.node .lazySlot 0 children)
  /-- `lazySlot → "lazy" accessModifier slotName ("=" | "::=") expression
  "."`. -/
  | lazySlotLazyFirst {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "lazy", .terminal .accessModifier, .rule .slotName,
          .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression,
          .token .dot] input rest children) :
      Derives dialect .lazySlot input rest (.node .lazySlot 0 children)
  /-- `lazySlot → accessModifier "lazy" slotName ("=" | "::=") expression
  "."`. -/
  | lazySlotModifierFirst {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .accessModifier, .word "lazy", .rule .slotName,
          .choice [[.token .equals], [.token .colonColonEquals]], .rule .expression,
          .token .dot] input rest children) :
      Derives dialect .lazySlot input rest (.node .lazySlot 0 children)
  /-- `method → accessModifier messagePattern "=" "(" codeBody ")"`, in
  Newspeak3. -/
  | methodWithModifier {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .accessModifier, .rule .messagePattern, .token .equals,
          .token .leftParenthesis, .rule .codeBody, .token .rightParenthesis]
        input rest children) :
      Derives .newspeak3 .method input rest (.node .method 0 children)
  /-- `method → !accessModifier messagePattern "=" "(" codeBody ")"`,
  in Newspeak3, where
  `[accessModifier]` takes an access modifier whenever one stands
  first. -/
  | methodWithoutModifier {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.rule .messagePattern, .token .equals, .token .leftParenthesis, .rule .codeBody,
          .token .rightParenthesis] input rest children)
      (noModifier : beginsWithAccessModifier input = false) :
      Derives .newspeak3 .method input rest (.node .method 0 children)
  /-- `method → accessModifier "method" messagePattern "{" codeBody "}"`,
  in NewspeakNext, the contextual word after the access modifier
  (`r[syntax.next.method]`). -/
  | methodWithModifierNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .accessModifier, .word "method", .rule .messagePattern, .token .leftBrace,
          .rule .codeBody, .token .rightBrace] input rest children) :
      Derives .newspeakNext .method input rest (.node .method 0 children)
  /-- `method → !accessModifier "method" messagePattern "{" codeBody
  "}"`, in NewspeakNext, as Newspeak3's. -/
  | methodWithoutModifierNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.word "method", .rule .messagePattern, .token .leftBrace, .rule .codeBody,
          .token .rightBrace]
        input rest children)
      (noModifier : beginsWithAccessModifier input = false) :
      Derives .newspeakNext .method input rest (.node .method 0 children)
  /-- `messagePattern → (keywordPattern | binaryPattern | unaryPattern)
  [returnType] [whereClause]`. -/
  | messagePattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.choice [[.rule .keywordPattern], [.rule .binaryPattern], [.rule .unaryPattern]],
          .optional [.rule .returnType], .optional [.rule .whereClause]] input rest children) :
      Derives dialect .messagePattern input rest (.node .messagePattern 0 children)
  /-- `keywordPattern → genericKeywordPattern`. -/
  | keywordPatternGeneric {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .genericKeywordPattern] input rest children) :
      Derives dialect .keywordPattern input rest (.node .keywordPattern 0 children)
  /-- `keywordPattern → (keyword parameter)+`. -/
  | keywordPatternPlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .keyword, .rule .parameter, .many [.token .keyword, .rule .parameter]]
        input rest children) :
      Derives dialect .keywordPattern input rest (.node .keywordPattern 1 children)
  /-- `binaryPattern → binaryOperator parameter`. -/
  | binaryPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .binaryOperator, .rule .parameter]
        input rest children) :
      Derives dialect .binaryPattern input rest (.node .binaryPattern 0 children)
  /-- `unaryPattern → name [selectorTypeParameters]`. -/
  | unaryPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .name, .optional [.rule .selectorTypeParameters]] input rest children) :
      Derives dialect .unaryPattern input rest (.node .unaryPattern 0 children)
  /-- `parameter → name [type]`. -/
  | parameter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .name, .optional [.rule .type]]
        input rest children) :
      Derives dialect .parameter input rest (.node .parameter 0 children)
  /-- `returnType → "^" type`, in Newspeak3. -/
  | returnType {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3 [.token .caret, .rule .type] input rest children) :
      Derives .newspeak3 .returnType input rest (.node .returnType 0 children)
  /-- `returnType → "->" type`, in NewspeakNext, the binary selector `->`
  the arrow (`r[syntax.next.return-type]`). -/
  | returnTypeNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext [.terminal (.selector "->"), .rule .type] input rest
        children) :
      Derives .newspeakNext .returnType input rest (.node .returnType 0 children)
  /-- `type → "<" typeExpr closingAngle`, a `>` or in Newspeak3 the first
  character of a binary selector that begins with one
  (`r[syntax.closing-angle]`, `r[syntax.next.closing-angle]`). -/
  | type {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .lessThan, .rule .typeExpr, .terminal .closingAngle] input rest children) :
      Derives dialect .type input rest (.node .type 0 children)
  /-- `typeExpr → typeTerm [("|" | ";" | "/") typeExpr]`. -/
  | typeExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .typeTerm, .optional [.typeOperator, .rule .typeExpr]] input rest children) :
      Derives dialect .typeExpr input rest (.node .typeExpr 0 children)
  /-- `typeTerm → typeFactor typePrimary*`. -/
  | typeTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .typeFactor, .many [.rule .typePrimary]]
        input rest children) :
      Derives dialect .typeTerm input rest (.node .typeTerm 0 children)
  /-- `typeFactor → typePrimary`. -/
  | typeFactorPrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .typePrimary] input rest children) :
      Derives dialect .typeFactor input rest (.node .typeFactor 0 children)
  /-- `typeFactor → blockType`. -/
  | typeFactorBlock {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .blockType] input rest children) :
      Derives dialect .typeFactor input rest (.node .typeFactor 1 children)
  /-- `typeFactor → tupleType`. -/
  | typeFactorTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .tupleType] input rest children) :
      Derives dialect .typeFactor input rest (.node .typeFactor 2 children)
  /-- `typeFactor → "(" typeExpr ")"`. -/
  | typeFactorParenthesized {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .leftParenthesis, .rule .typeExpr, .token .rightParenthesis]
        input rest children) :
      Derives dialect .typeFactor input rest (.node .typeFactor 3 children)
  /-- `typePrimary → name [typeArguments]`. -/
  | typePrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .name, .optional [.rule .typeArguments]] input rest children) :
      Derives dialect .typePrimary input rest (.node .typePrimary 0 children)
  /-- `typeArguments → "[" typeExpr ("," typeExpr)* "]"`. -/
  | typeArguments {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .leftBracket, .rule .typeExpr, .many [.comma, .rule .typeExpr],
          .token .rightBracket] input rest children) :
      Derives dialect .typeArguments input rest (.node .typeArguments 0 children)
  /-- `tupleType → "{" [typeExpr ("." typeExpr)*] "}"`, in Newspeak3. -/
  | tupleType {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .leftBrace, .optional [.rule .typeExpr, .many [.token .dot, .rule .typeExpr]],
          .token .rightBrace] input rest children) :
      Derives .newspeak3 .tupleType input rest (.node .tupleType 0 children)
  /-- `tupleType → "[" [typeExpr ("." typeExpr)*] "]"`, in NewspeakNext
  (`r[syntax.next.type]`). -/
  | tupleTypeNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftBracket, .optional [.rule .typeExpr, .many [.token .dot, .rule .typeExpr]],
          .token .rightBracket] input rest children) :
      Derives .newspeakNext .tupleType input rest (.node .tupleType 0 children)
  /-- `blockType → "[" (nonEmptyBlockArgList | [blockReturnType]) "]"`, in
  Newspeak3. -/
  | blockType {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .leftBracket,
          .choice [[.rule .nonEmptyBlockArgList], [.optional [.rule .blockReturnType]]],
          .token .rightBracket] input rest children) :
      Derives .newspeak3 .blockType input rest (.node .blockType 0 children)
  /-- `blockType → "{" (nonEmptyBlockArgList | [blockReturnType]) "}"`, in
  NewspeakNext (`r[syntax.next.type]`). -/
  | blockTypeNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftBrace,
          .choice [[.rule .nonEmptyBlockArgList], [.optional [.rule .blockReturnType]]],
          .token .rightBrace] input rest children) :
      Derives .newspeakNext .blockType input rest (.node .blockType 0 children)
  /-- `nonEmptyBlockArgList → ":" blockArgTypes ["|" blockReturnType]`. -/
  | nonEmptyBlockArgList {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .colon, .rule .blockArgTypes, .optional [.token .bar, .rule .blockReturnType]]
        input rest children) :
      Derives dialect .nonEmptyBlockArgList input rest
        (.node .nonEmptyBlockArgList 0 children)
  /-- `blockArgTypes → keywordTerm blockArgTypes`. -/
  | blockArgTypesKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .keywordTerm, .rule .blockArgTypes]
        input rest children) :
      Derives dialect .blockArgTypes input rest (.node .blockArgTypes 0 children)
  /-- `blockArgTypes → typeTerm [":" blockArgTypes]`. -/
  | blockArgTypesTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .typeTerm, .optional [.token .colon, .rule .blockArgTypes]] input rest children) :
      Derives dialect .blockArgTypes input rest (.node .blockArgTypes 1 children)
  /-- `keywordTerm → keyword`. -/
  | keywordTermKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .keyword] input rest children) :
      Derives dialect .keywordTerm input rest (.node .keywordTerm 0 children)
  /-- `keywordTerm → typeFactor typePrimary* keyword`. -/
  | keywordTermTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .typeFactor, .many [.rule .typePrimary], .token .keyword] input rest children) :
      Derives dialect .keywordTerm input rest (.node .keywordTerm 1 children)
  /-- `blockReturnType → typeExpr`. -/
  | blockReturnType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .typeExpr] input rest children) :
      Derives dialect .blockReturnType input rest (.node .blockReturnType 0 children)
  /-- `classTypeParameters → "<" "[" name ("," name)* "]" closingAngle`,
  Bracha §6's form. -/
  | classTypeParametersAngled {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .lessThan, .token .leftBracket, .terminal .name,
          .many [.comma, .terminal .name], .token .rightBracket, .terminal .closingAngle]
        input rest children) :
      Derives dialect .classTypeParameters input rest
        (.node .classTypeParameters 0 children)
  /-- `classTypeParameters → typeParameterDecl`. -/
  | classTypeParametersBracketed {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .typeParameterDecl] input rest children) :
      Derives dialect .classTypeParameters input rest
        (.node .classTypeParameters 1 children)
  /-- `typeParameterDecl → "[" typeParameter ("," typeParameter)* "]"`. -/
  | typeParameterDecl {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .leftBracket, .rule .typeParameter, .many [.comma, .rule .typeParameter],
          .token .rightBracket] input rest children) :
      Derives dialect .typeParameterDecl input rest (.node .typeParameterDecl 0 children)
  /-- `typeParameter → name ["<:" typeExpr]`, in Newspeak3. -/
  | typeParameter {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .name, .optional [.token .mixinOperator, .rule .typeExpr]]
        input rest children) :
      Derives .newspeak3 .typeParameter input rest (.node .typeParameter 0 children)
  /-- `typeParameter → name ["satisfies" typeExpr]`, in NewspeakNext
  (`r[syntax.next.type-parameters]`). -/
  | typeParameterNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .name, .optional [.word "satisfies", .rule .typeExpr]]
        input rest children) :
      Derives .newspeakNext .typeParameter input rest (.node .typeParameter 0 children)
  /-- `selectorTypeParameters → "[" name ("," name)* "]"`. -/
  | selectorTypeParameters {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .leftBracket, .terminal .name, .many [.comma, .terminal .name],
          .token .rightBracket] input rest children) :
      Derives dialect .selectorTypeParameters input rest
        (.node .selectorTypeParameters 0 children)
  /-- `whereClause → "where" "{" whereClauseEntry ("," whereClauseEntry)*
  "}"`. -/
  | whereClause {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "where", .token .leftBrace, .rule .whereClauseEntry,
          .many [.comma, .rule .whereClauseEntry], .token .rightBrace] input rest children) :
      Derives dialect .whereClause input rest (.node .whereClause 0 children)
  /-- `whereClauseEntry → name "<:" setterBound inferenceExpr`, in
  Newspeak3. -/
  | whereClauseEntrySetterBound {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .name, .token .mixinOperator, .rule .setterBound, .rule .inferenceExpr]
        input rest children) :
      Derives .newspeak3 .whereClauseEntry input rest (.node .whereClauseEntry 0 children)
  /-- `whereClauseEntry → name "satisfies" setterBound inferenceExpr`, in
  NewspeakNext (`r[syntax.next.where-clause]`). -/
  | whereClauseEntrySetterBoundNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .name, .word "satisfies", .rule .setterBound, .rule .inferenceExpr]
        input rest children) :
      Derives .newspeakNext .whereClauseEntry input rest (.node .whereClauseEntry 0 children)
  /-- `whereClauseEntry → name ["<:" typeExpr] ":" ~ ":" inferenceExpr`, in
  Newspeak3. -/
  | whereClauseEntryColons {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .name, .optional [.token .mixinOperator, .rule .typeExpr], .token .colon,
          .touching [.token .colon], .rule .inferenceExpr] input rest children) :
      Derives .newspeak3 .whereClauseEntry input rest (.node .whereClauseEntry 1 children)
  /-- `whereClauseEntry → name ["satisfies" typeExpr] ":" ~ ":"
  inferenceExpr`, in NewspeakNext (`r[syntax.next.where-clause]`). -/
  | whereClauseEntryColonsNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .name, .optional [.word "satisfies", .rule .typeExpr], .token .colon,
          .touching [.token .colon], .rule .inferenceExpr] input rest children) :
      Derives .newspeakNext .whereClauseEntry input rest (.node .whereClauseEntry 1 children)
  /-- `whereClauseEntry → setterKeyword inferenceExpr`. -/
  | whereClauseEntrySetterKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .setterKeyword, .rule .inferenceExpr]
        input rest children) :
      Derives dialect .whereClauseEntry input rest (.node .whereClauseEntry 2 children)
  /-- `setterBound → setterTerm`. -/
  | setterBoundTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .setterTerm] input rest children) :
      Derives dialect .setterBound input rest (.node .setterBound 0 children)
  /-- `setterBound → typeTerm ("|" | ";" | "/") setterBound`. -/
  | setterBoundOperator {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .typeTerm, .typeOperator, .rule .setterBound] input rest children) :
      Derives dialect .setterBound input rest (.node .setterBound 1 children)
  /-- `setterTerm → setterKeyword`. -/
  | setterTermKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .setterKeyword] input rest children) :
      Derives dialect .setterTerm input rest (.node .setterTerm 0 children)
  /-- `setterTerm → typeFactor typePrimary* setterKeyword`. -/
  | setterTermTerm {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .typeFactor, .many [.rule .typePrimary], .token .setterKeyword]
        input rest children) :
      Derives dialect .setterTerm input rest (.node .setterTerm 1 children)
  /-- `inferenceExpr → messageInferenceExpr`. -/
  | inferenceExprMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .messageInferenceExpr] input rest children) :
      Derives dialect .inferenceExpr input rest (.node .inferenceExpr 0 children)
  /-- `inferenceExpr → argInferenceExpr`. -/
  | inferenceExprArgument {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .argInferenceExpr] input rest children) :
      Derives dialect .inferenceExpr input rest (.node .inferenceExpr 1 children)
  /-- `inferenceExpr → receiverTypeInferenceExpr`. -/
  | inferenceExprReceiverType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .receiverTypeInferenceExpr]
        input rest children) :
      Derives dialect .inferenceExpr input rest (.node .inferenceExpr 2 children)
  /-- `inferenceExpr → returnTypeInferenceExpr`. -/
  | inferenceExprReturnType {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .returnTypeInferenceExpr]
        input rest children) :
      Derives dialect .inferenceExpr input rest (.node .inferenceExpr 3 children)
  /-- `argInferenceExpr → "arg" number ["of" "(" inferenceExpr ")"]`. -/
  | argInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "arg", .rule .number,
          .optional [.word "of", .token .leftParenthesis, .rule .inferenceExpr,
            .token .rightParenthesis]] input rest children) :
      Derives dialect .argInferenceExpr input rest (.node .argInferenceExpr 0 children)
  /-- `receiverTypeInferenceExpr → "receiverType"`. -/
  | receiverTypeInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "receiverType"] input rest children) :
      Derives dialect .receiverTypeInferenceExpr input rest
        (.node .receiverTypeInferenceExpr 0 children)
  /-- `returnTypeInferenceExpr → "returnType" "of" "(" inferenceExpr
  ")"`. -/
  | returnTypeInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "returnType", .word "of", .token .leftParenthesis, .rule .inferenceExpr,
          .token .rightParenthesis] input rest children) :
      Derives dialect .returnTypeInferenceExpr input rest
        (.node .returnTypeInferenceExpr 0 children)
  /-- `messageInferenceExpr → messageSelector "message" "of" "("
  inferenceExpr ")"`. -/
  | messageInferenceExpr {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .messageSelector, .word "message", .word "of", .token .leftParenthesis,
          .rule .inferenceExpr, .token .rightParenthesis] input rest children) :
      Derives dialect .messageInferenceExpr input rest
        (.node .messageInferenceExpr 0 children)
  /-- `messageSelector → keyword+`. -/
  | messageSelectorKeywords {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .keyword, .many [.token .keyword]]
        input rest children) :
      Derives dialect .messageSelector input rest (.node .messageSelector 0 children)
  /-- `messageSelector → binaryOperator`. -/
  | messageSelectorBinary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .binaryOperator] input rest children) :
      Derives dialect .messageSelector input rest (.node .messageSelector 1 children)
  /-- `messageSelector → name`. -/
  | messageSelectorUnary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .name] input rest children) :
      Derives dialect .messageSelector input rest (.node .messageSelector 2 children)
  /-- `genericKeyword → name typeArguments ":"`. -/
  | genericKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .name, .rule .typeArguments, .token .colon] input rest children) :
      Derives dialect .genericKeyword input rest (.node .genericKeyword 0 children)
  /-- `genericKeywordMessage → ["<-:"] genericKeyword keywordArgument
  (keyword keywordArgument)*`. -/
  | genericKeywordMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .rule .genericKeyword,
          .rule .keywordArgument, .many [.token .keyword, .rule .keywordArgument]]
        input rest children) :
      Derives dialect .genericKeywordMessage input rest
        (.node .genericKeywordMessage 0 children)
  /-- `genericKeywordPattern → genericKeyword parameter (keyword
  parameter)*`. -/
  | genericKeywordPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .genericKeyword, .rule .parameter, .many [.token .keyword, .rule .parameter]]
        input rest children) :
      Derives dialect .genericKeywordPattern input rest
        (.node .genericKeywordPattern 0 children)
  /-- `keywordArgument → primary unaryMessage* binaryMessage*`. -/
  | keywordArgument {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .primary, .many [.rule .unaryMessage], .many [.rule .binaryMessage]]
        input rest children) :
      Derives dialect .keywordArgument input rest (.node .keywordArgument 0 children)
  /-- `codeBody → [slotSection] statements`. -/
  | codeBody {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.optional [.rule .slotSection], .rule .statements]
        input rest children) :
      Derives dialect .codeBody input rest (.node .codeBody 0 children)
  /-- `statements → "^" expression ["."]`, in Newspeak3. -/
  | statementsReturn {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .caret, .rule .expression, .optional [.token .dot]] input rest children) :
      Derives .newspeak3 .statements input rest (.node .statements 0 children)
  /-- `statements → "return" expression ["."]`, in NewspeakNext
  (`r[syntax.next.return]`). -/
  | statementsReturnNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.word "return", .rule .expression, .optional [.token .dot]] input rest children) :
      Derives .newspeakNext .statements input rest (.node .statements 0 children)
  /-- `statements → expression ["." statements]`. -/
  | statementsExpression {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .expression, .optional [.token .dot, .rule .statements]] input rest children) :
      Derives dialect .statements input rest (.node .statements 1 children)
  /-- `statements → empty`: no statement. -/
  | statementsNone {dialect : Dialect} {input : List GrammarToken} :
      Derives dialect .statements input input (.node .statements 2 .nil)
  /-- `expression → setterKeyword* sendExpression`. -/
  | expression {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.many [.token .setterKeyword], .rule .sendExpression] input rest children) :
      Derives dialect .expression input rest (.node .expression 0 children)
  /-- `sendExpression → keywordMessage`, sent to the implicit receiver
  and never cascaded, in Newspeak3 (`r[syntax.implicit-keyword-send]`). -/
  | sendExpressionImplicit {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3 [.rule .keywordMessage] input rest children) :
      Derives .newspeak3 .sendExpression input rest (.node .sendExpression 0 children)
  /-- `sendExpression → implicitKeywordMessage`, in NewspeakNext, whose
  generic keyword is never `return` (`r[syntax.next.return]`). -/
  | sendExpressionImplicitNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext [.rule .implicitKeywordMessage] input rest children) :
      Derives .newspeakNext .sendExpression input rest (.node .sendExpression 0 children)
  /-- `sendExpression → primary [messages]`. -/
  | sendExpressionPrimary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .primary, .optional [.rule .messages]]
        input rest children) :
      Derives dialect .sendExpression input rest (.node .sendExpression 1 children)
  /-- `messages → unaryMessage+ binaryMessage* [keywordMessage]
  [cascade]`. -/
  | messagesUnary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .unaryMessage, .many [.rule .unaryMessage], .many [.rule .binaryMessage],
          .optional [.rule .keywordMessage], .optional [.rule .cascade]] input rest children) :
      Derives dialect .messages input rest (.node .messages 0 children)
  /-- `messages → binaryMessage+ [keywordMessage] [cascade]`. -/
  | messagesBinary {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .binaryMessage, .many [.rule .binaryMessage], .optional [.rule .keywordMessage],
          .optional [.rule .cascade]] input rest children) :
      Derives dialect .messages input rest (.node .messages 1 children)
  /-- `messages → keywordMessage [cascade]`. -/
  | messagesKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.rule .keywordMessage, .optional [.rule .cascade]] input rest children) :
      Derives dialect .messages input rest (.node .messages 2 children)
  /-- `unaryMessage → ["<-:"] name [typeArguments]`. -/
  | unaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .terminal .name,
          .optional [.rule .typeArguments]] input rest children) :
      Derives dialect .unaryMessage input rest (.node .unaryMessage 0 children)
  /-- `binaryMessage → ["<-:"] binaryOperator primary unaryMessage*`. -/
  | binaryMessage {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .rule .binaryOperator, .rule .primary,
          .many [.rule .unaryMessage]] input rest children) :
      Derives dialect .binaryMessage input rest (.node .binaryMessage 0 children)
  /-- `keywordMessage → genericKeywordMessage`. -/
  | keywordMessageGeneric {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .genericKeywordMessage] input rest children) :
      Derives dialect .keywordMessage input rest (.node .keywordMessage 0 children)
  /-- `keywordMessage → ["<-:"] (keyword primary unaryMessage*
  binaryMessage*)+`. -/
  | keywordMessagePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        ([.optional [.token .eventualSendOperator]] ++ Item.keywordPart ++
          [.many Item.keywordPart]) input rest children) :
      Derives dialect .keywordMessage input rest (.node .keywordMessage 1 children)
  /-- `implicitKeywordMessage → ["<-:"] implicitGenericKeyword
  keywordArgument (keyword keywordArgument)*`: a generic keyword message
  sent to the implicit receiver (`r[syntax.next.return]`). -/
  | implicitKeywordMessageGeneric {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.optional [.token .eventualSendOperator], .rule .implicitGenericKeyword,
          .rule .keywordArgument, .many [.token .keyword, .rule .keywordArgument]]
        input rest children) :
      Derives dialect .implicitKeywordMessage input rest
        (.node .implicitKeywordMessage 0 children)
  /-- `implicitKeywordMessage → ["<-:"] (keyword primary unaryMessage*
  binaryMessage*)+`. -/
  | implicitKeywordMessagePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        ([.optional [.token .eventualSendOperator]] ++ Item.keywordPart ++
          [.many Item.keywordPart]) input rest children) :
      Derives dialect .implicitKeywordMessage input rest
        (.node .implicitKeywordMessage 1 children)
  /-- `implicitGenericKeyword → (name but not "return") typeArguments
  ":"`: with no receiver before it, `return` begins a return and no
  send (`r[syntax.next.return]`). -/
  | implicitGenericKeyword {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal .nameButNotReturn, .rule .typeArguments, .token .colon] input rest
        children) :
      Derives dialect .implicitGenericKeyword input rest
        (.node .implicitGenericKeyword 0 children)
  /-- `binaryOperator → binarySelector`. -/
  | binaryOperatorSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .binarySelector] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 0 children)
  /-- `binaryOperator → "="`. -/
  | binaryOperatorEquals {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .equals] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 1 children)
  /-- `binaryOperator → "<"`. -/
  | binaryOperatorLessThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .lessThan] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 2 children)
  /-- `binaryOperator → ">"`. -/
  | binaryOperatorGreaterThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .greaterThan] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 3 children)
  /-- `binaryOperator → "|"`. -/
  | binaryOperatorBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .bar] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 4 children)
  /-- `binaryOperator → doubleBarSelector`. -/
  | binaryOperatorDoubleBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .doubleBarSelector] input rest children) :
      Derives dialect .binaryOperator input rest (.node .binaryOperator 5 children)
  /-- `doubleBarSelector → "||" (~ specialToken)*`, which takes every
  special token joined after it (`r[syntax.double-bar-selector]`). -/
  | doubleBarSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .doubleBar, .many [.touching [.rule .specialToken]]] input rest children)
      (ends : beginsWithJoinedSpecialToken rest = false) :
      Derives dialect .doubleBarSelector input rest (.node .doubleBarSelector 0 children)
  /-- `specialToken → (binarySelector but not minusSelector)`. -/
  | specialTokenSelector {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .selectorButNotMinus] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 0 children)
  /-- `specialToken → "="`. -/
  | specialTokenEquals {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .equals] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 1 children)
  /-- `specialToken → "<"`. -/
  | specialTokenLessThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .lessThan] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 2 children)
  /-- `specialToken → ">"`. -/
  | specialTokenGreaterThan {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .greaterThan] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 3 children)
  /-- `specialToken → "|"`. -/
  | specialTokenBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .bar] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 4 children)
  /-- `specialToken → "||"`. -/
  | specialTokenDoubleBar {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .doubleBar] input rest children) :
      Derives dialect .specialToken input rest (.node .specialToken 5 children)
  /-- `cascade → (";" (keywordMessage | binaryMessage | unaryMessage))+`. -/
  | cascade {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .semicolon, .cascadeMessage, .many [.token .semicolon, .cascadeMessage]]
        input rest children) :
      Derives dialect .cascade input rest (.node .cascade 0 children)
  /-- `primary → (name but not reservedWord) [typeArguments]`, in
  Newspeak3. -/
  | primaryName {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.terminal .nameButNotReserved, .optional [.rule .typeArguments]] input rest children) :
      Derives .newspeak3 .primary input rest (.node .primary 0 children)
  /-- `primary → !("object" ("{" | "extends")) (name but not
  reservedWord) [typeArguments]`, in NewspeakNext, where `object` before
  a `{` or `extends` begins an object literal and no primary
  (`r[syntax.next.unreserved-word]`). -/
  | primaryNameNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.terminal .nameButNotReservedNext, .optional [.rule .typeArguments]] input rest children)
      (noObjectLiteral : beginsWithObjectLiteral input = false) :
      Derives .newspeakNext .primary input rest (.node .primary 0 children)
  /-- `primary → "self" [typeArguments]`. -/
  | primarySelf {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "self", .optional [.rule .typeArguments]]
        input rest children) :
      Derives dialect .primary input rest (.node .primary 1 children)
  /-- `primary → literal`. -/
  | primaryLiteral {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .literal] input rest children) :
      Derives dialect .primary input rest (.node .primary 2 children)
  /-- `primary → block`. -/
  | primaryBlock {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .block] input rest children) :
      Derives dialect .primary input rest (.node .primary 3 children)
  /-- `primary → "(" expression ")"`. -/
  | primaryParenthesized {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .leftParenthesis, .rule .expression, .token .rightParenthesis]
        input rest children) :
      Derives dialect .primary input rest (.node .primary 4 children)
  /-- `primary → "super" [typeArguments] &messageBegins`: a message's
  first tokens follow, the message left to the messages after the
  primary, as after any primary (`r[syntax.super]`). -/
  | primarySuper {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "super", .optional [.rule .typeArguments]]
        input rest children)
      (begins : beginsWithMessage rest = true) :
      Derives dialect .primary input rest (.node .primary 5 children)
  /-- `primary → outerSend`. -/
  | primaryOuter {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .outerSend] input rest children) :
      Derives dialect .primary input rest (.node .primary 6 children)
  /-- `primary → interpolation`, in NewspeakNext
  (`r[syntax.next.interpolation]`). -/
  | primaryInterpolationNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext [.rule .interpolation] input rest children) :
      Derives .newspeakNext .primary input rest (.node .primary 7 children)
  /-- `literal → number`. -/
  | literalNumber {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .number] input rest children) :
      Derives dialect .literal input rest (.node .literal 0 children)
  /-- `literal → string`. -/
  | literalString {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .string] input rest children) :
      Derives dialect .literal input rest (.node .literal 1 children)
  /-- `literal → symbol`. -/
  | literalSymbol {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .symbol] input rest children) :
      Derives dialect .literal input rest (.node .literal 2 children)
  /-- `literal → tuple`. -/
  | literalTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .tuple] input rest children) :
      Derives dialect .literal input rest (.node .literal 3 children)
  /-- `literal → pattern`. -/
  | literalPattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .pattern] input rest children) :
      Derives dialect .literal input rest (.node .literal 4 children)
  /-- `literal → ("true" | "false" | "nil") [typeArguments]`. -/
  | literalWord {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.choice [[.word "true"], [.word "false"], [.word "nil"]],
          .optional [.rule .typeArguments]] input rest children) :
      Derives dialect .literal input rest (.node .literal 5 children)
  /-- `number → decimalNumber`. -/
  | numberDecimal {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .decimalNumber] input rest children) :
      Derives dialect .number input rest (.node .number 0 children)
  /-- `number → radixNumber`. -/
  | numberRadix {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .radixNumber] input rest children) :
      Derives dialect .number input rest (.node .number 1 children)
  /-- `number → "-" ~ decimalNumber`, a negative number: the sign and the
  digits joined (decision 2, `lex.number.sign`). -/
  | numberNegative {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.terminal (.selector "-"), .touching [.token .decimalNumber]] input rest children) :
      Derives dialect .number input rest (.node .number 2 children)
  /-- `outerSend → "outer" [typeArguments] name [typeArguments]`, the
  receiver the messages after it go to, as after any primary
  (`r[syntax.outer.send]`, `r[syntax.outer.alone]`). -/
  | outerSend {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.word "outer", .optional [.rule .typeArguments], .terminal .name,
          .optional [.rule .typeArguments]] input rest children) :
      Derives dialect .outerSend input rest (.node .outerSend 0 children)
  /-- `tuple → "{" [expression ("." expression)* ["."]] "}"`, in
  Newspeak3. -/
  | tuple {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .leftBrace,
          .optional [.rule .expression, .many [.token .dot, .rule .expression],
            .optional [.token .dot]], .token .rightBrace] input rest children) :
      Derives .newspeak3 .tuple input rest (.node .tuple 0 children)
  /-- `tuple → "[" [expression ("." expression)* ["."]] "]"`, in
  NewspeakNext (`r[syntax.next.tuple]`). -/
  | tupleNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftBracket,
          .optional [.rule .expression, .many [.token .dot, .rule .expression],
            .optional [.token .dot]], .token .rightBracket] input rest children) :
      Derives .newspeakNext .tuple input rest (.node .tuple 0 children)
  /-- `block → "[" [(":" parameter)+ expectedBar] codeBody "]"`, in
  Newspeak3, the `expectedBar` a `|` or half of a `||`
  (`r[syntax.vertical-bar]`). -/
  | block {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.token .leftBracket,
          .optional [.token .colon, .rule .parameter, .many [.token .colon, .rule .parameter],
            .terminal .expectedBar], .rule .codeBody, .token .rightBracket] input rest children) :
      Derives .newspeak3 .block input rest (.node .block 0 children)
  /-- `block → "{" [(":" parameter)+ expectedBar] codeBody "}"`, in
  NewspeakNext (`r[syntax.next.block]`). -/
  | blockNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftBrace,
          .optional [.token .colon, .rule .parameter, .many [.token .colon, .rule .parameter],
            .terminal .expectedBar], .rule .codeBody, .token .rightBrace] input rest children) :
      Derives .newspeakNext .block input rest (.node .block 0 children)
  /-- `pattern → "<" ("_" | patternLiteral | (keyword [patternValue])+)
  closingAngle`, a `>` or in Newspeak3 the first character of a binary
  selector that begins with one. -/
  | pattern {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .lessThan,
          .choice [[.word "_"], [.rule .patternLiteral],
            [.token .keyword, .optional [.rule .patternValue],
              .many [.token .keyword, .optional [.rule .patternValue]]]],
          .terminal .closingAngle] input rest children) :
      Derives dialect .pattern input rest (.node .pattern 0 children)
  /-- `patternLiteral → number`. -/
  | patternLiteralNumber {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .number] input rest children) :
      Derives dialect .patternLiteral input rest (.node .patternLiteral 0 children)
  /-- `patternLiteral → symbol`. -/
  | patternLiteralSymbol {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.token .symbol] input rest children) :
      Derives dialect .patternLiteral input rest (.node .patternLiteral 1 children)
  /-- `patternLiteral → string`. -/
  | patternLiteralString {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal .string] input rest children) :
      Derives dialect .patternLiteral input rest (.node .patternLiteral 2 children)
  /-- `patternLiteral → tuple`. -/
  | patternLiteralTuple {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .tuple] input rest children) :
      Derives dialect .patternLiteral input rest (.node .patternLiteral 3 children)
  /-- `patternValue → "_"`. -/
  | patternValueWildcard {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.word "_"] input rest children) :
      Derives dialect .patternValue input rest (.node .patternValue 0 children)
  /-- `patternValue → patternLiteral`. -/
  | patternValueLiteral {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .patternLiteral] input rest children) :
      Derives dialect .patternValue input rest (.node .patternValue 1 children)
  /-- `patternValue → "?" name`. -/
  | patternValueBinding {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.terminal (.selector "?"), .terminal .name]
        input rest children) :
      Derives dialect .patternValue input rest (.node .patternValue 2 children)
  /-- `patternValue → pattern`. -/
  | patternValueNested {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .pattern] input rest children) :
      Derives dialect .patternValue input rest (.node .patternValue 3 children)
  /-- `objectLiteral → [identifier [keywordMsg]] classBody`, Bracha
  §5.1.10's production, which no other production reaches; a gap
  (`r[syntax.gap.object-literal]`), in Newspeak3. -/
  | objectLiteral {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeak3
        [.optional [.terminal .name, .optional [.rule .keywordMessage]], .rule .classBody]
        input rest children) :
      Derives .newspeak3 .objectLiteral input rest (.node .objectLiteral 0 children)
  /-- `objectLiteral → "object" ["extends" receiverClause ("with"
  receiverClause)*] classBody`, in NewspeakNext, which no other
  production reaches either: a primary refuses `object` where one begins
  (`r[syntax.next.object-literal]`, `r[syntax.gap.object-literal]`). -/
  | objectLiteralNext {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.word "object",
          .optional [.word "extends", .rule .receiverClause,
            .many [.word "with", .rule .receiverClause]],
          .rule .classBody]
        input rest children) :
      Derives .newspeakNext .objectLiteral input rest (.node .objectLiteral 0 children)
  /-- `receiverClause → inheritanceClause`: a NewspeakNext superclass
  clause or mixin application, whose receiver is an inheritance clause's,
  reached from NewspeakNext's productions alone. -/
  | receiverClausePlain {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect [.rule .inheritanceClause] input rest children) :
      Derives dialect .receiverClause input rest (.node .receiverClause 0 children)
  /-- `receiverClause → "(" expression ")" name [typeArguments]
  [message]`, in NewspeakNext: the name sent to what the expression
  answers (`r[syntax.next.inheritance-clause.parenthesized]`). -/
  | receiverClauseParenthesized {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems .newspeakNext
        [.token .leftParenthesis, .rule .expression, .token .rightParenthesis, .terminal .name,
          .optional [.rule .typeArguments], .optional [.rule .message]] input rest children) :
      Derives .newspeakNext .receiverClause input rest (.node .receiverClause 1 children)
  /-- `interpolation → stringHead expression (stringMiddle expression)*
  stringTail`: an interpolated string's head, middles and tail and the
  expressions between them (`r[syntax.next.interpolation]`), reached
  from NewspeakNext's primary alone. -/
  | interpolation {dialect : Dialect} {input rest : List GrammarToken}
      {children : DerivationForest}
      (items : DerivesItems dialect
        [.token .stringHead, .rule .expression,
          .many [.token .stringMiddle, .rule .expression], .token .stringTail]
        input rest children) :
      Derives dialect .interpolation input rest (.node .interpolation 0 children)

/-- `DerivesItems dialect items input rest children`: the parts
`items` derive the tokens of `input` before `rest`, as `children`, as a
context-free grammar reads them -- an optional part present or absent,
a repetition any number of times, any alternative of a choice --, a
joined part only where its first token touches the one before it, and
a lookahead only where its nonterminal derives, reading nothing. -/
-- spec: syntax.peg
-- spec: syntax.whitespace-free
inductive DerivesItems :
    Dialect → List Item → List GrammarToken → List GrammarToken → DerivationForest → Prop where
  | done {dialect : Dialect} {input : List GrammarToken} :
      DerivesItems dialect [] input input .nil
  | terminal {dialect : Dialect} {terminal : Terminal} {items : List Item}
      {input after rest : List GrammarToken} {token : GrammarToken}
      {children : DerivationForest}
      (matched : Matches dialect terminal input after token)
      (later : DerivesItems dialect items after rest children) :
      DerivesItems dialect (.terminal terminal :: items) input rest
        (.cons (.leaf token) children)
  | symbol {dialect : Dialect} {nonterminal : Nonterminal} {items : List Item}
      {input after rest : List GrammarToken} {tree : DerivationTree}
      {children : DerivationForest}
      (derives : Derives dialect nonterminal input after tree)
      (later : DerivesItems dialect items after rest children) :
      DerivesItems dialect (.symbol nonterminal :: items) input rest (.cons tree children)
  | optionalPresent {dialect : Dialect} {inner items : List Item}
      {input after rest : List GrammarToken} {innerChildren children : DerivationForest}
      (present : DerivesItems dialect inner input after innerChildren)
      (later : DerivesItems dialect items after rest children) :
      DerivesItems dialect (.optional inner :: items) input rest
        (innerChildren.append children)
  | optionalAbsent {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (later : DerivesItems dialect items input rest children) :
      DerivesItems dialect (.optional inner :: items) input rest children
  | manyMore {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (again : DerivesItems dialect (inner ++ .many inner :: items) input rest children) :
      DerivesItems dialect (.many inner :: items) input rest children
  | manyDone {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (later : DerivesItems dialect items input rest children) :
      DerivesItems dialect (.many inner :: items) input rest children
  | choiceFirst {dialect : Dialect} {first : List Item} {others : List (List Item)}
      {items : List Item} {input rest : List GrammarToken} {children : DerivationForest}
      (chosen : DerivesItems dialect (first ++ items) input rest children) :
      DerivesItems dialect (.choice (first :: others) :: items) input rest children
  | choiceLater {dialect : Dialect} {first : List Item} {others : List (List Item)}
      {items : List Item} {input rest : List GrammarToken} {children : DerivationForest}
      (chosen : DerivesItems dialect (.choice others :: items) input rest children) :
      DerivesItems dialect (.choice (first :: others) :: items) input rest children
  | touching {dialect : Dialect} {inner items : List Item}
      {input rest : List GrammarToken} {children : DerivationForest}
      (joined : beginsJoined input = true)
      (later : DerivesItems dialect (inner ++ items) input rest children) :
      DerivesItems dialect (.touching inner :: items) input rest children

end

/-! ## The weight of an input -/

/-- A terminal's weight: the square of its byte width, and one, so that
reading any terminal lowers the input's weight, and a split, whose
pieces after the first cover the token's other bytes, each at least one,
lowers it too. -/
def tokenWeight (token : GrammarToken) : Nat :=
  (token.stop - token.start) * (token.stop - token.start) + 1

/-- The weight of a list of terminals: the measure of the levels of
readings a placement consults (`readingsBelow`) and of the reference
parser's termination (`Peg.lean`). -/
def inputWeight : List GrammarToken → Nat
  | [] => 0
  | token :: rest => tokenWeight token + inputWeight rest

end FormalModel.Grammar
