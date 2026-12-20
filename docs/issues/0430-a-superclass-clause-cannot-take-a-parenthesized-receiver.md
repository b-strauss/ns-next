---
title: "A superclass clause cannot take a parenthesized receiver"
kind: enhancement
areas: [syntax, compiler, interpreter]
priority: P2
status: closed
opened: 2026-12-15
closed: 2026-12-20
resolution: "Closed by the branch feature/newspeaknext-syntax: NewspeakNext's parenthesized receiver runs, each inheritance clause compiled as a body of its own, as if it were an instance method of the enclosing class, a return ending only its clause (object-model.md, \"Mixin application\")"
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
   in a block of the receiver ends its clause's activation, its value
   becoming that clause's class, the name after the parentheses unsent
   (see 6).
4. The complete install evaluates a changed clause as it does today,
   with no new mechanism; unchanged clauses are not evaluated again.
5. An image records the superclass reference, as for every class, and a
   load evaluates nothing. The literal tag 17,
   `Unbuilt(ParenthesizedReceiver)`, is retired.
6. Each clause is evaluated on its own, per §6.1 and §6.2 (the user,
   2026-12-20): the superclass clause and each mixin clause, a
   parenthesized receiver or not, is compiled as if it were an instance
   method of the enclosing class and run on the enclosing object, so a
   `return` ends only its own clause, its value that clause's class, and
   the clauses after it are evaluated as usual; nothing is refused. One
   creation marker, the cyclic check and the bulk-forward recheck span
   the whole creation. A module's root class has no enclosing object, so
   the root rule refuses its parenthesized receiver, saying so. The
   complete install evaluates every clause again, in order, when any
   changed. A row of the image's mixin table carries one clause body per
   clause, superclass first; a clause frame's body says which clause it
   ran, and the debugger names it `X superclass clause` or `X mixin
   clause N`.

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

### Resolution

`interpreter::nested::clause_receiver` builds each clause's receiver --
a name, or the unary send of the name to the expression in parentheses
-- and both lowerings compile one body of kind `SuperclassClause` per
inheritance clause (`Mixin::clause_codes`, the superclass clause's
first). The accessor pushes them one after another on the enclosing
object (`Step::SuperclassClause`, `nested::clause_answered`), the one
creation marker written by the first push and cleared after the last or
at an abandon, and `after_clause` checks the classes and builds the
levels once. A `return` in a clause is caught by that clause's
activation, its value that clause's class. The complete install
evaluates every clause again, in order, when any changed
(`Step::ClauseEvaluation`). The resolver resolves the expression in a
scope of no locals over the enclosing class's chain, and refuses it in
a module's root class, saying that a root class has no enclosing object
to evaluate it. The image's mixin row carries a counted list of clause
bodies, which the decoder holds to the declaration's clauses
(`ClauseBodyCountMismatch`), and a clause frame's body to a declaration
nested in the frame's class (`ClauseFrameBodyMismatch`); the shipped
code's format is 9. Literal tag 17 is retired
(`r[semantics.superclass.parenthesized-receiver]`,
`r[semantics.superclass.clause]`, `r[runtime.install.superclass]`,
`r[image.verify.initializers]`). The goldens under
`goldens/language/class/nesting/` named `parenthesized_receiver_*`,
`tests/image.rs`'s
`a_parenthesized_receiver_is_not_evaluated_again_by_a_load` and
`tests/resolver.rs`'s
`a_parenthesized_receiver_resolves_in_the_enclosing_class` and
`a_root_s_parenthesized_receiver_is_refused_saying_why` pin it.

### Rationale

§6.1 and §6.2 say each inheritance clause is "evaluated as if it
occurred inside an instance method" of the enclosing class: read
literally, every clause is such a method of its own, so `self`,
`super`, `outer`, an implicit receiver and a `return` mean in it what
they mean in a method, and a `return` ends that clause alone. The one
activation that answered `{superclass. mixin…}` made a return end every
clause at once and let a returned tuple stand for the superclass and the
mixins; refusing it would have carved a valid construct out. Evaluating
the receiver once per class object follows §6 and Bracha's formal
semantics, which make the class once and never evaluate its superclass
expression again; a module root has no enclosing object, as §6.1 says of
every clause outside an enclosing class.
