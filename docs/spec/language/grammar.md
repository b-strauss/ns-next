# Grammar

How the tokens of the lexical structure form a module. The grammar is
written over tokens, and each rule's productions stand in two blocks:
first the grammar, each production written `nonterminal → …`, then the
parsing expression grammar that reads it, each written `nonterminal ←
…` ([`syntax.peg`](#r-syntax.peg)); throughout this book `→` marks a
production read as a context-free grammar reads it and `←` one read as
a parsing expression grammar reads it, the lexical structure's among
them, and a production quoted from Bracha's specification keeps his
arrow, `→`, though his grammar is a parsing expression grammar. A
quoted `"x"` is the token spelled `x`, a lowercase name is a production
or a named predicate, `[x]` is optional, `x*` is any number of `x` and
`x+` one or more, `!x` derives nothing and holds only where `x` does
not begin the tokens from there, `&x` derives nothing and holds only
where it does -- the `x` of either read as the block it stands in reads
it, so that in the grammar a predicate is a condition on the tokens that
follow, which needs no parsing expression grammar --, the predicates
`messageBegins` and `operandBegins` are named and defined once, in both
blocks ([`syntax.super`](#r-syntax.super)), `x ~ y` is `x` followed by `y` with
`y`'s first token touching `x`'s last -- no whitespace and no comment
between them --, `~ y` alone is `y` with its first token touching the
token before it, so that `x (~ y)*` is `x` followed by any number of
`y`, each touching the token before it, `x but not y` derives what `x`
derives except where `y` derives the same tokens, `empty` derives
nothing, and `identifier`, `keyword`, `setterKeyword`, `binarySelector`,
`decimalNumber`, `radixNumber`, `string` and `symbol` are the tokens of
[Lexical structure](lexical-structure.md), a decimal number without its
sign, which the grammar reads as a `-` joined to it
([`syntax.literal.number`](#r-syntax.literal.number)), and `end` is the
end of the input. `closingAngle` is a `>`, or in Newspeak3 the first
`>` of a binary selector that begins with one
([`syntax.closing-angle`](#r-syntax.closing-angle),
[`syntax.next.closing-angle`](#r-syntax.next.closing-angle)), and
`expectedBar`
a `|`, or in Newspeak3 the first `|` of a `||`
([`syntax.vertical-bar`](#r-syntax.vertical-bar),
[`syntax.next.vertical-bar`](#r-syntax.next.vertical-bar)). `name` is an identifier --
a reserved word among them, which is lexed as one
([`lex.reserved-words`](lexical-structure.md#r-lex.reserved-words)) and
which [`syntax.reserved-word`](#r-syntax.reserved-word) refuses where it
would name something, a condition on the derived tree rather than on
the derivation -- or one of the words with tokens of their own
([`syntax.unreserved-word`](#r-syntax.unreserved-word)), and
`reservedWord` is one of `"self"`, `"super"`, `"outer"`, `"true"`,
`"false"` and `"nil"`, and NewspeakNext's `nextReservedWord` one of
those and `"return"`
([`lex.next.reserved-words`](lexical-structure.md#r-lex.next.reserved-words)).
A production that differs between the dialects
is written for each, marked with its name, `compilationUnit (Newspeak3)
→ …` ([`syntax.dialect`](#r-syntax.dialect)).

## How the grammar is read

r[syntax.peg]
The grammar, the productions written with `→`, says which modules there
are, read as a context-free grammar reads its productions: an optional
part `[x]` present or absent, a repetition `x*` or `x+` taken any number
of times, any alternative of `a | b`, and a predicate `!x` or `&x`
holding where no beginning of the tokens from that point, or some, is a
sequence `x` derives, `x` read so too: a condition on the tokens that
follow, each the same condition the parsing expression grammar's
predicate written alike asks. A module is a sequence of tokens that
`compilationUnit` derives, followed by the end of input, whose derived
tree breaks none of the conditions this chapter states on it -- a reserved
word where a name stands
([`syntax.reserved-word`](#r-syntax.reserved-word)), the nesting limit
([`syntax.nesting-limit`](#r-syntax.nesting-limit)), and the others its
rules name, among them that the class declaration's and the slot section's
second alternative stand only where their first derives nothing within the
nesting limit ([`syntax.class-declaration`](#r-syntax.class-declaration),
[`syntax.slot-section`](#r-syntax.slot-section)). Where the
parsing expression grammar's order, a predicate or a greedy part decides
what a module is, the grammar states the decision as a predicate of the
alternative it decides or as such a condition; where they decide only
which rule a refusal names, the grammar leaves them out.

The parsing expression grammar, the productions written with `←`, reads
the grammar's modules: it accepts exactly the modules the grammar
derives, with the one tree the grammar derives for each, and names the
rule a refusal is refused under. An optional part
`[x]` is taken whenever it matches and is never retried as absent; a
repetition `x*` or `x+` takes as many as match; of alternatives `a | b`
the first that matches in full wins. A not-predicate `!x` consumes no
token and succeeds only where `x` does not match at that point, an
and-predicate `&x` consumes none and succeeds only where `x` matches; a joined
sequence `x ~ y` is the sequence `x y` that fails where a whitespace or a
comment stands between the two, and in `x (~ y)*` each `y` is so joined to
the token before it, the repetition ending at the first that is not. Where
a production could be read two ways, the production written first is tried
in full and the other only when it fails. `level(x)` reads `x` one level
of the nesting limit deeper, and `opensLevel(x)` reads `x` and puts what
follows it in its production one level deeper
([`syntax.nesting-limit`](#r-syntax.nesting-limit)). A module whose
tokens the production `compilationUnit` does not derive, followed by the
end of input, is refused.

A refusal names a rule of this chapter, its label, as Maidl, Medeiros,
Mascarenhas and Ierusalimschy's labeled failures name one ("Error
reporting in Parsing Expression Grammars", Science of Computer
Programming, 2016). `e^r` is a throw: where `e` fails at that point, the
parse ends there and is refused under the rule `r`, and no alternative,
optional part or repetition around it tries anything else, nor does a
not-predicate turn it into a success; only a labeled choice catches it.
`p1 /{L} p2` is a labeled choice: where `p1` derives, its derivation
stands; where `p1` fails without a label, `p2` is tried, as in `p1 | p2`;
where `p1` throws a label of `L`, `p2` is tried, its derivation standing
where it derives, and where it fails or throws, the refusal is `p1`'s
label -- a variant of the paper's choice, which answers `p2`'s outcome
there. `p1 /{L} p2 /{L} p3` is `p1 /{L} (p2 /{L} p3)`. A predicate that
only restates a commitment -- an optional part's greedy one,
`!accessModifier slotName` beside `accessModifier slotName^r`, or a
nested class's, `!([accessModifier] "class" name)` before an instance
side's other members ([`syntax.instance-side`](#r-syntax.instance-side))
-- keeps the labels from deciding what the commitment would. Every
choice whose first alternative can throw a label while a later
alternative can still derive is written as a labeled choice, `L` the
labels that can be thrown beneath its first alternative; every other
throw stands only where no alternative, optional part or repetition
around it could derive the input in its place. So the labels change no
module's derivation, only the rule a refusal names. A module the grammar
refuses where no label is thrown is refused under the start symbol's
rule, `syntax.compilation-unit`, and a code body standing alone
([`syntax.code-body`](#r-syntax.code-body)) under `syntax.code-body`. A
side condition on the derived tree -- a reserved word where a name stands,
an unknown language id, a module's class with an access modifier, a radix
number's digits -- is refused under its own rule and decides no choice. A
failure to derive is refused before any condition: where the tokens do
not derive, the refusal is the label the grammar throws, a labeled
choice's first label, or the start symbol's rule, whatever condition the
tokens read so far break; where they derive, the refusal is the condition
the derived tree breaks first in the text, the one whose token comes
first, and where it breaks none, the module is accepted. The nesting
limit ([`syntax.nesting-limit`](#r-syntax.nesting-limit)) is no condition
on a derived tree but a throw: entering a 129th level throws
`syntax.nesting-limit`, at the point the rule names, which a labeled
choice catches as it catches every label thrown beneath its first
alternative, and no ordered choice, optional part or repetition does.

r[syntax.whitespace-free]
Whitespace and comments never appear in a production: they only separate
tokens ([`lex.whitespace`](lexical-structure.md#r-lex.whitespace)). A
production that Bracha writes with `whitespace` after a word --
`accessModifier`, `lazyModifier` -- is the word alone, so `| public= 1. |`
and `| public = 1. |` are the same tokens and are refused alike (Bracha
§6.3.3 and §6.3.4; see the appendix).

r[syntax.reserved-word]
A reserved word
([`lex.reserved-words`](lexical-structure.md#r-lex.reserved-words)) may
not name a parameter, a block parameter, a slot or a temporary, a class, a
superclass, an enclosing class after `outer` -- in a superclass clause and
in an outer send, `outer nil bar` --, a type parameter or a method, may
not be the target of a setter send (`nil:: 3`), and may not stand as a
unary message's selector (`3 nil`, `3 printString; self`), a superclass
clause's among them (`class A = Object self ( ) ( )`). The places of a
type take one as Bracha's canonical grammar does, as any identifier: a
type primary's name, `<Integer | nil>` ([`syntax.type`](#r-syntax.type)),
a where clause entry's name, `where { nil:: arg 1 }`, and the unary
selector of its message form, `where { R:: self message of (arg 1) }`
([`syntax.where-clause`](#r-syntax.where-clause)); and so does a generic
keyword's name, which is a keyword's, as a keyword that begins with one
is, `self nil[Integer]: 3`
([`syntax.generic-keyword`](#r-syntax.generic-keyword)).
NewspeakNext's reserved word `return`
([`lex.next.reserved-words`](lexical-structure.md#r-lex.next.reserved-words))
is refused in the places of a name alone -- a parameter, a block
parameter, a slot or a temporary, a class, a superclass, an enclosing
class after `outer`, a type parameter and a setter send's target,
`| return |`, `{:return | 1}`, `return:: 3` -- and is a name where a
selector stands, so that `method return { … }` and `e return` are
accepted; at a statement's start it begins a return
([`syntax.next.return`](#r-syntax.next.return)), and anywhere else an
expression stands, a keyword's argument or a parenthesized expression,
it is no primary and is refused under the rule of what encloses it
([`syntax.primary`](#r-syntax.primary)).
Each such use is refused naming what the word may not be:
``  `nil` is a reserved word and cannot name a parameter (§4.1) ``. A
keyword that merely begins with a reserved word, `ifNil:` or `selfish:`,
is no reserved word. The refusal is a condition on the tree the grammar
derived, as Bracha's grammar, whose names are any identifier, leaves it
to his compiler: a reserved word where a name stands is an error, never a
reason to read the tokens another way. Where
[`syntax.peg`](#r-syntax.peg) chooses between two readings, the choice
is decided by derivation alone, and the word is refused in the reading
chosen: `class A = p = nil () ()` has the factory `= p` and the
superclass `nil`, and is refused for `nil`
([`syntax.class-declaration`](#r-syntax.class-declaration)).

r[syntax.unreserved-word]
`class`, `public`, `protected`, `private` and `lazy` are names wherever
the grammar takes an identifier -- a name read, written or sent, a
parameter, a block parameter, a class, a superclass clause's receiver,
`outer`'s class name, the language id -- where such a word is read as
a name and then refused as an unknown id
([`syntax.language-id.unknown`](#r-syntax.language-id.unknown)). Where
such a word could also begin
a declaration, [`syntax.peg`](#r-syntax.peg) decides: an access modifier's
word standing first in a slot or a method is the modifier, so it names a
slot, a temporary or a method only behind one -- `| public public = 1. |`
and `public private = ( ^1 )` are accepted, `| public |` and
`public = ( ^1 )` are refused; and a member of an instance side that
begins `[accessModifier] class name` is a nested class
([`syntax.instance-side`](#r-syntax.instance-side)).

r[syntax.nesting-limit]
Primaries, class declarations, chains of setter keywords, pattern
literals and types -- a block type, a tuple type, a type in
parentheses or type arguments inside another
([`syntax.type`](#r-syntax.type)), and an inference expression in
another ([`syntax.where-clause`](#r-syntax.where-clause)) -- nest
together at most 128 deep: each of them opens one level of one depth,
whichever of them encloses it, so that a parser reading them by
recursion never recurses more than 128 levels. A level is entered where
its reading is committed: a primary's wherever an expression is read --
as a statement, which begins at no `]`, `)`, `.` or end of input, as a
class header's initializer, which begins at no `)`, `.` or end of input
-- in NewspeakNext a statement begins at no `}`, `)`, `.` or end of
input and a class header's initializer at no `}`, `.` or end of input
--
as a tuple's element, which begins at no `}`, `]`, `)` or end of input,
and after a `(`, an interpolation's head or middle, a keyword, a
binary operator, a setter keyword, a `^` -- NewspeakNext's `return` --,
an initializer's `=` or `::=` -- before its first token is looked at; a
nested class's at `[accessModifier] class name`; a pattern's at its `<`;
a block type's, a tuple type's, a parenthesized type's and type
arguments' at their `[`, `{`, `(` or `[`; an inference expression's
where it stands; and a setter keyword's where it is read. A generic
keyword pattern, whose type arguments open a level where a unary
pattern's type parameters open none, is the first alternative of a
labeled choice ([`syntax.message-pattern`](#r-syntax.message-pattern)),
so that its throw at those type arguments refuses only where the unary
pattern does not derive. Entering a 129th level is refused, a throw of
this rule
([`syntax.peg`](#r-syntax.peg)), naming the kind whose level exceeds
the limit, `expression nested too deeply`, `class nesting too deep`,
`pattern nested too deeply` or `type nested too deeply`. A chain of messages,
`a b c + d …`, is not a nesting in this sense: every length of it is
accepted, nor is a type expression's chain of terms, `<A | B | C …>`.

## Modules

r[syntax.compilation-unit]
A module is one compilation unit: an optional language id, an optional
class category, and one class declaration, the module's class. Nothing
may follow it but whitespace and comments:
`unexpected tokens after the top-level class`.

<!-- generated: syntax.compilation-unit -->
```text
compilationUnit (Newspeak3) → !"NewspeakNext" languageId [classCategory] classDeclaration
                            | !(("class" | accessModifier) &(classCategory | [accessModifier] "class" name)) [classCategory] classDeclaration
compilationUnit (NewspeakNext) → &"NewspeakNext" languageId [classCategory] classDeclaration
languageId → ("class" | accessModifier) &(classCategory | [accessModifier] "class" name)
           | !("class" | accessModifier) name
classCategory → string
```

```text
compilationUnit (Newspeak3) ← !"NewspeakNext" [languageId] [classCategory] classDeclaration
compilationUnit (NewspeakNext) ← &"NewspeakNext" [languageId] [classCategory] classDeclaration
languageId ← ("class" | accessModifier) &(classCategory | [accessModifier] "class" name)
           | !("class" | accessModifier) name
classCategory ← string
```
<!-- end generated -->

r[syntax.language-id]
The language id names the dialect the module is written in, as Bracha
§8.1 says it "identifies which language the compilation unit is written
in" ([`syntax.dialect`](#r-syntax.dialect)): `Newspeak3`, and a module
without a language id, select the dialect Newspeak3; `NewspeakNext`
selects the dialect NewspeakNext. The id is optional, where Bracha §8.1
requires it; see the appendix. The class category is optional too and
has no meaning: a module with one and the same module without it are the
same program. Because `class` and the access modifiers are names, a
leading `class`, `public`, `protected` or `private` is the language id
exactly when a class category or a class declaration follows it, and
begins the class declaration otherwise: `class class = () ()` declares
the class named `class`, while `class class Root = () ()` reads `class`
as its language id and is refused
([`syntax.language-id.unknown`](#r-syntax.language-id.unknown)).

r[syntax.language-id.unknown]
A language id other than `Newspeak3` and `NewspeakNext` is refused:
`Newspeak2 class Root = () ()`, `NewspeakNxt class Root = () ()`.

r[syntax.dialect]
Every production of this chapter holds in both dialects, Newspeak3 and
NewspeakNext, unless it is written for each dialect, a production marked
`(Newspeak3)` and one marked `(NewspeakNext)`, each holding in its
dialect alone. The two dialects' grammars differ exactly where a rule
of the section [NewspeakNext](#newspeaknext), a `syntax.next.*` rule,
says so, and nowhere else: the compilation unit's production, to read a
module in the dialect its language id selects -- NewspeakNext's begins
with the language id `NewspeakNext`, Newspeak3's with none or another
--; a class declaration's header without `=`, its superclass clause
after `extends`, each mixin application after `with` and a superclass
clause's receiver in parentheses; a class body's three groups in braces,
a method begun by the word `method` after its access modifier and its
body in braces without `=`, a return begun by the word `return` and a
return type after the arrow `->`, a closure in braces and a tuple
in brackets, a `[` after a name or a selector opening type arguments and
anywhere else a tuple; a block type in braces and a tuple type in
brackets, a bound after `satisfies` in a class's type parameters and a
where clause's entries, and a closing `>` that splits no token; a `|`
and a `||` each the token it is, never split; a simultaneous slot
section's delimiter; an interpolated string; an object literal, parsed
and refused as a gap; and the contextual words `method`, `extends`, `with`,
`object` and `satisfies`, each a name wherever its rule does not read
it. Every other rule of this chapter, its refusals and its nesting limit
among them, holds in both. The lexical structure
([Lexical structure](lexical-structure.md)) differs likewise exactly
where a `lex.next.*` rule says so, and the lexer reads a module in the
dialect it decides before the first token
([`lex.next.dialect`](lexical-structure.md#r-lex.next.dialect)), the
parser's. A code body the debugger evaluates at a stop is read in the
dialect of the module its frame stands in.

r[syntax.module-class-access]
The module's class takes no access modifier; only a nested class does:
`a module's class takes no access modifier; only a nested class does (§8.1)`.
Every class declaration derives an optional access modifier, the
module's class included, as Bracha's grammar has it (`classDecl →
accessModifier opt …`, `toplevelClass → classCategory classDecl`); the
refusal is a condition on the derived tree, as §8.1 states it of the
module's class, and decides no reading:
`Newspeak3 'T' public class Root = () ()` is derived and then refused.

## Class declarations

r[syntax.class-declaration]
A class declaration is an optional access modifier
([`syntax.access-modifier`](#r-syntax.access-modifier)), `class`, the
class's name, optional type
parameters ([`syntax.type-parameters`](#r-syntax.type-parameters)), the
primary factory's message pattern -- or none --, `=`, and then either a
class body, or a superclass clause followed by a class body or by mixin
applications. As Bracha §6 writes it, these are two alternatives, each
reaching to the end of the declaration: one with a message pattern and
one without. The one without a message pattern derives a declaration
only where the one with a message pattern derives no declaration within
the nesting limit ([`syntax.nesting-limit`](#r-syntax.nesting-limit)),
counted from where the declaration stands, from any prefix of the
tokens from the declaration's `class` on -- a reading with a message
pattern that nests beyond the limit is refused anyway, and does not bar
the one without: read as
[`syntax.peg`](#r-syntax.peg) reads it, the alternative with a message
pattern is tried over the whole declaration, its class body included,
and where it matches, it is kept, whatever follows. So `class Pair =
other = Object new () ()` has the binary factory `=` with the parameter
`other` and the superclass clause `Object new`. `class A = p = S foo bar
() ()`, which the first alternative does not derive -- its superclass
clause would send `S` two messages
([`syntax.inheritance-clause`](#r-syntax.inheritance-clause)) --, has
the factory `new` and the superclass clause `p = S foo bar`: the
superclass `p` sent `=` with the argument `S foo bar`; so does `class A
= p = (S) foo () ()`, whose `(S)` the first alternative takes for the
class header before `foo` stops it, with the argument `(S) foo`. `class
A = p = (S) () ()` is refused: the first alternative derives `class A
= p = (S) ()`, the factory `= p` and the header `(S)`, and the `()`
after it begins nothing that may follow a declaration. The choice is
decided by derivation alone: a reserved word where a name stands is
refused after it ([`syntax.reserved-word`](#r-syntax.reserved-word)),
so `class A = p = nil () ()` and `class A = p = (S) (self = (1)) ()`
are read with the factory `= p` and refused, the first for `nil`, the
second for `self` and for the `()` after the declaration. A declaration
without a message pattern has the factory `new`. The two alternatives
are a labeled choice ([`syntax.peg`](#r-syntax.peg)): where the first
throws a label and the second derives no declaration either, the
refusal is the first's label, so `class A = p = S foo bar + 1 () ()` is
refused at `bar`, the second message the first alternative's superclass
clause sends, though the second alternative gets as far as `+`. The
first alternative's `=` and what follows it carry no label of their own,
so where its pattern derives and no `=`, body or superclass clause
follows, the second alternative decides: `class A = Object new ( ] )
()` is refused in its class header, `class A () ()` and `class A foo ()
()` at the token after the class's name. NewspeakNext writes the header
without `=`, with `extends` before the superclass clause and `with`
before each mixin application
([`syntax.next.class-declaration`](#r-syntax.next.class-declaration)).

<!-- generated: syntax.class-declaration -->
```text
classDeclaration (Newspeak3) → [accessModifier] "class" name [classTypeParameters] messagePattern "=" inheritanceListAndOrBody
                             | [accessModifier] "class" name [classTypeParameters] "=" inheritanceListAndOrBody
classDeclaration (NewspeakNext) → [accessModifier] "class" name [classTypeParameters] [classFactory] inheritanceListAndOrBody
inheritanceListAndOrBody (Newspeak3) → classBody
                                     | inheritanceClause (classBody | mixinApplications)
inheritanceListAndOrBody (NewspeakNext) → classBody
                                        | "extends" receiverClause (classBody | ("with" receiverClause)+ ("." | classBody))
```

```text
classDeclaration (Newspeak3) ← [accessModifier] "class" name [classTypeParameters] messagePattern "=" inheritanceListAndOrBody
                               /{L} [accessModifier] "class" name [classTypeParameters] "="^syntax.class-declaration inheritanceListAndOrBody^syntax.class-declaration
classDeclaration (NewspeakNext) ← [accessModifier] "class" name [classTypeParameters] [classFactory] inheritanceListAndOrBody^syntax.next.class-declaration
inheritanceListAndOrBody (Newspeak3) ← classBody
                                     | inheritanceClause (classBody | mixinApplications)^syntax.inheritance-clause
inheritanceListAndOrBody (NewspeakNext) ← classBody
                                        | "extends" receiverClause^syntax.next.inheritance-clause (classBody | ("with" receiverClause^syntax.next.mixin-application)+ ("." | classBody)^syntax.next.mixin-application)^syntax.next.inheritance-clause
```
<!-- end generated -->

r[syntax.inheritance-clause]
A superclass clause, Bracha's inheritance clause, is an optional prefix --
`outer` and a class name, `self` or `super` -- an identifier naming the
superclass, and at most one message to it: a unary selector, a binary
message or a keyword message, whose arguments are binary or unary
expressions. A second message is refused, `a superclass clause sends at
most one message to the class it names (§6.1)`: `Object new foo` under
this rule after a class's `=`, and under
[`syntax.mixin-application`](#r-syntax.mixin-application) after a
`<:`, `class A = Object <: B foo bar ()`. The
message is a message clause (Bracha §5.4.2), which no `<-:` begins: the
clause's message selects the superclass's factory, whose initializer
runs at once on the new object (§6.3), so `class A = S <-: new ( ) ( )`
is refused under this rule, and `class A = S <: M <-: new.` under
[`syntax.mixin-application`](#r-syntax.mixin-application). An argument in
parentheses may still send asynchronously: `class A = S new: (x <-: value)
( ) ( )`. In NewspeakNext the clause follows `extends`, and `with` ends
its message
([`syntax.next.inheritance-clause`](#r-syntax.next.inheritance-clause)).

<!-- generated: syntax.inheritance-clause -->
```text
inheritanceClause → inheritancePrefix name [typeArguments] [message]
                  | !("outer" | "self" | "super") name [typeArguments] [message]
inheritancePrefix → "outer" name
                  | "self"
                  | "super"
message (Newspeak3) → name [typeArguments]
                    | binaryOperator primary unaryMessage*
                    | genericKeyword keywordArgument (keyword keywordArgument)*
                    | (keyword primary unaryMessage* binaryMessage*)+
message (NewspeakNext) → (name but not "with") [typeArguments]
                       | binaryOperator primary clauseUnaryMessage*
                       | genericKeyword clauseKeywordArgument (keyword clauseKeywordArgument)*
                       | (keyword primary clauseUnaryMessage* clauseBinaryMessage*)+
                       | "with" &"{"
```

```text
inheritanceClause ← inheritancePrefix name^syntax.inheritance-clause [typeArguments] [message]
                  | !("outer" | "self" | "super") name [typeArguments] [message]
inheritancePrefix ← "outer" name^syntax.inheritance-clause
                  | "self"
                  | "super"
message (Newspeak3) ← name [typeArguments] !":"
                    | binaryOperator primary unaryMessage*
                    | genericKeyword keywordArgument (keyword keywordArgument)*
                    | (keyword primary^syntax.primary unaryMessage* binaryMessage*)+
message (NewspeakNext) ← (name but not "with") [typeArguments] !":"
                       | binaryOperator primary clauseUnaryMessage*
                       | genericKeyword clauseKeywordArgument (keyword clauseKeywordArgument)*
                       | (keyword primary^syntax.primary clauseUnaryMessage* clauseBinaryMessage*)+
                       | "with" &"{"
```
<!-- end generated -->

r[syntax.mixin-application]
After an explicit superclass clause, one or more mixin applications may
follow, each `<:` and an inheritance clause, ended by a class body or, for
a declaration that adds no members of its own, by `.`:
`class C = S new <: M1 new <: M2 new ( … ) ( … )`, or
`class C = S new <: M new.` The clauses keep their written order.
NewspeakNext writes `with` where Newspeak3 writes `<:`
([`syntax.next.mixin-application`](#r-syntax.next.mixin-application)).

<!-- generated: syntax.mixin-application -->
```text
mixinApplications → ("<:" inheritanceClause)+ ("." | classBody)
```

```text
mixinApplications ← ("<:" inheritanceClause^syntax.mixin-application)+ ("." | classBody)^syntax.mixin-application
```
<!-- end generated -->

r[syntax.class-body]
A class body is a header in parentheses, the instance side in
parentheses, and optionally `:` and the class side in parentheses, in
Newspeak3; NewspeakNext writes the three in braces
([`syntax.next.class-body`](#r-syntax.next.class-body)). The
instance side is required, however empty: `class C = () ()`. A header
without the instance side after it is refused, ``expected the instance
side's `( ... )` after the class header (§6.3)``.

<!-- generated: syntax.class-body -->
```text
classBody (Newspeak3) → "(" classHeader ")" "(" instanceSide ")" [":" "(" classSide ")"]
classBody (NewspeakNext) → "{" classHeader "}" "{" instanceSide "}" [":" "{" classSide "}"]
```

```text
classBody (Newspeak3) ← "(" classHeader ")"^syntax.class-header "("^syntax.class-body instanceSide ")"^syntax.instance-side [":" "("^syntax.class-side classSide ")"^syntax.class-side]
classBody (NewspeakNext) ← "{" classHeader "}"^syntax.next.class-body "{"^syntax.next.class-body instanceSide "}"^syntax.next.class-body [":" "{"^syntax.next.class-body classSide "}"^syntax.next.class-body]
```
<!-- end generated -->

r[syntax.class-header]
A class header is an optional slot section, sequential or simultaneous,
and then the initializer expressions, separated by single dots, a dot
after the last one allowed. Bracha's `classComment` is a comment and so,
like every comment, no production of the grammar.

<!-- generated: syntax.class-header -->
```text
classHeader → [slotSection] [expression ("." expression)* ["."]]
```

```text
classHeader (Newspeak3) ← [slotSection] [!(")" | "." | end) expression ("." !(")" | "." | end) expression)* ["."]]
classHeader (NewspeakNext) ← [slotSection] [!("}" | "." | end) expression ("." !("}" | "." | end) expression)* ["."]]
```
<!-- end generated -->

r[syntax.instance-side]
The instance side is any number of members, each a nested class, a lazy
slot or a method, tried in that order, with nothing between them: a dot
between two members is refused, ``no `.` stands between a class's
members (§6.3)``. A member that begins `[accessModifier] class name` is
a nested class, never a lazy slot or a method: the lazy slot and the
method are read only where those words do not begin the member, the
predicate `!([accessModifier] "class" name)`, so that
`class where { T :: receiverType } = ( ^1 )` is refused on an instance
side, where it is no class declaration
([`syntax.class-declaration`](#r-syntax.class-declaration)), and is a
method on a class side ([`syntax.class-side`](#r-syntax.class-side)),
while `class = ( ^1 )` and `class: x = ( ^1 )`, where no name follows
`class`, are methods. A nested class is read past the same words, where
its level is entered
([`syntax.nesting-limit`](#r-syntax.nesting-limit)). In NewspeakNext a
method begins with the word `method` after its access modifier
([`syntax.next.method`](#r-syntax.next.method)), so that a member
without the word, `foo { }`, `class { return 1 }` or `lazy { return 1 }`, is no
member and is refused where the side's `}` is expected.

<!-- generated: syntax.instance-side -->
```text
instanceSide → (nestedClass | !([accessModifier] "class" name) (lazySlot | method))*
nestedClass → classDeclaration
```

```text
instanceSide ← (nestedClass | !([accessModifier] "class" name) (lazySlot /{L} method))*
nestedClass ← &([accessModifier] "class" name) level(classDeclaration)
```
<!-- end generated -->

r[syntax.class-side]
The class side is any number of methods, with nothing between them: a dot
between two is refused, ``no `.` stands between a class side's methods
(§6.3)``. A class side declares no slots, lazy slots or nested classes.
In NewspeakNext each of its methods begins with the word `method` as an
instance side's does ([`syntax.next.method`](#r-syntax.next.method)):
`class A {} {} : { method new: x { return self } }`.

<!-- generated: syntax.class-side -->
```text
classSide → method*
```

```text
classSide ← method*
```
<!-- end generated -->

r[syntax.access-modifier]
An access modifier is one of `public`, `protected` and `private`. It may
precede a nested class, a slot, a lazy slot and a method; one before the
module's class is derived and refused
([`syntax.module-class-access`](#r-syntax.module-class-access)).

## Slots

r[syntax.slot-section]
A slot section is a sequential one, between `|` and `|`, or a
simultaneous one, between two `|` and two `|`, each pair written `||` or
apart, `| |` ([`syntax.vertical-bar`](#r-syntax.vertical-bar)). The
simultaneous form is tried first, and the sequential one where it does
not match within the nesting limit
([`syntax.nesting-limit`](#r-syntax.nesting-limit)), counted from where
the section stands -- a simultaneous reading that nests beyond the
limit is refused anyway, and does not bar the sequential one --, so two
bars before a statement, `||` or `| |`, are an empty
sequential section: `[:x | || x + 1]` and `( | | ^1 )` have an empty
temporary section, and `( | | a = 1. | | ^a )` a simultaneous one
(Bracha §6.3.2 writes the sequential form first, which over characters
would make the simultaneous one unreachable; Bracha's canonical grammar
tries the simultaneous form first, and so does this one). The two forms
are a labeled choice ([`syntax.peg`](#r-syntax.peg)), whose refusal
where both fail, the simultaneous form's label, is never met: the
simultaneous form throws only after its two bars, and from those the
sequential form derives an empty section. So `[:x | || x + ]` is
refused where the statement `x` ends. NewspeakNext writes the
simultaneous section between two tokens `||` and the sequential one
between two `|`, the token at the section's start deciding which it is
([`syntax.next.slot-section`](#r-syntax.next.slot-section)).

<!-- generated: syntax.slot-section -->
```text
slotSection (Newspeak3) → expectedBar expectedBar slotDefinition* expectedBar expectedBar
                        | expectedBar slotDefinition* expectedBar
slotSection (NewspeakNext) → "||" slotDefinition* "||"
                           | expectedBar slotDefinition* expectedBar
```

```text
slotSection (Newspeak3) ← expectedBar expectedBar slotDefinition* expectedBar^syntax.slot-section expectedBar^syntax.slot-section
                          /{L} expectedBar slotDefinition* expectedBar^syntax.slot-section
slotSection (NewspeakNext) ← "||" slotDefinition* "||"^syntax.next.slot-section
                             /{L} expectedBar slotDefinition* expectedBar^syntax.next.slot-section
```
<!-- end generated -->

r[syntax.slot-definition]
A slot definition is an optional access modifier, the slot's name, and
then either `=` and an expression -- an immutable slot --, `::=` and an
expression -- a mutable one --, or nothing -- an uninitialized mutable
slot. The dot after an initializer is required, ``expected `.` after a
slot's initializer (§6.3.2)``; after an uninitialized slot it is optional.

<!-- generated: syntax.slot-definition -->
```text
slotDefinition → accessModifier slotName [("=" | "::=") expression "." | "."]
               | !accessModifier slotName [("=" | "::=") expression "." | "."]
slotName → name [type]
```

```text
slotDefinition ← (accessModifier slotName^syntax.slot-definition | !accessModifier slotName) [("=" | "::=") expression^syntax.slot-definition "."^syntax.slot-definition | "."]
slotName ← name [type]
```
<!-- end generated -->

r[syntax.lazy-slot]
A lazy slot is `lazy` and an access modifier in either order, or `lazy`
alone, then a slot's name, `=` or `::=`, an expression and a required dot.
It is a member of the instance side, not of the header. A member is a lazy
slot only if all of that matches: `lazy lazy = 1.` is a lazy slot named
`lazy`, `lazy public public = 1.` a public one named `public`, while
`lazy = ( ^1 )` and `private lazy = ( ^1 )` are methods named `lazy`, and
`lazy public = 1.` is refused. A lazy slot and a method are a labeled
choice ([`syntax.peg`](#r-syntax.peg)): `lazy a 1.` is refused under the
lazy slot's label, while `lazy public = 1.` and `lazy 3 = 4.`, in which
no lazy slot reaches a name and no method gets past the selector `lazy`,
are no member at all: the instance side ends before them, and the `)`
it expects there refuses them under
[`syntax.instance-side`](#r-syntax.instance-side).

<!-- generated: syntax.lazy-slot -->
```text
lazySlot → "lazy" !accessModifier slotName ("=" | "::=") expression "."
         | "lazy" accessModifier slotName ("=" | "::=") expression "."
         | accessModifier "lazy" slotName ("=" | "::=") expression "."
```

```text
lazySlot ← ("lazy" [accessModifier] | accessModifier "lazy") slotName ("=" | "::=")^syntax.lazy-slot expression^syntax.lazy-slot "."^syntax.lazy-slot
```
<!-- end generated -->

## Methods

r[syntax.method]
A method is an optional access modifier, a message pattern, `=`, and the
method's code body in parentheses, in Newspeak3; NewspeakNext writes the
word `method` after the access modifier and the body in braces and no
`=` ([`syntax.next.method`](#r-syntax.next.method)). A method whose body is not closed is
refused, ``expected `)` to end the method body``.

<!-- generated: syntax.method -->
```text
method (Newspeak3) → accessModifier messagePattern "=" "(" codeBody ")"
                   | !accessModifier messagePattern "=" "(" codeBody ")"
method (NewspeakNext) → accessModifier "method" messagePattern "{" codeBody "}"
                      | !accessModifier "method" messagePattern "{" codeBody "}"
```

```text
method (Newspeak3) ← [accessModifier] messagePattern "=" "(" codeBody ")"^syntax.method
method (NewspeakNext) ← [accessModifier] "method" messagePattern^syntax.next.method "{"^syntax.next.method codeBody "}"^syntax.next.method
```
<!-- end generated -->

r[syntax.message-pattern]
A message pattern is one or more keywords, each with a parameter, the
first keyword optionally a generic one
([`syntax.generic-keyword`](#r-syntax.generic-keyword)); or a binary
selector and one parameter -- any binary selector, `||`, `=`, `<` and
`->` included; or a unary selector, optionally with type parameters
([`syntax.type-parameters`](#r-syntax.type-parameters)). A setter keyword
never begins a message pattern. A parameter is an identifier with an
optional type ([`syntax.type`](#r-syntax.type)). After the selector and
its parameters come an optional return type and an optional where clause
([`syntax.where-clause`](#r-syntax.where-clause)). The keyword forms are
tried first, so that `pick[T]: x or: y` is a keyword pattern and not the
unary `pick[T]`. The three forms are a labeled choice
([`syntax.peg`](#r-syntax.peg)): a generic keyword's type arguments open
a level of the nesting limit
([`syntax.nesting-limit`](#r-syntax.nesting-limit)) where a unary
selector's type parameters open none, so that in a class nested 128 deep
the generic form throws at `m[T]` and `m[T] = ( )` is the unary pattern.
A unary pattern is not taken where a `:` follows it, so that where no
form derives, the refusal is the keyword form's.

<!-- generated: syntax.message-pattern -->
```text
messagePattern → (keywordPattern | binaryPattern | unaryPattern) [returnType] [whereClause]
keywordPattern → genericKeywordPattern
               | (keyword parameter)+
binaryPattern → binaryOperator parameter
unaryPattern → name [selectorTypeParameters]
parameter → name [type]
```

```text
messagePattern ← (keywordPattern /{L} binaryPattern /{L} unaryPattern) [returnType] [whereClause]
keywordPattern ← genericKeywordPattern
               | (keyword parameter^syntax.message-pattern)+
binaryPattern ← binaryOperator parameter
unaryPattern ← name [selectorTypeParameters] !":" !"<"^syntax.message-pattern
parameter ← name [type]
```
<!-- end generated -->

## Type annotations

r[syntax.type-annotation]
A type annotation is accepted where Bracha's typed Newspeak writes one and
has no meaning: a program with its annotations and the same program
without them are the same program. The specification gives types no
productions, so their forms are those of Bracha's canonical type grammar
(`NewspeakGrammar.ns`, `TypedNS3Grammar`), whose production names the
productions of this section keep. An annotation stands in these places
and in no other:

- after the name of a slot, a lazy slot, a temporary or a parameter -- a
  message pattern's or a block's --, a type
  ([`syntax.type`](#r-syntax.type)): `| count <Integer> |`,
  `[:each <String> | each size]`;
- after a message pattern, a method's or a factory's, its return type,
  `^` and a type, `size ^<Integer> = ( ^0 )` -- in NewspeakNext the
  arrow `->` and a type, `method size -> <Integer> { return 0 }`
  ([`syntax.next.return-type`](#r-syntax.next.return-type)) --, and
  after that a where
  clause ([`syntax.where-clause`](#r-syntax.where-clause));
- after a class's name, its type parameters, and after a unary message
  pattern's selector, the selector's
  ([`syntax.type-parameters`](#r-syntax.type-parameters)):
  `class List[E]`, `echo[R] ^<R> = ( ^self )`;
- after the first keyword of a keyword message pattern or a keyword
  message, its type arguments
  ([`syntax.generic-keyword`](#r-syntax.generic-keyword)):
  `pick[T]: x <T> or: y <T>`, `self make[Integer]: 3`;
- type arguments after the name a superclass clause or a mixin
  application names and after its unary message,
  `class C = Box[Integer] new[Integer] () ()`
  ([`syntax.inheritance-clause`](#r-syntax.inheritance-clause)), and at a
  value after a name -- the reserved words `self`, `super`, `true`,
  `false` and `nil` included -- and after a unary message's selector,
  `Box[Integer] new`, `self foo[Integer]`
  ([`syntax.primary`](#r-syntax.primary),
  [`syntax.precedence`](#r-syntax.precedence)).

Type arguments after any other primary -- a number, a string, a
symbol, a tuple, a pattern, a block, a parenthesized expression,
`(Box)[Integer]`, `3[E]` -- are refused under the rule of what
encloses the expression, since no production lets a `[` follow it:
[`syntax.method`](#r-syntax.method) in a method's body. A type after a
unary pattern's selector, `run <Integer> = ( ^1 )`, is refused under
[`syntax.message-pattern`](#r-syntax.message-pattern).

<!-- generated: syntax.type-annotation -->
```text
returnType (Newspeak3) → "^" type
returnType (NewspeakNext) → "->" type
```

```text
returnType (Newspeak3) ← "^" type
returnType (NewspeakNext) ← "->" type^syntax.next.return-type
```
<!-- end generated -->

r[syntax.type]
A type is `<`, a type expression and `>`. A type expression is a type
term, optionally followed by `|`, `;` or `/` and a type expression, so
`<A | B | C>` is `A` and the type expression `B | C`. A type term is a
type factor followed by any number of type primaries, each applied to
what comes before it: `<JS Array[String]>` is the factor `JS` and the
primary `Array[String]`. A type factor is a type primary; a block type,
`[`, then either argument types -- each `:` and a type term -- with
optionally `|` and a result type, or an optional result type alone, and
`]`: `<[:A :B | R]>`, `<[R]>`, `<[]>`; a tuple type, `{`, type
expressions separated by single dots, none after the last, and `}`:
`<{A. B}>`, `<{}>`; or a type expression in parentheses. A name the
next argument type's `:` touches is read by the lexer as a keyword
([`lex.keyword`](lexical-structure.md#r-lex.keyword)), so a keyword
standing where an argument type's last type primary and the next
argument type's `:` stand is that name and that `:`:
`<[:Class:Symbol]>` is the block type of the argument types `Class` and
`Symbol`, as `<[:Class :Symbol]>` is. As a where clause's setter keyword
is ([`syntax.where-clause`](#r-syntax.where-clause)), this is no split
of a token: the productions take the keyword as it is. A type primary
is a name and optional type arguments, `[`, type expressions separated
by `,`, and `]`: `<List[E]>`, `<Map[K, V]>`. Its name may be a reserved
word, which the canonical grammar reads as any identifier there:
`<Integer | nil>`, `<Promise[nil, E]>`. The `,`, `/` and `|` are
the binary selector tokens and the punctuation spelled so
([`lex.binary-selector`](lexical-structure.md#r-lex.binary-selector),
[`lex.punctuation`](lexical-structure.md#r-lex.punctuation)). Nothing
else stands inside a type: `<Foo <: Bar>` and `<List<E>>` are refused.
Where a type's `>` touches the characters after it, `<Integer>=`,
[`syntax.closing-angle`](#r-syntax.closing-angle) reads it. NewspeakNext
writes a block type in braces and a tuple type in brackets
([`syntax.next.type`](#r-syntax.next.type)).

<!-- generated: syntax.type -->
```text
type → "<" typeExpr closingAngle
typeExpr → typeTerm [("|" | ";" | "/") typeExpr]
typeTerm → typeFactor typePrimary*
typeFactor → typePrimary
           | blockType
           | tupleType
           | "(" typeExpr ")"
typePrimary → name [typeArguments]
typeArguments → "[" typeExpr ("," typeExpr)* "]"
tupleType (Newspeak3) → "{" [typeExpr ("." typeExpr)*] "}"
tupleType (NewspeakNext) → "[" [typeExpr ("." typeExpr)*] "]"
blockType (Newspeak3) → "[" (nonEmptyBlockArgList | [blockReturnType]) "]"
blockType (NewspeakNext) → "{" (nonEmptyBlockArgList | [blockReturnType]) "}"
nonEmptyBlockArgList → ":" blockArgTypes ["|" blockReturnType]
blockArgTypes → keywordTerm blockArgTypes
              | typeTerm [":" blockArgTypes]
keywordTerm → keyword
            | typeFactor typePrimary* keyword
blockReturnType → typeExpr
```

```text
type (Newspeak3) ← "<" typeExpr^syntax.type closingAngle^syntax.type
type (NewspeakNext) ← "<" typeExpr^syntax.type closingAngle^syntax.next.closing-angle
typeExpr ← typeTerm [("|" | ";" | "/") typeExpr^syntax.type]
typeTerm ← typeFactor typePrimary*
typeFactor (Newspeak3) ← typePrimary
                       | &"[" level(blockType)
                       | &"{" level(tupleType)
                       | &"(" level("(" typeExpr^syntax.type ")"^syntax.type)
typeFactor (NewspeakNext) ← typePrimary
                          | &"{" level(blockType)
                          | &"[" level(tupleType)
                          | &"(" level("(" typeExpr^syntax.type ")"^syntax.type)
typePrimary ← name [typeArguments]
typeArguments ← &"[" level("[" typeExpr^syntax.type ("," typeExpr^syntax.type)* "]"^syntax.type)
tupleType (Newspeak3) ← "{" [typeExpr ("." typeExpr^syntax.type)*] "}"^syntax.type
tupleType (NewspeakNext) ← "[" [typeExpr ("." typeExpr^syntax.type)*] "]"^syntax.next.type
blockType (Newspeak3) ← "[" (nonEmptyBlockArgList | [blockReturnType]) "]"^syntax.type
blockType (NewspeakNext) ← "{" (nonEmptyBlockArgList | [blockReturnType]) "}"^syntax.next.type
nonEmptyBlockArgList ← ":" blockArgTypes ["|" blockReturnType]
blockArgTypes ← keywordTerm blockArgTypes
              | typeTerm [":" blockArgTypes]
keywordTerm ← keyword
            | typeFactor typePrimary* keyword
blockReturnType ← typeExpr
```
<!-- end generated -->

r[syntax.type-parameters]
A class's type parameters take one of two forms. Bracha §6's is `<`,
`[`, names separated by `,`, `]` and `>`: `class Map <[K, V]> new:
capacity <Integer>`. Bracha's canonical grammar's is `[`, type
parameters separated by `,`, and `]`, each a name optionally followed by
`<:` -- the mixin operator's token
([`lex.punctuation`](lexical-structure.md#r-lex.punctuation)) -- and a
bound: `class List[E]`, `class Sorted[E <: Comparable] = ( ) ( )`;
NewspeakNext writes the bound after `satisfies`
([`syntax.next.type-parameters`](#r-syntax.next.type-parameters)). A
class takes one form at most: `class M <[K]>[E] = ( ) ( )` is refused
under [`syntax.class-declaration`](#r-syntax.class-declaration), whose
`=` cannot follow the first form's list.
A unary message pattern's selector may be followed by type parameters,
`[`, names separated by `,`, and `]`, which take no bound:
`echo[R] ^<R> = ( ^self )`, while `echo[R <: Object] = ( ^self )` is
refused. The generic keyword pattern, tried first, reads the same `[` as
type arguments, which throw their label wherever these names fail, so a
selector's type parameters are refused under
[`syntax.type`](#r-syntax.type), or under the label a type inside them
throws: NewspeakNext's block or tuple type not closed by its own bracket,
`method of[{:A] { }`, under [`syntax.next.type`](#r-syntax.next.type).

<!-- generated: syntax.type-parameters -->
```text
classTypeParameters → "<" "[" name ("," name)* "]" closingAngle
                    | typeParameterDecl
typeParameterDecl → "[" typeParameter ("," typeParameter)* "]"
typeParameter (Newspeak3) → name ["<:" typeExpr]
typeParameter (NewspeakNext) → name ["satisfies" typeExpr]
selectorTypeParameters → "[" name ("," name)* "]"
```

```text
classTypeParameters (Newspeak3) ← "<" "[" name^syntax.type-parameters ("," name^syntax.type-parameters)* "]"^syntax.type-parameters closingAngle^syntax.type-parameters
                                | typeParameterDecl
classTypeParameters (NewspeakNext) ← "<" "[" name^syntax.next.type-parameters ("," name^syntax.next.type-parameters)* "]"^syntax.next.type-parameters closingAngle^syntax.next.closing-angle
                                   | typeParameterDecl
typeParameterDecl (Newspeak3) ← "[" typeParameter^syntax.type-parameters ("," typeParameter^syntax.type-parameters)* "]"^syntax.type-parameters
typeParameterDecl (NewspeakNext) ← "[" typeParameter^syntax.next.type-parameters ("," typeParameter^syntax.next.type-parameters)* "]"^syntax.next.type-parameters
typeParameter (Newspeak3) ← name ["<:" typeExpr^syntax.type]
typeParameter (NewspeakNext) ← name ["satisfies" typeExpr^syntax.type]
selectorTypeParameters ← "[" name^syntax.type ("," name^syntax.type)* "]"^syntax.type
```
<!-- end generated -->

r[syntax.where-clause]
A where clause, after a message pattern and its return type, is the
word `where`, `{`, entries separated by `,`, and `}`. An entry is a
name, optionally `<:` and a bound, `::` and an inference expression:
`where { E :: returnType of (at: message of (arg 1)) }`; NewspeakNext
writes the bound after `satisfies`
([`syntax.next.where-clause`](#r-syntax.next.where-clause)). The `::` is two
`:` tokens, the second touching the first, which the lexer reads apart
([`lex.punctuation`](lexical-structure.md#r-lex.punctuation)); a name
the `::` touches is read by the lexer as a setter keyword
([`lex.setter-keyword`](lexical-structure.md#r-lex.setter-keyword)),
so a setter keyword stands for the name it spells and the `::`: an
entry without a bound may be a setter keyword and an inference
expression, `where { R:: receiverType }`, and a bound whose last type
primary is a name the `::` touches ends in that setter keyword,
`where { E <: B:: arg 1 }`, `where { E <: A | JS B:: arg 1 }`. This is
no split of a token ([`syntax.closing-angle`](#r-syntax.closing-angle)
and [`syntax.vertical-bar`](#r-syntax.vertical-bar) name the two places
a token is split): the productions take the setter keyword as it is. The
entry's three forms are a labeled choice ([`syntax.peg`](#r-syntax.peg)).
No text begins two of them -- a bound ending in a setter keyword, a
bound before two `:` and a setter keyword alone are told apart by their
tokens -- so their order changes no derivation, and the form whose bound
ends in a setter keyword stands first: where its inference expression
fails, `where { E <: A | B:: nil }`, the refusal is the where clause's,
not the type's label the bound before two `:` throws at `B::`, and
`where { E <: A | B:: arg 1 }` is derived. An
inference expression is a message selector -- keywords, a binary
operator or a unary selector, `receiverType`,
`returnType`, `arg` and the reserved words among them, since the
canonical grammar reads a unary selector there as any identifier --
`message`, `of` and an inference
expression in parentheses; `arg` and a number, optionally `of` and an
inference expression in parentheses; `receiverType`; or `returnType`,
`of` and an inference expression in parentheses. The message form is
tried first, so that every selector may stand in it:
`where { R:: receiverType message of (arg 1) }`. The words `where`, `arg`, `of`,
`receiverType`, `returnType` and `message` are identifiers taken by
their text, as `lazy` is
([`syntax.lazy-slot`](#r-syntax.lazy-slot)). Nothing else stands in a
where clause: `where { E <: Object :: nil }` is refused.

<!-- generated: syntax.where-clause -->
```text
whereClause → "where" "{" whereClauseEntry ("," whereClauseEntry)* "}"
whereClauseEntry (Newspeak3) → name "<:" setterBound inferenceExpr
                             | name ["<:" typeExpr] ":" ~ ":" inferenceExpr
                             | setterKeyword inferenceExpr
whereClauseEntry (NewspeakNext) → name "satisfies" setterBound inferenceExpr
                                | name ["satisfies" typeExpr] ":" ~ ":" inferenceExpr
                                | setterKeyword inferenceExpr
setterBound → setterTerm
            | typeTerm ("|" | ";" | "/") setterBound
setterTerm → setterKeyword
           | typeFactor typePrimary* setterKeyword
inferenceExpr → messageInferenceExpr
              | argInferenceExpr
              | receiverTypeInferenceExpr
              | returnTypeInferenceExpr
argInferenceExpr → "arg" number ["of" "(" inferenceExpr ")"]
receiverTypeInferenceExpr → "receiverType"
returnTypeInferenceExpr → "returnType" "of" "(" inferenceExpr ")"
messageInferenceExpr → messageSelector "message" "of" "(" inferenceExpr ")"
messageSelector → keyword+
                | binaryOperator
                | name
```

```text
whereClause (Newspeak3) ← "where" "{" whereClauseEntry^syntax.where-clause ("," whereClauseEntry^syntax.where-clause)* "}"^syntax.where-clause
whereClause (NewspeakNext) ← "where" "{" whereClauseEntry^syntax.next.where-clause ("," whereClauseEntry^syntax.next.where-clause)* "}"^syntax.next.where-clause
whereClauseEntry (Newspeak3) ← name "<:" setterBound inferenceExpr^syntax.where-clause
                               /{L} name ["<:" typeExpr] ":" ~ ":" inferenceExpr
                               /{L} setterKeyword inferenceExpr
whereClauseEntry (NewspeakNext) ← name "satisfies" setterBound inferenceExpr^syntax.next.where-clause
                                  /{L} name ["satisfies" typeExpr] ":" ~ ":" inferenceExpr
                                  /{L} setterKeyword inferenceExpr
setterBound ← setterTerm
            | typeTerm ("|" | ";" | "/") setterBound
setterTerm ← setterKeyword
           | typeFactor typePrimary* setterKeyword
inferenceExpr ← level(messageInferenceExpr)
              | level(argInferenceExpr)
              | level(receiverTypeInferenceExpr)
              | level(returnTypeInferenceExpr)
argInferenceExpr ← "arg" number ["of" "(" inferenceExpr ")"]
receiverTypeInferenceExpr ← "receiverType"
returnTypeInferenceExpr ← "returnType" "of" "(" inferenceExpr ")"
messageInferenceExpr ← messageSelector "message" "of" "(" inferenceExpr ")"
messageSelector ← keyword+
                | binaryOperator
                | name
```
<!-- end generated -->

r[syntax.generic-keyword]
The first keyword of a keyword message or a keyword message pattern may
carry type arguments: a name, type arguments and `:`, `self
make[Integer]: 3`, `pick[T]: x <T> or: y <T> ^<T> = ( ^x )`. The lexer
reads such a keyword as a name, the type arguments' tokens and the
punctuation `:`
([`lex.keyword`](lexical-structure.md#r-lex.keyword)). The generic form
is tried before the plain keyword message and pattern
([`syntax.precedence`](#r-syntax.precedence),
[`syntax.message-pattern`](#r-syntax.message-pattern)), and a unary
message is not taken where a `:` follows it, so `self make[Integer]: 3`
is one keyword message, not the unary `make[Integer]`. Its arguments
and parameters are those of the plain forms.

<!-- generated: syntax.generic-keyword -->
```text
genericKeyword → name typeArguments ":"
genericKeywordMessage → ["<-:"] genericKeyword keywordArgument (keyword keywordArgument)*
genericKeywordPattern → genericKeyword parameter (keyword parameter)*
keywordArgument → primary unaryMessage* binaryMessage*
```

```text
genericKeyword ← name typeArguments ":"
genericKeywordMessage ← ["<-:"] genericKeyword keywordArgument (keyword keywordArgument)*
genericKeywordPattern ← genericKeyword parameter^syntax.message-pattern (keyword parameter^syntax.message-pattern)*
keywordArgument ← primary^syntax.primary unaryMessage* binaryMessage*
```
<!-- end generated -->

r[syntax.closing-angle]
Where a `>` closes a type ([`syntax.type`](#r-syntax.type)), a class's
type parameters in Bracha §6's form
([`syntax.type-parameters`](#r-syntax.type-parameters)) or a pattern
literal ([`syntax.pattern`](#r-syntax.pattern)), the grammar's
`closingAngle`, a binary selector that
begins with `>` is read in Newspeak3 as that `>` followed by the tokens
the lexical rules read from the rest of its characters, which a closing
`>` further out may split again; NewspeakNext splits none
([`syntax.next.closing-angle`](#r-syntax.next.closing-angle)). So
`| count <Integer>| … |` closes the slot section
with the `|` after the type, `[:count <Integer>| count]` ends the block's
parameters, `| count <Integer>= 1. |` initializes the slot, `|| a <A>||`
ends the simultaneous section with the `||`, `run ^<Integer>= ( ^1 )`
reads the method's `=`, `[:x <A>||| x]` reads `||` and `|`, ending the
parameters before an empty section, and `<x: <y: 1>>` and
`<x: <y: <z: 1>>>` close each pattern with one `>`. Nowhere else is a binary
selector split but a `||` where a `|` is expected
([`syntax.vertical-bar`](#r-syntax.vertical-bar)): `a >| b` and
`a >= b` send `>|` and `>=`. Bracha's canonical grammar,
read over characters, takes `>` there as one character
(`NewspeakGrammar.ns`, `rangleBracket`), as the Java Language
Specification reduces `>>` to `>` where a type argument list closes
(JLS §3.2).

r[syntax.vertical-bar]
Where the grammar expects the token `|` -- the end of a block's
parameters ([`syntax.block`](#r-syntax.block)) and a slot section's
delimiters ([`syntax.slot-section`](#r-syntax.slot-section)), the
grammar's `expectedBar` -- the token `||` is read as two `|`: the first is
the `|` expected, and the second the token after it. So `[:x || t | t]`
ends the parameters and opens the temporaries `| t |`, `[:x ||| x]` ends
them and writes the empty section `||`, and `||` and `| |` delimit a
simultaneous section alike, `( | | a = 1. | | ^a )`; `[:x |||| y = 1. ||
y]` is refused, its bars after the parameters' an empty section and a `|`
no statement begins with, and so is `[:x || x]`, whose second bar opens a
section never closed. This is Newspeak3's: NewspeakNext reads no `||`
as two `|` ([`syntax.next.vertical-bar`](#r-syntax.next.vertical-bar)).
Nowhere else is a `||` split: where a binary selector stands it is one
([`syntax.double-bar-selector`](#r-syntax.double-bar-selector)), `a || b`.
Bracha's canonical grammar has no `||` token: its `vbar` is one character,
whitespace allowed before it, and `blockParameters`, `seqSlotDecls` and
`simSlotDecls` are written over it (`NewspeakGrammar.ns`, `vbar`,
`blockParameters`, `seqSlotDecls`, `simSlotDecls`).

## Metadata

r[syntax.metadata]
A metadata comment
([`lex.comment.metadata`](lexical-structure.md#r-lex.comment.metadata))
belongs to what it stands next to, nothing but whitespace and comments
between them (Bracha §4.3): one immediately before an expression belongs
to that expression, one immediately before a slot or a parameter to that
slot or parameter, one immediately after a method's or a factory's message
pattern to that method or factory, and one immediately after a class's
header to that class. One immediately before a module's class declaration
belongs to the module's class. Several metadata comments may belong to one
target. A metadata comment that stands next to none of these belongs to
nothing.

## Code bodies and statements

r[syntax.code-body]
A code body -- a method's, a block's -- is an optional temporary section,
a slot section with the full form of slot definitions
([`syntax.slot-definition`](#r-syntax.slot-definition)), and then its
statements: `| x = 1. y |` declares an initialized immutable temporary
`x` and an uninitialized mutable one `y`.

<!-- generated: syntax.code-body -->
```text
codeBody → [slotSection] statements
```

```text
codeBody ← [slotSection] statements
```
<!-- end generated -->

r[syntax.statements]
Statements are expressions separated by single dots, a dot after the
last one allowed, and may end with a return statement, `^` and an
expression with an optional dot after it -- in NewspeakNext the word
`return` and an expression
([`syntax.next.return`](#r-syntax.next.return)). Nothing follows a return:
``expected the end of the body after a return (§7.2)``. A dot that ends
no statement is refused, ``a `.` ends a statement, and none is here``:
`( . self foo )`, `( self foo.. self bar )`. Where a statement is not
followed by a `.` or the body's end, or a return by the body's end, the
label met is the closer's of the body the statements stand in: the
method's ([`syntax.method`](#r-syntax.method)), the block's
([`syntax.block`](#r-syntax.block)), or for a code body standing alone
the start symbol's, `syntax.code-body`.

<!-- generated: syntax.statements -->
```text
statements (Newspeak3) → "^" expression ["."]
                       | expression ["." statements]
                       | empty
statements (NewspeakNext) → "return" expression ["."]
                          | expression ["." statements]
                          | empty
```

```text
statements (Newspeak3) ← "^" expression^syntax.statements ["."]
                       | !("]" | ")" | "." | end) expression ["." statements]
                       | !"."^syntax.statements
statements (NewspeakNext) ← "return" expression^syntax.next.return ["."]
                          | !("}" | ")" | "." | end) expression ["." statements]
                          | !"."^syntax.statements
```
<!-- end generated -->

## Expressions

r[syntax.expression]
An expression is any number of setter keywords followed by a send
expression: `a:: b:: 3`. A setter keyword stands only at the head of an
expression -- ``a setter send `name:: value` stands only at the start of
an expression (§5.4.3)`` -- so `self foo:: 3` and `self foo; bar y:: 3`
are refused under this rule, and a setter keyword never begins a message
pattern. A setter keyword right after a cascade's `;`, `self foo; bar:: 3`,
begins no cascade message and is refused under
[`syntax.cascade`](#r-syntax.cascade), whose label meets it first. Bracha
§5.4.3 writes one optional setter keyword, yet gives as its rationale "to
enable chaining of setter sends, e.g., `w::x::y`"; the chain is accepted.

<!-- generated: syntax.expression -->
```text
expression → setterKeyword* sendExpression
sendExpression (Newspeak3) → keywordMessage
                           | primary [messages]
sendExpression (NewspeakNext) → implicitKeywordMessage
                              | primary [messages]
```

```text
expression ← opensLevel(setterKeyword)* sendExpression !setterKeyword^syntax.expression !"<-:"^syntax.eventual-send
sendExpression (Newspeak3) ← keywordMessage !";"^syntax.implicit-keyword-send
                           | primary (messages | !";"^syntax.cascade)
sendExpression (NewspeakNext) ← implicitKeywordMessage !";"^syntax.implicit-keyword-send
                              | primary (messages | !";"^syntax.cascade)
```
<!-- end generated -->

r[syntax.implicit-keyword-send]
A keyword message with no receiver before it is sent to the implicit
receiver: `at: 1 put: 2` alone is a send expression, and so is the
asynchronous `<-: at: 1 put: 2`, as Bracha's canonical grammar derives
it (`NewspeakGrammar.ns`, `keywordHereSend`). It cannot be
cascaded: ``a keyword send to the implicit receiver cannot be cascaded
(§5.4.4)``.

r[syntax.precedence]
After a primary come unary messages, then binary messages, then at most
one keyword message: unary binds tighter than binary and binary tighter
than keyword, and binary messages associate to the left. A binary
message's argument is a primary with its unary messages; each argument of
a keyword message is a primary with its unary and binary messages.

<!-- generated: syntax.precedence -->
```text
messages → unaryMessage+ binaryMessage* [keywordMessage] [cascade]
         | binaryMessage+ [keywordMessage] [cascade]
         | keywordMessage [cascade]
unaryMessage → ["<-:"] name [typeArguments]
binaryMessage → ["<-:"] binaryOperator primary unaryMessage*
keywordMessage → genericKeywordMessage
               | ["<-:"] (keyword primary unaryMessage* binaryMessage*)+
```

```text
messages ← unaryMessage+ binaryMessage* [keywordMessage] [cascade]
         | binaryMessage+ [keywordMessage] [cascade]
         | keywordMessage [cascade]
unaryMessage ← ["<-:"] name [typeArguments] !":"
binaryMessage ← ["<-:"] binaryOperator primary unaryMessage*
keywordMessage ← genericKeywordMessage
               | ["<-:"] (keyword primary^syntax.primary unaryMessage* binaryMessage*)+
```
<!-- end generated -->

r[syntax.binary-operator]
Wherever a binary message can stand, its selector is a binary selector or
one of the punctuation tokens `=`, `<`, `>`, `|` and `||`: `a = b`,
`a < b`, `a | b`. A `||` with special characters directly after it, as
in `a ||> b`, is one selector with them
([`syntax.double-bar-selector`](#r-syntax.double-bar-selector)). A
selector with no operand after it is not taken as a message, so the `|`
that closes a slot section stays one.

<!-- generated: syntax.binary-operator -->
```text
binaryOperator → binarySelector
               | "="
               | "<"
               | ">"
               | "|"
               | doubleBarSelector
```

```text
binaryOperator ← binarySelector
               | "="
               | "<"
               | ">"
               | "|"
               | doubleBarSelector
```
<!-- end generated -->

r[syntax.double-bar-selector]
Bracha §4.2's `specialCharacter` includes `|`, and its greedy `binSel →
(specialCharacter | "-") specialCharacter*` reads a run of special
characters that begins with `||` and goes on -- `|||`, `||>`, `||=` --
as one binary selector. So does this book: wherever the grammar expects
a binary selector -- a binary message
([`syntax.binary-operator`](#r-syntax.binary-operator)), a cascade's
binary message ([`syntax.cascade`](#r-syntax.cascade)), a superclass
clause's binary message
([`syntax.inheritance-clause`](#r-syntax.inheritance-clause)), a binary
message pattern ([`syntax.message-pattern`](#r-syntax.message-pattern))
and a where clause's message form
([`syntax.where-clause`](#r-syntax.where-clause)) -- the token `||` and
every token of special characters alone directly after it, with no
whitespace and no comment between them, are one selector, spelled as
they are written together. The lexer reads them apart: `|||` is `||` and
`|`, `||>=` is `||` and `>=`
([`lex.binary-selector`](lexical-structure.md#r-lex.binary-selector)).
A token of special characters alone is `=`, `<`, `>`, `|`, `||` or a
binary selector that does not begin with `-`, since `-` begins a binary
selector but continues none: `a ||-1` sends `||` with the argument `-1`.
The selector ends where a whitespace or a comment does, so `a || > b`
is `a ||` followed by `> b` and refused, and before `///`, which begins
a line comment. It ends before `<:` and `<-:` too, which the lexer reads
as tokens of their own
([`lex.punctuation`](lexical-structure.md#r-lex.punctuation)), so that
`a ||<: b` is refused. Where the grammar expects a slot section's
delimiter ([`syntax.slot-section`](#r-syntax.slot-section)), `||` is
two bars ([`syntax.vertical-bar`](#r-syntax.vertical-bar)):
`|| a = b ||| c. ||` declares the slot `a`, initialized to `b ||| c`,
and a code body that begins with `|||` begins with an empty slot
section and a `|` no statement begins with, and is refused; NewspeakNext
splits no `||` there
([`syntax.next.vertical-bar`](#r-syntax.next.vertical-bar)). In
NewspeakNext the lexer reads such a run as one binary selector already
([`lex.next.binary-selector`](lexical-structure.md#r-lex.next.binary-selector)),
so the token `||` never touches a special character there and this
production reads it alone.

<!-- generated: syntax.double-bar-selector -->
```text
doubleBarSelector → "||" (~ specialToken)* !(~ specialToken)
specialToken → (binarySelector but not minusSelector)
             | "="
             | "<"
             | ">"
             | "|"
             | "||"
```

```text
doubleBarSelector ← "||" (~ specialToken)*
specialToken ← (binarySelector but not minusSelector)
             | "="
             | "<"
             | ">"
             | "|"
             | "||"
```
<!-- end generated -->

`minusSelector` is a binary selector that begins with `-`.

r[syntax.cascade]
A cascade follows a primary and at least one message sent to it; each
`;` and a unary, binary or keyword message sends that message to the same
receiver as the message before the first `;`. A cascade after a primary
alone is refused, ``a cascade follows a message sent to its receiver
(§5.4.4)``: `self; foo`, `(self foo); bar`, `outer Bank; foo`. A `;` with
no message after it is refused, ``expected a message after `;` ``.

<!-- generated: syntax.cascade -->
```text
cascade → (";" (keywordMessage | binaryMessage | unaryMessage))+
```

```text
cascade ← (";" (keywordMessage | binaryMessage | unaryMessage)^syntax.cascade)+
```
<!-- end generated -->

r[syntax.eventual-send]
An asynchronous send writes `<-:` before its message, wherever a unary,
binary or keyword message of an expression or a cascade's message
stands -- never before a superclass clause's message
([`syntax.inheritance-clause`](#r-syntax.inheritance-clause)): `self <-: foo`,
`self <-: + 1`, `self <-: at: 1`, `self foo; <-: bar`: the optional `<-:` of the
productions of [`syntax.precedence`](#r-syntax.precedence). A `<-:` with
no message after it begins no message, and is refused under the rule of
the place a message was expected: after an expression under this rule,
``expected a message after `<-:` (§5.6)``, `self <-:`; after a `;` under
[`syntax.cascade`](#r-syntax.cascade), `x foo; <-:`; and after `super`
under [`syntax.super`](#r-syntax.super), `super <-:`. What an asynchronous
send does is the semantics' to say ([Semantics](semantics.md)).

## Primaries

r[syntax.primary]
A primary is a name, a literal, a block, a parenthesized expression,
`self`, `super`, which a message follows, or an outer send. A parenthesized
expression is `(`, an expression and `)`; parentheses change grouping and
nothing else. Type arguments, which have no meaning
([`syntax.type-annotation`](#r-syntax.type-annotation)), may follow
every word Bracha's canonical grammar reads as a name there
(`NewspeakGrammar.ns`, `TypedNS3Grammar`, `slotName`), the reserved
words included: a name, `Box[Integer] new`, `self[T]`, `true[T]`,
`false[T]`, `nil[T]`, `super` before its message, `super[T] foo`, and
`outer` before the class an outer send names, `outer[T] Bank balance`;
that class takes them as a unary message's selector does,
`outer Bank[T] balance` ([`syntax.outer.send`](#r-syntax.outer.send)).
No other primary takes them: `(Box)[Integer]` and `3[E]` are refused
under the rule of what encloses the expression,
[`syntax.method`](#r-syntax.method) in a method's body.
The `name` of `primary` is a name but not a reserved word
([`lex.reserved-words`](lexical-structure.md#r-lex.reserved-words)):
`self`, `super`, `outer`, `true`, `false` and `nil` are read only by the
alternatives that spell them, so each is derived in one place, its type
arguments with it, and `super` without a message is no primary.

<!-- generated: syntax.primary -->
```text
primary (Newspeak3) → (name but not reservedWord) [typeArguments]
                    | "self" [typeArguments]
                    | literal
                    | block
                    | "(" expression ")"
                    | "super" [typeArguments] &messageBegins
                    | outerSend
primary (NewspeakNext) → !("object" ("{" | "extends")) (name but not nextReservedWord) [typeArguments]
                       | "self" [typeArguments]
                       | literal
                       | block
                       | "(" expression ")"
                       | "super" [typeArguments] &messageBegins
                       | outerSend
                       | interpolation
literal → number
        | string
        | symbol
        | tuple
        | pattern
        | ("true" | "false" | "nil") [typeArguments]
```

```text
primary (Newspeak3) ← level((name but not reservedWord) [typeArguments])
                    | level("self" [typeArguments])
                    | level(literal)
                    | level(block)
                    | level("(" expression^syntax.primary ")"^syntax.primary)
                    | level("super" [typeArguments]) &messageBegins^syntax.super
                    | outerSend
primary (NewspeakNext) ← level(!("object" ("{" | "extends"))^syntax.gap.object-literal (name but not nextReservedWord) [typeArguments])
                       | level("self" [typeArguments])
                       | level(literal)
                       | level(block)
                       | level("(" expression^syntax.primary ")"^syntax.primary)
                       | level("super" [typeArguments]) &messageBegins^syntax.super
                       | outerSend
                       | level(interpolation)
literal ← number
        | string
        | symbol
        | tuple
        | pattern
        | ("true" | "false" | "nil") [typeArguments]
```
<!-- end generated -->

r[syntax.self]
`self` is a primary, the receiver of the current method. `true`, `false`
and `nil` are literals ([`syntax.literal`](#r-syntax.literal)).

r[syntax.super]
`super` is always followed by a message, unary, binary or keyword: a
`super` without one is refused, ``` `super` is followed by a message
(§5.10) ```. The messages after it are a primary's, as Bracha's
canonical grammar reads `super` (`NewspeakGrammar.ns`, `primary`,
`cascadedMessageExpression`): `super foo bar` sends `bar` to what
`super foo` answers, `super foo; bar` sends `bar` to `super` too, and
`a + super + 1` is `(a + super) + 1`.

`super` takes its message by the message's first tokens, as Bracha's
canonical grammar reads `super` as a name and the messages after it as
any primary's: after `super` and its type arguments, a `<-:` or not, and
then a name, a keyword, or a binary operator with an operand's first
token after it -- a `||` with every special token joined to it
([`syntax.double-bar-selector`](#r-syntax.double-bar-selector)), and a
number token that begins with `-` the operator `-` and its operand
([`syntax.literal.number`](#r-syntax.literal.number)). An operand's
first token is a primary's: a name, a number, a string, a symbol, an
interpolated string's head
([`syntax.next.interpolation`](#r-syntax.next.interpolation)), `(`,
`[`, `{` or `<`. `super + ` and `super <-: 3` are refused under this
rule. A message that begins but does not complete is refused where its
reading stops, under the rule of the place: `super foo : 1` and
`super foo<` in a method's body under
[`syntax.method`](#r-syntax.method), where no statement goes on after
`super foo`.

<!-- generated: syntax.super -->
```text
messageBegins → ["<-:"] (name | keyword | (binarySelector | "=" | "<" | ">" | "|") operandBegins | "||" (~ specialToken)* !(~ specialToken) operandBegins)
operandBegins → name
              | string
              | decimalNumber
              | radixNumber
              | symbol
              | stringHead
              | "("
              | "["
              | "{"
              | "<"
              | "-" ~ decimalNumber
```

```text
messageBegins ← ["<-:"] (name | keyword | (binarySelector | "=" | "<" | ">" | "|") operandBegins | "||" (~ specialToken)* !(~ specialToken) operandBegins)
operandBegins ← name
              | string
              | decimalNumber
              | radixNumber
              | symbol
              | stringHead
              | "("
              | "["
              | "{"
              | "<"
              | "-" ~ decimalNumber
```
<!-- end generated -->

r[syntax.outer.send]
An outer send is `outer` and the name of a lexically enclosing class,
the receiver the messages after it go to as after any primary: `outer
Bank balance`, and `outer Bank balance; deposit: 3`, whose cascade goes
to `outer Bank` too. `outer` not followed by a name is refused,
``` `outer` is followed by the name of an enclosing class (§5.9) ```. A
name that names no enclosing class is an error of the resolver's
([Semantics](semantics.md)).

r[syntax.outer.alone]
`outer` and the name of an enclosing class with no message after them is
a primary of its own, the enclosing object an outer send to that class
would send its message to: `outer Bank` alone answers the enclosing
`Bank`. Bracha §5.9 defines `outer N` only as a send's receiver; see the
appendix.

<!-- generated: syntax.outer.alone -->
```text
outerSend → "outer" [typeArguments] name [typeArguments]
```

```text
outerSend ← level("outer" [typeArguments]) name^syntax.outer.send [typeArguments]
```
<!-- end generated -->

## Literals

r[syntax.literal]
A literal is a number, a string, a symbol, a tuple, a pattern, or one of
`true`, `false` and `nil`, each of which may be followed by type
arguments, `nil[T]`, which have no meaning
([`syntax.primary`](#r-syntax.primary)). Bracha's character constant is a one-character
string ([`lex.string.one-character`](lexical-structure.md#r-lex.string.one-character)).

r[syntax.literal.number]
A number token stands as a literal wherever a primary stands. Where a
binary message stands, a number token that begins with `-` is read as the
binary operator `-` and the number without its sign
([`lex.number.sign`](lexical-structure.md#r-lex.number.sign)): `3 -4` is
`3 - 4`, while `{3. -4}` and `foo: -4` hold negative numbers. A radix
number's radix is between 2 and 36, and each of its digits is less than
its radix: ``the radix of `37r1` is not between 2 and 36 (§5.1.1)``,
``` `2` is not a digit of radix 2 in `2r12` (§5.1.1) ```, wherever the number
stands, a where clause's argument index too, `arg 37r1`
([`syntax.where-clause`](#r-syntax.where-clause)).

<!-- generated: syntax.literal.number -->
```text
number → decimalNumber
       | radixNumber
       | "-" ~ decimalNumber
```

```text
number ← decimalNumber
       | radixNumber
       | "-" ~ decimalNumber
```
<!-- end generated -->

r[syntax.tuple]
A tuple is `{`, expressions separated by single dots, a dot after the
last one allowed, and `}`: `{}`, `{1. 2}`, `{1. 2.}`, in Newspeak3;
NewspeakNext writes it in brackets
([`syntax.next.tuple`](#r-syntax.next.tuple)). Two elements without
a dot between them are refused, ``expected `.` between a tuple's
elements``.

<!-- generated: syntax.tuple -->
```text
tuple (Newspeak3) → "{" [expression ("." expression)* ["."]] "}"
tuple (NewspeakNext) → "[" [expression ("." expression)* ["."]] "]"
```

```text
tuple (Newspeak3) ← "{" [!("}" | "]" | ")" | end) expression ("." !("}" | "]" | ")" | end) expression)* ["."]] "}"^syntax.tuple
tuple (NewspeakNext) ← "[" [!("}" | "]" | ")" | end) expression ("." !("}" | "]" | ")" | end) expression)* ["."]] "]"^syntax.next.tuple
```
<!-- end generated -->

r[syntax.block]
A block is `[`, optional parameters -- each `:` and a name with an
optional type annotation, the last followed by `|` -- a code body, and
`]`: `[:each | each + 1]`, `[:x :y | | sum | sum:: x + y. sum]`, `[]`,
in Newspeak3; NewspeakNext writes it in braces, a closure
([`syntax.next.block`](#r-syntax.next.block)).
The parameters' `|` may be the first bar of a `||` in Newspeak3
([`syntax.vertical-bar`](#r-syntax.vertical-bar)):
`[:x || sum | sum:: x. sum]`; NewspeakNext writes the two bars apart,
`{:x | | sum | sum:: x. sum}`
([`syntax.next.vertical-bar`](#r-syntax.next.vertical-bar)).

<!-- generated: syntax.block -->
```text
block (Newspeak3) → "[" [(":" parameter)+ expectedBar] codeBody "]"
block (NewspeakNext) → "{" [(":" parameter)+ expectedBar] codeBody "}"
```

```text
block (Newspeak3) ← "[" [(":" parameter^syntax.message-pattern)+ expectedBar^syntax.block] codeBody "]"^syntax.block
block (NewspeakNext) ← "{" [(":" parameter^syntax.message-pattern)+ expectedBar^syntax.next.block] codeBody "}"^syntax.next.block
```
<!-- end generated -->

r[syntax.pattern]
A pattern literal is `<`, a pattern and `>`: `_`, a literal -- a number,
a symbol, a string or a tuple -- or one or more keywords each with an
optional value, `_`, a literal, `?` and a name, or a nested pattern; a
keyword's value may be left out before `>` and before the next keyword,
`<x:>`, `<x: y: 1>`.
`<x: <y: 1>>` closes two patterns with the one token `>>`, read as two
`>` ([`syntax.closing-angle`](#r-syntax.closing-angle)), in Newspeak3;
NewspeakNext writes them apart, `<x: <y: 1> >`
([`syntax.next.closing-angle`](#r-syntax.next.closing-angle)). A pattern none of
these forms is refused, ``expected `_`, a literal or a keyword in a
pattern (§5.1.9)``, and a keyword's value none of its forms
``expected `_`, a literal, `?name` or a nested pattern (§5.1.9)``. What a
pattern literal evaluates to is the semantics' to say
([Semantics](semantics.md)).

<!-- generated: syntax.pattern -->
```text
pattern → "<" ("_" | patternLiteral | (keyword [patternValue])+) closingAngle
patternLiteral → number
               | symbol
               | string
               | tuple
patternValue → "_"
             | patternLiteral
             | "?" name
             | pattern
```

```text
pattern (Newspeak3) ← &"<" level("<" ("_" | patternLiteral | (keyword [patternValue])+)^syntax.pattern closingAngle^syntax.pattern)
pattern (NewspeakNext) ← &"<" level("<" ("_" | patternLiteral | (keyword [patternValue])+)^syntax.pattern closingAngle^syntax.next.closing-angle)
patternLiteral ← number
               | symbol
               | string
               | tuple
patternValue ← "_"
             | patternLiteral
             | "?" name
             | pattern
```
<!-- end generated -->

## NewspeakNext

A module is written in one of two dialects, Newspeak3 or NewspeakNext
([`syntax.dialect`](#r-syntax.dialect)). NewspeakNext's grammar is
Newspeak3's, every rule of this chapter, except where a rule of this
section says otherwise; this section's rules hold in NewspeakNext alone.
Its productions stand beside Newspeak3's under the rules above, each
marked with its dialect.

r[syntax.next.class-declaration]
A class declaration's header has no `=`: an optional access modifier
([`syntax.access-modifier`](#r-syntax.access-modifier)), `class`, the
class's name, optional type parameters
([`syntax.type-parameters`](#r-syntax.type-parameters)), the primary
factory's message pattern -- or none --, and then either a class body,
or `extends` and a superclass clause followed by a class body or by
mixin applications
([`syntax.next.inheritance-clause`](#r-syntax.next.inheritance-clause),
[`syntax.next.mixin-application`](#r-syntax.next.mixin-application)):
`class A {} {}`, `class A x: a {} {}`, `class A x: a extends S new: a
{} {}`. `extends` after the class's name or its type parameters begins
the superclass clause, but before a `{`, where it is the unary pattern
`extends` ([`syntax.next.unreserved-word`](#r-syntax.next.unreserved-word)):
`class A extends S {} {}` has the factory `new` and the superclass `S`,
`class A extends {} {}` the factory `extends` and the superclass
`Object`, and `class A extends extends S {} {}` the factory `new` and the
superclass clause `extends S`. No other pattern begins with `extends`,
and a declaration is read one way only: no reading is tried and dropped
as Newspeak3's are
([`syntax.class-declaration`](#r-syntax.class-declaration)). A
declaration without `extends` has the superclass `Object`, as
Newspeak3's `class A = () ()`, and one without a message pattern the
factory `new`. Where the class's name, its type parameters or its
pattern are followed by none of a pattern, `extends` and a class body's
`{`, the declaration is refused under this rule: `class A () ()` at the
`(`, `class A foo bar {} {}` at `bar`. An `=` after the name begins the
binary factory pattern `=`: `class A = S {} {}` is a class whose factory
is `=` with the parameter `S`, and `class A = S new {} {}` is refused at
`new`.

<!-- generated: syntax.next.class-declaration -->
```text
classFactory → !"extends" messagePattern
             | "extends" &"{"
```

```text
classFactory ← !"extends" messagePattern
             | "extends" &"{"
```
<!-- end generated -->

r[syntax.next.inheritance-clause]
`extends` is followed by a superclass clause, Newspeak3's
([`syntax.inheritance-clause`](#r-syntax.inheritance-clause)) but for
`with`, and then by a class body or by mixin applications. In the
clause's message `with` is a unary message only before a `{`
([`syntax.next.unreserved-word`](#r-syntax.next.unreserved-word)),
`class A extends S with {} {}`; anywhere else it begins the next
mixin application wherever a unary message would stand, the unary
messages of the message's arguments included, so that
`class A extends S new: a with M {} {}` sends `new:` with the argument
`a`, and `class A extends S new: a + b with M {} {}` with `a + b`;
inside an argument's parentheses or closure it is a selector as
anywhere else, `new: (a with)`. Where the clause is followed by neither
a class body nor `with`, the declaration is refused under this rule:
`class A extends S <: M {}` at the `<`, since NewspeakNext has no `<:`
and reads `<` and `:`; `class B extends S.` at the `.`, which ends only
a mixin application; `class A extends S foo bar {} {}` at `bar`, a
second message, `a superclass clause sends at most one message to the
class it names (§6.1)`; and so is a clause without its name,
`class A extends 3 {} {}`.

<!-- generated: syntax.next.inheritance-clause -->
```text
clauseUnaryMessage → ["<-:"] (name but not "with") [typeArguments]
                   | ["<-:"] "with" &"{"
clauseBinaryMessage → ["<-:"] binaryOperator primary clauseUnaryMessage*
clauseKeywordArgument → primary clauseUnaryMessage* clauseBinaryMessage*
```

```text
clauseUnaryMessage ← ["<-:"] (name but not "with") [typeArguments] !":"
                   | ["<-:"] "with" &"{"
clauseBinaryMessage ← ["<-:"] binaryOperator primary clauseUnaryMessage*
clauseKeywordArgument ← primary^syntax.primary clauseUnaryMessage* clauseBinaryMessage*
```
<!-- end generated -->

r[syntax.next.inheritance-clause.parenthesized]
A superclass clause's receiver, after `extends` or after `with`, may be
an expression in parentheses followed by the class's name, in place of
a prefix and the name: `class W extends (platform ui) Panel {} {}`,
`class A extends S with (mixins at: 1) M {} {}`. The name is a unary
message sent to what the expression answers, and type arguments and
the clause's message follow it as they follow any clause's name,
`extends (platform ui) Panel[T] new: 1`. No prefix stands with the
parentheses, and their `(` opens no level of its own: the expression's
primaries count toward the nesting limit as any expression's do
([`syntax.nesting-limit`](#r-syntax.nesting-limit)). A clause whose
parentheses hold no expression, `extends () Panel`, whose expression is
not closed by its `)`, `extends (a b {} {}`, or whose `)` is followed
by no name, `extends (a b) {} {}`, is refused under this rule. Newspeak3
has no such clause: in `class W = (a b) Panel () ()` the parentheses
are the class header, and the name, where the instance side begins, is
refused under [`syntax.class-body`](#r-syntax.class-body). What the
clause evaluates is
[`semantics.superclass.parenthesized-receiver`](semantics.md#r-semantics.superclass.parenthesized-receiver)'s.
The production is `receiverClause`, which NewspeakNext's superclass
clause and mixin applications and its object literal's clauses read
where Newspeak3's productions read `inheritanceClause`; Newspeak3's
`receiverClause` is `inheritanceClause` alone, and none of its
productions reaches it.

<!-- generated: syntax.next.inheritance-clause.parenthesized -->
```text
receiverClause (Newspeak3) → inheritanceClause
receiverClause (NewspeakNext) → inheritanceClause
                              | "(" expression ")" name [typeArguments] [message]
```

```text
receiverClause (Newspeak3) ← inheritanceClause
receiverClause (NewspeakNext) ← inheritanceClause
                              | "(" expression^syntax.next.inheritance-clause.parenthesized ")"^syntax.next.inheritance-clause.parenthesized name^syntax.next.inheritance-clause.parenthesized [typeArguments] [message]
```
<!-- end generated -->

r[syntax.next.mixin-application]
After the superclass clause, one or more mixin applications may follow,
each `with` and a clause as the superclass's, `with` written before
every level since each carries a message of its own, ended by a class
body or, for a declaration that adds no members of its own, by `.`:
`class A x: a extends S new: a with M1 m: a with M2 n: a {} {}`,
`class B extends S with M.` The clauses keep their written order. A
`with` followed by no clause, `class A extends S with 3 {}`, and mixin
applications ended by neither `.` nor a class body,
`class A extends S with M`, are refused under this rule. Their
production is NewspeakNext's `inheritanceListAndOrBody`, which the
region under [`syntax.class-declaration`](#r-syntax.class-declaration)
states: they stand in it after the superclass clause, with no
production of their own.

r[syntax.next.class-body]
A class body is three groups in braces: the header, the instance side
and, after `:`, the optional class side, `class A {} {}`,
`class A { | x = 1. | } { method x { return x } } : { method new { return self } }`. Where a
group's brace is missing, the class body is refused under this rule:
`class A {}` and `class A {} {} : ()`; a member the instance side
cannot read, `method foo = { }` or `foo { }`, is refused where its
closing `}` is expected.
A class written in Newspeak3's parentheses is no class body:
`class A () ()` reads `(` where a pattern, `extends` or a class body's
`{` is expected
([`syntax.next.class-declaration`](#r-syntax.next.class-declaration)).

r[syntax.next.method]
A method is an optional access modifier, the word `method`, a message
pattern and its code body in braces, with no `=` between them:
`method foo { return 1 }`, `method at: index put: value { }`,
`public method + other -> <Integer> { return other }`, on a class side
`method new { return self }`, and in an object literal's class body alike
([`syntax.next.object-literal`](#r-syntax.next.object-literal)). The
access modifier stands before the word, never after it. The pattern may
be any message pattern, the selectors `method`, `class` and `lazy`
among them: `method method { }`, `method class { return 1 }`,
`method lazy { return 1 }`. A member without the word is no method, nor any
other member, and is refused where the side's `}` is expected
([`syntax.next.class-body`](#r-syntax.next.class-body)): `foo { }`,
`private foo { }`, `class { return 1 }`, `lazy { return 1 }`. The word commits the
member: a message pattern missing after it, or a `{` missing after the
pattern, is refused under this rule where it is expected,
`method { }` at `{`, `method foo bar { }` at `bar`, and
`method private foo { }` at `foo`, `private` read as the unary pattern
it may be there. A method whose body is
not closed is refused, ``expected `}` to end the method body``.

r[syntax.next.return]
A return statement is the word `return` and an expression, with an
optional dot after it, and stands last among statements as Newspeak3's
`^` and an expression do ([`syntax.statements`](#r-syntax.statements)):
`method foo { return 1 }`, `{:each | return each}`, and in a code body
standing alone, `return 3 + 4`. The word is read as a return only at a
statement's start; where a selector stands it is a name, `e return`,
and a keyword that begins with it, `return:`, is a keyword
([`syntax.reserved-word`](#r-syntax.reserved-word)). The word commits
the statement: an expression missing after it is refused under this
rule where it is expected, `{ return }` at `}`, `{ return. }` at `.`,
and `{ return return 1 }` at the second `return`, which begins no
expression.

`return` with no receiver before it is always the word, never a send's
name: a generic keyword sent to the implicit receiver is
`implicitKeywordMessage`'s, whose name is not `return`, so that
`return[Integer]: 3` at a statement's start is a return of the tuple
`[Integer]`, refused at the `:` where the method's `}` is expected, and
`(return[Integer]: 3)`, `x:: return[Integer]: 3` and
`<-: return[Integer]: 3` are refused where their expression is
expected, `return` no primary
([`syntax.primary`](#r-syntax.primary)). `return` alone is excluded:
the other reserved words name such a send as in Newspeak3,
`self[Integer]: 3` sending `self:` to the implicit receiver. A binary operator before `return` begins no
binary message, `return` beginning no operand: `a - return` ends its
messages before the `-`, refused where the statement's end is expected,
as `a - )` is. After a receiver the word is a
selector, `self return[Integer]: 3` a generic keyword message, and
`return: 3`, whose keyword is a token of its own, a keyword message to
the implicit receiver.

<!-- generated: syntax.next.return -->
```text
implicitKeywordMessage → ["<-:"] implicitGenericKeyword keywordArgument (keyword keywordArgument)*
                       | ["<-:"] (keyword primary unaryMessage* binaryMessage*)+
implicitGenericKeyword → (name but not "return") typeArguments ":"
```

```text
implicitKeywordMessage ← ["<-:"] implicitGenericKeyword keywordArgument (keyword keywordArgument)*
                       | ["<-:"] (keyword primary^syntax.primary unaryMessage* binaryMessage*)+
implicitGenericKeyword ← (name but not "return") typeArguments ":"
```
<!-- end generated -->

r[syntax.next.return-type]
A return type, after a method's or a factory's message pattern, is the
arrow `->`, the binary selector so spelled
([`lex.next.binary-selector`](lexical-structure.md#r-lex.next.binary-selector)),
and a type: `method size -> <Integer> { return 0 }`,
`method -> other -> <Association> { return other }`, whose first `->`
is the binary pattern's selector, and the factory
`class A new -> <A> extends S {} {}`. A where clause follows the type
as it follows Newspeak3's ([`syntax.where-clause`](#r-syntax.where-clause)).
The arrow commits the return type: a type missing after it is refused
under this rule where it is expected, `method foo -> { }` at `{`.
`-><`, one binary selector, is no arrow: `method foo -><Integer> { }`
is refused where the method's `{` is expected
([`syntax.next.method`](#r-syntax.next.method)).

r[syntax.next.block]
A closure is `{`, optional parameters as a block's
([`syntax.block`](#r-syntax.block)), a code body and `}`:
`{:x | x}`, `{:x :y | | sum | sum:: x + y. sum}`, and `{}`, the empty
closure. Braces holding expressions are a closure whatever they hold:
`{1. 2}` is a closure of two statements, never a tuple. A closure whose
parameters' bar is missing, or that is not closed by its `}`, is refused
under this rule: `{:x x}`, `{:x | x ]`. No statement begins at a `)`,
which ends a closure's or a method's statements as their `}` does, so
that `{return (x: {) }` is refused under this rule where the inner closure's
`}` is expected.

r[syntax.next.tuple]
A tuple is `[`, expressions separated by single dots, a dot after the
last one allowed, and `]`: `[]`, `[1. 2]`, `[1. 2.]`. A tuple not
closed by its `]`, or two elements without a dot between them, is
refused under this rule: `[1. 2 }`, `[1 2]`.

r[syntax.next.type-arguments]
A `[` right after a name or a selector opens type arguments
([`syntax.type`](#r-syntax.type)), as in Newspeak3, and anywhere else a
tuple: `List[E] new` and `x [E]` send to a type-applied name, so that
`x [1. 2]` is refused as type arguments, never read as a tuple; after a
binary operator or a keyword, at a statement's start and inside a
group, `[` begins a tuple, `3 + [1. 2]`, `x at: [1. 2]`. What decides
it is the `[typeArguments]` after the name of a primary or a unary
message ([`syntax.primary`](#r-syntax.primary),
[`syntax.precedence`](#r-syntax.precedence)), tried before
anything after it is read and committed at its `[`: `typeArguments ←
&"[" level("[" typeExpr^syntax.type …)` throws its label where no type
follows, so a primary's tuple is never tried there.
Parentheses group an expression alone in both dialects: `(3 + 4) * 2`.

r[syntax.next.type]
A block type is written in braces and a tuple type in brackets, as a
closure and a tuple are
([`syntax.next.block`](#r-syntax.next.block),
[`syntax.next.tuple`](#r-syntax.next.tuple)): `<{:A :B | R}>`,
`<{R}>`, `<{}>`, `<[A. B]>`, `<[]>`; every other part of a type is
Newspeak3's ([`syntax.type`](#r-syntax.type)). A block type or a tuple
type its productions stop deriving before its closing bracket is
refused under this rule, where that bracket is expected: `<[A. B}>`,
`<{:A | R]>`, `<{:A | }>`, `<{| R}>`, and `<[:A | R]>`, a tuple type
whose first element is no type. A parameter's type after its `:` and
the result type after the bar are read only where a type begins -- a
name, a `(`, a `[` or a `{`, and for a parameter a keyword -- so that
`<{:A:: B | R}>` is refused here, where the `}` is expected, never
where a type is; and a parameter list whose last type ends in a keyword
no type follows derives nothing, so that `<{:at:}>` is refused here
where its first `:` stands.

r[syntax.next.type-parameters]
A class's type parameter takes its bound after the word `satisfies`:
`class Sorted[E satisfies Comparable] {} {}`,
`class Map[K satisfies Hashable, V] {} {}`. Bracha §6's form,
`<[K, V]>`, is Newspeak3's
([`syntax.type-parameters`](#r-syntax.type-parameters)), and a class
takes one form at most, `class M <[K]>[E] {} {}` refused under
[`syntax.next.class-declaration`](#r-syntax.next.class-declaration).
`<:` is no bound's operator: `class Sorted[E <: Comparable] {} {}` is
refused under this rule where its `]` is expected, as is every list of
type parameters in either form its productions stop deriving, but for
a missing type after `satisfies`, refused under
[`syntax.type`](#r-syntax.type), and a missing closing `>`
([`syntax.next.closing-angle`](#r-syntax.next.closing-angle)).
`satisfies` is the word only after a type parameter's name, and a name
everywhere else: `class Inner[satisfies satisfies satisfies] {} {}`
declares the parameter `satisfies`, bounded by the type `satisfies`.

r[syntax.next.where-clause]
A where clause's entry takes its bound after the word `satisfies`:
`where { E satisfies B:: arg 1 }`,
`where { E satisfies Integer :: arg 1 }`; its forms and their order are
Newspeak3's ([`syntax.where-clause`](#r-syntax.where-clause)). `<:` is
no bound's operator: `where { E <: B:: arg 1 }` is refused under this
rule, as is every where clause its productions stop deriving,
`where { E satisfies B:: nil }` among them. `satisfies` is the word
only after an entry's name, and a name everywhere else:
`where { satisfies satisfies B:: arg 1 }`.

r[syntax.next.closing-angle]
NewspeakNext splits no token at a closing `>`: where a `>` closes a
type, a class's type parameters in Bracha §6's form or a pattern
literal, that `>` is a token of its own, and a binary selector that
begins with `>` -- `>>`, `>=`, `>|`, `>||` -- is refused under this
rule where the `>` is expected. A type whose `>` touches the binary
selector after it is so refused, `| count <Integer>= 1. |`,
`| count <Integer>| … |` and `{:x <A>| x}`, and written with the two
apart is accepted, `| count <Integer> = 1. |`, `{:x <A> | x}`; nested
patterns close with `> >`, `<x: <y: 1> >`, where `<x: <y: 1>>` is
refused. The lexer reads `>>` as one binary selector in both dialects
([`lex.binary-selector`](lexical-structure.md#r-lex.binary-selector)),
so that `a >> b` sends `>>`; NewspeakNext splits no `||` either
([`syntax.next.vertical-bar`](#r-syntax.next.vertical-bar)).

r[syntax.next.vertical-bar]
NewspeakNext splits no `||`: where the grammar expects a `|` -- a
closure's parameters' end, a sequential slot section's delimiters --
the `|` is the token `|` alone, and a simultaneous slot section's
delimiters are the token `||`
([`syntax.next.slot-section`](#r-syntax.next.slot-section)); the split
of [`syntax.vertical-bar`](#r-syntax.vertical-bar) and the join of
[`syntax.double-bar-selector`](#r-syntax.double-bar-selector) are
Newspeak3's, NewspeakNext's lexer reading a run of bars as one token
already
([`lex.next.binary-selector`](lexical-structure.md#r-lex.next.binary-selector)).
So a closure's parameters end apart from its temporaries,
`{:x | | t | t}`, and an empty sequential section is two `|` apart,
`| | return 1`. A `||` where one `|` is expected is refused under the rule of
what the `|` ends, named as written: `{:x || t | t}` under
[`syntax.next.block`](#r-syntax.next.block), `| t || return t` under
[`syntax.next.slot-section`](#r-syntax.next.slot-section). A bar written
as a binary selector or a binary method's name is the token the lexer
reads, `a || b`, `a ||| b`, and the member `method ||| other { return other }` a
binary method, since no slot section stands among a class's members.

r[syntax.next.slot-section]
A slot section is a simultaneous one, between two tokens `||`, or a
sequential one, between two tokens `|`, its form decided by the token
it begins with, and nothing else is a slot section:
`|| a = 1. b = 2. ||`, `|| ||`, `| a = 1. b |`, `| |`. Two `|` apart
delimit no simultaneous section, so `| | a | |` is an empty sequential
section followed by what is refused where it stands, the statement `a`
and a `|`. A slot section its productions stop deriving is refused
under this rule where its closing delimiter is expected: `|| a = 1. |`,
`|| return 1`, `| t || return t`; a `||` at a code body's start opens a
simultaneous section, which no reading as an empty sequential one and
a statement replaces, so that `{:x | || x + 1}` is refused where the
`+` stands. The two forms are a labeled choice, as Newspeak3's are
([`syntax.slot-section`](#r-syntax.slot-section)), but no text begins
both, so that what the first alternative throws -- its closing `||`'s
label, a slot definition's, or the nesting limit's
([`syntax.nesting-limit`](#r-syntax.nesting-limit)) -- is the refusal,
the second deriving nothing from a `||`.

r[syntax.next.interpolation]
A string that holds interpolations
([`lex.next.string.interpolation`](lexical-structure.md#r-lex.next.string.interpolation))
is a primary of its own: its head, then for each interpolation an
expression and the middle or the tail that closes it, `"x = \(x)!"`,
`'\(a) and \(b)'`, and an interpolation's expression may hold an
interpolated string of its own, `"a\("b\(c)d")e"`. Any expression
stands in an interpolation, a cascade, a keyword send and an assignment
among them, and no statement: `'\(x. y)'` is refused. Each text, the
head's, a middle's and the tail's, is valued as a string's text is,
without its quote, its `\(` and its `)`, its escapes read
([`lex.next.string.escape`](lexical-structure.md#r-lex.next.string.escape)):
`"x = \(x)!"` holds the texts `x = ` and `!`, and `"\(a)\(b)"` three
empty texts. In a multi-line string every line that begins in a text is
stripped of the closing line's indentation and every line break is a
line feed
([`lex.next.string.indentation`](lexical-structure.md#r-lex.next.string.indentation),
[`lex.next.string.line-ending`](lexical-structure.md#r-lex.next.string.line-ending)),
the first and the last line break the string's own, and the text after
an interpolation on its line is kept as written. The interpolated string
opens one level, as every primary does, and its expressions' primaries
nest inside it ([`syntax.nesting-limit`](#r-syntax.nesting-limit)). An
interpolation without its expression, `'a\()b'`, or whose expression is
followed by anything but the `)` that closes it, `'a\(x 3)b'`, is
refused under this rule. Newspeak3 has no interpolation: its lexer reads
`\(` as a string's text. What an interpolated string evaluates is
[`semantics.interpolation`](semantics.md#r-semantics.interpolation)'s.

<!-- generated: syntax.next.interpolation -->
```text
interpolation → stringHead expression (stringMiddle expression)* stringTail
```

```text
interpolation ← stringHead expression^syntax.next.interpolation (stringMiddle expression^syntax.next.interpolation)* stringTail^syntax.next.interpolation
```
<!-- end generated -->

r[syntax.next.object-literal]
Where a primary stands, `object` before a `{` or `extends` begins an
object literal ([`syntax.next.unreserved-word`](#r-syntax.next.unreserved-word)):
`object`, then optionally `extends` and a superclass clause followed by
mixin applications, each `with` and a clause
([`syntax.next.inheritance-clause`](#r-syntax.next.inheritance-clause),
[`syntax.next.mixin-application`](#r-syntax.next.mixin-application)),
then a class body ([`syntax.next.class-body`](#r-syntax.next.class-body)):
`object {} {}`, `object extends P with M { | a = 1. | } { method a { return a } }`.
It is refused where it begins, at `object`, as the gap
[`syntax.gap.object-literal`](#r-syntax.gap.object-literal) says, and no
other production reaches its production, NewspeakNext's
`objectLiteral`, which the region under that rule states beside
Bracha's.

r[syntax.next.unreserved-word]
NewspeakNext's words `class`, `public`, `protected`, `private`, `lazy`,
`method`, `extends`, `with`, `object` and `satisfies` reserve nothing
beyond what Newspeak3's
do ([`syntax.reserved-word`](#r-syntax.reserved-word)): each is a name
wherever a name may stand, and the token after it decides where it is
the word. At a member's start, after an access modifier or none,
`method` begins a method
([`syntax.next.method`](#r-syntax.next.method)), whatever follows it,
and is a name everywhere else: a slot's, a lazy slot's or a nested
class's name, a variable read and a message,
`class A { | method = 1. | method foo. } { lazy method = 2. class method {} {} method m { return method } }`.
At a member's start `class` before a name begins a nested class, and
before anything else is no member, `class { return 1 }` refused where the
side's `}` is expected, a method named `class` written
`method class { return 1 }`; an access modifier and `lazy` decide as
Newspeak3's do ([`syntax.slot-definition`](#r-syntax.slot-definition),
[`syntax.lazy-slot`](#r-syntax.lazy-slot)), and `lazy { return 1 }` is no
member either.
After a class's name or its type parameters, `extends` before a `{` is
the factory's unary pattern `extends` and before anything else begins
the superclass clause
([`syntax.next.class-declaration`](#r-syntax.next.class-declaration)).
In a superclass clause's message, `with` before a `{` is the unary
message `with`, and before anything else begins a mixin application
([`syntax.next.inheritance-clause`](#r-syntax.next.inheritance-clause));
after the clause's one message, `with` begins a mixin application
before a `{` too, so `class A extends S new with {} {}` is refused as
a `with` followed by no clause
([`syntax.next.mixin-application`](#r-syntax.next.mixin-application)),
and after `outer` it is the enclosing class's name,
`class B extends S with M at: outer with arg.`
Where a primary stands, `object` before a `{` or `extends` begins an
object literal, refused as the gap
[`syntax.gap.object-literal`](#r-syntax.gap.object-literal) says,
`return object {} {}` and `x: object extends P {} {}`, and before anything
else is a name, `object foo`, `return object`; so `object := 1` is refused as
`x := 1` is. A keyword argument is a primary's place, so
`class A extends S new: object {} {}` is refused as an object literal,
and a name `object` there is written `new: (object)`; a superclass's
name is no primary, so `class A extends object {} {}` is accepted.
After a type parameter's name and a where clause entry's, `satisfies` is
the word before a bound, and a name everywhere else
([`syntax.next.type-parameters`](#r-syntax.next.type-parameters),
[`syntax.next.where-clause`](#r-syntax.next.where-clause)). Two tokens
decide `class`, `extends`, `with` and `object`, and one `method` and
`satisfies`: no reading of them is tried and dropped.

r[syntax.next.conversion]
A module of either dialect converts into the other as the module that
means the same, its comments where they stood, or is refused, each
refusal naming the rule that leaves its construct without a form there
and the place it stands at. Converted to NewspeakNext, a module takes
the language id `NewspeakNext`; its class headers, bodies, methods,
returns, return types, bounds, closures, tuples and bars are written as
NewspeakNext writes them; a string keeps its spelling where NewspeakNext
reads it alike, and is otherwise written in the quote it does not hold
or with `\'`, raw (`r'…'`, `r"…"`, `r#"…"#`) where it holds a `\`, and
as a multi-line string, raw where it holds a `\` and no carriage return,
where it holds a line break; a quoted symbol keeps its spelling or is
written with escapes; a number keeps its spelling; and a name `object`
that NewspeakNext would read as an object literal's word is put in
parentheses ([`syntax.next.unreserved-word`](#r-syntax.next.unreserved-word)).
Refused are a name `return` where a name stands
([`syntax.reserved-word`](#r-syntax.reserved-word)), a factory `extends`
followed by anything but the class body
([`syntax.next.class-declaration`](#r-syntax.next.class-declaration)),
and a superclass clause's unary message `with` followed by anything but
the class body, outside parentheses and after no `outer`
([`syntax.next.inheritance-clause`](#r-syntax.next.inheritance-clause)).
Converted to Newspeak3, a module takes the language id `Newspeak3`; a
string or a quoted symbol is written in single quotes, each quote in it
doubled and each escape as the character it stands for; a number is
written without its separators and with a base prefix as its radix,
`0x1F` as `16r1F` and `-0x1F` as `16r-1F`; and an interpolated string as
the concatenation it means
([`semantics.interpolation`](semantics.md#r-semantics.interpolation)),
`"x = \(a + 1)!"` as `('x = ' , (a + 1) asString , '!')`, its head kept
when empty and every later empty text left out, in parentheses of its
own unless it stands in some. Refused are a string, a quoted symbol or
an interpolation's text holding a character that is neither visible nor
a space, a tab or a line feed -- a control character, a carriage return
among them, a whitespace character, a format character such as a
bidirectional override, and every other default ignorable code point --,
which Newspeak3 would hold as it stands, unseen, under this rule, but a
variation selector (U+FE00 to U+FE0F, U+E0100 to U+E01EF) directly after
a visible character and a zero width joiner (U+200D) between two, a
visible character with its variation selector counting as one, which
shape what an emoji shows; a superclass clause's parenthesized receiver
([`syntax.next.inheritance-clause.parenthesized`](#r-syntax.next.inheritance-clause.parenthesized));
an object literal
([`syntax.gap.object-literal`](#r-syntax.gap.object-literal)); and a
unary method named `public`, `protected` or `private` without an access
modifier, whose name Newspeak3 reads as one
([`syntax.access-modifier`](#r-syntax.access-modifier)). A
selector of bars, `|||`, `||=` or `|>`, is one in both dialects
([`syntax.double-bar-selector`](#r-syntax.double-bar-selector)) and
converts as it is. A comment between tokens one dialect writes and the
other does not stands where the other dialect's attachment puts it: one
before a class's `=` without a superclass clause leads the class body,
and one between a method's `=` and its body stands before the
NewspeakNext body's `{`. Converting into the dialect a module is
written in answers it as it is. The converted text is parsed again
before it is answered, and where it does not parse or says otherwise
than the converted module, its first slot, method or class header that
does is refused under this rule, so that no conversion answers text
that means something else. A module means the same as far as its own
code goes: Newspeak source a program holds as data -- a string handed
to a MirrorBuilder, which reads it in the dialect of the module it
edits, or a declaration's source it prints -- is a string like any
other, kept in its old dialect, so that such a program may run
otherwise once converted.

## Gaps

r[syntax.gap.object-literal]
Bracha §5.1.10 defines object literals, `objectLiteral → [identifier
[keywordMsg]] classBody`, an anonymous class declaration that evaluates
to a new object, and marks them *Unimplemented*. ns-next does not parse
them: the production is reachable from no other, so Bracha does not say
where one may stand, and it is ambiguous with a parenthesized expression
and a keyword send. This is a gap. The grammar writes the production
as Bracha does, a name where he writes an identifier, and no other
production reaches it. In NewspeakNext, `object` before a `{` or
`extends` where a primary stands begins an object literal
([`syntax.next.unreserved-word`](#r-syntax.next.unreserved-word)), which
is refused under this rule, ``object literals are not supported
(§5.1.10)``; its production, NewspeakNext's `objectLiteral` below,
`object`, an optional superclass clause and mixin applications, and a
class body ([`syntax.next.object-literal`](#r-syntax.next.object-literal)),
is reachable from no other either.

<!-- generated: syntax.gap.object-literal -->
```text
objectLiteral (Newspeak3) → [name [keywordMessage]] classBody
objectLiteral (NewspeakNext) → "object" ["extends" receiverClause ("with" receiverClause)*] classBody
```

```text
objectLiteral (Newspeak3) ← [name [keywordMessage]] classBody
objectLiteral (NewspeakNext) ← "object" ["extends" receiverClause ("with" receiverClause)*] classBody
```
<!-- end generated -->

r[syntax.gap.chain]
Bracha §5.4.4 describes chains, `e :| μ`, equivalent to `(e) μ`, marks
them *Unimplemented*, gives them no grammar, and leaves open whether they
stay in the language. ns-next does not parse them, and `:|` is no token.
This is a gap.

r[syntax.gap.class-expression]
Bracha §6 intends a class declaration to be permitted as an ordinary
expression inside a method or a closure, and marks it *Unimplemented*.
ns-next does not parse one there. This is a gap.

