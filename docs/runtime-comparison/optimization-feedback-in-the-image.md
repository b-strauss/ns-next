# Type feedback and inlining decisions carried in an image

An image would be able to carry what the JIT learned about a program --
which applications each send site saw, which bodies ran hot, what the
optimizing tier inlined -- so that a loaded program compiles its hot
bodies at once instead of rediscovering them. It serves performance:
start-up and warm-up of a program run from an image.

## What it would bring

A program loaded from an image starts in the interpreter with empty
caches. Each body is compiled by the baseline JIT at its second entry,
gathers feedback, spends its optimization budget and is optimized,
possibly several versions over, before the program reaches the speed
the benchmarks report after their warm-up. For a short-running tool or
an interactive program that warm-up is most of what a user sees. With
the feedback in the image, the loader can fill the caches' site records
and queue the hot bodies for optimization at the first safepoint, so
the first seconds run in optimized code.

No source measured it. Eastasia plans it and ties its decision whether
it needs a baseline compiler to warm-up measurements taken "after
section 9's database is in"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:506-510`). ns-next
has no warm-up figures to compare against
([warm-code-and-pause-measurements.md](warm-code-and-pause-measurements.md)).

## What it would cost the running system

- **Image size**: per recorded send site, its cached applications named
  portably -- an application is a chain of mixins, each named as the
  image names mixins -- and per hot body a record of the inlining plan.
  A site with one arm is a few bytes; the total is bounded by the
  number of sites that ran.
- **Load time**: decoding and verifying the section, and resolving each
  named application against the loaded world; an application the loaded
  program has not created yet cannot be named by id and must be matched
  when it appears, or dropped.
- **Compile time moved to the start**: eager compilation of many bodies
  delays the first instruction unless it runs on the planned compiler
  thread (`docs/design/execution.md`, "The compiler thread and the
  snapshot").
- **Wrong feedback**: a profile from another input makes the optimized
  code trap and be retired by the version policy of "Speculation" --
  the ordinary cost of a misprediction, paid at the start.
- A program run from source pays nothing.

## Where ns-next stands

- "A snapshot discards all JIT state; warm-up re-happens after load,
  which is acceptable because snapshotting is rare. No native code ever
  enters an image" (`docs/design/liveness-and-reflection.md`,
  "Performance and the tiered model").
- Call-site numbers are unserialized, and caches, applications and
  dispatch ids are rebuilt at load (`docs/design/dispatch.md`, the five
  refinements; `docs/design/image-format.md`, "What is *not*
  serialized").
- `docs/issues/0090-five-families-of-jit-techniques-beyond-the-stages.md`
  lists "Less warm-up: machine code or profiles kept across runs ... an
  image could carry them" among the optimizing tier's later topics.
- The optimizing tier compiles from a snapshot of a body and its
  callees' feedback (`jit/optimizing/snapshot.rs`, `tree.rs`), and the
  inlining plan is a value the trace already prints
  (`docs/design/developer-tool.md`, "Stage 2: printing code"), so what
  would be saved exists as data.
- An image is untrusted (`r[image.untrusted]`), and a reader refuses
  any flag it does not implement (`r[image.header.flags]`).

## What other systems do

Eastasia's design: "Compiled code is never saved: a snapshot stays
independent of the VM." An optional section, the inlining database,
"holds feedback: for each hot method, the lineages its sites saw (as
mixin chains, which are portable) and the inlining decisions taken. A
restored image compiles its hot methods at once, on the compiler
thread, instead of rediscovering them"; a VM that does not know the
section skips it
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:991-999`, `:260-262`).
The idea is Strongtalk's inlining database. V8's code cache and
HotSpot's class-data sharing keep compiled code or profiles across
runs, as `docs/issues/0090-five-families-of-jit-techniques-beyond-the-stages.md`
notes.

## How ns-next could build it

1. A section of the image behind a header flag every reader knows:
   site records keyed by code family and site number -- which then
   become stable numbers the writer must derive deterministically --
   each arm an application named as a chain of mixin references and the
   callee's body; and per body the budget's state and the plan's
   outline.
2. The decoder verifies it like any section: every reference in range,
   every site number within its family, every named callee a method the
   named application's lookup would find -- checked by running the
   lookup, since "a cache records what the lookup decided; it never
   decides" (`r[vm.dispatch.cache-records-lookup]`). Feedback that fails
   the check is dropped, never trusted.
3. The loader fills the caches after the graph is stamped
   (`r[vm.image.code-runs-after-stamping]`) and requests optimization of
   the hot bodies at the first safepoint.
4. `ns-next build` gains a way to produce the feedback: a training run before
   packaging. A started image is written before `main:args:`, so today's writer
   has nothing to save; this is where the feature meets the running-world image
   ([resume-rules-for-a-running-world-image.md](resume-rules-for-a-running-world-image.md)).
5. Rules in the book for the section and its verification; the
   round-trip gate (`images`) runs every golden with feedback written
   and loaded, outcomes unchanged.

Machine code itself stays out of the image: it holds addresses relative
to its zone and is bound to the binary and the processor.

## Open questions

- Is warm-up after a load a cost worth a section of the image, before
  it has been measured?
- Does `build` run the program to train, or is feedback only written by
  a running-world image?
- Is feedback that fails verification an error of the load or silently
  dropped?
- Does the loader compile eagerly, or only lower the thresholds of the
  bodies the image names?
