import FormalModel.Grammar.Admissible
import FormalModel.Grammar.Examples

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

/-- A module's text, lexed and parsed in the dialect its language id
selects; a text the lexer refuses answers a plain failure, which no
check here expects. -/
def module (text : String) : ParseResult :=
  match FormalModel.Lexical.lex text with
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

end FormalModel.Grammar.PegExamples
