import Lean.Data.Json
import FormalModel.Grammar.Alphabet

/-!
# The abstract syntax

What the grammar's derivation trees mean, without layout
(`docs/design/formal-model.md`, decision 6): declarations, sends,
cascades, literals, blocks, patterns and types, in the shape of
`ns-syntax`'s AST (`crates/ns-syntax/src/ast.rs`) with everything left
out that only says how the source was laid out -- spans, comments,
delimiters, parentheses, the order of `lazy` and an access modifier, how
a `::` or a block type's `:` was spelled. The spellings of names and
literals stay (decision 21). The differential tests compare the two
parsers on it: `ns-next-analyzer dump-syntax` projects `ns-syntax`'s AST
onto it as JSON, and `FromJson` reads that back; the JSON's shape is
`docs/design/formal-model.md`'s "The abstract syntax as JSON".

A chain of messages, `a b c + d …`, is one send with its messages in a
list, as every chain length is valid and so no depth bounds it: the
abstract syntax, its JSON and every walk over them are as deep as the
source's nesting, which the nesting limit bounds, never as deep as a
chain is long (`r[syntax.nesting-limit]`).

Here too stands what a refusal names: the rule of the book
(`RefusalRule`); the dialect a language id selects is `Dialect.lean`'s.
-/

namespace FormalModel.Grammar

open Lean (Json ToJson FromJson)

/-! ## The rules a refusal names -/

/-- The rules of the book's grammar a refusal is named by, one
constructor each: every label the grammar throws, the two start
symbols' rules, under which a refusal no label names stands, and the
rules of the side conditions on the derived tree (decision 36). -/
-- spec: syntax.peg
inductive RefusalRule where
  | compilationUnit
  | codeBody
  | languageIdUnknown
  | moduleClassAccess
  | reservedWord
  | nestingLimit
  | literalNumber
  | classDeclaration
  | inheritanceClause
  | mixinApplication
  | classBody
  | classHeader
  | instanceSide
  | classSide
  | slotSection
  | slotDefinition
  | lazySlot
  | method
  | messagePattern
  | type
  | typeParameters
  | whereClause
  | statements
  | expression
  | eventualSend
  | implicitKeywordSend
  | cascade
  | primary
  | super
  | outerSend
  | tuple
  | block
  | pattern
  | gapObjectLiteral
  | gapChain
  | gapClassExpression
  | nextClassBody
  | nextMethod
  | nextTuple
  | nextBlock
  | nextClassDeclaration
  | nextInheritanceClause
  | nextMixinApplication
  | nextType
  | nextTypeParameters
  | nextWhereClause
  | nextClosingAngle
  | nextSlotSection
  | nextInterpolation
  | nextInheritanceClauseParenthesized
  | nextReturn
  | nextReturnType
  deriving DecidableEq, Repr

/-- The book's identifier of a refusal's rule, the name `ns-syntax`
reports a parser diagnostic under. -/
-- spec: syntax.peg
-- spec: syntax.compilation-unit
-- spec: syntax.code-body
-- spec: syntax.language-id.unknown
-- spec: syntax.module-class-access
-- spec: syntax.reserved-word
-- spec: syntax.nesting-limit
-- spec: syntax.literal.number
-- spec: syntax.class-declaration
-- spec: syntax.inheritance-clause
-- spec: syntax.mixin-application
-- spec: syntax.class-body
-- spec: syntax.class-header
-- spec: syntax.instance-side
-- spec: syntax.class-side
-- spec: syntax.slot-section
-- spec: syntax.slot-definition
-- spec: syntax.lazy-slot
-- spec: syntax.method
-- spec: syntax.message-pattern
-- spec: syntax.type
-- spec: syntax.type-parameters
-- spec: syntax.where-clause
-- spec: syntax.statements
-- spec: syntax.expression
-- spec: syntax.eventual-send
-- spec: syntax.implicit-keyword-send
-- spec: syntax.cascade
-- spec: syntax.primary
-- spec: syntax.super
-- spec: syntax.outer.send
-- spec: syntax.tuple
-- spec: syntax.block
-- spec: syntax.pattern
-- spec: syntax.gap.object-literal
-- spec: syntax.gap.chain
-- spec: syntax.gap.class-expression
-- spec: syntax.next.class-body
-- spec: syntax.next.method
-- spec: syntax.next.tuple
-- spec: syntax.next.block
-- spec: syntax.next.class-declaration
-- spec: syntax.next.inheritance-clause
-- spec: syntax.next.mixin-application
-- spec: syntax.next.type
-- spec: syntax.next.type-parameters
-- spec: syntax.next.where-clause
-- spec: syntax.next.closing-angle
-- spec: syntax.next.slot-section
-- spec: syntax.next.interpolation
-- spec: syntax.next.inheritance-clause.parenthesized
-- spec: syntax.next.return
-- spec: syntax.next.return-type
def RefusalRule.identifier : RefusalRule → String
  | .compilationUnit => "syntax.compilation-unit"
  | .codeBody => "syntax.code-body"
  | .languageIdUnknown => "syntax.language-id.unknown"
  | .moduleClassAccess => "syntax.module-class-access"
  | .reservedWord => "syntax.reserved-word"
  | .nestingLimit => "syntax.nesting-limit"
  | .literalNumber => "syntax.literal.number"
  | .classDeclaration => "syntax.class-declaration"
  | .inheritanceClause => "syntax.inheritance-clause"
  | .mixinApplication => "syntax.mixin-application"
  | .classBody => "syntax.class-body"
  | .classHeader => "syntax.class-header"
  | .instanceSide => "syntax.instance-side"
  | .classSide => "syntax.class-side"
  | .slotSection => "syntax.slot-section"
  | .slotDefinition => "syntax.slot-definition"
  | .lazySlot => "syntax.lazy-slot"
  | .method => "syntax.method"
  | .messagePattern => "syntax.message-pattern"
  | .type => "syntax.type"
  | .typeParameters => "syntax.type-parameters"
  | .whereClause => "syntax.where-clause"
  | .statements => "syntax.statements"
  | .expression => "syntax.expression"
  | .eventualSend => "syntax.eventual-send"
  | .implicitKeywordSend => "syntax.implicit-keyword-send"
  | .cascade => "syntax.cascade"
  | .primary => "syntax.primary"
  | .super => "syntax.super"
  | .outerSend => "syntax.outer.send"
  | .tuple => "syntax.tuple"
  | .block => "syntax.block"
  | .pattern => "syntax.pattern"
  | .gapObjectLiteral => "syntax.gap.object-literal"
  | .gapChain => "syntax.gap.chain"
  | .gapClassExpression => "syntax.gap.class-expression"
  | .nextClassBody => "syntax.next.class-body"
  | .nextMethod => "syntax.next.method"
  | .nextTuple => "syntax.next.tuple"
  | .nextBlock => "syntax.next.block"
  | .nextClassDeclaration => "syntax.next.class-declaration"
  | .nextInheritanceClause => "syntax.next.inheritance-clause"
  | .nextMixinApplication => "syntax.next.mixin-application"
  | .nextType => "syntax.next.type"
  | .nextTypeParameters => "syntax.next.type-parameters"
  | .nextWhereClause => "syntax.next.where-clause"
  | .nextClosingAngle => "syntax.next.closing-angle"
  | .nextSlotSection => "syntax.next.slot-section"
  | .nextInterpolation => "syntax.next.interpolation"
  | .nextInheritanceClauseParenthesized => "syntax.next.inheritance-clause.parenthesized"
  | .nextReturn => "syntax.next.return"
  | .nextReturnType => "syntax.next.return-type"

/-- Every rule, in the order of the constructors. -/
def RefusalRule.all : List RefusalRule :=
  [.compilationUnit, .codeBody, .languageIdUnknown, .moduleClassAccess, .reservedWord,
    .nestingLimit, .literalNumber, .classDeclaration, .inheritanceClause, .mixinApplication,
    .classBody, .classHeader, .instanceSide, .classSide, .slotSection, .slotDefinition,
    .lazySlot, .method, .messagePattern, .type, .typeParameters, .whereClause, .statements,
    .expression, .eventualSend, .implicitKeywordSend, .cascade, .primary, .super, .outerSend,
    .tuple, .block, .pattern, .gapObjectLiteral, .gapChain, .gapClassExpression,
    .nextClassBody, .nextMethod, .nextTuple, .nextBlock, .nextClassDeclaration,
    .nextInheritanceClause, .nextMixinApplication, .nextType, .nextTypeParameters,
    .nextWhereClause, .nextClosingAngle, .nextSlotSection, .nextInterpolation,
    .nextInheritanceClauseParenthesized, .nextReturn, .nextReturnType]

/-- The rule an identifier names, none for one that names no rule: how
the differential run reads `ns-syntax`'s refusal. -/
def RefusalRule.ofIdentifier (identifier : String) : Option RefusalRule :=
  RefusalRule.all.find? (·.identifier == identifier)

theorem RefusalRule.mem_all (rule : RefusalRule) : rule ∈ RefusalRule.all := by
  cases rule <;> decide

/-- An identifier read back names the rule it came from. -/
theorem RefusalRule.ofIdentifier_identifier (rule : RefusalRule) :
    RefusalRule.ofIdentifier rule.identifier = some rule := by
  cases rule <;> decide

/-- No two rules share an identifier, so a refusal's identifier names
its rule. -/
-- spec: syntax.peg
theorem RefusalRule.identifier_injective {rule other : RefusalRule}
    (same : rule.identifier = other.identifier) : rule = other := by
  have read := RefusalRule.ofIdentifier_identifier rule
  rw [same, RefusalRule.ofIdentifier_identifier] at read
  exact (Option.some.inj read).symm

/-- A text refused: the book's rule that refuses it. Its position is not
compared, since a PEG and a recovering parser may report one error at
different tokens, both right (decision 7). -/
-- spec: syntax.peg
structure Refusal where
  rule : RefusalRule
  deriving DecidableEq, Repr

/-! ## The leaves -/

-- spec: syntax.access-modifier
inductive AccessModifier where
  | publicAccess
  | protectedAccess
  | privateAccess
  deriving DecidableEq, Repr

/-- How a slot is declared (`r[syntax.slot-definition]`). -/
-- spec: syntax.slot-definition
inductive SlotMutability where
  /-- `name = expression.` -/
  | immutable
  /-- `name ::= expression.` -/
  | mutableInitialized
  /-- `name.` -/
  | mutableBare
  deriving DecidableEq, Repr

/-- The operator of a combined type expression (`r[syntax.type]`). -/
-- spec: syntax.type
inductive TypeOperator where
  /-- `|` -/
  | bar
  /-- `;` -/
  | semicolon
  /-- `/` -/
  | slash
  deriving DecidableEq, Repr

/-- The two forms of a class's type parameters, and a selector's
(`r[syntax.type-parameters]`). -/
-- spec: syntax.type-parameters
inductive TypeParameterForm where
  /-- The canonical grammar's `[E <: Bound, …]`, and a selector's `[R]`. -/
  | bracketed
  /-- Bracha §6's `<[K, V]>`, names only. -/
  | angled
  deriving DecidableEq, Repr

/-- A message's selector, spelled as written: a unary selector, a binary
one -- a `||` joined with the special characters after it among them
(`r[syntax.double-bar-selector]`) --, or a keyword selector with every
colon, `at:put:`. -/
-- spec: syntax.binary-operator
-- spec: syntax.double-bar-selector
inductive Selector where
  | unary (name : String)
  | binary (name : String)
  | keyword (name : String)
  deriving DecidableEq, Repr

/-! ## Types -/

mutual

/-- A type expression of the canonical type grammar (`r[syntax.type]`);
a type annotation, `<…>`, is its type expression alone. -/
-- spec: syntax.type
inductive TypeExpression where
  /-- `typePrimary`: a name and its type arguments. -/
  | primary (primary : TypePrimary)
  /-- `typeTerm` with at least one primary after its factor, each
  applied to what stands before it: `JS Array[String]`. -/
  | term (factor : TypeExpression) (operators : List TypePrimary)
  /-- `typeExpr` with at least one operator, its operands one more than
  its operators: `A | B ; C`, which the grammar groups to the right. -/
  | combined (operands : List TypeExpression) (operators : List TypeOperator)
  /-- `blockType`: `[:A :B | R]`, `[R]`, `[]`. -/
  | block (parameters : List TypeExpression) (result : Option TypeExpression)
  /-- `tupleType`: `{A. B}`, `{}`. -/
  | tuple (elements : List TypeExpression)
  /-- `"(" typeExpr ")"`. -/
  | parenthesized (expression : TypeExpression)

/-- `typePrimary`: a name -- a reserved word among them -- and its type
arguments, `[`, type expressions and `]`. -/
-- spec: syntax.type
structure TypePrimary where
  name : String
  arguments : Option (List TypeExpression)

end

/-- A type parameter's name and its bound after `<:`. -/
-- spec: syntax.type-parameters
structure TypeParameter where
  name : String
  bound : Option TypeExpression

/-- A class's or a unary selector's type parameters
(`r[syntax.type-parameters]`). -/
-- spec: syntax.type-parameters
structure TypeParameters where
  form : TypeParameterForm
  parameters : List TypeParameter

/-- A where clause's inference expression (`r[syntax.where-clause]`). -/
-- spec: syntax.where-clause
inductive InferenceExpression where
  /-- `selector message of (inference)`. -/
  | message (selector : Selector) (argument : InferenceExpression)
  /-- `arg n`, the number as written, optionally `of (inference)`. -/
  | argument (index : String) (argument : Option InferenceExpression)
  /-- `receiverType`. -/
  | receiverType
  /-- `returnType of (inference)`. -/
  | returnType (argument : InferenceExpression)

/-- A where clause's entry: a name, an optional bound and an inference
expression -- however its `::` was spelled, a setter keyword's or two
`:` (`r[syntax.where-clause]`). -/
-- spec: syntax.where-clause
structure WhereEntry where
  name : String
  bound : Option TypeExpression
  inference : InferenceExpression

/-- `where { … }` after a message pattern and its return type
(`r[syntax.where-clause]`). -/
-- spec: syntax.where-clause
structure WhereClause where
  entries : List WhereEntry

/-! ## Message patterns -/

/-- A parameter of a message pattern or a block and its type. -/
-- spec: syntax.message-pattern
-- spec: syntax.block
structure Parameter where
  name : String
  type : Option TypeExpression

/-- One keyword of a keyword pattern, without its colon, and its
parameter. -/
-- spec: syntax.message-pattern
structure KeywordPart where
  keyword : String
  parameter : Parameter

/-- A message pattern (`r[syntax.message-pattern]`): its return type and
where clause stand beside it in the method or the class declaration, as
`ns-syntax` keeps them. -/
-- spec: syntax.message-pattern
-- spec: syntax.generic-keyword
inductive MessagePattern where
  /-- A unary selector and its type parameters, `echo[R]`. -/
  | unary (selector : String) (typeParameters : Option TypeParameters)
  | binary (selector : String) (parameter : Parameter)
  /-- One or more keywords, the first one's type arguments
  (`r[syntax.generic-keyword]`). -/
  | keyword (parts : List KeywordPart) (typeArguments : Option (List TypeExpression))

/-! ## Expressions and code bodies -/

/-- A literal other than a tuple and a pattern, each spelled as written
(`r[syntax.literal]`) and with its value
(`r[semantics.literal.integer]`, `r[semantics.literal.float]`,
`r[semantics.literal.string]`, `r[semantics.literal.symbol]`). -/
-- spec: syntax.literal
-- spec: syntax.literal.number
-- spec: syntax.self
-- spec: semantics.literal.integer
-- spec: semantics.literal.float
-- spec: semantics.literal.string
-- spec: semantics.literal.symbol
inductive Literal where
  /-- A number with neither a fraction nor an exponent, its sign
  included, `-4`, and the integer it denotes. -/
  | integer (text : String) (value : Int)
  /-- A number with a fraction or an exponent, and the bits of the
  binary64 number it denotes (`Abstract.lean`'s `nearestBinary64`). -/
  | float (text : String) (bits : Nat)
  /-- A string, its quotes included, `'it''s'`, and the text it holds,
  `it's`. -/
  | string (text : String) (value : String)
  /-- A symbol, its `#` included, `#at:put:`, and the symbol's text,
  `at:put:`. -/
  | symbol (text : String) (value : String)
  /-- `true` or `false` and its type arguments. -/
  | boolean (value : Bool) (typeArguments : Option (List TypeExpression))
  /-- `nil` and its type arguments. -/
  | nil (typeArguments : Option (List TypeExpression))

mutual

/-- An expression (`r[syntax.expression]`, `r[syntax.primary]`):
parentheses change grouping and nothing else, so they are not kept. -/
-- spec: syntax.expression
-- spec: syntax.primary
-- spec: syntax.self
-- spec: syntax.super
-- spec: syntax.outer.send
-- spec: syntax.outer.alone
-- spec: syntax.precedence
-- spec: syntax.cascade
-- spec: syntax.implicit-keyword-send
inductive Expression where
  /-- A name read, a reserved word never, and its type arguments. -/
  | name (name : String) (typeArguments : Option (List TypeExpression))
  | self (typeArguments : Option (List TypeExpression))
  /-- `super` and its type arguments: only ever a send's receiver. -/
  | super (typeArguments : Option (List TypeExpression))
  /-- `outer`, its type arguments, the enclosing class's name and that
  name's type arguments: `outer Bank` alone, or a send's receiver. -/
  | outer (typeArguments : Option (List TypeExpression)) (name : String)
      (nameTypeArguments : Option (List TypeExpression))
  | literal (literal : Literal)
  /-- `{ a. b. c }`. -/
  | tuple (elements : List Expression)
  | pattern (pattern : Pattern)
  | block (parameters : List Parameter) (body : CodeBody)
  /-- A chain of messages sent one after another, each to what the one
  before answered, the first to `receiver`, or to the implicit receiver
  where `receiver` is none (`r[syntax.implicit-keyword-send]`); never
  empty, and the receiver no send. -/
  | send (receiver : Option Expression) (messages : List MessageSend)
  /-- `receiver first; rest…`: `receiver` the receiver of the first
  message, a chain of sends itself, none for the implicit receiver. -/
  | cascade (receiver : Option Expression) (first : MessageSend) (rest : List MessageSend)
  /-- `name:: value`, a setter send at an expression's head. -/
  | assignment (target : String) (value : Expression)
  /-- NewspeakNext's interpolated string: its texts and its expressions
  in source order, a text first and last and one between every two
  expressions (`r[syntax.next.interpolation]`). -/
  | interpolation (parts : List InterpolationPart)

/-- A part of an interpolated string: a text, its head's, a middle's or
its tail's token as written and the text it holds, or an interpolated
expression (`r[syntax.next.interpolation]`). -/
-- spec: syntax.next.interpolation
inductive InterpolationPart where
  | text (text : String) (value : String)
  | expression (expression : Expression)

/-- A message (`r[syntax.precedence]`): its selector, its arguments,
whether it is sent with `<-:` (`r[syntax.eventual-send]`), and the type
arguments after a unary selector or a generic first keyword. -/
-- spec: syntax.precedence
-- spec: syntax.eventual-send
-- spec: syntax.generic-keyword
structure MessageSend where
  selector : Selector
  arguments : List Expression
  eventual : Bool
  typeArguments : Option (List TypeExpression)

/-- A pattern literal's pattern (`r[syntax.pattern]`). -/
-- spec: syntax.pattern
inductive Pattern where
  /-- `_`. -/
  | wildcard
  | literal (literal : PatternLiteral)
  /-- One or more keywords, each with an optional value. -/
  | keywords (keywords : List PatternKeyword)

/-- A keyword of a keyword pattern, its colon included, `x:`, and its
value, left out before `>` and the next keyword. -/
-- spec: syntax.pattern
structure PatternKeyword where
  keyword : String
  value : Option PatternValue

/-- A keyword's value in a pattern. -/
-- spec: syntax.pattern
inductive PatternValue where
  /-- `_`. -/
  | wildcard
  | literal (literal : PatternLiteral)
  /-- `?` and a name. -/
  | binding (name : String)
  | nested (pattern : Pattern)

/-- A pattern's literal: a number, a string or a symbol spelled as
written and with its value, as `Literal`'s, or a tuple. -/
-- spec: syntax.pattern
inductive PatternLiteral where
  | integer (text : String) (value : Int)
  | float (text : String) (bits : Nat)
  | string (text : String) (value : String)
  | symbol (text : String) (value : String)
  | tuple (elements : List Expression)

/-- A slot (`r[syntax.slot-definition]`, `r[syntax.lazy-slot]`): a
header's slot, a temporary or a lazy slot, which says whether it stands
in a simultaneous section (`r[syntax.slot-section]`) or is lazy. -/
-- spec: syntax.slot-definition
-- spec: syntax.slot-section
-- spec: syntax.lazy-slot
structure Slot where
  access : Option AccessModifier
  name : String
  type : Option TypeExpression
  mutability : SlotMutability
  initializer : Option Expression
  lazy : Bool
  simultaneous : Bool

/-- A code body (`r[syntax.code-body]`): its temporaries and its
statements. -/
-- spec: syntax.code-body
structure CodeBody where
  temporaries : List Slot
  statements : List Statement

/-- A statement (`r[syntax.statements]`). -/
-- spec: syntax.statements
inductive Statement where
  | expression (expression : Expression)
  /-- `^ expression`. -/
  | returnExpression (expression : Expression)

end

/-! ## Declarations -/

/-- The prefix of an inheritance clause (`r[syntax.inheritance-clause]`),
NewspeakNext's parenthesized receiver among them, the expression whose
value the clause's name is sent to
(`r[syntax.next.inheritance-clause.parenthesized]`). -/
-- spec: syntax.inheritance-clause
-- spec: syntax.next.inheritance-clause.parenthesized
inductive InheritancePrefix where
  | selfPrefix
  | superPrefix
  /-- `outer` and the name of an enclosing class. -/
  | outerPrefix (name : String)
  /-- `(expression)` before the name. -/
  | parenthesized (expression : Expression)

/-- A method (`r[syntax.method]`). -/
-- spec: syntax.method
structure Method where
  access : Option AccessModifier
  pattern : MessagePattern
  returnType : Option TypeExpression
  whereClause : Option WhereClause
  body : CodeBody

/-- A superclass clause or a mixin application's clause
(`r[syntax.inheritance-clause]`), the messages to the class it names in
the order written. -/
-- spec: syntax.inheritance-clause
-- spec: syntax.mixin-application
structure InheritanceClause where
  inheritancePrefix : Option InheritancePrefix
  receiver : String
  receiverTypeArguments : Option (List TypeExpression)
  messages : List MessageSend

mutual

/-- A class declaration (`r[syntax.class-declaration]`): its factory is
none in the reading without a message pattern, which has the factory
`new`; a mixin application ended by `.` has an empty instance side. -/
-- spec: syntax.class-declaration
-- spec: syntax.mixin-application
-- spec: syntax.class-body
structure ClassDeclaration where
  access : Option AccessModifier
  name : String
  typeParameters : Option TypeParameters
  factory : Option MessagePattern
  factoryReturnType : Option TypeExpression
  factoryWhereClause : Option WhereClause
  superclass : Option InheritanceClause
  mixinApplications : List InheritanceClause
  instanceSide : ClassBody
  classSide : Option ClassBody

/-- One side of a class (`r[syntax.class-header]`,
`r[syntax.instance-side]`, `r[syntax.class-side]`): the instance side's
header slots and initializer expressions, and the side's members. -/
-- spec: syntax.class-header
-- spec: syntax.instance-side
-- spec: syntax.class-side
structure ClassBody where
  headerSlots : List Slot
  initializerExpressions : List Expression
  members : List Member

/-- A member of one side of a class, in source order. -/
-- spec: syntax.instance-side
inductive Member where
  | nestedClass (declaration : ClassDeclaration)
  | lazySlot (slot : Slot)
  | method (method : Method)

end

/-- A module (`r[syntax.compilation-unit]`): its language id, the
dialect it selects, its category spelled as written, and its class. -/
-- spec: syntax.compilation-unit
-- spec: syntax.language-id
structure Module where
  languageId : Option String
  dialect : Dialect
  category : Option String
  rootClass : ClassDeclaration

/-! ## To JSON

The shape is `docs/design/formal-model.md`'s "The abstract syntax as
JSON": a structure an object of its fields, named as `ns-syntax`'s AST
names them; a type with fields in some constructor an object whose
`"kind"` names the constructor; one without fields in any a string; an
absent option `null`. -/

/-- An object of `fields`. -/
def objectOf (fields : List (String × Json)) : Json :=
  Json.mkObj fields

/-- An object of `fields` whose `"kind"` is `kind`. -/
def variantOf (kind : String) (fields : List (String × Json)) : Json :=
  Json.mkObj (("kind", Json.str kind) :: fields)

def _root_.FormalModel.Dialect.toJson : Dialect → Json
  | .newspeak3 => "Newspeak3"
  | .newspeakNext => "NewspeakNext"

def AccessModifier.toJson : AccessModifier → Json
  | .publicAccess => "Public"
  | .protectedAccess => "Protected"
  | .privateAccess => "Private"

def SlotMutability.toJson : SlotMutability → Json
  | .immutable => "Immutable"
  | .mutableInitialized => "MutableInitialized"
  | .mutableBare => "MutableBare"

def TypeOperator.toJson : TypeOperator → Json
  | .bar => "Bar"
  | .semicolon => "Semicolon"
  | .slash => "Slash"

def TypeParameterForm.toJson : TypeParameterForm → Json
  | .bracketed => "Bracketed"
  | .angled => "Angled"

def Selector.toJson : Selector → Json
  | .unary name => variantOf "Unary" [("name", name)]
  | .binary name => variantOf "Binary" [("name", name)]
  | .keyword name => variantOf "Keyword" [("name", name)]

/-- An optional value, `null` when absent. -/
def optionalJson {α : Type} (encode : α → Json) : Option α → Json
  | some value => encode value
  | none => Json.null

/-- A list, as an array. -/
def listJson {α : Type} (encode : α → Json) (values : List α) : Json :=
  Json.arr (values.map encode).toArray

mutual

def TypeExpression.toJson : TypeExpression → Json
  | .primary content => variantOf "Primary" [("primary", content.toJson)]
  | .term factor operators =>
    variantOf "Term" [("factor", factor.toJson),
      ("operators", Json.arr (operators.map TypePrimary.toJson).toArray)]
  | .combined operands operators =>
    variantOf "Combined" [("operands", Json.arr (operands.map TypeExpression.toJson).toArray),
      ("operators", listJson TypeOperator.toJson operators)]
  | .block parameters result =>
    variantOf "Block" [("parameters", Json.arr (parameters.map TypeExpression.toJson).toArray),
      ("result", match result with
        | some type => type.toJson
        | none => Json.null)]
  | .tuple elements =>
    variantOf "Tuple" [("elements", Json.arr (elements.map TypeExpression.toJson).toArray)]
  | .parenthesized expression => variantOf "Parenthesized" [("expression", expression.toJson)]

def TypePrimary.toJson : TypePrimary → Json
  | ⟨name, arguments⟩ =>
    objectOf [("name", name), ("arguments", match arguments with
      | some types => Json.arr (types.map TypeExpression.toJson).toArray
      | none => Json.null)]

end

/-- Type arguments: an array of type expressions, `null` when absent. -/
def typeArgumentsJson : Option (List TypeExpression) → Json :=
  optionalJson (listJson TypeExpression.toJson)

def TypeParameter.toJson : TypeParameter → Json
  | ⟨name, bound⟩ =>
    objectOf [("name", name), ("bound", optionalJson TypeExpression.toJson bound)]

def TypeParameters.toJson : TypeParameters → Json
  | ⟨form, parameters⟩ =>
    objectOf [("form", form.toJson), ("parameters", listJson TypeParameter.toJson parameters)]

def InferenceExpression.toJson : InferenceExpression → Json
  | .message selector inner =>
    variantOf "Message" [("selector", selector.toJson), ("argument", inner.toJson)]
  | .argument index inner =>
    variantOf "Argument" [("index", index), ("argument", match inner with
      | some inference => inference.toJson
      | none => Json.null)]
  | .receiverType => variantOf "ReceiverType" []
  | .returnType inner => variantOf "ReturnType" [("argument", inner.toJson)]

def WhereEntry.toJson : WhereEntry → Json
  | ⟨name, bound, inference⟩ =>
    objectOf [("name", name), ("bound", optionalJson TypeExpression.toJson bound),
      ("inference", inference.toJson)]

def WhereClause.toJson : WhereClause → Json
  | ⟨entries⟩ => objectOf [("entries", listJson WhereEntry.toJson entries)]

def Parameter.toJson : Parameter → Json
  | ⟨name, type⟩ =>
    objectOf [("name", name), ("type_annotation", optionalJson TypeExpression.toJson type)]

def KeywordPart.toJson : KeywordPart → Json
  | ⟨keyword, parameter⟩ => objectOf [("keyword", keyword), ("parameter", parameter.toJson)]

def MessagePattern.toJson : MessagePattern → Json
  | .unary selector typeParameters =>
    variantOf "Unary" [("selector", selector),
      ("type_parameters", optionalJson TypeParameters.toJson typeParameters)]
  | .binary selector parameter =>
    variantOf "Binary" [("selector", selector), ("parameter", parameter.toJson)]
  | .keyword parts typeArguments =>
    variantOf "Keyword" [("parts", listJson KeywordPart.toJson parts),
      ("type_arguments", typeArgumentsJson typeArguments)]

/-- `value`'s `count` lowest hexadecimal digits, lowercase, the most
significant first, its zeros included, written by halves: a digit
taken by shifting the whole value takes time quadratic in a literal's
length, and a mebibyte of digits is a valid literal. -/
def hexadecimalDigits (value count : Nat) : List Char :=
  if count ≤ 16 then
    (List.range count).reverse.map fun index => Nat.digitChar (value / 16 ^ index % 16)
  else
    hexadecimalDigits (value / 16 ^ (count / 2)) (count - count / 2) ++
      hexadecimalDigits (value % 16 ^ (count / 2)) (count / 2)
termination_by count

/-- An integer as `dump-syntax` writes it: lowercase hexadecimal digits
without a leading zero, `0` for zero, after a `-` where it is
negative. -/
def integerJson (value : Int) : Json :=
  let magnitude := value.natAbs
  let digits := if magnitude = 0 then ['0'] else hexadecimalDigits magnitude (magnitude.log2 / 4 + 1)
  String.ofList (if value < 0 then '-' :: digits else digits)

/-- A binary64 number's bits as sixteen lowercase hexadecimal digits. -/
def binary64Json (bits : Nat) : Json :=
  let digits := Nat.toDigits 16 bits
  String.ofList (List.replicate (16 - digits.length) '0' ++ digits)

def Literal.toJson : Literal → Json
  | .integer text value => variantOf "Integer" [("text", text), ("value", integerJson value)]
  | .float text bits => variantOf "Float" [("text", text), ("value", binary64Json bits)]
  | .string text value => variantOf "String" [("text", text), ("value", value)]
  | .symbol text value => variantOf "Symbol" [("text", text), ("value", value)]
  | .boolean value typeArguments =>
    variantOf "Boolean" [("value", value), ("type_arguments", typeArgumentsJson typeArguments)]
  | .nil typeArguments => variantOf "Nil" [("type_arguments", typeArgumentsJson typeArguments)]

mutual

def Expression.toJson : Expression → Json
  | .name spelled typeArguments =>
    variantOf "Name" [("name", spelled), ("type_arguments", typeArgumentsJson typeArguments)]
  | .self typeArguments => variantOf "Self" [("type_arguments", typeArgumentsJson typeArguments)]
  | .super typeArguments =>
    variantOf "Super" [("type_arguments", typeArgumentsJson typeArguments)]
  | .outer typeArguments name nameTypeArguments =>
    variantOf "Outer" [("type_arguments", typeArgumentsJson typeArguments), ("name", name),
      ("name_type_arguments", typeArgumentsJson nameTypeArguments)]
  | .literal content => variantOf "Literal" [("literal", content.toJson)]
  | .tuple elements =>
    variantOf "Tuple" [("elements", Json.arr (elements.map Expression.toJson).toArray)]
  | .pattern content => variantOf "Pattern" [("pattern", content.toJson)]
  | .block parameters body =>
    variantOf "Block" [("parameters", listJson Parameter.toJson parameters),
      ("body", body.toJson)]
  | .send receiver messages =>
    variantOf "Send" [("receiver", match receiver with
        | some expression => expression.toJson
        | none => Json.null),
      ("messages", Json.arr (messages.map MessageSend.toJson).toArray)]
  | .cascade receiver first rest =>
    variantOf "Cascade" [("receiver", match receiver with
        | some expression => expression.toJson
        | none => Json.null),
      ("first", first.toJson), ("rest", Json.arr (rest.map MessageSend.toJson).toArray)]
  | .assignment target value =>
    variantOf "Assignment" [("target", target), ("value", value.toJson)]
  | .interpolation parts =>
    variantOf "Interpolation" [("parts", Json.arr (parts.map InterpolationPart.toJson).toArray)]

def InterpolationPart.toJson : InterpolationPart → Json
  | .text text value => variantOf "Text" [("text", text), ("value", value)]
  | .expression content => variantOf "Expression" [("expression", content.toJson)]

def MessageSend.toJson : MessageSend → Json
  | ⟨selector, arguments, eventual, typeArguments⟩ =>
    objectOf [("selector", selector.toJson),
      ("arguments", Json.arr (arguments.map Expression.toJson).toArray),
      ("eventual", eventual), ("type_arguments", typeArgumentsJson typeArguments)]

def Pattern.toJson : Pattern → Json
  | .wildcard => variantOf "Wildcard" []
  | .literal content => variantOf "Literal" [("literal", content.toJson)]
  | .keywords content =>
    variantOf "Keywords" [("keywords", Json.arr (content.map PatternKeyword.toJson).toArray)]

def PatternKeyword.toJson : PatternKeyword → Json
  | ⟨keyword, value⟩ =>
    objectOf [("keyword", keyword), ("value", match value with
      | some patternValue => patternValue.toJson
      | none => Json.null)]

def PatternValue.toJson : PatternValue → Json
  | .wildcard => variantOf "Wildcard" []
  | .literal content => variantOf "Literal" [("literal", content.toJson)]
  | .binding name => variantOf "Binding" [("name", name)]
  | .nested content => variantOf "Nested" [("pattern", content.toJson)]

def PatternLiteral.toJson : PatternLiteral → Json
  | .integer text value => variantOf "Integer" [("text", text), ("value", integerJson value)]
  | .float text bits => variantOf "Float" [("text", text), ("value", binary64Json bits)]
  | .string text value => variantOf "String" [("text", text), ("value", value)]
  | .symbol text value => variantOf "Symbol" [("text", text), ("value", value)]
  | .tuple elements =>
    variantOf "Tuple" [("elements", Json.arr (elements.map Expression.toJson).toArray)]

def Slot.toJson : Slot → Json
  | ⟨access, name, type, mutability, initializer, lazy, simultaneous⟩ =>
    objectOf [("access", optionalJson AccessModifier.toJson access), ("name", name),
      ("type_annotation", optionalJson TypeExpression.toJson type),
      ("mutability", mutability.toJson),
      ("initializer", match initializer with
        | some expression => expression.toJson
        | none => Json.null),
      ("lazy", lazy), ("simultaneous", simultaneous)]

def CodeBody.toJson : CodeBody → Json
  | ⟨temporaries, statements⟩ =>
    objectOf [("temporaries", Json.arr (temporaries.map Slot.toJson).toArray),
      ("statements", Json.arr (statements.map Statement.toJson).toArray)]

def Statement.toJson : Statement → Json
  | .expression content => variantOf "Expression" [("expression", content.toJson)]
  | .returnExpression content => variantOf "Return" [("expression", content.toJson)]

end

def Method.toJson : Method → Json
  | ⟨access, pattern, returnType, whereClause, body⟩ =>
    objectOf [("access", optionalJson AccessModifier.toJson access),
      ("pattern", pattern.toJson), ("return_type", optionalJson TypeExpression.toJson returnType),
      ("where_clause", optionalJson WhereClause.toJson whereClause), ("body", body.toJson)]

def InheritancePrefix.toJson : InheritancePrefix → Json
  | .selfPrefix => variantOf "SelfPrefix" []
  | .superPrefix => variantOf "SuperPrefix" []
  | .outerPrefix name => variantOf "Outer" [("name", name)]
  | .parenthesized expression => variantOf "Parenthesized" [("expression", expression.toJson)]

def InheritanceClause.toJson : InheritanceClause → Json
  | ⟨inheritancePrefix, receiver, receiverTypeArguments, messages⟩ =>
    objectOf [("prefix", optionalJson InheritancePrefix.toJson inheritancePrefix),
      ("receiver", receiver),
      ("receiver_type_arguments", typeArgumentsJson receiverTypeArguments),
      ("messages", listJson MessageSend.toJson messages)]

mutual

def ClassDeclaration.toJson : ClassDeclaration → Json
  | ⟨access, name, typeParameters, factory, factoryReturnType, factoryWhereClause, superclass,
      mixinApplications, instanceSide, classSide⟩ =>
    objectOf [("access", optionalJson AccessModifier.toJson access), ("name", name),
      ("type_parameters", optionalJson TypeParameters.toJson typeParameters),
      ("factory", optionalJson MessagePattern.toJson factory),
      ("factory_return_type", optionalJson TypeExpression.toJson factoryReturnType),
      ("factory_where_clause", optionalJson WhereClause.toJson factoryWhereClause),
      ("superclass", optionalJson InheritanceClause.toJson superclass),
      ("mixin_applications", listJson InheritanceClause.toJson mixinApplications),
      ("instance_side", instanceSide.toJson),
      ("class_side", match classSide with
        | some side => side.toJson
        | none => Json.null)]

def ClassBody.toJson : ClassBody → Json
  | ⟨headerSlots, initializerExpressions, members⟩ =>
    objectOf [("header_slots", listJson Slot.toJson headerSlots),
      ("initializer_expressions", listJson Expression.toJson initializerExpressions),
      ("members", Json.arr (members.map Member.toJson).toArray)]

def Member.toJson : Member → Json
  | .nestedClass declaration => variantOf "Class" [("class", declaration.toJson)]
  | .lazySlot slot => variantOf "LazySlot" [("slot", slot.toJson)]
  | .method content => variantOf "Method" [("method", content.toJson)]

end

def Module.toJson : Module → Json
  | ⟨languageId, dialect, category, rootClass⟩ =>
    objectOf [("language_id", optionalJson Json.str languageId), ("dialect", dialect.toJson),
      ("category", optionalJson Json.str category), ("root_class", rootClass.toJson)]

instance : ToJson Dialect := ⟨Dialect.toJson⟩
instance : ToJson TypeExpression := ⟨TypeExpression.toJson⟩
instance : ToJson InferenceExpression := ⟨InferenceExpression.toJson⟩
instance : ToJson MessagePattern := ⟨MessagePattern.toJson⟩
instance : ToJson Expression := ⟨Expression.toJson⟩
instance : ToJson Pattern := ⟨Pattern.toJson⟩
instance : ToJson CodeBody := ⟨CodeBody.toJson⟩
instance : ToJson Statement := ⟨Statement.toJson⟩
instance : ToJson ClassDeclaration := ⟨ClassDeclaration.toJson⟩
instance : ToJson Module := ⟨Module.toJson⟩

/-! ## From JSON

Each reader takes the levels of nesting it may still descend, `depth`,
one used at every object, so that it terminates without a proof about
the JSON's structure: a value nested deeper is refused. `FromJson` gives
each `decodingDepth`, far more than any source the nesting limit admits
nests, and reads strictly (`strictly`): an object with a key the schema
does not name is refused. -/

/-- The levels of nesting `FromJson` reads. -/
def decodingDepth : Nat := 1048576

/-- What a reader refuses a value nested deeper than it may read. -/
def nestedTooDeeply : String := "nested more deeply than the abstract syntax is read"

def fieldOf (json : Json) (name : String) : Except String Json :=
  json.getObjVal? name

def stringField (json : Json) (name : String) : Except String String := do
  (← fieldOf json name).getStr?

def booleanField (json : Json) (name : String) : Except String Bool := do
  (← fieldOf json name).getBool?

def kindOf (json : Json) : Except String String :=
  stringField json "kind"

/-- A field that may be `null`. -/
def optionalField {α : Type} (decode : Json → Except String α) (json : Json) (name : String) :
    Except String (Option α) := do
  match ← fieldOf json name with
  | Json.null => return none
  | value => return some (← decode value)

/-- A field holding an array. -/
def listField {α : Type} (decode : Json → Except String α) (json : Json) (name : String) :
    Except String (List α) := do
  let elements ← (← fieldOf json name).getArr?
  elements.toList.mapM decode

def unknownKind {α : Type} (type kind : String) : Except String α :=
  throw s!"no {type} is of the kind {kind}"

def _root_.FormalModel.Dialect.fromJson (json : Json) : Except String Dialect := do
  match ← json.getStr? with
  | "Newspeak3" => return .newspeak3
  | "NewspeakNext" => return .newspeakNext
  | other => unknownKind "dialect" other

def AccessModifier.fromJson (json : Json) : Except String AccessModifier := do
  match ← json.getStr? with
  | "Public" => return .publicAccess
  | "Protected" => return .protectedAccess
  | "Private" => return .privateAccess
  | other => unknownKind "access modifier" other

def SlotMutability.fromJson (json : Json) : Except String SlotMutability := do
  match ← json.getStr? with
  | "Immutable" => return .immutable
  | "MutableInitialized" => return .mutableInitialized
  | "MutableBare" => return .mutableBare
  | other => unknownKind "slot mutability" other

def TypeOperator.fromJson (json : Json) : Except String TypeOperator := do
  match ← json.getStr? with
  | "Bar" => return .bar
  | "Semicolon" => return .semicolon
  | "Slash" => return .slash
  | other => unknownKind "type operator" other

def TypeParameterForm.fromJson (json : Json) : Except String TypeParameterForm := do
  match ← json.getStr? with
  | "Bracketed" => return .bracketed
  | "Angled" => return .angled
  | other => unknownKind "type parameter form" other

def Selector.fromJson (json : Json) : Except String Selector := do
  match ← kindOf json with
  | "Unary" => return .unary (← stringField json "name")
  | "Binary" => return .binary (← stringField json "name")
  | "Keyword" => return .keyword (← stringField json "name")
  | other => unknownKind "selector" other

mutual

def TypeExpression.fromJson : Nat → Json → Except String TypeExpression
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Primary" => return .primary (← TypePrimary.fromJson depth (← fieldOf json "primary"))
    | "Term" =>
      return .term (← TypeExpression.fromJson depth (← fieldOf json "factor"))
        (← listField (TypePrimary.fromJson depth) json "operators")
    | "Combined" =>
      return .combined (← listField (TypeExpression.fromJson depth) json "operands")
        (← listField TypeOperator.fromJson json "operators")
    | "Block" =>
      return .block (← listField (TypeExpression.fromJson depth) json "parameters")
        (← optionalField (TypeExpression.fromJson depth) json "result")
    | "Tuple" => return .tuple (← listField (TypeExpression.fromJson depth) json "elements")
    | "Parenthesized" =>
      return .parenthesized (← TypeExpression.fromJson depth (← fieldOf json "expression"))
    | other => unknownKind "type expression" other

def TypePrimary.fromJson : Nat → Json → Except String TypePrimary
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← stringField json "name",
      ← optionalField (fun arguments => do
        (← arguments.getArr?).toList.mapM (TypeExpression.fromJson depth)) json "arguments"⟩

end

def typeArgumentsField (depth : Nat) (json : Json) (name : String) :
    Except String (Option (List TypeExpression)) :=
  optionalField (fun arguments => do
    (← arguments.getArr?).toList.mapM (TypeExpression.fromJson depth)) json name

def TypeParameter.fromJson (depth : Nat) (json : Json) : Except String TypeParameter := do
  return ⟨← stringField json "name",
    ← optionalField (TypeExpression.fromJson depth) json "bound"⟩

def TypeParameters.fromJson (depth : Nat) (json : Json) : Except String TypeParameters := do
  return ⟨← TypeParameterForm.fromJson (← fieldOf json "form"),
    ← listField (TypeParameter.fromJson depth) json "parameters"⟩

def InferenceExpression.fromJson : Nat → Json → Except String InferenceExpression
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Message" =>
      return .message (← Selector.fromJson (← fieldOf json "selector"))
        (← InferenceExpression.fromJson depth (← fieldOf json "argument"))
    | "Argument" =>
      return .argument (← stringField json "index")
        (← optionalField (InferenceExpression.fromJson depth) json "argument")
    | "ReceiverType" => return .receiverType
    | "ReturnType" =>
      return .returnType (← InferenceExpression.fromJson depth (← fieldOf json "argument"))
    | other => unknownKind "inference expression" other

def WhereEntry.fromJson (depth : Nat) (json : Json) : Except String WhereEntry := do
  return ⟨← stringField json "name",
    ← optionalField (TypeExpression.fromJson depth) json "bound",
    ← InferenceExpression.fromJson depth (← fieldOf json "inference")⟩

def WhereClause.fromJson (depth : Nat) (json : Json) : Except String WhereClause := do
  return ⟨← listField (WhereEntry.fromJson depth) json "entries"⟩

def Parameter.fromJson (depth : Nat) (json : Json) : Except String Parameter := do
  return ⟨← stringField json "name",
    ← optionalField (TypeExpression.fromJson depth) json "type_annotation"⟩

def KeywordPart.fromJson (depth : Nat) (json : Json) : Except String KeywordPart := do
  return ⟨← stringField json "keyword",
    ← Parameter.fromJson depth (← fieldOf json "parameter")⟩

def MessagePattern.fromJson (depth : Nat) (json : Json) : Except String MessagePattern := do
  match ← kindOf json with
  | "Unary" =>
    return .unary (← stringField json "selector")
      (← optionalField (TypeParameters.fromJson depth) json "type_parameters")
  | "Binary" =>
    return .binary (← stringField json "selector")
      (← Parameter.fromJson depth (← fieldOf json "parameter"))
  | "Keyword" =>
    return .keyword (← listField (KeywordPart.fromJson depth) json "parts")
      (← typeArgumentsField depth json "type_arguments")
  | other => unknownKind "message pattern" other

/-- The value of a lowercase hexadecimal digit. -/
def hexadecimalDigit? (character : Char) : Option Nat :=
  if character.isDigit then some (character.toNat - '0'.toNat)
  else if 'a' ≤ character ∧ character ≤ 'f' then some (character.toNat - 'a'.toNat + 10)
  else none

/-- The hexadecimal digits from `start` to `stop` read as one number, by
halves, as `hexadecimalDigits` writes them. -/
def hexadecimalValue (digits : Array Nat) (start stop : Nat) : Nat :=
  if stop ≤ start + 16 then
    (List.range' start (stop - start)).foldl (fun value index => value * 16 + digits[index]!) 0
  else
    hexadecimalValue digits start ((start + stop) / 2) * 16 ^ (stop - (start + stop) / 2) +
      hexadecimalValue digits ((start + stop) / 2) stop
termination_by stop - start

/-- A field holding an integer as `integerJson` writes it, and nothing
else: a leading zero, `-0` and an uppercase digit are refused. -/
def integerField (json : Json) (name : String) : Except String Int := do
  let text ← stringField json name
  let (negative, characters) := match text.toList with
    | '-' :: rest => (true, rest)
    | characters => (false, characters)
  match characters.mapM hexadecimalDigit? with
  | some digits =>
    if digits.isEmpty || (digits.head? == some 0 && (digits.length > 1 || negative)) then
      throw s!"{name} is no integer: {text}"
    else
      let magnitude := hexadecimalValue digits.toArray 0 digits.length
      return if negative then -(magnitude : Int) else magnitude
  | none => throw s!"{name} is no integer: {text}"

/-- A field holding a binary64 number's bits as sixteen lowercase
hexadecimal digits. -/
def binary64Field (json : Json) (name : String) : Except String Nat := do
  let text ← stringField json name
  let digitOf : Char → Option Nat := fun character =>
    if character.isDigit then some (character.toNat - '0'.toNat)
    else if 'a' ≤ character ∧ character ≤ 'f' then some (character.toNat - 'a'.toNat + 10)
    else none
  match text.toList.mapM digitOf with
  | some digits =>
    if digits.length == 16 then return digits.foldl (fun bits digit => bits * 16 + digit) 0
    else throw s!"{name} is no binary64 number: {text}"
  | none => throw s!"{name} is no binary64 number: {text}"

def Literal.fromJson (depth : Nat) (json : Json) : Except String Literal := do
  match ← kindOf json with
  | "Integer" => return .integer (← stringField json "text") (← integerField json "value")
  | "Float" =>
    return .float (← stringField json "text") (← binary64Field json "value")
  | "String" => return .string (← stringField json "text") (← stringField json "value")
  | "Symbol" => return .symbol (← stringField json "text") (← stringField json "value")
  | "Boolean" =>
    return .boolean (← booleanField json "value")
      (← typeArgumentsField depth json "type_arguments")
  | "Nil" => return .nil (← typeArgumentsField depth json "type_arguments")
  | other => unknownKind "literal" other

mutual

def Expression.fromJson : Nat → Json → Except String Expression
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Name" =>
      return .name (← stringField json "name")
        (← typeArgumentsField depth json "type_arguments")
    | "Self" => return .self (← typeArgumentsField depth json "type_arguments")
    | "Super" => return .super (← typeArgumentsField depth json "type_arguments")
    | "Outer" =>
      return .outer (← typeArgumentsField depth json "type_arguments")
        (← stringField json "name") (← typeArgumentsField depth json "name_type_arguments")
    | "Literal" => return .literal (← Literal.fromJson depth (← fieldOf json "literal"))
    | "Tuple" => return .tuple (← listField (Expression.fromJson depth) json "elements")
    | "Pattern" => return .pattern (← Pattern.fromJson depth (← fieldOf json "pattern"))
    | "Block" =>
      return .block (← listField (Parameter.fromJson depth) json "parameters")
        (← CodeBody.fromJson depth (← fieldOf json "body"))
    | "Send" =>
      return .send (← optionalField (Expression.fromJson depth) json "receiver")
        (← listField (MessageSend.fromJson depth) json "messages")
    | "Cascade" =>
      return .cascade (← optionalField (Expression.fromJson depth) json "receiver")
        (← MessageSend.fromJson depth (← fieldOf json "first"))
        (← listField (MessageSend.fromJson depth) json "rest")
    | "Assignment" =>
      return .assignment (← stringField json "target")
        (← Expression.fromJson depth (← fieldOf json "value"))
    | "Interpolation" =>
      return .interpolation (← listField (InterpolationPart.fromJson depth) json "parts")
    | other => unknownKind "expression" other

def InterpolationPart.fromJson : Nat → Json → Except String InterpolationPart
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Text" => return .text (← stringField json "text") (← stringField json "value")
    | "Expression" =>
      return .expression (← Expression.fromJson depth (← fieldOf json "expression"))
    | other => unknownKind "interpolation part" other

def MessageSend.fromJson : Nat → Json → Except String MessageSend
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← Selector.fromJson (← fieldOf json "selector"),
      ← listField (Expression.fromJson depth) json "arguments", ← booleanField json "eventual",
      ← typeArgumentsField depth json "type_arguments"⟩

def Pattern.fromJson : Nat → Json → Except String Pattern
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Wildcard" => return .wildcard
    | "Literal" => return .literal (← PatternLiteral.fromJson depth (← fieldOf json "literal"))
    | "Keywords" => return .keywords (← listField (PatternKeyword.fromJson depth) json "keywords")
    | other => unknownKind "pattern" other

def PatternKeyword.fromJson : Nat → Json → Except String PatternKeyword
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← stringField json "keyword",
      ← optionalField (PatternValue.fromJson depth) json "value"⟩

def PatternValue.fromJson : Nat → Json → Except String PatternValue
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Wildcard" => return .wildcard
    | "Literal" => return .literal (← PatternLiteral.fromJson depth (← fieldOf json "literal"))
    | "Binding" => return .binding (← stringField json "name")
    | "Nested" => return .nested (← Pattern.fromJson depth (← fieldOf json "pattern"))
    | other => unknownKind "pattern value" other

def PatternLiteral.fromJson : Nat → Json → Except String PatternLiteral
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Integer" => return .integer (← stringField json "text") (← integerField json "value")
    | "Float" =>
      return .float (← stringField json "text") (← binary64Field json "value")
    | "String" => return .string (← stringField json "text") (← stringField json "value")
    | "Symbol" => return .symbol (← stringField json "text") (← stringField json "value")
    | "Tuple" => return .tuple (← listField (Expression.fromJson depth) json "elements")
    | other => unknownKind "pattern literal" other

def Slot.fromJson : Nat → Json → Except String Slot
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← optionalField AccessModifier.fromJson json "access", ← stringField json "name",
      ← optionalField (TypeExpression.fromJson depth) json "type_annotation",
      ← SlotMutability.fromJson (← fieldOf json "mutability"),
      ← optionalField (Expression.fromJson depth) json "initializer",
      ← booleanField json "lazy", ← booleanField json "simultaneous"⟩

def CodeBody.fromJson : Nat → Json → Except String CodeBody
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← listField (Slot.fromJson depth) json "temporaries",
      ← listField (Statement.fromJson depth) json "statements"⟩

def Statement.fromJson : Nat → Json → Except String Statement
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Expression" =>
      return .expression (← Expression.fromJson depth (← fieldOf json "expression"))
    | "Return" =>
      return .returnExpression (← Expression.fromJson depth (← fieldOf json "expression"))
    | other => unknownKind "statement" other

end

def Method.fromJson (depth : Nat) (json : Json) : Except String Method := do
  return ⟨← optionalField AccessModifier.fromJson json "access",
    ← MessagePattern.fromJson depth (← fieldOf json "pattern"),
    ← optionalField (TypeExpression.fromJson depth) json "return_type",
    ← optionalField (WhereClause.fromJson depth) json "where_clause",
    ← CodeBody.fromJson depth (← fieldOf json "body")⟩

def InheritancePrefix.fromJson (depth : Nat) (json : Json) : Except String InheritancePrefix := do
  match ← kindOf json with
  | "SelfPrefix" => return .selfPrefix
  | "SuperPrefix" => return .superPrefix
  | "Outer" => return .outerPrefix (← stringField json "name")
  | "Parenthesized" =>
    return .parenthesized (← Expression.fromJson depth (← fieldOf json "expression"))
  | other => unknownKind "inheritance prefix" other

def InheritanceClause.fromJson (depth : Nat) (json : Json) : Except String InheritanceClause := do
  return ⟨← optionalField (InheritancePrefix.fromJson depth) json "prefix",
    ← stringField json "receiver",
    ← typeArgumentsField depth json "receiver_type_arguments",
    ← listField (MessageSend.fromJson depth) json "messages"⟩

mutual

def ClassDeclaration.fromJson : Nat → Json → Except String ClassDeclaration
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← optionalField AccessModifier.fromJson json "access", ← stringField json "name",
      ← optionalField (TypeParameters.fromJson depth) json "type_parameters",
      ← optionalField (MessagePattern.fromJson depth) json "factory",
      ← optionalField (TypeExpression.fromJson depth) json "factory_return_type",
      ← optionalField (WhereClause.fromJson depth) json "factory_where_clause",
      ← optionalField (InheritanceClause.fromJson depth) json "superclass",
      ← listField (InheritanceClause.fromJson depth) json "mixin_applications",
      ← ClassBody.fromJson depth (← fieldOf json "instance_side"),
      ← optionalField (ClassBody.fromJson depth) json "class_side"⟩

def ClassBody.fromJson : Nat → Json → Except String ClassBody
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    return ⟨← listField (Slot.fromJson depth) json "header_slots",
      ← listField (Expression.fromJson depth) json "initializer_expressions",
      ← listField (Member.fromJson depth) json "members"⟩

def Member.fromJson : Nat → Json → Except String Member
  | 0, _ => throw nestedTooDeeply
  | depth + 1, json => do
    match ← kindOf json with
    | "Class" =>
      return .nestedClass (← ClassDeclaration.fromJson depth (← fieldOf json "class"))
    | "LazySlot" => return .lazySlot (← Slot.fromJson depth (← fieldOf json "slot"))
    | "Method" => return .method (← Method.fromJson depth (← fieldOf json "method"))
    | other => unknownKind "member" other

end

def Module.fromJson (depth : Nat) (json : Json) : Except String Module := do
  return ⟨← optionalField Json.getStr? json "language_id",
    ← Dialect.fromJson (← fieldOf json "dialect"),
    ← optionalField Json.getStr? json "category",
    ← ClassDeclaration.fromJson depth (← fieldOf json "root_class")⟩

/-- The first key of `actual` that `expected` does not have, at any depth
both share, none when there is none: the strict reading's check that a
decoded value's JSON, which has exactly the schema's keys, accounts for
every key read. -/
def unknownFieldIn : Nat → Json → Json → Option String
  | 0, _, _ => none
  | depth + 1, Json.obj expectedFields, Json.obj actualFields =>
    actualFields.keys.findSome? fun key =>
      match expectedFields.get? key, actualFields.get? key with
      | none, _ => some key
      | some expectedValue, some actualValue => unknownFieldIn depth expectedValue actualValue
      | some _, none => none
  | depth + 1, Json.arr expectedElements, Json.arr actualElements =>
    (expectedElements.toList.zip actualElements.toList).findSome? fun pair =>
      unknownFieldIn depth pair.fst pair.snd
  | _ + 1, _, _ => none

/-- `decode`, strictly: a value whose JSON holds a key the schema does
not name is refused, naming the key, so that a field renamed on one side
is never dropped without notice. A missing key is refused by the reader
itself. -/
def strictly {α : Type} (decode : Json → Except String α) (encode : α → Json) (json : Json) :
    Except String α := do
  let value ← decode json
  match unknownFieldIn decodingDepth (encode value) json with
  | some key => throw s!"unknown field {key}"
  | none => return value

instance : FromJson Dialect := ⟨Dialect.fromJson⟩
instance : FromJson TypeExpression :=
  ⟨strictly (TypeExpression.fromJson decodingDepth) TypeExpression.toJson⟩
instance : FromJson InferenceExpression :=
  ⟨strictly (InferenceExpression.fromJson decodingDepth) InferenceExpression.toJson⟩
instance : FromJson MessagePattern :=
  ⟨strictly (MessagePattern.fromJson decodingDepth) MessagePattern.toJson⟩
instance : FromJson Expression :=
  ⟨strictly (Expression.fromJson decodingDepth) Expression.toJson⟩
instance : FromJson Pattern := ⟨strictly (Pattern.fromJson decodingDepth) Pattern.toJson⟩
instance : FromJson CodeBody := ⟨strictly (CodeBody.fromJson decodingDepth) CodeBody.toJson⟩
instance : FromJson Statement := ⟨strictly (Statement.fromJson decodingDepth) Statement.toJson⟩
instance : FromJson ClassDeclaration :=
  ⟨strictly (ClassDeclaration.fromJson decodingDepth) ClassDeclaration.toJson⟩
instance : FromJson Module := ⟨strictly (Module.fromJson decodingDepth) Module.toJson⟩

end FormalModel.Grammar
