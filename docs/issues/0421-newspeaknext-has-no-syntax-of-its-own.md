---
title: "NewspeakNext has no syntax of its own"
kind: design-question
areas: [syntax]
priority: P2
status: open
opened: 2026-12-11
origin: "Design discussion on the formal model's second batch, 2026-12-11 and 2026-12-12, branch feature/lean-grammar"
related: [134, 139, 417, 429, 430, 431]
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
parameters in one pair of braces look as if they could read them.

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
