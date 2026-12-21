---
title: "A NewspeakNext class body's layout is not decided"
kind: design-question
areas: [syntax]
priority: P2
status: open
opened: 2026-12-14
origin: "Design of NewspeakNext's syntax, issue 421, decided with the user on 2026-12-14 and 2026-12-15 on the branch `feature/newspeaknext-syntax`: the class body's layout deferred by the user, filed when issue 421 closed on 2026-12-20"
related: [421]
---

### The question

How a NewspeakNext class body is laid out. NewspeakNext reads a class
body as three groups in braces, the instance side's header, its members
and, after `:`, the class side, as Newspeak3 reads three groups in
parentheses (`r[syntax.next.class-body]`):

```newspeak
NewspeakNext
class Counter start: initial <Integer> extends Object {
  |
    count ::= initial.
  |
} {
  method increment {
    count:: count + 1.
  }
} : {
  method new {
    return self start: 0.
  }
}
```

The user deferred the question while NewspeakNext's syntax was decided
(issue 421, 2026-12-14 and 2026-12-15), to be taken up again, and
decided on 2026-12-15 that everything is built regardless of it: the
branch `feature/newspeaknext-syntax` built the three groups, and a
later decision changes the class body's rule and what reads or writes
it (below), nothing else.

### Options

Discussed with the user on 2026-12-14 and 2026-12-15, none decided:

- **Three groups, as built.** `{ | slots | init } { members } : { … }`:
  the header group holds the slots and the initializer's statements,
  which may read the factory's parameters, the second group the members,
  which may not (§6.3), the class side after `:`. Every choice stays one
  token's: a group's brace begins a group, and a statement never stands
  among members. The shape is Newspeak3's, so the converter maps one
  onto the other group by group.
- **One body.** The slots, the initializer's statements and the members
  in one pair of braces, as Bracha's 2009 slides on Avarice write
  `class Foo { | x = 0. y = 2 * x. | } …`. The grammar then has to tell
  a statement from a member and a slot section from a binary method `|`
  by one token, the goal issue 421 set for every choice where the
  specification says nothing.

The user's objection to the one-body proposals so far: methods standing
beside the factory's parameters in one pair of braces look as if they
could read them, which in Newspeak they cannot -- the factory's
parameters are in scope in the slots' initializers and the initializer's
statements alone (§6.3). Languages with one body differ on exactly this:
a Scala class's parameters are in scope throughout its body, methods
included, while a Kotlin primary constructor's parameters are visible
in initializers and not in member functions unless declared `val` or
`var`.

Since the deferral two decisions of issue 421 changed what a member
looks like (2026-12-18): every NewspeakNext method begins with the
contextual word `method`, after its access modifier
(`r[syntax.next.method]`), so a binary method `|` is written `method |
other { … }`, and a member begins with a word -- `method`, `class` or
an access modifier -- each of which may also begin a statement as a
name. Whether that lets one body decide a statement from a member
and a slot section from a method by one token, every error label safe,
is for the formal model to check, as it checked the contextual words.

### What decides it

- Issue 421's terms: the same semantics as Newspeak3, only the surface
  changing; one token decides every choice where the specification is
  silent, so that the model's PEG states the grammar with every label
  safe and the model proves it unambiguous; the printer writes either
  dialect from one tree.
- What a reader takes a member to see: the user's objection above, that
  a layout should not suggest a scope Newspeak does not give.
- The specification's direction, braces for class and method bodies
  (§2.2.3, §6.3), which says nothing on the groups, and Bracha's slides
  on Avarice.
- The converter: a layout without Newspeak3's groups needs a mapping it
  can write both ways, refusing nothing that has a form in the other
  dialect today.

### Where

- `docs/spec/language/grammar.md`: `r[syntax.next.class-body]`, and the
  generated grammar blocks, which `cargo xtask grammar-blocks` writes from
  the model.
- `crates/ns-syntax/src/parser/declaration.rs`: the class body's groups,
  read at the dialect's brackets (`Dialect::brackets`); the editor's
  repair pass, `crates/ns-syntax/src/parser/repair.rs`, which places a
  class's skeleton from them.
- `crates/ns-syntax/src/printer/declarations.rs` (formatting.md, rule
  26) and `crates/ns-syntax/src/convert.rs`
  (`r[syntax.next.conversion]`).
- `formal-model/FormalModel/Grammar/Derivation.lean` and `PegTable.lean`:
  NewspeakNext's class body constructor and its arm of `grammarTable`.
- The JetBrains plugin's folding of a NewspeakNext member
  (`editors/jetbrains/.../editor/NewspeakOneLineMethodFolding.kt`).
