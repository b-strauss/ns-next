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
> (`lib.rs`), the recovery with its work budget (`parser/declaration.rs`,
> `parser/mod.rs`), the AST's `Delimiters`, and `Send`'s link-by-link drop,
> clone, equality, `Debug` and `receiver_chain` (`ast.rs`); for code
> compiled outside any module -- the debugger's evaluated expression --
> `parse_code_body` (`lib.rs`), a code body that is the whole input; the
> recovery's tests in `tests/recovery.rs`, the attachment's in
> `tests/attachment.rs`; the corpus benchmark in `benches/corpus.rs`. The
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
`r[syntax.next.inheritance-clause.parenthesized]`). The resolver and
both lowerings take an interpolation and a parenthesized receiver as
opaque: an interpolated string lowers to
`Literal::Unbuilt(Unbuilt::Interpolation)` and a superclass clause with
a parenthesized receiver to a clause body that loads
`Literal::Unbuilt(Unbuilt::ParenthesizedReceiver)`, each raising its
gap where it runs, never where it compiles (`r[semantics.gap.interpolation]`,
`r[semantics.gap.parenthesized-receiver]`). NewspeakNext's types write a block type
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
`r[syntax.next.slot-section]`). Where
the reference parser's optional parts give way to a closer's label --
a block type's parameter type and result type, a tuple type's first
element, a pattern keyword's value -- `parser/types.rs` and the
pattern's parser read them only where they may begin
(`type_begins_at`, `pattern_value_may_begin`), so that the refusal
names the closer's rule as the model's does.
The printer writes a module in its
dialect's brackets, so that a NewspeakNext module formats as NewspeakNext. The lexer decides the same dialect before the module's first token,
from the characters alone (`lexer::dialect_of`, `r[lex.next.dialect]`): the
first token after whitespace and comments, the identifier `NewspeakNext`,
selects NewspeakNext, anything else Newspeak3, so that a lexical rule of
NewspeakNext's own can hold from the first token on. That decision is the
module's dialect (`Parser::in_dialect`): on a source the lexer accepts the
language id is the first token and the two agree, and on one it refuses -- a
refused character, which leaves no token, before the id -- the id is checked
and the lexer's decision stands, so that the tokens and the productions are
always one dialect's. `Lexer::new` takes the dialect -- `dialect_of`'s for a
whole source, the module's for a fragment of one, as the hints' edits, the
debugger's call names and the parser's split of a closing `>` lex -- and the
lexer branches on it for NewspeakNext's own lexical structure -- its
numbers and bars, its strings with their escapes and interpolations, its
raw and multi-line strings and its quoted symbols, the `lex.next.*`
rules (`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`,
`r[lex.next.binary-selector]`, `r[lex.next.string]`) -- so that a
split's rest is read as the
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
the alignment pin, three runs each, the benchmark of "The corpus as a
parser gate"), that took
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
container (`Inner(n)`, after the container's `n`-th own token). The
anchors count the parser's final tokens, `3 -4` as three, and leave out
the tokens of an empty slot section, empty temporaries and an empty class
side, which a reprint drops. The class comment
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
the runtime pays for comment attachment and discards the comments.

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
  closes both patterns with the one token `>>` in Newspeak3. The runtime lowers a pattern
  literal to the error naming the gap ("What is kept but ignored, and what a
  reprint drops").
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

A NewspeakNext interpolated string and a superclass clause with a
parenthesized receiver fail the same way (`r[semantics.gap.interpolation]`,
`r[semantics.gap.parenthesized-receiver]`): an interpolated string lowers
to `Literal::Unbuilt(Unbuilt::Interpolation)`, which raises `an
interpolated string needs interpolation, which ns-next does not build
yet` before any of its expressions runs, and a declaration whose
superclass clause or mixin application has such a receiver compiles its
clause's body as one that loads
`Literal::Unbuilt(Unbuilt::ParenthesizedReceiver)`, which raises `a
superclass clause's parenthesized receiver is not built yet` where the
clause is evaluated, before any receiver of it runs
(`interpreter::nested::superclass_clause_unbuilt`). The resolver walks
neither, so a name inside one is never resolved and a local it assigns
counts as no write.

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
them (§5.10, §5.9; decided with the user on 2026-09-27); a bare `super`, which
the runtime once raised on only when it ran, never reaches it.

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
*Unimplemented* are not parsed, by decision (2026-09-27), and would each be
a design of its own rather than a conformance fix:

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

The corpus is also what the frontend is timed on:
`cargo bench -p ns-syntax --bench corpus` lexes (`lex`), parses (`parse`)
and parses for an editor (`parse_for_editor`) every module, one module
after another in each of 20 rounds, and reports each module's median per
phase and the minimum, median and maximum of the corpus's total
(`crates/ns-syntax/benches/corpus.rs`, whose doc comment lists the options;
`--csv` keeps the medians for a comparison). It is `std` alone, with no
benchmark framework, and runs in the release profile.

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
  so nothing compiled ever sees a recovered module.
- `ns_syntax::parse_for_editor` always answers an `EditorParse`: `tokens`,
  the lexer's, before the parser splits any; `module`, recovered where the
  source has errors, its comments attached as `parse` attaches them;
  `comments`, every comment in source order, consecutive `///` lines as
  one ("Comments"), for the folds; and `diagnostics`, the lexer's, then
  the parser's. A lexer error does not stop the parse: the lexer answers a
  complete token stream beside its errors, an unterminated string or
  comment running to the end of the file. A source longer than a span can
  address answers a root class with an empty name and nothing in it, and
  the one `source_too_long` diagnostic. On a source without errors both
  entries answer the same module, which `ns-analyzer`'s
  `the_editor_parse_agrees_with_parse` checks over every corpus module,
  golden and the kernel.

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
answers every diagnostic the lexer and the parser met, in the order
they met them, the conditions of a source that fails to derive among
them, since an editor shows each where it stands.

**Resynchronisation.** Two means:

- *Balanced skipping* (`Parser::skip_balanced`): `( )`, `[ ]` and `{ }` are
  skipped whole, each closer matching the group it closes, never to the
  first closing bracket of any kind. A skip stops at a token it was asked to
  stop at outside every group, at a closer no skipped group opened -- an
  owner's -- at a member start (once rule 1's budget is spent, only a
  nested class or a lazy slot), at a class side's start (rule 1), or at
  the end of input.
- *A member start* (`Parser::at_member_start`): what opens a member of a
  class side, an access modifier before it included -- a nested class,
  `class` and a name (`at_nested_class`); a lazy slot's modifiers and name
  (`at_lazy_slot_prefix`); a method, a message pattern, `=` and `(`, in
  NewspeakNext a message pattern and `{` (`looks_like_method`). A bare
  `= (` has no pattern and starts no method. A category string starts no
  member: the grammar has a category only at a module's head.

**The rules.**

1. **Method body.** A body ends at its `)`, at a `]` or the end of input --
   in NewspeakNext at its `}`, a `)` or the end of input -- and at a class
   side's start (below) (`Parser::at_body_close`) -- and at a member start after a statement. A missing `)` is reported once;
   what is left is skipped, balanced, up to a member start or the method's
   `)`, which the method then takes. So the method being typed, `foo = (`
   with its body unfinished, keeps every member after it and the class side.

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
   error of its own: `^1` above `second { ^2 }` reads `^1 second`, and
   `{` is where the statement fails. A statement that ends at a token
   that neither ends it, a `.` or the body's close, nor starts a member
   takes that token as its first error (`Parser::unended_statement`), and
   the member holding it is found and the statement parsed again as at an
   error inside it, the refusal the body reports there kept as the one
   the recovery drops. So a NewspeakNext method being typed keeps every
   member after it and the class side too, whether it holds a return, a
   statement or nothing yet. A Newspeak3 statement is so looked at for
   the editor alone, where it stops without an error inside it -- a
   cascade's last message above `second = ( ^2 )` reads `; second` and
   stops at the `=`; elsewhere its member's `= (` continues the
   expression, which meets the error inside the member.

   Where a NewspeakNext member can stand is decided by the brace
   structure of the whole text (`Parser::in_member_scope`). A member is
   one of the innermost side being read where it is asked -- the class's,
   or an object literal's, whose class body is a member scope of its own
   (`Parser::member_scopes`) -- only if the closers after it close no
   group opened between that side's `{` and the member: at most as many
   as are open just inside the side, the groups between left unclosed
   above it. So a member's head inside a closure or a tuple the text
   closes again, `^{ second { ^2 } }`, is that group's content, one below
   a closure the text leaves open is the class's, and `j` below a
   half-typed method of an object literal is the literal's, never the
   class's. The count is the text's, so every statement that asks about
   one member answers alike, the closure's own and the one around the
   closure, and it is computed once per parse with the free closers
   (`FreeClosers::closers_to_end`, `FreeClosers::depth_inside`). A member
   start a statement or a body ends at, a skip stops at and the member
   search finds all ask it (`Parser::at_member_start`). For the editor a
   nested class the count does not place in the side stands all the same
   where no statement reads its text, as in Newspeak3 (below): `class Foo
   {} { … }` after `x foo: ( y` or `x foo.` is read by no statement,
   since no expression goes on at a `{` after a name. A member the
   search finds is also followed by what may follow a member there -- the
   next member, a `}` or the end of input (`member_scope_goes_on`): `each
   foo` above `{ 1 } value.` reads `foo { 1 }` as a member's head and
   body, but `value.` stands in no side, and the method keeps its
   statements. The search looks at every error of a NewspeakNext
   statement, and the place it stops unended, for a member that holds the
   first of them at or after its start: an error inside a closure the
   statement closed again can stand before the member it swallowed,
   `^{ class {} }` above `second { ^2 }`. A class side begins at a `: {`
   that stands after a `}` where a member of the side being read may
   stand, as the class skeleton decides (below;
   `Parser::class_side_starts_at`): a body, a balanced skip and an
   instance side's members end there, refused as any token no member
   begins with, so a method that took its side's `}` leaves the class
   side the class's. A `: {` is no class side by its tokens alone: a
   block type whose parameter is a block type, `{:{:Integer} :{:Integer}
   | Integer}`, holds one, the `}` before it closing a type's group
   (`Parser::type_group`): every group inside an open `<…>`, the type
   grammar's only brackets -- a `<` whose `>` at its level follows
   before anything no type holds, a name, a `:`, a bar, a `;`, a `/`, a
   `,` and groups holding only those being what one holds, so that a
   comparison's `<` opens none and a group holding a statement, `{ ^f
   }`, ends every type around it -- and every group inside a type's
   group, as each of
   `<{:Integer :{:Integer} :{:Integer} | Integer}>`'s, `List[Integer]`'s
   and `<[:Integer :(Integer | String) | Integer]>`'s; and a block type
   parameter's, whose opening bracket follows a `:` right after a
   group's opening bracket or a type group's closer, which keeps it a
   type's where a stray closer cut it off from its `<`. A class side's
   `:` follows a side's `}`, so
   `} : {` after a nested class's class side is the class side of the
   class around it. A refused type's skip ends, beside its own `>`, at a
   member's head after a closer or a `.` and at a side's closer before a
   class side's `:` (`Parser::member_bounds_refused_type`), neither of
   which a type holds, and a keyword pattern ends with it: `n: f
   <{:Integer | Integer x { ^f }` above `p { ^5 }` and `} : { k }` is
   the method `n:`, then `p` and the class side `k` where the text
   places them, not a type over the rest of the file. For the editor it
   ends as well at a body's opening bracket after a name or a `>` --
   but before a `:`, which begins a block type, since a body takes no
   parameters --, or after a closer of a group no type holds
   (`Parser::body_ends_refused_type`), so each of a run of methods whose
   types lost their `>` keeps its body; `parse` refuses the type whole.
   These bounds are asked only outside every group the type owns -- a
   group the text closes that is a type's or holds only what a type
   holds (`Parser::type_owns_group_at_cursor`) --, and a closer of such
   a group is the type's: `c: f <{:} {:Integer | Integer} :{:Integer |
   Integer} | Integer}> { ^f }` in a class whose header lost its closer
   keeps the class side after it. A group the text never closes runs to
   its end, so there the bounds decide. Where the recovery reads lost
   closers -- in NewspeakNext, and for Newspeak3's editor
   (`Parser::recovers_lost_closers`) --, a `>` inside type arguments'
   brackets the skip opened, no `<` open inside them, closes
   the type whose `]` was lost: `| u <List[Integer> | ^{ :e
   <List[Integer> | e }` holds two types, each ending at its own `>`,
   never one up to the closure's `}`. Whether a head
   derives there is asked with the head's own refused types ending at
   the first name or keyword after a closer
   (`Parser::type_ended_before_cursor`), so the question reads one
   head and the skip stays linear. Closers between a class side's `:` and its opening
   bracket, `} : } {`, are surplus: refused, passed over, and the group
   is the class side (`Parser::colon_before_group`).
   A `)` that ends a NewspeakNext method's body closes nothing, and is
   skipped with the rest of it. A slot section the text leaves open ends
   at a member start. An
   object literal's gap is no error the member search starts from
   (`Parser::first_broken_place_since`, `Parser::broken_places_since`),
   nor one that makes a member found unclean (`clean_since`): the parser
   reads the literal on whole after refusing it, so a complete one, whose
   `object {` reads as a method's head, keeps the members after it, and
   `parse` names its gap once. A literal without its class body,
   `object extends`, ends where its clause does, so the `}`, `)` or `.`
   after it stays the enclosing construct's.

   A lost closer leaves members the text's structure still places, and
   the recovery reads them there (`Parser::recovers_lost_closers`). The
   rule it follows, by the user's decision, is one class skeleton
   (`parser/skeleton.rs`): where a class's groups begin and end is
   decided from §6's shape of a class, the free closers of the whole
   text and the member heads it holds, by its tokens and never by its
   layout. Five questions are answered once and kept -- a header's end,
   which groups hold no member's head, a class side's start at each `:`
   for the side being read, whether a group is a type's or holds what no
   type holds, and where a slot an initializer swallowed begins --, the
   rest read afresh where they are asked from a few tokens and the
   member heads they name -- whether closers before a side's opening
   bracket are surplus, whether a class side's nested class or lazy slot
   is the enclosing side's, whether a refused type ends at the cursor
   --,
   and every reader asks the skeleton: the header's reader, both side
   loops, a skip, the enclosing side's check, the members after the
   top-level class and the slot readers. A side's end is its free
   closer, counted once per parse (`FreeClosers`), a member standing in
   the innermost side being read where no more closers follow it than
   that side's groups hold (`Parser::in_member_scope_of`). A header
   keeps its closer when the group it opens closes and the instance
   side's opening bracket follows. Otherwise the closer it takes is a
   later group's, and the header ends before the first group at its top
   level that holds a member's head at its own top level -- the instance
   side, the heads before it the header's initializer expressions -- or
   else before the first member's head at its top level, or the empty
   group right before that head, an empty instance side
   (`Parser::header_end`). A side's first token begins its first member,
   so only a group whose content begins with a member's head is a side;
   a group whose content begins otherwise, `(x + ( m = ( ^1 ) ) …`, or a
   closure with parameters, `x do: { :a | a`, and a bracket the text
   leaves open with no closer of its kind hold nothing past the header's
   end: the walk goes on inside them, where the instance side ends the
   header. A group's own scan for a member's head goes on inside a
   bracket the text leaves open as well, up to the group's end, and a
   group of the side's bracket behind such a bracket that begins with a
   member's head counts as a member: `(x do: [ :a | a` and `x do: { y
   at: [1` above the instance side keep it the instance side. A bracket
   left open is asked about its first token only where the walk meets
   it, and a group found to hold no member is kept so, with every open
   bracket its scan went on inside, so a run of open brackets is read
   once. The level is the header's from where its
   initializer expressions begin -- the level around the class where
   the text lost the header's opening bracket -- and ends at the next
   nested class, whose groups are its own, so a run of damaged headers
   walks each token once. No initializer expression holds a member's
   head: in NewspeakNext no expression goes on at a `{` after a name or
   a selector, and in Newspeak3 a head, `m = ( … )`, is a member's only
   where it parses as one through its closer
   (`Parser::speculative_member_end`). An object literal's class body is
   a side of its own, never the instance side of the class around it. So
   `class G { | x | m { ^1 } } class H {} { … }` is the class `G` with
   the method `m`, and the class `H` and every member after it stand in
   the side around `G`, where the text places them; two headers that
   lost their closers each end at their own members. The header's end
   bounds its initializer expressions, read as if the text ended there,
   so an unfinished last one, `x +` or `x at:`, never takes the
   instance side as its operand. `parse` keeps the
   refusal the header read without the skeleton meets first in front of
   the recovery's (`keep_plain_header_failure`), so that its first
   diagnostic is the book's label.

   A class side holds methods only, so a class side whose last method
   took its closer ends at a nested class or a lazy slot the side around
   the class may hold, which holds it and what follows
   (`Parser::at_member_of_enclosing_side`). For the editor a nested class
   whose header closes clean and whose instance side opens is a member
   however damaged its members are, but a statement may read its text
   too: `class` is an unreserved word, so `class name = (self other)`
   after `^`, a keyword or an operand is an expression, and the group
   after it the next statement's where the `.` between them was lost.
   The two readings are parsed, in both dialects, and one rule decides
   between them (`Parser::class_stands_in_statement`): where the side
   being read holds the class by the brace count
   (`Parser::in_member_scope`), the body around it missing its closer as
   the class reading says, the class stands; elsewhere it stands only
   where no statement reads its text -- statements read from the class's
   first token, bounded at its end, each beginning where the one before
   stopped, stop before the class's own parse first fails
   (`Parser::statements_read`) --, a tie going to the statement. So `x::
   self class name = (self other)` above
   `(x foo: 1) printString.` is a statement that lost its `.`, not a
   class `name`, and `class Foo = ( | a = . | ) ( bad = ( ^1 + ) … )`
   after a method left open is the class `Foo`. The method above such a
   class, left open, ends there (`clean_member_end`). The same two
   readings meet where a recovery skip over a code body's statements --
   a method's, an initializer's, a block's or a closure's
   (`Parser::skip_balanced_in_body`) -- opened a group and finds a
   member's head inside it: for the editor, in both dialects, the member
   ends the skip where the side being read holds it by the count, and
   elsewhere where statements read from the group's opening bracket
   (`Parser::statements_stop`, kept per statement start, so a run of
   groups is read once) stop before the member parses cleanly to its end,
   or, a method that does not, before its first failure
   (`Parser::method_failure`), a tie again going to the statement: `(a =
   (1)) printString` after a statement that lost its `.` is a
   comparison, never a method `a`. Between the members of a side no
   statement stands, so a skip there (`Parser::skip_balanced`) stops at
   every member's head, whatever the count: `B = () ( a = ( x foo ) b =
   ( 1 ) )`, its `class` lost, holds the methods `a` and `b`, read as a
   group of the side's that holds members. On the top-level class's
   class side, which no side surrounds, such a member is the class's
   instance side's. Nothing stands after the top-level class, so the
   members after a closer that ended one of its sides early -- a block's
   or a closure's opening bracket taken away above it -- are its own
   (`Parser::read_members_after_root`): a `: {` after a closer begins its
   class side where it has none, the methods right after its class side
   are the class side's, and a nested class or a lazy slot, with every
   member after it, the instance side's; a group that holds members is
   read as a side's, the class side's after a `:` and any surplus
   closers; what no member begins
   with between them is passed over. `parse` names the tokens after the class
   where the reference parser does. A temporaries' or a nested side's
   slot section the text leaves open ends at a member start, in
   Newspeak3 at one no slot definition derives as, since a method's
   `= (` is also a slot's initializer in parentheses; a slot that ends at
   the section's bar with only its `.` missing is a slot there, one that
   ends at a closer the method `public chain = ( … ) )` after a section
   the text left open (`Parser::slot_fails_here`). For the editor a slot's
   initializer that ends at neither its `.` nor the section's end lost
   its `.` where a slot definition derives from a word inside it at its
   own level, one with an access modifier, a type or an initializer:
   `'a' public protected ::= 'b'.` is the initializer `'a'` and the slot
   `public protected`, and `| a ::= 1 b ::= 2 c ::= 3. |` three slots
   (`Parser::parse_section_slot_initializer`). A text that
   derives as one initializer, `x = 3 y = 4.`, is valid Newspeak and
   stays one, as `parse` reads it. A simultaneous section that fails
   only by a slot's `.` missing before its closing bars is the section
   the text holds, `|| header = 1 ||` never an empty section before an
   initializer expression (`Parser::only_slot_dots_missing_since`). A
   NewspeakNext body whose first token is a bar that begins a binary
   method of the side, `|| other {`, holds no temporaries: no section
   holds a `{` after its first name, so the body lost its closer before
   the method (`Parser::parse_temporaries`). In NewspeakNext these hold
   for `parse_for_editor` and for `parse`, whose tree and first
   diagnostic they leave as they are, the slots' and the bar's for the
   editor alone; in Newspeak3, by the user's decision, for
   `parse_for_editor` alone, with the class side's start and the
   statement that stops unended (`Parser::unended_statement`), so that
   `parse`'s Newspeak3 tree and diagnostics stay as they are.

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
   the source, no more of them than the depth guard lets nest. Every
   speculative answer is kept -- where a member parses cleanly to
   (`member_ends`), where a method first fails (`method_failures`), where
   statements stop (`statement_stops`) and whether they read a class's
   text (`statement_readings`) -- keyed by its position and the bound it
   ran under, so each is parsed once wherever it is asked; the editor
   keeps an answer the depth guard or the budget cut short as well, the
   refusal standing for the position. Where the guard refuses the
   editor's speculation, the speculation ends there: the text from the
   refusal on reads as the end of input until the outermost speculation
   ends (`Parser::cut_speculation`). So a text nesting candidate classes
   or members past the guard is read once by the parse and at most to the
   guard's depth by each speculation, never again by each speculation
   above it -- which, each skipping to its own bound, cost time quadratic
   and, its answers asked afresh, exponential in the nesting.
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
     holds at its top level, and in NewspeakNext at a member start -- in
     Newspeak3, for the editor, at a member start inside a side that no
     slot definition derives as (rule 1); a slot without its name is
     skipped to its `.` or the bar;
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
   A nested class inside a method the text left open is the costliest
   level, each passing through the method's statement and its
   speculative member parse as well: on x86-64 about 6.7 KiB of the
   stack in a debug build and 6.2 KiB in a release build, in either
   dialect (measured as the levels that fit 256 KiB and 512 KiB), so
   that 128 such levels fit a 1 MiB thread: they take 897 KiB in a debug
   build and 833 KiB in a release build (bisected). The recovery's
   readings of a text as statements run at the depth of the skip that
   asks, under the same guard, and add no frame to a level. The
   frames the recursion passes through -- the class's head, its
   inheritance, its body, its sides, the side's members -- keep what
   they do before and after it in frames of their own, marked
   `#[inline(never)]` so that the compiler does not fold them back, the
   head, the inheritance and the header's group are boxed, only a method
   is read in the side member's frame, and a declaration is built boxed
   after its sides are read.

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

Damage to one method of a well-formed module keeps decision 16's two
properties and every member of every class the method does not overlap,
in its class, its side and its kind, and invents none:
`crates/ns-syntax/tests/recovery.rs`'s
`damage_to_one_newspeak_next_method_keeps_every_other_member` and
`damage_to_one_newspeak3_method_keeps_every_other_member` take each token
of each method's body away, cut each body off after each token and take
each method's closer away, and take away each class header's closer,
each class side's closer, the header closers of each two nested classes
of one side together and the `.` after each header slot's initializer,
replace each header's closer with an unfinished expression, `x +` and
`x at:`, and with one that leaves a bracket open as well, `(x +`, a block
or a closure with a parameter and a tuple, and a group of the side's
bracket holding a bracket left open before anything else, `(x do: [ :a |
a` and `(x at: {1. 2`, `x do: { (a` and `x do: { y at: [1`, put a stray
closer before each class side's opening bracket, and leave a return
type open before each method's body, `<[:Integer | Integer` and
`<{:Integer | Integer`,
over the goldens of the syntax and the fixtures `parse` accepts,
NewspeakNext's but for object literals, and modules written for them,
one of nested classes whose class sides methods and the enclosing class's
class side follow.
`a_lost_closer_leaves_every_member_where_the_text_places_it` holds the
shapes the reviews named to the structure each must keep. The property
tests leave a member free only where the text holds both readings and
only the layout tells them apart, each named with its reason in the
test (`damage_of`, `class_damage_of`, `check_damage`): an opening
bracket taken away in a nested class, whose closer then closes the
method early, so that the members after it may stand in the side or the
enclosing side but must stand in one, and a member left free stands in
its place or where the damage's other reading puts it, by what the
damage did to the brackets (`may_move`): a closer the damage makes
surplus -- an opening bracket taken away, a stray closer added -- reads
every member after it one class out, without the innermost class around
both the damage and the member, on the same side, and a group the
damage leaves open -- a closer taken away, the text cut off, a type
left open -- reads the member right after the damaged class on that
class's class side, neither reading allowed for the other damage; a body left open in the last
member of a nested class's instance side with no class side after it,
which takes the side's closer, its missing closer anywhere up to the end
of the text; in the last method of a nested class's class side, the
methods right after the class, which the class side could hold, the
nested class or lazy slot after them being the enclosing side's --
unless none follows and the enclosing side is itself nested; in an
object literal, a cut, after which the literal and the method's side
could both hold what follows, and a closer taken away in its header, in
the last member of a side or of an instance side's own with no class
side after it, which leaves the literal's side open over what follows;
the member after the method where its head joins the unended text -- a
lazy slot, `lazy x = e` being messages to it, and a unary head after a
keyword or a binary selector, which together are a keyword or a binary
method's head; and a slot whose initializer the slot before it, its `.`
taken away, derives over, `x = 3 y = 4.`, a valid initializer `parse`
reads so.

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

**Left as it is.** An unfinished body whose next line is a valid expression
is read as that expression: in `first = ( x foo. bar = ( 2 )` followed by
`baz = ( ^3 )`, `bar = ( 2 )` is a comparison, so `bar` is no method and
the missing `)` is reported at `baz`. It is a valid parse; a heuristic over
indentation or lines is rejected. (With `bar = ( ^2 )` the `^` is an error
inside a member, and rule 1 keeps `bar`.) Half a keyword pattern, `foo:`
above `bar = ( … )`, is the valid method `foo: bar`. A half-typed send whose
selector reads, with the member after it, as a member is that member: `^1 +`
or `^dict at:` above `second = ( ^2 )` makes the method `+ second` or
`at: second` -- the source is ambiguous, and
`a_half_typed_send_before_a_member_starts_the_member_with_its_selector`
pins the reading. A nested class missing its `)` -- the last member's
body left open -- takes the members after it as its own, since nothing but
indentation could say otherwise; they survive, with their spans. An editor folds such a file worse, never
wrongly. The recovery's known limits are
[issue 311](../issues/0311-editor-recovery-keeps-only-first-of-more-than.md), [issue 312](../issues/0312-editor-recovery-work-budget-is-the-whole-parse.md),
[issue 313](../issues/0313-editor-recovery-gives-two-diagnostics-for-one-missing.md) and [issue 314](../issues/0314-editor-recovery-can-describe-one-token-two-ways.md).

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
editor recovery keeps only the first of more than 128 consecutive
unclosed methods;
[issue 312](../issues/0312-editor-recovery-work-budget-is-the-whole-parse.md),
editor recovery's work budget is the whole parse's;
[issue 313](../issues/0313-editor-recovery-gives-two-diagnostics-for-one-missing.md),
editor recovery gives two diagnostics for the one missing `=` of `class
Module () (`;
[issue 314](../issues/0314-editor-recovery-can-describe-one-token-two-ways.md),
editor recovery can describe one token two ways at one span;
[issue 348](../issues/0348-parse-for-editor-answer-to-source-too-long.md),
`parse_for_editor`'s answer to a source too long for a span has no test.
