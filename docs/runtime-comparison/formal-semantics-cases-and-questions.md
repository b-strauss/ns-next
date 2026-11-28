# The formal semantics' test cases as goldens, its open questions as rules

ns-next would gain goldens for the observable cases Bracha's formal
semantics checks with executable models, each naming the rule of
`docs/spec/` it holds, and a rule for each question the formalization
found the prose specification leaves open. It serves specification
conformance.

## What it would bring

The formal semantics is a model of the language written apart from any
implementation. Its models' tests name small observable facts, each a
program of a few lines:

- layout and initialization from the root to the leaf, sequential slots
  observing earlier writes, every future of a simultaneous clause
  installed before any is resolved, a lazy slot whose initializer answers
  `nil` computed again at the next read, the nested-class cache per
  receiver, a mixin applied twice with independent initializers, lazy
  cells and nested caches, and a mixin application that refuses a
  superclass factory selector it does not have
  (`prior-art/newspeak/formal-semantics/test_class_init_model.py:25-121`);
- a protected override as a barrier to an ordinary send, a private
  declaration transparent to public lookup, a private outer send bound
  lexically and a non-private one virtual, a super send and the
  `doesNotUnderstand:` of a failed super send both starting above the
  current class
  (`prior-art/newspeak/formal-semantics/test_lookup_model.py:28-101`);
- a weak array that does not retain, a weak map's value strong only
  while its key lives
  (`prior-art/newspeak/formal-semantics/test_gc_model.py:89-161`).

And nine questions the formalization exposed
(`prior-art/newspeak/formal-semantics/coverage.md:64-104`). One of them
ns-next's book does not answer today: the order in which the futures of
a simultaneous clause are forced when their initializers have effects
(question 5). `r[semantics.slot.simultaneous]` says only that "all are
resolved once the clause's last slot is declared"; the code forces them
in declaration order (`docs/design/object-model.md`, "Simultaneous
slots": the clause's end resolves "each slot's future in declaration
order"), which is what the formal draft chooses too. A program whose
slot initializers print observes the order, so the book should state it
and a golden pin it. Questions 7 to 9 -- a send to a broken promise, the
transport of a promise, the transfer of a value between address spaces
-- need a rule each when actors are built (`r[semantics.gap.actors]`).

## What it would cost the running system

Nothing: goldens and rules change no code path, and the one rule that
fixes behaviour, the forcing order, states what the code does already.

## Where ns-next stands

- Question 1, the current class after a private lexical send, and
  question 2, where the `doesNotUnderstand:` of a failed super send
  starts, are answered by rules: `r[semantics.send.does-not-understand]`
  says "for a super send the first defined for the superclass the lookup
  started at".
- Question 4, a cyclic hierarchy after reflection, is answered by the
  install: a re-parenting that would make a class its own ancestor is
  refused before anything changes
  (`crates/ns-runtime/src/interpreter/install/superclasses.rs`,
  `refuse_a_cycle`; the test `a_cycle_changes_nothing` in
  `crates/ns-runtime/src/interpreter/install.rs`).
- Several of the models' cases have goldens (a lazy slot's `nil`, one
  mixin's lazy slot under two applications, the initializer order of
  `goldens/language/class/mixin/mixin_initializer_order.ns`); no list
  says which of the models' cases have one and which have none.
- Question 6, the variable pattern, sits behind `r[semantics.gap.pattern]`.

## What other systems do

Bracha's formal semantics states the language as LaTeX rules with Lean,
Prolog and SpecTec counterparts and keeps Python models that execute the
rules; each model has a test file, and `coverage.md` is a ledger of
which sections of the prose specification the formalization covers and
which questions it had to decide
(`prior-art/newspeak/formal-semantics/coverage.md:11`, `:64`). Eurasia
cites the semantics' equations from its doc comments
(`prior-art/eurasia/crates/eurasia-core/src/natives.rs:1330-1335`, the
identity hash's function).

## How ns-next could build it

1. A table, in `docs/design/specification.md` or the book's appendix, of
   the models' test cases against the golden that holds each; a case
   without one gets a golden under `goldens/language/`, recorded with
   `NS_NEXT_NO_JIT=1`, its `.toml` naming its rule
   (`rules = ["semantics.slot.simultaneous"]`).
2. The forcing order added to `r[semantics.slot.simultaneous]`, or as a
   rule of its own beside it, with a golden whose initializers print.
3. A probe of the wrong superclass factory selector under a mixin
   application; if ns-next answers otherwise than the model, that is a
   finding to judge against Bracha §6.2.
4. The three actor questions recorded where the actor rules are
   (`r[semantics.actor.promise]`,
   `r[semantics.actor.remote-representation]`) as what those rules must
   decide once the gap closes.

`cargo xtask spec` holds the new references; the goldens run under both
lowerings and through `build` and `load`.

## Open questions

- Is the forcing order part of `r[semantics.slot.simultaneous]`, or an
  adopted difference in the appendix, since Bracha's text leaves it
  open?
- Should the weak cases of the collector's model be goldens, given that
  what a collection clears is visible only after
  `platform kernel garbageCollect`?
- Does the book name the formal semantics as a source beside Bracha's
  specification, or only the specification?
