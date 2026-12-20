---
title: "A superclass clause cannot take a parenthesized receiver"
kind: enhancement
areas: [syntax, compiler, interpreter]
priority: P2
status: open
opened: 2026-12-15
origin: "Design of NewspeakNext's syntax, issue 421, decided with the user on 2026-12-15 on the branch `feature/newspeaknext-syntax`: the parenthesized receiver §6.1 announces is NewspeakNext's, its run-time part an issue of its own."
related: [354, 406, 421, 437]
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

Decided with the user on 2026-12-20, one question at a time, after the
options were laid out (Task 20 of the NewspeakNext syntax plan):

1. The receiver is evaluated once per class object, when the class is
   made for an enclosing object, in the superclass clause's existing
   activation, as an instance method of the enclosing class `E` whose
   receiver is the enclosing object (§6.1, §6, §2.3, and Bracha's formal
   semantics, which evaluates the superclass expression when the class
   is made and never again), from left to right: the receiver, then the
   name sent to its answer, then each mixin clause the same way.
   Evaluating it at every instantiation, or once per declaration, was
   rejected: both contradict §6 and §6.1.
2. The factory's parameters are not visible in it (§6.3, p. 43); a name
   there resolves in `E`'s scope. An analyzer warning for a clause name
   that is also a factory parameter, for every clause form, is [issue
   437](0437-the-editor-does-not-warn-of-a-factory-parameter-name-in-a-clause.md).
3. `self`, `super`, `outer` and implicit receivers follow 1, `outer`
   naming the class being declared staying a resolve error. A `return`
   in a block of the receiver ends the clause's activation, its value
   becoming the superclass, the name after the parentheses unsent; with
   mixin clauses it is refused by a message naming the `return`.
4. The complete install evaluates a changed clause as it does today,
   with no new mechanism; unchanged clauses are not evaluated again.
5. An image records the superclass reference, as for every class, and a
   load evaluates nothing. The literal tag 17,
   `Unbuilt(ParenthesizedReceiver)`, is retired.

Built on the same branch: `interpreter::nested::superclass_clause_expression`
builds the parenthesized receiver as the unary send of the clause's name
to the expression, so both lowerings compile it into the clause's body;
`resolver::resolve_superclass_clause` resolves the expression in a scope
of no locals over `E`'s chain, and the local writes walk it; the deferral
and its literal are gone, tag 17 joins `RETIRED_LITERALS`
(`r[semantics.superclass.parenthesized-receiver]`, `r[runtime.apply-mixin]`,
`r[runtime.install.superclass]`). The goldens under
`goldens/language/class/nesting/` named `parenthesized_receiver_*`, the
golden `a_parenthesized_receiver_is_evaluated_for_every_class_object`,
`tests/image.rs`'s
`a_parenthesized_receiver_is_not_evaluated_again_by_a_load` and
`tests/resolver.rs`'s
`a_parenthesized_receiver_resolves_in_the_enclosing_class` pin it.

Still open: the refusal of a `return` in a clause that applies mixins.
Today the value such a return answers reaches the clause's answer and is
unpacked as `{superclass. mixin…}`: a class is refused as no class, but a
tuple of classes of the right size, `return [Base. Mixin]`, is taken as
the superclass and the mixin, silently. How the refusal is made is a
choice the decisions leave: a literal deferred at the return site, which
both lowerings know statically, at the cost of a new literal tag; a mark
the unwinder and the machine-code cut set when a clause activation
catches a return, read by the continuation and by the install's
evaluation; or a resolve error, which would refuse a module whose return
never runs.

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
