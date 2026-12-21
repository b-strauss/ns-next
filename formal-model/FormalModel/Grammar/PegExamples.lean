import FormalModel.Grammar.Admissible
import FormalModel.Grammar.SplitExamples
import FormalModel.Grammar.NextExamples

/-!
# The reference parser on the relation's examples

The texts of `Examples.lean`, run through the reference parser: each
accepted one answers the tree the relation derives, each refused one the
rule the book names. The interpreter is defined by well-founded
recursion, whose accessibility proofs the kernel does not reduce, so
`decide +kernel` cannot evaluate it; these are checks the compiled
interpreter evaluates at `lake build`, tests rather than theorems
(`docs/design/formal-model.md`, "The reference parser", decision 19).
-/

namespace FormalModel.Grammar.PegExamples

open FormalModel.Grammar FormalModel.Grammar.Examples FormalModel.Lexical

/-- Whether a parse answers `tree`, the input left being the end of
input alone. -/
def answers (result : ParseResult) (tree : DerivationTree) : Bool :=
  match result with
  | .success found [last] => found == tree && last.kind == .endOfInput
  | _ => false

/-- Whether a parse is refused under `rule`. -/
def refusedUnder (result : ParseResult) (rule : RefusalRule) : Bool :=
  result == .thrown rule

#guard answers (parse .newspeak3 .codeBody blockDoubleBarTokens) blockDoubleBarTree
#guard answers (parse .newspeak3 .compilationUnit classPairTokens) classPairTree
#guard answers (parse .newspeak3 .compilationUnit classSuperclassSendTokens)
  classSuperclassSendTree
#guard answers (parse .newspeak3 .codeBody temporaryTypedTokens) temporaryTypedTree
#guard answers (parse .newspeak3 .codeBody blockParameterTypedTokens) blockParameterTypedTree
#guard answers (parse .newspeak3 .codeBody temporaryTypedInitializedTokens)
  temporaryTypedInitializedTree
#guard answers (parse .newspeak3 .codeBody simultaneousTypedTokens) simultaneousTypedTree
#guard answers (parseNonterminal .newspeak3 .method returnTypeMethodTokens) returnTypeMethodTree
#guard answers (parse .newspeak3 .codeBody patternTwoDeepTokens) patternTwoDeepTree
#guard answers (parse .newspeak3 .codeBody patternThreeDeepTokens) patternThreeDeepTree
#guard answers (parse .newspeak3 .codeBody sendGreaterBarTokens) sendGreaterBarTree
#guard answers (parse .newspeak3 .codeBody sendGreaterEqualsTokens) sendGreaterEqualsTree
#guard answers (parse .newspeak3 .compilationUnit outerTypedSuperclassTokens)
  outerTypedSuperclassTree
#guard answers (parse .newspeak3 .codeBody superCascadeTokens) superCascadeTree
#guard answers (parse .newspeak3 .codeBody outerCascadeTokens) outerCascadeTree

-- `| public |`: the closing bar stands where the slot's name does.
#guard refusedUnder (parse .newspeak3 .codeBody barPublicBarTokens) .slotDefinition
#guard refusedUnder (parse .newspeakNext .codeBody nextTupleWithoutDotTokens) .nextTuple
#guard refusedUnder (parse .newspeakNext .codeBody nextClosureWithoutBarTokens) .nextBlock
#guard refusedUnder (parse .newspeakNext .codeBody nextClosureDoubleBarTokens) .nextBlock
#guard refusedUnder (parse .newspeakNext .codeBody nextSimultaneousClosedByBarTokens)
  .nextSlotSection
#guard refusedUnder (parse .newspeakNext .codeBody barsApartTokens) .codeBody
#guard refusedUnder (parse .newspeakNext .codeBody nextTupleAfterNameTokens) .type
#guard refusedUnder (parse .newspeakNext .compilationUnit nextClassInParenthesesTokens)
  .nextClassDeclaration
#guard refusedUnder (parse .newspeakNext .compilationUnit nextMixinOperatorTokens)
  .nextInheritanceClause
#guard refusedUnder (parse .newspeakNext .compilationUnit nextMixinWithoutEndTokens)
  .nextMixinApplication
#guard refusedUnder (parse .newspeakNext .compilationUnit nextObjectArgumentTokens)
  .gapObjectLiteral
-- `class A = Object new foo () ()`: `foo` stands where the body begins.
#guard refusedUnder (parse .newspeak3 .compilationUnit classTwoMessagesTokens)
  .inheritanceClause
-- `outer A; bar`: a cascade follows a message.
#guard refusedUnder (parse .newspeak3 .codeBody outerAloneCascadeTokens) .cascade
-- `super <-:`: no message follows `super`.
#guard refusedUnder (parse .newspeak3 .codeBody superEventualTokens) .super

-- `lazy public = 1.` and `public = ( ^1 )` are no member: the instance
-- side reads none of their tokens.
#guard parseNonterminal .newspeak3 .instanceSide lazyPublicTokens ==
  .success (.node .instanceSide 0 .nil) lazyPublicTokens
#guard parseNonterminal .newspeak3 .instanceSide publicMethodTokens ==
  .success (.node .instanceSide 0 .nil) publicMethodTokens

/-- Terminals of the given kinds and texts, one space apart, then the end
of input. -/
def spaced (parts : List (TokenKind × String)) : List GrammarToken :=
  let (tokens, position) := parts.foldl
    (fun (built : List GrammarToken × Nat) (part : TokenKind × String) =>
      (⟨part.1, part.2, built.2, built.2 + part.2.length, false⟩ :: built.1,
        built.2 + part.2.length + 1))
    ([], 0)
  (⟨.endOfInput, "", position, position, false⟩ :: tokens).reverse

-- A failure to derive comes before a condition (decision 37): `3 nil. ]`
-- stops before `]`, its reserved word no matter.
#guard refusedUnder
  (parse .newspeak3 .codeBody
    (spaced [(.decimalNumber, "3"), (.identifier, "nil"), (.dot, "."), (.rightBracket, "]")]))
  .codeBody
-- Where the text derives, its first condition: `3 nil` sends a reserved
-- word.
#guard refusedUnder
  (parse .newspeak3 .codeBody (spaced [(.decimalNumber, "3"), (.identifier, "nil")]))
  .reservedWord
-- The first in the text: `37r1 nil`'s number before its reserved word.
#guard refusedUnder
  (parse .newspeak3 .codeBody (spaced [(.radixNumber, "37r1"), (.identifier, "nil")]))
  .literalNumber

/-- A module's text, lexed in the dialect its lexer decides and parsed in
the dialect its language id selects, the same wherever it lexes; a text
the lexer refuses answers a plain failure, which no check here
expects. -/
def module (text : String) : ParseResult :=
  match FormalModel.Lexical.lex (dialectOfText text) text with
  | .ok pieces => parseModule (tokensOf text pieces)
  | .error _ => .failure

/-- Whether a module's text is accepted. -/
def accepted (text : String) : Bool :=
  module text matches .success ..

/-- `text` written `count` times. -/
def repeated (count : Nat) (text : String) : String :=
  String.join (List.replicate count text)

/-- A method whose body is `body`. -/
def inMethod (body : String) : String :=
  s!"class A = () ( m = ( {body} ) )"

/-- A method whose parameter's type is `type`. -/
def typedParameter (type : String) : String :=
  s!"class A = () ( m: p <{type}> = ( ^p ) )"

/-- `count` classes nested in a module's class, the innermost holding
`member`. -/
def nestedClasses (count : Nat) (member : String) : String :=
  let opens := String.join ((List.range count).map fun index => s!" class C{index + 1} = () (")
  s!"class C0 = () ({opens} {member}{repeated count " )"} )"

-- A decision on a failure to derive comes before a condition (decision
-- 37): a malformed number, an unknown language id and the module class's
-- access modifier give way to the method's missing `)`.
#guard module "class A = () ( m = ( 37r1. ] ) )" == .thrown .method
#guard module "Foo class A = () ( m = ( 3. ] ) )" == .thrown .method
#guard module "Foo public class A = () ( m = ( 3. ] ) )" == .thrown .method
-- A malformed number steers no choice: the simultaneous slot section
-- derives, and its number is refused, where the other reading, an empty
-- section before `x < A > = …`, would fail at the `=`.
#guard module "class A = () ( m = ( [ || x <A> = 37r1. || x ] ) )" == .thrown .literalNumber

-- The nesting limit (`r[syntax.nesting-limit]`): a level is entered
-- where its reading commits, and entering a 129th throws. 128 nested
-- classes are accepted, a member with an access modifier in the
-- innermost too, which no level is entered for; 129 are refused.
#guard accepted (nestedClasses 128 "m = ( )")
#guard accepted (nestedClasses 128 "public m = ( )")
#guard accepted (nestedClasses 128 "private m = ( )")
#guard accepted (nestedClasses 128 "protected m = ( )")
#guard module (nestedClasses 129 "m = ( )") == .thrown .nestingLimit
-- A unary pattern's type parameters open no level, so the innermost
-- class's `m[T] = ( )` derives; the generic keyword pattern, tried first,
-- throws at its type arguments' level, which the patterns' labeled choice
-- catches. Where no reading derives, the refusal is that first label;
-- where the generic keyword has its parameter, not the unary pattern.
#guard accepted (nestedClasses 128 "m[T] = ( )")
#guard module (nestedClasses 128 "m[T]: x = ( )") == .thrown .nestingLimit
#guard module (nestedClasses 128 "m[T]: = ( )") == .thrown .nestingLimit
#guard module (nestedClasses 127 "m[T]: = ( )") == .thrown .messagePattern
#guard accepted (nestedClasses 127 "m[T]: x = ( )")
#guard module "class A = () ( m[T] : = ( ) )" == .thrown .messagePattern
#guard module (nestedClasses 128 "m[T] <T> = ( )") == .thrown .nestingLimit
#guard module (nestedClasses 127 "at[List[T]]: x = ( )") == .thrown .nestingLimit
#guard module (nestedClasses 126 "at[List[List[T]]]: x = ( )") == .thrown .nestingLimit
-- A primary enters its level wherever an expression is read: 127
-- parentheses and their `1` nest 128 deep, 128 parentheses around `1`
-- or around nothing throw, and 127 around nothing fail to derive.
#guard accepted (inMethod s!"^{repeated 127 "("}1{repeated 127 ")"}")
#guard module (inMethod s!"^{repeated 128 "("}1{repeated 128 ")"}") == .thrown .nestingLimit
#guard module (inMethod s!"^{repeated 128 "("} {repeated 128 ")"}") == .thrown .nestingLimit
#guard module (inMethod s!"^{repeated 127 "("} {repeated 127 ")"}") == .thrown .primary
-- An empty block or tuple 128 deep reads no expression.
#guard accepted (inMethod s!"^{repeated 127 "("}[ ]{repeated 127 ")"}")
#guard accepted (inMethod s!"^{repeated 127 "("}\{ }{repeated 127 ")"}")
-- 128 parentheses around an empty block or tuple throw, as around `1`.
#guard module (inMethod s!"^{repeated 128 "("}[ ]{repeated 128 ")"}") == .thrown .nestingLimit
#guard module (inMethod s!"^{repeated 128 "("}\{ }{repeated 128 ")"}") == .thrown .nestingLimit
-- Setter keywords: 127 and the primary after them nest 128 deep.
#guard accepted (inMethod s!"{repeated 127 "x:: "}1")
#guard module (inMethod s!"{repeated 128 "x:: "}1") == .thrown .nestingLimit
-- Patterns, inside the primary that holds them.
#guard accepted (inMethod s!"^{repeated 127 "<x: "}1{repeated 127 ">"}")
#guard module (inMethod s!"^{repeated 128 "<x: "}1{repeated 128 ">"}") == .thrown .nestingLimit
-- Types, in a parameter's type, nesting from 0.
#guard accepted (typedParameter s!"{repeated 128 "("}A{repeated 128 ")"}")
#guard module (typedParameter s!"{repeated 129 "("}A{repeated 129 ")"}") == .thrown .nestingLimit
#guard accepted (typedParameter s!"{repeated 128 "A["}A{repeated 128 "]"}")
#guard module (typedParameter s!"{repeated 129 "A["}A{repeated 129 "]"}") == .thrown .nestingLimit
#guard accepted (typedParameter s!"{repeated 128 "{"}A{repeated 128 "}"}")
#guard module (typedParameter s!"{repeated 129 "{"}A{repeated 129 "}"}") == .thrown .nestingLimit
-- A module that derives only beyond the limit can be refused under
-- another rule: the simultaneous section's slot type throws at its
-- 129th level, the slot section's labeled choice takes the empty section
-- `| |`, and the statement after it is refused at the block's missing
-- bar. 126 brackets inside `A`'s type arguments derive within the limit.
#guard accepted (inMethod s!"| | x <[:A[{repeated 126 "["}{repeated 126 "]"}] | B]> | |")
#guard module (inMethod s!"| | x <[:A[{repeated 127 "["}{repeated 127 "]"}] | B]> | |") ==
  .thrown .block
-- Inference expressions, each `returnType of (` one more.
#guard accepted
  s!"class A = () ( m: p <A> ^<A> where \{ X <: x:: {repeated 127 "returnType of ( "}receiverType{repeated 127 " )"} } = ( ^p ) )"
#guard module
    s!"class A = () ( m: p <A> ^<A> where \{ X <: x:: {repeated 128 "returnType of ( "}receiverType{repeated 128 " )"} } = ( ^p ) )" ==
  .thrown .nestingLimit

-- NewspeakNext's contextual words, each decided by the token after it
-- (`r[syntax.next.unreserved-word]`): `class` before a `{` names a
-- method and before a name a class, `extends` before a `{` is a factory
-- pattern, `with` before a `{` a unary message of a superclass clause,
-- and `object` before a `{` or `extends` begins an object literal, a
-- gap, and is a name everywhere else.
#guard accepted "NewspeakNext class A { } { method class { return 1 } class Inner { } { } }"
#guard accepted "NewspeakNext class A { } { public method class { return 1 } }"
#guard accepted "NewspeakNext class A { } { method lazy { return 1 } }"
#guard accepted "NewspeakNext class A extends { } { }"
#guard accepted "NewspeakNext class A extends extends S { } { }"
#guard accepted "NewspeakNext class A extends extends { } { }"
#guard accepted "NewspeakNext class A extends S with { } { }"
#guard accepted "NewspeakNext class A extends S with M with { } { }"
#guard accepted "NewspeakNext class A extends S with with M { } { }"
#guard accepted "NewspeakNext class A extends object { } { }"
#guard accepted "NewspeakNext class A { } { method m { return object foo } }"
#guard accepted "NewspeakNext class A { } { method m { return object } }"
#guard module "NewspeakNext class A { } { method m { return object { } { } } }" == .thrown .gapObjectLiteral
#guard module "NewspeakNext class A { } { method m { return object extends P { } { } } }" ==
  .thrown .gapObjectLiteral
#guard module "NewspeakNext class A { } { method m { return 3 + object { } { } } }" ==
  .thrown .gapObjectLiteral
#guard module "NewspeakNext class A extends S new: object { } { }" == .thrown .gapObjectLiteral
-- At the nesting limit: `object` is the 128th level inside 127
-- parentheses, and the 129th inside 128, where the level refuses it
-- before the gap does.
#guard accepted s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 127 "("}object{repeated 127 ")"} } }"
#guard module s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 127 "("}object \{ } \{ }{repeated 127 ")"} } }" ==
  .thrown .gapObjectLiteral
#guard module s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 128 "("}object{repeated 128 ")"} } }" ==
  .thrown .nestingLimit
#guard module s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 128 "("}object \{ } \{ }{repeated 128 ")"} } }" ==
  .thrown .nestingLimit

-- NewspeakNext's methods begin with the word `method`, after the access
-- modifier (`r[syntax.next.method]`): a method may be named `method`,
-- `class` or `lazy`, a class side's methods take it too, and away from
-- a member's start `method` is a name (`r[syntax.next.unreserved-word]`).
#guard accepted "NewspeakNext class A { } { method foo { return 1 } }"
#guard accepted "NewspeakNext class A { } { private method top -> <E> { return nil } }"
#guard accepted "NewspeakNext class A { } { method method { } }"
#guard accepted "NewspeakNext class A { } { } : { method new: x { return self } }"
#guard accepted ("NewspeakNext class A { | method = 1. | method foo. } { lazy method = 2. " ++
  "class method { } { } method m { return method + #method size } }")
-- Without its word no method begins: the side's `}` is expected there.
#guard module "NewspeakNext class A { } { foo { } }" == .thrown .nextClassBody
#guard module "NewspeakNext class A { } { private foo { } }" == .thrown .nextClassBody
#guard module "NewspeakNext class A { } { class { return 1 } }" == .thrown .nextClassBody
#guard module "NewspeakNext class A { } { lazy { return 1 } }" == .thrown .nextClassBody
#guard module "NewspeakNext class A { } { } : { new { } }" == .thrown .nextClassBody
-- The word commits the member: what follows it is the method's.
#guard module "NewspeakNext class A { } { method { } }" == .thrown .nextMethod
#guard module "NewspeakNext class A { } { method private foo { } }" == .thrown .nextMethod
#guard module "NewspeakNext class A { } { method foo bar { } }" == .thrown .nextMethod
-- An object literal's methods take the word; the literal is a gap.
#guard module "NewspeakNext class A { } { method m { return object { } { method a { return 1 } } } }" ==
  .thrown .gapObjectLiteral

-- NewspeakNext returns with the word `return` and writes a return type
-- after `->` (`r[syntax.next.return]`, `r[syntax.next.return-type]`):
-- a statement's `return` needs its expression, an arrow its type, and
-- `return` names nothing -- no primary, no parameter, no slot, no
-- generic keyword sent without a receiver -- while after a receiver it
-- is a selector (`r[syntax.reserved-word]`).
#guard accepted "NewspeakNext class A { } { method m { return 1. } method n { x. return 2 } }"
#guard accepted "NewspeakNext class A { } { method - x -> <A> { return self } }"
#guard accepted "NewspeakNext class A new: x -> <A> { } { method m { return [3] } }"
#guard accepted "NewspeakNext class A { } { method m { return: 3. return self return } }"
#guard accepted "NewspeakNext class A { } { method m { return self return[Integer]: 3 } }"
#guard accepted "NewspeakNext class A { } { method m { e return } }"
#guard accepted "NewspeakNext class A { } { method return: x { } method return { } }"
#guard module "NewspeakNext class A { } { method m { return } }" == .thrown .nextReturn
#guard module "NewspeakNext class A { } { method m { return . } }" == .thrown .nextReturn
#guard module "NewspeakNext class A { } { method m -> A { } }" == .thrown .nextReturnType
#guard module "NewspeakNext class A { } { method m { (return 1) } }" == .thrown .primary
#guard module "NewspeakNext class A { } { method m { x:: return } }" != .thrown .reservedWord
-- At a statement's start the word wins: the return takes the tuple
-- `[Integer]`, and the `:` after it ends no method.
#guard module "NewspeakNext class A { } { method m { return[Integer]: 3 } }" ==
  .thrown .nextMethod
#guard module "NewspeakNext class A { } { method m { (return[Integer]: 3) } }" ==
  .thrown .primary
#guard module "NewspeakNext class A { } { method m { x:: return[Integer]: 3 } }" ==
  module "NewspeakNext class A { } { method m { x:: return } }"
-- `return` begins no binary operand; the other reserved words name a
-- generic keyword sent with no receiver, as in Newspeak3.
#guard module "NewspeakNext class A { } { method m { a - return } }" == .thrown .nextMethod
#guard ["self", "super", "outer", "true", "false", "nil"].all fun word =>
  accepted s!"NewspeakNext class A \{ } \{ method m \{ {word}[Integer]: 3 } }"
#guard module "NewspeakNext class A { } { method m: return { } }" == .thrown .reservedWord
#guard module "NewspeakNext class A { | return = 1. | } { }" == .thrown .reservedWord
#guard accepted "class A = () ( m = ( | return | return:: 1. ^return ) )"

-- NewspeakNext's interpolated strings (`r[syntax.next.interpolation]`):
-- an expression between each two texts, any expression, an interpolated
-- string inside one, three empty texts, a multi-line one whose
-- interpolation spans lines; refused without its expression or with
-- anything but its `)` after it.
#guard accepted "NewspeakNext class A { } { method m: x { return \"x = \\(x)!\" } }"
#guard accepted "NewspeakNext class A { } { method m { return '\\(a foo: 1; bar)\\(b:: 2)' } }"
#guard accepted "NewspeakNext class A { } { method m { return \"a\\(\"b\\(c)d\")e\" } }"
#guard accepted "NewspeakNext class A { } { method m { return \"\"\"\n    a \\(x\n foo) b\n    \"\"\" } }"
#guard module "NewspeakNext class A { } { method m { return 'a\\()b' } }" == .thrown .nextInterpolation
#guard module "NewspeakNext class A { } { method m { return 'a\\(x 3)b' } }" == .thrown .nextInterpolation
#guard module "NewspeakNext class A { } { method m { return 'a\\(x. y)b' } }" == .thrown .nextInterpolation
-- An interpolated string opens a level, as every primary does, and its
-- expressions' primaries nest inside it: 127 interpolated strings
-- around a name are 128 levels, 128 are 129.
#guard accepted s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 127 "'\\("}x{repeated 127 ")'"} } }"
#guard module s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 128 "'\\("}x{repeated 128 ")'"} } }" ==
  .thrown .nestingLimit

-- A NewspeakNext clause's parenthesized receiver
-- (`r[syntax.next.inheritance-clause.parenthesized]`), after `extends`,
-- after `with` and in an object literal's clause, which the gap refuses
-- first; refused without its expression, its `)` or its name.
#guard accepted "NewspeakNext class W extends (platform ui) Panel { } { }"
#guard accepted "NewspeakNext class A extends S with (mixins at: 1) M[T] new: 1 { } { }"
#guard accepted "NewspeakNext class A extends (a) S with (b) M. "
#guard module "NewspeakNext class W extends () Panel { } { }" ==
  .thrown .nextInheritanceClauseParenthesized
#guard module "NewspeakNext class W extends (a b { } { }" ==
  .thrown .nextInheritanceClauseParenthesized
#guard module "NewspeakNext class W extends (a b) { } { }" ==
  .thrown .nextInheritanceClauseParenthesized
#guard module "NewspeakNext class A { } { method m { return object extends (a) P { } { } } }" ==
  .thrown .gapObjectLiteral

-- NewspeakNext's types (`r[syntax.next.type]`,
-- `r[syntax.next.type-parameters]`, `r[syntax.next.where-clause]`,
-- `r[syntax.next.closing-angle]`): a tuple type in brackets, a block
-- type in braces, a bound after `satisfies`, and every closing `>` a
-- token of its own, a binary selector that begins with one refused.
#guard accepted "NewspeakNext class A { } { method m: p <[A. B]> -> <{:A | R}> { return p } }"
#guard accepted "NewspeakNext class A { } { method m -> <{}> { } method n -> <[]> { } }"
#guard accepted "NewspeakNext class A[K satisfies Comparable, V] { } { }"
#guard accepted "NewspeakNext class A { } { class Inner[satisfies satisfies satisfies] { } { } }"
#guard accepted "NewspeakNext class A { } { class Inner <[K, V]> { } { } }"
#guard accepted "NewspeakNext class A { } { method m: p <T> where { E satisfies B:: arg 1 } { return p } }"
#guard accepted "NewspeakNext class A { | x <Integer> = 1. | } { }"
#guard accepted "NewspeakNext class A { } { method m { return <x: <y: 1> > } }"
#guard module "NewspeakNext class A { | x <Integer>= 1. | } { }" == .thrown .nextClosingAngle
#guard module "NewspeakNext class A { | x <T>| } { }" == .thrown .nextClosingAngle
#guard module "NewspeakNext class A { } { method m { return <x: <y: 1>> } }" == .thrown .nextClosingAngle
#guard module "NewspeakNext class A <[K]>= { } { }" == .thrown .nextClosingAngle
#guard module "NewspeakNext class A[K <: C] { } { }" == .thrown .nextTypeParameters
#guard module "NewspeakNext class A { } { method m: p <T> where { E <: B:: arg 1 } { } }" ==
  .thrown .nextWhereClause
#guard module "NewspeakNext class A { } { method m: p <[A. B}> { } }" == .thrown .nextType
#guard module "NewspeakNext class A { } { method m: p <[:A | R]> { } }" == .thrown .nextType
#guard module "NewspeakNext class A { } { method m: p <{:at:}> { } }" == .thrown .nextType
#guard module "NewspeakNext class A { } { method of[{:A] { } }" == .thrown .nextType
-- Newspeak3 still splits the closing `>` (`r[syntax.closing-angle]`).
#guard accepted "class A = ( | x <Integer>= 1. | ) ( )"
#guard accepted "class A = ( ) ( m = ( ^<x: <y: 1>> ) )"
-- At the nesting limit: the innermost of 128 tuple types or block types
-- nested in one another stands at the 128th level, of 129 at the 129th.
#guard accepted s!"NewspeakNext class A \{ } \{ method m: p <{repeated 128 "["}A{repeated 128 "]"}> \{ } }"
#guard module s!"NewspeakNext class A \{ } \{ method m: p <{repeated 129 "["}A{repeated 129 "]"}> \{ } }" ==
  .thrown .nestingLimit
#guard accepted s!"NewspeakNext class A \{ } \{ method m: p <{repeated 128 "{"}A{repeated 128 "}"}> \{ } }"
#guard module s!"NewspeakNext class A \{ } \{ method m: p <{repeated 129 "{"}A{repeated 129 "}"}> \{ } }" ==
  .thrown .nestingLimit
-- NewspeakNext's bars (`r[syntax.next.vertical-bar]`,
-- `r[syntax.next.slot-section]`): a delimiter `|` is the token `|` alone
-- and a simultaneous section's the token `||`; a `||` is never two bars.
#guard accepted "NewspeakNext class A { || a = 1. b = 2. || } { }"
#guard accepted "NewspeakNext class A { || || } { method m { | | return {:x | | t | t} } }"
#guard accepted "NewspeakNext class A { } { method m { || a = 1. || return {:x | || b = x. || b} } }"
#guard accepted "NewspeakNext class A { } { method ||| o { return a || b ||| c | d } method || o { } method | o { } }"
#guard module "NewspeakNext class A { } { method m { return {:x || t | t} } }" == .thrown .nextBlock
#guard module "NewspeakNext class A { } { method m { | t || return t } }" == .thrown .nextSlotSection
#guard module "NewspeakNext class A { || a = 1. | } { }" == .thrown .nextSlotSection
#guard module "NewspeakNext class A { } { method m { || return 1 } }" == .thrown .nextSlotSection
#guard module "NewspeakNext class A { } { method m { return {:x | || x + 1} } }" == .thrown .nextSlotSection
#guard module "NewspeakNext class A { | | a | | } { }" == .thrown .nextClassBody
#guard module "NewspeakNext class A { } { method m { | | a | | return a } }" == .thrown .nextMethod
-- Newspeak3 still reads a `||` where a `|` is expected as two bars
-- (`r[syntax.vertical-bar]`).
#guard accepted "class A = ( | | a = 1. | | ) ( m = ( ^[:x || t | t] ) )"
-- At the end of input, where a bar ends something.
#guard module "NewspeakNext class A { || a = 1." == .thrown .nextSlotSection
#guard module "NewspeakNext class A { | a" == .thrown .nextSlotSection
#guard module "NewspeakNext class A { } { method m { return {:x" == .thrown .nextBlock
#guard module "NewspeakNext class A { } { method m { || a ||" == .thrown .nextMethod
-- At the nesting limit, in a simultaneous section's initializer: 127
-- parentheses and the number they hold stand at the 128th level, 128 at
-- the 129th.
#guard accepted s!"NewspeakNext class A \{ || a = {repeated 127 "("}1{repeated 127 ")"}. || } \{ }"
#guard module s!"NewspeakNext class A \{ || a = {repeated 128 "("}1{repeated 128 ")"}. || } \{ }" ==
  .thrown .nestingLimit
#guard accepted (s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 127 "{:x | || a = "}" ++
  s!"1{repeated 127 ". || a}"} } }")
#guard module (s!"NewspeakNext class A \{ } \{ method m \{ return {repeated 128 "{:x | || a = "}" ++
  s!"1{repeated 128 ". || a}"} } }") == .thrown .nestingLimit

-- Nested parts that more than one alternative begins with, read once by
-- the memoized interpreter (`PegMemo.lean`) and 2 to the depth times
-- without it: block types, a keyword term's type factor and a type
-- term's being the same, 128 deep and 129, and with keywords; a setter
-- bound over them, a setter term's type factor and a type term's alike;
-- a simultaneous slot section and an empty one, both reading the code
-- after `||`, 127 deep and 128; and a class declaration's two labeled
-- alternatives, both reading a body refused deep inside.
#guard accepted (typedParameter s!"{repeated 128 "[: "}A{repeated 128 "]"}")
#guard module (typedParameter s!"{repeated 129 "[: "}A{repeated 129 "]"}") ==
  .thrown .nestingLimit
#guard accepted (typedParameter s!"{repeated 128 "[: "}A{repeated 128 " k: A]"}")
#guard module (typedParameter s!"{repeated 129 "[: "}A{repeated 129 " k: A]"}") ==
  .thrown .nestingLimit
#guard accepted
  s!"class A = () ( m: p <A> where \{ T <: {repeated 128 "[: "}A{repeated 128 "]"} | {repeated 128 "[: "}A{repeated 128 "]"} x:: arg 1 } = ( ^p ) )"
#guard module
    s!"class A = () ( m: p <A> where \{ T <: {repeated 129 "[: "}A{repeated 129 "]"} x:: arg 1 } = ( ^p ) )" ==
  .thrown .nestingLimit
#guard accepted (inMethod s!"^{repeated 127 "[ || x = "}1{repeated 127 ". y ]"}")
#guard module (inMethod s!"^{repeated 128 "[ || x = "}1{repeated 128 ". y ]"}") ==
  .thrown .nestingLimit
#guard module s!"class A = () ( {repeated 127 "class C = p = S () ( "}m = ( ){repeated 127 " ) ()"} )" ==
  .thrown .instanceSide

/-! An instance side's member that begins `[accessModifier] "class"
name` is a nested class (`r[syntax.instance-side]`): a method that
begins so is refused there and accepted on a class side, and a method
named `class`, which no name follows, is accepted. -/

#guard module "class A = () ( class where { T :: receiverType } = ( ^1 ) )" ==
  .thrown .classDeclaration
#guard module "class A = () ( public class where { T :: receiverType } = ( ^1 ) )" ==
  .thrown .classDeclaration
#guard accepted "class A = () () : ( class where { T :: receiverType } = ( ^1 ) )"
#guard accepted "class A = () ( class = ( ^1 ) )"
#guard accepted "class A = () ( class: x = ( ^1 ) )"
#guard accepted "class A = () ( public class = ( ^1 ) )"
#guard accepted "class A = () ( class where = () () )"
#guard accepted "class A = () ( foo where { T :: receiverType } = ( ^1 ) )"

/-! The instance side's `!([accessModifier] "class" name)` before its
lazy slot or method writes the nested class's commitment as a predicate
(`r[syntax.instance-side]`) and changes no input's result: where it
fails, `nestedClass` has succeeded or thrown already. The table without
it answers every member shape as the table does. -/

/-- The table with the instance side written without its predicate. -/
def tableWithoutCommitment (dialect : Dialect) : Nonterminal → PegExpression
  | .instanceSide =>
    .star (.choice [.rule .nestedClass, .labeledChoice [.rule .lazySlot, .rule .method]])
  | other => grammarTable dialect other

/-- A module parsed as `parse` does, over `tableWithoutCommitment`. -/
def moduleWithoutCommitment (text : String) : ParseResult :=
  match FormalModel.Lexical.lex (dialectOfText text) text with
  | .ok pieces =>
    let tokens := tokensOf text pieces
    let dialect := moduleDialect tokens
    let table := tableWithoutCommitment dialect
    let terminals := tokens.toArray
    let (alternatives, labeled) := (table .compilationUnit).alternativesOf
    match step table grammarRank grammarTop terminals dialect .compilationUnit alternatives labeled
        (inputWeight tokens) [] 0 none ⟨[], 0⟩ (inputWeight tokens) 0 with
    | .success tree rest _ =>
      match rest.input terminals with
      | [last] =>
        if last.kind == .endOfInput then
          match firstCondition dialect tree with
          | some rule => .thrown rule
          | none => .success tree [last]
        else .thrown .compilationUnit
      | _ => .thrown .compilationUnit
    | .failure => .thrown .compilationUnit
    | .thrown rule => .thrown rule
  | .error _ => .failure

/-- Instance-side members of every shape the predicate tells apart: a
nested class with and without an access modifier, refused ones among
them, methods and lazy slots that begin with `class`, an access
modifier, `lazy` or a name, and a member that is neither. -/
def memberShapes : List String :=
  ["class B = () ()", "public class B = () ()", "private class B = Object () ()",
    "class B = p ()", "public class B", "class B", "class where = () ()",
    "class class = () ()", "class public = () ()", "protected class lazy = () ()",
    "class where { T :: receiverType } = ( ^1 )",
    "public class where { T :: receiverType } = ( ^1 )",
    "private class where { T :: receiverType } = ( ^1 )",
    "class = ( ^1 )", "class: x = ( ^1 )", "public class = ( ^1 )",
    "public class: x = ( ^1 )", "class + x = ( ^1 )", "public public class B = () ()",
    "lazy x = 1.", "lazy public x = 1.", "public lazy x = 1.", "lazy public = 1.",
    "lazy where { T :: receiverType } = ( ^1 )", "lazy = ( ^1 )", "public = ( ^1 )",
    "foo = ( ^1 )", "public foo = ( ^1 )", "foo where { T :: receiverType } = ( ^1 )",
    "x = 1.", "| x |", "^1"]

#guard memberShapes.all fun member =>
  let text := s!"class A = () ( {member} )"
  let twice := s!"class A = () ( m = ( ) {member} n = ( ) )"
  module text == moduleWithoutCommitment text && module twice == moduleWithoutCommitment twice

/-! ## A selector no lexer reads

The binary selector `>=(1)):` is crafted: the lexical rules never read a
bracket or a `:` as a selector's character. Read at a closing `>` as the
`>` and what the lexical rules read from the rest, it would end the type
of `m: x <T` with the method body `= (1)` and the instance side's `)`,
and its `:` would open a class side, so that the class declaration's
reading through the factory `= p` would be followed by `:` where the
reference parser reads the declaration without its factory
(`docs/design/formal-model.md`, "The two splits"). The closing `>`'s
split refuses a rest holding a kind no selector's characters are read
as, so no reading through the factory exists, and what the reference
parser accepts is the declaration without it. -/

/-- `class A = p = ( 1 ) ( m: x <T ⟪>=(1)):⟫ ( 1 ) ) ( )`, the binary
selector `>=(1)):` crafted. -/
def craftedSelectorTokens : List GrammarToken :=
  [⟨.classWord, "class", 0, 5, false⟩, ⟨.identifier, "A", 6, 7, false⟩,
    ⟨.equals, "=", 8, 9, false⟩, ⟨.identifier, "p", 10, 11, false⟩,
    ⟨.equals, "=", 12, 13, false⟩, ⟨.leftParenthesis, "(", 14, 15, false⟩,
    ⟨.decimalNumber, "1", 16, 17, false⟩, ⟨.rightParenthesis, ")", 18, 19, false⟩,
    ⟨.leftParenthesis, "(", 20, 21, false⟩, ⟨.keyword, "m:", 22, 24, false⟩,
    ⟨.identifier, "x", 25, 26, false⟩, ⟨.lessThan, "<", 27, 28, false⟩,
    ⟨.identifier, "T", 28, 29, true⟩, ⟨.binarySelector, ">=(1)):", 30, 37, false⟩,
    ⟨.leftParenthesis, "(", 38, 39, false⟩, ⟨.decimalNumber, "1", 40, 41, false⟩,
    ⟨.rightParenthesis, ")", 42, 43, false⟩, ⟨.rightParenthesis, ")", 44, 45, false⟩,
    ⟨.leftParenthesis, "(", 46, 47, false⟩, ⟨.rightParenthesis, ")", 48, 49, false⟩,
    ⟨.endOfInput, "", 49, 49, true⟩]

/-- The crafted selector. -/
def craftedSelector : GrammarToken := ⟨.binarySelector, ">=(1)):", 30, 37, false⟩

/-- The closing `>` does not split the crafted selector: its rest would
hold brackets and a `:`. -/
-- spec: syntax.closing-angle
theorem craftedSelector_unsplit (dialect : Dialect) :
    splitClosingAngle dialect craftedSelector = none := by
  cases dialect <;> decide +kernel

/-- So no derivation reads a closing `>` from it: the reading through
the factory, which ended the type there, does not derive. -/
-- spec: syntax.closing-angle
theorem craftedSelector_unread {after : List GrammarToken} {later : List GrammarToken}
    {token : GrammarToken} {dialect : Dialect} :
    ¬ Matches dialect .closingAngle (craftedSelector :: later) after token := by
  intro matched
  cases matched with
  | whole accepted => simp [Terminal.accepts, craftedSelector] at accepted
  | closingAngleSplit split => simp [craftedSelector_unsplit] at split

/-- Whether a compilation unit's tree reads its class declaration
without the factory. -/
def withoutFactoryAtRoot : DerivationTree → Bool
  | .node .compilationUnit 0 (.cons (.node .classDeclaration 1 _) _) => true
  | _ => false

-- The reference parser reads the declaration without its factory, the
-- crafted selector a binary operator of the class header's expression.
#guard match parse .newspeak3 .compilationUnit craftedSelectorTokens with
  | .success tree [last] => withoutFactoryAtRoot tree && last.kind == .endOfInput
  | _ => false

end FormalModel.Grammar.PegExamples
