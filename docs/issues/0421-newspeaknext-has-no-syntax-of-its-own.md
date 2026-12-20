---
title: "NewspeakNext has no syntax of its own"
kind: design-question
areas: [syntax]
priority: P2
status: closed
opened: 2026-12-11
closed: 2026-12-20
resolution: "Closed by the branch feature/newspeaknext-syntax: NewspeakNext's lexical structure and grammar built as decided, in `ns-syntax`, the formal model and the plugin's lexer, with its meaning, goldens, printer, converter, language server and editor; the class body's layout, deferred by the user, is issue 438"
origin: "Design discussion on the formal model's second batch, 2026-12-11 and 2026-12-12, branch feature/lean-grammar"
related: [134, 139, 417, 429, 430, 431, 438]
---

### The question

The language id selects the dialect (`r[syntax.language-id]`,
`r[syntax.dialect]`; decided with the user on 2026-12-11):
`Newspeak3` or none, the grammar of today, or `NewspeakNext`, whose
grammar is for now identical to Newspeak3's. A later batch gives
NewspeakNext productions of its own (`formal-model.md`, decision 33).
The question is which syntax that is.

The user's observation of 2026-12-12 frames the answer: most of the
special rules the second batch had to build come from places where
Newspeak3's syntax is ambiguous, and a syntax with delimiters that mean
one thing each would not need them. The rules and their causes, as
built on the branch `feature/lean-grammar`:

- A class header has two readings, tried in order with a commit
  (`r[syntax.class-declaration]`, decision 25): `=` separates both the
  factory's message pattern and the superclass clause, so
  `class A = p = S foo bar () ()` and `class Pair = other = Object new
  () ()` differ only past the second `=`. `ns-syntax` parses the first
  reading over the whole class body and memoizes it per position, and
  the book needs a labeled choice around it so that its error labels
  stay safe (decision 36).
- `|` and `||` are both delimiters and the characters of binary
  selectors: a `||` is split into two `|` where a `|` is expected
  (`r[syntax.vertical-bar]`), a simultaneous slot section may be
  written `| | … | |`, a selector that begins with `||` and goes on is
  joined from several tokens (`r[syntax.double-bar-selector]`), and the
  simultaneous and the sequential slot sections need a labeled choice
  and a memo of their own.
- `<` and `>` are both a type annotation's brackets and binary
  operators: a closing `>` touching what follows is split
  (`r[syntax.closing-angle]`, decision 28).
- A reserved word may stand where a name stands and is refused after
  the parse (`r[syntax.reserved-word]`, decision 4), which matters only
  because the readings above have to be chosen between.
- A keyword token ending a block type's parameter or a where clause's
  bound is read as a name and a `:` (decisions 30 and 35).

### Options

Ideas the user raised on 2026-12-11, none decided:

- Bodies and closures in braces instead of parentheses and brackets,
  which Gilad Bracha considered for Newspeak.
- `extends` (or another keyword) instead of the second `=` for the
  superclass clause, and possibly no `=` before a method's or a
  factory's body.
- Tuples and arrays written with `[]`.
- Map literals.

A goal that would decide among the shapes: no production needs to look
back over more than one token, so that every error label of the PEG is
safe without an argument and no labeled choice or memo is needed.

**Decided with the user on 2026-12-14 and 2026-12-15**, one question at
a time, on the branch `feature/newspeaknext-syntax`:

- **The guideline.** NewspeakNext takes the direction the specification
  announces -- braces for class and method bodies and for closures
  (§2.2.3, §6.3), square brackets for tuples (§2.2.3), and a
  parenthesized receiver in a superclass clause once the bodies are
  braced (§6.1) -- and, where the specification says nothing, the goal
  above: one token decides every choice. Bracha's own trees hold no
  draft of such a syntax; his 2009 slides on Avarice write `class Foo {
  | x = 0. y = 2 * x. | } …`.
- **The brackets.** Class and method bodies and the class side in `{}`,
  a closure `{:x | x}`, a tuple `[1. 2]`, parentheses for expressions
  alone. `[` directly after a name or a selector opens type arguments,
  anywhere else a tuple. An object literal (§5.1.10, issue 134) then
  needs a word of its own before its body, since `{ | a | … }` would
  otherwise be a closure with temporaries or an object with a slot.
- **No `=` before a body.** A method is `foo { … }`, `at: i put: v {
  … }`; the class header has no `=` either. `=` stays where it binds a
  value: a slot, a lazy slot.
- **The class header.** `extends` introduces the superclass clause,
  `with` each mixin application, written before every level, since each
  level carries a message of its own and `,` is a binary selector:
  `class A x: a extends S new: a with M1 m: a with M2 n: a { … }`,
  `class B extends S with M.`.
- **Type annotations.** `<T>` stays; the closing `>` is a token of its
  own, so that `<Integer>=`, `<T>|` and `<x: <y: 1>>` are refused and
  written `<Integer> =`, `<T> |`, `<x: <y: 1> >` -- the split of
  `r[syntax.closing-angle]` is not NewspeakNext's. A tuple type is
  `<[A. B]>` and a block type `<{:A | R}>`, as their values are written.
- **The bound** of a type parameter and a where clause is `satisfies`,
  a contextual word, not reserved: `[K satisfies Comparable, V]`,
  `where { E satisfies B:: arg 1 }`. Inheriting and satisfying a type
  are different things in Newspeak's structural types, as in Ceylon's
  `extends` and `satisfies`; `<:` stands nowhere in NewspeakNext.
- **The bars.** NewspeakNext's lexer reads `|` as every other special
  character, a run of them one token by maximal munch: `||`, `|||`,
  `||=` and `|>` are one token each, and neither the split of
  `r[syntax.vertical-bar]` nor the join of
  `r[syntax.double-bar-selector]` is NewspeakNext's. Where a delimiter
  `|` is expected only the token `|` stands, so a closure's parameters
  end apart from its temporaries, `{:x | | t | t}`; a simultaneous
  section is `|| a = 1. b = 2 ||`, its `||` a token, and `| | a | |` is
  refused.
- **Map literals:** none in NewspeakNext; [issue
  429](0429-there-is-no-map-literal.md) holds the question.
- **The words that begin a declaration** -- `class`, `public`,
  `protected`, `private`, `lazy`, `extends`, `with` -- stay contextual,
  decided by two tokens at three places: a member's start (`class {` a
  method, `class Inner` a class), the class header (`extends {` a
  factory, `extends S` a superclass clause) and the superclass clause
  (`with M` a mixin, `with {` a unary message). Kernels declare a method
  `class` (24 in the corpus and Bracha's tree), so none of them may be
  reserved without a way to declare it. Whether two tokens keep every
  error label safe is to be checked in the model.
- **Numbers.** The sign stays as Newspeak3 reads it, `i-1` subtracting
  (`r[lex.number.sign]`). `_` separates digits, `1_000_000`. A radix
  number is `16r1F` as today and, for an integer, `0x1F`, `0o17`,
  `0b1010`, with the sign `-0x1F`. A decimal is `2.50s`, `2.5s2`, as
  decided for Newspeak3 (issue 139).
- **NewspeakNext's lexical structure is its own.** `1_000` is the
  number 1000 in NewspeakNext and `1` sent `_000` in Newspeak3, so the
  lexer reads the dialect, and the premise of `formal-model.md`'s
  decision 33, a lexical structure the dialects share, falls.
- **Strings.** Both `'…'` and `"…"`, alike. A quote inside is written
  with a backslash, `'it\'s'`; nothing is doubled, and Newspeak3's
  one-character `"""` is not NewspeakNext's. The escapes are Swift's:
  `\n \t \r \0 \\ \' \"` and `\u{…}` of one to six hexadecimal digits, a
  Unicode scalar value; an unknown or invalid escape is refused. An
  ordinary string ends at its line: a line break in it is refused. A
  string of several lines is `"""`, a line break, the lines and `"""` on
  a line of its own, whose indentation is taken from every line, a line
  indented less refused (Swift's rule), every line break `\n` whatever
  the file holds, the escapes applying and `\` at a line's end joining it
  to the next; there is no `'''`. A raw string is Rust's: `r'…'`,
  `r"…"`, `r#"…"#` with as many `#` as its text needs, `r"""…"""`, in
  which `\` means nothing. A string interpolates with `\(expression)`,
  Swift's form, `"x = \(x)"` meaning `'x = ' , x asString` -- not in a
  raw string, nor in a symbol.
- **No character literals**, as §5.1.4 announces and ns-next already
  has: a character is a string of one.
- **Symbols** stay `#size`, `#at:put:`, `#+`; a quoted symbol is an
  ordinary one-line string after `#`, `#'a b'` or `#"a b"`, with the
  escapes and without interpolation.
- **Pattern literals** stay `<x: 1>` (§5.1.9), nested ones closed
  `> >`. **`true`, `false` and `nil`** stay.

**Deferred by the user**, to be taken up again: how a class body is
laid out -- three groups as today, `{ | slots | init } { members } : {
… }`, or one body, which has to tell a statement from a member and a
slot section from a binary method `|` by one token; the user's
objection to the proposals so far is that methods beside the factory's
parameters in one pair of braces look as if they could read them. On
2026-12-15 the user decided that everything is built regardless, the
three groups meanwhile; the question is [issue
438](0438-a-newspeaknext-class-bodys-layout-is-not-decided.md).

**Decided with the user on 2026-12-15, the smaller questions:**

- **Interpolation sends `asString`.** `Object` gains `asString`,
  answering `printString`, as Squeak and Pharo have it; `String`,
  `Symbol`, the numbers and the Booleans answer their own already, so a
  string interpolates as its text, not as its literal with quotes. The
  compiler may build an interpolation with one `StringBuilder`, its
  receiver a literal of a fixed class, no program seeing a difference.
- **`_` among digits:** exactly one, between two digits, the extended
  digits of a radix number counting as digits, as JavaScript has it:
  `1_000`, `0xFF_FF`, `1e1_0`, `1_000.50s2`; `1__0`, `0x_FF` and `1_.5`
  are refused, and a `_` that ends a number is not its own, so `1_foo`
  stays the send `_foo` in both dialects.
- **A reserved word where a name stands** is refused by the tree, as in
  Newspeak3 (`r[syntax.reserved-word]`): one mechanism, one rule and one
  message for both dialects, which stay side by side.
- **A parenthesized superclass receiver** is NewspeakNext's, as §6.1
  announces for the braced syntax: `class Widget extends (platform ui)
  Panel { … }`. It is the one deliberate exception to the same semantics
  below: such a class has no Newspeak3 form, and its run-time part --
  when and in which scope the receiver is evaluated, and the complete
  install evaluating a changed clause again -- is [issue
  430](0430-a-superclass-clause-cannot-take-a-parenthesized-receiver.md).
- **The word before an object literal** is `object`, contextual, decided
  by two tokens at an expression's start, as Kotlin's object expression
  and Grace's object constructor have it: `object { … }`, `object extends
  Panel new: x with Draggable { … }` (issue 134).
- **The converter** goes both ways, Newspeak3 to NewspeakNext and back,
  refusing with its rule and place what has no form in the other
  dialect; a round trip through both is the printer's check. It is
  `ns-next-analyzer fmt --to NewspeakNext` or `--to Newspeak3`, `--check`
  with it, `fmt` staying the one command that writes, and an action of
  the plugin through the language server. A Newspeak3 string goes over
  readably, its value kept: unchanged where it can be; a doubled quote
  through the other quote where that is absent, else `\'`; a string
  with a backslash raw, `r'…'`, `r"…"` or `r#"…"#`; a string of several
  lines `"""`, or `r"""…"""` with a backslash. Back to Newspeak3 an
  escape becomes its character, and a string holding a code point that
  is neither visible nor a space, a tab or a line feed -- `\0`, `\r`, a
  control or format character such as a bidirectional override -- is
  refused, so that the converter never writes source that reads
  otherwise than it looks (CVE-2021-42574) or that a checkout's line
  endings change.

**Decided with the user on 2026-12-18, the return and the method:**

- **`return` replaces `^`** as the return statement, its meaning
  unchanged: `return x` ends the method, and in a closure it is the
  non-local return from the method around it, as `^` is in Newspeak3.
  `return` is reserved as a name in NewspeakNext, not as a selector: at
  an expression's start it is always the return, so no variable, slot or
  parameter is called `return` -- as a contextual word, `return foo`
  would also read as the send `foo` to a variable `return` -- while
  `e return`, the core library's `Exception>>return`, and `method return
  { … }` stay. A generic keyword send without a receiver,
  `return[T]: x`, is refused; `self return[T]: x` is written instead
  (decided with the user 2026-12-19). The converter refuses a Newspeak3
  module that names a variable, a slot or a parameter `return`, with its
  rule and place, as it refuses everything without a form in the other
  dialect; renaming it could collide with another name.
- **The return type is written `->`**, after the message pattern, the
  type in angle brackets as every type annotation is: `method at: index
  <Integer> -> <Element> { … }`. A bare type after the arrow would leave
  a block type's `{` and the body's, and a following `where`, to a rule
  of their own. With it `^` leaves
  NewspeakNext, each character meaning one thing; `:`, as Kotlin and
  TypeScript write it, was refused, since a colon already ends a
  keyword and begins a class side.
- **Every method begins with `method`**, a contextual word: a keyword
  at a member's position, where no statement stands, and a name
  everywhere else, so that a mirror's variable or a selector may still
  be called `method`, and a method named so is written `method method {
  … }`. An access modifier stands before it: `private method top -> <E> {
  … }`. The reason the user gave is the tools that use the language
  through the Model Context Protocol: a declaration that begins with a
  word, as Python's, Ruby's, Kotlin's and Rust's do, is the one a
  language model writes and searches for reliably, and the editor's
  recovery resumes at it with certainty. `method` is Newspeak's own
  word, written out as `class` and `return` are.

### What decides it

- Every NewspeakNext program stays a program of the same semantics as
  Newspeak3: only the surface changes, and one module of each dialect
  can use the other. The one exception, decided on 2026-12-15, is the
  parenthesized superclass receiver §6.1 announces.
- Both dialects stay: the runtime, the analyzer and the JetBrains plugin
  read Newspeak3 and NewspeakNext alike for good, NewspeakNext a second
  dialect beside Newspeak3 and no migration away from it (the user,
  2026-12-15). Each lexer -- `ns-syntax`'s, the plugin's and the model's
  -- knows a module's dialect before its first token.
- The grammar is checked by the formal model like Newspeak3's
  (`formal-model.md`), so it is one the model's PEG can state, the
  model proves unambiguous, and the book generates from.
- The prior art: Bracha's writing on a brace syntax for Newspeak, and
  the syntaxes of languages whose grammar is LL(1) or close to it.
- Where a NewspeakNext form and a Newspeak3 form mean the same, the
  printer can write either from the same tree.

### Where

- `docs/spec/language/grammar.md`: `r[syntax.dialect]`, which every
  production holds in both dialects until a production says otherwise.
- `docs/design/formal-model.md`, decisions 25, 28, 33 and 36.
- `crates/ns-syntax/src/parser/`: the parser carries the dialect as one
  field and branches on it nowhere yet.

### Resolution

NewspeakNext has a syntax of its own, as the decisions above state it,
built on the branch `feature/newspeaknext-syntax` from 2026-12-15 to
2026-12-20 by the plan
`docs/superpowers/plans/2026-12-15-0927-newspeaknext-syntax.md`
(`15bfd326`), in commits `b37d644d` to the one that closes this issue.
Every rule of NewspeakNext's own is a `lex.next.*` or `syntax.next.*`
rule of the book beside Newspeak3's, and every Newspeak3 text lexes,
parses, prints and runs as it did before the branch.

**The lexical structure** (`docs/spec/language/lexical-structure.md`).
The lexer decides the dialect before the first token, from the
characters alone (`lexer::dialect_of`, `r[lex.next.dialect]`; `b37d644d`,
`bbad7b74`), and reads NewspeakNext's numbers with `_` between digits
and the base prefixes `0x`, `0o` and `0b`
(`r[lex.next.number.separator]`, `r[lex.next.number.prefix]`;
`6a6d308f`), a run of special characters, `|` among them, as one token
(`r[lex.next.binary-selector]`; `340e819d`), strings in either quote
with Swift's escapes (`r[lex.next.string]`,
`r[lex.next.string.escape]`; `8f5aba2d`), multi-line strings
(`r[lex.next.string.multi-line]`, `r[lex.next.string.indentation]`,
`r[lex.next.string.continuation]`; `8792be1b`, `cf4e0cba`), raw strings
(`r[lex.next.string.raw]`; `c5b696c9`, `8834980e`), interpolations
(`r[lex.next.string.interpolation]`; `8e871075`, `3232c3ac`,
`a17febcf`) and quoted symbols (`r[lex.next.symbol.quoted]`); `return`
is reserved as a name and `^` refused outside strings and comments
(`r[lex.next.reserved-words]`, `r[lex.next.caret-refused]`;
`203ae10b`). The plugin's lexer mirrors each rule in the commit that
makes it. The formal model's lexical structure takes the dialect --
the segmentation, the lexer, `lexReading` and the generator, every
theorem stated for every dialect (`cce80062`, `26427640`) -- and each
new rule came to Rust and to the model together, its production proved
equal to the segmentation's relation (decision 45), the hashed raw
string by a capture and a back-reference in the production notation.

**The grammar** (`docs/spec/language/grammar.md`, "NewspeakNext"). The
class and method bodies, the class side and the closures in braces, the
tuples in brackets, a `[` after a name or a selector opening type
arguments (`r[syntax.next.class-body]`, `r[syntax.next.block]`,
`r[syntax.next.tuple]`, `r[syntax.next.type-arguments]`; `83fb110e`,
`79c984c2`); the class header without `=`, its superclass clause after
`extends` and each mixin application after `with`
(`r[syntax.next.class-declaration]`,
`r[syntax.next.inheritance-clause]`, `r[syntax.next.mixin-application]`;
`e8067355`, `62fff9a3`); the contextual words `extends`, `with`,
`object` and `satisfies` (`r[syntax.next.unreserved-word]`;
`e0eba7e1`); the types, block types in braces, tuple types in brackets,
a bound after `satisfies` and a closing `>` that splits nothing
(`r[syntax.next.type]`, `r[syntax.next.type-parameters]`,
`r[syntax.next.where-clause]`, `r[syntax.next.closing-angle]`;
`659ac002`, `f201f928`); the bars, a delimiter `|` the token `|` alone
and a simultaneous section between two tokens `||`
(`r[syntax.next.vertical-bar]`, `r[syntax.next.slot-section]`;
`c4abb8eb`); interpolated strings, the object literal -- read whole and
refused as a gap, [issue
134](0134-object-literals-5-1-10-are-not-parsed.md) -- and the
parenthesized receiver (`r[syntax.next.interpolation]`,
`r[syntax.next.object-literal]`,
`r[syntax.next.inheritance-clause.parenthesized]`; `c55667ec`); the
word `method` before every method (`r[syntax.next.method]`;
`4eeab23a`), the return `return` and the return type after `->`
(`r[syntax.next.return]`, `r[syntax.next.return-type]`; `203ae10b`,
`5b52a5bc`, `37664ca0`). Each difference is a constructor of `Derives`
and an arm of `grammarTable` holding in its dialect alone, so that
`parse_sound`, `parse_complete`, `valid_unique`,
`labels_change_no_derivation`, `parse_refusal_sound` and
`parseText_print` hold in both dialects: the question above whether two
tokens keep every error label safe where the contextual words are
decided is answered by `labels_change_no_derivation`, proved for
NewspeakNext's table as for Newspeak3's. The differential runs, the
long inputs and the generated programs read both dialects (`6f91d317`,
`fcea35e9`, `ef799eee`, `41152339`); their last runs, on 2026-12-19,
found no disagreement, and the model declares 14,551 constants, 7,404
of them theorems, on Lean's standard axioms only
(`docs/design/formal-model.md`, decision 33).

**The editor's recovery**, which NewspeakNext's braces reached, was
rebuilt as a linear repair pass over the tokens that places each
class's skeleton and members from evidence, the parser repairing
locally inside its placements, held to contract A's promises, and the
language server reparses only the members an edit touched
(`docs/superpowers/plans/2026-12-18-1501-editor-recovery-repair-pass.md`;
`60914228` to `a2305897`, `f3f7bb44` to `7fc62880`; frontend.md,
"Recovery"; editor-support.md, "Incremental recovery"). It narrowed
[issue 311](0311-editor-recovery-keeps-only-first-of-more-than.md),
[issue 312](0312-editor-recovery-work-budget-is-the-whole-parse.md) and
[issue 314](0314-editor-recovery-can-describe-one-token-two-ways.md)
to `parse`, and filed [issue
432](0432-parse-takes-a-mebibyte-of-stack-for-128-levels-in-open-methods.md)
and [issue
433](0433-the-editors-repair-pass-keeps-fewer-members-than-it-could-on-some-damaged-texts.md).
Its cost is measured by `ns-next-analyzer bench-parse`, a command of
the analyzer's own that times the lexer, `parse` and `parse_for_editor`
over fixed sets of correct files, and with `--per-file` each file on
its own, so that a change's cost is found in the file it slowed
(frontend.md, "Benchmarks"; `60dce453`, `cf460372`, `d1dbdc8b`).

**The meaning.** `Object` answers `asString` as its `printString`
(`r[semantics.object.as-string]`; `74e1de51`, `c5dd5fa2`); an
interpolated string runs as the sends `'h' , e asString , 't'`, both
lowerings emitting them from one plan, each `asString` the send `e
asString` written out is -- a self send for `self`, an outer send for
`outer N` -- (`r[semantics.interpolation]`;
`3da602c2`, `ec601550`; compiler.md, "Interpolation"), the deferred
literal's wire tag 16 retired; a parenthesized superclass receiver runs,
and each inheritance clause is a body of its own, evaluated on the
enclosing object as an instance method of the enclosing class, a
`return` in it ending that clause alone
(`r[semantics.superclass.parenthesized-receiver]`,
`r[semantics.superclass.clause]`; `c62fa816`, `4c511c90`, `1c9cfdeb`,
`194e5abd`; object-model.md, "Mixin application"), wire tag 17 retired,
which closed [issue
430](0430-a-superclass-clause-cannot-take-a-parenthesized-receiver.md)
and [issue
354](0354-no-test-aims-at-superclass-clause-own-activation.md).
Twenty goldens are written in NewspeakNext, under
`goldens/language/syntax/`, `language/class/nesting/`,
`language/module/` and `library/mirror-builder/` (`a3cd3ca4`,
`8e4af33f`).

**The tools.** The printer writes a NewspeakNext module in its own
brackets (formatting.md, rule 26; `ab559483`, `5528c256`). The
converter, `ns_syntax::convert` and `convert_source`, writes a module of
one dialect as the module of the other that means the same, or refuses
what has no form there with its rule and place, and refuses its own
output where it reads back otherwise than the converted module
(`r[syntax.next.conversion]`; `a0927e83`, `cd97722b`); every golden
converted into the other dialect, in either direction, runs to its
recorded outcome under both lowerings, but for the goldens refused for
a decided reason and those that hold Newspeak source as data, which
`crates/ns-cli/tests/converted_goldens.rs` lists. It is
`ns-next-analyzer fmt --to <dialect>`, the language server's command
`newspeak.convertDialect` and the plugin's Convert to NewspeakNext and
Convert to Newspeak3 (editor-support.md, "Converting between the
dialects"). The language server reads NewspeakNext -- highlighting,
folding, symbols, hints, the hover's expression and the radix-sign fix
in its prefixed form (`0a3bc12d`, `9e47d974`) -- and the plugin edits
it (`ab71086b`, `c32f3256`).

Left open: the class body's layout, [issue
438](0438-a-newspeaknext-class-bodys-layout-is-not-decided.md); a map
literal, [issue 429](0429-there-is-no-map-literal.md); the where
clause's future, [issue
431](0431-a-where-clause-is-a-type-language-of-its-own.md); the object
literal's meaning (issue 134) and the exact decimal (issue 139), gaps
in both dialects; the analyzer's warning of a factory parameter's name
in a clause, [issue
437](0437-the-editor-does-not-warn-of-a-factory-parameter-name-in-a-clause.md);
and the machine-code paths of interpolation and other literal
constructs, [issue
434](0434-an-interpolated-string-makes-one-intermediate-string-per-part.md)
to [issue
436](0436-optimized-code-loads-a-literal-made-once-through-a-frame-node.md).
The mechanism is described in frontend.md, "The module header",
formal-model.md, decision 33, and the appendix of the specification,
"Differences from Bracha".

### Rationale

The guideline, decided on 2026-12-14, is the specification's own
direction -- braces for bodies and closures (§2.2.3, §6.3), brackets
for tuples (§2.2.3), a parenthesized superclass receiver once bodies are
braced (§6.1) -- and, where it says nothing, one token deciding every
choice. The user's observation of 2026-12-12 gave the reason: most of
the special rules Newspeak3's grammar needs -- the class header's two
readings, the splits of `||` and `>`, the joined `||` selector, the
reserved words refused after the parse -- come from delimiters that
mean several things, and a syntax whose delimiters mean one thing each
needs none of them. NewspeakNext's class header has one reading, and
its grammar splits no token and joins none.
Bracha's trees hold no draft of such a syntax; his 2009 slides on
Avarice write bodies in braces.

The decisions, each taken with the user one question at a time, and
their reasons, as recorded above: on 2026-12-14 and 2026-12-15 the
brackets, no `=` before a body, `extends` and `with`, which keep each
level's own message where `,` would be a binary selector, the types
with `satisfies` -- inheriting and satisfying a type being different
things in structural types, Ceylon's `extends` and `satisfies` --, the
bars by maximal munch, no map literal (issue 429), the declaration
words contextual, since kernels declare a method `class`, the numbers,
a lexical structure of its own, which made the premise of decision 33,
one lexical structure for both dialects, fall, Swift's strings and
interpolation, Rust's raw strings, no character literals, and both
dialects staying for good, NewspeakNext no migration away from
Newspeak3. On 2026-12-15 the smaller questions: interpolation sends
`asString`, as Squeak and Pharo answer it; one `_` between two digits,
as JavaScript has it; a reserved word where a name stands refused by
the tree, one mechanism for both dialects; the parenthesized receiver,
the one deliberate exception to the same semantics; `object` before an
object literal, as Kotlin's object expression and Grace's object
constructor; and the converter both ways, writing strings readably and
refusing invisible code points going to Newspeak3, so that it never
writes source that reads otherwise than it looks (CVE-2021-42574). On
2026-12-17 `class A = Object {} {}` stays a class whose factory is the
binary pattern `=`, since §6 allows any message pattern there. On
2026-12-18 `return` for `^`, `->` before a return type in angle
brackets, `^` leaving NewspeakNext so that each character means one
thing, and the word `method` before every method, because a
declaration that begins with a word, as Python's, Ruby's, Kotlin's and
Rust's do, is the one the tools an agent reaches through the Model
Context Protocol write and find reliably and the editor's recovery
resumes at with certainty; on 2026-12-19, a bare `return` always the
return statement, `self return[T]: x` written where a generic keyword
send is meant. The class body's layout the user deferred, and decided
on 2026-12-15 that everything is built regardless (issue 438).

The meaning's decisions of 2026-12-20: a parenthesized receiver is
evaluated once per class object, when the class is made for its
enclosing object, as instance-method code of the enclosing class; a
factory's parameters are not visible in a clause (§6.3), the editor's
warning of one an issue of its own (issue 437); and, revising the first
answer for mixins, each inheritance clause is evaluated on its own, as
§6.1 and §6.2 say each is evaluated as if inside an instance method of
the enclosing class, so that a `return` in a clause ends that clause
alone and nothing is refused -- one uniform compilation for every
clause, a parenthesized receiver or not, the module's root class
keeping the root rule. The converter's of the same day: an
interpolation going to Newspeak3 is written as its meaning, the
concatenation the compiler lowers it to, and is not sugared again on
the way back, the round trip's property staying Newspeak3-first; and a
variation selector after a visible character and a zero width joiner
between two, as an emoji holds them, go to Newspeak3, while
bidirectional controls and every other invisible code point stay
refused.

Where a decision left a detail open, its stated basis decided it:
Swift's rules for a multi-line string's continuation and a line break
inside a one-line string's interpolation, both refused as Swift refuses
them; `object` decided at every primary, since an object literal stands
wherever a primary does; `|||`, `||=` and `|>` converted both ways,
since Newspeak3 lexes them as one selector too and only what has no
form is refused; and the converter reparsing its output, so that a form
it misses is refused rather than written. The editor's recovery was
rebuilt rather than extended because nine rounds of local rules for
NewspeakNext's braces kept moving or inventing members: the user
decided on 2026-12-18 for the minimal-cost repair as its measure, a
linear repair pass and the incremental reparse, on the same day for
contract A's promises over an exact repair the hand rules could not be
shown to reach, on 2026-12-19 for the closed-early clause of promise 3,
and on 2026-12-20 that the members the pass keeps on a damaged text
beyond its hard properties are best effort (issue 433). The three
older Newspeak3 recovery defects the work found were fixed on the
branch at the user's word of 2026-12-17, in the editor's recovery
alone, `parse`'s trees and diagnostics unchanged.
