# The formal model

The grammar of ns-next is modelled in Lean 4 and proved: the lexical
structure and the grammar of the specification book as a declarative
grammar, a parser of the book's PEG proved to accept exactly what that
grammar derives, with exactly the tree it derives, and differential tests
that hold `ns-syntax` to the model on every program the repository has
and on programs the model generates. The model is the one source of
the grammar chapter's productions and of the lexical chapter's: the
book's grammar and lexical blocks are generated from it, the lexical
productions from data each production of which is proved equal to the
relation the lexer is proved against ("The book"). It is the first
layer of the formal model
([issue 417](../issues/0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md),
closed with it); the static and the dynamic semantics, algorithms of the
runtime and a type checker are its later layers, each an issue of its
own (below).

The design below was decided with the user on 2026-12-08 and
2026-12-09, one question at a time, and the questions building the
grammar raised from 2026-12-11 to 2026-12-14 likewise; each section
names the decision's reasons and the options it was chosen over. The
first layer is built, in two batches, but for two of the proofs its
proposal named, listed below. The first, the lexer: the Lean
project `formal-model/` and its gate, the lexical structure as a
declarative segmentation, a lexer proved to compute its one solution,
and the comparison of `ns-syntax`'s lexer and the plugin's with it over
every source of the repository and over generated texts ("The lexical
model", "The differential run"). The second, the grammar: the book
states the decided grammar, and `ns-syntax` reads it -- type
annotations by the canonical type grammar, the class header's two
readings, pattern literals kept structured, vertical bars read as
Bracha's, a `||` split where a `|` is expected, a binary selector that
begins with `||` and goes on, the dialect the language id selects,
which the parser carries, and every parser diagnostic naming the rule
of the book that refuses its text. The grammar is two dialects'
(decision 33, [issue
421](../issues/0421-newspeaknext-has-no-syntax-of-its-own.md)):
Newspeak3's, and NewspeakNext's, which is Newspeak3's but where a
`syntax.next.*` rule says otherwise -- its brackets, its class header
with `extends` and `with`, its types, its bars, its interpolated
strings, its parenthesized superclass receiver, its object literal
refused as a gap, its contextual words, its methods beginning with
`method`, its return `return` and its return type after `->`
(`r[syntax.dialect]`) --, each difference a constructor of `Derives`
and an arm of `grammarTable` holding in its dialect alone, so that
every theorem below holds in both, and every differential run, long
input and generated frame below reads both; and the model has the grammar's
alphabet and the abstract syntax ("The grammar's alphabet and the
abstract syntax"), the grammar over tokens with its side conditions
("The grammar as a declarative relation"), and the book's PEG as data
with its interpreter, the reference parser ("The reference parser").
The reference parser's theorems are built on the interpreter's weight
invariant (`Weight.lean`), a derivation's reading of its frontier
(`Levels.lean`), the PEG's big-step meaning, proved deterministic
(`Semantics.lean`), the interpreter's frame loop proved to compute it
(`FrameLoop.lean`), the meaning's successes proved to derive, what
`parse` accepts placed where the question of the first alternative is
answered at what its run reaches, and so `Valid` there
(`Soundness.lean`), completeness reduced to obligations at the PEG's
choice points (`Completeness.lean`) and those obligations discharged --
by the first token over the shapes the grammar tells tokens apart by
(`Shapes.lean`, `FirstFollow.lean`, `Starts.lean`, `SiteCheck.lean`,
their literal tables recomputed in `Tables.lean`), by the lockstep
clause where the first token does not settle them (`Lockstep.lean`),
and at the PEG points from their constructors' premises
(`Points.lean`) --, every derivation bracket-balanced (`Brackets.lean`),
an expression without a labeled choice answering one level deeper what
it answers, or the nesting limit's throw (`Deeper.lean`), the class-side
lemma, which excludes a class declaration's reading through its first
alternative followed by `:` wherever the second alternative succeeded,
by first shapes, those brackets and that deeper run (`ClassSide.lean`),
the levels of readings agreeing on inputs no heavier than the tokens
(`Stability.lean`), and the negative premises answered by one induction
on the input's weight, which gives its soundness (`parse_sound`) and its
strong completeness (`parse_complete`) (`Exclusion.lean`); from them
the grammar's unambiguity (`valid_unique`), the labels' safety
(`labels_change_no_derivation`) and the soundness of its refusals
(`parse_refusal_sound`) (`Unambiguity.lean`);
and the lexer composed with the grammar (`parseText_spec`,
`Composition.lean`) ("The reference parser's theorems"); the abstract
syntax of a derivation tree, `abstractOf`, layout changing nothing it
says (`abstractOf_layout_free`, `Abstract.lean`) and every valid tree
having one (`abstractOf_of_valid`, `AbstractTotal.lean`), and
`dump-syntax`, whose JSON the model reads back byte for byte ("The
abstract syntax of a derivation tree"); the grammar's differential
run, `ns-syntax`'s parser and its editor's recovery held to the
reference parser over every source and over fixtures of every refusal,
and over generated programs proved to read back as themselves
(`parseText_print`, `Generate.lean`, `GenerateProofs.lean`) ("The
differential run"); and the book's grammar blocks, printed from the
relation's constructors and the PEG's table by `generate-grammar`, each
premise as a predicate proved to read the same declaratively and as
the PEG (`Lookaheads.lean`), and the lexical chapter's productions,
printed from the model's data and each proved equal to the relation of
the segmentation it states (decision 45), both checked current by the
gate ("The
book"). `formal-model/README.md`, "The layout", says what each module
holds. Not built: the proof that every production is reachable and
productive ([issue
423](../issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md)),
the printer's round trip ([issue
424](../issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md)),
and the later layers, which follow NewspeakNext's syntax: the static semantics
([issue 425](../issues/0425-the-static-semantics-are-checked-by-no-formal-model.md)),
the dynamic semantics as a reference interpreter ([issue
426](../issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md)),
the runtime's algorithms ([issue
427](../issues/0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md))
and a checker of the optional types ([issue
428](../issues/0428-no-checker-of-the-optional-types-is-proved-sound.md)).

## Why

What ns-next guarantees about its syntax is checked by examples: the
goldens, the corpus, the core library, the benchmarks, the lexer
comparison with the plugin and the formatting gate. They show that the
programs the repository has are read as intended; they say nothing of
the programs it does not have. A PEG decides every ambiguity silently
by the order of its choices, so an ordered-choice artefact -- `lazy
public = 1.` refused because the choice that reads `lazy` as a modifier
comes first -- is a rule of the language that no one chose.

The approach is verification-guided development, as AWS Cedar's: the
grammar is modelled and proved in Lean, `ns-syntax` follows it, and
differential tests between the executable model and Rust bind the two --
the proof does not cover the Rust code, the tests find where it departs.
No Rust is translated to Lean, and no crate depends on Lean.

## The model

**A declarative grammar and the PEG, proved to agree.** The model holds
two forms of the grammar. The declarative one -- a context-free grammar
with its side conditions -- states what valid Newspeak is. The PEG is
the procedure the book and `ns-syntax` follow. The theorem is CakeML's:
the PEG parser is sound and strongly complete for the declarative
grammar -- it accepts exactly the texts the grammar derives and that are
well formed, and answers the one tree they derive -- and the grammar's
unambiguity follows from it. Where the proof fails, at an ordered-choice
artefact, the case is decided explicitly: a side condition of the
grammar, or a change to the book (decision 1). A PEG is deterministic by
construction, so a proof of the PEG's determinism alone says nothing
about whether it reads what is meant. The declarative grammar states
each point where the PEG's order, a predicate or a greedy part changes
the language as a premise of the alternative it decides ("The grammar as
a declarative relation").

**The alphabet: tokens with an adjacency bit.** The grammar's terminals
are tokens that carry whether they touch the token before, as Rust's
`Spacing::Joint` and `Alone`. The lexer reads a binary selector by
maximal munch, `>>` one token, and the grammar joins where the lexer
keeps apart what the language reads as one: a negative literal is a `-`
joined to digits where a primary stands, and a binary selector that
begins with `||` and goes on is the token `||` and the tokens joined
after it, wherever the grammar expects a binary selector.
`ns-syntax`'s lexer keeps its tokens; a projection, a sign merged with
its number, is tested to map the model's tokens onto Rust's (decision
2). The grammar splits a token at two places only. Where a type
annotation, `<…>` or `^<…>`, or a pattern literal closes, a binary
selector that begins with `>` is read as the closing `>` followed by
the rest of its characters, read by the lexical rules -- the book
already reads a pattern's `>>` so, `<x: <y: 1>>` (`r[syntax.pattern]`)
-- so that `| count <Integer>| … |` and
`run ^<Integer>= ( … )` read as Bracha's grammar, which reads without
a scanner and takes `>` there as one character
(`NewspeakGrammar.ns`, `rangleBracket`), reads them -- as the Java
specification reduces `>>` to `>` where a type argument list closes
(JLS §3.2) (`r[syntax.closing-angle]`). And where a `|` is expected --
a block's parameters' end, a slot section's delimiters -- the token
`||` is read as two `|`, so that `[:x || t | t]` ends the parameters
and opens the temporaries, and a simultaneous section's `||` may be
written `| |`, `( | | a = 1. | | ^a )`, as Bracha's grammar reads them,
which has no `||` token -- its `vbar` is one character, whitespace
allowed before it (`NewspeakGrammar.ns`, `vbar`, `blockParameters`,
`seqSlotDecls`, `simSlotDecls`) (`r[syntax.vertical-bar]`). Where a
binary selector is expected, `||` stays a selector, joined with what
touches it (decision 28, with the user on 2026-12-11: the lexer and its
proofs unchanged; the alternative, every special character a token of
its own and every selector the grammar's join, rebuilt the first
batch's core for the same language, and refusing the reading left a
deviation from the canonical grammar. Extended with the user the same
day from the closing `>` to the bar, as Bracha, whose grammar has no
`||` token. On 2026-12-13 the closing `>`'s split was held to the kinds
a lexed selector's characters are read as, so that a token list no
lexer makes splits into no bracket and no `:`; its reasons, the JLS's
split and a context-free lexer, stand, and no text reads otherwise).

**The lexer in two levels.** Lexically, a declarative segmentation of a
text into tokens, whitespace and comments -- maximal munch, the book's
exceptions (`|`, `///`, `""""`, a number's optional parts taken only
when complete) as explicit clauses, nested comments as a recursive rule
-- and a lexer function proved to compute its unique solution;
syntactically, the grammar over tokens; a small theorem composes them.
The prior art is Ausaf, Dyckhoff and Urban's POSIX lexing (ITP 2016) and
Verbatim++ (CPP 2022) (decision 3).

**Side conditions by kind**, as ECMA-262 states its own: the token-local
ones -- a radix's validity, `lazy` and `where` by their text -- as "but
not" predicates on terminals; no access modifier on a module's class
and a reserved word where a name stands as a well-formedness relation
over the tree (decision 4). Each condition stands where Bracha's PEG
puts it: the module's class derives its access modifier
(`NewspeakGrammar.ns`, `classDecl → accessModifier opt , …`,
`toplevelClass → classCategory , classDecl`, lines 221-222), which
§8.1 refuses of the tree; the cascades are productions -- no cascade
of an implicit keyword send, a cascade only after a primary and a
message to it (`msgCascade → nonEmptyMessages , cascadeMsg star`,
`cascadedMessageExpression → primary , msgCascade opt`,
`sendExpression → keywordHereSend | cascadedMessageExpression`, lines
136-139) --; and at most one message in an inheritance clause is a
production too (decision 25). Each stands there because the grammar
reads as Bracha's does, as the user decided on 2026-12-11 for the class
declaration and the reserved words. The reserved words moved from the
terminals to the tree with the user on 2026-12-11: as Bracha's grammar
reads them, a name is any identifier and his compiler refuses a
reserved word after the parse, so a forbidden word is an error, never a
reason to read the tokens another way -- `class A = p = nil () ()`
keeps its factory and is refused for `nil`, and wherever the grammar
chooses between two readings, the choice is decided by derivation
alone. `primary`'s `name but not
reservedWord` stays a predicate on the terminal: it refuses nothing,
only routing `self`, `nil` and the others to the alternatives that
spell them. The model states the tree's conditions as `Refuses` and
`WellFormed` ("The grammar as a declarative relation"), each naming its
rule.

**Type annotations follow the canonical type grammar.** The
specification has no productions for types; the canonical
implementation's `NewspeakGrammar.ns` has a full one (type expressions
with `|`, `;` and `/`, type arguments, tuple and block types, type
parameter declarations, `where` clauses, generic keywords), and where
the specification is silent the canonical implementation decides. The
book, the model and `ns-syntax` take it, and the abstract syntax carries
structured types, the ground of the later type checker; `ns-syntax`
parses them so ([frontend.md](frontend.md), "AST"). Before it did, the
corpus, the core library, the goldens and the benchmarks were checked
against the canonical grammar, and each source that did not conform went
to the user, to be changed or to widen the grammar (decision 5, revised
2026-12-09: the first answer, balanced runs, rested on an inventory that
had missed the canonical grammar's type productions).

The inventory was taken on 2026-12-11: of the 16,914 annotations of the
959 sources, every one but §6's `class Map <[K, V]> new: …` in the
golden `spec_6_a_generic_class_declares_its_type_parameters.ns` is
derived by its canonical production. Three decisions followed with the
user that day:

- **A class's type parameters take both forms** (decision 26): §6's
  `<[K, V]>`, identifiers only, as the specification writes it, and the
  canonical `[E <: Bound, …]`; the specification is not silent there,
  so the canonical grammar does not displace it. Both on one class are
  refused.
- **What today's balanced runs accept beyond the canonical grammar is
  refused** (decision 27, each case asked on its own): type arguments
  after any primary but a name and a unary selector -- the book's
  `(Box)[Integer]` among them, and the expression envelope's type
  arguments after a `)` with it --; `<Type>` after a unary pattern's
  selector, where only `[T]` and `^<…>` follow; a bound in a selector's
  type parameters, which are identifiers; and inside `<…>` and
  `where { … }` anything but one `typeExpr` and the canonical entries,
  `<:` standing only in a type parameter and a where clause's entry.
  None was ever decided -- each was a by-product of reading balanced
  runs -- and no source uses one.
- **The canonical forms `ns-syntax` refuses today are taken**, by
  decision 5 itself: a generic keyword pattern and send,
  `pick[T]: x or: y`, `self make[Integer]: 3`, and type arguments after
  a superclass clause's unary message, `Object new[Integer]`; and an
  annotation's `>` touching the character after it (decision 28,
  above).

Writing the grammar into the book and parsing it raised five more,
decided with the user the same day:

- **Type arguments follow every name the canonical `slotName` reads**
  (decision 29): the reserved words included, `self[T]`, `super[T]
  foo`, `nil[T]`, `true[T]`, `false[T]`, `outer[T] N`, and `outer
  N[T]` as a unary message with type arguments (`r[syntax.primary]`).
  Decision 27's "a name" means the canonical grammar's positions,
  which these are.
- **A setter keyword ends a where clause's bound without a split**
  (decision 30): where the bound's last type primary and the `::`
  stand, a setter keyword token reads as that name and `::`, a
  production over the book's tokens as the unbounded `R:: receiverType`
  is, so `where { E <: B:: arg 1 }` is accepted and decision 28's splits
  stay the only ones (`r[syntax.where-clause]`).
- **A generic keyword pattern takes full type arguments** (decision
  31): its brackets are the canonical `typeArguments`, so
  `pick[List[T]]: x` is accepted, as the canonical grammar has it
  (`r[syntax.generic-keyword]`).
- **Every selector stands in a where clause's message form** (decision
  32): the message form is tried before the bare `receiverType`, so
  `where { R:: receiverType message of (arg 1) }` is accepted, where the
  canonical grammar's order refuses it -- an artefact of ordered choice,
  not a rule, recorded in the appendix of differences.
- **A keyword ends a block type's argument type without a split**
  (decision 35): where an argument type's last type primary and the
  next argument type's `:` stand, a keyword token reads as that name and
  that `:`, so `<[:Class:Symbol]>` is the argument types `Class` and
  `Symbol` (`r[syntax.type]`). Bracha's canonical grammar is scannerless
  and reads it so, `corpus/modules/NamespacingForSqueak.ns` writes it,
  and it is decision 30's move: a production over the book's tokens,
  decision 28's splits staying the only ones.

**The language id selects the dialect**, as §8.1 says it identifies the
language a compilation unit is written in: `Newspeak3` or no id, the
grammar of today; `NewspeakNext`, a dialect of its own
(`r[syntax.language-id]`, `r[syntax.dialect]`). A module's dialect is
decided before its first token, from its characters: NewspeakNext where
the first token after whitespace and comments is the identifier
`NewspeakNext`, Newspeak3 otherwise (`r[lex.next.dialect]`), the
decision the language id makes wherever the text lexes; a code body the
debugger evaluates takes the dialect of the module its frame stands in.
Two decisions with the user on 2026-12-11:

- **The dialects' syntaxes differ, and every layer takes the dialect**
  (decision 33): NewspeakNext's lexical structure and grammar are
  its own ([issue 421](../issues/0421-newspeaknext-has-no-syntax-of-its-own.md)),
  each of its rules a `lex.next.*` or `syntax.next.*` rule beside
  Newspeak3's, so `ns-syntax`, the dumps, the differential tests and the
  model carry the dialect. `ns-syntax` decides it before the first token
  (`dialect_of`), lexes and parses in it and gives it to the module
  (`Module::dialect`), and `parse_code_body` takes the dialect of the
  module the code stands in, which the debugger's evaluation reads from
  the module text its frame's metadata is compiled again from
  (`docs/design/frontend.md`, "The module header"). The model's lexical
  structure takes the dialect -- the segmentation, the lexer,
  `lexReading` and the generator, every theorem about them stated for
  every dialect ("The lexical model") -- and its grammar derives in it
  (`Derives dialect`). NewspeakNext's rules come to Rust and to the
  model together, a rule at a time; the two dialects derive the same
  trees but where a rule of NewspeakNext's own says otherwise -- its
  brackets: the class body, the method, the closure and the tuple, each
  a constructor of `Derives` and an arm of `grammarTable` of its own,
  its refusals labeled with its `syntax.next.*` rule -- and its class
  header: the declaration without `=` and its factory pattern, which no
  `extends` begins but the unary pattern `extends` before a `{`
  (`classFactory`, a PEG point at both alternatives), the superclass
  clause after `extends` with its mixin applications after `with`
  inside NewspeakNext's `inheritanceListAndOrBody`, and the clause's
  messages, which take `with` as a unary message only before a `{`
  (`message`'s NewspeakNext alternatives over `clauseUnaryMessage`,
  `clauseBinaryMessage` and `clauseKeywordArgument`, the terminal
  `nameButNotWith`, and the PEG points `messageWithNext` and
  `clauseUnaryMessageWith`, whose premise `beginsWithLeftBrace` is the
  `&"{"`) -- and its contextual words: a primary that is a name, a PEG
  point of its own, is no `object` before a `{` or `extends`
  (`primaryNameNext`'s premise `beginsWithObjectLiteral`), where the PEG
  throws `syntax.gap.object-literal` before the name
  (`r[syntax.next.unreserved-word]`), and a method begins with the word
  `method` after its access modifier, which commits it, the pattern and
  the body's `{` labeled `syntax.next.method` (`methodWithModifierNext`,
  `methodWithoutModifierNext`, `r[syntax.next.method]`) -- and its
  types: the block type in
  braces and the tuple type in brackets (`blockTypeNext`,
  `tupleTypeNext`, a type factor's `&"{"` and `&"["` swapped,
  `r[syntax.next.type]`), a bound after the word `satisfies`
  (`typeParameterNext`, `whereClauseEntrySetterBoundNext`,
  `whereClauseEntryColonsNext`, `r[syntax.next.type-parameters]`,
  `r[syntax.next.where-clause]`), the closers' and the type parameters'
  and where clauses' labels NewspeakNext's own, and a closing `>` that
  splits nothing, missing labeled `syntax.next.closing-angle` -- and its
  bars: a `||` split nowhere, so that `expectedBar` is the token `|`
  alone, and the simultaneous slot section between two tokens `||`
  (`slotSectionSimultaneousNext`, `r[syntax.next.slot-section]`,
  `r[syntax.next.vertical-bar]`), the sequential section's constructor
  shared with Newspeak3 and its PEG alternative labeled
  `syntax.next.slot-section`; the two stay a labeled choice, as
  Newspeak3's, which reads as a plain one would -- the same language
  and the same refusals -- since no text begins both alternatives, the
  negative premise vacuous -- and its interpolated strings, a primary of
  its own (`primaryInterpolationNext`, `r[syntax.next.interpolation]`),
  and a superclass clause's or mixin application's receiver in
  parentheses (`receiverClauseParenthesized`,
  `r[syntax.next.inheritance-clause.parenthesized]`). Every other
  constructor holds in both dialects, so that the two grammars differ
  exactly where a `syntax.next.*` rule says (`r[syntax.dialect]`). A production
  only NewspeakNext reaches stands in Newspeak3's table too, since every
  production has an alternative in both, so the mixin applications have
  no production of their own: its superclass clause followed by `with`
  would put `with` in Newspeak3's follow of the clause, whose message may
  send `with`. `extends`, `with`, `object`, `satisfies` and `return` are
  shapes of their own, 57 to 61, after every other kind's, so that no
  shape was renumbered (`headerWords`); NewspeakNext's primary reads a
  name that is none of its seven reserved words
  (`nameButNotReservedNext`), and a generic keyword sent to the implicit
  receiver is `implicitKeywordMessage`'s, whose name is any but `return`
  (`nameButNotReturn`), so that no NewspeakNext expression begins with
  `return`; the lockstep clause steps both sides where
  a predicate meets a nonterminal it unfolds (`stepSide`), so that a
  type factor's `&"["`, whose block type's first shapes the one table
  over both dialects counts with the tuple type's, is settled by the
  dialect's own unfolding; the PEG's analysis reads a throw over a
  negative predicate, `!x^r`, as throwing only where `x` may succeed or
  throw (`startsOf`), so that the object literal's refusal before the
  primary's name leaves the other first tokens to settle the primary's
  alternatives; and the class-side lemma, about Newspeak3's second
  alternative, takes the dialect to be Newspeak3 where it compares the
  declaration's pieces (`ClassSide.lean`). The tables the
  kernel checks the PEG against stay one over both dialects where a
  fact about them must hold whatever the dialect -- the first shapes the
  class-side lemma reads (`relationLookahead`) and the PEG's analysis
  (`grammarStarts`) -- and are one a dialect where what one dialect
  reads must not count in the other: the first shapes the follow and
  the site checks read (`dialectLookahead`), since NewspeakNext's
  `return` begins no expression, the follow (`relationFollow`), since a
  dialect's closing bracket ends no code body of the other, and the PEG
  points' constructors (`pointItems`). The lexer's decision
  of the dialect rests only on the pieces before the first token, which
  every dialect reads alike whatever its rules (`LeadsWith.inDialect`).
- **An unknown language id is refused** (decision 34,
  `r[syntax.language-id.unknown]`): once the id means something, reading
  a misspelt one silently as Newspeak3 is worse than refusing it, and no
  source writes another id: the corpus's 211 modules and its one
  reference module write `Newspeak3`, and of the goldens one writes
  `Newspeak3` and one `NewspeakNext`.

**An instance side's member that begins as a nested class is one**
(decision 38, the user's decision of 2026-12-13,
`r[syntax.instance-side]`). After `[accessModifier] "class" name` the
class declaration throws wherever it fails, so the PEG never reads such
a member as a lazy slot or a method, and `ns-syntax`, which tries a
nested class first on the same three tokens, refuses it alike: `class
where { T :: receiverType } = ( ^1 )` is refused on an instance side.
The book and the table write the commitment as a predicate,
`!([accessModifier] "class" name)` before the lazy slot and the method,
since a throw that decided a derivation would break `r[syntax.peg]`'s
promise that the labels change none; the predicate changes no input's
result, since where it fails `nestedClass` has succeeded or thrown
already, which `PegExamples.lean` checks over the members' shapes
against the table without it. The relation states the commitment as a
premise of `instanceSide` over the members' frontiers rather than as a
change to `method`, since the class side, which declares no nested
class, reads the same text as a method; `class = ( ^1 )` and `class: x
= ( ^1 )`, where no name follows, stay methods on both sides.

**The second alternative is barred only within the limit** (decision
39, the user's decision of 2026-12-13, `r[syntax.class-declaration]`,
`r[syntax.slot-section]`). The class declaration's reading without a
message pattern and the sequential slot section are taken only where
no reading through the first alternative nests within the limit from
where the node stands -- not where none derives at all. A reading
beyond the limit is refused anyway and must not block the second
reading, which may be valid; the PEG behaves so, since the labeled
choice catches the nesting limit's throw like every label of its first
alternative and tries the second; and the soundness of refusals is
stated within the limit anyway ("A module that derives only beyond the
limit"). The premise depends on the depth the node stands at, which a
derivation does not carry, so the relation leaves it out of `Derives`
and `Valid` checks it on the derived tree, by a walk that places each
node at its depth and its input (`Placed`, "The grammar as a
declarative relation"): `Derives` stays the book's productions alone,
a plain inductive relation without depths, and the premise is stated
where the book states the tree's conditions, beside `WellFormed`,
relative to where the node stands in the tree -- as the nesting limit
itself is a condition of the tree, not of a production. Where every
reading through the first alternative stays within the limit the two
formulations agree, and an `#eval` search over about two million
instances found none where they differ on a text believed valid; their
equivalence is an optional theorem, no longer a prerequisite. It
replaces the former half of the premise beyond the limit, which
`parse_sound` would have had to prove for every accepted run.

**`super` takes a message by its first tokens** (decision 40, the
user's decision of 2026-12-13, `r[syntax.super]`). After `super` and
its type arguments the book, the table and the relation ask only that a
message's first tokens follow, after a `<-:` or not -- a name, a
keyword, or a binary operator with an operand's first token after it
(`messageBegins`, `operandBegins`, `beginsWithMessage`) -- and leave
the message to the messages after the primary, as after any primary.
§5.10 asks only that a message follow `super`. Neither Bracha's
canonical grammar, whose `primary` reads `super` as a `slotName`
(`NewspeakGrammar.ns`), nor SOMns, which reads it as a name
(`MethodBuilder.getImplicitReceiverSend`), reads a message ahead.
`ns-syntax` already decides by the first tokens (`Parser::at_message`).
And the one lookahead whose reading the derived tree does not hold
goes: every reading a constructor of the relation holds is a subtree of
the derived tree, which `Placed` places. A message that begins but does
not complete is refused where its reading stops, under the rule of the
place, as `ns-syntax` refuses it: `super foo : 1` and `super foo<` in a
method's body under `r[syntax.method]`, which
`crates/ns-syntax/tests/parser_refusals.rs` pins.

**The class declaration keeps §6's shape** (decision 41, the user's
decision of 2026-12-13, `r[syntax.class-declaration]`). The class side
stays inside both alternatives of the class declaration, in the class
body, as §6 writes it (`newspeak-spec.md`, 2039-2043 and 2228), and the
negative premise is discharged by proof, not by a change to the
grammar, the book, the PEG's table, `ns-syntax` or the relation. Moving
the class side after the labeled choice would end both first
alternatives at a terminal, so that a seed of every input would answer
the premise, but it departs from §6's shape, and its claim that no text
changes would rest on a lemma the model then no longer proves: that
where the first alternative throws at the class side, the second does
not succeed. Restricting the readings the premise consults to those not
followed by `:` writes the PEG's greed into the relation, against
decisions 1 and 25, which state each PEG point as a declarative premise
over any prefix of the tokens. Catching only the nesting limit's throw
in the two labeled choices refuses texts the specification accepts,
`[:x | || x + 1]` among them. What a route would cost to build decided
nothing.

**A superclass clause's message carries no `<-:`** (decision 42, the
user's decision of 2026-12-14, `r[syntax.inheritance-clause]`,
`r[syntax.mixin-application]`, `r[syntax.eventual-send]`). The message
a superclass clause or a mixin application sends is a message clause,
§5.4.2's `messageClause`, which has no `<-:`; §5.6 writes the
asynchronous send as an expression's, and §6.1 and §6.3 make the
clause's message select the superclass's factory, whose initializer
runs on the new object at once, which an eventual send, answering a
promise, cannot do. So the book's `message` writes the four forms
without the leading `["<-:"]`, the table's `.message` and the
relation's four `message*` constructors with it, and
`class A = S <-: new ( ) ( )` and `class A = S <: M <-: new.` are
refused, as `ns-syntax` already refused them, which
`crates/ns-syntax/tests/parser_refusals.rs` pins; the clause message's
arguments stay ordinary expressions and may send asynchronously.
Bracha's canonical grammar accepts the token there and his compilers
drop it, which turns a text into a different program than it reads as;
following the specification keeps one reading. The generated programs
found the difference: the model accepted what `ns-syntax` refused.

**`→` reads declaratively, `←` as a PEG, and every predicate both
ways** (decision 43, the user's decision of 2026-12-14,
`r[syntax.peg]`, `r[syntax.super]`). Throughout the book a production
written `→` is read as a context-free grammar reads it and one written
`←` as a PEG reads it: the lexical structure's productions, which are
read the PEG's way, are written `←`, and a production quoted from
Bracha keeps his `→`, which the grammar chapter's notation says. Every
predicate in the grammar's `→` productions -- `&messageBegins`, which
reads `operandBegins` after a binary operator, and each other `!(…)`
and `&(…)` -- has a declarative reading of its own, a condition on the
tokens that follow, and the two named predicates have `→`
productions, so that the normative text stands without the PEG; each
premise's predicate is proved to read so and to be what the PEG's
predicate written alike decides ("The book"). Options
weighed: the lexical chapter's `→` kept, its notation saying it is read
the PEG's way, one arrow meaning two readings in two chapters; and the
predicates read as the PEG reads them, as the book first said, so that
the normative grammar could not be read without the PEG.

**An empty class side and an absent one are one abstract syntax**
(decision 44, the user's decision of 2026-12-14, `r[syntax.class-side]`,
`r[semantics.class-side]`). Bracha §6.3 writes `classBody → classHeader
sideDecl [classSideDecl]` and `classSideDecl → colon lparen
methodDecl* rparen`, the class side the mixin of the metaclass's
methods, and gives an empty one no meaning the absent one lacks; the
book's class side declares the class object's methods and nothing else;
and Bracha's parser makes an absent class side the very AST an empty
one is (`NewspeakParsing.ns:247-252` and `:290-297`, `classSide isNil
ifTrue: [ emptySide ]`). So the two are one program, and the abstract
syntax -- the model's `abstractOf` and `dump-syntax` alike -- reads
`: ()` as absent, while `ns-syntax`'s AST keeps it as written, `Some`
with no member, for the comments inside it and the printer that keeps
such a side when a comment stands there (`docs/design/frontend.md`,
"Empty parts as written"). The formatter's rule 8 drops an empty class
side (`formatting.md`), and with this reading its output means what its
input meant in the abstract syntax too, so the printer's round trip
(issue 424) needs no normalization for it. Options weighed: the AST
itself reading `: ()` as absent, which would leave a comment inside it
without an anchor; and the formatter keeping `: ()`, which would make
the one part rule 8 drops for saying nothing the one it keeps.

**The lexical productions are data, proved equal to the segmentation**
(decision 45, the user's decision of 2026-12-14). A production of the
lexical chapter that nothing compares with the relations the lexer is
proved against can drift from them unnoticed, as a grammar block could
before decision 43 printed them from the model. So the chapter's
notation is a type, `CharacterExpression`, with the meaning a parsing
expression grammar over characters has (`Matches`), each production a
value of it (`production`), and a theorem for each states that the
production, so read, is the relation of `Segmentation.lean` that
states its rule ("The lexical model"); `generate-grammar` prints the
chapter's regions from these values, and the gate checks them as it
checks the grammar chapter's ("The book"). The relations stay the
proofs' own: `lex_sound`, `lex_complete`,
`segmentation_exists_unique` and `Segments.unique` keep their
statements, and the equivalences tie the printed text to them. The
metadata comment's production was restated to say what the model
decides: `metadataComment ← "(*" whitespace* ":" tag ":" payload "*)"`
read the text past the comment's closing `*)`, where a tag holding
`*)` ends the comment first (`(* :a*) :`), so the chapter now prints
`metadataText ← whitespace* ":" tag ":" payload`, read against the
comment's text between `(*` and the `*)` that closes it, the comment's
extent being `blockComment`'s, and `r[lex.comment.metadata]` says so;
the language is unchanged. A raw string's closing delimiter repeats as
many `#` as its opening has (`r[lex.next.string.raw]`), which no
production of a fixed text states, so the notation holds a capture and
a back-reference, as pest's `PUSH` and `PEEK` do: `name:x` reads `x`,
then what follows it with each reference `name` read as a literal of
the characters `x` read, and a reference outside its capture fails; an
expression without a capture reads by the other constructors alone, as
it did before: its substitution leaves it as it is
(`substitute_of_not_mentions`), and one capture-free through every
production it reaches reads by `Matches` as by `PlainMatches`, `Matches`
without the capture's and the reference's constructors
(`matches_iff_plainMatches`), which every production but the raw
strings' is (`withoutCaptures_closed`,
`production_matches_iff_plainMatches`). The raw strings' productions are then
printed and proved as every other is (`rawString_matches`,
`rawMultiLineString_matches`), the capture read as the count of `#`s the
relations name; an infinite family of productions, one for each count, and prose
beside a production, which the model would print but not prove, were weighed.
Options weighed: the relations derived from
the data, which would restate the lexer's proofs over the data's
meaning for no gain the equivalences do not give; and the productions
kept by hand with a test comparing their text, which would compare
spellings and prove nothing about what they mean.

**A refusal names its label** (decision 36, the user's decision of
2026-12-11). The book's grammar carries labeled failures as Maidl,
Medeiros, Mascarenhas and Ierusalimschy define them ("Error reporting in
Parsing Expression Grammars", Science of Computer Programming, 2016;
LPegLabel implements them): a throw `e^r`, which ends the parse with the
rule `r` where `e` fails, and the labeled choice `p1 /{L} p2`, which
tries `p2` where `p1` throws a label of `L` and, where `p2` fails or
throws too, refuses with `p1`'s label (`r[syntax.peg]`) -- a variant of
the paper's choice, which answers `p2`'s outcome there, so that a
refusal names what the first reading, the one the grammar prefers,
expected. A refusal's rule is then part of the grammar: deterministic,
chosen where it helps, and provable, where the farthest failure applied
to the book names `syntax.type` and `syntax.generic-keyword` for
ordinary mistakes. Three rules govern the labels:

- **A labeled choice wherever a first alternative can throw while a
  later one can still derive**, one rule for every such choice, so that
  no site is decided on its own. `L` is every label that can be thrown
  beneath the first alternative.
  These are the choices `ns-syntax` reads speculatively under a
  checkpoint whose first reading reads the same tokens otherwise: the
  class declaration's two alternatives, the simultaneous slot section
  against the sequential one, the lazy slot against the method, and a
  where clause's three entry forms, and a message pattern's three forms,
  whose generic keyword pattern throws at its type arguments' 129th
  level where a unary pattern's type parameters, which open no level,
  can still derive (`class C128 = () ( m[T] = ( ) )` 128 classes deep);
  the unary pattern refuses a `:` after it, so that where no form
  derives, the refusal stays the generic keyword's.
- **Every other throw stands only where nothing around it could derive
  the input instead**, so that the labels accept and refuse exactly what
  the grammar without them does. Where a label would not be safe, the
  book leaves it out and `ns-syntax` names what the labels give: the
  next label met, or the start symbol's rule, `syntax.compilation-unit`,
  or `syntax.code-body` for a code body standing alone. A side
  condition on the derived tree -- a reserved word, a module's class's
  access modifier, an unknown language id, a radix number's digits --
  names its own rule and decides no choice (decision 37).
- **An optional part keeps its greedy commitment.** Where a label stands
  after an optional part, `[accessModifier] slotName`, the production is
  written `accessModifier slotName^r | !accessModifier slotName`, so that
  the predicate, not the label, refuses what the optional part's
  commitment refuses (`| public |`, `class A = self () ()`).

The reference parser's PEG has the throw and the labeled choice beside
its other operators, and the labels are proved safe -- the grammar
with them derives exactly what it derives without them
(`labels_change_no_derivation`, "The reference parser's theorems").

**A failure to derive comes before a condition** (decision 37, the
user's decision of 2026-12-12). A side condition applies to a derived
tree only. Where the tokens do not derive, the refusal is the label the
PEG meets -- a throw, a labeled choice's first label, or the start
symbol's rule -- whatever condition the tokens read so far break; where
they derive, it is the condition the tree breaks first in the text, the
one whose token comes first; where they derive and the tree breaks
none, the module is accepted (`r[syntax.peg]`). The alternative, the
first refusal in the text whatever it is, makes a condition met in a
part the parse later gives up name the module's refusal, and asks of
the model a reading of where a failure to derive stands, which a PEG's
answer does not carry. `ns-syntax` follows: `parse` and
`parse_code_body` answer a failure to derive first, as the parser met
them, and the conditions only where the module derives, by position
(`parser::derivation_failures_first`); a choice between two readings
asks only whether a reading failed to derive, a number that denotes none
counted as the condition it is; `parse_for_editor` answers every
diagnostic it met, in the order it met them, the conditions of a module
that does not derive among them. **The nesting limit is a throw** in
the parser: entering a 129th level throws `syntax.nesting-limit`, which
a labeled choice catches as any label of its first alternative --
`ns-syntax`'s choices between two readings count it a failure to derive
and try the other -- and nothing else does. A level is entered where its
reading is committed, at the points `ns-syntax` calls `enter` and
`r[syntax.nesting-limit]` names: a primary wherever an expression is
read, before its first token is looked at, an expression read only
where one can begin (`statementBegins`, `headerExpressionBegins`,
`elementBegins` in the table); a nested class behind the lookahead
`&([accessModifier] "class" name)`; a pattern, a block, tuple or
parenthesized type and type arguments behind the lookahead of their
opening token; an inference expression where it stands; and a setter
keyword once read (the coordinator's ruling on the review of
2026-12-12). The relation keeps the depth a property of the tree
(`nestingDepth`, `Refuses.tooDeep`), as `ns-syntax`'s one counter
measures it on what it derives; the parser realizes it as the throw;
and the reference parser's theorem relates the two. That the throw
changes no derivation of a text within the limit follows from
`parse_complete`, which accepts every valid tree, and so every tree
within the limit; the placement on commitment is what makes it hold:
a level is entered only where every reading of the text from there
enters it, so that a text within the limit never enters a 129th level
on the way to a reading it then gives up, and one beyond it throws
where every reading would go too deep.

**Two trees.** The relation speaks of derivation trees, and unambiguity
is proved on them. A function proved in Lean maps a derivation tree to
an abstract syntax -- declarations, sends, cascades, literals, blocks,
patterns, types; no parentheses or separators -- on which the
differential tests compare and on which the later layers work, as
CakeML's verified parser answers a parse tree and a verified translation
the abstract syntax (decision 6).

**Pattern literals structured**, in the model and in `ns-syntax`'s AST:
the parser keeps the structure it already recognizes, the spellings
kept for the printer, and the abstract syntax has pattern nodes;
their run-time construction stays unbuilt
(decision 21).

**Limits and gaps in two stages.** The model first states the language
without the nesting limit and with the object literal's production, as
the specification and Bracha state them; ns-next's language is that
language with the kinds `r[syntax.nesting-limit]` names nesting together
at most 128 deep, on one depth as `ns-syntax`'s one counter has it, so
that no parser reading them by recursion recurses deeper -- the refusal
naming the kind whose level exceeds the limit --, depth defined exactly
on the derivation tree (`nestingDepth`), and without the gaps. The
object literal has its production, which no other reaches, and its node
is a side condition's refusal naming its rule, so that building it later
drops the condition and changes no production (decisions 14 and 22);
class expressions and chains have no production, since the book says
neither where a class expression stands nor what a chain's grammar is,
and are refused because nothing derives them. A source
past the 4,294,967,295 bytes `u32` offsets hold is refused whole,
before any token is read: `ns-syntax` refuses it, so the limit is a
rule of the book (`r[lex.source]`) and of the model
(`Segments.tooLong`, `maximumSourceBytes`).

**What the model covers.** Metadata comments are comments to the grammar
-- the lexer model holds them -- and their payload, their attachment to
a target and the checks of `:module:` belong to the next layer, modules
and the resolver (decision 12). The debugger's code body is a second
start symbol of the same grammar, proved sound and complete too and
tested through `parse_code_body` (decision 15). `parse_for_editor`'s
recovery is outside the model and held to two properties over the same
programs: an input the model accepts gets exactly `parse`'s tree and no
error, an input it refuses at least one error (decision 16).

## The lexical model

The book's lexical structure, `docs/spec/language/lexical-structure.md`,
is modelled in `formal-model/FormalModel/Lexical/`, every rule of it
named by the declarations that state it in a `-- spec:` line, about
13,950 lines of Lean.

- **Characters and tokens** (`Characters.lean`, `Token.lean`): the
  character classes by code point, the book's tables row by row as
  theorems (`special_iff_listed`, `reserved_words_are_six`,
  `punctuation_is_eighteen_tokens`), `TokenKind` -- the book's kinds of
  token, a decimal and a radix number, a single- and a double-quoted
  string apart, no negative number among them (decision 2) --, `Token`
  with its `joined` bit, `Piece` -- a token, whitespace, or a comment
  with its metadata bit -- and `Refusal`, whose `RefusalRule` names the
  refusing rule by a total match (`RefusalRule.identifier_injective`).
- **The segmentation** (`Segmentation.lean`): each production of the
  book an inductive over byte positions, its lookahead making it
  deterministic; `Candidate`, one constructor a token rule, the book's
  exceptions -- `(` before `(*`, `:` before `:=`, a lone `=`, `<`, `>`
  or `|`, a selector at `///`, a selector outside a symbol at `||`, a
  radix number after a sign -- as premises, a symbol's selector
  (`SymbolSelector`) Bracha's `binSel` but for `///`; `Lexeme`, a
  candidate no other at its position outstops (`lex.longest-token`);
  `LexicalRefusal`, one constructor a lexical refusal; `Step` and
  `RefusedAt`, the piece or the refusal the reading meets at a position
  with the interpolations open there; and `Segments dialect text
  result`, the text read in `dialect` left to right into its pieces
  ending with the `endOfInput` token, or its first refusal.
  The relations that choose among the productions -- `Candidate`,
  `Lexeme`, `LexicalRefusal`, `Step`, `RefusedAt`, `SegmentsFrom` and
  `Segments` -- take the
  dialect, and a production is named by its rule and takes none, so that
  a rule that differs by dialect is a constructor holding in its dialect
  alone and touches only its own cases of the proofs (decision 33).
  NewspeakNext's numbers are the first such rules: a number's digit runs
  (`Digits`, `DigitsRest`) take whether a `_` may separate two digits,
  `separates dialect`, so that Newspeak3's productions are the same
  relations with separation off; a candidate number holds a premise,
  `NumberPlaced`, that in NewspeakNext no reading of it is directly
  followed by a misplaced separator (`misplacedAfter`); the prefixed
  number (`PrefixedNumber`, `Candidate.prefixedNumber`) and the refusal
  of a misplaced separator (`LexicalRefusal.numberSeparator`, which reads
  whether a sign stands before the number from the piece before it)
  hold in NewspeakNext alone (`r[lex.next.number.separator]`,
  `r[lex.next.number.prefix]`). The bar is the second: a binary
  selector (`BinarySelector`) takes whether bars are munched,
  `munchesBars dialect`, so that in NewspeakNext a run of special
  characters may begin with `||` and a run of exactly `||` is the
  punctuation `||` (`selectorIsPunctuation`), and a punctuation token
  holds a premise that its dialect has it (`isPunctuationOf`), which
  leaves NewspeakNext without `<:` (`r[lex.next.binary-selector]`).
  The strings are the third: a NewspeakNext string of either quote
  (`NextStringRest`, `Candidate.nextSingleQuotedString`,
  `.nextDoubleQuotedString`, `SymbolBody.nextSingleQuoted` and
  `.nextDoubleQuoted`) takes each escape by the book's production,
  `Matches` of `escape` (`r[lex.next.string.escape]`), and its refusal
  (`NextStringFails`, `LexicalRefusal.nextSingleQuotedString` to
  `.nextSymbolDoubleQuoted`) stands at the first problem a reading from
  its opening quote meets -- the text's end at the opening quote, a line
  break, a `\` that begins no escape -- while Newspeak3's strings hold
  a premise that their dialect is Newspeak3 (`r[lex.next.string]`,
  `r[lex.next.string.escape.invalid]`, `r[lex.next.string.one-line]`,
  `r[lex.next.symbol.quoted]`). Its multi-line string
  (`MultiLineString`, `Candidate.multiLineString`) is its opening
  `"""`, a line break (`LineEnding`), its lines (`MultiLineLines`, each
  line a `LineRest` -- escapes, characters and a closing continuation or
  line break -- up to the line that `"""` after spaces and tabs alone
  closes, `closesAt`) and the condition the book states beside the
  production, that the closing line's indentation begins every line but
  a blank one (`lineIndented`); its refusal (`MultiLineRefused`) is the
  first problem the reading meets -- no line break after the opening,
  a refused escape, a `"""` after other text on its line, a
  continuation that the closing line follows (`Continuation`, a `\`,
  spaces and tabs and a line break), the text's end at the opening --
  and only once the closing line is read the
  first line its indentation does not begin
  (`r[lex.next.string.multi-line]`, `r[lex.next.string.indentation]`,
  `r[lex.next.string.line-ending]`, `r[lex.next.string.continuation]`);
  a one-line `"` string and a symbol's begin where no `"""` stands.
  Its raw strings (`RawString`, `RawMultiLineString`,
  `Candidate.rawString`, `.rawMultiLineString`) stand where a raw
  string's prefix does (`rawPrefixStands`: NewspeakNext, and at the
  token's start an `r` that a `'`, or `#`s and a `"`, follow), where
  no identifier is a candidate (`Candidate.identifier`'s premise), so
  that the prefix's string is read or refused; a one-line raw string is
  its opening, any characters but a line break and its closing
  delimiter, the opening's quote and as many `#` (`RawRest`), and a
  multi-line one a multi-line string's lines with no escape and no
  continuation, each ended by a line break and holding no closing
  delimiter (`RawLines`, `RawLineRest`); its refusal (`RawRefused`) is
  the first problem the reading meets -- the text's end at the `r`, a
  line break in a one-line one, no line break after the opening `"""`,
  at the `r`, a closing delimiter after other text on its line, where
  it stands -- and the indentation judged as a multi-line string's
  (`r[lex.next.string.raw]`, `r[lex.next.string.raw.multi-line]`).
  The interpolations are the fourth, and the one rule whose reading is
  no longer a lexeme at a time: a string's head (`InterpolationHead`, a
  one-line string's text or a multi-line string's lines up to the first
  `\(`, `MultiLineHeadLines`) opens an interpolation (`Interpolation`,
  its string's form, its opening quote, how many of its expression's own
  `(` are open and, of a multi-line string, the lines read so far, the
  latest first, so that the lexer adds an interpolation's lines in one
  step and puts them in order once, at the closing line), the
  expression's own pieces are lexemes as anywhere else, `(` and `)`
  counted (`countParentheses`), and the `)` that no `(` takes
  (`closesInterpolation`) reads the string's text on, to the next
  `\(`, a middle, or to the closing delimiter, a tail (`SegmentRead`),
  or to its refusal (`SegmentRefused`); the segmentation carries the
  interpolations open as a stack (`SegmentsFrom dialect text stack
  position previous result`), and an interpolation the text ends in is
  refused once, at the innermost string's opening quote
  (`RefusedAt.unclosed`). Inside a one-line string's interpolation,
  the innermost open (`innermostOneLine`), a lexeme or a head holds no
  line break (`Step`'s premises) and one that holds one is refused at
  its first (`lineBreakBetween`, `RefusedAt.brokenLexeme`,
  `.brokenHead`), so that the whole literal stands on one line
  (`r[lex.next.string.one-line]`). A
  multi-line string's indentation is judged once its closing line is
  read, over the lines of its text that begin outside an
  interpolation, so that a refusal may stand before pieces read after
  it (`r[lex.next.string.interpolation]`).
  `Positions.lean` holds the positions in
  a text and their facts, which the productions' `Matches` and the
  segmentation share.
  `Determinism.lean` proves
  `Lexeme.deterministic`, `LexicalRefusal.deterministic`,
  `Lexeme.not_refused`, `Lexeme.advances` and `Segments.unique`;
  `Examples.lean` states the book's near ties as named theorems of
  Newspeak3, whose rules they pin -- `a:=`, `x::=`, `16rZZ`, `2r`, `1e`,
  `1.`, `-16rFF`, `>>`, `|||`, `#||`, `#||///`, `////`, `""""`, `(* (*
  *)`, `'it''s'`, `#'abc`, `#(` among them, each segmentation built
  apart (`prove_apart`, "The project and its gate").
- **The lexer** (`Lexer.lean`, `LexerProofs.lean`): `lex dialect
  text`, one total function, a scanner a production, every call a tail
  call, which terminates by the bytes left to read without fuel, the
  dialect handed to the candidates (`candidatesAt`) and the refusal
  (`refusalAt`) at each step; `lex_sound`, `lex_complete` and
  `segmentation_exists_unique` -- in every dialect every text has
  exactly one segmentation and `lex` computes it -- and each example of
  `Examples.lean` computed again as `lex_<name>` by `decide +kernel`,
  beside NewspeakNext's numbers, the examples of `ns-syntax`'s tests
  (`lex_digit_separator_in_every_run`, `lex_misplaced_separators_refused`,
  `lex_base_prefixes`, `lex_numbers_read_by_each_dialect` and their
  neighbours; `lex_bar_runs_in_newspeakNext`,
  `lex_no_mixin_operator_in_newspeakNext` and
  `lex_bars_read_by_newspeak3`; `lex_strings_hold_their_escapes`,
  `lex_the_boundary_code_points`, `lex_an_unknown_escape_is_refused`,
  `lex_a_line_break_ends_an_ordinary_string_with_a_refusal`,
  `lex_a_doubled_quote_is_two_strings` and their neighbours;
  `lex_a_raw_string_keeps_its_backslashes`,
  `lex_r_alone_stays_an_identifier`,
  `lex_an_unterminated_raw_string_is_refused_at_its_opening` and their
  neighbours; `lex_an_interpolation_is_a_head_its_tokens_and_a_tail`,
  `lex_parentheses_inside_an_interpolation_are_counted`,
  `lex_interpolations_nest`, `lex_a_multi_line_string_interpolates`,
  `lex_raw_strings_and_symbols_do_not_interpolate`,
  `lex_an_unterminated_interpolation_is_refused_at_its_head` and their
  neighbours). The scanner (`lexFrom`) carries the interpolations open
  as a list of its own, never as calls, so that an interpolation
  nested as deep as the text likes costs no stack. An escape
  is read by `evaluateExpression`, the book's production evaluated over
  the text's characters with a bound on its steps that
  `hasFuelFor_escapeBody` proves enough, and proved to answer what
  `Matches` says (`evaluateExpression_sound`), so that the lexer and the
  relation read an escape by one production.
  `lake exe lex-file <path>` (`LexFile.lean`) prints a file's pieces
  one a line, read in the dialect the file decides.
- **The dialect of a text** (`TextDialect.lean`): `dialectOfText`, the
  decision `r[lex.next.dialect]` states and
  `ns_syntax::lexer::dialect_of` makes -- the whitespace and comments at
  the text's start and its first token, read in Newspeak3 and nothing
  past them (`firstTokenFrom`), NewspeakNext where that token is the
  identifier `NewspeakNext` -- which `dialectOfText_eq` proves the
  decision of the first token `lexReading` keeps. A piece that begins
  with whitespace, `(`, `/`, a letter or `_`, where no raw string's
  prefix stands, has the same candidates in every dialect
  (`Candidate.inDialect`), so the whitespace, the comments and the
  identifier a reading leads with -- `NewspeakNext`, which holds no `r`
  (`not_raw_of_spelled`) -- are every dialect's
  (`LeadsWith.inDialect`); a rule that differs by dialect touches that
  proof only in its own constructor's case, whose first character is
  another. `dialectOfFirstToken_of_segments` concludes that a text read
  in the dialect it decides keeps the token that decided it, and
  `Grammar/Composition.lean` proves that dialect the one the module's
  language id selects (`dialectOfText_agrees`) and, of an accepted tree,
  `dialectOfLanguageId` of its language id (`languageIdOf`) the dialect
  the text was read in (`parseText_languageId`).
- **The projection** (`Projection.lean`): `projectToRust` maps the
  model's tokens onto `ns-syntax`'s 33 kinds, whitespace and comments
  dropped and a sign merged with its number, by a total table
  (`kindTable_is_toRust`, `TokenKind.toRust_reaches_every_kind`,
  `TokenKind.toRust_merges_only_numbers_and_strings`), proved to hide
  no token (`lexReading_projection_covers`) and to merge only a sign
  with its number (`projectToRust_merges_only_signs`); the compiled
  code projects in one pass over the text, reading each sign's
  characters from a cursor it carries forward rather than through
  `characterAt`, which walks the text from its start
  (`projectToRustLoop`, made the compiled code by the `@[csimp]`
  theorem `projectToRust_eq_projectToRustLoop`), which takes no dialect,
  since no kind maps differently by dialect; `lexReading dialect text`
  is `lex` with the pieces before a refusal kept (`lexReading_result`),
  and the pieces it keeps are the book's: an accepted text's are its
  segmentation's (`lexReading_accepted`), a refused text's a chain of
  steps from its start, each after the one before it, and the refusal
  the reading meets after the last, the chain and the refusal its
  segmentation (`lexReading_refused`, `StepChain`, `RefusedAt`); a
  refusal outside every interpolation holds at or past the chain's end
  (`RefusedAt.stop_le_position`), and one an interpolation's string
  meets may stand before pieces the chain read -- an interpolation the
  text ends in at its string's head, a multi-line string's line at its
  start -- so the differential run compares each side's pieces up to
  the refusal.
- **The productions as data** (`Productions.lean`,
  `ProductionsProofs.lean`, `ProductionsEquivalence.lean`; decision
  45): `CharacterExpression`, the lexical chapter's notation -- a
  spelling, a range, any character, a class the prose defines, a
  production by its name, a sequence, an ordered choice, `*`, `+`, `?`,
  `!`, `&`, and a capture and its reference (decision 45) --, `production`, each
  of the chapter's productions as a value of it, by `LexicalName`, and
  `Matches`, its meaning, the parsing expression grammar's over a text's
  characters, proved to have one outcome at a position
  (`Matches.deterministic`); each production read by it is proved equal to the
  relation of `Segmentation.lean` that states its rule -- `identifier_matches`,
  `keyword_matches`, `setterKeyword_matches`, `lineComment_matches`,
  `blockComment_matches`, `metadataComment_matches`,
  `symbolSelector_matches`, `binarySelector_matches`,
  `decimalNumber_matches`, `radixNumber_matches`,
  NewspeakNext's `nextDecimalNumber_matches`, `nextRadixNumber_matches`,
  `prefixedNumber_matches`, `nextString_matches`,
  `multiLineString_matches`, `rawString_matches`,
  `rawMultiLineString_matches`, `stringHead_matches`,
  `singleQuotedPart_matches`, `doubleQuotedPart_matches`,
  `multiLinePart_matches`, `singleQuotedEnd_matches`,
  `doubleQuotedEnd_matches`, `multiLineEnd_matches`, `nextSymbol_matches` and
  `nextBinarySelector_matches`, which reads
  the same production as `binarySelector_matches` with the bars
  munched, a separated run of digits through
  `DigitsLike` as an unseparated one,
  `singleQuotedString_matches`, `doubleQuotedString_matches`,
  `symbol_matches`, and the one-character productions through
  `CharacterLike`, whose repetitions are the relations' greedy runs.
  Two say how the segmentation reads its production otherwise: a
  decimal number's `-` is a piece of its own joined to it
  (`r[lex.number.sign]`), and a symbol's ordered choice takes the
  longest body the segmentation's relation allows, as its longest
  candidate does. `lex_sound`, `lex_complete`,
  `segmentation_exists_unique` and `Segments.unique` are unchanged. A
  production states one rule and takes no dialect: a NewspeakNext rule
  that differs is a `LexicalName` of its own, `lex.next.*`.
- **The generated texts** (`Generate.lean`, `GenerateSteps.lean`,
  `GenerateOperatorSteps.lean`, `GenerateNumberSteps.lean`,
  `GenerateNextNumberSteps.lean`, `GenerateOwnSteps.lean`, `GenerateProofs.lean`,
  `GenerateInterpolations.lean`): "The
  differential run", below.

Every theorem the lexical model declares depends on Lean's standard
axioms only.

What the first batch decided, beside the design above:

- **The language** (with the user, 2026-12-10, in the book): an
  unclosed `#'abc` is refused as its string is, under
  `r[lex.string.single-quoted]`, and `r[lex.symbol]` says so;
  `r[lex.source]` refuses every character outside a comment and a
  string that begins no token, no whitespace and no comment, ASCII or
  not -- `$`, a backtick and a vertical tab as `é` --, and states the
  bound above; the grammar lines of `r[lex.comment.block]` and
  `r[lex.binary-selector]` were corrected to the prose they stood
  under, a nested comment's `(*` and a selector's leading `///`; and
  `r[lex.symbol]` refers `#(` to `r[lex.literal-array-refused]`. Two
  questions the comparison raised were decided as language questions
  (decision 17): `||` is a binary selector wherever the grammar expects
  one, as Bracha's §4.2 has it -- outside a symbol the lexer reads the
  token `||`, which the grammar takes as a binary selector or as
  `doublevbar` by where it stands, and after a `#` a symbol's binary
  selector may begin with `||`, so that `#||`, `#|||` and `#||>` are
  symbols (`r[lex.binary-selector]`, `r[lex.symbol]`); and
  `r[lex.keyword]` holds inside a symbol as everywhere else, so that
  `#at:=` is `#at` and the refused `:=` -- a difference from Bracha's
  `kws`, which the appendix of differences records. A selector that
  begins with `||` and goes on, `|||` or `||>`, is one selector, as
  Bracha's greedy `binSel` reads it; the lexer keeps `||` and the rest
  apart, and the grammar joins them by their joined bit wherever it
  expects a binary selector, as it reads a negative number (decision 2),
  and `ns-syntax`'s parser joins them there too
  (`r[syntax.double-bar-selector]`; [issue
  420](../issues/0420-a-binary-selector-beginning-with-two-bars-is-not-parsed.md)).
- **A radix number's validity is the grammar's.** `16rZZ`, `37r1` and
  `2r12` are each one radix number token to the lexer, as the book
  states the radix's range and the digits' values under
  `r[syntax.literal.number]`; `ns-syntax`'s parser refuses them, and
  the grammar's differential run holds that refusal to the model
  (`Refuses`, `Conditions.lean`).
- **Every diagnostic names its rule.** `Diagnostic::rule` holds the
  rule's identifier for every diagnostic of `ns-syntax`'s lexer, for
  `source_too_long` and for every diagnostic of its parser -- the label
  the book's grammar meets where it refuses (decision 36), or the rule
  of the side condition the derived tree breaks, a recovery's included
  (`crates/ns-syntax/tests/parser_refusals.rs`) -- and `dump-tokens`
  writes the lexer's with their bytes.
- **The lexers are compared up to the first refusal.** The model's
  reading ends at its first refusal, so the comparison checks the
  tokens before it and the first refusal by its rule and its byte, and
  leaves what `ns-syntax` reads past it, its recovery, alone ("The
  differential run").
- **No `example` states a rule.** An `example` never reaches the
  environment, so neither the axiom check nor the book could see it;
  `cargo xtask spec` refuses a `-- spec:` line above one, and a rule is
  stated by a named theorem.
- **`warningAsError` covers the library and the executables**, so that
  a `sorry` or an unused variable fails `lake build` in either.
- **What the batch found in Rust**, each fixed in `ns-syntax` and in
  the plugin's lexer to the book. The comparison found that a symbol's
  keyword ends only in a keyword's colon, one that no `:` and no `=`
  follows, so that `#at:=` is `#at` and the refused `:=`, and `#at::`
  is `#at` and two `:`; and that a symbol's further keyword begins as an
  identifier, so that `#at:1x:` is `#at:`, `1` and `x:`. The review of
  the model's lexical rules found that a metadata comment's whitespace
  is `r[lex.whitespace]`'s five characters, not Unicode's, which no
  comparison then held; the run now compares every comment's metadata
  bit, so a return to Unicode's whitespace fails it (the fixtures
  `text-163` and `text-164`).

## The grammar's alphabet and the abstract syntax

`formal-model/FormalModel/Grammar/Alphabet.lean` holds what the grammar
reads. `GrammarToken` is a token of the lexer with its spelling: its
kind, its text, its byte offsets and its joined bit (decision 2).
`tokensOf text pieces` keeps every token of a reading, in order, the
end-of-input token last, and drops the whitespace and the comments
(`r[syntax.whitespace-free]`). `tokensOf_covers` proves it keeps the
lexer's tokens -- their kinds, offsets, joined bits and bytes -- each
spelled by the characters between its offsets, and `tokensOf_ends`
that an accepted text's terminals end with the empty end-of-input
token. The compiled code reads the spellings from a cursor carried
forward (`tokensOfLoop`, the `@[csimp]` theorem
`tokensOf_eq_tokensOfLoop`), as the projection does, so that a long
source takes linear time.
An interpolated string's head, middle and tail are terminals of their
own kinds, each a shape of its own (`Grammar/Shapes.lean`), which the
production `interpolation` reads, NewspeakNext's primary its last
alternative (`r[syntax.next.interpolation]`); in Newspeak3 the lexer
reads no such terminal, and no production of its dialect reaches the
production. `abstractOf` values each text as `ns-syntax`'s
`literal_values::interpolation_values` does (`interpolationValues`,
`interpolations_have_their_values`): its delimiters dropped, its escapes
read, and in a multi-line string the closing line's indentation taken
from each line that begins in a text, never from the text an
interpolation's `)` begins.

The two splits of decision 28 are functions from a terminal to the
terminals it is read as, or none, both a split after the token's first
character (`splitAfterFirst`): `splitClosingAngle`, a binary selector
that begins with `>` read in Newspeak3 as `>` and the terminals `lex`
reads from the rest of its characters (`r[syntax.closing-angle]`), the
rest of `>|||` `||` and `|` (`splitClosingAngle_reads_its_rest`), and in
NewspeakNext nowhere, since NewspeakNext splits no closing `>`
(`r[syntax.next.closing-angle]`, `splitClosingAngle_none_in_newspeakNext`),
and `splitDoubleBar`, a `||` read in Newspeak3 as `|` and the `|` `lex`
reads after it (`r[syntax.vertical-bar]`), and in NewspeakNext split
nowhere, the `||` one token (`r[syntax.next.vertical-bar]`,
`splitDoubleBar_none_in_newspeakNext`), each rest read in the
module's dialect (`restRead`), as `Parser::take_closing_angle` and
`Parser::take_bar` read it. The dialect is
therefore a parameter of everything that reads a terminal -- `Matches`,
`consumeAll`, `premiseSites`, the interpreter's `readTerminal` and the
relation's `readAt`. Each is proved to cover the terminal it
splits (`splitClosingAngle_covers`, `splitDoubleBar_covers`,
`SplitCovers`): the first terminal begins where the token began and is
joined as it was, the rest is exactly what `lex` reads from the token's
characters after the first, moved behind it, every later terminal is
joined to the one before it, and together they are spelled as the token
and cover exactly its bytes. The rest is checked to cover the token,
rather than the lexer proved to read a selector's characters as
touching tokens, so that the theorem holds for any terminal; and each
terminal of the closing `>`'s rest is checked to be of a kind the
lexical rules read a selector's characters as (`continuesSelector`: a
binary selector, `=`, `<`, `>`, `|` or `||`), as the bar's split checks
that its rest is one `|`. Every selector the lexer reads passes the
check, so no text reads otherwise; a token list no lexer makes, a
selector spelled `>=(1)):`, is not split, where its rest would hand
the grammar brackets and a `:` a lexed selector never holds -- the
second alternative of a class declaration would then read as one
operator what the first reads as a method's body, the instance side's
end and a class side (`PegExamples.lean`, `craftedSelector_unread`).
So a split's rest holds no bracket, which the class declaration's
proof relies on ("What `parse_sound` and `parse_complete` still
need"), as javac splits `>>` only into
`>` tokens and `ns-syntax` relies on the lexer's spelling
(`Parser::take_closing_angle`);
`splitClosingAngle_twice`, `_equals`, `_double_bar` and `_again`
compute the cases the book names, `>>`, `>=`, `>||` and `>>=`, and
`splitDoubleBar_two_bars` the `||`.
The joins -- a `-` with its number, a `||` with the special characters
it touches (`r[syntax.double-bar-selector]`) -- are productions over the
joined bit, the grammar's.

`formal-model/FormalModel/Grammar/Syntax.lean` holds what a refusal
names and the abstract syntax. `RefusalRule` names every rule of the
book a refusal can name -- every label the grammar throws, the two start
symbols' rules and the side conditions' rules, the gaps' included
(decision 14) -- by a total `identifier`, read back by `ofIdentifier`
and so injective (`RefusalRule.identifier_injective`), as the lexical
model's `RefusalRule` is; it is the grammar's own type rather than the
lexical one extended, since a grammar refusal is never a lexical one --
`lex` refuses before any grammar reads -- and the differential runs
compare the two separately. `Refusal` holds the rule alone, positions
not being compared (decision 7); the grammar's side conditions refuse
through it. `Dialect` and `dialectOfLanguageId`, in
`FormalModel/Dialect.lean`, which both layers import, give the dialect
a language id selects, none for every other id, which
`syntax.language-id.unknown` refuses (decisions 33 and 34).

The abstract syntax is `ns-syntax`'s AST (`crates/ns-syntax/src/ast.rs`)
without layout, field for field: spans, comments, delimiters,
parentheses, `synthesized`, `selector_spans`, a lazy slot's
`access_before_lazy`, a where entry's `setter_keyword` and a block
type's `colons_in_keywords` are left out, since each says only how the
source was written; spellings stay (decision 21), each literal its text
as written and its value beside it, as the book's semantics define it.
An integer's value is its digits read in its radix and signed
(`r[semantics.literal.integer]`); a float's is the bits of the binary64
number nearest its exact value, a tie to even, beyond the range an
infinity and below it a zero of its sign (`r[semantics.literal.float]`,
`r[semantics.literal.float.tie]`, `r[semantics.literal.float.range]`).
The model computes the exact value as its sign and four parts -- its
significand, its digits and its fraction's read in its radix, its
radix, its scale, the number of its fraction's digits, and its
exponent, the value being `significand × radix ^ (-scale) × 10 ^
exponent` (`r[semantics.literal.radix]`), `ExactNumber` -- and rounds
it once by dividing exact integers (`nearestBinary64`,
`roundQuotient`), deciding a value beyond either end of the range from
the parts' bit counts before ten is raised to its exponent, so that
`1e99999999999999999999` costs nothing, and the rounding is proved the
book's (`NearestBinary64.lean`): `IsNearest` states the three rules --
the infinity exactly at or past `2^1024 - 2^970`, otherwise a finite
number no farther from the value than any other, and of two as near the
even significand -- and `nearestBinary64_isNearest` proves the bits
below the sign bit that number and the sign bit the literal's sign, for
every exact number of a positive radix; a string's is the text it holds,
in Newspeak3 a single-quoted one's doubled quote read as one, in
NewspeakNext each escape read as the character it names
(`r[semantics.literal.string]`, `r[lex.next.string.escape]`), a
multi-line string's its lines without the closing line's indentation,
joined by line feeds but where a continuation joins two
(`multiLineValue`, `r[lex.next.string.multi-line]`); a
symbol's is its text, a quoted one's read as a string's
(`r[semantics.literal.symbol]`). The value of a string or a symbol
depends on the dialect, so a tree's meaning is read in one
(`DerivationTree.fragment`, `readNode`), and `abstractOf` reads a
module's in the dialect its language id selects: once in Newspeak3,
whose reading of the id is every dialect's, and where that is
NewspeakNext again in it; a code body's in the dialect it is parsed in
(`abstractCodeBodyOf`). Each integer
is written in JSON as a string of lowercase hexadecimal digits without
a leading zero after a `-` where it is negative, which no reader rounds
and which both sides write and read from the bits, in time linear in
its length where decimal takes time quadratic in it, and a float's
bits as sixteen hexadecimal digits. The model computes the values from
the text (`Abstract.lean`'s `numberParts`, which reads a NewspeakNext
number as Newspeak3 writes its value -- its separators left out, its
base prefix written as its radix, `Derivation.lean`'s
`numberInRadixForm`, as `ns_syntax::lexer::number_in_radix_form` --,
`integerValue`, `floatValue`,
`stringValue`, `symbolValue`), its compiled code reading a literal's
digits by halves (`digitsValueByHalves`, the `@[csimp]` theorem
`digitsValue_eq_digitsValueByHalves`), so that a literal of a mebibyte
of digits is read in time near a multiplication's; the dump takes a
string's and a symbol's from `ns-syntax`'s `Literal::String` and
`Literal::Symbol` `value`, which the runtime compiles from, and a
number's from the runtime's own reader,
`ns_runtime::number_literal::read_number_literal`, the one function the
compiler reads every number literal with ([compiler.md](compiler.md)),
since `ns-syntax` keeps a number's text alone. So the grammar's
differential run holds every literal's value to the model's, and the
syntax fixtures `text-080` to `text-083` pin the numbers, strings,
symbols and pattern literals whose reading has a case of its own. Five
places take another shape than the AST's, each
the book's:

- **A chain of messages is one `send`** with its messages in a list,
  `send (receiver) (messages)`, the receiver no send, where the AST
  nests a `Send` per message; a send to a parenthesized send continues
  its chain, since parentheses change grouping and nothing else
  (`r[syntax.primary]`), and the abstract syntax keeps none of them,
  where the AST keeps them as layout; so neither the abstract syntax nor
  its JSON is as deep as a chain is long, which no limit bounds
  (`r[syntax.nesting-limit]`), and the projection walks
  `Send::receiver_chain`. A cascade's receiver is such a send. The
  implicit receiver is an absent receiver, where the AST synthesizes
  `self`.
- **`self`, `super` and `outer` are expressions of their own**, as
  `primary` derives each in one place (`r[syntax.primary]`): `outer`
  with its type arguments, the enclosing class's name and that name's
  type arguments, where the AST sends the name as a unary message to an
  identifier `outer`. `true`, `false` and `nil` are literals with their
  type arguments; a tuple and a pattern are expressions, not literals.
- **A pattern is its body**, and a class header's initializer
  expressions are expressions, not statements (`r[syntax.class-header]`).
- **A type annotation is its type expression**, type arguments a list
  of type expressions.
- **An empty class side is absent** (decision 44): `class A = B () ()
  : ()` and `class A = B () ()` have one abstract syntax, `class_side`
  `null`, where the AST keeps `: ()` as written, `Some` with no member,
  so that a comment inside it keeps its anchor. `Abstract.lean`'s
  `classSideOf` and the dump read it so, as `Module::without_positions`
  does for the formatter's property tests.

### The abstract syntax as JSON

`ToJson` and `FromJson` fix the JSON that `ns-next-analyzer
dump-syntax` writes and the model reads. A structure is an object of
its fields, named as the AST names them, in snake case; a type with a
field in some constructor is an object whose `"kind"` names the
constructor, beside its fields; a type without fields in any is a
string; an absent option is `null`, and every field is always written.
`FromJson` refuses a value nested more deeply than `decodingDepth`
levels, so that it terminates without a proof about the JSON, and is
strict: an object with a key the schema does not name is refused,
naming the key (`strictly`), so that a field renamed on one side is
never dropped without notice; a missing key is refused too. The
differential run compares canonical JSON -- the model's tree and the
tree read from the dump, each written by `ToJson` -- so that the order
of an object's keys never counts.

| Type | JSON |
|---|---|
| `Module` | `language_id` (string or `null`), `dialect`, `category` (the string as written, quotes included, or `null`), `root_class` |
| `Dialect` | `"Newspeak3"`, `"NewspeakNext"` |
| `ClassDeclaration` | `access`, `name`, `type_parameters`, `factory` (a message pattern, `null` in the reading without one), `factory_return_type`, `factory_where_clause`, `superclass`, `mixin_applications`, `instance_side`, `class_side` |
| `AccessModifier` | `"Public"`, `"Protected"`, `"Private"` |
| `ClassBody` | `header_slots`, `initializer_expressions` (expressions), `members` |
| `Member` | `Class` `class`; `LazySlot` `slot`; `Method` `method` |
| `InheritanceClause` | `prefix`, `receiver`, `receiver_type_arguments`, `messages` |
| `InheritancePrefix` | `SelfPrefix`; `SuperPrefix`; `Outer` `name`; `Parenthesized` `expression` |
| `Slot` | `access`, `name`, `type_annotation`, `mutability`, `initializer`, `lazy`, `simultaneous` |
| `SlotMutability` | `"Immutable"`, `"MutableInitialized"`, `"MutableBare"` |
| `Method` | `access`, `pattern`, `return_type`, `where_clause`, `body` |
| `MessagePattern` | `Unary` `selector`, `type_parameters`; `Binary` `selector`, `parameter`; `Keyword` `parts`, `type_arguments` |
| `Parameter` | `name`, `type_annotation` |
| `KeywordPart` | `keyword` (without its colon), `parameter` |
| `CodeBody` | `temporaries`, `statements` |
| `Statement` | `Expression` `expression`; `Return` `expression` |
| `Expression` | `Name` `name`, `type_arguments`; `Self` `type_arguments`; `Super` `type_arguments`; `Outer` `type_arguments`, `name`, `name_type_arguments`; `Literal` `literal`; `Tuple` `elements`; `Pattern` `pattern`; `Block` `parameters`, `body`; `Send` `receiver` (`null` for the implicit receiver), `messages`; `Cascade` `receiver`, `first`, `rest`; `Assignment` `target`, `value`; `Interpolation` `parts` |
| `InterpolationPart` | `Text` `text` (the head's, a middle's or the tail's token as written), `value`; `Expression` `expression` |
| `MessageSend` | `selector`, `arguments`, `eventual`, `type_arguments` |
| `Selector` | `Unary`, `Binary` or `Keyword`, each `name`, a keyword selector with every colon |
| `Literal` | `Integer` `text`, `value` (lowercase hexadecimal, `-` before a negative one); `Float` `text`, `value` (the binary64 bits, sixteen lowercase hexadecimal digits); `String` `text`, `value`; `Symbol` `text`, `value`; `Boolean` `value`, `type_arguments`; `Nil` `type_arguments` |
| `Pattern` | `Wildcard`; `Literal` `literal`; `Keywords` `keywords` |
| `PatternKeyword` | `keyword` (with its colon), `value` |
| `PatternValue` | `Wildcard`; `Literal` `literal`; `Binding` `name`; `Nested` `pattern` |
| `PatternLiteral` | `Integer`, `Float`, `String` and `Symbol` as `Literal`'s; `Tuple` `elements` |
| `TypeExpression` | `Primary` `primary`; `Term` `factor`, `operators` (type primaries); `Combined` `operands`, `operators`; `Block` `parameters`, `result`; `Tuple` `elements`; `Parenthesized` `expression` |
| `TypeOperator` | `"Bar"`, `"Semicolon"`, `"Slash"` |
| `TypePrimary` | `name`, `arguments` (type expressions or `null`) |
| `TypeParameters` | `form` (`"Bracketed"` or `"Angled"`), `parameters` |
| `TypeParameter` | `name`, `bound` |
| `WhereClause` | `entries` |
| `WhereEntry` | `name`, `bound`, `inference` |
| `InferenceExpression` | `Message` `selector`, `argument`; `Argument` `index` (the number as written), `argument`; `ReceiverType`; `ReturnType` `argument` |

Type arguments, wherever they stand, are an array of type expressions
or `null`. A number is `Integer` or `Float` as `ns-syntax` tells them
apart: `Float` where its spelling holds a fraction or an exponent.

## The grammar as a declarative relation

`formal-model/FormalModel/Grammar/Derivation.lean` holds the book's
grammar as an inductive relation, `Derives dialect nonterminal
input rest tree`: `nonterminal` derives the terminals of `input` before
`rest`, as the derivation tree `tree`, in `dialect`. `Nonterminal` has a
constructor for every production of the book, the canonical type
grammar's among them, and three the model adds: `number`, a number
token or a `-` joined to a decimal number (decision 2), `objectLiteral`,
the gap's production, and `receiverClause`, the clause NewspeakNext's
superclass clause, mixin applications and object literal read, an
inheritance clause or one whose receiver is an expression in
parentheses (`r[syntax.next.inheritance-clause.parenthesized]`).
`receiverClause` stands apart from `inheritanceClause`, which
Newspeak3's productions read, because the class-side lemma reads the
first shapes of both dialects as one table (`relationLookahead`): a clause that
may begin with `(` in `inheritanceClause` would begin as Newspeak3's class body
does after a class header's `=`, and the check of that choice would no longer be
settled by the first token. `Derives` has one constructor for every
alternative of every production, in the book's order, holding in both
dialects or, where a dialect has an alternative of its own, in that
dialect alone (decision 33). An alternative's right-hand side is data, a list of
`Item`s -- terminals, nonterminals, optional parts, repetitions, inner
choices and joined parts -- which `DerivesItems` reads as a
context-free grammar does: an optional part present or absent, a
repetition any number of times, any alternative of a choice. A
predicate, `!x` or `&x`, is no item but a premise of the constructor
(below). A terminal is read by
`Matches`, whole or, at the two places decision 28 names, split: a
`Terminal.closingAngle` reads a binary selector beginning with `>` as
the `>` `splitClosingAngle` answers and leaves the rest of its terminals
in front of the input, and a `Terminal.expectedBar` reads a `||` as its
first `|` and leaves the second. The joins are joined parts
(`Item.touching`): a negative number, `"-" ~ decimalNumber`, and a `||`
selector, `"||" (~ specialToken)*`. A derivation tree is a leaf, a
terminal as the derivation read it -- a split's `>` or `|` its own leaf,
the terminals after it leaves where they are read -- or a node with its
nonterminal, the index of the book's alternative it took and its
children. A node's alternative index is the book's alternative of its
production, counted from 0 in the order the book writes them; an inner
choice within an alternative is not numbered but told apart by the
children it derived, so that the reference parser's PEG, which must
answer the same trees, numbers nodes by the same convention. The
children are a `DerivationForest` of their own rather than a
`List DerivationTree`, so that the type is not nested and its
`DecidableEq` is derived structurally, which `decide` evaluates.

The relation leaves the rest of the input, rather than deriving a whole
sequence, because the splits push terminals across nodes -- in `| count
<Integer>| count` the type's split `>|` leaves the `|` that closes the
slot section -- and because where the PEG's order or its greedy
commitment is a rule of the language, the relation states it as a
premise over the terminals from the position on.

Two such decisions are not premises of `Derives`: the class
declaration's reading without a message pattern and the sequential
slot section, which stand only where no reading through the first
alternative nests within the limit from where the node stands
(decision 39). Such a premise is about the relation itself, which an
inductive definition cannot name negatively, and about the node's
depth, which a derivation does not carry. `Valid` checks it on the
derived tree (`Conditions.lean`): `Placed readings dialect depth input
tree` walks the tree, placing each node at its depth -- its parent's,
and the levels its parent opens around it, `nestingWeight` and
`insideCount`, as `nestingDepth` counts them -- and at its input, what
its earlier siblings' terminals leave of its parent's (`consumeAll` over
each child's frontier), and asks at each such node that every reading
through the first alternative from there nest beyond the limit from its
depth (`FirstAlternativeTooDeep`). The readings a premise consults are
themselves placed, one level down: `readingsBelow` builds the levels,
and `Valid` places the tree at depth 0 on the tokens over the level one
above the tokens' weight, `inputWeight`, the sum over its terminals of
the square of each one's width plus one -- the measure the reference
parser recurses on. A split leaves more terminals than it read
(`>|||`), but pieces lighter than the token they split, each at least
one character wide, so every terminal a derivation reads leaves an
input strictly lighter than it found (`Matches.lighter`), and a reading
such a premise consults inside a reading -- the nested declarations
after a declaration's `class`, the slot sections in a section's
initializers after its first bar -- stands on a strictly lighter input,
so the chain of consulted readings ends below the input's weight.
`formal-model/FormalModel/Grammar/Levels.lean` proves what the walk
rests on: a derivation from `input` leaves `rest` after the terminals of
its tree read one after another (`Derives.consumes`), and no heavier a
rest than its input (`Derives.lighter`). A tree whose nodes with the
premise stand where no derivation through the first alternative begins
at all is placed at every depth (`Placed.of_premiseSites`), by which the
examples prove their placement. The refusing side is pinned too:
`class Pair = other = Object new () ()` read without a factory and
`|| a <A>||` read with a sequential section are not `Valid`, the
reading through the first alternative a placed one; a nested class one
level below the limit refuses its declaration's reading without a
factory, the declaration standing inside the level at the limit, where
the factory reading still fits; and one at the limit places it, every
factory reading nesting beyond the limit from there.

**Every PEG point stated declaratively** (decision 1). Ordered choice,
predicates and greedy commitment change the language at these points,
each a premise of the constructor that implements it:

- the language id: a leading `class` or access modifier is the
  language id exactly when a class category or a class declaration
  follows it (`languageIdWord`, `languageIdName`,
  `compilationUnitWithoutLanguageId`, `languageIdBegins`), and the id
  selects the dialect the module's class is derived in
  (`selectedDialect`): NewspeakNext where it is the identifier
  `NewspeakNext`, by kind and text as the table's guard
  `&"NewspeakNext"` asks, so that the relation and the table read every
  terminal alike and the reference parser's theorems need no premise on
  the tokens; `ns-syntax`'s `Dialect::of_language_id` reads the text
  alone, which is the same on every lexed token, since the lexer spells
  `NewspeakNext` only as an identifier;
- the class declaration (decisions 25 and 39): the reading without a
  message pattern only where no reading with one nests within the limit
  from where it stands, from any prefix of the tokens from the
  declaration's start (`classDeclarationWithoutFactory`; `Valid`'s
  placement, `Placed`);
- an inheritance clause without a prefix only where it begins with none
  of `outer`, `self` and `super`, whatever follows them
  (`!("outer" | "self" | "super")`, `beginsWithInheritancePrefix`), so
  that `class A = p = outer[T] B () ()` sends `=` to `p`;
- the slot section (decision 39): the sequential form only where no
  simultaneous one nests within the limit from where it stands, from
  its start (`slotSectionSequential`; `Valid`'s placement, `Placed`);
- an access modifier's commitment: a slot (`!accessModifier slotName`),
  a lazy slot's name after `lazy` (`"lazy" [accessModifier]`) and a
  method (`[accessModifier] messagePattern`) begin with no access
  modifier unless they take it as theirs;
- a nested class's commitment (decision 38): a member of an instance
  side that begins `[accessModifier] "class" name` is a nested class
  (`!([accessModifier] "class" name)` before the other members,
  `membersCommitted`), a premise over the terminals each other member
  read, its frontier;
- a `||` selector takes every special token joined after it;
- `super` (decision 40): a message's first tokens follow it, after a
  `<-:` or not -- a name, a keyword, or a binary operator with an
  operand's first token after it (`&messageBegins`,
  `beginsWithMessage`).

`super` and an outer send read no message: `super` is a primary a
message's first tokens follow, and `outer N` a primary, so that the
messages and the cascade after them are any primary's -- `super foo;
bar` and `outer A foo; bar` cascade to `super` and `outer A`, and `a +
super + 1` is `(a + super) + 1`, as Bracha's canonical grammar and
`ns-syntax` read them.

Every other ordered choice of the book chooses between alternatives that
begin differently -- the primaries, the literals, the type factors, the
messages, the patterns -- or that no text derives both of whole: the
lazy slot against the method, which `lazy lazy = 1.` and `lazy = ( ^1 )`
tell apart before either could go on, and a where clause's three entry
forms, a setter bound ending in a setter keyword where the colon form
reads two colons. Every other greedy part is followed by terminals that
cannot begin it, so its shorter derivations reach no module. And the
predicates `!":"` after a unary message, `!":"` and `!"<"` after a unary
pattern, `!setterKeyword` and `!"<-:"` after an expression, `!";"` after
a send without a cascade and `!"."` where no statement stands only
choose the label a refusal names: what they refuse, no derivation
completes either. That the PEG's language is exactly the relation's
valid trees is the reference parser's theorem (`parse_sound`,
`parse_complete`, "The reference parser's theorems").

`formal-model/FormalModel/Grammar/Conditions.lean` holds the side
conditions on a derived tree (decision 4) and a valid text. A node's own
refusals are `localRefusals`: a reserved word where a name stands -- a
parameter, a slot or temporary, a class, a superclass clause's receiver,
the enclosing class's name after `outer` in a superclass clause and in
an outer send, a type parameter, a unary pattern's selector, a setter
keyword's target and a unary message's selector, the positions where
`ns-syntax` refuses one (`r[syntax.reserved-word]`); the places of a
type -- a type primary's name, a where clause entry's name and its
message form's selector -- and a generic keyword's name take one --, an
access
modifier on the module's class (`r[syntax.module-class-access]`), an
unknown language id, a number whose radix is outside 2 to 36 or whose
digit is not below it (`r[syntax.literal.number]`) wherever it stands --
a literal, a pattern literal, a where clause's argument index --, and a
gap's node. `nestingDepth` counts the nesting `r[syntax.nesting-limit]`
names on the tree: a primary, a nested class, a pattern, a block, tuple
or parenthesized type, type arguments and an inference expression each
open a level, an expression one for each setter keyword of its chain,
and an outer send's class name and type arguments stand beside the
primary, as `ns-syntax` reads them; every kind counts on the one depth,
as `ns-syntax`'s one counter does (`r[syntax.nesting-limit]`).
`Refuses tree refusal` holds where a node breaks
a condition, below one, or the tree nests deeper than 128, the depth a
property of the tree that the reference parser realizes as a throw at a
level's entry rather than as a condition it checks on a tree
(decision 37);
`WellFormed tree` where it breaks none, and `WellFormed.of_check`
decides it for a concrete tree. `Valid dialect start tokens tree` is a
derivation of a start symbol -- `compilationUnit`, whose language id
decides the dialect, or `codeBody`, given its dialect -- up to the
end-of-input token, whose tree is well formed.

**The gaps are refused** (decision 14). The object literal is
Bracha §5.1.10's production, which, as the book says, no other
production reaches; its node is refused, so that a function over
well-formed trees eliminates it by contradiction
(`WellFormed.no_object_literal`; `WellFormed.child` hands the proof to
each child). A chain has no grammar and no token, and the book does not
say where a class expression would stand, so neither has a production:
a text using one is refused because nothing derives it, and building
either needs that answer first.

**Two trees, the chains flattened** (decision 6). A derivation tree
nests a send's messages as the book's productions do, the abstract
syntax holds a chain as one `send` with its messages in a list. The
function from one to the other, `abstractOf` ("The abstract syntax of
a derivation tree"), flattens a chain as `Send::receiver_chain` walks
it: a primary's messages, a cascade's receiver and each `messages`
node's unary, binary and keyword parts become one list, a send to a
parenthesized send continues its chain, and an implicit keyword send
has no receiver; a `super` primary is the receiver `super` of the send
its messages make, and an outer send, `outer [typeArguments] name
[typeArguments]`, is the expression `Outer`, the receiver of the
messages after it, as the projection of `ns-syntax`'s tree has both.

`formal-model/FormalModel/Grammar/Examples.lean` and, from the splits
on, `SplitExamples.lean` prove the texts the book decides by these
points and the splits, each a named theorem with
its tree or its refusal: `class Pair = other = Object new () ()` has the
binary factory, `class A = p = S foo bar () ()` the superclass clause `p
= S foo bar`, `[:x | || x + 1]` an empty temporary section, `lazy public
= 1.`, `| public |` and `public = ( ^1 )` derive nothing, a superclass
clause sends at most one message, the splits read `| count <Integer>|
count`, `[:count <Integer>| count]`, `| count <Integer>= 1. |`, `|| a
<A>||`, `run ^<Integer>= ( ^1 )`, `<x: <y: 1>>` and `<x: <y: <z: 1>>>`,
and `a >| b` and `a >= b` have one tree each, a binary selector whole;
`class A = p = outer[T] B () ()` sends `=` to `p`, `class A = Object new
foo () ()` is refused, `super foo; bar` and `outer A foo; bar` cascade
to `super` and `outer A`, `outer A; bar` and `super <-:` are refused,
and a reserved word after `outer` and a where clause's malformed
argument index break their conditions. Each theorem names the rules it
shows in its `-- spec:` lines. A derivation is found by a search tactic
and a refusal by inverting every derivation a hypothesis could be; the
kernel checks what they prove; both are `ExampleTactics.lean`'s, which
`NextExamples.lean`, NewspeakNext's examples, shares. A derivation of a
nonterminal is inverted through its own case analysis,
`Derives.cases_<nonterminal>`, which `ExampleTactics.lean` declares for
every nonterminal and whose cases are the
nonterminal's alternatives alone, so that the alternatives of every
other nonterminal are refuted once there and not again at each
inversion. Each search and each inversion is proved apart
(`proveApart`, `ProveApart.lean`), a refusal for every dialect refuted
one dialect at a time, and the theorems are elaborated one after
another (`Elab.async` off), so that the largest refusals' peaks of
memory never add up ("The project and its gate").

### The abstract syntax of a derivation tree

`formal-model/FormalModel/Grammar/Abstract.lean` reads a derivation
tree into the abstract syntax: `abstractOf` a module's,
`abstractCodeBodyOf` a code body's. It is a fold over the tree, each
node's meaning a `Fragment` computed from its children's by its
nonterminal and alternative (`readNode`) -- a leaf its token's kind and
spelling alone, a node what that nonterminal means: a type expression,
a message, a class's parts --, so that it recurses structurally and
nothing else, and is total. A node whose children no derivation of its
alternative has is `malformed`, and so is every node above it; such a
tree, an object literal's among them (decision 14), has no abstract
syntax, and the function answers `none`. The proofs of well-formedness
are not needed for that: the object literal's node is read as
malformed whatever its children, which is what refusing it means here.
**Every valid tree has an abstract syntax** (`abstractOf_of_valid`,
`abstractCodeBodyOf_of_valid`, `AbstractTotal.lean`). One induction
over `Derives` and `DerivesItems` together (`Derives.fits`) shows that
every derived node means a fragment of its nonterminal's shape
(`Fits`): a class declaration's node a class declaration, a `typeExpr`
node one operand or operands and operators, a `messages` node at least
one message. Its motive for the items is that the children's fragments
match the alternative's items (`FragmentsMatch`): a terminal's leaf a
token of the terminal's class, a nonterminal's node its shape, an
optional part present or absent, a repetition's runs one after another,
one alternative of a choice. Each alternative's case inverts that match
over its concrete items and evaluates `readNode`: the twelve that read a
repetition or a cascade are lemmas written out, and every other
alternative's case is `Derives.alternativeFits_<alternative>`, a lemma
the module declares for it and proves by one closing tactic, so that
the induction only names it and no declaration closes every node's
shape at once. So the alternative indices and the child
shapes `readNode` matches are checked against every alternative of the
relation: reordering an alternative or changing its items fails the
proof rather than the differential run. The object literal's node is
left free, since no production names it.

Its compiled form recurses as deep as the tree, never as long as a
chain: a chain's messages are one `messages` node's children, read one
tail call a sibling (`DerivationForest.fragmentsOnto`), so a chain of
any length is one level, and the tree is as deep as the nesting of
parentheses, blocks and classes, which the nesting limit bounds
(`r[syntax.nesting-limit]`).

**Layout changes nothing it says** (`abstractOf_layout_free`). Two
trees related by `LayoutVariant` have one abstract syntax: leaves of
one kind and spelling wherever they stand and whatever touches them
(`r[syntax.whitespace-free]`), an expression and the same expression in
parentheses where an expression stands (`r[syntax.primary]`), and a dot
after the last statement (`r[syntax.statements]`), the last element of
a tuple (`r[syntax.tuple]`) and the last expression of a class header
(`r[syntax.class-header]`) and none, closed under congruence, symmetry
and transitivity. Each case is a place the book says so; a grouping
the parentheses change is no variant, since it changes the tree's
meaning.

**The JSON on both sides** is one shape. `ns-next-analyzer dump-syntax
[--code-body <dialect>] <files>` prints one line a file:
`{"dialect", "file", "syntax"}` for an accepted text, or `{"file",
"refusal": {"rule"}}` with the rule of the first refusal, the lexer's
where it refuses the text, positions not compared (decision 7). A
code body's line names its dialect whether it is accepted or refused;
a module's line carries `"editor"`, what `parse_for_editor` answered
for the same text: `"errors"` where it reports an error, `"same"`
where it reports none and answers exactly `parse`'s module, compared
whole, spans and comments included, and `"neither"` otherwise, so that
the differential run holds the recovery to decision 16. A line is a
module's exactly where it carries `"editor"`. Its
projection of the AST (`crates/ns-analyzer/src/syntax_dump.rs`) walks
every chain with `Send::receiver_chain`, never recursing along a
receiver, and writes the JSON as `Json.compress` does -- keys in
ascending order, no whitespace, `"`, `\`, line feed and carriage return
escaped by a backslash, every other character below U+0020 as
`\u00xx` -- so that `lake exe syntax-round-trip <dump.jsonl>`
(`Differential/SyntaxRoundTrip.lean`) decodes each line with the
model's strict `FromJson` and writes it again with `ToJson`, byte for
byte, any difference failing it. The test module
`crates/ns-analyzer/tests/fixtures/syntax/every_node_kind.ns` holds a
node of every kind, and its recorded line comes back through the model
unchanged.

## The reference parser

The PEG is data: a table of expressions, interpreted by one generic
function, proved to compute the PEG's meaning and, as the reference
parser, sound and strongly complete for the relation ("The reference
parser's theorems"). Because the grammar is data, the book's blocks are
generated from it ("The book") and the short programs enumerated over
it ("The differential run"). Packrat memoization is
proved equal to the plain interpreter and is its compiled code
(decision 18; "Memoization", below).

**The expressions** (`Grammar/Peg.lean`, `PegExpression`) are the book's
notation: a terminal class of `Terminal`, read whole or, at the closing
`>` and the expected `|`, split as `Matches` splits it (decision 28); a
nonterminal; a sequence; the ordered choice; the labeled choice, whose
`L` is every label thrown beneath its first alternative; `x*` and `x+`;
an optional part; the predicates `!x` and `&x`; the throw `x^r`; the
join `~ x`; and the nesting limit's two marks, `level x`, inside which
`x` stands one level deeper, and `opensLevel x`, after whose match the
rest of its production does, as a setter keyword of an expression's
chain; entering a level past the limit throws `syntax.nesting-limit`
before anything inside it is read. An expression answers a success with
its children and the input it left, a plain failure, or a throw; a
choice passes a throw on, a labeled choice tries its next alternative
after one and refuses with the first label where none derives, a
predicate never turns a throw into a success, and an optional part and a
repetition end only at a plain failure. A nonterminal's node is the
relation's `DerivationTree`, numbered by the alternative of its
top-level choice.

**The table** (`Grammar/PegTable.lean`, `grammarTable dialect`) is the
book's productions, their labels and the predicates the relation leaves
out because they only label -- `!":"` after a unary message, `!":"` and
`!"<"` after a unary pattern, `!setterKeyword`, `!"<-:"`, `!";"` and
`!"."` -- with the levels placed where `nestingWeight` and `insideCount`
place them on the tree and entered where `ns-syntax` enters them, behind
the predicates that commit the reading (decision 37). The dialects
differ in the compilation unit only: NewspeakNext's begins
`&"NewspeakNext"`, Newspeak3's `!"NewspeakNext"`, and `parseModule`
takes the dialect the first token selects.

**Admissibility** (`Grammar/Admissible.lean`) is Ford's well-formedness
(Ford 2004, §3.6): the nullable nonterminals are the least fixpoint, a
predicate, an optional part and a repetition nullable and a throw, a
join and a level as their expression; a nonterminal's calls at its own
position are its first parts' through every nullable part before them,
a predicate's operand among them; and `admissible table rank` holds
where every such call ranks below its caller and no repetition repeats a
nullable expression. `grammarRanks`, each nonterminal one above the
highest it calls at its position, is the certificate, which
`grammarTable_admissible` checks by `decide +kernel` for both dialects.

**Termination without fuel.** The interpreter carries the weight of the
input left, each terminal weighing the square of its byte width and one,
so that a read terminal and a split -- whose pieces after the first
cover the token's other bytes, each at least one, as `touchesThrough`
states -- both lower it, and whether an expression read is one
comparison. Its recursion is well founded on the weight, then the rank
bound -- a nonterminal entered at the position its caller was must rank
below the caller, a call the ranks forbid failing, which admissibility
proves never happens -- then the expression's size; the carried weight
is the input's own weight at every call, the invariant the reference
parser's theorem rests on, proved in `Grammar/Weight.lean`
(`interpreter_weighed`, by one induction over the interpreter's eight
functions, the principle Lean derives from their definitions and their
termination measure, `evaluate.mutual_induct`). A repetition,
a sequence and a choice are loops over their parts, and a nonterminal's
own call last in an alternative -- `statements`, `typeExpr`,
`setterBound`, `blockArgTypes` -- runs in a loop over a stack of frames
on the heap, decreasing a potential of the alternatives each frame has
left, and builds the right-nested tree `Derives` gives when the
innermost alternative completes. So the native stack grows only with the
nesting the limit bounds: a hundred thousand statements, unary or binary
messages, type alternatives, setter bound terms or block argument
keywords parse in the compiled interpreter, and a million. The input is
a position (`Position`): the pieces a split left of the terminal read
last and the index of the next of the lexer's terminals, which stands
for those pieces and the terminals from that index on (`Position.input`)
and, unlike that list, is compared at once.

**Memoization** (`Grammar/PegMemo.lean`). Without it, every
alternative that begins with a nested part reads that part again: a
keyword term and a type term begin with the same type factor in
`blockArgTypes`, a setter term and a type term in `setterBound`, a
slot section opened by `||` is read as a simultaneous section and as
an empty one before the code after it, and a class declaration's two
labeled alternatives each read its body -- 2 to the depth readings,
slot sections 18 deep taking four seconds. `evaluateMemo` is the interpreter
with a table (`Memo`, a hash map) of the outcome of every nonterminal
whose production enters a nesting level (`memoized`, which
`memoized_enters_level` holds to the table in both dialects), by the
position, weight and depth it was entered at; every nested part is
read inside such a nonterminal, so each is read once for each way into
it the grammar has. The rank bound is no part of the key: it decides
only whether the nonterminal is entered, before the table is
consulted. `interpreterMemo_agrees` proves, by one induction over the
memoized interpreter's functions (`evaluateMemo.mutual_induct`), that
the memoized interpreter answers what the interpreter answers
and leaves a table every entry of which is what its nonterminal
answers where it was entered, and `step_eq_stepCached` makes it
`step`'s compiled code (`@[csimp]`), so that `parse` runs it while the
proofs speak of the plain interpreter. Nested 128 deep, each of those
four parses in milliseconds; a flat text of a million terminals takes
about a third longer than without the table, and a third more memory.

**`parse dialect start tokens`** runs the start symbol; where it
derives the tokens up to their end-of-input token, it answers the tree,
or the first condition the tree breaks in the order of the text
(`firstCondition`, a loop over the tree's forests); where it throws, the
label; and where it fails or stops before the end, the start symbol's
rule, so that it never answers a plain failure (`parse_ne_failure`;
decision 37). `parseNonterminal` runs any nonterminal and checks no
condition.

**The checks by evaluation.** The interpreter is defined by well-founded
recursion, which the kernel does not unfold: its accessibility proofs,
over a lexicographic order of naturals whose decreasing steps `omega`
proves with `propext`, do not reduce to constructors, so `decide
+kernel` cannot evaluate `parse` on the relation's examples
(`Grammar/Examples.lean`). They are checked by `#guard` in
`Grammar/PegExamples.lean`, which the compiled interpreter evaluates at
`lake build`: every accepted example's tree is the relation's, and every
refused example is refused under the rule the book names; and so is each
kind of nesting at the limit and past it, the four that memoization
reads once among them. These are tests, not theorems (decision 19).

**The PEG's meaning** (`Grammar/Semantics.lean`). `Evaluates` says what
an expression answers at a position, `depth` levels deep, as an
inductive big-step relation over the table: no weight, no rank bound,
no frames, a nonterminal its production's alternatives in order, each
failure handed on as the book's choice hands it
(`EvaluatesAlternatives`, `afterFailure`). It is deterministic
(`Evaluates.deterministic`), a success never leaves a heavier input
(`Evaluates.lighter`), and a success that reads nothing comes from an
expression the nullable analysis calls nullable (`Evaluates.nullable`,
the fixpoint closed).

**The interpreter computes it** (`Grammar/FrameLoop.lean`). Under
`Admits` -- the nullable nonterminals closed, every call at a
production's own position ranking below it, every rank below the top,
every production with an alternative, which `grammarTable_admits`
derives from `grammarTable_admissible` and a `decide +kernel` check of
both dialects -- `interpreter_sound` proves that what `evaluate` answers
for an expression entered with its input's weight, every call it makes
at its position ranking below the bound, is what `Evaluates` says, and
the same of the frame loop, by one induction over the interpreter's
eight functions (`evaluate.mutual_induct`). A waiting frame is read as
what its alternative answers once the tail call has answered
(`FrameSound`), the descent into an alternative proves it, a level's
success or failure carries through the waiting frames to the outermost
level's node (`propagate_success`, `propagate_unwind`), and a tail call
that read nothing would be a call the ranks forbid, so the frame loop's
refusal of it never happens. Since the meaning is deterministic, it
answers no more than the interpreter does (`evaluatesNode_eq_step`).
`parse_evaluates` follows: what `parse` accepts, the start symbol
derives in the PEG's meaning from the beginning of the tokens, leaving
only the end-of-input token, its tree breaking no condition.
`Grammar/Composition.lean` defines `parseText` -- `lex`, `tokensOf`,
`parseModule` -- and `parseCodeBodyText`, and composes the lexer's
theorems with the reference parser's (`parseText_spec`, "The reference
parser's theorems").

**A success derives** (`Grammar/Soundness.lean`). `PegExpression.items`
erases an expression to the relation's items -- a predicate to nothing,
a throw or a level to what it holds, `x+` to `x` followed by `x*` -- and
`Evaluates.items_derive` proves, by structural recursion over the
meaning, that a success derives its erased items wherever every
nonterminal it called derives its tree (`CallsDerive`). Where the
relation's constructor is the alternative's items, `derives_of_items`
makes the node at once; at the PEG points (`pegPoint`) a bridge
reads the premise off the predicate the PEG checked: the compilation
unit's guard and the language id it did or did not find
(`bridge_compilationUnit`, `languageId_failure_not_begins`), the
language id's two forms, the inheritance clause without a prefix, the
access modifier a method, a lazy slot or a slot definition did not take,
the first tokens of the message after `super` (`messageBegins_success`),
the `{` after a factory's `extends` and a clause's unary `with`
(`EvaluatesSequence.brace_last`), the object literal a primary's name
does not begin (`bridge_primaryName`),
the end of a `||` selector's joined special tokens, and an instance
side's members, each a nested class or read behind `!([accessModifier]
"class" name)` -- where no class head begins the input, so from
terminals that do not begin so (`instanceMember_committed`,
`Derives.consumes`). The class declaration's and the slot section's
second alternatives need nothing: their negative premise is the
placement's (decision 39). A question can be carried down the run as the
derivation is carried up (`AtVisited`), which the placement's proof
asks: `Visits` names the evaluations a run reaches -- a success's parts,
the alternative a choice took, the iterations a repetition kept, a
lookahead's inside, and a nonterminal's own evaluation, entered only
through the alternative it took -- so that a position the question is
asked at holds only the pieces of a split the run made, and a depth only
one the run reached. `calls_derive` closes the induction, on the
tree's weight, and `evaluatesNode_derives` and
`parse_derived` follow: a nonterminal's success, and what `parse`
accepts, derive, and `parse_valid_of` makes the tree `Valid`, the walk
that finds no condition proving that no node breaks one
(`firstCondition_none_unrefused`).

**The nesting bound and the placement.** One induction on the tree's
weight, `calls_kept`, serves both: a success entered `depth` levels deep
lays each node's children where the walks of `nestingDepth` and `Placed`
stand them (`NodeLaid`) -- the first `insideCount` inside the node's
levels, the others beside them, each at the depth the run evaluated it
at and on the input the run read it from (`Spread`, `ChildrenLaid`) --
so a fact that holds of every terminal and of every node whose children
are laid holds of every tree the run builds (`CallsKept`). The kernel
checks every alternative's shape against `nestingWeight`
(`grammarTable_nestingShapes`): where the weight is 0 the alternative
opens no level among the parts whose children it keeps
(`PegExpression.flat`), where it is 1 one level stands around all of
them (`PegExpression.wrapped`), and the two others are proved on their
own -- an expression's setter keywords open a level each with its send
inside all of them (`expression_laid`), and an outer send's class name
and type arguments stand beside its level (`outerSend_laid`), since
`insideCount` counts by structure -- `outer`, then the nodes before the
next leaf, the PEG's `level ("outer" [typeArguments])` -- whatever the
class's name spells. The run's depth at a node is the walk's, not only
at most it, since every level the PEG opens is one `nestingWeight`
counts. Two facts instantiate the induction. `calls_shallow`: a success
has `depth + nestingDepth tree` within the limit, and `parse_shallow`
proves obligation (d)'s soundness half, that what `parse` accepts nests
no deeper than the limit. `calls_placed`: wherever
`FirstAlternativeExcluded` holds at what the run reaches, a success is
`Placed` where it was entered -- a node with a negative premise was
built by the evaluation that took its second alternative
(`EvaluatesNode.secondTaken`), at the walk's depth and input, so the
question asked there is the premise -- and `parse_placed` places what
`parse` accepts at depth 0 on the tokens. Neither asks the tree to break
no condition.

**The negative premises answered** (`Grammar/Exclusion.lean`).
`parse_valid_of` makes what `parse` accepts `Valid` wherever
`FirstAlternativeExcluded` holds at every evaluation of the class
declaration and the slot section the accepted run reaches: where the
first alternative did not succeed there -- it failed, or threw any
label, the nesting limit's among them -- and the second did
(`SecondTaken`), no reading through the first nests within the limit
from the depth the run reached (`FirstAlternativeTooDeep`). The
labeled choice catches every label of its first alternative, so the
second is taken after a throw as well, and the question cannot be
narrowed to plain failures. Completeness at a lower weight answers it,
and completeness at a second alternative rests in turn on the
soundness of the first at a lower weight, so one induction on the
input's weight proves both:

- `firstAlternativesSound`: on every input no heavier than the bound
  (`FirstAlternativesSoundBelow`), a success of the first alternative
  entered within the limit is a reading `Valid` consults
  (`validReadings`), placed where it is entered, nesting within the
  limit. The success is a node through the first alternative
  (`EvaluatesAlternatives.reach`), which derives, nests within the
  limit and is placed (`calls_derive`, `calls_shallow`, `calls_placed`)
  wherever the question holds at what its run reaches; and its run
  reaches only its own evaluation, where the first alternative
  succeeded and the question asks nothing, and evaluations after its
  first token, the declaration's `class` or the section's bar
  (`firstAlternative_visits_lighter`), where the induction gives the
  question.
- `firstAlternativeExcluded_of`: at an evaluation no heavier than the
  bound, given that soundness up to it, a reading through the first
  alternative within the limit would be read by the PEG's first
  alternative -- completeness up to a bound, `calls_complete_upTo`, over
  every PEG point up to it, `points_upTo` -- which did not succeed
  there, wherever the follow allows what comes after the reading; where
  it does not, the class-side lemma excludes the reading (below).
- The levels of readings: `Valid` places a tree over the readings one
  level above the tokens' weight, a reading's own premises consulting
  the level below. `Grammar/Stability.lean` proves that the levels agree
  above the input's weight (`placed_levels_agree`, by strong induction
  on the bound, `levelsAgree`): every reading a premise consults goes
  through a first alternative whose first child is a terminal, so every
  premise inside it stands on a strictly lighter input. A reading
  consulted one level down is therefore placed over the level
  completeness asks for.

**The seeds.** Completeness is proved under the follow `Follows
dialect start`, what a derivation may leave in a context the start
symbol reaches, and a reading `FirstAlternativeTooDeep` consults ends
anywhere. The follow's seeds (`Follows.seed`, `seedShapes`) add every
input after a slot section, whose first alternative ends at a bar that
nothing greedy reads past, and every input after a class declaration
that does not begin with `:`. The kernel checks every obligation under
the seeded follow as under the contextual one: the follow table holds
the seeds (`computedFollow`, `followClosed_seed`), and the lockstep
clause never steps out of a nonterminal with a seed, after which
anything may follow (`callerStep`).

**The class-side lemma** (`Grammar/ClassSide.lean`). The seeds leave
only a class declaration whose reading through the first alternative is
followed by `:`. There the first alternative's last class body reads the
`:` as the start of a class side: where a class side follows, the first
alternative succeeds; where none does, as in `class A = x = (y) () : z`,
it throws the class side's label, and the second alternative does not
succeed either. `classSide_excluded` proves it for every input and every
depth: where the second alternative succeeded (`SecondTaken`), no
reading through the first is followed by `:`. The proof follows the
tokens:

- The prefix. The access modifier, `class`, the name and the class type
  parameters read alike in the reading and in the second alternative,
  which reads `=` next (`prefix_agree`,
  `Derives.classTypeParameters_rest`); at that `=` the reading's factory
  pattern is the binary pattern `= p` (`factoryAndBody_at_equals`).
- The reading's body. The second alternative's body reads `p` as an
  inheritance clause's name, on the input the reading reads as the
  parameter's type, the return type, the where clause, `=` and the
  class's body. First shapes and the brackets refuse every case but one
  (`secondBody_against_factoryTail`): a binary message `=` whose primary
  is the reading's class body, a parenthesized expression over its class
  header followed by its instance side, would need a `(` where the `:`
  stands (`primary_against_classBody`); a binary message `<` would read
  the reading's type expression, its unary messages stopping before the
  type's primaries do (`primary_against_typeExpr`,
  `unaries_against_primaries`). What is left is a body of `=` and an
  inheritance clause with a class body or mixin applications.
- The first alternative succeeds. The second alternative read that
  inheritance clause as its binary message's primary and unary messages,
  then the class body or mixin applications. The first alternative's
  inheritance clause reads the same tokens up to the same position
  (`inheritanceClause_built`): a name or a literal word with its type
  arguments is the clause's name (`plain_built`), `self`, `super` or an
  `outer` send its prefix, the first unary message's name the clause's
  name (`prefixed_built`), and the reading's clause carries one unary
  message at most (`message_tail`, `unaries_against_message`). The type
  arguments the primary reads inside its level one level deeper are the
  ones the clause reads (`optionalTypeArguments_shallower`); were the
  deeper run to throw the nesting limit instead, the second alternative
  would not have succeeded. So the first alternative succeeds where the
  PEG took the second, which by the PEG's determinism it does not
  (`Evaluates.deterministic`).

No depth is assumed: where the binary message's primary would throw the
nesting limit, the second alternative does not succeed, and no case is
left. The lemma is no clause of the site check: it ties two runs of the
PEG, one level apart in depth where evaluation is not monotone, to a
reading of the relation, and rests on the brackets' balance over whole
frontiers, where the lockstep clause runs one expression against one
derivation token by token. The kernel checks every case, the first
shapes by `decide` over the PEG analysis's starts
(`Evaluates.success_has`, `Evaluates.fails_at_head`) and over the
relation's lookahead (`DerivesItems.head_has`, `DerivesItems.clash`).
Two results it rests on:

- The brackets. `Grammar/Brackets.lean` proves every derivation's
  frontier balanced in parentheses, square brackets and braces
  (`Derives.balanced`): a list's profile in a pair, its net count and
  the lowest count of its prefixes, is decided per production from its
  items (`itemsProfile`, every constructor by `decide`) and carried
  through `DerivesItems` (`DerivesItems.profile`), a terminal class
  other than a kind never reading a bracket (`Matches.bracketStep`). The
  frontier's profile carries over to the input a derivation consumes
  (`consumeAll_carries`): a split's pieces are a `>`
  or a `|` and a rest of the kinds `continuesSelector` allows (decision
  28), so what a derivation leaves is the rest of its input with
  bracket-free pieces in front. So two balanced frontiers read from one
  input, each followed by a closing bracket, leave the same input
  (`balanced_rests_agree`), for every list of tokens, and two groups
  read from one input go on from one input
  (`DerivesItems.groups_agree`).
- The depths. The second alternative's primary runs one level deeper
  than the first alternative's inheritance clause, inside the primary's
  level. Evaluation is not monotone in the depth: a labeled choice
  inside the expression -- a slot section opening a block's code body --
  may catch the nesting limit's throw at the deeper depth and take its
  second alternative where at the shallower depth its first succeeds, so
  the PEG's determinism does not tie the two runs together near the
  limit. Where no labeled choice is reachable it does
  (`Grammar/Deeper.lean`, `Evaluates.deeper`): a throw passes out of
  every ordered choice, repetition, optional part and predicate
  unchanged, so one level deeper such an expression answers what it
  answers at its depth, a success one level deeper too, or the nesting
  limit's throw. The type grammar reaches no labeled choice
  (`typeGrammar_closed`), which the type arguments need.

A reading through the first alternative that nests beyond the limit
need not be excluded (decision 39): the premise does not ask it, so
whether the first alternative threw the nesting limit's label where
the second succeeded matters to neither premise.

An `#eval` search found no accepted text at which the PEG took the
second alternative and a reading through the first derives, within the
limit or beyond it, so that the premise within the limit and the former
premise over every reading agree on every text searched. Where the first
alternative threw the nesting limit's label and the second succeeded,
the slot section opening a block's code body nested 125 to 128 blocks
deep and the class declaration nested 125 to 128 classes deep, over
about 1.24 million slot sections and 194,000 class declarations, among
them every slot definition whose expression, type or setter keyword
reaches the limit; where the first failed or threw another label, about
389,000 slot sections in a method's body and 37,000 class declarations
at the top and nested one deep, and 74,000 slot sections and 111,000
class declarations nested 125 to 128 deep, a bounded recognizer of the
relation deciding whether a reading through the first alternative
derives -- the hypotheses held for about 9,700 of the slot sections and
92 of the class declarations built of up to three fragments at depth 0;
and, for a labeled choice inside the first alternative catching the
throw, 98,000 class declarations and 49,000 slot sections at the top and
nested 124 to 128 deep, built of up to three fragments holding slot
sections with a slot type that reaches the limit, in class headers,
methods' bodies and blocks, with the hypotheses held and a reading
through the first alternative found for 4 slot sections, none of them in
an accepted text.

**A module that derives only beyond the limit.** Since a labeled
choice catches the nesting limit's throw, a module whose tokens derive,
but only by a reading that nests beyond the limit, can be refused under
another rule. In a method's body, `| | x <[:A[[[…]]] | B]> | |` with
127 brackets inside `A`'s type arguments throws at the 129th level in
the simultaneous section's slot type; the labeled choice takes the
empty section `| |`, and the statement `x < [:A[…` after it is refused
at the block's missing bar, under `syntax.block`; 126 brackets are
accepted (`Grammar/PegExamples.lean`). `ns-syntax` refuses it under
the same rule. This is the book's grammar as written -- the throw is
caught as every label beneath a labeled choice's first alternative is
-- and the refusal stays a refusal; but a refusal under a rule other
than a condition's then means that no reading within the limit
derives, not that none derives, and `parse_refusal_sound` is stated
so.

**Label safety needs what follows.** The book's "so the labels change
no module's derivation" says that what the grammar accepts, and its
tree, are the same with every throw of the grammar's `x^r` read as `x`
-- the relation, which knows none of those labels and states the
nesting limit as a condition on the tree and in decision 39's
placement, accepts exactly what `parse` accepts
(`labels_change_no_derivation`). No check confined to a choice decides
it. In a method's body,
`foo[T]: 3; x` is refused under `syntax.implicit-keyword-send`, thrown
after the implicit receiver's keyword message where `;` follows it,
while the expression's other alternative, the primary `foo[T]`, would
succeed on the same tokens; the throw changes no derivation only
because nothing a statement stands in may go on at the `:` -- the code
body would end there without the method's `)`. So a throw is safe by
the tokens that may follow the part it stands in, through every
production that part is called from, the follow reasoning
`FirstAlternativeExcluded`'s discharge needs for the greedy parts too.

**Completeness reduced to its obligations.** `Grammar/Completeness.lean`
reduces strong completeness to obligations at the PEG's choice points
and proves the rest. `parseNonterminal_complete_of`: where the start
symbol derives the tokens up to their end-of-input token, as a tree
placed at depth 0 that nests within the limit, whatever condition it
breaks, the start symbol's run reads them with it, given
`CompletenessObligations` of a follow (`Follow`, the inputs each
nonterminal may leave, by the depth it is entered at) that allows the
end-of-input token after the start symbol entered at depth 0.
`calls_complete` is the induction, on the input's weight and, within
one weight, on the tree's (`CallsComplete`): a nonterminal the relation
derives, leaving an input its follow allows, nesting within the limit
from the depth it is entered at and standing there as a valid tree's
subtree does ("The placement in completeness", below), is read by the
PEG with the same tree, leaving the same input. A node's children lie
below its measure, and so does every derivation from a lighter input.
Each obligation below is asked at every measure its place's input is no
heavier than, so that what it may rely on is exactly this: for a stop,
a `!` and an `&`, completeness from any input strictly lighter than
the place's -- what follows the place's first token, never what begins
at the place itself; for an exclusion, also the chosen derivation's
children at the place's input; for a point, also the node's children.
That is enough for the whole type argument list a unary message reads
after its name before a generic keyword's colon stops it. At every
alternative that is no PEG point the depth needs no obligation: the
shapes the kernel checked (`grammarTable_nestingShapes`) carry the
bound into every part -- a flat alternative at the node's depth, a
wrapped one one level down, an expression's send below its setter
keywords (`expression_complete`), an outer send's class name beside
its level (`outerSend_complete`) -- so that the PEG enters every level
below the limit, which is the completeness half of obligation (d) for
a reading within the limit; at a PEG point -- `super`'s level, the
class declarations and slot sections a method, a slot section or a
class declaration reads -- it is part of `PointComplete`. The
obligations are stated in `Sites` with the items that follow each place
in its alternative and the place's `Placement`: how many levels below
the alternative's own depth the place runs, exactly, or at least, after
a part that may leave levels open -- the setter keywords before an
expression's send. A level closes what it opens, so the parts after
one, an outer send's class name and type arguments, run exactly at the
alternative's depth (`PegExpression.keepsDepth`). What follows a place
(`Continued`) derives, nests within the limit from the alternative's
depth, and leaves an input the follow allows at that depth, so that an
obligation is asked only where the text after it still nests within
the limit: at depth 128 a greedy part's stop throws at its first level
instead of failing, and a text that nests too deep for what follows
derives nothing. The obligations are:

- at a choice, every earlier alternative fails where a later one
  derives and what follows it derives, or in a labeled choice answers
  no success (`Excludes`), which is where the choices that are not
  LL(1) -- `message`, `messagePattern`, `blockArgTypes`,
  `setterBound`, `whereClauseEntry`, `inferenceExpr` and the
  optional parts before a common token -- are proved (the lockstep
  clause, below);
- at a repetition's end and an optional part left out, the part fails
  where what follows derives (`FailsBefore`), the greedy parts' stop;
- a predicate `!x` fails, and `&x` succeeds, where what follows
  derives;
- each of these three only at the depths its placement allows, within
  the limit;
- a nonterminal called inside an alternative leaves only inputs its
  follow allows at the depth it is called at;
- at each PEG point, completeness of the alternative given
  completeness below it (`PointComplete`): the reverse of the bridges.

The first token settles most of them. `Grammar/FirstFollow.lean` takes
the follow to be `Follows`, what a derivation of a nonterminal may leave
-- the end of input after the start symbol entered at depth 0, and at
each place a nonterminal stands in an alternative, entered where the
place's placement puts it, what the items after it derive nesting
within the limit from the alternative's depth, followed by what the
alternative's own nonterminal may leave from there, and what a
derivation entered deeper may leave, one entered shallower may leave
too (`Follows.shallower`), which widens the follow. Both sides of an
obligation widen with it: what it asks of the PEG is asked at more
depths, and the `CallsComplete` it assumes covers more contexts, a
side the lockstep clause relies on. Completeness is therefore proved
over the wider follow: every point's `PointComplete` holds over it, the
class declaration's and the slot section's given the first
alternatives' soundness up to the point's weight
(`FirstAlternativesSoundBelow`, "The negative premises answered") --
and
bounds the relation by the shapes of first tokens: `relationLookahead`,
what each nonterminal's derivations begin with in either dialect, which
the class-side lemma reads, `dialectLookahead`, what they begin with in
a dialect, which the follow and the site checks read, since NewspeakNext's
`return` begins no expression while Newspeak3's name `return` may, and
`relationFollow`, what each may leave in a dialect, all computed once
and checked closed by the kernel
(`derives_accounted`, `dialect_derives_accounted`, `follows_accounted`); a shape
is a token's kind, an identifier or a binary selector the grammar names by its
text counted apart (`Grammar/Shapes.lean`), and a name that is not reserved has
no reserved word's shape (`terminalStarts`), so that the first token
tells it from `self`, `super`, `outer` and the literal words.
`Grammar/Starts.lean` bounds the PEG the same way: by the first token,
where an expression fails, reads nothing or throws (`Evaluates.obeys`),
over a table of each nonterminal's, `grammarStarts`, checked closed
for both dialects; the shape-only lemmas ignore the depth, which the
follow's shapes do not record, so that a level, which throws at the
limit whatever the token, never fails by them alone.
`Grammar/SiteCheck.lean` discharges every obligation of an alternative
that is no PEG point the two settle -- a part that can only fail where
what follows begins, a `&x` that surely succeeds there, an earlier
alternative that can only fail where the later one and what follows
begin (`failsBefore_of_checked`, `succeedsBefore_of_checked`,
`excludes_of_checked`) -- and, by the headroom clause, an earlier
alternative whose first level holds what can only fail there, where
the later one enters a level before it reads anything, a nonterminal
unfolded once (`PegExpression.entersLevelFirst`): the later one's
success shows the depth below the limit
(`Evaluates.below_of_entersLevelFirst`), so the earlier one's level is
entered too and fails by its inside's first token
(`failsCheckedBelow`, `excludes_of_checkedBelow`; both checks one
Boolean, `excludesChecked`, and one theorem,
`excludes_of_excludesChecked`).

**The lockstep clause.** At an alternative's entry the residue's check
has one more clause (`Grammar/Lockstep.lean`), which looks past the
first token: it runs the obligation's PEG expression -- the earlier
alternative, the part a repetition, an optional part or a predicate
tries -- step by step against the derivation of what follows, as items
(`lockstep`). Its state (`Goal`) holds the alternative's nonterminal,
the PEG expressions still to run, the items still to derive, what the
run is to answer -- fail, decline or succeed -- and what is known of the
depth. The PEG's first expression and the derivation's first item decide
which side steps (`stepSide`). A step of the PEG takes an operator apart
-- a level's inside running on into what follows the level, at a depth
the clause no longer knows, a repetition once more or stopped, a `&`
both ways --, reads a whole terminal the derivation reads at the same
place, or unfolds a nonterminal of the PEG whose alternatives all keep
the depth; a step of the derivation unfolds its first item every way it
may derive (`headSteps`), a nonterminal through its alternatives that
are no point and its point constructors' items (`unfoldings`, followed
by `Follows.plain` and `Follows.point`); where the two call different
types, both steps are tried. Where the items run out, the clause steps
out through every place the alternative's nonterminal stands
(`callerPlaces`), the items after the place next, at the place's
nonterminal, as `Follows` records them (`Follows.callSite`), and through
the end of input, where the first expression must fail if the
nonterminal may end the text (`callerStep`). Where both call one of
eleven types (`sharedNonterminals`, a set closed under the productions,
with no point and no negative premise, `sharedClosed`), the clause reads
it by the induction's hypothesis: `CallsComplete` below the measure,
since a token was read since the obligation's place or the call lies in
the chosen alternative's children; its follow, from the place the
derivation calls it at, through `Follows.shallower` at the PEG's depth,
which is no deeper; and its standing, which a tree of those types has at
any depth wherever it derives, since none of its nodes refuses anything
(`Derives.stands`), so that neither the obligations nor the induction
need to carry a standing for what follows the chosen children. A state
met again at a repetition or a nonterminal after a token was read is
taken as proved: the clause's induction on the input's weight, whose
hypotheses are the states it passed (`pushed_sound`, `closure_sound`).
The PEG's run is stated over runs whose parts may begin shallower than
the one before left (`EvaluatesLoose`), so that what follows a level
goes on at the level's depth. The clause ends where the first token
settles the expression, where the expressions run out with a success
asked for, where a state is met again, or after its fuel
(`lockstepFuel`, 40 steps). It is one clause of the check, decided by
one function, and proved sound once (`lockstep_sound`), each step by a
lemma that takes the soundness of the next as a hypothesis (`GoalSound`,
`NextSound`); `failsSettled`, `succeedsSettled` and `excludesSettled`
join it to the first-token checks, and the residue asks each place after
an obligation to stand in its alternative (`PlacedIn`), which `Follows`
then follows (`followed_of_placedIn`).

It settles all 28 obligations the first token left in each dialect, so
that `nodeResidue` is empty at every nonterminal, which the kernel
checks, a quarter of the nonterminals at a time
(`nodeResidue_empty_check`): the items two or three tokens settle
-- alternatives that share a leading `<-:` or `name`, or that part at
the token after a `.`, in `message`, `messages`, `cascade`,
`keywordMessage`, `keywordArgument`, `inferenceExpr`,
`classDeclaration`, `classHeader` and `tuple` --; the unary message
against a keyword message's generic selector after a whole
`typeArguments`; the type terms first in `blockArgTypes` and
`setterBound`; `nestedClass`'s `&`; `messagePattern`'s keyword pattern
against its unary one and `whereClauseEntry`'s bound entry against its
typed one, where the PEG reads a different type than the derivation at
the common prefix -- `selectorTypeParameters` where the derivation reads
`typeArguments`, `setterBound` where it reads `typeExpr` -- and the
clause unfolds both until they read alike; and `binaryMessage`'s stop of
its unary messages, where what follows the stop is `binaryMessage`'s own
follow, which the clause reads through `binaryMessage`'s call sites.

`parseNonterminal_complete_of_points` states it from a start symbol of
the book's under `PointComplete` at every PEG point.

**The points.** At a PEG point the relation states the PEG's decision as
a premise of the constructor, which holds of the derivation at hand and
not of every input the follow allows, so that a point's decision is no
obligation of `Sites` but is proved from that premise, in
`Grammar/Points.lean`. The site check serves a point's other parts:
`sites_of_residue` asks that `Follows` follow every place a nonterminal
stands in the alternative (`PlacesFollowed`), which `Follows.plain`
gives at an alternative that is no point and `Follows.point`, through
`pointItems`, at one, and that every place after the obligation stand in
the alternative too (`PlacedIn`). A repetition whose stop the
constructor states is read through `EvaluatesStar.complete_until`, which
asks the stop only at the input the derivation leaves. A flat part whose
places a constructor's items list is served by
`placesFollowed_of_point`, and a level around one, at `super`, by
`placesFollowed_of_level_point`; where the residue of such a part is
empty, `sites_of_point` gives its obligations, and every point's node is
read through its alternative by `EvaluatesNode.of_alternative`. A
point's decision is no clause of the site check, since a clause settles
an obligation at every input the follow allows, and a point's decision
holds only of the input at hand, through its constructor's premise.
Five premises read the first token alone, and each obligation, stated
over the follow, is false of an input the follow allows:

- `method`, `lazySlot` and `slotDefinition` state that no access
  modifier begins what follows (`beginsWithAccessModifier`). An access
  modifier is a name too, so the `messagePattern` or `slotName` after
  it may begin with that very token: `public = ( )` derives a method of
  the unary pattern `public` once the premise is dropped, and there the
  optional access modifier does not fail.
- `inheritanceClause`'s plain alternative states that no prefix word
  begins it (`beginsWithInheritancePrefix`). `self`, `super` and
  `outer` are names, so the clause's name may be one of them, and
  `!("outer" | "self" | "super")` does not pass there.
- `doubleBarSelector` states that no special token stands joined after
  it (`beginsWithJoinedSpecialToken`). A pattern literal's `<` may
  follow the selector as a binary message's argument (`a || <_>`), and
  a derivation of what follows says nothing of whether that `<` is
  joined to the selector, so the stop does not fail at `a ||<_>`.

No first-token table tells these inputs apart: a shape carries neither
the role a name plays nor the joined bit. Generalising a clause cannot
serve these five either, since the obligation it would settle is
false. The other points look past the first token (`languageIdFollows`,
`beginsWithMessage` over the joined special tokens), rest on the
dialect the language id selects or on the node's own children
(`membersCommitted`, through `beginsWithClassHead`), or rest on the
negative premise, which needs the first alternatives' soundness. None
of those is a fact about the derivation of what follows, and that
derivation is all the clauses compute over. The points are proved
so, each from its constructors' premises:
`compilationUnit_pointComplete`, its guard from the dialect the
language id selects or, without one, from the first token of what
follows (`unitGuard`), and its optional language id read
where the constructor reads one and failing where it says none begins
(`languageId_fails`, through the PEG's soundness: whatever the language
id's PEG reads derives, and its derivations begin as `languageIdBegins`
or `unitBody_begins` says they cannot);
`doubleBarSelector_pointComplete`, its stop from
`beginsWithJoinedSpecialToken` (`joinedSpecialToken_fails`);
`languageId_word_pointComplete` and `languageId_name_pointComplete`, the
`&` from `languageIdFollows` (`languageIdFollows_succeeds`), the `!` and
the first alternative's failure from `beginsWithClassOrAccessModifier`
(`classOrModifier_fails`); `method_pointComplete`,
`lazySlot_pointComplete` and `slotDefinition_pointComplete`, whose
optional access modifier reads the one the constructor reads and fails
where it says none stands (`accessModifier_fails`); and
`inheritanceClause_plain_pointComplete`, whose `!` passes and whose
first alternative fails where no prefix word begins the clause
(`prefixWords_fail`, `inheritancePrefix_fails`); and
`instanceSide_pointComplete`, whose members a nested class reads by the
induction and a lazy slot or a method behind `nestedClass`'s plain
failure (`nestedClass_fails`) and the `!` (`classHead_fails`), both from
`membersCommitted`: a committed member's frontier begins with no class
head and is three terminals long at least (`member_frontier_long`), so
its input begins with none (`beginsWithClassHead_of_reading`). The
instance side rests on one obligation the first token does not settle,
the lazy slot against the method -- `lazy where {` throws where the
method `lazy where { T :: receiverType } = ( ^1 )` derives -- stated at
the place it stands (`instanceSideExclusion`) and settled by the
lockstep clause (`instanceSideExclusion_holds`). And
`primary_super_pointComplete` reads `super` and its type arguments
inside the primary's level and the `&` where `beginsWithMessage` says a
message's first tokens follow (`messageBegins_succeeds`), and its
earlier alternatives, each a level, fail inside it, since `super`'s
shape begins none of them; `primary_name_pointComplete` reads the name
and its type arguments inside the level, in NewspeakNext after the `!`
that `beginsWithObjectLiteral` passes (`objectLiteralBegins_fails`).
`classFactory_extends_pointComplete`, `message_with_pointComplete` and
`clauseUnaryMessage_with_pointComplete` read `extends` or `with` and the
`&"{"` (`leftBrace_succeeds`), their earlier alternatives failing at the
word: the factory's `!"extends"`, a clause's `(name but not "with")`
after the same `<-:`, and the message's other alternatives by its shape
but the generic keyword's, which reads `with` and fails at the `{`
where its type arguments' `[` is expected
(`genericKeyword_fails_at_brace`). The class declaration's and the slot
section's second alternatives are proved by one theorem,
`secondAlternative_pointComplete`: the node's negative premise
(`FirstAlternativeTooDeep`, below) says no reading through the first
alternative nests within the limit from where the node stands, so the
first alternative, whose success would be one, fails or throws a label
the labeled choice catches, and the second reads what the relation
derives (`classDeclaration_second_pointComplete`,
`slotSection_second_pointComplete`). That the first alternative's
success would be such a reading is the PEG's soundness at its run, given
up to the point's weight (`FirstAlternativesSoundBelow`) and proved by
the induction of "The negative premises answered": wherever the PEG's
first alternative succeeds entered within the limit, on an input no
heavier than the tokens, its tree is a reading `validReadings` holds and
nests within the limit. The weight bound ties the premise to the inputs
the parse of the tokens reaches: the readings are taken one level above
the tokens' weight, and each consultation below a reading lies on a
lighter input, so the levels suffice only on such an input -- on a
heavier one a chain of consultations may reach the bottom level, where
every derivation is a reading, and the premise could be false.
`PointCompleteUpTo` carries a bound of its own, the weights it is asked
at, `PointComplete` the tokens' weight; `calls_complete_upTo` inducts on
the weight up to the bound, and `points_upTo` proves every point up to
it from the first alternatives' soundness up to it. The soundness is
asked at every depth within the limit, so the case of the follow
`Follows.shallower` widens -- a labeled choice whose first alternative
throws the nesting limit's label at `d + 1` but succeeds at a shallower
`d` -- is settled with it.

**The placement in completeness** (decision 39). `CallsComplete` asks of
a derivation, beside the nesting bound, that it stand where it is
entered as a valid tree's subtree does: `Placed` there, its premises
consulting the readings `Valid` gives (`validReadings`), and nothing of
the tree's conditions, so that it holds of a refused reading too.
`parseNonterminal_complete_of` takes it as given, and the induction
hands it to the children as `calls_kept` lays a run's children
(`ChildrenLaid`, `Placed.children`): in a flat part at the node's
depth, in a wrapped one a level down, an expression's send below its
setter keywords, an outer send's level a level down and its class name
and type arguments beside
it -- each on the input `consumeAll` leaves after its earlier siblings
(`ChildrenStand.split`). `PointComplete` takes the node's own standing,
so that at the class declaration's and the slot section's second
alternatives it holds `FirstAlternativeTooDeep`: every reading through
the first alternative nests beyond the limit from where the node stands,
which is where the PEG's first alternative fails or throws a label the
choice catches. The tokens at which completeness over every derivation
failed lie outside the two points' questions
(`Grammar/CompletenessExamples.lean`'s
`class_pair_second_alternative_does_not_stand` and
`simultaneous_section_sequential_does_not_stand`). Every obligation is
asked as stated wherever the tokens are valid, since `CallsComplete`
holds there, an unplaced reading elsewhere in the text no longer making
it vacuous. An exclusion (`Excludes`) is handed the chosen derivation's
children standing where the chosen alternative reads them
(`PegExpression.childDepth`), but no standing for what follows them,
into which the earlier alternative may read; a stop, a `!` and an `&`
(`FailsBefore`, `SucceedsBefore`) are handed no standing at all, since
what follows runs at depths the item list does not fix. The lockstep
clause needs none: the types it calls by the induction's hypothesis
stand wherever they derive (`Derives.stands`).

**The literal tables.** The kernel checks the tables the analyses
read -- `relationLookahead`, `dialectLookahead`'s and `relationFollow`'s
table for each dialect and `grammarStarts` -- as literals, far faster than it
would run the iterations that find them, and checks each table closed, which
keeps it sound whatever it holds. `Grammar/Tables.lean` computes the least
solution each literal must be, by the same iterations in Lean's interpreter, and
holds every literal to it with `#guard`, so that a grammar change that leaves a
table sound but no longer the least fails the build, naming the table; its last
check then fails with the computed tables as the Lean source of the literals,
which replaces them. No proof depends on the iterations.
`FirstAlternativeExcluded` is answered at every evaluation ("The
negative premises answered", "The class-side lemma").

### The reference parser's theorems

`parse` answers a success only with the end-of-input token left
(`parse_success_accepted`), and `result.Accepted tree` names such a
success: `∃ last, last.kind = .endOfInput ∧ result = .success tree
[last]`. Every theorem holds in both dialects and from both start
symbols (`isStartSymbol`: `compilationUnit`, `codeBody`):

```lean
theorem parse_sound (startSymbol : isStartSymbol start = true)
    (accepted : (parse dialect start tokens).Accepted tree) :
    Valid dialect start tokens tree
theorem parse_complete (valid : Valid dialect start tokens tree) :
    (parse dialect start tokens).Accepted tree
theorem valid_unique (firstValid : Valid dialect start tokens first)
    (secondValid : Valid dialect start tokens second) :
    first = second
theorem labels_change_no_derivation
    (startSymbol : isStartSymbol start = true) :
    (parse dialect start tokens).Accepted tree ↔
      Valid dialect start tokens tree
theorem parse_refusal_sound (startSymbol : isStartSymbol start = true)
    (refused : parse dialect start tokens = .thrown rule) :
    (∀ tree, ¬ Valid dialect start tokens tree) ∧
      ∀ tree last, last.kind = .endOfInput →
        Derives dialect start tokens [last] tree →
        Placed (readingsBelow (inputWeight tokens + 1)) dialect 0
          tokens tree →
        nestingDepth tree ≤ nestingLimit →
        firstCondition tree = some rule ∧ Refuses tree ⟨rule⟩
```

`parse_sound` names the start symbol, since `parse` runs any
nonterminal; `parse_complete` does not, since a valid tree is a start
symbol's (`Valid`'s first conjunct). Both are in
`Grammar/Exclusion.lean`, and `parse_complete` rests on
`parseNonterminal_complete`: the start symbol's run reads every
derivation of the tokens placed at depth 0 that nests within the
limit, whatever condition its tree breaks. The rest are in
`Grammar/Unambiguity.lean`. `valid_unique` follows from completeness,
since `parse` answers one result. `labels_change_no_derivation` is the
book's label safety: the relation knows no labels -- every throw `x^r`
read as `x`, every labeled choice as a choice -- and `parse`, with its
labels, accepts exactly its valid trees. The nesting limit is no
label: `Valid` states it itself, as its depth condition and in decision
39's placement, so that the theorem says the limit's throw refuses no
text a valid tree reads. `parse_refusal_sound` is
decision 37's order: where `parse` refuses, no valid tree exists --
no derivation within the limit, as "A module that derives only beyond
the limit" says -- and where the tokens derive within the limit, the
refusal's rule is the condition their tree breaks first in the text
(`firstCondition`, `firstCondition_refuses`); so a refusal's rule is
a condition the tokens break, or no derivation within the limit
exists.

`Grammar/Composition.lean` composes the lexer's theorems (`lex_sound`,
`lex_complete`) with these:

```lean
theorem parseText_spec :
    (∀ tree, (∃ result, parseText text = .parsed result ∧
        result.Accepted tree) ↔
      ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
        Valid (dialectOfText text) .compilationUnit
          (tokensOf text pieces) tree) ∧
    (∀ refusal, parseText text = .lexRefused refusal ↔
      Segments (dialectOfText text) text (.error refusal)) ∧
    (∀ rule, parseText text = .parsed (.thrown rule) →
      ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
        RefusalExplained (dialectOfText text) .compilationUnit
          (tokensOf text pieces) rule)
theorem dialectOfText_agrees
    (segments : Segments (dialectOfText text) text (.ok pieces)) :
    moduleDialect (tokensOf text pieces) = dialectOfText text
theorem parseText_languageId (parsed : parseText text = .parsed result)
    (accepted : result.Accepted tree) :
    dialectOfLanguageId (languageIdOf tree) = some (dialectOfText text)
theorem parseText_accepted_balanced
    (parsed : parseText text = .parsed result)
    (accepted : result.Accepted tree) :
    ∃ pieces, Segments (dialectOfText text) text (.ok pieces) ∧
      ∀ pair : BracketPair, tokensProfile pair (tokensOf text pieces) = (0, 0)
```

`parseText` lexes and parses a module in the dialect its lexer decides
before its first token, as `ns-syntax` does, and `dialectOfText_agrees`
proves that dialect the one the module's language id selects wherever
the text lexes; of an accepted tree, `parseText_languageId` says it of
the language id the tree holds, `dialectOfLanguageId` reading its text.
`parseText_accepted_balanced` says that an accepted module's tokens
balance in each pair of brackets, from `Derives.balanced` and
`Valid.balanced`, the input a valid derivation reads having its
frontier's profile; `parse_for_editor` sends a source whose tokens do
not balance to the bracket-repair pass without a first read on it
(`frontend.md`, "Recovery").
A module's text is accepted with a tree exactly where its one
segmentation's terminals have that valid tree in that dialect, refused
by the lexer exactly where its segmentation is that refusal, and refused
by the grammar only where those terminals have no valid tree;
`RefusalExplained` is `parse_refusal_sound`'s conclusion of those
terminals, so that the refusal's rule is the condition their tree breaks
first where they derive within the limit. `parseCodeBodyText_spec` says
the same of a code body in the dialect of its frame; both are instances
of `parseTextWith_spec`.

## Trust

No proof uses `native_decide`: every constant of the model depends only
on Lean's standard axioms and on no `sorry`. `lake build` refuses a
`sorry`, which Lean reports as a warning, through `warningAsError` on
the library and the executables, and `lake exe check-axioms`
(`CheckAxioms.lean`) fails naming every case of three ways in which
what the kernel checked could differ from what the model claims or
runs:

- a constant a module of the model declares that depends on an axiom
  beyond `propext`, `Classical.choice` and `Quot.sound`, a `sorry`'s
  or a `native_decide`'s among them, found over every constant --
  theorems, definitions, instances, inductive types and what the
  elaborator generates beside them, whatever their namespace,
  `private` ones included -- since a definition or an instance can
  hold a proof as a theorem does: one walk over every constant's type
  and value decides, each constant met once, and only where it finds
  such an axiom is each constant walked on its own by Lean's
  `collectAxioms`, which names every one;
- a constant of the model with `implemented_by` or `extern`, whose
  compiled code is another function than the one the proofs speak of,
  so that `lex-file` and the differential run would run a lexer nothing
  proved; a compiled replacement is a `@[csimp]` theorem that the two
  are equal, as `takeBytes_eq_takeBytesLoop` and
  `projectToRust_eq_projectToRustLoop` are, and the one `implemented_by`
  allowed is the one Lean generates for every inductive type's
  `ctorIdx`, the compiler's own reading of the constructor's index;
- a file under `formal-model/FormalModel/` that the root,
  `FormalModel.lean`, does not import, which `lake build` would neither
  build nor `check-axioms` check while `cargo xtask spec` listed its
  `-- spec:` declarations beside their rules.

What the differential run compares is tied to the proofs too: the
pieces `lexReading` keeps of a refused text, which `lex` drops, are
proved to be steps read one after another from the text's start, the
compared refusal the one the reading meets after them
(`lexReading_refused`), so that a token or comment compared before a
refusal is the book's, not only a final answer.

A proof by evaluation is `decide +kernel`, which the kernel checks. The
differential tests are tests, run as compiled Lean programs; theorems
and tests are never mixed (decision 19).

## The differential tests

What they compare: on acceptance the abstract tree; on refusal the
reason -- no derivation, or which side condition, by its book rule.
`ns-syntax`'s errors name the rule that refuses, its lexer's and its
parser's. The grammar's error
positions are not compared (decision 7): a PEG and a recovering parser
may report one error at different tokens, both right. The lexer's
comparison, below, compares the first refusal's byte as well, since the
book places every lexical refusal at one character -- where the refused
text begins -- and both lexers stop reading there.

### The differential run

The lexer's comparison is built. `cargo xtask gates lean` runs
`ns-next-analyzer dump-tokens` over every `.ns` under `corpus`,
`goldens`, `crates/ns-runtime/core-library`, `benchmarks`,
`formal-model/fixtures/lexical` and `formal-model/fixtures/syntax` into
`target/formal-model/dump-tokens.jsonl`, one JSON document a file, and
then the compiled `lexer-differential` over it
(`formal-model/Differential/Lexer.lean`,
`xtask/src/lexer_differential.rs`). The runner reads of each document
the file's name, its dialect, which it compares with the one the
model's lexer decides from the text (`dialectOfText`), its tokens'
kinds and `"bytes": [start, end]` -- UTF-8 byte offsets, `EndOfInput`
left out -- and its `"refusals"`, each lexer diagnostic's `rule` and
`bytes`; it lexes the file itself in the dump's dialect with
`lexReading`, which is `lex` with the pieces
before a refusal kept (`lexReading_result`) -- what it keeps proved to
be the book's reading, so that the tokens and comments compared before a
refusal are the steps the rules give, each after the one before it,
the compared refusal the one the reading meets after them
(`lexReading_refused`, `lexReading_accepted`), each side's pieces
compared up to the refusal's byte, since a refusal an interpolated
string meets may stand before pieces read after it --
and projects the pieces onto `ns-syntax`'s
tokens with `projectToRust` (`formal-model/FormalModel/Lexical/Projection.lean`):
whitespace and comments dropped, a `-` that is a number's sign merged
with its number as `lex.number.sign` reads it, the two kinds of number
and of string each mapped to `ns-syntax`'s one by a total table. The
projection is proved to hide no token: the projected tokens cover, in
order, exactly the bytes the model's tokens cover
(`lexReading_projection_covers`), and every `ns-syntax` kind is some
model kind's.

What it compares: where the model accepts a text, every token, its kind
and its bytes, and that `ns-syntax` refuses nothing. Where the model
refuses it, the first refusal, by its rule's identifier and its byte,
and the tokens before it: the model's reading ends at its first refusal,
while `ns-syntax` reads on and may report several, and what it reads
past its first refusal -- a token reaching past it among them, such as
the symbol of an unterminated `#'` -- is recovery, which the book does
not state. The comments are compared the same way, each by its kind,
block or line, its bytes and whether it is a metadata comment: the dump
gives `ns-syntax`'s, the bit decided by its own `Metadata::read`, and
the runner reads the model's comment pieces, each with the bit
`isMetadataComment` gives it. `ns-syntax`'s lexer merges consecutive
`///` lines into one comment; the dump gives them one entry a line, each
from its `///` to its line break, which is how the model and the
plugin's lexer read them, so that every line's bytes are compared rather
than only the block's ends -- a line that does not begin with `///`
past its indentation is dumped as it stands, so that a merge across
anything but whitespace shows as a difference. A radix number's digits beyond its radix are
the grammar's (`syntax.literal.number`) and refused by neither lexer.
Every disagreement is printed with the file, the byte and both sides,
and any fails the gate; the last line counts the files, tokens,
comments and refusals compared. No module of the repository has a lexical error, so
`formal-model/fixtures/lexical` holds short texts that do -- every
lexical refusal -- beside the book's near ties, `a:=`, `#at:1x:`,
`16rZZ`, `""""` and their like, a byte-order mark, a carriage return
alone, characters outside ASCII, a backtick, NUL, DEL, a no-break space
and binary selectors beginning with `!` among them, so that the refusal
comparison runs at every gate. They are test inputs, not sources:
neither `ns-next-analyzer fmt` nor a formatting test reads them, and
`.gitattributes` keeps their bytes. Their index,
`formal-model/fixtures/lexical/README.md`, says what each pins and
under which rule, and an xtask test holds it to the files.

Beside the sources and the fixtures the lexers are compared over
generated texts (`formal-model/FormalModel/Lexical/Generate.lean`, the
executable `lake exe generate-lexical [--dialect <dialect>] --random
<count> --seed <seed> --exhaustive <length> <out-dir>`,
`xtask/src/generated_texts.rs`), in three families, each text of the
dialect `--dialect` names, `newspeak3` where it is left out, and a
NewspeakNext text beginning with its language id and a line feed
(`dialectHeader`), so that both lexers read it in its dialect. Random
sequences of *atoms* -- a token, a run of whitespace or a comment, each
spelled concretely -- drawn with Plausible's `Gen` from a catalogue of
138 read alike in both dialects, for Newspeak3 its `||`, `<:`, `^`,
`'it''s'` and `"""` besides (`newspeak3Atoms`), and for NewspeakNext 12
numbers of its own (`nextNumberAtoms`) -- separators in every run of a
number, each base prefix, `0x0` -- which Newspeak3 reads as several
tokens, `||`, `|||`, `||=` and `||>` (`nextBarAtoms`), which it reads
otherwise, and 19 strings and quoted symbols (`nextStringAtoms`) --
every escape, a scalar value's escape at the ends of its ranges and in
either case, a quote escaped in a string of either quote, `#"a b"` --
which it reads otherwise too, and 9 multi-line strings
(`nextMultiLineAtoms`) -- each of the three line breaks, an
indentation of spaces, of a tab and of none, no line, blank lines, a
line indented further, a continuation, directly and after a space and
a tab, quotes, escapes and characters
outside ASCII inside -- which Newspeak3 reads as one-character strings
around other tokens, and 10 raw strings (`nextRawAtoms`) -- of either
quote, a `\` its own, a quote that fewer `#` follow inside, the empty
ones, multi-line ones with a line feed, a carriage return and a line
feed together and no line, a `\` and a `"""` inside -- which it reads
as the identifier `r` before a string (`catalogueOf`), the identifier
`r` of the catalogue followed by no quote and no `#`; the catalogue holds every
kind of token the book names, every punctuation token, the reserved words and
the words with tokens of their own, the words the grammar reads by their text
and the language ids of both dialects, which the generated programs print,
whitespace of each of the book's five characters, a carriage return and a line
feed together among them, block, nested, metadata and line comments, characters
outside ASCII of two, three and four bytes in strings and comments, and the near
ties `x::`, `16rZZ`, `37r1`, `2r12`, `2r-101`, in Newspeak3 `|||` as
`||` and `|`, `#||` as one symbol, `"""`, `'it''s'` and `(*)*)`; each
atom states by a
boundary which first characters may follow it without changing how it is
read, and `arrange` puts a space, a line break or an empty comment
between two atoms that may not touch, so that two identifiers never
fuse, `a` before `:` never becomes a keyword and `-` before a radix
number never becomes its sign. Such a sequence prints as a text `lex`
reads back, in its dialect, into exactly its pieces
(`lex_print_arranged`, `GenerateProofs.lean`, on each atom read as
itself before whatever its boundary allows, `GenerateSteps.lean`,
`GenerateOperatorSteps.lean`, `GenerateNumberSteps.lean`,
`GenerateNextNumberSteps.lean` and `GenerateOwnSteps.lean`), so a
failed comparison is never the generator's fault. Beside each random
text stand seven near misses, about which nothing is claimed: a
character deleted, doubled or swapped at a boundary between two atoms, a
reserved word of the text's dialect where a name stands (`return` among
NewspeakNext's, `reservedWordsOf`), a `$` and a byte-order mark inserted
at a boundary -- the characters no rule reads that the exhaustive
alphabet leaves out -- and a string NewspeakNext refuses inserted at a
boundary (`nearMissStrings`): an unknown escape, a scalar value's
escape just past each end of its ranges, empty, of seven digits or
without its braces, a line break in a string and in a quoted symbol, a
`\` before a line break in a one-line string, and a `"""` that no line
break follows, a multi-line string the text ends in, one with a line
indented less than its closing line or by a tab where it has spaces,
one whose closing `"""` follows other text, one with an unknown escape,
one whose last line ends in a continuation, a `\` before a space and a
line break in a one-line string and a symbol of one, a raw string the
text ends in, of either quote and with `#`s, one with fewer `#`s at its
end than at its start, a line break in a one-line raw string, a raw
`"""` that no line break follows, a multi-line raw string with a line
indented less than its closing line, one whose closing delimiter
follows other text, and `r#"""#`; and interpolations -- one, two and
nested ones a string reads, one the text ends in, alone and inside
another, a string the text ends in after one, a line break after one
in a one-line string, a multi-line string's line after one indented
less than its closing line, a closing `"""` after one on its line, an
unknown escape after one, and a quoted symbol's `\(`, which is no
interpolation -- and a `^`, which NewspeakNext refuses
(`lex.next.caret-refused`), beside one in a string, which it reads.
And every text up to a length over a reduced alphabet of 27
characters, one for each class the lexical rules tell apart
(`reducedAlphabet`, each justified in its comment): `a`, `z`, `A`, `1`,
`9`, `0`, `r`, `e`, `_`, `:`, `=`, `-`, `+`, `<`, `>`, `|`, `/`, `*`,
`(`, `)`, `'`, `"`, `#`, `.`, a space, a line feed and `é`, and for
NewspeakNext the base prefixes' `x`, `o` and `b` and the `\` of an
escape besides (`reducedAlphabetOf`), 31. The gate draws 10,000 random texts of
each dialect from a seed fresh at every run, which its log prints and
`NS_NEXT_LEXICAL_SEED` repeats, writes every Newspeak3 text of up to
four characters -- 631,881 files with the near misses, into
`target/formal-model/generated/newspeak3/` -- and every NewspeakNext
text of up to three, each after its language id -- 110,784 files, into
`target/formal-model/generated/newspeakNext/`, three characters meeting
every near tie of a separator and a prefix, `1__`, `0x_`, `_.` and
`0b2`, and an escape's, `'\'` and `'\0`, in a twentieth of four's
texts; a multi-line string takes seven characters at the least,
`"""`, a line break and `"""`, so that no exhaustive text forms one, and
three characters meet only its opening without a line break, `"""`
refused at its first `"` -- the multi-line strings are the catalogue's
and the near misses' -- and compares them as it compares the
sources, the dumps run in parallel, in about 120 seconds on the
development machine. A generator whose draws fail, or a run that writes
fewer texts than asked, fails twice over: `generate-lexical` exits with
status 1 when it wrote fewer random texts, near misses or exhaustive
texts than its arguments ask, and the gate counts the files in each
directory it had written, so that a failed seed never leaves the
exhaustive texts alone to compare. Once the generated programs are
compared too (below), the gate runs the plugin's `lexerComparisonTest`
once through its Gradle wrapper over both directories, which the
variables `NS_NEXT_GENERATED_LEXER_TEXTS` and
`NS_NEXT_GENERATED_SYNTAX_PROGRAMS` name to the build, which hands them
to the test as system properties, declares the directories' names inputs
and the run never up to date nor cached, so that every fresh draw is
compared -- not each text an input, whose fingerprints took longer than
the comparison and exhausted Gradle's heap: the Kotlin lexer meets every
text and every program the model met. `NS_NEXT_BUILT_LANGUAGE_SERVER`
names the analyzer the gate has built to the same build, which then runs
no Cargo build of the workspace; the gate asks Cargo for it again right
before, so that a stale binary is never compared. The texts are written
at every run and never committed; without the variables, as in the commit
gate, the test builds the analyzer as the suite does and compares the
sources and the fixtures alone.

The last run, on 2026-12-25: the sources and the fixtures, 1,545 files,
874,618 tokens, 24,541 comments and 96 refusals; the generated texts of
both dialects, 742,665 files, 3,566,857 tokens, 283,568 comments and
304,409 refusals, the counts of the random ones varying with the seed;
no disagreement. The generated texts took 124 seconds on the
development machine, their writing 78 and the model's comparison 46.

The grammar's comparison is built over the sources and fixtures of its
own (decision 20). `cargo xtask gates lean` runs `ns-next-analyzer
dump-syntax` over every `.ns` under `corpus`, `goldens`,
`crates/ns-runtime/core-library`, `benchmarks` and
`formal-model/fixtures/syntax/modules`, each read as a module, and
with `--code-body <dialect>` over each directory of
`formal-model/fixtures/syntax/code-bodies/`, named by its dialect,
into `target/formal-model/dump-syntax.jsonl` ("The abstract syntax of
a derivation tree"), and then the compiled `syntax-differential` over
it (`formal-model/Differential/Syntax.lean`,
`xtask/src/syntax_differential.rs`). The runner reads each named file
itself and parses it with `parseText`, or a code body with
`parseCodeBodyText` in the line's dialect -- the lexer and the
reference parser composed, proved to accept exactly the valid trees of
the text's one segmentation and to refuse under the rule of the
condition a derivation breaks first (`parseText_spec`) -- and compares:
where the model accepts the text, that `ns-syntax` accepts it with the
same abstract syntax, the model's `abstractOf` of its tree written by
`ToJson` and compared with the dump's, byte for byte, the dialect
among it; where the model refuses it, by the lexer or by the grammar,
that `ns-syntax` refuses it under the same rule; and for a module,
decision 16's two properties of `parse_for_editor`, the dump's
`"editor"` `"same"` for an accepted text and `"errors"` for a refused
one. Every disagreement is printed with the file and both sides -- for
two abstract syntaxes, the stretch of their JSON around the first
character that differs -- and any fails the gate; the last line counts
the files, the accepted and the refused. Then `syntax-round-trip` reads
every line of the same dump, and the analyzer's recorded line of
`every_node_kind.ns`, back through the model's `FromJson` and `ToJson`.

No module of the repository is refused, so
`formal-model/fixtures/syntax` holds short texts, one line each,
written by hand: a refusal under every rule of the book's grammar a
text can break -- the three gaps are refused where nothing derives
their text, under the rule of the place the derivation fails -- the
three kinds of header, none, `Newspeak3` and `NewspeakNext`, with and
without a category, and ids no dialect has; the ordered choices
`lazy public = 1.`, `| public |`, `public = ( ^1 )`, `[:x | || x +
1]`, decision 25's class declarations and a superclass clause of one
message and of two; the closing `>` split from a `|`, `=`, `||` and
`>` it touches, while `>|` and `>=` stay one selector elsewhere; a
`-` beside a number in every position, `#(-1)`, and radix numbers out
of range or with a digit beyond their radix; and code bodies in both
dialects. Their index, `formal-model/fixtures/syntax/README.md`, says
what each pins and under which rule, and an xtask test holds it to the
files. They are test inputs: neither the formatter nor a formatting
test reads them.

The long inputs (`xtask/src/long_inputs.rs`) hold the grammar too: a
chain of 100,000 messages, 50,000 unary and 50,000 binary, in a module
of each dialect, and each kind `r[syntax.nesting-limit]` counts --
nested classes, parentheses, setter keywords, patterns, the four type
factors, inference expressions and interpolated strings, and in
NewspeakNext's own braces and brackets its nested classes, closures,
tuples, block types and tuple types -- at the deepest nesting the limit
allows and a level deeper, a NewspeakNext interpolation nested 10,000
deep, which both parsers refuse at its 129th level, and a mebibyte each of four
texts that split a token again and again: statements closing two patterns with
one `>>`, methods whose annotation's `>` touches their `=`, blocks whose `||`
ends their parameters and opens their temporaries, and subtractions of a
negative number ([frontend.md](frontend.md), "Splitting a token"), and four
number literals of a mebibyte of digits each, a decimal integer, a
decimal float, a radix-36 integer and a radix-7 float, which the
runtime's reader reads into the dump and the model reads from the
text. `dump-syntax` must accept the chains, the first of each pair, the
texts of splits and the literals and refuse the second of each pair and
the deep interpolation naming
`syntax.nesting-limit`, and the grammar's differential run over them
must find the same verdicts and abstract syntax, each `dump-syntax`
process and the run refused after 60 seconds: the compiled reference
parser runs its frames in one loop, and `abstractOf` reads a chain's
messages as siblings ("The abstract syntax of a derivation tree"), so
neither recurses along a chain, `ns-syntax` compares an editor's
module with `parse`'s link by link as it drops a chain, and a parser
whose every split shifted the tokens after it, quadratic in the
splits, or a reader of digits quadratic in a literal's length -- the
runtime's took 23 s on the radix-36 literal in a release build when
the dump wrote it in decimal -- fails the limit.

The last run, on 2026-12-19: the sources and the fixtures, 1,261
files, 1,100 accepted and 161 refused, the round trip over the same
1,261 lines; the long inputs, 41 files, 25 accepted and 16 refused, in
about 21 seconds, most of it the debug build's dumps of the four
mebibytes of splits; no disagreement. The run over the sources and the
fixtures took about seven seconds on the development machine, most of
it the dumps.

Beside the sources and the fixtures the parsers are compared over
generated programs (decision 8;
`formal-model/FormalModel/Grammar/Generate.lean`, the executable `lake
exe generate-syntax --random <count> --seed <seed> --exhaustive <length>
<out-dir>`, `xtask/src/generated_programs.rs`), in three families, as
the texts are. Random derivations of the grammar: a walk over the PEG's
table in Plausible's `Gen`, bounded in its depth, its types' depth and
its tokens -- past a bound each nonterminal takes its least costly
alternative -- headed by `Newspeak3`, `NewspeakNext` or no language id,
each a third of the time, and walked over the table of the dialect its
header selects, so that a production one dialect has of its own is drawn
in its programs and in no other's, its tokens spelled by
the lexical catalogue's atoms -- a program's tokens drawn from its
dialect's (`catalogueOf`, `atomsOfKindIn`, `numberAtomsIn`), so that a
NewspeakNext program holds no `<:` -- and separated by spaces, line breaks, a
tab and comments, `arrange` putting a space where two would touch; the
first two programs hold a unary and a binary chain of 20,000 messages,
as long as
[issue 277](../issues/0277-valid-method-whose-body-is-one-long-chain.md)'s.
The catalogue holds `extends`, `with`, `object` and `satisfies`, which
NewspeakNext's grammar reads by their text and the lexer reads as
names: without an atom of each the walk finds none where a class
header's superclass clause or mixin application, an object literal or a
type parameter's bound begins and the draft fails the check, so that
before they were added no program held a clause. With them a
NewspeakNext program draws class headers with `extends` and `with`
clauses, the parenthesized receiver of either among them, and the
words where they are names.
A NewspeakNext program draws interpolated strings too: their heads,
middles and tails are no atoms of the catalogue, since how a middle or a
tail is read depends on the interpolations open around it, but
`interpolationAtoms` beside it (`Lexical/Generate.lean`) -- a head of
either quote, a middle and a tail of either quote, each with an empty
text, one character and one outside ASCII, none holding a `\`, a quote
or a line break -- and the walk takes primary's interpolation
alternative as any other, its tail of the innermost open string's
quote, and between two tokens inside an interpolation draws only a
space, a tab or a comment of one line, since a one-line string holds no
line break (`separatorChoicesOnOneLine`). A draft is written only where
a decidable check holds -- its atoms the catalogue's of the dialect its
text is read in or, in NewspeakNext, an interpolated string's parts
(`programAtomsOf`), its arrangement one `arrange` joins, its
interpolations closing in order as the lexer's stack would read them
(`interpolationsClose`: a head opens one, a middle or a tail stands where
its expression holds no `(` open, a tail is of its string's quote, and
inside one no atom holds a line break), its text within the source
limit, and the reference parser accepting its tree -- and such a
program prints as a text `parseText` accepts with exactly the tree the
walk built (`parseText_print`, `GenerateProofs.lean`, and with it a
`Valid` tree in the dialect its id selects), so a failed comparison is
never the generator's fault; about two drafts in five fail the check,
most of them at a `super` or a label the walk does not look ahead for.
The lexical part of that rests on `lex_print_interpolated`
(`Lexical/GenerateInterpolations.lean`): the reading follows the
lexer's stack of open interpolations with the generator's own
(`Represents`, `interpolationStep`), a catalogue atom inside an
interpolation read as outside it -- no `)` of its own closes the
interpolation, a `(` and a `)` counted, none holding a line break --, a
head opening an interpolation of its quote, and a middle or a tail,
its `)` reached where the expression holds no `(` open, reading the
string's text to its `\(` or its quote whatever follows.
Beside each program stand six near misses, about which nothing is
claimed: a token deleted, two neighbouring tokens swapped, a name made a
reserved word, a header no dialect has -- `class`, an access
modifier or another name as the language id, in place of the program's
own or before its first token --, an interpolation left open, its
string's last tail deleted or, in a program with none, a head put before
a token, and an interpolation's `)` dropped, a middle's or a tail's or,
in a program with neither, a `)` token deleted. No program the walk draws is so
headed: such an id selects no dialect, and the text is refused
(`r[syntax.language-id.unknown]`), so the headers stand among the near
misses, beside the fixtures that pin each. And every sequence of up to
three tokens over a reduced alphabet of 46, each token justified in
its comment (`tokenAlphabet`) -- a name, the pseudo-variables, `lazy`,
`_`, `where`, NewspeakNext's contextual words `extends`, `with`,
`object`, `satisfies` and `method`, its reserved `return`, `class` and an access
word, a keyword and a setter keyword, the literals, the binary selectors and
the punctuation that is one (`-` for the sign, `->` for NewspeakNext's
return type, `<`, `>`, `|` and `||` for the two splits),
the brackets, `^`, `.`, `;`, `:`, `<:` and `<-:` -- one for each class
of tokens the grammar tells apart within three tokens of a frame: the
words read only inside a where clause, `arg`, `of`, `message`,
`receiverType` and `returnType`, stand after its `{`, four tokens and
more into a sequence, and the language ids only before a module's
class, where no frame puts a sequence, so that each reads as any name
where a sequence stands; its `||`, `<:` and `^` are Newspeak3's atoms
(`tokenAtomOf`), which a NewspeakNext frame reads as its own lexer
does, `<:` as `<` and `:` and `^` refused. Each sequence stands in seven frames
(`ExhaustiveFrame`), a code body, read in both dialects, and in a
module of each dialect a class declaration's head, between the class's
name and its body, where a superclass clause, mixin applications,
type parameters and a factory's pattern stand, a class header and an
instance side, each in its dialect's own brackets -- `class a … = ( )
( )`, `class a = ( … ) ( )` and `class a = ( ) ( … )`, and after the
language id `NewspeakNext` `class a … {} {}`, `class a { … } {}` and
`class a {} { … }` -- so that no sequence is read in one dialect only,
since the cases a PEG decides silently are short (the small-scope
hypothesis; SmallCheck); four tokens would write 46 times as many
files. The class side's members are the instance side's production,
and its opening, `) : (` or `} : {`, is a sequence the instance side's
frame reaches. The gate draws 10,000 programs from a seed fresh at every run,
which its log prints and `NS_NEXT_SYNTAX_SEED` repeats, and writes them
with the near misses and the 696,493 framed sequences into
`target/formal-model/generated-programs/`, 766,493 files, never
committed, and compares 865,992, the code bodies once in each dialect;
`generate-syntax` exits with status 1 and the gate fails where fewer
were written than asked, as for the texts. They are compared as the
sources are, by `dump-syntax` and `syntax-differential`, and then, with
the texts, by the plugin's `lexerComparisonTest`, to which
`NS_NEXT_GENERATED_SYNTAX_PROGRAMS` names their directory as
`NS_NEXT_GENERATED_LEXER_TEXTS` names the texts'.

The last run, on 2026-12-25: 10,000 programs from 16,257 drafts, 3,227
headed by `Newspeak3`, 3,469 by `NewspeakNext` and 3,304 by none, and
60,000 near misses, the 696,493 sequences, 865,992 compared, 58,760
accepted and 807,232 refused, the counts varying with the seed; no
disagreement. The programs' writing took 107 seconds on the development
machine, their comparison 81, the placement check 30, and the plugin's one
run over the texts and the programs 40.
The runs before it
found the defects of `ns-syntax` the book's grammar named -- a refusal
under another rule than the one its PEG meets first, a text accepted
the grammar derives nothing from -- and one language question, decision
42.

The plugin's lexer stays compared with `dump-tokens`, transitively held
to the model; the generated texts join its inputs in the `lean` gate,
which writes them at every run and names their directory to its
`lexerComparisonTest`, and the generated programs join them in the same
way, never committed (decided with the user on 2026-12-11, in place of
decision 23's checked-in set).

**When they disagree**, the cause decides: where the model's rule follows
the specification, or the canonical grammar where the specification is
silent, and only the parser departs, it is a defect of the parser, fixed
with a golden or a test; where the rule itself is in question -- against
the specification, the canonical grammar or evident intent -- it is a
language question for the user, its answer a rule of the book and, where
it departs from Bracha, an entry in the appendix of differences
(decision 17).

The first such question was decided before the batch began (decision
25, with the user on 2026-12-11): a class declaration whose name an
`=` follows reads as §6 writes it, two alternatives, the one with a
message pattern tried over the whole declaration, its class body
included, and the one without it only where that fails
(`NewspeakGrammar.ns`, `classDecl`, whose comment says why
`messagePattern opt` does not do). `class A = p = S () ()` has the
factory `= p` and the superclass `S`, while `class A = p = S foo bar ()
()`, `class A = p = 3 () ()` and `class A = p = (S) foo () ()` have
the superclass `p` sent `=` with one argument, a unary expression, as
Bracha's grammar reads them, `superclassClause` holding at most one
message as a production there. A reading fails only where it does not
derive: a reserved word where a name stands is refused after the
choice (decision 4), so `class A = p = nil () ()` and `class A = p =
(S) (self = (1)) ()` keep the factory `= p` and are refused. Where the
alternative with a message pattern matches, it is kept, whatever follows
the declaration: `class A = p = (S) () ()` is the factory `= p` and the
header `(S)` followed by a `()` that nothing may begin, and is refused,
as Bracha's grammar refuses it. The declarative grammar states it as a
condition on the reading without a message pattern: no declaration with
one is derived from any prefix of the tokens from the declaration's
`class` on. The book's `[messagePattern]`, which as a PEG never retried
without it and so contradicted its own prose, becomes the two
alternatives. Refusing the three left a deviation from §6 for their
rarity, and refusing every declaration both readings derive refused
`class Pair = other = Object new () ()`, which §6 allows. The user
confirmed on 2026-12-11 that the commit is kept as Bracha's PEG has it,
over a declarative reading of the whole declaration, which accepts
`class A = p = (S) () ()`, and over a bounded rule that commits to the
message pattern wherever its header reaches a class body, which refuses
`class A = p = (S) foo () ()`. `ns-syntax` tries the reading with a
message pattern speculatively and keeps the reading each declaration
takes by its position, so that a nest of such declarations is not read
both ways again at every level ([frontend.md](frontend.md), "Grammar").

Open: [issue 441](../issues/0441-the-differential-runs-do-not-hold-the-runners-file-count-to-the-names.md),
the differential runs do not hold the runner's file count to the names
handed in;
[issue 453](../issues/0453-the-lean-gate-writes-every-generated-input-as-a-file-of-its-own.md),
the lean gate writes every generated input as a file of its own.

## The book

Lean is the one source of the grammar chapter's productions and of the
lexical chapter's. Each rule of the lexical chapter with productions
(`docs/spec/language/lexical-structure.md`) holds one region, between
the same markers under its identifier line, of one `text` block, each
production written `nonterminal ← …`, printed from `production`'s
values, each proved equal to the segmentation's relation for its rule
(decision 45; "The lexical model"); a `lex.` rule's region belongs to
the lexical chapter, every other to the grammar chapter. The grammar
chapter shows both forms,
generated from the model: the declarative grammar with its side
conditions as the normative text and the PEG beside it as the procedure
proved to recognize the same. Each rule of the grammar chapter with
productions holds one region, between `<!-- generated: <rule> -->` and
`<!-- end generated -->`, under the rule's identifier line, the two
carrying the rule's identifier, of two `text` blocks: the grammar, each
production written `nonterminal → …`, and the PEG, each written
`nonterminal ← …`, as Ford writes a parsing expression grammar
(decision 43). The executable `generate-grammar`
(`Differential/GenerateGrammar.lean`) prints every region:

- the grammar from `Derives` itself, read when the module is
  elaborated -- an elaborator walks the relation's constructors and
  takes each one's items, its dialect and its premises, so that what the
  book prints is what the relation states, and a constructor of another
  shape fails the build naming it -- one alternative a constructor, in
  the constructors' order, `x x*` written `x+`, each premise as its
  proved predicate (below), where it reads the tokens: one on the input
  or its first token before the alternative, one on the tokens after the
  first token after the alternative's first item, which must read
  exactly one token, one on the rest after it, and `membersCommitted`
  before each member of the instance side's repetition that is no
  nested class; a premise that fits none of these fails the build;
- the PEG from `grammarTable`, its labels, throws and predicates, and the
  nesting limit's levels as `level(x)` and `opensLevel(x)`;
- the predicates `messageBegins` and `operandBegins`, which the table
  writes once, by their names, both defined under `r[syntax.super]`, in
  the grammar's block with `→` and in the PEG's with `←`;
- the terminals by the book's names, the two splits of decision 28 as
  `closingAngle` and `expectedBar`, the end of input as `end`, a
  number's sign as the `-` joined to it (decision 2);
- a production the two dialects state alike once, one they state
  differently for each dialect, marked `compilationUnit (Newspeak3)`.

**Every premise's predicate is proved** (decision 43). A premise is a
Boolean function of the tokens (`Derivation.lean`); the expression the
book writes for it is its `PremisePredicate`
(`Grammar/Lookaheads.lean`), which proves two things of it: read as the
grammar reads it (`Reads` -- an optional part present or absent, a
repetition any number of times, any alternative, a nested predicate a
condition on what follows), it derives a beginning of the tokens
exactly where the function holds; and evaluated by the PEG's semantics
(`Evaluates`) in the book's table, it succeeds exactly where the
function holds. So the grammar's predicate and the PEG's written alike
ask the same, and the grammar's needs no PEG to be read. The generator
takes the expressions from a list of these predicates
(`premise_predicates%`), each under the name of the function its type
names, so that no expression can stand for another function's premise,
and a premise whose function has none, or is no bare constant, fails
the build. Two premises ask something else and are written through
another function's predicate, each paired with it by a value whose type
carries the theorem that justifies the pairing, from which the
generator reads it (`translated_premises%`), so that no hand-written
mapping remains and a wrong pairing fails to elaborate: `selectedDialect`
on a module's first token, a `DialectPremise`, is `&"NewspeakNext"` in
NewspeakNext and `!"NewspeakNext"` in Newspeak3 (`selectedDialect_iff`),
and `membersCommitted`, a `MemberPremise`, is
`!([accessModifier] "class" name)` before each lazy slot or method,
which holds of a member exactly where it holds of the tokens it is
derived from (`memberCommitted_iff`), and before no nested class, which
is always committed. `messageBegins`
reads `"||" (~ specialToken)* !(~ specialToken) operandBegins`: the
`!(~ specialToken)` changes nothing the PEG reads, whose repetition
takes every joined special token, and states, for the grammar's reading
of a repetition as any number of its parts, that it takes all of them.

Four `#guard`s hold the generator to the model as its module is
elaborated: every nonterminal stands under exactly one rule; every
named predicate is defined once; in each dialect each nonterminal has a
constructor, and those that hold in it number its alternatives from 0
without a gap, as many as the PEG's production has there; and every
constructor is printed, its premises placed, in each dialect. The
conditions on the derived tree -- the reserved words, the nesting
limit's depth, the class declaration's and the slot section's placement
(decision 39), the module class's access modifier, the number's radix --
are no constructor's premises, and the book's prose states them under
their rules. The generated blocks are checked in and the `lean` gate
checks them current, failing naming each region that differs, so that
`cargo xtask spec` and mdBook build the book without Lean; `cargo xtask
grammar-blocks` writes them, in both chapters
(`xtask/src/grammar_blocks.rs`). Both refuse, in either chapter, a
region that stands under another rule's identifier line and a code
block outside every region -- every block mdBook reads, fenced,
indented or inside a list item, a block quote, a definition or a
footnote, read by `pulldown-cmark` at exactly the version and with the
options mdBook 0.5.4 renders the book with, a dependency of xtask alone
(decided with the user on 2026-12-14) -- but the lexical chapter's
four tables, `spec-table reserved-words`, `spec-table
next-reserved-words`, `spec-table words-with-tokens` and `spec-table
special-characters`, which
`ns-syntax`'s tests read and hold to the lexer and the parser, and no
other name, so that no block of productions goes unchecked. This
closed issue 4. Each lexical rule lists the model's declarations that
state it, by their `-- spec:` lines, beside its tests.
The normative form departs from Bracha's, whose grammar is a PEG, and
the content does not, which the proof secures; that is an entry in the
appendix of differences (decision 9). The book stays mdBook; Verso,
Lean's documentation system, is not used -- its precompiled libraries
did not link on Windows when the specification's tooling was chosen,
and one book is enough (decision 24; [specification.md](specification.md),
decision 5).

## The project and its gate

The project lives in the repository, in `formal-model/`, its
toolchain pinned by `lean-toolchain` to a stable release, Lean
v4.36.0, its dependencies by `lake-manifest.json`, Batteries and
Plausible at the tags made for it, an upgrade a commit of its own. It
uses Lean's core, Batteries and Plausible; Mathlib is not used now, and a
later layer that needs it decides that then (decisions 10 and 11). Its
library `FormalModel` holds the model, and eight executables run it:
`check-axioms`, `lex-file`, `lexer-differential`, `generate-lexical`,
`syntax-round-trip`, `syntax-differential`, `generate-syntax` and
`generate-grammar` (`formal-model/README.md`, "The layout").

The group `cargo xtask gates lean` runs, in this order: `lake build`,
each module's peak private memory measured as it builds and held to
3 GB (below); `lake exe check-axioms` ("Trust"); the book's grammar
and lexical
blocks held to what `lake exe generate-grammar` prints ("The book"); the
compiled lexer, `lake exe lex-file`, over a comment nested 10,000 deep,
an identifier of one mebibyte, a mebibyte of signed numbers, `-1`
again and again, a NewspeakNext multi-line string of a mebibyte in
16,384 lines, a NewspeakNext string interpolated 10,000 deep and a
NewspeakNext multi-line string of 16,384 lines with an interpolation
on each, their pieces checked, and the differential run over the six,
every run refused after 60 seconds -- the proofs say nothing of
the stack or of time, and a lexer that recursed as deep as its input
would overflow the stack on one of them, a lexer or a projection
quadratic in its input take hours on one -- then a chain of 100,000
messages in a module of each dialect, every kind
the nesting limit counts at 128 and 129 levels deep, NewspeakNext's
braces and brackets among them, a NewspeakNext interpolation 10,000
deep, a mebibyte
each of four texts of splits and four number literals of a mebibyte of
digits, through `dump-syntax` and the grammar's
differential run, refused after 60 seconds too
(`xtask/src/long_inputs.rs`); the lexer's differential
run over the sources and the fixtures; the grammar's, over the sources
and its fixtures, then the round trip of every line of its dump and of
the analyzer's recorded line through the model's JSON; and the
generated texts and programs, compared with the model and then by the
plugin's `lexerComparisonTest`, which needs a JDK ("The differential
run"). On the development machine the group takes about seven minutes
where the model is built, six of them the generated
inputs, and about two minutes more where `lake build` builds it from a
clean library.

The group `cargo xtask gates lean-sources` is the same without the long
inputs and the generated texts and programs. Those are written from the
model and by xtask and read by the lexers, the parser, the dumps and the
model, so that a changed source or chapter of the book cannot change what
they answer; what it can change, the book's blocks and the differential
runs over the sources, the shorter group checks. The plugin's lexer over
the changed sources is the commit gate's, whose `lexerComparisonTest`
compares every directory of them but `corpus/reference`, which the
plugin's comparison reads in neither gate.

The memory check (`xtask/src/lean_memory.rs`) holds every module of
the model, the executables' roots among them, to 3 GB of private
resident memory, the user's decision of 2026-12-21: the CI's runner has
16 GB and Lake elaborates up to four modules at once, and a runner out
of memory ends the job with a shutdown signal and exit code 143, naming
no module, where the development machine passes the same build. Private
memory, because Lean maps every `.olean` it imports: the mapped files'
pages count in a resident figure -- `VmHWM` gave 466 MB on Linux for
`Dialect.lean`, whose private memory is 46 MB -- yet are shared between
the four `lean`s at once and reclaimable, and are not what takes the
runner down. While `lake build` runs, a sampler polls the process table
and keeps, for each `lean` process whose command line names a source
of the model, the largest private resident memory it saw: on Linux
`RssAnon` and `RssShmem` in `/proc/<pid>/status`, every 50
milliseconds; on Windows the private working set of the process
performance counters, read through CIM with the command lines by one
PowerShell that runs for the whole build, about every 150. A source
a command line names relative is read against the process's working
directory on Linux and names no module on Windows, whose sampler reads
none, so that a `lean` run by hand on a copy under `.temp/` is never
taken for the model's module; Lake names every source absolute. Neither
system keeps a peak of it, so a peak shorter than an interval can fall
between two samples, and the growth in a process's last interval is
missed; Lean's memory grows over a module and seldom falls, so the
largest sample lies within one interval's growth of the peak. The
peaks Windows keeps count the mapped files: the peak working set their
touched pages, the peak private commit, `PeakPageFileUsage`, every
copy-on-write view of an `.olean`, touched or not -- 3,891 MB for the
lexical model's examples, whose private working set peaked at 1,769
MB and whose `RssAnon` on Linux at 1,625 MB. The build is measured,
not repeated. Lake runs the `lean` of its own toolchain, and a wrapper
in its place needs a sysroot of its own, whose Lean Lake hashes into
every trace; Lean's `-M` refuses past a limit but names no figure; and
a child's peak read after it ends needs a platform call, which xtask,
forbidding `unsafe`, does not make. The modules Lake rebuilt are those
whose `.olean` changed; one the sampler did not see is measured again
alone, through `lake env lean`, and one still unmeasured fails the
check, as does every module over the budget, each named with its
figure. The gate prints every figure it took, the largest first, or
says that Lake rebuilt nothing. A module taken
unchanged from Lake's directory was measured by the build that wrote it:
Lake rebuilds a module whenever its source, an import or the toolchain
changed, so every module a pull request changes, and every module that
imports one, is measured by its run, whatever Lake directory the CI
restored.

What a module holds is kept within the budget by its proofs. A tactic
that computes a large proof leaves the partial proofs of every step in
the metavariable context, which the theorem's information trees keep
alive until the module ends, so that the module's memory grows with
every such theorem; `prove_apart` (`ProveApart.lean`) runs a tactic in
a metavariable context of its own without information trees and closes
the goal by the proof as an auxiliary theorem, the kernel checking the
same proof. The grammar's examples prove each search and each
inversion apart, the lexical model's examples each segmentation
(`Lexical/Examples.lean`), its generated-text steps each atom of a
group (`GenerateSteps.lean` and the four after it), and all of them
elaborate one theorem after another (`Elab.async` off), so that the
peaks of their largest theorems never add up. Writing a module's
`.olean` at its end takes memory as the module's proofs grow, about
half a gigabyte for 70 MB of `.olean`, so that a module whose proofs
are large is split where its theorems fall apart: the examples'
tactics and case analyses (`ExampleTactics.lean`), Newspeak3's texts
at the PEG points (`Examples.lean`) and at the splits and after
(`SplitExamples.lean`) and NewspeakNext's (`NextExamples.lean`), and
the catalogue's words, keywords, strings, whitespace and comments
(`GenerateSteps.lean`), its selectors and punctuation
(`GenerateOperatorSteps.lean`), its numbers
(`GenerateNumberSteps.lean`), NewspeakNext's numbers
(`GenerateNextNumberSteps.lean`) and each dialect's other own atoms
(`GenerateOwnSteps.lean`). The abstract syntax's totality declares a
lemma for each alternative (`AbstractTotal.lean`); and an evaluation
by the kernel over a list, which keeps what it computes until it ends,
takes the list a part at a time, each an evaluation of its own:
`separatorBetween_joins` (`GenerateProofs.lean`) the pairs of a
dialect's catalogue as Booleans, one group of first atoms at a time,
never as a decision over both memberships, and
`nodeResidue_empty_check` (`SiteCheck.lean`) a quarter of the
nonterminals at a time. Measured from a clean library on the development
machine on 2026-12-21 as peak working sets, which count the mapped
`.olean`s too and so lie above the check's private memory, no module
takes more than 1.9 GB, the largest `AbstractTotal.lean`, from 6.8 GB;
before, the grammar's examples took 15.3 GB in one module, the
generated-text steps 5.4 GB, `GenerateProofs.lean` 3.2 GB, the lexical
model's examples 2.5 GB and `SiteCheck.lean` 2.3 GB.

Locally it is required for a commit touching the model or what it is
held to -- `docs/spec/language/grammar.md` and
`docs/spec/language/lexical-structure.md`, the only chapters of the book
the group reads, `crates/ns-syntax`, the token dump, the
syntax dump, the runtime's reader of number literals and the
arithmetic it reads with (`crates/ns-runtime/src/number_literal.rs`,
`crates/ns-runtime/src/arbitrary_integer/`), whose values the syntax
dump writes, a source the differential runs compare, the plugin's
lexer, its comparison test or its Gradle build, or the code in
`xtask/` that defines the group -- as `analyzer` and `memory` are;
the `commit` group needs no Lean (decision 10). A commit that touches,
of these, only sources outside `formal-model/` or the two chapters runs
`lean-sources` instead. A CI job,
`.github/workflows/lean.yml`, runs `lean` on Linux at every pull request
touching those paths, any file under `xtask/`, the workflow or its list of
paths, and at every push to `master`, and `lean-sources` at a pull request
whose changed paths `.github/lean-paths.txt` shows to ask for no more
([README.md](README.md), "The gates in the CI"); its timeout is 65 minutes, three times the
21.5-minute run measured on the batch's pull request with a cold Lake
directory, rounded.

The model is about 50,500 lines of Lean: 13,950 in the lexical model's
16 modules, 34,500 in the grammar's 37 -- a fifth of them the alphabet,
the abstract syntax, the relation, its conditions, the PEG table and the
examples, the rest the interpreter, the reference parser's proofs, the
abstract syntax and its totality, the nearest binary64 number, the
premises' predicates and the generated programs -- 56 in the dialects'
module and 1,990 in the root and the executables. It declares 14,551
constants, 7,404 of them theorems, the equation lemmas and induction
principles Lean derives among them. On the development machine `lake
build` from a clean library takes two to two and a half minutes, 134
seconds on 2026-12-14, the length of the chain of imports from
`Characters.lean` through the lexical model's determinism and the
reference parser's proofs to `Composition.lean`, each module of which
waits for the one before; the longest modules off that chain, the
lexical model's generated-text steps (`GenerateSteps.lean` and the
four after it, about two and a half minutes in a chain of three
modules, each elaborated one theorem at a time), the
grammar's examples and the abstract syntax's totality
(`AbstractTotal.lean`, about 55 seconds, most of it the alternatives'
lemmas), finish while it runs or after it. A change to one proof module rebuilds it and what
imports it in seconds, but for `AbstractTotal.lean`, and `check-axioms`
takes seconds, reading the library's environment and compiling none of
its modules to native code. A proof by induction over every alternative
of the relation is one induction over its mutual recursor
(`Derives.consumes`, `DerivesItems.profile`), a proof about the
interpreter one induction over the principle Lean derives for its eight
functions (`interpreter_weighed`, `interpreter_sound`,
`interpreterMemo_agrees`), and the arms of a case analysis that end
alike share one body, or one tactic closes them all.


## Prior art

- CakeML: a verified parser answering a parse tree, a verified
  translation to the abstract syntax, soundness and completeness against
  a declarative grammar.
- Ford, "Parsing Expression Grammars" (POPL 2004): admissibility and
  termination; Koprowski and Binsztok's TRX (Coq) and Blaudeau and
  Shankar's verified packrat parser (PVS); Mascarenhas, Medeiros and
  Ierusalimschy, "On the relation between context-free grammars and
  parsing expression grammars" (2014).
- Jourdan, Pottier and Leroy's validated LR(1) parser (CompCert);
  Vermillion and CoStar, verified LL parsers.
- Ausaf, Dyckhoff and Urban, POSIX lexing (ITP 2016); Verbatim++
  (CPP 2022).
- AWS Cedar: Lean model, Rust implementation, differential random
  testing.
- ECMA-262's "but not" and early errors; the JLS's splitting of `>>`
  (§3.2); Rust's `Spacing::Joint`.
- JSCert, KJS, λJS and λπ: mechanized semantics of dynamically typed
  languages, the later layers' precedents.

Open: [issue
423](../issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md),
not every grammar production is proved reachable and productive; [issue
424](../issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md),
the printer's round trip is proved by no formal model; [issue
425](../issues/0425-the-static-semantics-are-checked-by-no-formal-model.md),
the static semantics are checked by no formal model; [issue
426](../issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md),
the dynamic semantics have no executable reference interpreter; [issue
427](../issues/0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md),
the runtime's algorithms are proved by no formal model; [issue
428](../issues/0428-no-checker-of-the-optional-types-is-proved-sound.md),
no checker of the optional types is proved sound.
