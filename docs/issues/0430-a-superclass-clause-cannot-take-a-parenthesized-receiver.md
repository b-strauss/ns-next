---
title: "A superclass clause cannot take a parenthesized receiver"
kind: enhancement
areas: [syntax, compiler, interpreter]
priority: P2
status: open
opened: 2026-12-15
origin: "Design of NewspeakNext's syntax, issue 421, decided with the user on 2026-12-15 on the branch `feature/newspeaknext-syntax`: the parenthesized receiver §6.1 announces is NewspeakNext's, its run-time part an issue of its own."
related: [406, 421]
---

### Motivation

§6.1 of the specification (`newspeak-spec.pdf`, "Inheritance Clauses")
restricts a superclass clause's expression to a unary send whose
receiver is implicit, `self`, `super` or the receiver of an outer send,
and goes on: "In the future, the receiver may also be a parenthesized
expression. Parenthesized expressions are not yet supported because they
would introduce ambiguities in parsing. These will be resolved when the
syntax is changed so that class bodies are delimited via curly braces."
An arbitrary expression stays excluded, the keyword case being
inherently ambiguous.

NewspeakNext delimits bodies with braces (issue 421), so the reading is
unambiguous there, and the user decided on 2026-12-15 that NewspeakNext
takes the receiver -- the one deliberate exception to issue 421's rule
that NewspeakNext changes only the surface:

```
class Widget extends (platform ui) Panel { … }
class Cell x: x extends (factories at: #cell) Base new: x { … }
```

Newspeak3 cannot write it, so such a class has no Newspeak3 form, and
the converter refuses it.

### Proposal

The grammar's part comes with NewspeakNext's syntax. What this issue
holds is the run-time part, none of it decided:

- when the receiver is evaluated and in which scope -- the enclosing
  object's, as a unary receiver's is (`r[runtime.outer]`,
  `r[semantics.class.declaring]`), and whether the factory's arguments
  are visible in it, as they are in the clause's message
  (`r[semantics.mixin.clause-order]`);
- what `outer` and `self` mean inside the parentheses;
- how the complete install evaluates a changed clause again, which
  `install/superclasses.rs` does today for each class object in the
  order of its creation stamp, and what a receiver with effects means
  there (issue 406 holds a missing test of re-parenting);
- how an image records a class whose superclass came from such a
  receiver.

### Prior art

- Bracha's trees (`prior-art/newspeak`, Eurasia, Eastasia) parse only
  the restricted form; none has a draft of the parenthesized one.
- Dart, Java and Kotlin take a type name only after `extends`; Python's
  `class C(expression):` and JavaScript's `class C extends expression`
  evaluate an arbitrary expression when the class statement runs.

### Where

- `docs/spec/language/grammar.md`, `r[syntax.inheritance-clause]`.
- `crates/ns-runtime/src/interpreter/nested.rs`, `build_applied_levels`.
- `crates/ns-runtime/src/interpreter/install/superclasses.rs`.
