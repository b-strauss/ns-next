# Lexical sends past depth 0 inlined by the optimizing tier

ns-next's optimized code would inline the callee of an implicit-receiver
or outer send whose receiver is an enclosing object, as it inlines a
send to `self` or to a cached receiver today. It serves performance, on
the send that is characteristic of Newspeak: a nested class calling its
module's members.

## What it would bring

A method of a nested class that sends `helper: x` where `helper:` is
declared one or more levels out -- the module's own utility methods, its
slots holding imported classes, the accessors of an enclosing instance
-- is a lexical send at a depth above 0. Newspeak has no globals, so
every reference to something a module imported is such a send from
everywhere but the module's top level. Inlined, the send costs the walk
to the enclosing object and one comparison of that object's guard, and
the callee's body becomes part of the caller's graph: its accessor a
field load, its quick method a constant, its small method open to the
type-cases, the block elimination and the register allocation around it.
An accessor of an enclosing object -- reading an imported class before
sending it `new`, for example -- would go from a call through a cache
cell to a few loads.

What the inlining gains on ns-next was not measured. One measurement
points at the program:
`docs/issues/0237-parsercombinators-and-splay-run-slower-than-primordial-soup.md`
records ParserCombinators,
of Primordial Soup's benchmark runner, at 0.37 times Primordial Soup's
interpreter under ns-next's JIT, unexplained and unprofiled; how much
of that is lexical sends is unknown. Eastasia's design names
ParserCombinators as the program this decides ("many receiver classes,
one enclosing lineage",
`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:348-349`), and its
helper-call profile counted getters and methods of enclosing objects at
13 to 15 million of the calls that left compiled code before they were
taken in line (`EASTASIA_DESIGN_2026-11-23.md:811-816`). Which of
ns-next's benchmark programs send lexically past depth 0 in their hot
loops is to be counted first; the benchmark harness and `Som.ns` nest
classes in modules, so most of them do.

## What it would cost the running system

Machine-code size: an inlined callee is larger than the call it
replaces, under the inlining plan's existing limits
(`docs/design/execution.md`, "The snapshot tree and the plan"), so the
code zone holds no more than those limits allow. Each inlined site adds
a dependency of its copy on the callee and on the enclosing application
it guarded (`CopyDependencies`), so an edit of the module frees more
copies than today. A guard on the enclosing object that fails is a trap
or a fall-through to the send, as for a type-case; a site whose
enclosing object changes application between calls pays the trap policy
of "Speculation". Nothing is added to the interpreter, the baseline
code, the heap or an image.

## Where ns-next stands

- The interpreter and the caches handle the send fully: the global
  cache's lexical key includes the enclosing object's application
  (`docs/design/dispatch.md`, "The global cache's lexical key includes
  N's application").
- Baseline code computes the enclosing object in machine code:
  `MacroAssembler::load_enclosing_object`
  (`crates/ns-runtime/src/jit/macro_assembler.rs:3038`) walks out from
  the current class along the declaring-class fields, as
  `interpreter/sends.rs`'s `lexical_origin` does.
- Baseline code calls a private nested class's accessor at any depth
  through the guarded nested-class stub
  (`crates/ns-runtime/src/jit/targets.rs`, `emit_guarded_nested_class`),
  which compares the enclosing object's guard with the one the entry
  recorded and loads the hidden slot. CD gives the first count of
  lexical sends past depth 0 in a hot loop: every class of CD is a
  `private class` its siblings' methods name at depth 1 -- `Vector2D
  x:y:` in `plus:` and `minus:`, `Node`, `RedBlackTree` -- and before
  the stub one iteration refused 174,835 such calls (12,424 at
  `{CD/Vector2D>>minus:} at=0` alone), abandoning 3,657 bodies; with it
  none is refused or abandoned, and CD ran 2.55 s against 0.89 s
  (interim, one build a side; `docs/design/execution.md`, "Sends,
  returns and the exit that materializes").
- The optimizing tier leaves the send a send: "A site whose arms the
  graph does not express yet -- an arm always inlined, a lexical send's
  past depth 0, whose receiver the enclosing object's walk finds -- is
  its send" (`crates/ns-runtime/src/jit/optimizing/build.rs:120-122`).
  The plan inlines a private lexical send at depth 0 with one arm taken
  without a test (`crates/ns-runtime/src/jit/optimizing/plan.rs:378-384`).

## What other systems do

Eastasia records, per send site, how the receiver is found: present, in
the frame, or an enclosing object reached over up to four levels, each
level holding the number of superclass hops to the sending mixin's
application and the lineage the enclosing object must have
(`prior-art/eastasia/crates/eastasia-core/src/feedback.rs:49-77`). Its
design describes the compiled form: load the receiver's class, then the
enclosing object for the method's mixin application, then test that
object's lineage, "three loads and a compare", a hit binding the send to
a known method
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:341-345`). Eurasia's
compiler design reached the same guard as the answer to its megamorphic
outer sends (`prior-art/newspeak/EURASIA_COMPILER_DESIGN_2026-11-19.md:863`,
section 18). Eastasia does not inline callees yet; the walk and the
guard are what it has.

## How ns-next could build it

1. The snapshot: a lexical site's cache entries already name the callee
   and the enclosing object's application; `tree.rs` takes them as it
   takes a public send's arms.
2. The graph: a node for the walk (the loads
   `load_enclosing_object` makes, from the frame's current class), a
   guard of the found object's header word against the arm's dispatch
   id, then the arm inlined as a public send's is, its receiver the
   walk's result.
3. The exit: an inlined scope's receiver and current class are written
   into the frame where the interpreter would push the activation
   (`r[vm.machine.exit-writes-every-scope]`,
   `r[vm.machine.inlined-scope-current-class]`); here the receiver is a
   computed value, which the metadata must name like any other.
4. The dependencies: the copy depends on the callee's mixin and on the
   guarded application; `r[vm.machine.stale-copies-freed]` and the
   stress mode `VERIFY_CACHES` hold it.

The rules it must keep: the walk is the lexical chain's, never the
receiver's dynamic class (`r[semantics.outer.lexical]`,
`r[vm.dispatch.lexical-origin-from-code]`); a body-less declaration's
code starts the walk at its own enclosing object; and the cache decides
nothing the lookup did not (`r[vm.dispatch.cache-records-lookup]`). No
image changes. Tests: optimizer goldens for depth 1 and deeper, for an
enclosing object replaced by an install, and for a mixin's code applied
at two levels; the stress modes `FORCE_DEOPTS` and `DISCARD_OPTIMIZED`.

## Open questions

- Is a customized copy keyed by the enclosing application too, so that
  the guard goes, or does every site guard?
- Does a failed guard trap, as a type-case's does, or fall through to
  the send?
- Is the walk's result reused across the sites of one body that walk to
  the same level, and what ends that reuse -- every send, or only an
  install?
