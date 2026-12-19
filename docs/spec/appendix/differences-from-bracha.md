# Differences from Bracha's Newspeak

Where this book's language differs from Gilad Bracha's *Newspeak
Programming Language Draft Specification*: for each difference, what
Bracha's section says, what this book says, the rule's identifier, and
why. A construct Bracha marks *Unimplemented* that ns-next does not build
is a gap of this book, listed after the differences, and so is every
other construct Bracha requires that ns-next does not build yet.

## The language id is optional

**Bracha §8.1:** `compilationUnit → languageId toplevelClass`, the
language id required.
**This book:** the language id and the class category are both
optional; the id, where it is written, selects the dialect -- `Newspeak3`
or none Newspeak3, `NewspeakNext` NewspeakNext -- and any other id is
refused, while the category has no meaning
([`syntax.language-id`](../language/grammar.md#r-syntax.language-id),
[`syntax.language-id.unknown`](../language/grammar.md#r-syntax.language-id.unknown),
[`syntax.dialect`](../language/grammar.md#r-syntax.dialect)).
**Why:** Bracha's canonical parser discards the id
(`NewspeakParsing.ns`, `compilationUnit`'s `wrapper: [:lid :u :e | u]`),
and the modules ns-next writes leave it out, so a module without one is
read as the language they are all written in; where it is
written, it does what §8.1 says it is for, and an id no dialect answers
to is refused rather than guessed. Decided with the user on 2026-11-23
(`docs/design/frontend.md`, "The module header") and, for the dialects,
on 2026-12-11 (`docs/design/formal-model.md`, decisions 33 and 34).

## `///` begins a line comment

**Bracha §4.2:** comments are `(* … *)` only, and `binSel →
(specialCharacter | "-") specialCharacter*` admits every run of special
characters, `///`, `+///` and `<///>` among them.
**This book:** `///` begins a comment to the end of its line wherever it
stands outside a string and a block comment, and a binary selector ends
before it, so no selector contains `///`
([`lex.comment.line`](../language/lexical-structure.md#r-lex.comment.line),
[`lex.binary-selector`](../language/lexical-structure.md#r-lex.binary-selector)).
**Why:** a comment wherever it stands is what a reader expects, and the
repository's documentation comments are written in it; a selector
containing `///` is the price, and no module of the corpus has one.
Decided with the user on 2026-11-23 (`docs/design/frontend.md`,
"Comments").

## A symbol's keyword ends as every keyword does

**Bracha §4.2, §5.1.6:** `kw → id ":"` and `kws → kw+` take a colon
whatever follows it, and `sym → str | kws | binSel | id`, so `#at:=` is the
symbol `#at:` followed by `=`, and `#at::` is `#at:` followed by `:`.
**This book:** a keyword's `:` is one that no second `:` and no `=`
follows, inside a symbol as everywhere else, so `#at:=` is the symbol
`#at` and the refused `:=`, and `#at::` is `#at`, `:` and `:`
([`lex.keyword`](../language/lexical-structure.md#r-lex.keyword),
[`lex.symbol`](../language/lexical-structure.md#r-lex.symbol)).
**Why:** one rule for a keyword wherever it stands. Bracha's own grammar
notes that a lexer reads `x:=` as a keyword, and that the special
handling Strongtalk's parser gives it is "In the longterm, … probably the
way to go" (`prior-art/newspeak/NewspeakGrammar.ns`, lines 475-485).
Decided with the user on 2026-12-10 (`docs/design/formal-model.md`,
decision 17).

## There are no character literals

**Bracha §5.1.4:** a character literal `"c"` is a `Character` of one
printable ASCII character, `""""` the double quote; the section itself
announces "We plan on doing away with character literals, and having
people use string literals instead".
**This book:** there are no character literals and no `Character` class:
`"a"` is a one-character string, a double-quoted string has no escape, and
`"""` is the string holding one quote
([`lex.string.double-quoted`](../language/lexical-structure.md#r-lex.string.double-quoted),
[`lex.string.one-character`](../language/lexical-structure.md#r-lex.string.one-character)).
**Why:** it carries out the plan Bracha announces, and `"""` is how
Bracha's own corpus writes the quote -- seven modules, among them
`corpus/modules/NewspeakGrammar.ns`, `(char: """)` -- which `""""` would
lex as an unterminated string. Decided with the user on 2026-09-25 and
adopted on 2026-11-23 (`docs/design/frontend.md`, "Lexer").

## Whitespace only separates tokens

**Bracha §6.3.3, §6.3.4:** `accessModifier` and `lazyModifier` end in
`whitespace`, so read over characters `| public= 1. |` would declare a slot
named `public` while `| public = 1. |` is refused.
**This book:** the grammar is read over tokens and whitespace never
appears in a production, so the two are the same tokens and are both
refused ([`syntax.whitespace-free`](../language/grammar.md#r-syntax.whitespace-free)).
**Why:** a meaning that hangs on a space is one no reader sees. Decided
with the user on 2026-09-27 and adopted on 2026-11-23
(`docs/design/frontend.md`, "Words that are not reserved").

## A simultaneous section's bars may stand apart

**Bracha §4.2, §6.3.2:** `simSlotDecls → doublevbar slotDefs doublevbar`,
`doublevbar → "||"`, two characters with nothing between them, so read
over characters `( | | a = 1. | | ^a )` is an empty sequential section
followed by statements, and refused.
**This book:** the grammar is written over the token `|`, a `||` where
one is expected is two of them, and a simultaneous section opens and
closes with two `|` however written, `||` or `| |`
([`syntax.vertical-bar`](../language/grammar.md#r-syntax.vertical-bar),
[`syntax.slot-section`](../language/grammar.md#r-syntax.slot-section)).
**Why:** the user decided on 2026-12-11 that the book reads vertical
bars as Bracha's canonical grammar does, which has no `||` token: its
`vbar` is one character with whitespace allowed before it, and
`simSlotDecls` is `vbar , vbar , slotDefs , vbar , vbar`
(`NewspeakGrammar.ns`), so that every bar of the book, a block's
parameters' end among them, is read one way
(`docs/design/formal-model.md`, decision 28).

## `outer N` alone is an expression

**Bracha §5.9:** an outer send is `outer`, an identifier and a message
clause; `outer N` stands only as a send's receiver.
**This book:** `outer N` with no message after it is a primary, the
enclosing object the outer send would send its message to
([`syntax.outer.alone`](../language/grammar.md#r-syntax.outer.alone)).
**Why:** Bracha's canonical Newspeak accepts it, and a method can then
hand its enclosing object on without a method of the enclosing class's
own that answers `self`. Decided with the user on 2026-09-27 and adopted
on 2026-11-23 (`docs/design/dispatch.md`, "Shapes the resolver must
recognize").

## A superclass clause's message is never asynchronous

**Bracha §5.4.2, §5.6, §6.1, §6.3:** a superclass clause sends the
superclass a message clause, which has no `<-:`; Bracha's canonical
grammar accepts a `<-:` before it (`NewspeakGrammar.ns`), and his
compilers drop the token.
**This book:** as the specification writes it: no `<-:` begins a
superclass clause's or a mixin application's message, and
`class A = S <-: new ( ) ( )` is refused
([`syntax.inheritance-clause`](../language/grammar.md#r-syntax.inheritance-clause),
[`syntax.eventual-send`](../language/grammar.md#r-syntax.eventual-send)).
**Why:** the clause's message selects the superclass's factory, whose
initializer runs on the new object at once, which an eventual send
cannot do, and a token the compiler drops makes the text read as a
program it is not. Decided with the user on 2026-12-14
(`docs/design/formal-model.md`, decision 42).

## The grammar is declarative, the parsing expression grammar beside it

**Bracha §4.2:** "Here is the lexical grammar for Newspeak. It is a PEG
(Parser Expression Grammar) with no distinction between scanning and
parsing", and his productions, the specification's and his canonical
grammar's (`NewspeakGrammar.ns`), are read as one: where an ordered
choice, a predicate or a greedy part decides, the order decides what a
text is.
**This book:** the grammar over tokens is read as a context-free grammar
reads its productions, each point where the parsing expression
grammar's order, a predicate or a greedy part decides what a module is
stated outright, as a predicate of the alternative it decides -- a
condition on the tokens that follow -- or as a condition on the derived
tree, its productions written `→`; the parsing expression grammar,
written `←`, stands
beside it, accepting exactly the modules the grammar derives, with the
one tree the grammar derives, and naming the rule a refusal is refused
under ([`syntax.peg`](../language/grammar.md#r-syntax.peg)).
**Why:** a parsing expression grammar is unambiguous by construction,
so whether it reads what is meant cannot be seen from it; the grammar
states what a module is, and the formal model of ns-next's grammar
proves the parsing expression grammar sound and complete for it, so the
language stays Bracha's. Decided with the user on 2026-12-08 and
2026-12-09 (`docs/design/formal-model.md`, "The model", "The book",
decision 9).

## A class declaration's second reading is a condition

**Bracha §6:** `classDeclaration` is two alternatives, one with the
primary factory's message pattern and one with `empty` in its place,
and Bracha's canonical grammar, a parsing expression grammar, tries the
one with a message pattern first and the other only where it fails
(`NewspeakGrammar.ns`, `classDecl`, whose comment says why
`messagePattern opt` would not do).
**This book:** the same two alternatives, the condition stated outright:
the one without a message pattern derives a declaration only where the
one with a message pattern derives none from any prefix of the same
tokens, so `class Pair = other = Object new () ()` has the factory `=`,
`class A = p = S foo bar () ()` the superclass `p` sent `=`, and
`class A = p = (S) () ()` is refused, as Bracha's grammar refuses it
([`syntax.class-declaration`](../language/grammar.md#r-syntax.class-declaration)).
**Why:** the book's grammar is a declarative one, the formal model
proving that the parsing expression grammar recognizes the same texts;
an ordered choice that matters is then a condition the declarative
grammar states, and the language stays Bracha's. Decided with the user
on 2026-12-11 (`docs/design/formal-model.md`, "When they disagree",
decision 25; "The book", decision 9).

## A class's type parameters take two forms

**Bracha §6:** `typeParameterDecl → langleBracket lbracket identifier
(comma identifier)* rbracket rangleBracket`, as in `class Map <[K, V]>
new: capacity <Integer>`.
**This book:** that form and the form of Bracha's canonical grammar,
`[`, type parameters each with an optional bound after `<:`, and `]`,
as in `class List[E <: Object]`; a class takes one of them at most
([`syntax.type-parameters`](../language/grammar.md#r-syntax.type-parameters)).
**Why:** the specification writes the first form, so the canonical
grammar does not displace it, and the canonical grammar
(`NewspeakGrammar.ns`, `TypedNS3Grammar`, `typeParameterDecl`), whose
type productions this book takes where the specification has none,
writes the second; both are Bracha's. Decided with the user on
2026-12-11 (`docs/design/formal-model.md`, "Type annotations follow the
canonical type grammar", decision 26).

## Every selector stands in a where clause's message form

**Bracha's canonical grammar:** `inferenceExpr = argInferenceExpr |
receiverTypeInferenceExpr | returnTypeInferenceExpr |
messageInferenceExpr` (`NewspeakGrammar.ns`, `TypedNS3Grammar`), an
ordered choice, so in `where { R:: receiverType message of (arg 1) }`
the bare `receiverType` is taken, the entry then fails at `message`, and
the clause is refused, though `receiverType` is a unary selector the
message form takes.
**This book:** the message form is tried first, so every selector,
`receiverType` included, stands in it and that clause is accepted
([`syntax.where-clause`](../language/grammar.md#r-syntax.where-clause)).
**Why:** the refusal is an artefact of the choice's order, not a rule
anyone wrote, and a declarative grammar would have to state it as a
condition of its own. Decided with the user on 2026-12-11
(`docs/design/formal-model.md`, "Type annotations follow the canonical
type grammar", decision 32).

## A non-integral literal is a binary float

**Bracha §5.1.1:** "Non-integral numbers denote an object that obeys the
protocol of class `FixedPointNumber`", an exact decimal.
**This book:** `2.5` and `1e3` denote the binary64 `Float` nearest their
value ([`semantics.literal.float`](../language/semantics.md#r-semantics.literal.float)),
rounded as IEEE 754 rounds to nearest, a tie to even, a value beyond the
finite range to an infinity and one below the subnormal range to a zero
([`semantics.literal.float.tie`](../language/semantics.md#r-semantics.literal.float.tie),
[`semantics.literal.float.range`](../language/semantics.md#r-semantics.literal.float.range)),
so `(0.1 + 0.2) = 0.3` answers `false`; an exact decimal is a class of
its own, `Decimal`, with a literal of its own, `2.50s`, which is a gap
([`semantics.gap.decimal`](../language/semantics.md#r-semantics.gap.decimal)).
**Why:** a non-integral literal is a float in every language a reader
comes from, a float is what numeric code needs to be fast, and an exact
decimal is better asked for where it is meant; Bracha's own
implementation makes such a literal a `Fraction` and calls it "a bug".
Decided with the user on 2026-11-23 (`docs/design/specification.md`, "The
second batch's deviations", decision 1).

## A string literal holds the code points it is written with

**Bracha §5.1.5:** a string literal's value is "the encoding of the
string in Unicode normal form C".
**This book:** a string literal holds the code points its source text
holds, so a decomposed `é` is two code points and differs from a
precomposed one
([`semantics.literal.string`](../language/semantics.md#r-semantics.literal.string)).
**Why:** no language normalizes its literals, nor do Bracha's
implementations; normalizing only literals leaves every string built at
run time as it was, which is where decomposed text comes from, and the
tables cost about 127 KB of the binary. Decided with the user on
2026-11-24 (`docs/design/specification.md`, "The second batch's
deviations", decision 2).

## A module root's clauses are checked before anything runs

**Bracha §6.1:** a top-level class's inheritance clause is evaluated "as
if it was a top level expression", where it "will almost certainly
fail" -- when it is evaluated.
**This book:** a module root may write only the seven clauses of
`Object` and `Value` that work, and any other is a resolve error before
anything of the program runs
([`semantics.module.root-rule`](../language/semantics.md#r-semantics.module.root-rule)).
**Why:** a root has no enclosing object, so the only classes its clause
can reach are the ones the rule names, and a program must not run when
its artifact cannot be built -- left to evaluation, a module nothing
instantiated ran under `run` while `build` refused it. Decided with the
user on 2026-09-30 and adopted on 2026-11-24
(`docs/design/object-model.md`, "Mixin application", "The root rule").

## A setter send to a local answers its argument

**Bracha §3.6, §5.7, §6.3.2:** a local is a slot of its activation, an
implicit-receiver send is sent to the current activation first, and a
slot's setter "returns the receiver of the message", so `x: e` to a
local would answer the activation itself.
**This book:** `x: e` to a mutable local writes it and answers the value
of `e`, as `x:: e` does
([`semantics.send.local-setter`](../language/semantics.md#r-semantics.send.local-setter)).
**Why:** Bracha's canonical compilers compile both forms to the same
local write, whose value is `e` (`NewspeakCompilation.ns`,
`processLocalWrite:`; `Newspeak2PrimordialSoupCompilation.ns`,
`localWriteNode:`), and make no object of the activation for it;
answering it would hand a program its own activation, which Bracha §3.5 reaches
only through mirrors. Decided with the user on 2026-11-25
(`docs/design/dispatch.md`, "Setter sends").

## NewspeakNext is a second dialect

**Bracha §8.1:** a compilation unit's language id names the language it
is written in, and the specification describes one syntax.
**This book:** a module headed by `NewspeakNext` is read in a second
dialect, whose lexical structure and grammar are Newspeak3's but where a
`lex.next.*` or `syntax.next.*` rule says otherwise
([`syntax.dialect`](../language/grammar.md#r-syntax.dialect),
[`lex.next.dialect`](../language/lexical-structure.md#r-lex.next.dialect)):
a class header without `=`, its superclass clause after `extends` and
each mixin application after `with`, a clause's receiver an expression
in parentheses, `class W extends (platform ui) Panel {} {}`
([`syntax.next.class-declaration`](../language/grammar.md#r-syntax.next.class-declaration),
[`syntax.next.inheritance-clause`](../language/grammar.md#r-syntax.next.inheritance-clause),
[`syntax.next.inheritance-clause.parenthesized`](../language/grammar.md#r-syntax.next.inheritance-clause.parenthesized),
[`syntax.next.mixin-application`](../language/grammar.md#r-syntax.next.mixin-application));
class bodies, method bodies and closures in braces and tuples in
brackets, each method begun by the word `method` after its access
modifier, `class A {} { method at: i { return [i. {:x | x}] } }`
([`syntax.next.class-body`](../language/grammar.md#r-syntax.next.class-body),
[`syntax.next.method`](../language/grammar.md#r-syntax.next.method),
[`syntax.next.block`](../language/grammar.md#r-syntax.next.block),
[`syntax.next.tuple`](../language/grammar.md#r-syntax.next.tuple));
a return written with the word `return`, reserved where a name stands,
and a return type after the arrow `->`, `method size -> <Integer> { return 0 }`,
`^` refused
([`syntax.next.return`](../language/grammar.md#r-syntax.next.return),
[`syntax.next.return-type`](../language/grammar.md#r-syntax.next.return-type),
[`lex.next.reserved-words`](../language/lexical-structure.md#r-lex.next.reserved-words),
[`lex.next.caret-refused`](../language/lexical-structure.md#r-lex.next.caret-refused));
block types in braces, tuple types in brackets, a bound after
`satisfies` and no closing `>` split from the token it touches
([`syntax.next.type`](../language/grammar.md#r-syntax.next.type),
[`syntax.next.type-parameters`](../language/grammar.md#r-syntax.next.type-parameters),
[`syntax.next.closing-angle`](../language/grammar.md#r-syntax.next.closing-angle));
no `||` split into two `|`, a simultaneous slot section between two
`||` ([`syntax.next.vertical-bar`](../language/grammar.md#r-syntax.next.vertical-bar),
[`syntax.next.slot-section`](../language/grammar.md#r-syntax.next.slot-section));
strings with escapes and interpolations, raw and multi-line strings,
digit separators and base prefixes
([`lex.next.string`](../language/lexical-structure.md#r-lex.next.string),
[`syntax.next.interpolation`](../language/grammar.md#r-syntax.next.interpolation),
[`lex.next.number.separator`](../language/lexical-structure.md#r-lex.next.number.separator));
and `method`, `extends`, `with`, `object` and `satisfies` contextual
words, each a name wherever its tokens do not make it the word
([`syntax.next.unreserved-word`](../language/grammar.md#r-syntax.next.unreserved-word)).
A NewspeakNext module means what the Newspeak3 module written the same
way in Newspeak3's syntax means, but for the constructs that have no
Newspeak3 form: a clause's parenthesized receiver and an interpolated
string, each today a gap raised where it runs
([`semantics.gap.parenthesized-receiver`](../language/semantics.md#r-semantics.gap.parenthesized-receiver),
[`semantics.gap.interpolation`](../language/semantics.md#r-semantics.gap.interpolation)).
Newspeak3 stays as it is, and
both dialects are read for good.
**Why:** most of the rules Newspeak3's grammar needs beyond a plain
reading come from delimiters that mean several things -- `=` before a
factory's pattern and before a superclass clause, which needs the class
header's two readings, `|` and `||` as delimiters and as selectors,
which need splits and joins, a `>` closing a type split from the token
it touches -- and a syntax whose delimiters mean one thing each needs
none of them. `^` meant both a return and a return type; the word
`return` and the arrow `->` each mean one thing. A method begins with
the word `method` because a
declaration that begins with a word is the one the tools an agent
reaches through the Model Context Protocol write and find reliably.
Decided with the user on 2026-12-11, 2026-12-15 and 2026-12-18
(`docs/issues/0421-newspeaknext-has-no-syntax-of-its-own.md`;
`docs/design/formal-model.md`, decision 33).

## Gaps

- **Exact decimals** (Bracha §5.1.1): the class `Decimal` and its
  literal are decided and not built
  ([`semantics.gap.decimal`](../language/semantics.md#r-semantics.gap.decimal)).
- **Immutable tuples** (Bracha §5.1.7): a tuple literal is a mutable
  `Array` until `ImmutableArray` is built
  ([`semantics.gap.immutable-array`](../language/semantics.md#r-semantics.gap.immutable-array)).
- **Pattern literals** (Bracha §5.1.9) signal an error when evaluated
  ([`semantics.gap.pattern`](../language/semantics.md#r-semantics.gap.pattern)).
- **Interpolated strings**, NewspeakNext's, signal an error when
  evaluated
  ([`semantics.gap.interpolation`](../language/semantics.md#r-semantics.gap.interpolation)).
- **A superclass clause's parenthesized receiver**, NewspeakNext's,
  signals an error when its class is first reached
  ([`semantics.gap.parenthesized-receiver`](../language/semantics.md#r-semantics.gap.parenthesized-receiver)).
- **Actors** (Bracha §3.7, §5.6): there are no actors, promises or far
  references, and an asynchronous send signals an error when it runs
  ([`semantics.gap.actors`](../language/semantics.md#r-semantics.gap.actors)).
- **Tail calls** (Bracha §3.6), *Unimplemented* there, are not
  eliminated ([`semantics.gap.tail-calls`](../language/semantics.md#r-semantics.gap.tail-calls)).
- **Reflection** (Bracha §8.2): no mirror changes the class of an
  individual object
  ([`semantics.gap.reflection.object-class`](../language/semantics.md#r-semantics.gap.reflection.object-class))
  or reaches an activation
  ([`semantics.gap.reflection.activation`](../language/semantics.md#r-semantics.gap.reflection.activation)).
- **Object literals** (Bracha §5.1.10), *Unimplemented* there, are not
  parsed in Newspeak3, and in NewspeakNext parsed and refused where they
  begin ([`syntax.gap.object-literal`](../language/grammar.md#r-syntax.gap.object-literal)).
- **Chains** (Bracha §5.4.4), *Unimplemented* there and without a grammar,
  are not parsed ([`syntax.gap.chain`](../language/grammar.md#r-syntax.gap.chain)).
- **Class declarations as expressions** inside a method or a closure
  (Bracha §6), *Unimplemented* there, are not parsed
  ([`syntax.gap.class-expression`](../language/grammar.md#r-syntax.gap.class-expression)).
