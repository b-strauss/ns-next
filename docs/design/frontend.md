# Frontend — lexer, parser, AST

> **Status:** built.
> **Code:** `crates/ns-syntax/` — lexer, tokens, AST (`ast.rs`, lossless
> except for layout), recursive-descent and Pratt parser, `Span`,
> diagnostics, each naming the rule of the book that refuses its text
> (`Diagnostic::rule`); the dialect a language id selects (`ast::Dialect`);
> types by the canonical type grammar (`parser/types.rs`); the comment
> attachment (`attach.rs`, held to the test-only
> reference in `attach/reference.rs`) and the comparison
> without positions (`positions.rs`); for an editor, `parse_for_editor`
> (`lib.rs`), the bracket-repair pass (`parser/repair.rs`) and the
> parser's local repair inside its placements (`parser/mod.rs`,
> `parser/declaration.rs`), the AST's `Delimiters`, and `Send`'s link-by-link
> drop, clone, equality, `Debug` and `receiver_chain` (`ast.rs`); for code
> compiled outside any module -- the debugger's evaluated expression --
> `parse_code_body` (`lib.rs`), a code body that is the whole input; the
> recovery's tests in `tests/recovery.rs`, the attachment's in
> `tests/attachment.rs`. The
> printer that writes a module back as source is
> [formatting.md](formatting.md)'s.

Turns source bytes into a `Module` AST with source spans, and reports lexer and
parser diagnostics; for an editor, it answers a recovered module for any
source ("Recovery"). It has no dependency on `ns-runtime`. Runtime work
changes neither its lexer nor its grammar; what it may add is an entry into
the existing parser for source compiled outside a module, as
`parse_code_body` is for the debugger's evaluated expression.

## What a source file looks like

```
class Name usingPlatform: platform = SuperclassClause (
  /// optional class comment
  |
    private Foo = platform collections Foo.
    bar ::= 0.
  |
  initExpr1.
  initExpr2.
) (
  public method = (
    ^expr.
  )
) : (
  public classSideMethod = (
    ...
  )
)
```

A comment is `(* ... *)` or a block of `///` lines (see "Comments"); the
repository's own sources use `///`. The layout is the formatter's
([formatting.md](formatting.md)).

Three bracketed sections in order: the class body (slots and initializer
expressions), the instance side, and — after `) : (` — the class side.

## The module header

A module may open with §8.1's language id (`Newspeak3`) and its class category
(`'App'`), in that order, and may leave out either or both. The specification
requires the language id; ns-next does not, which the specification of ns-next
adopts as its rule `r[syntax.language-id]`. The id names the dialect the
compilation unit is written in, as §8.1 says it identifies its language:
`Newspeak3`, or no id, selects Newspeak3, and `NewspeakNext` selects
NewspeakNext (`ast::Dialect`, `Module::dialect`, decided by
`Dialect::of_language_id`). Any other id is refused, under
`r[syntax.language-id.unknown]`, a condition on the derived tree:
`parse_module` reads the id first and refuses it afterwards, and the editor's
recovered module of such a source is read as Newspeak3. The dialect itself has
one owner, the lexer (below): `parse_module` checks the id and leaves the
dialect as its caller handed it. The two dialects derive the same trees but
where a production of NewspeakNext's own says otherwise, exactly where a
`syntax.next.*` rule of the book says so (`r[syntax.dialect]`), each such
production named below, and the editor's recovery is one for both, at each
dialect's own brackets ("Recovery"):
the parser carries the dialect as one field, set by `parse` and
`parse_for_editor` to the dialect the lexer read the module in, or for a code
body standing alone by `parse_code_body`'s caller -- the debugger's evaluation
passes the dialect of the module text its frame's metadata is compiled again
from (`DeclarationChain::dialect`). What it branches on is the dialect's
brackets (`Dialect::brackets`): a class body's three groups and a method's
body in braces with no `=` before it, a closure in braces and a tuple in
brackets in NewspeakNext, Newspeak3's parentheses, brackets and braces
otherwise (`r[syntax.next.class-body]`, `r[syntax.next.method]`,
`r[syntax.next.block]`, `r[syntax.next.tuple]`), and a refusal at one of those
brackets names NewspeakNext's rule (`Dialect::bracket_rule`); a `[` after a
name or a selector opens type arguments in both
(`r[syntax.next.type-arguments]`). Beside the brackets, NewspeakNext's
class header has no `=`, its superclass clause follows `extends` and
each mixin application `with`, and `with` ends the clause's message
wherever a unary message would stand outside the parentheses and
closures its arguments open (`Parser::at_mixin_word`;
`r[syntax.next.class-declaration]`,
`r[syntax.next.inheritance-clause]`, `r[syntax.next.mixin-application]`).
NewspeakNext's contextual words are names but where the token after
them decides otherwise (`r[syntax.next.unreserved-word]`): `extends`
before a `{` is the factory's unary pattern and `with` before a `{` a
clause's unary message, and `object` before a `{` or `extends`, where a
primary stands, begins an object literal, refused as a gap where it
begins and then read whole for the editor -- `object`, its clauses and
its class body, `ExpressionKind::ObjectLiteral` -- so that `parse`
names the gap first, as the model's primary does
(`Parser::at_object_literal`, `parse_object_literal`;
`r[syntax.next.object-literal]`). An interpolated string is a primary
of NewspeakNext's, `ExpressionKind::Interpolation`: its head, each
expression and the middle or tail after it, the texts valued by
`literal_values::interpolation_values` as the model values them
(`parse_interpolation`; `r[syntax.next.interpolation]`), opening one
level as every primary does. A superclass clause or mixin application
may name its receiver as an expression in parentheses before the name,
`SuperclassReceiver::Parenthesized`, whose `(` opens no level
(`parse_parenthesized_receiver`;
`r[syntax.next.inheritance-clause.parenthesized]`). An interpolated
string lowers to the sends of `r[semantics.interpolation]`
([compiler.md](compiler.md), "Interpolation"), and a parenthesized
receiver to the unary send of the clause's name to the expression, part
of the clause's body (`r[semantics.superclass.parenthesized-receiver]`;
[object-model.md](object-model.md), "The nested-class accessor").
NewspeakNext's types write a block type
in braces and a tuple type in brackets, a bound after `satisfies` --
the word only after a type parameter's or a where clause entry's name
(`Parser::at_bound_word`) -- and split no closing `>`
(`Dialect::splits_closing_angle`), so that a type touching the binary
selector after it is refused and nested patterns close with `> >`
(`r[syntax.next.type]`, `r[syntax.next.type-parameters]`,
`r[syntax.next.where-clause]`, `r[syntax.next.closing-angle]`). Nor
does NewspeakNext split a `||` (`Dialect::splits_double_bar`): a
delimiter `|` is the token `|` alone and a simultaneous section's the
token `||`, the token at a section's start deciding its form with no
second reading tried, and a `||` or a `|` where the other is expected
refused, named as written (`Parser::expect_bar`,
`Parser::expect_double_bar`; `r[syntax.next.vertical-bar]`,
`r[syntax.next.slot-section]`). A NewspeakNext method begins with
the contextual word `method` after its access modifier, a member
without it no member, and the word a name everywhere else
(`Parser::eat_method_word`; `r[syntax.next.method]`). A return is the
word `return` and an expression (`Parser::at_return`;
`r[syntax.next.return]`), and `return` is reserved as a name alone
(`r[lex.next.reserved-words]`, `reserved_words`): no primary, slot,
temporary, parameter or class is named so, no binary operator takes it
as its operand (`Parser::at_binary_message`), and a generic keyword
sent with no receiver before it never names it
(`Parser::at_implicit_keyword_message`), so that `return[T]: x` begins
a return, while after a receiver it is a selector -- `e return`,
`self return[T]: x` -- and `return:` a keyword; the other reserved
words name such a send as in Newspeak3. A return type is the arrow
`->` and a type, after a method's or a factory's pattern
(`Parser::take_return_type`; `r[syntax.next.return-type]`), and the
lexer refuses a `^` outside strings and comments
(`r[lex.next.caret-refused]`). Where
the reference parser's optional parts give way to a closer's label --
a block type's parameter type and result type, a tuple type's first
element, a pattern keyword's value -- `parser/types.rs` and the
pattern's parser read them only where they may begin
(`type_begins_at`, `pattern_value_may_begin`), so that the refusal
names the closer's rule as the model's does.
The printer writes a module in its
dialect's brackets, so that a NewspeakNext module formats as NewspeakNext. The
lexer decides the same dialect before the module's first token, from the
characters alone (`lexer::dialect_of`, `r[lex.next.dialect]`): the first token
after whitespace and comments, the identifier `NewspeakNext`, selects
NewspeakNext, anything else Newspeak3, so that a lexical rule of NewspeakNext's
own can hold from the first token on. That decision is the module's dialect
(`Parser::in_dialect`): on a source the lexer accepts the language id is the
first token and the two agree, and on one it refuses -- a refused character,
which leaves no token, before the id -- the id is checked and the lexer's
decision stands, so that the tokens and the productions are always one
dialect's. `Lexer::new` takes the dialect -- `dialect_of`'s for a whole source,
the module's for a fragment of one, as the hints' edits, the debugger's call
names and the parser's split of a closing `>` lex -- and the lexer branches on
it for NewspeakNext's own lexical structure -- its numbers and bars, its strings
with their escapes and interpolations, its raw and multi-line strings and its
quoted symbols, the `lex.next.*` rules (`r[lex.next.number.separator]`,
`r[lex.next.number.prefix]`, `r[lex.next.binary-selector]`,
`r[lex.next.string]`) -- so that a split's rest is read as the
module's own tokens are; `crates/ns-syntax/tests/dialects.rs`
holds the lexer's decision to the parser's over every golden. The printer
writes the id as the source wrote it. The category is the canonical IDE's
grouping of modules, which the specification itself calls a temporary
expedient, and nothing here reads it. The modules the repository writes -- the
core library, the benchmarks, the tests' inline modules -- leave both out, but
for the goldens that pin a header; the corpus keeps its headers, every one
`Newspeak3`.

Making the id optional makes the start of a module ambiguous, because `class`
and the access modifiers are unreserved words (§4.1) and so names. A leading
identifier is always the id. A leading `class`, `public`, `protected` or
`private` is the id exactly when a `toplevelClass` follows it -- a category,
or `class` and a name, an access modifier before them included -- and opens
the declaration otherwise: `class class = () ()` is the class named `class`,
while `class class Root = () ()` and `public class Root = () ()` read `class`
and `public` as their ids, which no dialect answers, and are refused
(`r[syntax.language-id]`, `r[syntax.language-id.unknown]`).

## Grammar

**The syntax is `newspeak-spec.pdf`'s grammar, strictly** (decided with the
user on 2026-09-27): every production of §4.2 to §8.1 is accepted as written,
and what it does not derive is refused. The canonical combinator grammar,
`NewspeakGrammar.ns`, vendored into `corpus/reference/`, is the reference
for what the specification leaves open or gets wrong, and nothing more.
`parser::declaration`'s `specification_tests` pin one rule each, with the
forms it accepts and those it refuses; the goldens named `spec_4_2_*`,
`spec_5_*`, `spec_6_*` and `spec_8_1_*` run the accepted ones.

**How the grammar is read** (`r[syntax.peg]`). §4.2 calls Bracha's
grammar "a PEG (Parser Expression Grammar) with no distinction between
scanning and parsing", and the specification writes `classDeclaration`
as two spelled-out alternatives precisely because an optional part,
once matched, is never retried as absent. The book states the grammar
twice over the lexer's tokens, not over characters: as a declarative
grammar, its productions written `→` and every point where Bracha's
PEG's order, a predicate or a greedy part decides what a module is
stated as a condition, which is the normative text, and as the PEG
that reads it, written `←`, proved in the formal model to accept the
same modules with the same trees (`formal-model.md`, "The book"). The
parser is that PEG. Tokens are what a reader sees, and reading characters would
make spacing matter where nobody means it to; the one place that shows is
a difference from Bracha the specification's appendix lists ("Words that
are not reserved"). Where a rule is
ambiguous between a token and a production, the parser tries the production in
full and restores the cursor when it fails (`Parser::checkpoint`/`restore`),
as `at_lazy_slot`, `at_binary_equals_factory` and `parse_slot_declarations` do.

**Where the specification contradicts itself or cannot be meant literally**,
its own prose decides, and otherwise the canonical grammar:

- `expression → [setterKeyword] sendExpression` allows one setter keyword,
  but §5.4.3's rationale is "to enable chaining of setter sends, e.g.,
  `w::x::y`", and the canonical grammar has `setterKeyword star`: a chain is
  accepted.
- `slotDecls → seqSlotDecls | simSlotDecls` tries the sequential clause
  first, which read over characters matches every `||` as an empty clause and
  leaves the simultaneous one unreachable, though §6.3.2 defines it. The
  canonical grammar tries `simSlotDecls` first; so does the parser, falling
  back to the sequential clause when no simultaneous one matches
  (`[:x | || x + 1]`, an empty one): the book's labeled choice
  (`r[syntax.peg]`), whose refusal where both fail would be the
  simultaneous reading's label -- the sequential one derives an empty
  section from any two bars. The reading a section takes is kept
  by where it starts (`Parser::slot_section_readings`), as a class
  header's is, so that a nest of sections whose simultaneous reading fails
  is not read both ways afresh at every level. NewspeakNext needs no
  fallback: its `||` opens a simultaneous section and its `|` a
  sequential one (`r[syntax.next.slot-section]`).
- `comma → ""` and the quoting inside `specialCharacter`, `twoDblQuotes` and
  `wildcardPattern` are transcription damage; the lexer reads them as a comma,
  a backslash, a doubled quote and an underscore.

The productions, and what the parser does with each:

- `compilationUnit → languageId toplevelClass`, `toplevelClass →
  classCategory classDeclaration`, `classCategory → [string]` (§8.1,
  `r[syntax.compilation-unit]`): the language id is optional too, selects
  the dialect and is refused when unknown ("The module header"), and the
  module's class derives an access modifier, as every `classDecl →
  accessModifier opt , …` does, which is refused after as a condition on the
  tree (`r[syntax.module-class-access]`): only a nested class takes one.
- `classDeclaration` (§6, `r[syntax.class-declaration]`): `class`, a name,
  an optional `typeParameterDecl` (`<[K, V]>`, kept and ignored, "What is
  kept but ignored, and what a reprint drops"), then the factory's
  `messagePattern` and `=`, or `=` alone -- tried in that order, the
  first over the whole declaration, its class body included, and kept
  wherever it matches, so `class Pair = other = Object new () ()` has the
  binary factory `=`, `class A = p = S foo bar () ()` and `class A = p =
  (S) foo () ()` the superclass `p` sent `=`, and `class A = p = (S) ()
  ()` is refused, its first reading ending before the last `()`
  (`formal-model.md`, decision 25). Only an `=` and a name after the
  class's name begin both readings: `Parser::parse_class_read_both_ways`
  checks first how the reading with a factory fares up to its body
  (`Parser::factory_reading_head`) -- where it fails there without a
  label, `class C = Object new ( … ) ( … )`, the other reading is read
  once --, then parses that reading speculatively, under a checkpoint
  whose restore undoes every token split, and the other where it fails
  -- fails to derive: a reserved word's refusal does not count (below,
  "The six reserved words") --; where both fail, the first's diagnostics
  are reported, the book's labeled choice (`r[syntax.peg]`; decision
  36). A failure without a label -- no form of a message pattern begins,
  a binary pattern's parameter is missing -- is recorded as such
  (`Parser::plain_failures`), so that a choice reads past it to its next
  alternative where a thrown label would end it. The reading each
  declaration takes is kept by the offset of its `=`, the innermost
  recovery bound and the depth (`Parser::class_readings`), so a nest of
  such declarations that each fail is not read both ways again at every
  level above it, which took work exponential in its depth.
- `inheritanceClause → [inheritancePrefix] unarySelector [message]` (§6.1,
  `r[syntax.inheritance-clause]`): a prefix (`outer N`, `self` or `super`),
  the receiver, and at most one message -- unary, binary or keyword, whose
  arguments may be any binary or unary expressions. `Object new foo` is
  refused, and so is a `<-:` before the message, which a message clause
  does not have (formal-model.md, decision 42); a mixin application's
  clause reads the same.
- §6.2's mixin application (`r[syntax.mixin-application]`) follows an
  explicit superclass clause: `mixinAppSuffix → (mixinOperator
  inheritanceClause)+ (dot | classBody)`, so `class C = S ms <: M1 m1 <: M2
  m2 ( … )`, or the same ending in `.` with no body at all. `mixinOperator`
  is `<:`, one lexer token; each clause is parsed by the superclass clause's
  own `parse_superclass_clause` and kept,
  in written order, in `ClassDeclaration::mixin_applications`. What the
  runtime builds from it is [object-model.md](object-model.md), "Mixin
  application". In a class's bracketed type parameters and a `where { … }`
  clause's entry `<:` is the bound operator (`class List[E <: Bound]`),
  and nowhere inside `<…>` (`r[syntax.type-parameters]`,
  `r[syntax.where-clause]`).
- `classBody → classHeader sideDecl [classSideDecl]` (§6.3,
  `r[syntax.class-body]`): the instance side is required, however empty --
  `class C = () ()` -- and the class side optional
  (`r[syntax.instance-side]`, `r[syntax.class-side]`). `classHeader → lparen
  [classComment] [slotDecls] initExprs rparen` (`r[syntax.class-header]`),
  `initExprs → [expression (dot expression)* [dot]]`: initializer
  expressions separated by single dots. `sideDecl → lparen (nestedClassDecl |
  lazySlotDecl | methodDecl)* rparen` and `classSideDecl → colon lparen
  methodDecl* rparen` have no separator: a dot between members is refused.
- `slotDecls → '|' slotDef* '|'` (sequential) or `'|' '|' slotDef* '|' '|'`
  (simultaneous), in a class header and as a code body's temporaries alike
  (`r[syntax.slot-section]`), over the token `|`: a `||` where a bar is
  expected is two (`r[syntax.vertical-bar]`), so `| |` delimits a
  simultaneous section as `||` does and `[:x || t | t]` ends the
  parameters and opens the temporaries, in Newspeak3; NewspeakNext reads
  `||` as one token there (`r[syntax.next.vertical-bar]`), its
  simultaneous section's delimiter, which the attachment and the printer
  count as one. `Parser::take_bar` splits the
  `||` in the parser's tokens, logged for `Parser::restore`, as
  `Parser::take_closing_angle` splits a closing `>` ("Splitting a
  token"); a simultaneous
  section's `Delimiters` span both bars of each side, whatever stands
  between them, and the attachment counts each bar as the own token the
  printer writes. A simultaneous clause's declarations carry
  `simultaneous`, which the resolver and the compiler act on
  ([object-model.md](object-model.md), "Simultaneous slots").
  `slotDef → [accessModifier] slotDecl [((= | ::=) expression dot) | dot]`
  (`r[syntax.slot-definition]`): `=` is an immutable slot, `::=` a mutable
  one, and neither an uninitialized mutable one; the dot is mandatory after
  an initializer. A lazy slot (`lazy m ::= e.`, §6.3.3,
  `r[syntax.lazy-slot]`) parses into a `SlotDeclaration` whose `lazy` is
  set; its dot is mandatory too. The runtime initializes it on first read
  (`docs/design/core-library.md`, "Lazy slots first").
- `methodDecl → [accessModifier] messagePattern equalSign lparen codeBody
  rparen` (§6.3.4, `r[syntax.method]`), with `messagePattern`
  (`r[syntax.message-pattern]`) a unary selector, any binary selector and a
  parameter (`||`, `=`, `<` and `->` included), or keywords and parameters
  -- keywords only, never a setter keyword.
- `codeBody → [temporaries] statements` (§5.1.8, `r[syntax.code-body]`),
  `statements → returnStatement | statementSequence | empty`,
  `statementSequence → expression [dot statements]`, `returnStatement → hat
  expression [dot]` (§7.2, `r[syntax.statements]`): statements separated by
  single dots, a trailing one allowed, nothing after a return, and no dot
  that ends no statement.
- `block → lbracket [blockParameters] codeBody rbracket`,
  `blockParameters → (colon slotDecl)+ vbar` (§5.1.8, `r[syntax.block]`).
- Expressions, §5.4.3 and §5.4.4: `expression → setterKeyword*
  sendExpression` (`r[syntax.expression]`; a setter keyword stands at an
  expression's head and nowhere else), `sendExpression → implicitKeywordSend
  | cascadedMessageExpression`, `cascadedMessageExpression → primary
  [msgCascade]`, `msgCascade → nonEmptyMessages cascadeMsg*`
  (`r[syntax.cascade]`): a cascade follows a primary and at least one
  message to it, never an implicit-receiver keyword send and never a
  parenthesized send alone, and each `;` part is a unary, binary or keyword
  message. Unary binds tighter than binary, binary than keyword
  (`r[syntax.precedence]`), and `=`, `<`, `>`, `|` and `||` are binary
  selectors wherever a message can stand (`r[syntax.binary-operator]`),
  since §4.2's `specialCharacter` includes them. Like the PEG's
  `binaryMsg*`, a selector with no operand after it is not taken, so a slot
  section's closing `|` stays one.
- `primary → unarySelector | literal | block | parenthesizedExpression`, and
  `literal → pattern | number | symbol | characterConstant | string | tuple`
  (§5.1, `r[syntax.primary]`, `r[syntax.literal]`): the character constant
  is a one-character string ("Lexer"), and `tuple → lcurly [expression (dot
  expression)* [dot]] rcurly` (`r[syntax.tuple]`) is the array literal.
  Smalltalk's literal array `#( ... )` is not Newspeak and the lexer refuses
  it by name (`r[lex.literal-array-refused]`).
- `pattern → "<" patternLiteral ">"` (§5.1.9, `r[syntax.pattern]`): `_`, a
  number, symbol, string or tuple, or keywords each with an optional value
  -- `_`, a literal, `?name` or a nested pattern (`<x: <y: 1>>`, whose
  closing `>>` the parser splits in Newspeak3, `r[syntax.closing-angle]`;
  NewspeakNext writes `<x: <y: 1> >`). Parsed
  into its structure ("AST"); evaluating it signals the gap
  `r[semantics.gap.pattern]` ("What is kept but ignored, and what a reprint
  drops").
- `super` is followed by a message (§5.10, `r[syntax.super]`) and `outer` by
  a class's name (§5.9, `r[syntax.outer.send]`), both at the parser.
  `outer N` with no message after it is the enclosing object
  (`r[syntax.outer.alone]`; [dispatch.md](dispatch.md), "Shapes the resolver
  must recognize"). A bare `super`, which the parser accepted and the
  runtime raised on only when it ran, is a syntax error.
- comments are `(* ... *)` and nest (`r[lex.comment.block]`);
  `(* :literalmessage: ... *)` and `(*:id: ... *)` metadata comments are
  comments (`r[lex.comment.metadata]`).
- `///` starts a line comment (`r[lex.comment.line]`) to the end of its line
  wherever it stands outside a string or a comment, ending a binary selector
  before it — ns-next's deviation from §4.2's `binSel` (see "Comments").

### Splitting a token

The parser splits a token where the grammar reads it as several, at
three places: a binary selector that begins with `>` where a `>`
closes a type or a pattern, in Newspeak3 alone
(`Parser::take_closing_angle`, `r[syntax.closing-angle]`,
`r[syntax.next.closing-angle]`), a `||` where a `|` is expected, in
Newspeak3 alone (`Parser::take_bar`, `r[syntax.vertical-bar]`,
`r[syntax.next.vertical-bar]`), and a negative number
where a binary message stands (`Parser::split_negative_number`,
`r[lex.number.sign]`). Each goes through `Parser::split_current`: the
token at the cursor becomes its first piece and the rest follow it as
tokens of their own, so that every index past the split names the
token the parse reads next, as it would after the lexer had read the
pieces apart. The split is logged, and `Parser::restore` undoes every
split made since its checkpoint, newest first, each at the index it was
made at; `Parser::into_parts` hands the tokens as the parse ended with
them to the comments' attachment, which counts the pieces as the
printer writes them.

The tokens are a gap buffer (`parser/tokens.rs`, `Tokens`): those
before the gap in one vector, those after it in another, last first.
A split moves the gap to the cursor, then inserts at it; an undone
split moves it to where the split was made and removes the pieces
there. Every split is made at the cursor, so the gap travels only as
far as the cursor went since the last split -- forward over tokens the
parse read, back over what a restore gave up -- work the parse already
paid for, and a split itself costs its pieces. Indexing reads either
vector, so every index means what it would in one vector and the parser
reads, scans and writes the tokens as it would one. A single vector
spliced at each split shifted every token after it, which made the
parser quadratic in the splits: a release build took 4.7 s over 80,000
statements of `<x: <y: 1>>.`, 23 s over 80,000 methods of `foo: x
<Integer>= ( )` and 9.5 s over a mebibyte of `x -1.`, where it now
takes 84, 108 and 112 ms. A test holds the gap's moves to a bound per
token without timing them
(`parser::tests::splits_move_tokens_in_proportion_to_the_source`), and
the `lean` gate's long inputs hold a mebibyte of each kind of split to
its time limit (`xtask/src/long_inputs.rs`).

## Lexer

Hand-written, single pass. It handles nested `(* *)` comments and `///` line
comments, literal-message
comments, both kinds of string literal, string escapes and radix numbers.
Comment text is most of some sources' bytes, so the lexer crosses it eight
bytes at a time to the next byte that can end it -- a line break, or a `(`
or `*` in a block (`comment::first_of_either`) -- and a run of whitespace
in one count. Measured 2026-10-17 under mimalloc (one build a side with
the alignment pin, three runs each, every corpus module timed on its
own as `bench-parse --per-file` times one, "Benchmarks"), that took
lexing `Kernel.ns` from 0.30 to 0.18 ms and the corpus from 8.2 to 7.9 ms.

**A string literal is `'...'` or `"..."`** (§5.1.5,
`r[lex.string.single-quoted]`), and there are no character literals (decided
with the user on 2026-09-25; the specification's
`r[lex.string.double-quoted]` and `r[lex.string.one-character]`): §5.1.4
announces "doing away with character literals, and having people use string
literals instead", so `"a"` is a one-character string and the `Character`
class is gone. A double-quoted string ends at the next `"`
(`lex_double_quoted_string`), but for the one-character form `"""`, the
string holding a quote. That is how the corpus writes it, in
seven modules (`corpus/modules/NewspeakGrammar.ns`, `(char: """)`), which the
old character lexer read as one character whatever it was; §5.1.4's own
doubling, `""""`, would have lexed those as an unterminated string, and
`""""` appears in the corpus only inside comments.

**A string literal is not normalized to NFC**, a rule of the specification
of ns-next, `r[semantics.literal.string]`, which its appendix lists as a
difference from §5.1.5, whose literal is "the encoding of the string in
Unicode normal form C": the lexer keeps the code points the source text
holds, so a decomposed `é` stays two code points and differs from a
precomposed one. No language normalizes its literals, normalizing only
literals leaves every string built at run time as it was, and the tables
cost about 127 KB (`unicode-normalization`, measured 2026-11-24; decided
with the user that day, [specification.md](specification.md), "The second
batch's deviations", decision 2). The string representation
([object-model.md](object-model.md), "The object layout") stores
whatever code points it is given and does not depend on it.

**Numbers, selectors and symbols follow §4.2's lexical grammar.**

- *Negative numbers* (`r[lex.number.sign]`). `decimalNum → ["-"] digits ...`
  has a sign, and
  `binSel → (specialCharacter | "-") specialCharacter*` makes `-` a binary
  selector: which one a `-` before a digit is depends on where it stands,
  which only the parser knows. The lexer always reads `-` against a digit as a
  negative number, and the parser splits it into `-` and the number where the
  grammar has a binary message (`Parser::split_negative_number`,
  "Splitting a token"): `3 -4`, `3-4` and `x -1` subtract, `foo: -4` and
  `{-4}` hold a negative number, `3 - -4` is seven. An earlier rule decided
  by the whitespace before the `-` instead, and read the corpus's `sd start
  -1` as a dangling literal.
- *Binary selectors.* `-` starts a selector and continues none, since it is
  not a `specialCharacter`: `+-4` is `+` and a negative four, `->` one
  selector. §5.6's asynchronous send token `<-:` is one token of its own,
  `EventualSendOperator`; `<:` is §6.2's `MixinOperator`. Two `|` are the
  token `||` outside a symbol, which the parser takes as a binary selector
  or, where a `|` is expected, as two bars by where it stands
  (`r[syntax.vertical-bar]`); after a
  `#` they begin the symbol's selector, `#||` and `#||>` (decided with the
  user on 2026-12-10, `r[lex.binary-selector]`). A selector that begins
  with `||` and goes on, `|||` or `||>`, is one selector, as §4.2's greedy
  `binSel` reads it: the lexer keeps `||` and the rest apart, and wherever
  the parser expects a binary selector it reads the `||` and every token
  of special characters alone touching the one before it as one selector
  (`Parser::binary_selector_end`, `Parser::take_binary_selector`; decided
  with the user on 2026-12-10, `r[syntax.double-bar-selector]`). It only
  reads the tokens, never joins them in the token vector, so nothing is
  logged for `Parser::restore`, and a slot section reads its `||` as the
  lexer left it, split into its two bars.
- *Radix numbers* (`r[lex.number.radix]`). The parser refuses a radix outside 2 to 36 and digits
  not below it (`2r12`, `37r1`), as the canonical parser does while it
  parses. A fraction or an exponent makes any number non-integral, a radix one
  included: `16r1.8` is 1.5 and `2r1e3` is 1000, its digits in its radix
  times ten to its exponent -- the canonical parser's reading, since the
  section gives an exponent no base
  (`goldens/language/syntax/spec_5_1_1_a_radix_number_may_have_a_fraction_and_an_exponent`).
- *Symbols* (`r[lex.symbol]`). `sym → str | kws | binSel | id`, `kws → kw+`.
- *No literal arrays* (`r[lex.literal-array-refused]`). `#( ... )` is refused
  by name: neither the specification nor the canonical grammar has Smalltalk's literal
  array, and the tuple is §5.1.7's array literal (decided with the user on
  2026-09-27). Its image literal tag, 7, is retired
  ([image-format.md](image-format.md)).

### Comments

Comments are trivia in both their forms. The lexer skips them with the
whitespace, so no token stands for one and the parser never sees one.

- **`(* ... *)`** is §4.2's comment. It nests, and an unterminated one runs
  to the end of the source, beside its diagnostic.
- **`///`** starts ns-next's line comment, to the end of its line
  (`r[lex.comment.line]`); `////` is a comment too. A binary
  selector ends before `///` (`starts_line_comment`,
  `continues_binary_selector`): `a +/// x` is `a +` followed by a comment,
  `#+/// x` the symbol `#+`, and `#/// x` a `#` with nothing after it,
  which the lexer reports as it reports any `#` naming no symbol. `//` is
  still a binary selector. This deviates from §4.2, whose `binSel →
  (specialCharacter | "-") specialCharacter*` admits `///`, `+///`,
  `<///>` and every other run containing `///`; a comment wherever it
  stands is what a reader expects, and a selector containing `///`, which
  can now be neither declared nor sent, is the price, accepted; the
  specification of ns-next adopts it as its rule `r[lex.comment.line]`
  (`docs/spec/`, its appendix "Differences from Bracha's Newspeak").
- **The two forms do not see each other.** Inside `(* ... *)`, `///` is
  text; inside a `///` comment, `(*` opens nothing. Inside `'...'` and
  `"..."` both are characters.

`Lexer::run_keeping_comments` also answers the comments, for an editor
(`parse_for_editor`, "Recovery"), each a `Comment`: its `kind`
(`CommentKind::Block` or `CommentKind::Line`) and its `span`. A `(* ... *)`
is one comment from its outer `(*` to its outer `*)`, so a nested comment is
inside its enclosing one's span. Consecutive `///` lines are one comment, a
block, from the first line's `///` up to the last line's line break, its
trailing whitespace included (`skip_line_comment`,
`continues_line_block`): two `///` comments are one block when each is the
first thing on its line and only whitespace with exactly one line break
lies between them. A blank line or code starts a new
block, and so does a `///` after code on its line: that one is a remark on
its line, so it neither joins the block above nor takes the next line in. A
`(* ... *)` is always a comment of its own. A reader thereby gets one
comment, with one text, per block — one fold, one class comment. `run`, and with it `lex`, drops the list; the
token stream is the same either way.

`Comment::text` answers a comment's content without its markers, its lines
joined with `\n` whatever the source's line endings, for a reader that shows
a comment rather than the source. A `Line` block loses each line's
indentation, its `///` and one following space, and its trailing
whitespace. A `Block` loses `(*` and `*)` (an unterminated one keeps
everything after its `(*`); its first line is trimmed, the following lines
lose the indentation they share and their trailing whitespace, and leading
and trailing blank lines are dropped. It renders nothing (no Markdown);
that is the reader's business.

`parse` and `parse_for_editor` attach every comment to the node of the
syntax tree it belongs to (`attach.rs`, whose module documentation states
the rule and, for each node, which tokens are its own). Each commentable
node -- the module, a class, a class side, a slot, a method, a code body,
a statement, an expression, a message, a block, a superclass clause, a
type expression, a pattern --
keeps its `comments`, each an `AttachedComment`: its form, its lines
(a `///` block's text after each `///`; a `(* ... *)`'s lines as written),
the column its `(*` stood at, its `Anchor` and its `Placement` (on its own
line, at the end of a line, or inline). A printer writes it back from these
alone ([formatting.md](formatting.md), rule 21). A comment above a member leads it
(`Before`), one after code on its line trails that code's construct
(`After`), and one after the last element before a closer dangles in the
container (`Inner(n)`, after the container's `n`-th own token). In a
module `parse` accepts, the anchors count the parser's final tokens,
`3 -4` as three, and leave out the tokens of an empty slot section,
empty temporaries and an empty class side, which a reprint drops; in the
editor's module of a source `parse` refuses, they count the lexer's
tokens (`attach::attach_comments`; "Two entries", below). The class comment
(`ClassDeclaration::class_comment`) is the first comment in a class header,
before any slot or initializer expression, in either form; a `///` after the
header's `(` on its line is a remark there, not the class comment.
`Module::without_positions` erases every position -- spans, and a block
comment's column, its continuation lines moved with it -- and every
comment's `Placement`, since where a comment stands on its line is layout
(anchors stay compared), and reads an empty part as absent, so two parses
that say the same compare equal however they are laid out.

**Metadata.** §4.3's metadata comments, `(*:tag: payload*)`
(`r[lex.comment.metadata]`, `r[syntax.metadata]`), are comments
like any other to the lexer, the attachment and the printer, which keeps
each where it stands. `metadata_of(module, source)` (`metadata.rs`)
answers them beside the tree, a side table in source order: each a
`Metadata` -- its `tag`, the text between the first two colons, which
open the comment after `(*` and any whitespace, never empty and without
whitespace (§4.3 calls it an identifier; its example writes
`baz-metadata` and `x=meta`); its `payload`, the rest up to `*)`,
trimmed; its `span` -- with the `MetadataTarget` §4.3 associates it
with. A comment stands *immediately before* or *after* a construct when
nothing but whitespace and comments lies between, and is associated with
the expression, slot or parameter it immediately precedes (`Expression`,
by the shape's span, the outermost one beginning at the next token -- a
superclass or `<:` clause, the superclass factory's send, and a return
statement count as expressions; `Slot` by the name, before the
declaration's first token; `Parameter` by the name, before a block
parameter's `:` too), with the method or factory whose pattern it
immediately follows (`Method`, `Factory`, by the pattern's span, through
the last parameter's type), with the class whose header it immediately
follows (`Class`, by the declaration's span), and with the module when it
immediately precedes the root class (`Module`). A tagged comment no rule
associates -- after an expression, or with a `.` or an `=` between it and
its candidate -- is left out, as is every comment without a tag, a `///`
block among them. The targets are read by adjacency, not from the
attachment, which places a comment by layout (the line it stands on, a
closer after it), and the source is read for the gaps because the tree
records neither a statement's `.` nor a declaration's `=`. The
`:module:` metadata is one reader ([modules.md](modules.md), decision 6);
exposing metadata through the mirrors, as §4.3 asks, is open.

The attachment takes one of two paths, neither recursing over the tree:
the *walk* for a source with an error, which `parse_for_editor` recovers,
and the *clean path* for one without, which every `parse` and most of an
editor's parses are. The walk does its work in three steps. A prepass walks the tree once and records, for every commentable node in
pre-order, its known span, its shape and its parent's index, and records the
empty parts, since which tokens a comment is counted among depends on
them. One loop over the records, from the last to
the first, then writes for every commentable node an entry of 12 bytes --
its first and last token and the size of its subtree: a node's descendants
follow it in pre-order, so its children are finished when the loop reaches
it, and no second walk is needed. The loop takes the nodes in roughly
descending source order, so each of its token searches starts where the
previous one found its token and gallops from there (`partition_point_near`)
instead of searching all the tokens. A descent starts at the module and
expands a node only when a comment lies inside it: a node no comment lies
in is never opened, so the work follows the comments and the nodes on their
paths, not the size of the tree. Its buffers are held across the
expansions, so an expansion allocates only the comment lists it hands its
children, and an attached comment's lines are split from the source by a
borrowing splitter (`comment::lines`) and copied once. Where comments stand
among a holder's children, the `Inner(n)` count is two binary searches over
prefix sums of the holder's own tokens (`OwnTokens`), built once per holder.
The first algorithm, which built a tree of every commentable node, stays as
the test-only reference in `attach/reference.rs`, and oracle tests hold the
descent to it over every source of the repository and fifteen prefixes of
each, comment for comment; `the_work_grows_linearly_along_a_chain` and
`the_work_grows_linearly_with_comments_among_many_children` hold the
descent and the prepass linear, on both paths.

The clean path has neither the prepass nor the loop. On a parse without
an error what an `Expression`, a block, a class, a method, a superclass
clause and a class side know of their own tokens (`known_and_shape`,
which the walk reads too) starts at their first token and reaches their
last but at the right edge; a statement, a slot, a message and a code
body know less than they span and merge their children's extents, each
read the same way (`local_extent`). The descent asks for a child's
extent only when it expands the child's parent, so a module of many
nodes and few comments pays for the children of the nodes on the
comments' paths. At the right edge a node's spans can fall short of its
subtree: a primary's or a unary message's type arguments stand past the
span of the send, the assignment or the superclass clause they end
(`x foo[E] bar`'s receiver ends at `foo`, `x:: y[E]` at `y`). So every
extent follows the node's last child, that child's last child and on,
iteratively, until a node that closes itself -- parentheses, a block, a
method's body, a class side (`widen_by_the_right_edge`, `last_child`,
which a test holds to the child `describe` appends last). What the
prepass collected besides, the empty parts and the selectors joined
from several tokens (`|||`, `||>`, which the attachment counts as the one
token the printer writes, `r[syntax.double-bar-selector]`), the parser
records as it parses them (`attach::Exclusions`), rolled back with the
speculative parses its checkpoints undo. A recovered tree's
nodes need not span their children, which is why the walk stays for it.
The argument is not what holds the clean path: the oracle tests hold it
to the reference over every source and over hand-written sources for
every right edge, and a debug build attaches a copy of every clean parse
by the walk too and compares the two node by node, so every parse of the
workspace's debug suites checks it, and the golden
`goldens/language/syntax/comments_at_the_right_edge.ns` holds every shape
the comparison or a review found there. The right edge's exceptions were
found that way.

Measured 2026-10-17 on the measuring
workstation (Windows 11, release builds with the function-alignment pin,
three builds per side run three times each, `--rounds 40`, each phase timed
over all modules before the next) over the 211 modules of `corpus/modules`,
the total `parse` median is 94.8 ms (spread over the nine runs 94.0-95.4
ms) and `parse_for_editor` 95.1 ms (93.9-95.4 ms), against 104.8 ms
(104.2-105.3 ms) and 104.5 ms (104.1-105.2 ms) with the attachment of
713a4aa6: 9.5 % and 9.0 % less.
Per pass over the corpus (temporary instrumentation, one release build
without the pin) the prepass takes 9.7 ms, keeping the tokens 2.4 ms, the
loop over the records 6.0 ms and the descent 8.4 ms, 3.4 ms of it building
the 8,109 `AttachedComment`s; the prepass and the loop together take 15.7
ms against 22.3 ms for the prepass and the measuring of 713a4aa6. The attachment is
still the second largest cost after the parser's own. The measurement
covers one machine, Windows' heap allocator and the corpus only.

The clean path, measured 2026-10-17 against the walk on the same
workstation (release builds with the alignment pin, one build a side run
three times each, interleaved), under mimalloc, the allocator of both
binaries ([memory.md](memory.md), "The allocator of the Rust side"):
`parse` over the corpus 44.2-44.3 ms against 53.0-54.2 ms, 17 % less, and
of `Kernel.ns`, whose 3,230 `///` lines make it the most commented
source, 0.81-0.84 ms against 0.97-1.04 ms, 17 % less; on Windows' heap
83.1-83.5 ms against 91.1-93.3 ms and 2.16-2.19 ms against 2.42-2.47 ms,
9 % and 11 % less. `parse_for_editor` moved the same.

Open: [issue 322](../issues/0322-classdeclaration-class-comment-relies-on-spans.md),
`ClassDeclaration::class_comment()` relies on spans;
[issue 324](../issues/0324-runtime-pays-for-comment-attachment-and-discards-comments.md),
the runtime pays for comment attachment and discards the comments;
[issue 440](../issues/0440-the-formatter-moves-a-comment-beside-a-selector-with-type-arguments-again.md),
the formatter moves a comment beside a selector with type arguments
again on a second pass.

## AST

`ast.rs`: `Module`, `ClassDeclaration`, `ClassBody`, `Member`,
`SuperclassClause` (with its `SuperclassReceiver`), `SlotDeclaration`,
`MethodDeclaration`, `MessagePattern` (with `Parameter` and
`KeywordPart`), `CodeBody`, `Statement`, `Expression` and its
`ExpressionKind` (`Identifier`, `Literal`, `Send`, `Cascade`, `Assign`,
`Block`, `DynamicArray`, `Interpolation` with its `InterpolationPart`s,
`ObjectLiteral`),
`MessageSend`, `Selector`, `BlockExpression`, `Literal`, the types
(`TypeAnnotation`, `TypeExpression` and its `TypeExpressionKind`,
`TypePrimary`, `TypeArguments`, `TypeParameters`, `WhereClause` with its
`WhereEntry` and `InferenceExpression`), `AttachedComment`.

**The tree is lossless except for layout.** A module printed from its tree
alone, without the source ([formatting.md](formatting.md)), parses back to
the same tree, positions aside (`Module::without_positions`, "Comments"),
because the runtime is to write source back from trees it builds or edits.
What a reader of the source sees beyond the meaning is therefore kept:

- **The prologue.** `Module::language_id` and `Module::category` are
  `Option`s, `None` when the source leaves one out; a `Category` keeps its
  `value`, unescaped, and its `text`, as written.
- **Literal spellings.** An `Integer` and a `Float` keep their text, a
  `String` and a `Symbol` their unescaped `value` and their `text` as
  written (`'it''s'`, `"a"`, `#at:put:`, `#'a b'`), a `Pattern` its source
  text.
- **The expression envelope.** An `Expression` is its shape, `kind`, and
  what surrounds the shape without changing what it means: its
  `parentheses`, innermost first, each with its `Delimiters`; the
  `type_arguments` written right after a name the shape reads
  (`Box[Integer]`, `self[T]`), never after a `)` (`r[syntax.primary]`);
  `synthesized`, set on a node the parser made up, which nothing in the
  source spells (the implicit receiver of a send); its `comments`; and its
  `span`, widened over the type arguments and the parentheses. Parentheses
  sit beside the shape, not in a variant of their own, so every match on the
  shape -- `(outer N) m` in the resolver, `ifTrue: ([…])` inlining, the
  primitive fast paths -- sees what it sees without them
  ([dispatch.md](dispatch.md)). `ExpressionKind::span` is the shape's span
  alone, the key of every side table, so a parenthesised name finds the
  binding the bare one would.
- **Statements.** A `Statement` is its `kind`, an expression or a `^`
  return, its `comments` and its span, from its first token (the `^` of a
  return) to its last, the separating `.` excluded.
- **`<-:`.** `MessageSend::eventual` records an eventual send; the runtime
  runs it as an ordinary one ("What is kept but ignored, and what a reprint
  drops"). A unary message keeps the type arguments after its selector
  (`a foo[E]`).
- **Selector tokens.** A `MessageSend` keeps the span of each of its selector
  tokens in source order, `selector_spans`: the identifier of a unary
  selector, the operator of a binary one, each keyword with its colon, a
  generic keyword's name alone (`pick` of `pick[T]:`). What
  the debugger's send entries name (`debugger.md`); the printer and the
  analyzer read the selector as text.
- **Types** are structured, by the canonical type grammar the book states
  (`r[syntax.type]` and the rules after it), at every place one may stand.
  A `TypeAnnotation`, `<…>`, is a slot's, temporary's or parameter's type
  or a return type, its `delimiters` and one `TypeExpression`; a
  `TypeExpression` is a `TypePrimary` (a name, a reserved word among them,
  and optional `TypeArguments`), a term (a factor and the primaries
  applied to it, `JS Array[String]`), terms combined by `|`, `;` and `/`,
  kept in one flat list so that a union of any length is no deeper than
  one, a block type, a tuple type or a type in parentheses; a block
  type's `colons_in_keywords` records an argument type whose `:` ends the
  keyword that spelled the name before it (`<[:Class:Symbol]>`). A class's
  `TypeParameters` keep their form, §6's `<[K, V]>` or the canonical
  `[E <: Bound]`, a unary pattern's are names; a generic keyword pattern
  or message keeps its first keyword's `TypeArguments`
  (`MessagePattern::Keyword::type_arguments`,
  `MessageSend::type_arguments`); a superclass clause keeps its
  receiver's, and a `WhereClause` its entries, each a name, an optional
  bound, whether a setter keyword spelled the name before the `::`
  (`setter_keyword`) and an `InferenceExpression`. The parser of the
  types is `parser/types.rs`; in Newspeak3 it splits a closing `>`
  touching what follows (`Parser::take_closing_angle` in `parser/mod.rs`,
  `r[syntax.closing-angle]`), one of the three places a token is split
  ("Splitting a token"), and undoes a split when it backtracks past it.
  Nothing after the parser reads a type: the resolver and the compiler
  ignore it.
- **Pattern literals** are structured (`r[syntax.pattern]`; formal-model.md,
  decision 21): `Literal::Pattern` holds a `Pattern`, its `delimiters`, its
  `comments` and a `PatternBody` -- `_`, a `PatternLiteral` or keywords,
  each a `PatternKeyword` with an optional `PatternValue`: `_`, a literal,
  a binding (`?` and a name) or a nested pattern. A `PatternLiteral` is
  a number, a string or a symbol, its spelling kept, or a tuple, an
  ordinary tuple expression ([formatting.md](formatting.md), rule 18). Its
  closing `>` is taken by `Parser::take_closing_angle`, so `<x: <y: 1>>`
  closes both patterns with the one token `>>` in Newspeak3. The runtime lowers
  a pattern literal to the error naming the gap ("What is kept but ignored, and
  what a reprint drops").
- **Members in source order.** See below.
- **A lazy slot's modifier order.** `lazy public x` and `public lazy x`
  are the same declaration; `SlotDeclaration::access_before_lazy` records
  which was written.
- **Every comment**, attached to its node ("Comments").
- **Empty parts as written.** An empty slot section (`| |`, `|| ||`) keeps
  its `slot_delimiters`, empty temporaries their `temporaries_delimiters`,
  and an empty class side `: ()` is `Some` with no member -- the runtime
  builds a class-side mixin row for it as for any class side. A reprint
  drops each unless a comment stands inside it.

What the tree does not keep is the optional period: the one after the
last statement of a body, the last initializer expression of a header or
the last element of a tuple, and the one after a slot or temporary without
an initializer. It carries nothing, and a reprint writes periods by rules
of its own ([formatting.md](formatting.md), rules 5, 6 and 10).

A `ClassBody` is one side of a class: `header_slots` and
`initializer_expressions` (the instance side's header, empty on a class
side), then `members`, each a nested class, a lazy slot or a method, in
source order. `slots()` answers the header's slots, then the lazy slots in
source order, the order slot indices and image rows use; `methods()`,
`nested_classes()` and `lazy_slots()` answer theirs in source order.

**Every node carries a `Span`** — byte offsets into the source, as
`Span { start: u32, end: u32 }`. Spans are how the resolver attaches bindings,
how errors point at source, and how provenance is recorded. The compiler looks
each binding up by its node's span once and bakes the resolution into an
instruction, so nothing at run time consults a span to find a binding.

**`Delimiters { open, close }` records a bracketed construct's opening and
closing token**, for an editor's folds ([editor-support.md](editor-support.md),
"Folding"): `close` is `None` where recovery ended the construct without one,
which then ends where its node's span does. Six fields carry it:
`ClassBody::delimiters` (the instance side's first `(`, the header's, and its
last `)`, the members'; a class side's `( )`; `None` for a mixin application
ended by `.`), `ClassBody::members_delimiters` (the instance side's members'
`( )`; `None` on a class side, for a mixin application ended by `.`, and
where recovery found no `(`), `ClassBody::slot_delimiters` (the header's `| |` or `|| ||`),
`MethodDeclaration::body_delimiters` (the body's `( )`),
`CodeBody::temporaries_delimiters` (the temporaries' `| |`) and
`BlockExpression::delimiters` (the `[ ]`; `None` for a block the compiler
builds). Nothing in the runtime reads them.

Open: [issue 325](../issues/0325-files-are-parsed-one-after-another-where-they.md),
files are parsed one after another where they could be parsed in
parallel;
[issue 326](../issues/0326-the-syntax-tree-allocates-every-node.md), the
syntax tree allocates every node and moves large nodes by value.

## What is kept but ignored, and what a reprint drops

Typed-Newspeak declaration syntax parses and is kept in the syntax tree as
structured types ("AST"), and nothing after the parser reads it: `<Type>`
annotations on parameters and slots, `^<Type>` return annotations, type
parameters on class names and selectors, type arguments on a superclass
or `<:` clause's receiver (`<: Collection[E]`), on its unary messages
(`Object new[Integer]`), at a value site (`Box[Integer] new`, `a foo[E]`,
`self[T]`) and on a generic keyword (`self make[Integer]: 3`), and
`where { ... }` constraint clauses. §4.3
acknowledges this "built-in optional type annotation syntax based on the
Strongtalk type system" without giving it a grammar, so the canonical
grammar's is followed, and §6's own `typeParameterDecl`,
`class Map <[K, V]> new: capacity <Integer>`, is accepted beside the
canonical `class List[E]` (decided with the user on 2026-09-27). The
eventual-send operator `<-:` is likewise
accepted and recorded in the syntax tree (`MessageSend::eventual`). Nothing
in the runtime implements actors, so there is no promise to answer with: both
lowerings evaluate an asynchronous send's receiver and arguments as an
ordinary send's, never inline it, and then, in place of the send, load
`Literal::Unbuilt(Unbuilt::AsynchronousSend(selector))`, which raises
``asynchronous send of `<selector>` needs actors, which ns-next does not
build yet (§5.6)`` (`interpreter::literals::unbuilt_error`). It fails when
it runs, not when it compiles, so that a module with `<-:` on a path never
taken runs on (decided with the user on 2026-11-24,
[specification.md](specification.md), "The second batch's deviations",
decision 4).

A pattern literal (§5.1.9) is parsed into its structure (the AST's
"Pattern literals" above), and lowers to
`Literal::Unbuilt(Unbuilt::PatternLiteral)`, which raises `a pattern literal
needs pattern matching, which ns-next does not build yet (§5.1.9)` when it
is evaluated: the section makes `<_>` `Pattern wildcard` and `<l>` `Pattern
literal: l`, and there is no `Pattern` class for either to reach (decision 6
there).

Open: [issue 141](../issues/0141-pattern-literal-signals-gap-pattern-matching-is-not.md),
a pattern literal signals the gap, since pattern matching is not built;
lowering it to the send §5.1.9 defines (noted with the user on
2026-09-28) is the issue's proposal.

The asynchronous send and the pattern literal each fail loudly where they
run. Each is a gap of
the specification of ns-next, `r[semantics.gap.actors]` and
`r[semantics.gap.pattern]` (`docs/spec/language/semantics.md`).

A code body's temporary list has the full slot-declaration form
(`corpus/reference/NewspeakGrammar.ns:148-150`, `temporaries = slotDecls`), so
`| x = expression. |` and `| x ::= expression. |` inside a method or block body
declare initialized local slots, and `CodeBody.temporaries` keeps the full
declaration -- name, mutability and initializer -- not just the name.

**What a reprint drops.** The parser keeps every part of a source that
says something, and a reprint ([formatting.md](formatting.md)) writes all
of it back. It drops only what says nothing: an empty slot section
(`| |`, `|| ||`), empty temporaries and an empty class side `: ()`, each
kept in the tree as written but left out of the reprint unless a comment
stands inside it, and the optional periods the tree does not keep ("AST").

## The six reserved words

`newspeak-spec.pdf` §4.1 lists `self`, `super`, `outer`, `true`, `false` and
`nil` as reserved words, illegal as ordinary identifiers
(`r[lex.reserved-words]`). The lexer keeps them
identifiers, as the canonical grammar does (`identifier = tokenFor: id`):
`true`, `false` and `nil` are recognized as literals, and `self`, `super` and
`outer` contextually by name at the parser and resolver level. Expression-level
`outer N foo` parses correctly, checked against
`corpus/modules/AccessModifierTesting.ns`, which uses it heavily. `super` is
followed by a message and `outer` by a class's name, or the parser refuses
them (§5.10, §5.9; decided with the user on 2026-09-27). The check asks only
that a message begin after `super`, not that `super` receive it: in
`1 + super foo: 2` the message goes to `1 + super`, and the bare `super` left
there raises when it runs.

**The parser refuses every other use** (decided with the user on
2026-09-25, `r[syntax.reserved-word]`): the error names what the word may
not be (`Parser::refuse_reserved_word`). Until then those programs were
accepted, and not harmlessly: `foo: nil = ( ^nil )` answered the literal
`nil` whatever
argument it was sent. A keyword that merely begins with one, `ifNil:` or
`selfish:`, is not an identifier and is unaffected. No corpus module used the
illegal forms; one golden and one test did, and were renamed.

**The refusal never steers a reading** (decided with the user on
2026-12-11; `formal-model.md`, decision 4): it is a condition on the
tree already derived, as Bracha's compiler checks it after his grammar,
whose names are any identifier, has parsed. It is pushed under the
rule `syntax.reserved-word`, and every place the parser chooses between
two readings of the same tokens -- a class header both of §6's
alternatives begin, a `||` slot section, a lazy slot, a generic keyword
-- and the recovery's trigger (`parse_statement`) ask
`Parser::first_derivation_failure_since`, which passes over every
condition on the tree (`parser::is_condition`), never whether any error
was pushed. So `class A = p = nil () ()` keeps its
factory and is refused for `nil`, and a superclass clause's unary
message is any name, `Object nil` refused for `nil` rather than as a
second message. The module's class's access modifier is the other
side condition (`r[syntax.module-class-access]`): `parse_module` refuses
it before the class declaration, which derives the modifier and is
parsed as it would be without the refusal, and no choice of a reading
encloses it; an unknown language id is a third, and a number that
denotes none -- a radix outside 2 to 36, a digit not below the radix --
the fourth (`r[syntax.literal.number]`), which steers no reading either.
The other refusals are failures to derive, which do steer: the `but
not` predicates on terminals; decision 27's type refusals, forms the
canonical type grammar does not derive; the cascade's and the implicit
keyword send's, which neither Bracha's `msgCascade` and `sendExpression` nor
the book's `messages` and `sendExpression` derive; the
inheritance clause's one message, a production (decision 25); and the
nesting limit, where the parser stops deriving, the book's throw at the
entry of a 129th level, which a choice between two readings counts as a
failure of the reading it ends (`r[syntax.nesting-limit]`;
`formal-model.md`, decision 37).

Open: [issue 450](../issues/0450-super-is-accepted-as-an-operand-that-receives-no-message.md),
a `super` whose message goes to a larger expression is accepted as an operand.

## Words that are not reserved

§4.1 reserves the six words above and nothing else, so `class`, `public`,
`protected`, `private` and `lazy` are identifiers like any other
(`r[lex.unreserved-words]`, `r[syntax.unreserved-word]`; decided
with the user on 2026-09-27: the syntax follows the specification strictly).
The lexer gives the first four tokens of their own, `Class`, `Public`,
`Protected` and `Private`, so the declarations that start with one can find
it, and leaves `lazy` an `Identifier`; `parser::is_name` is the one place
that says all of them are names.

Where a word could also begin a declaration, the grammar decides, and
the parser reads it as its PEG does (§4.2, and the specification's own
`classDeclaration` spells its two alternatives out for exactly this
reason): an optional part is taken whenever it matches and never
retried as absent, and of several alternatives the first that matches
in full wins; the declarative grammar states each such decision as a
condition (`r[syntax.peg]`). So:

- `slotDef` and `methodDecl` start with `[accessModifier]`, so an access
  modifier's word standing first is the modifier (the cases are
  `r[syntax.unreserved-word]`'s). `class` and `lazy` need no modifier.
- `sideDecl` tries a nested class, then a lazy slot, then a method.
  `[accessModifier] class <name>` is a nested class, whatever the name;
  `public class = ( ... )` is a method named `class`. §6.3.3's
  `lazySlotDecl` is `((lazy [accessModifier]) | (accessModifier lazy))
  slotDecl (= | ::=) expression dot`, and it is a lazy slot only if all of
  that matches: `lazy lazy = 1.` is a lazy slot named `lazy`, `lazy public
  public = 1.` a public one named `public`, while `lazy = ( ... )` and
  `private lazy = ( ... )` are methods named `lazy`, and `lazy public = 1.`
  is refused (`Parser::at_lazy_slot`).

**One deviation, decided with the user on 2026-09-27:** the grammar's
`accessModifier` and `lazyModifier` end in `whitespace`, so taken literally
`| public= 1. |` would declare a slot named `public` beside a refused
`| public = 1. |`. With a lexer the two are the same tokens and are treated
alike, both refused. The specification of ns-next adopts it as its rule
`r[syntax.whitespace-free]`, and its appendix records the difference.

`parser::declaration`'s `unreserved_word_tests` pin every position, the
refused forms included; `goldens/language/syntax/spec_4_1_the_unreserved_words_*` and
`spec_6_3_3_the_unreserved_words_name_lazy_slots` run each accepted one.
§5.9's `outer N` takes any identifier for `N`, and one naming no enclosing
class is the compile-time error §5.9 makes it ([dispatch.md](dispatch.md)).

## Possible future extensions

Two constructs the specification describes and itself marks
*Unimplemented* are not built, by decision (2026-09-27), and would each be
a design of its own rather than a conformance fix: chains are not parsed,
and an object literal is refused as a gap -- Newspeak3 has no form for
one, and NewspeakNext reads one whole after its word `object`, for the
editor, and refuses it where it begins (`r[syntax.next.object-literal]`;
"The module header" above), so that nothing compiles one:

- **Chains** (§5.4.4, `r[syntax.gap.chain]`), `e :| μ`, equivalent to
  `(e) μ`: `label: "foo" :| color: Color red` is
  `(label: "foo") color: Color red`, sugar for sending
  to the previous result without parentheses, "cascades for functional
  programming". The section gives no grammar, leaves open what `μ` may be
  and how a chain meets a setter send or a cascade, and ends "It's an open
  question if chains stay in the language". No prior art implements them.
  The parser would resolve them into ordinary sends; `:|` would be a new
  token in both lexers.
- **Object literals** (§5.1.10, `r[syntax.gap.object-literal]`),
  `objectLiteral → [identifier [keywordMsg]] classBody`: an anonymous class
  declaration that evaluates to a new object,
  a new class per evaluation over one shared mixin, whose enclosing object is
  the current *activation* -- so it sees the method's locals, which no
  enclosing object in this runtime does today. The production is reachable
  from no other, so the specification does not say where one may stand, and
  it is ambiguous with a parenthesized expression and a keyword send; SOMns,
  the one prior art that implements it, prefixes it with its own keyword,
  `objL()( ... )`, for exactly that reason.

Open: [issue 133](../issues/0133-chains-5-4-4-are-not-parsed.md), chains
(`:|`, §5.4.4) are not parsed;
[issue 134](../issues/0134-object-literals-5-1-10-are-not-parsed.md),
object literals (§5.1.10) are not parsed.

## `:=` is refused

§5.4.3 gives Newspeak exactly one assignment form, the setter send `id:: e`
(desugaring to `id: e`, "Setter Sends"), which `parse_expression` reads at an
expression's head as an `ExpressionKind::Assign` ([dispatch.md](dispatch.md),
"Setter sends"). Nothing in the specification grammar, the canonical grammar
(`corpus/reference/NewspeakGrammar.ns`), Primordial Soup or SOMns accepts
`:=`, Smalltalk's assignment. The lexer refuses it by name
(`r[lex.assignment-refused]`), one diagnostic, rather than splitting it into `:` and `=` and letting the parser report
something unrelated further on. Until 2026-09-19 it was accepted as a synonym
for the setter send, a deviation that only over-accepted; removing it
converted every golden and test that spelled it, with no recorded outcome
moving ([PROGRESS.md](../PROGRESS.md), "M4 — Removing `:=`").

## The corpus as a parser gate

`corpus/` holds every `.ns` file from `newspeaklanguage/newspeak` at a fixed
upstream commit, recorded with its URL in `corpus/PROVENANCE.md`. It is a manual
snapshot rather than a submodule or subtree: refreshing it is a deliberate,
reviewed action, and the upstream license travels with the files.

`ns-next-analyzer parse-corpus corpus/modules` must report **parsed 211, failed 0**,
and `crates/ns-syntax/tests/corpus.rs` holds every module to the same. There
is no list of exceptions (removed 2026-09-27 with its last entry, decided
with the user): the corpus is real Newspeak and the parser follows the
specification's grammar, so a module that fails to parse is either a parser
defect or a program the specification refuses, and either way a decision to
take and record here, not a file to set aside.

## Benchmarks

`ns-next-analyzer bench-parse` times the front end over fixed sets
(`crates/ns-analyzer/src/commands/bench_parse.rs`), a command of the
analyzer's own with no benchmark framework and no dependency beyond the
analyzer's (decided with the user 2026-12-19, over `criterion`, `divan`
and a timed `parse-corpus`). Each set is one operation of `ns-syntax`'s
over a list of files, every file read before anything is timed:

- `lex`, the lexer alone (`ns_syntax::lex`);
- `parse`, `parse` over the Newspeak3 files, and `parse-next` over the
  NewspeakNext ones, counted apart;
- `editor-clean`, `parse_for_editor`.

Every set times correct files only, the checked-in `.ns` files below
`corpus/`, `goldens/`, `crates/ns-runtime/core-library/` and
`benchmarks/` that `parse` accepts -- the directories it reads from the
current directory when it names none, so it runs from the repository's
root -- a refused file left out and said on standard error. Nothing is
generated: no long or damaged text is timed (decided with the user
2026-12-20); the long inputs are the `lean` group's, which holds the
parser to its time limit on them, and broken text is the recovery's
measuring run's ("Recovery").

The protocol is the `measuring-performance` skill's: a release build
only, a build with debug assertions refused with exit status 2 (but
under `NS_NEXT_BENCH_PARSE_DEBUG=1`, the command's own tests' switch,
whose figures say they are a debug build's and whose runs last 50 ms
rather than a second, so that the test takes about one); each set warmed up by
one pass over its texts, then timed in runs of as many passes as make a run
last at least a second, ten runs unless `--runs` says otherwise, a run's
figure its time divided by its passes. A line a set gives its files, its
bytes, the median, minimum and maximum of a pass and the bytes per
second at the median; `--set <name>`, repeatable, times only the sets
named, and `--json <path>` writes the figures as JSON, which the nightly
run's summary reads and by which two trees are compared.

Every night that `master` changed, `.github/workflows/benchmarks.yml`
times it from the same release build as the Are We Fast Yet programs,
writes its section of the run's summary
(`.github/scripts/parse_benchmark_summary.py`) and keeps the JSON in the
run's artifact; a shared runner's figures show a large regression,
never a small change ([execution.md](execution.md), "Against Java and
CPython").

The last figures, on the development machine -- an Intel Core Ultra 9
285K under Windows 11 Pro (10.0.22631) -- measured on the commit that
added the command, whose parser is that of `caf1f463`, by one release
build pinned as the skill pins one (`+crt-static`, `x86-64-v2`,
functions aligned to 64 bytes), the process held to the eight
performance cores (affinity `0xC03C03`), nothing else building or
running, ten runs a set:

| Set | Files | Bytes | Median | Min | Max | MiB/s |
|---|---:|---:|---:|---:|---:|---:|
| `lex` | 996 | 8,395,659 | 14.784 ms | 14.724 ms | 14.865 ms | 541.6 |
| `parse` | 976 | 8,346,086 | 75.073 ms | 73.635 ms | 80.094 ms | 106.0 |
| `parse-next` | 20 | 49,573 | 0.377 ms | 0.370 ms | 0.406 ms | 125.3 |
| `editor-clean` | 996 | 8,395,659 | 84.006 ms | 82.975 ms | 84.750 ms | 95.3 |

Every file of the four directories is accepted, so that `lex` and
`editor-clean` time the same 996 files.

`bench-parse --per-file` times the same files one by one instead
(`commands/bench_parse/per_file.rs`), by which a change's cost is found
in the file it slowed: the lexer, `parse` and `parse_for_editor` each
called once per file per round, a round going over every file for one
operation before the next and taking the files in turn, so that a file
is never timed with the caches its own previous run or another
operation's run on it left warm; one uncounted round first, then 20
unless `--rounds` says otherwise. It prints each file's median per
operation, its bytes, its tokens, `parse`'s megabytes per second and
nanoseconds per token, and the total's minimum, median and maximum over
the rounds, each round's sum one sample; `--sort
parse|lex|editor|per-token|size|name` orders the table (`parse`, the
slowest first, by default), `--top <count>` cuts it, `--filter <text>`
keeps the files whose name holds the text, and `--csv <path>` writes
every file's medians in nanoseconds, by which two trees are compared. A
directory named takes the place of the default ones, its files named
below it. It took over from a `cargo bench` target of `ns-syntax`'s,
removed (decided with the user 2026-12-20), which ran under the
platform's allocator; `bench-parse` times the front end under
mimalloc, the allocator of the analyzer, which runs it in the editor.

## Errors

Lexer and parser collect `Diagnostic { span, message, severity, rule }` and
report all of them. Malformed input is never a panic. Every diagnostic names
the rule of the book that refuses its text, and `parse` and `parse_code_body`
answer them in the formal model's reference parser's order ("Recovery").

## Recovery

An editor shows a file while it is typed, and so mostly while it has syntax
errors; its colours, resolver errors and folds
([editor-support.md](editor-support.md)) need a module all the same. There
is one parser for both, and no concrete syntax tree: recovery is part of the
parser `ns-next run` uses, and every rule below acts only where an error is
reported, so a source without errors parses exactly as it would without
them.

**Two entries.**

- `ns_syntax::parse` answers `Err` on any error-severity diagnostic; a lexer
  error stops it before the parser runs. Everything that compiles uses it,
  so nothing compiled ever sees a recovered module. Its recovery is the
  parser's own, the rules below, which decide its diagnostics after the
  first.
- `ns_syntax::parse_for_editor` always answers an `EditorParse`: `tokens`,
  the lexer's, before the parser splits any; `module`; `comments`, every
  comment in source order, consecutive `///` lines as one ("Comments"),
  for the folds; and `diagnostics`. A source longer than a span can
  address answers a root class with an empty name and nothing in it, and
  the one `source_too_long` diagnostic. A source `parse` accepts answers
  `parse`'s module and no error (`accepted_for_editor`), which
  `ns-analyzer`'s `the_editor_parse_agrees_with_parse` checks over every
  corpus module, golden and the kernel: its first read is the plain
  parser's, without the statements' re-look and the member starts inside
  a production that only an error makes it look for
  (`Parser::without_relook`), over the lexer's own tokens, whose splits
  it undoes after (`parser::unsplit`), and stopping at its first
  derivation failure (`Parser::stopping_at_first_failure`): the cursor is
  then held at the end of input, a speculation that undoes the failure
  reads on from its checkpoint, and no failure inside a lookahead -- a
  speculation always undone (`Parser::begin_lookahead`) -- stops it, so
  that it refuses exactly what a read to the end refuses, which a debug
  build checks at every call. Before it, one pass over the tokens checks
  that they balance in each pair of brackets, parentheses, square
  brackets and braces each counted on its own (`brackets_balance`): every
  module the reference parser accepts lexes into such tokens, as the
  formal model proves (`parseText_accepted_balanced`, an interpolation's
  `\(` and `)` pieces of its string's tokens), so a source whose tokens do
  not balance is refused without the first read, which a debug build
  checks by reading it to the end. Any other source is read in two more
  passes: the bracket-repair pass R over the lexer's tokens -- a lexer
  error does not stop it, since the lexer answers a complete token stream
  beside its errors, an unterminated string or comment running to the end
  of the file -- then the parser in its editor mode over R's tokens and
  placements (`Parser::reading_repaired_stream`), its comments attached by
  the walk over the lexer's tokens (`attach::attach_comments`), never over
  R's: a comment stands in the text, so it is placed beside the text's own
  tokens, not beside a closer R wrote or a token R dropped, and the
  language server's module built from a region (below) is attached the
  same way. Its diagnostics
  are the lexer's, then R's and the parser's merged by start offset, R's
  first at one offset; a closer R wrote that the parser passed as one it
  had closed already, or that a real closer of the group's kind ended,
  or that lies in a run the parser skipped with one diagnostic,
  takes its diagnostic with it, and where R and the parser report nothing
  for a refused source the refusals of the parser's plain read, read to
  the end this once, are added, so that the source still has an error
  (decision 16).
  `ns_syntax::editor_edits` answers the edits the editor made, by gap in
  the lexer's tokens, which the measuring run compares; it and
  `parse_but_for_object_literal_gaps`, which the exact reference reads
  members through, exist only under the crate's feature `test-support`,
  which its own tests turn on. Both entries also
  take a text the caller lexed already: `ns_syntax::lexed_for_editor`
  answers the lexer's tokens, comments and diagnostics in the dialect the
  text decides, `None` for a source too long for a span, and
  `accepted_for_editor_lexed` and `parse_for_editor_lexed` read them as
  `accepted_for_editor` and `parse_for_editor` read a text, the former
  giving them back where the text is refused, so that the language
  server's incremental entry lexes each text once.

Beside them, the language server's incremental path reads only the
members an edit touched ([editor-support.md](editor-support.md)) with
`ns_syntax::parse_members_for_editor`: the members a region of a source
holds, read as members of an instance or a class side, given the
lexer's tokens of the whole source, every span an offset into it, and
answered as a `MembersParse`, the members and the diagnostics, no
comment attached. Its tokens are those wholly inside the region and an
end of input at its end, and it reads them as `parse_for_editor` reads a
module, keeping decision 16 for the region: where the side's member loop
accepts them -- the bracket scan, then a first read with the loop
`parse` reads a side's members with (`Parser::parse_side_members`),
stopping at its first failure, a closer of the side's bracket refused as
one closing no group, since the region has no side around it -- the
answer is that reading and no error; otherwise R, started in the side
(`RepairStart::Side`), places the members, the parser reads each in its
editor mode as it reads a side R placed
(`Parser::parse_placed_side_members`, `Parser::reading_repaired_side`,
which takes no placement for the module's class's), and where neither
reports an error the loop's refusals, read to the end, are added. The
scan holds for a region as for a module: members the loop accepts are
those of a module `parse` accepts around them, its brackets balanced.
The depth guard starts at the side's depth in the module, which the
caller gives -- 0 for the module's class's sides, one more for each class
a side's class is a member of (`Parser::at_depth`) -- so that a region
nests no deeper than its module lets it
(`a_region_nests_no_deeper_than_its_module_lets_it`). Its frames per nesting
level are the editor's, so its stack per level is `parse_for_editor`'s, and its
work is counted with the editor's: `editor_work_per_token_stays_below_the_bound`
holds the region of each text's instance side to `REGION_STEPS_PER_TOKEN`
(16): at most 7.50 steps per token on a shape and 8.22 over every
deletion, the corpus's `CommitTest.ns` without the `.` ending its one
lazy slot, whose first read meets the failure at the region's last token
and so reads all of it before R and the parser read it again. Each pass
is one the editor makes over a module as well; a region is all member
tokens, the costliest a pass reads, where a module holds its head and
header too, so its ratio is the higher, and since the measured maximum
is itself a power of two the bound is the next one; and
`every_depth_128_shape_recovers_on_a_one_mebibyte_stack` reads each
shape's region on 1 MiB. `crates/ns-syntax/tests/regions.rs` holds it to
`parse`'s members on every side of every well-formed module of the
sources (3,870 regions), to an error inside the region on every single
damage inside a member of the domain's construct modules that `parse`
refuses and to none and `parse`'s members where it accepts the damaged
text, and holds every
condition on a tree (`Diagnostic::is_condition`) to lying inside one
member, so that a region of whole members finds each its members break.
Both entries take decision 16 from one implementation: `editor_read`,
generic over the reading, makes the plain first read (`plain_read`: the
bracket scan, the read stopping at its first failure, the debug checks
that hold it to the read to the end and its splits to the lexer's
tokens), then R and the parser (`repaired_read`), then the plain read to
the end where neither refused, for a module and for a side's members
alike. `Module::shift_offsets_from` moves every span's start at or after
one offset and every end past it by a delta, a span of no width at the
offset whole, so that a member or an opener that ends where an empty
region starts -- an insertion between two touching members, or right
after a side's opener -- does not take in the text inserted; and
`Module::clear_comments` removes every attached comment, both by the one
walk over a module's positions that `without_positions` takes
(`positions.rs`), which destructures every node whole, so that a
position a new field holds fails to compile until the walk visits it;
`ns_syntax::attach_comments_for_editor` attaches a
module's comments afresh over the lexer's tokens, as `parse_for_editor`
attaches a refused source's, and
`ns_syntax::attach_read_members_comments` only the comments in a side's
regions, among the members read there, the members beside them and the
side, the side's `Inner` comments after the first region counted
afresh, every other member keeping its own: the incremental entry
attaches what the whole module's walk would attach at a cost that grows
with the regions, not with the module ([editor-support.md](editor-support.md),
"Incremental recovery"). `Module::shift_offsets`
makes several such shifts in one walk, each moving the positions from
its offset up to the next one's, a start, an end and a span of no width
each as the one shift moves them, and leaves out every member that ends
before the first shift that moves anything: the incremental entry moves
a module to every place where the newer text's tokens stand further or
nearer, and a walk per place would grow with their number times the
module, a walk of the whole with the members before the change
(`several_shifts_in_one_walk_are_the_shifts_one_after_another`).

**What the editor's parse costs.** Measured 2026-12-19 on the release
builds of a timing harness over `ns-syntax` alone, at this section's
commit against ecd532dc, before the parser's local repair: three
builds a side, varying the layout (the `measuring-performance` skill's
pinned function alignment, and its builds b and c), each run on the
performance cores, the sides alternating, six rounds for a clean text
and three for a damaged one; each figure the median over the runs, its
spread the runs' range. `parse` over every module under `corpus/`,
`goldens/`, the core library and `benchmarks/` (977 sources, 8.3 MB)
takes 131.6 ms (130.9 to 132.4) against 131.1 (130.2 to 132.2), within
the spread the layouts give one tree. `parse_for_editor` over the same
sources, every one of which `parse` accepts, takes 128.5 ms (127.7 to
129.9) against 130.5 (129.1 to 131.6), the bracket scan about 1 ms of
it. Over a seeded sample of 500 of those modules each with one closer
deleted (53 MB, a whole module each), it takes 1,065 ms (1,059 to 1,072)
against 910 (907 to 924): the lexer takes 87 ms of it, and R and the
parser over R's tokens the rest, where ecd532dc read the source once
with the old recovery's speculation. Only a source with an error pays
for R and the second read.

Every diagnostic either entry answers names the rule of the book that
refuses its text (`Diagnostic::rule`): the lexer's a rule of the lexical
structure, the parser's the book's label -- the rule the grammar's
labeled failures throw where they refuse the text (`r[syntax.peg]`;
[formal-model.md](formal-model.md), decision 36) -- or the rule of the
side condition the derived tree breaks, a recovery's diagnostics
included, so that a refusal compares with the formal model's by rule
(`crates/ns-syntax/tests/parser_refusals.rs`). `parse` and
`parse_code_body` answer them in the reference parser's order
(`r[syntax.peg]`; `formal-model.md`, decision 37,
`parser::derivation_failures_first`): where the source fails to derive,
its failures as the parser met them and no condition on a tree, since a
condition is one of a derived module, so that the first names the label
the grammar meets; where it derives, the conditions its tree breaks by
position, the first the one whose token comes first. `parse_for_editor`
answers the lexer's diagnostics, then the repair pass's and the
parser's merged by their start offsets -- the repair pass's first at
one offset, and none for a closer of R's the parser passed by because
it closed that group itself or skipped it in a run it reported once --
the conditions of a source that fails to derive among them, since an
editor shows each where it stands; where neither the repair pass nor the parser
reports one on a refused text, `parse`'s plain refusals are added, so that a
refused text never comes back without an error.

**Contract A: what the editor promises.** The editor's parse is held to
promises, each a test; only a breach of one is a defect. A disagreement
with the minimal repair below is no defect as such.

1. *Decision 16* ([formal-model.md](formal-model.md)): an accepted text
   gets `parse`'s module and no error, a refused text at least one error.
2. *No invented declarations*: every declaration of the editor's module
   -- a class, a method and each selector part, a slot, a lazy slot, a
   parameter, a temporary, a block parameter -- has a name whose span
   spells it in the text.
3. *A single damage keeps every member outside its reach in its place.*
   Let `M` be a module `parse` accepts and `D` a text one edit from it: a
   token deleted, or a token of Σ = `)` `]` `}` `(` `[` `{` `.` `|` `>`
   `=` and an expression inserted. The damaged member is the innermost
   member whose span holds the deleted token or both sides of the
   insertion's gap; for a gap between members of a side, the class whose
   side it is where that class is a member; otherwise none, and the
   damage hits the top-level class's skeleton, or what stands before the
   class -- its language id included, a damage to which reaches every
   member -- or after it. The reach is the damaged member and every
   member inside it, but for a damage to a nested class's skeleton past
   its name that deletes or inserts no bracket, which reaches what it
   reaches on the top-level class's, since the parser skips a stray
   token before each class's groups (`Parser::class_side_ahead`) -- a
   `.` inserted anywhere in the class outside its members, its head, its
   header or between its members, reaches the whole class, though only
   one in its head ends it, as a body-less declaration's; the header's
   slots for a
   damage to the top-level class's head, clause or header; a side's
   members for a damage to its opener, or to the class side's `:`; and,
   where `D` leaves a group open
   that `M` closes, the members after the damage in its side up to the
   first certain head where the innermost such group lies in a method or
   a lazy slot, every member after the damage otherwise; where `D` closes
   a group early that `M` keeps open -- a plain stack over its tokens pops
   one of `M`'s openers earlier, at a closer inserted or at the closer of
   an opener deleted -- every member after the damage, since the text
   gives no sign where that group ends (a closer surplus at its level, one
   finding no opener or one that would end a side of the module's class,
   is not covered). A certain head is
   every NewspeakNext member, every nested class, and a Newspeak3 method
   whose body is empty, begins with temporaries, or holds a `.` or a
   return at its top level. And an origin is a module `parse` accepts
   that one edit turns into `D`: a member whose place differs between two
   origins of the same `D` is in reach, since the editor cannot know
   which the user had; the origins seen are the test domain's modules
   and the texts one edit of Σ from `D` that `parse` accepts, no others.
   For every `D` that `parse` refuses, every other member of `M` is a
   member of the editor's module at its place below the root class --
   class path, side or `header`, kind and name.
4. *Linear time*, in counted steps: the first read's, R's, the
   parser's over R's tokens and the fallback read's together, at most
   `EDITOR_STEPS_PER_TOKEN` (8) per token of the lexer's.
5. *The stack*: every depth-128 shape of both dialects fits a 1 MiB
   thread in a debug build, and the editor's stack per level is at most
   `parse`'s.
6. *The fixed cases*: the shapes the reviews of 2026-12-17 found and the
   user decided, and the readings the reference's tests pin, each with
   its members written out.

`recovery.rs`'s `every_single_damage_keeps_every_member_outside_its_reach`
holds promises 1 to 3 over every single damage of every module of the
default domain -- with `NS_NEXT_RECOVERY_EXHAUSTIVE=1` of every
well-formed module the tests write as well -- grouping the damages by
text, checking the domain's origins first and, where those break the
promise, the neighbouring origins, every text one edit of Σ from `D`
that `parse` accepts (`common/promises.rs`, `members_promised`,
`neighbouring_origins`; `promises_helpers.rs` holds the helpers to
hand-written cases). `the_fixed_cases_recover_as_pinned` holds promise 6.
`multi_damage_fuzzing_keeps_decision_16_and_declares_nothing` holds
promises 1 and 2 beyond a single damage: 2,000 texts a dialect from a
seed fresh at every run, which the test prints and
`NS_NEXT_RECOVERY_SEED` repeats, each the well-formed modules' with two
to five damages -- tokens deleted, tokens of Σ inserted, and a quote, a
comment's opener, an interpolation's or a character no token begins
with, after which the lexer refuses the rest -- answered without a panic
and without a diagnostic that describes a token as the start of a
member; `degenerate_sources_answer_a_module_and_invent_nothing` holds
them on sources with no module in them -- nothing, `class` alone, a lone
closer, openers or closers alone, and 10,000 random tokens.
`repair/tests.rs`'s
`editor_work_per_token_stays_below_the_bound_on_every_damage` holds
promise 4 -- the first read where the brackets balance, R, the parser
over R's tokens and the read to the end where neither R nor the parser
finds an error, counted by the entry's own `editor_read` -- over every
single deletion of a closer or a `.` in every module of
the goldens and the corpus and over the adversarial shapes on which
`the_pass_is_linear` holds R's own steps, 130,160 texts: at most 7.50
steps per token on a shape and 7.17 on a deletion, below
`EDITOR_STEPS_PER_TOKEN`, the measured maximum rounded up to a power of
two. It takes a minute without debug assertions, so it runs in the
nextest profile `release-checks` (`.config/nextest.toml`), which
`cargo xtask gates release-checks` runs in the CI on every pull request
that changes the runtime and on every push to `master`; the default
profile runs `editor_work_per_token_stays_below_the_bound`, the shapes
and every sixteenth deletion. `recovery.rs`'s
`the_editor_parse_is_linear_on_long_damaged_inputs` counts the work of
`parse_for_editor` over runs of open methods, of groups and classes left
open, of closers no group expects inside members, and of valid methods
and classes with factories before one refused member, whose brackets
balance, so that the first read and its speculations read the whole run,
four times a run doing at most four times the work, which catches work
the counted steps do not see. The work is every byte the lexer reads and
every token R and the parser fetch or peek at, a re-read after a
backtrack included, and R's and the parser's steps over their tables
(`work.rs`), counted only in a build with the feature `test-support`,
through the hidden `parse_for_editor_counting`, and compiled to nothing
in every other build. Past the depth guard each shape's work is exactly
linear in the run with a fixed part that is never negative, so the bound
needs no slack, and a rescan of one token in thousands breaks it. It is
counted, not timed: a clock measured the allocator as much as the parse,
the buffers of the long run alone above glibc's mmap threshold and so
faulted in afresh at every run.
`every_depth_128_shape_recovers_on_a_one_mebibyte_stack` holds promise 5's 1
MiB, and the figures of rule 7 its comparison;
`more_than_128_consecutive_unclosed_methods_keep_every_method` and
`a_keyword_message_of_eight_thousand_parts_keeps_the_members_after_it` hold that
a run of a thousand open methods keeps every one, one diagnostic each, and that
a message no budget limits leaves every member after it.

**R, the bracket-repair pass** (`parser/repair.rs`). R reads the lexer's
tokens once, left to right, with a stack of its own and no recursion,
each token pushed and popped once, each pattern walked back once, each
side-level head decided once. It answers the tokens to parse -- the
lexer's, less the tokens it drops, plus zero-width synthetic tokens --
one diagnostic for each token it dropped or wrote, and its placements. It
decides the skeleton -- a class's header, instance side and class side
and which closer may end each, where a class side begins, each method
body's end, which bounds its member, and the end of input -- and, where
a body's end depends on it, five families of repairs inside code:

1. it drops an opener no group can be (a surplus opener, below);
2. it closes a group open inside a type at the type's last `>`, where
   the head's end follows;
3. it writes a lost type `>`;
4. it writes a lost body opener;
5. it closes an interpolation the text never ends at a closer of a
   group around it.

These are evidence for where a body, a side or a group ends, and so
part of the skeleton. R places a side's end from the bracket stack
before the parser reads, so deciding which opener has no partner
decides the skeleton, and the parser would decide it too late. Each is
a local token test that fires only where the stack shows damage. It
decides only a body's, a side's or a group's end, and it uses no follow
condition of the grammar beyond the token pair it reads and no class
head. The other repairs
inside a member are the parser's.

- *Groups* are `( )`, `[ ]`, `{ }` and an interpolation; a type's `< >`
  is none, but a group open inside a type when its last `>` is followed
  by a head's end -- Newspeak3's `=`, the body's opener -- lost its
  closer and closes before the `>`, in a member's head and in a class's
  head up to its factory's pattern's end alike; and NewspeakNext's body
  opener after a whole type at a member level, `<{:A | B} {`, ends the
  type with a synthetic `>`. A Newspeak3 head whose type lost its `>` is
  not repaired: `class A < Integer = (` is a valid binary factory pattern
  in its own right, so a synthetic `>` would guess between two readings.
  A closer of a group around an interpolation the text never ends ends
  the interpolation first. A backward scan before the pass counts, for
  each position, the closers after it that close a group opened before
  it (`free_closers.rs`): `missing` -- the groups open that the text never
  closes -- decides every closing R does, so that a head inside a group
  the text closes later stays a statement.
- *Closers* (rule 1). A closer of no open group is dropped at a side's or
  a header's level and left to the parser inside a member. A closer of a
  header, a side or a body that the text after it can spare is dropped
  where its group cannot end yet -- a side after an access modifier, with
  a class's head unfinished or inside its last member's head, a header
  with its slot section or a type open, a body after a `^`, an operator,
  a keyword, a `:`, a `::=`, an `=` or a `<` -- or where what follows
  cannot follow the group (rule 3); of two closers, the later. A group of
  the body bracket that no expression and no body can be -- after the
  `.` ending a return, beginning with a binary operator, at a member
  level beginning no body, class or lazy slot, in Newspeak3's code a `(`
  after an operand or holding statements not after a head's `=`, in
  NewspeakNext's a `{` after an operand -- is a surplus opener: the
  opener is dropped, and the closer closes the group below. A closer
  after a member's access modifier or a lazy slot's `lazy` ends no side.
- *Member evidence* (rule 2). A head no statement can hold is certain: in
  NewspeakNext by its tokens, `[access] method pattern [-> type] [where]
  {`, `class Name`, a lazy slot's `name =`; in Newspeak3 bottom up, a `(`
  group after a pattern's `=` that is empty, begins with `|`, holds a
  `.`, a return at a statement's start or a certain head, the pattern the
  shortest suffix before the `=` that can follow what stands before it --
  a joined `||=` or `||>` one selector, a `|` after a `||` and the
  closers read past the operator's too. A NewspeakNext object literal's
  own group holds its members as a side does, a literal nested in
  another one's included: a head at its level is its member, and a
  certain head in a group inside it lifts to the innermost literal. At a
  certain head the groups above
  the innermost entry that can hold a member close before it, where the
  text never closes them. A method's head followed by what only a body
  begins -- a literal, a setter keyword, a `^` but before a return type
  and its `=`, NewspeakNext's `return` -- gets a synthetic body opener. A
  lazy slot's prefix and `::=` end a lazy slot that lost its `.`.
- *The skeleton* (rule 3, §6). The module's class and a class nested in
  a side take one rule (`Skeleton::count`): where the text closes the
  class's extent, its groups are counted from the extent's end. The
  extent runs from the class's name over its level, each group jumped to
  its partner, to the level's end -- the end of input, or the closer of
  the side the class stands in -- or to where the next member begins: a
  class's head, a member's head once a group of the skeleton was read, a
  method's body past the instance side, a `.` in a named class's head
  before the skeleton, as a body-less declaration's; tokens of no member
  after the last candidate up to the level's end describe no skeleton.
  It closes where the rest of the level reaches the level's end too,
  every group in it has its partner, no closer of the level stands in
  it, no group around a nested class is left open, and no bracket from
  the name on shifts the pairs around it -- an opener the text never
  closes, a closer no opener takes (`FreeClosers`), but for an opener
  inside a head's type whose `>` ends the head, which the pass closes
  there (`Heads::head_types`, read as the pass reads a type, a class
  head's factory types included, and no type holding an
  interpolation's piece; a type read as one that lost a bracket is a
  head's only where no pair of the text's own crosses it, `Nesting`, or
  where the text leaves an opener before it unpaired: on a text whose
  every opener pairs, a stretch a pair crosses is no type, as an
  expression's `( a < b ) + ( c > ( d ) )`, which the pass reads as no
  type, while a bracket a type lost that pairs outside it, with the
  closer of a group of its kind around the type, `( m ^<(Integer> = (
  ^1 ) )`, leaves the outermost such group's opener unpaired). The
  class's reader classifies the head's groups up to the first candidate
  for the skeleton; from there every group of the body bracket is one, so that a
  stray token in the head moves no group. The last candidate is the
  instance side, or the class side where a `:` came before it; the one
  before the instance side the header; three without a `:`, the first
  holding no parenthesized expression, a header, an instance side and a
  class side that lost its colon. A class side that lost its colon is
  not recognised otherwise: its three groups are read as a group before
  the header, the header and the instance side. Where
  the extent does not close, the head is read token by token by its
  reader, as below; where the pass closes a group otherwise than the
  text pairs it -- a synthetic closer, a closer of another group, but
  for a group a head's type closes at its `>` -- the skeletons of the
  classes nested in a side still open are forgotten and read on by the
  pending state, the module's class's kept, since its groups are the
  module level's (`Pass::pop`). A name the module begins with before
  its class, `class class A`, is its language id to the pass as to the
  parser (`Heads::language_id_at`). `repair/tests.rs`'s
  `a_nested_class_is_placed_as_the_modules_class` holds the rule: each
  text `parse` accepts of the goldens, the corpus, their deletions
  outside the instance side's members and the generated programs, read
  as the module's class and wrapped as a class nested in another,
  places the class's groups alike; it runs over every text in the
  nextest profile `release-checks` (794,099 texts, 54,773 compared) and
  over every 256th in the default profile. How many members the pass
  keeps on a damaged text is best effort: such a text is held only to
  decision 16, nothing invented, promise 3, linear time and the stack
  bound.
  A class's head has one reader, `ClassReader`, which a class's
  skeleton, the pass at a member level and a code group's class take:
  each hands it the head's tokens and groups as it passes them -- a
  closer the pass drops none, a group the text never closes where rule 1
  closes it -- and asks it at a body bracket's opener, so that it reads a
  head as its consumer sees it; a head's parts are decided once
  (`Heads::class_head`). A header's opener is the first
  opener of the body bracket after the class head outside every group
  opened since `class`, none inside its factory's pattern, where clause
  included; in its superclass clause a `<` where an operand is expected
  opens a pattern literal and a `>` closes one, and every other `<` and
  `>` is an operator, as is a `|`, a `||` or an `=` after an operand or
  after the `<-:` of an asynchronous message (`ClausePatterns`). A group
  after an operator, a keyword, a `<-:` or a binary selector that closed
  no pattern literal is the clause's argument, one after a `:` a class
  side's or a block's, a NewspeakNext object
  literal where an operand is expected holds its own groups, its clause
  read as a class's, and every other group is the header: on refused
  text a stray token before it leaves it the header. Newspeak3's group
  right after the class's `=` is its header but where a binary factory's
  `=` came first and a third group follows. After the header's
  closer comes the instance side; after a side's, a class side's `:` and
  opener, the end of input, or for a nested class the enclosing side's
  closer or a member's head. A `:` and an
  opener begin the class side of the innermost class whose instance side
  is open; a class side holds methods only, so a class head or a lazy
  slot there closes it. Where the module's level ends with a closer of no
  group, a `:` and a group, the module's class's instance side lost its
  opener, and a synthetic one begins it after the header -- unless two
  groups follow, type parameters read past; and one group after the
  class's clause that is empty or begins with `|` or `||` is the
  header, as `parse` reads it.
- *The end of input* (rule 4) closes every open group.

R places every header, side and method body it opens, from its opener to
its closer, and every member at a side's level, from its first token to
the token that ends its reach -- the next member's first token or the
side's closer. Its diagnostics name the group and what the closer stands
before -- `expected `)` to close the method's body before the next
member` -- or the closer it dropped, `unexpected `)`: the instance side
cannot end here`, under the group's production rule.

**The parser's local repair** (`Parser::reading_repaired_stream`), the
editor's mode of the one parser; `parse` and `parse_code_body` never set
it.

- *Bounds.* A placed header's, side's or body's content is read with its
  closer standing as the end of input, and a placed member with the
  token ending its reach so standing (`push_bound`, the token's kind
  replaced by `EndOfInput` for the one call); what a member's parse leaves
  before its bound is skipped with one diagnostic, and a token at a
  side's level that starts no placed member likewise, up to the next;
  a zero-width closer R wrote in such a run is passed as a skipped one,
  so that R's diagnostic for it goes with it and the run shows one
  error, not one per group it left open
  (`Parser::pass_skipped_token`).
- *Closers.* The parser keeps the closers its open groups expect
  (`open_closers`). A production expecting its closer that meets a bound,
  the end of input or a closer an enclosing group expects inserts a
  zero-width closer before it, with the production's own refusal
  (`repair_closer`); one that meets a closer no group expects skips it,
  `unexpected `]`: it closes no open group`. A zero-width closer R wrote
  for a group the parser closed already is passed silently, and a real
  closer of the group's kind ends a group R's zero-width closer bounds.
- *A class's groups.* Each class declaration is read with the groups R
  placed for it (`ClassGroups`, R's `PlacedClass`, looked up by the
  index of its `class`; none for an object literal): what its head's
  parse leaves before its header is skipped with one diagnostic, as is
  what stands between the header and the instance side, and what stands
  between the instance side and the class side but its `:`, which is
  taken as written, with one refusal, where R placed a class side that
  lost it (`Parser::class_body_ahead`, `class_side_ahead`,
  `class_class_side_ahead`).
- *Off in this mode*: rule 1's statement re-look below, its speculative
  member parses, its memo and its budget, and a skip stopping at a member
  start that is no placed member's first token.

**The measuring instrument.** `tests/common/reference_repair.rs` computes
a minimal repair: the edits of Σ -- an insertion costing 1, a deletion 2,
the closers that close the groups open at the end of input nothing --
after which `parse` accepts, of least cost and, among those, the latest;
its members by place are the reading the measuring run
(`recovery_measurement.rs`, `NS_NEXT_RECOVERY_MEASURE=1`) compares the
editor's with. No test fails on a disagreement with it.
Over every single damage of the default domain's 208 modules, 55,975
damaged texts the reference repairs within its bound of two, the editor's
members equal the reference's in 44,696 and its edits in 13,203, and of
the members that differ, 1,125 texts differ only where the reference's
lie outside the reach; over a sample of 2,000 generated programs (seed
17, from the directory the `lean` group last wrote, which draws fresh
programs at every run), 258,568 repaired texts, the members equal in
251,915 and the edits in 59,734, 505 differing outside the reach.

The rules below are the parser's own recovery, `parse`'s after its first
diagnostic and, but for rule 1's re-look, the editor's within R's
placements.

**Resynchronisation.** Two means:

- *Balanced skipping* (`Parser::skip_balanced`): `( )`, `[ ]` and `{ }` are
  skipped whole, each closer matching the group it closes, never to the
  first closing bracket of any kind. A skip stops at a token it was asked to
  stop at outside every group, at a closer no skipped group opened -- an
  owner's -- at a member start (once rule 1's budget is spent, only a
  nested class or a lazy slot), or at the end of input.
- *A member start* (`Parser::at_member_start`): what opens a member of a
  class side, an access modifier before it included -- a nested class,
  `class` and a name (`at_nested_class`); a lazy slot's modifiers and name
  (`at_lazy_slot_prefix`); a method, a message pattern, `=` and `(`, in
  NewspeakNext the word `method` after the access modifier, which commits
  the member whatever follows it (`looks_like_method`, `method_head`;
  `r[syntax.next.method]`). A bare `= (` has no pattern and starts no
  method. A category string starts no
  member: the grammar has a category only at a module's head.

**The rules.**

1. **Method body.** A body ends at its `)`, at a `]` or the end of input --
   in NewspeakNext at its `}`, a `)` or the end of input
   (`Parser::at_body_close`) -- and at a member start after a statement. A
   missing `)` is reported once; what is left is skipped, balanced, up to a
   member start or the method's `)`, which the method then takes. So the method
   being typed, `foo = (` with its body unfinished, keeps every member after it
   and the class side.

   A half-typed body usually runs on into the next member as one
   expression: `^1` above `second = ( ^2 )` parses as `1 second = ( … )`,
   and the error, the `^` inside the parenthesis, comes after `second` was
   consumed. So a statement that reported an error is looked at again
   (`parse_statement`). It swallowed a member when, from its first token up
   to its first error, a member starts that holds that error
   (`member_holding_error`): one that parses on its own without an error
   through its `)`, or with a clean body up to where an unclosed body ends,
   and ends past the error (`speculative_member_end`); and that stands
   inside no block or tuple the statement opened (`inside_block_or_tuple`)
   -- in `[:each | each = ( ^each ) ]` the `|` starts no binary method, and
   the member is the block's content. The statement is then parsed again,
   its first diagnostics dropped, with that member start read as the end of
   input: the token is replaced by `EndOfInput` for the one call and its
   span pushed on the parser's `bounds` stack, and `bump` never passes an
   end of input, so nothing parsed under the bound reaches past it. A block
   in the statement bounds its own statements the same way, inside it. A
   diagnostic at a bound says it found "the start of the next member"
   (`Parser::found`), not an end of input the source does not have. When
   the member starts at the statement's first token there is no statement,
   and the body ends there. A statement without an error is never looked at
   again, and the speculative parses run under the depth guard (rule 7).

   In NewspeakNext a member's body is no part of an expression -- no
   expression goes on at a `{` after a name or a selector -- so the
   half-typed body's statement ends before the member's `{` without an
   error of its own: `return 1` above `method second { return 2 }` reads
   `return 1 method second`, and `{` is where the statement fails. A statement
   that ends at a token that neither ends it, a `.` or the body's close, nor
   starts a member takes that token as its first error
   (`Parser::unended_statement`), and the member holding it is found and the
   statement parsed again as at an error inside it, the refusal the body reports
   there kept as the one the recovery drops. So a NewspeakNext method being
   typed keeps every member after it and the class side too, whether it holds a
   return, a statement or nothing yet. A Newspeak3 statement is never so looked
   at: its member's `= (` continues the expression, which meets the error
   inside the member. For the same reason a NewspeakNext member stands
   inside no closure or tuple: none holds a member's head, so a member
   found there is the class's, the group left unclosed above it, as the
   recovery inside the group ends it there (`inside_block_or_tuple`), and
   the one `}` that closes a closure and a class's group decides nothing.
   And an object literal's gap is no error the member search starts from
   (`Parser::first_broken_place_since`): the parser reads the literal on
   whole after refusing it, so a complete one, whose `object {` reads as a
   method's head, keeps the members after it, and `parse` names its gap
   once. A literal without its class body, `object extends`, ends where
   its clause does, so the `}`, `)` or `.` after it stays the enclosing
   construct's.

   Whether the member stands inside a block or a tuple is answered without
   walking the tokens after it: the first closer after a token that closes
   nothing opened after it -- its free closer -- is computed once per parse,
   the first time the question is asked (`FreeClosers`), and the groups the
   statement opened before the member are kept as the scan moves on
   (`OpenGroups`). Each statement of a run of consecutive unclosed methods
   asks again for every method after it, so the end a speculative parse
   found is kept, keyed by the member's offset and the bound it ran under
   (`member_ends`); an answer the depth guard or a spent budget cut short is
   not kept.

   The recovery's work has one budget, `RECOVERY_WORK_PER_TOKEN` (256)
   steps per token of the source, never refilled. It pays for every token a
   speculative member parse or a re-parse consumes, every position the scan
   for a member passes, each look up of a free closer, and each member-start
   check the scan or a recovery skip (rules 2 and 3) makes at a token it
   passes, the check's lookahead included -- a method pattern is read to its
   end, and one begins at every keyword of a long keyword message. A
   speculative member can hold another, and without the budget the work
   grows exponentially with the nesting of half-typed members. Once it is
   spent no statement is looked at again, and a skip stops only at the
   member starts that take a fixed look, a nested class and a lazy slot:
   the file folds worse, never wrongly. The parse's work stays linear in the
   source: the budget's, one pass besides, and the speculative parses in
   flight when it ran out, which finish as plain passes over their part of
   the source, no more of them than the depth guard lets nest.
2. **Statements.** After an error in a statement the rest of it is
   skipped, balanced, to its `.`, a stray `}` with it, and the body goes on
   with the next statement rather than ending. What
   follows a return is skipped to the body's close with one diagnostic,
   unless a member starts there: then the body was never closed, which its
   method reports. An expression that consumed nothing has reported its
   token already and gets no second diagnostic for the `.` missing after it.
3. **Class sides.** A run of tokens no member starts is skipped, balanced,
   up to the next member start, `)` or the end of input, with one
   diagnostic for the run.
4. **Parenthesis, block, tuple, slot section, type annotation.** A missing
   closer is looked for, balanced, and the search never takes an owner's:
   - a parenthesis holds one expression; what follows it is skipped to its
     `)` but stops at a `.`, which means the parenthesis was never closed;
   - a block's body ends at a `)` or `]`; without its `]` the block ends at
     its last token and leaves the method's `)` to the method; a
     NewspeakNext closure's ends at a `}` or `)`, without its `}` at its
     last token;
   - a tuple skips junk after an element to the next `.`, keeping the
     elements after it, and stops at its own `}` -- a NewspeakNext
     tuple's `]` -- and at an enclosing body's close;
   - a slot section ends at its bar or at a closing bracket, which no slot
     holds at its top level; a slot without its name is skipped to its `.`
     or the bar;
   - a type that does not follow the type grammar is refused with one
     diagnostic and skipped, its nested groups each closed by their own
     closer: a closer the type did not open, `=`, `::=` or the end of input
     ends it, so in `| a <Foo |` then `)` the header's `)` stays the
     header's.

   A parenthesis or a tuple element whose expression consumed nothing gets
   one diagnostic, not a second for the closer or the `.` missing after it.
5. **No invented declarations.** A declaration whose name is missing is left
   out rather than given an empty name (`Parser::declared_identifier`
   answers `None`): a block parameter, a lazy slot, a superclass or `<:`
   clause whose receiver or `outer` name is missing -- a `<:` clause left
   out still lets the class end at its `.`. A nested class always has its
   name, since `class` and a name are what start one. A message pattern
   missing its selector or a parameter is left out whole, its tokens
   consumed: a method with it, and a class's factory pattern becomes `None`.
   A cascade message that is not there is left out. The one exception is a
   root class with no name: it stays, with an empty name, because without it
   there is no module, and as no class's member it collides with nothing.
   Placeholder nodes exist only for expressions (`Literal::Nil`). So the
   resolver can run on a recovered module: recovery declares nothing the
   source does not contain, so it causes no duplicate or clashing
   declaration the resolver would report, and an unbound name is a send in
   Newspeak, not an error.
6. **Spans.** A node recovery ended early ends at the last token it consumed
   (`Parser::previous_span`), never at an unrelated token after it: a
   method, a code body, a block, a tuple, a slot, a lazy slot without its
   `.`, and a class's groups. An editor's folds end there.
7. **Depth guards** (`r[syntax.nesting-limit]`). One depth counter,
   `MAX_DEPTH` (128), guards every recursion malformed source controls:
   `parse_primary`, `parse_class_declaration`, a chain of setter keywords
   (`x:: x:: …`),
   nested pattern literals, and the speculative member parses of rule 1.
   Past it the parser reports one diagnostic and skips to a structural
   token, so hostile input answers diagnostics, never a stack overflow.
   On x86-64 Windows -- each figure the slope of the smallest thread
   stack the text parses on, which Windows takes in 64 KiB steps, over
   every depth from 2 to 128, good to about 0.05 KiB, where the smallest
   stacks at 128 and 64 levels alone resolve one step between them -- a
   nested class inside a method the text left open is `parse`'s
   costliest level, each passing through the method's statement and its
   speculative member parse as well: 7.7 KiB of the stack a level in a
   debug build and 7.2 in a release build, in either dialect, so that 128
   such levels take about 1 MiB of a debug build's stack, at the edge of
   a 1 MiB thread, a margin no test holds `parse` to yet (issue 432,
   below). The editor
   reads that text as nested classes, R closing each method before the
   class after it, at 3.8 KiB a level and 3.7. Every other shape --
   nested classes, parentheses, blocks, closures, tuples, classes in
   closed methods and class headers left open, closed or with every
   closer of their levels removed -- takes from 2.8 to 4.7 KiB a level in
   either build and either entry. The editor's level is never larger
   than `parse`'s by more than the measurement resolves, and smaller
   where R's reading nests less: blocks and closures at 3.5 KiB against
   4.7 in a release build, and NewspeakNext's class headers left open,
   which R closes, at none. The frames
   the recursion passes through -- the class's head, its inheritance,
   its body, its sides -- keep what they do before and after it in
   frames of their own, marked `#[inline(never)]` so that the compiler
   does not fold them back, the head, the inheritance and the header's
   group are boxed, and a declaration is built boxed after its sides are
   read. The editor's own work keeps to frames of its own too -- a side
   or a class side R placed, a method body's opener and closer and a
   class side's closer in its mode -- and a side R did not place is read
   by `parse`'s own frame, so that neither entry's level grows for the
   other's.

   A chain of messages, `a b c + d …`, is not guarded: it is built in a
   loop, but each send holds the one before it as its receiver, so the
   tree nests as deep as the chain is long, and every length is valid. A
   run of unclosed methods past the guard makes one too, the first
   method's statement taking the rest of the run. So the tree is never
   taken apart by recursion along a receiver: `Send`'s `Drop` takes the
   chain link by link, the resolver's walk does too (`resolve_send`), and
   the editor's (`ns-analyzer`'s semantic tokens and folds) takes each chain
   from `Send::receiver_chain`. 128,000 unclosed methods, or a valid chain
   of a million messages, parse and are analysed on the server's 8 MiB, and
   on 1 MiB. `Send`'s `Clone`, `PartialEq` and `Debug` take the chain link
   by link as well, each destructuring every struct whole so that a new
   field fails to compile there, and so do the printer and
   `Module::without_positions` ([formatting.md](formatting.md)).
   The compiler still recurses along a chain
   ([issue 277](../issues/0277-valid-method-whose-body-is-one-long-chain.md)).

A half-written NewspeakNext module keeps decision 16's two properties
([formal-model.md](formal-model.md)), and its class:
`crates/ns-syntax/tests/recovery.rs` holds an unclosed `{` at the end of
the file, a method's and a closure's, `class A extends` and nothing after
it, and an interpolation the file ends in -- `'a \(b`, one nested in
another and one in a multi-line string -- to an error under each rule
the text breaks and the members typed so far. The lexer reads an
interpolation the text ends in to the end of input and reports it
(`r[lex.next.string.interpolation]`), and the parser reports the `)`
missing at each level open (`r[syntax.next.interpolation]`), never more
than one diagnostic a level.

**Readings that follow from the rules.** Each is a consequence of R's
rules and the parser's local repair, none a special case in code. An
unfinished body whose next line is a valid expression is read as that
expression: in `first = ( x foo. bar = ( 2 )` above `baz = ( ^3 )`,
`bar = ( 2 )` is a comparison, no certain head, so the body ends before
`baz`; with `bar = ( ^2 )` the return makes `bar` a certain head, and the
body ends before it. A half-typed send whose selector reads, with the
member after it, as a certain head is that head: `^1 +` or `^dict at:`
above `second = ( ^2 )` makes the method `+ second` or `at: second`. A
nested class missing its closer takes the members after it, since the
closer may stand after any of them. Where the text has one closer too
many and either of two closers may be the surplus one -- a side's own
closer and a later one -- R takes the later; its reading of the class
side after it may differ from the user's, as with the one surplus closer
inside `class Deep = () ( ) dm = ( ^4 ) )`, which ends `Deep` early. No
count over the text decides it: ending the group there leaves every end
of the module's side possible that dropping the closer leaves, one
deletion either way, and telling them apart asks whether dropping a
later closer makes a module `parse` accepts. An editor folds such a file
worse, never wrongly, and promise 3 puts every member after such a
closer in reach.

`crates/ns-syntax/tests/recovery.rs` holds one test per typical in-progress
edit -- half a method, a statement after `^`, an unclosed block, a nested
class missing its `)`, an unclosed slot section, `| a <Foo |`, half a
keyword message -- each asserting that the members after the error
survive, with their names and spans, most of them also how many
diagnostics the fault gives. Each case left as it is, above, is pinned
there too, with the methods and the diagnostics it gives;
`parser::declaration`'s unit tests pin the depth guards, and its
`recovery_work_tests` hold the recovery to its budget, counted in steps per
token rather than timed; `ast.rs`'s
`a_long_chain_of_sends_drops_on_a_small_stack`,
`two_long_chains_of_sends_compare_on_a_small_stack` and
`a_long_chain_of_sends_formats_on_a_small_stack` pin the link-by-link
drop, comparison and `Debug` output.

Open: [issue 311](../issues/0311-editor-recovery-keeps-only-first-of-more-than.md),
`parse`'s diagnostics after the first stop at the 128th unclosed method;
[issue 312](../issues/0312-editor-recovery-work-budget-is-the-whole-parse.md),
`parse`'s recovery work budget is the whole parse's;
[issue 313](../issues/0313-editor-recovery-gives-two-diagnostics-for-one-missing.md),
editor recovery gives two diagnostics for the one missing `=` of `class
Module () (`;
[issue 314](../issues/0314-editor-recovery-can-describe-one-token-two-ways.md),
`parse` can describe one token two ways at one span;
[issue 348](../issues/0348-parse-for-editor-answer-to-source-too-long.md),
`parse_for_editor`'s answer to a source too long for a span has no test;
[issue 432](../issues/0432-parse-takes-a-mebibyte-of-stack-for-128-levels-in-open-methods.md),
`parse` takes about a mebibyte of a debug build's stack for 128 nested
classes in open methods;
[issue 433](../issues/0433-the-editors-repair-pass-keeps-fewer-members-than-it-could-on-some-damaged-texts.md),
the editor's repair pass keeps fewer members than it could on some
damaged texts, best effort.
