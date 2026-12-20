---
title: "The editor does not warn of a factory parameter's name read in a superclass or mixin clause"
kind: enhancement
areas: [analyzer]
priority: P3
status: open
opened: 2026-12-20
origin: "Task 20's design decision on the parenthesized superclass receiver, issue 430, decided with the user on 2026-12-20 on the branch `feature/newspeaknext-syntax`."
related: [430]
---

### Motivation

§6.3 of the specification (`newspeak-spec.pdf`, p. 43) makes a class's
factory parameters visible in the arguments of its superclass clause's
message and in its instance initializer, never in the computation of the
superclass: "The parameters are available when computing the arguments
to be passed to the superclass initializer, but not when computing the
superclass. This is deliberate, as otherwise, yet another form of mixins
can occur, with confusing puzzlers resulting if the name of a parameter
was used as the name of the superclass." ns-next follows it: a clause's
receiver is resolved against the classes enclosing the declaration
(`resolver::resolve_superclass_clause`), so a name there that is also a
factory parameter is the enclosing class's
(`r[semantics.superclass.clause]`,
`r[semantics.superclass.parenthesized-receiver]`).

The rule leaves the reverse puzzler: in

```
class Cell x: x = x new ( … ) ( … )
```

and in NewspeakNext's

```
class Cell x: x extends (x) Base new: x { … } { … }
```

the receiver `x` reads the enclosing class's `x` while the message's
argument `x` reads the parameter, and a reader may believe both mean
the parameter. The program is valid and means what §6.3 says; nothing
shows the reader the difference.

### Proposal

A warning of the language server where a name read in a superclass
clause's receiver or in a mixin application clause's receiver is also a
parameter of the declaration's primary factory: "the factory's parameter
`x` is not in scope in the superclass clause's receiver; `x` here is the
enclosing class's (§6.3)". It covers every clause form at once -- the
Newspeak3 unary receiver, implicit or after `self`, `super` or `outer
N`, and the parenthesized receiver of NewspeakNext's superclass clause
and mixin applications, every name its expression reads, a block's
included -- and a body-less declaration's clauses. A name a block of
the receiver declares again as its own parameter or temporary is no
such read. A warning rather than a hint, as `radix_sign.rs`'s is: it
changes nothing the program does, and has no fix that keeps the
program's meaning. Decided with the user on 2026-12-20 as an issue of
its own, apart from issue 430's run-time work.

### Prior art

- None of Bracha's trees (`prior-art/newspeak`, Primordial Soup,
  Eurasia, Eastasia) warns of it; their compilers resolve the clause in
  the enclosing scope, as ns-next does.
- ns-next's own `radix_sign.rs` warns of a spelling it keeps valid
  (`docs/design/editor-support.md`, "A radix number's sign").

### Where

- `crates/ns-analyzer/src/`, a check beside `radix_sign.rs` and
  `module_metadata.rs`, run on the resolved module.
- `docs/design/editor-support.md`, a section beside "A radix number's
  sign".
