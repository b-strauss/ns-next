# ns-next — The road to a high-performance VM

The road is the order of the large steps that take ns-next from an interpreter
to a high-performance VM: nine numbered steps, decided with the user on
2026-09-29 in this order, with the Are We Fast Yet benchmarks before step 2's
second plan, the compact instruction encoding after step 2, `new` as compiled
code after step 6 and real Newspeak bodies for the control-flow loops between
steps 7 and 8. Steps 1 to 6 give a very good interpreter on a modern object
representation, and the JIT tiers build on them -- the memory layer, the
eight-byte value, the object space with its header word, class word and inline
fields, generations and inline allocation give generated code fixed field
offsets, a guard read in one load, a cheap write barrier and a bump allocation
it can emit itself; step 7 writes the execution model compiled code shares with
the interpreter; step 8, a baseline JIT, reaches Cog's class, and step 9, an
optimizing JIT, Strongtalk's and HotSpot's. Each step is measured against Java
with the Are We Fast Yet benchmarks (Newspeak versions in
`prior-art/somns/core-lib/Benchmarks`, Java counterparts in
`benchmarks/are-we-fast-yet/java/`, Python ones in
`benchmarks/are-we-fast-yet/python/`) and `prior-art/newspeak-benchmarks`
([execution.md](design/execution.md), "The Are We Fast Yet benchmarks", "Against
Java and CPython"). Steps 7 to 9 are designed in
[execution.md](design/execution.md), "JIT tiers".

A built step names its entry in [PROGRESS.md](PROGRESS.md) and the design
section that describes it; an open step names its issues. What comes next is
[OPEN-WORK.md](OPEN-WORK.md)'s "Next".

## The goal

The finished system is to be faster than Java (the user, 2027-01-01), held to
the programs of "Against Java and CPython" and to larger ones. Steps 1 to 9
follow what the best known systems do; passing them takes what Newspeak
guarantees and Java does not, and methods of ns-next's own ("After step 9:
passing Java", below).

## Step 1, the memory layer -- built

Built 2026-09-29: `crates/ns-memory`, which reserves one contiguous address
range and commits it on demand; the object space, the activation stack and the
code zone live in its reservations. [PROGRESS.md, "The memory layer
(2026-09-29)"](PROGRESS.md#the-memory-layer-2026-09-29);
[memory.md](design/memory.md), "The memory layer".

## Step 2, first plan, large integers -- built

Built 2026-09-29: `LargeInteger` for §5.1.1's unbounded integers, adapted from
`num-bigint` and `num-integer`. [PROGRESS.md, "Large integers
(2026-09-29)"](PROGRESS.md#large-integers-2026-09-29);
[core-library.md](design/core-library.md), "Large integers".

## Before step 2's second plan, the Are We Fast Yet benchmarks -- built

So that every later step is measured on real programs rather than only on the
microbenchmarks under `benchmarks/micro/` (decided with the user on 2026-09-29).
Built in three stages, 2026-09-30 to 2026-10-01: the fourteen Are We Fast Yet
benchmarks and Primordial Soup's Ton80 Richards and DeltaBlue, in Primordial
Soup's protocol and module shape, under one harness; the baseline over all
sixteen measured at `7afe9a6` (2026-10-02). [PROGRESS.md, "Are We Fast Yet,
stage 1 (2026-09-30)"](PROGRESS.md#are-we-fast-yet-stage-1-2026-09-30), ["stage
2"](PROGRESS.md#are-we-fast-yet-stage-2-2026-09-30), ["stage
3"](PROGRESS.md#are-we-fast-yet-stage-3-2026-10-01), ["The baseline over all
sixteen
programs"](PROGRESS.md#the-baseline-over-all-sixteen-programs-2026-10-02);
[execution.md](design/execution.md), "The Are We Fast Yet benchmarks".

## Step 2, second plan, the eight-byte value -- built

Built 2026-10-02: one tagged 64-bit word -- a 61-bit `SmallInteger`, a
`SmallFloat64`, `nil`, `true`, `false` and handles -- every other number a
`LargeInteger`, a boxed `Float` or a `Fraction`. [PROGRESS.md, "The eight-byte
value (2026-10-02)"](PROGRESS.md#the-eight-byte-value-2026-10-02);
[object-model.md](design/object-model.md), "Values and objects".

## After step 2, the compact instruction encoding -- built

Designed against the one-word value and built 2026-10-02: one eight-byte slot
per instruction, side tables for the rest. [PROGRESS.md, "The compact
instruction encoding
(2026-10-02)"](PROGRESS.md#the-compact-instruction-encoding-2026-10-02);
[execution.md](design/execution.md), "The compact instruction encoding".

## Step 3, the object space -- built

One header word and a class word, the fields inline, in one VM-owned space with
byte-offset handles, in two plans (decided with the user on 2026-10-03), both
built 2026-10-03: 3a, the representation, and 3b, the space. [PROGRESS.md, "The
object representation
(2026-10-03)"](PROGRESS.md#the-object-representation-2026-10-03), ["The object
space (2026-10-03)"](PROGRESS.md#the-object-space-2026-10-03);
[object-model.md](design/object-model.md), "The object layout";
[memory.md](design/memory.md), "The object space".

## Step 4, generations -- built

Built 2026-10-04: eden and two survivor spaces below the old space, a Cheney
scavenger, the write barrier and remembered set, and a full collection that
compacts both generations. [PROGRESS.md, "Generations
(2026-10-04)"](PROGRESS.md#generations-2026-10-04);
[memory.md](design/memory.md), "Generations".

## Step 5, mirrors and atomic installation -- built, its last pieces open

Mirrors that read a running program's classes, mixins, methods and objects, and
a MirrorBuilder whose edits install atomically over `become:` as an eager bulk
forward (decided with the user on 2026-10-05), in two plans (decided with the
user on 2026-10-17), 5b in turn in two (decided with the user on 2026-10-18).
Built: 5a, mirrors that read (2026-10-18); 5b1, the VM's half of live editing
(2026-10-18); 5b2a, a MirrorBuilder and an atomic install (2026-10-18); 5b2b,
edited programs in images (2026-10-19); 5b2c, reclaiming ids (2026-10-20); and
the complete install, hot swap's first batch (2026-11-27). [PROGRESS.md,
"Mirrors that read, road step
5a"](PROGRESS.md#mirrors-that-read-road-step-5a-2026-10-18), ["road step
5b1"](PROGRESS.md#the-vms-half-of-live-editing-road-step-5b1-2026-10-18), ["road
step
5b2a"](PROGRESS.md#a-mirrorbuilder-and-an-atomic-install-road-step-5b2a-2026-10-18),
["road step
5b2b"](PROGRESS.md#edited-programs-in-images-road-step-5b2b-2026-10-19), ["road
step 5b2c"](PROGRESS.md#reclaiming-ids-road-step-5b2c-2026-10-20), ["The
complete install"](PROGRESS.md#the-complete-install-2026-11-27);
[liveness-and-reflection.md](design/liveness-and-reflection.md), "Mirrors that
read", "A MirrorBuilder and an atomic install", "The complete install".

Open: hot swap in the debugger, hot swap's second batch ([issue
1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md)); developing a
whole application in the debugger from an empty world, its third ([issue
2](issues/0002-a-whole-application-cannot-be-developed-in-the.md));
edit-and-continue of running activations ([issue
9](issues/0009-edit-and-continue-of-running-activations-is-not.md));
`ActivationMirror` for programs ([issue
188](issues/0188-no-mirror-reaches-an-activation-or-a-thread.md)); editing
kernel methods ([issue
226](issues/0226-how-a-replaced-kernel-method-would-be-compiled.md)); and a
shape-changing `setClass:` ([issue
227](issues/0227-no-setclass-changes-an-object-to-another-shape.md)).

## Step 6, inline allocation in the interpreter -- built

Built 2026-10-22: a bump cursor in the reservation and one comparison before the
cold allocation, the headers precomputed. [PROGRESS.md, "Inline allocation, road
step 6 (2026-10-22)"](PROGRESS.md#inline-allocation-road-step-6-2026-10-22);
[memory.md](design/memory.md), "Inline allocation".

## After step 6, `new` as compiled code -- built

So that a factory and the initializers are compiled code the JIT tiers compile
like any other. Built 2026-10-23: a synthesized factory body and three
initializer bodies per mixin. [PROGRESS.md, "`new` as compiled code, after road
step 6
(2026-10-23)"](PROGRESS.md#new-as-compiled-code-after-road-step-6-2026-10-23);
[object-model.md](design/object-model.md), "Instantiation";
[compiler.md](design/compiler.md), "The three initializer bodies".

## Step 7, an execution model for compiled code -- built

Frames interpreted and compiled code share, a calling convention, GC maps and
deoptimization metadata, which the debugger needs as much as the optimizer;
decided with the user on 2026-10-24 in four parts, all done: 7b, an activation
suspended into its frame and resumed lazily (2026-10-24); 7a, frames as tagged
words in one reservation (2026-10-24); 7a′, overlapping register windows
(2026-10-26); and 7c, the deoptimization contract the JIT tiers build to
(written 2026-10-27). [PROGRESS.md, "road step
7b"](PROGRESS.md#resuming-an-activation-from-its-frame-road-step-7b-2026-10-24),
["road step
7a"](PROGRESS.md#frames-as-words-in-one-reservation-road-step-7a-2026-10-24),
["road step
7a′"](PROGRESS.md#overlapping-register-windows-road-step-7a-2026-10-26), ["road
step 7c"](PROGRESS.md#the-deoptimization-contract-road-step-7c-2026-10-27);
[execution.md](design/execution.md), "Suspending and resuming",
"Representation", "Overlapping register windows", "The deoptimization contract".

## Between steps 7 and 8, real Newspeak bodies for the loops -- built

`whileTrue:`, `whileFalse:` and `Array>>do:` as Newspeak loops whose sends the
JIT sees through, placed right before the JIT because before it they cost; built
2026-10-27. [PROGRESS.md, "Real Newspeak bodies for the loops and `do:`
(2026-10-27)"](PROGRESS.md#real-newspeak-bodies-for-the-loops-and-do-2026-10-27);
[core-library.md](design/core-library.md), "Real bodies for control flow and
`do:`"; [execution.md](design/execution.md), "What Newspeak loop bodies moved".

## Step 8, a baseline JIT -- built, with what its stages left open

Cog's class, for x64 and AArch64, to step 7c's contract, designed with the user
on 2026-10-27 and built in six stages, 2026-10-28 to 2026-11-04: the code zone
and the x64 encoder, the entry and the exit; sends and the caches; closures,
non-local return, allocation, the barrier and reclamation; on-stack replacement
at a backward jump and the polls; the AArch64 encoder. [PROGRESS.md, "The
baseline JIT's
foundation"](PROGRESS.md#the-baseline-jits-foundation-2026-10-28), ["road step
8's third
stage"](PROGRESS.md#sends-and-the-caches-in-machine-code-road-step-8s-third-stage-2026-10-29),
["The entry into machine code at its
cost"](PROGRESS.md#the-entry-into-machine-code-at-its-cost-2026-10-29), ["road
step 8's fourth
stage"](PROGRESS.md#closures-non-local-return-allocation-the-barrier-and-reclamation-in-machine-code-road-step-8s-fourth-stage-2026-11-01),
["road step 8's fifth
stage"](PROGRESS.md#on-stack-replacement-road-step-8s-fifth-stage-2026-11-03),
["road step 8's sixth
stage"](PROGRESS.md#the-aarch64-encoder-road-step-8s-sixth-stage-2026-11-04);
[execution.md](design/execution.md), "The baseline JIT's foundation", "The
baseline JIT".

Left open by its stages, none a wrong outcome: the call through a cell or a
patched direct call ([issue
10](issues/0010-whether-a-send-calls-through-its-cache-cell.md)); the zone's
default size ([issue 11](issues/0011-the-code-zones-default-size-of-16-mib.md));
a rarely exiting body without allocation ([issue
12](issues/0012-without-allocation-a-rarely-exiting-body-still-spends.md)); the
bridge a block the interpreter pushes pays ([issue
13](issues/0013-a-block-the-interpreter-pushes-itself-pays-the.md)); a refusal
at the depth bound ([issue
14](issues/0014-a-call-refused-at-the-depth-bound-is.md)); a leaf call's cost
([issue 15](issues/0015-a-leaf-call-decides-its-send-again-and.md));
`jit::entered`'s placement ([issue
16](issues/0016-jitentered-is-cold-though-every-push-of-a.md)); the cut ([issue
17](issues/0017-the-cut-exits-at-every-unwind-marker-and.md)); an exhausted
zone's cells ([issue 18](issues/0018-a-cell-of-a-body-an-exhausted-zone.md)); a
body two interpreters share ([issue
19](issues/0019-a-body-shared-by-two-interpreters-would-be.md));
`load_frame_register` ([issue
20](issues/0020-loadframeregister-has-no-unchecked-variant.md)); the scratch
register ([issue
21](issues/0021-the-idioms-scratch-register-is-guarded-by-a.md)); a panic in a
leaf ([issue 22](issues/0022-a-panic-inside-a-leaf-aborts-the-process.md));
paths no gate runs ([issue
23](issues/0023-linux-aarch64s-stress-modes-the-code-zones-bsd.md)); AArch64's
speed ([issue 24](issues/0024-aarch64s-speed-is-unmeasured.md)); Windows on ARM
([issue 25](issues/0025-windows-on-arm-runs-interpreted.md)); small leftovers
([issue 26](issues/0026-mapcode-is-an-unsafe-fn-its-safety-section.md)); and
what the reviews of stages 3 and 4 left ([issue
27](issues/0027-a-rarely-taken-path-in-machine-code-costs.md) to [issue
45](issues/0045-the-jits-third-stage-left-four-smaller-costs.md)).

## Step 9, an optimizing JIT -- stages 1 to 3, 5 and 6 built

Strongtalk's and HotSpot's class: hot code recompiled along the receiver types
the inline caches recorded, with inlining and deoptimization, built to step 7c's
contract on the feedback, frames, assembler and code zone step 8 left. Designed
with the user on 2026-11-04 and 2026-11-05 in fourteen decisions and ten stages,
and an eleventh, splitting at a fast path's merge, decided on 2026-12-08.
Built: the foundation (2026-11-06), speculation (2026-11-06 and 2026-11-07),
inlining (2026-11-07 to 2026-11-09), `Float` in machine code beside them
(2026-11-09), the sixth stage, on-stack replacement into optimized code,
ahead of its turn (2026-12-05 and 2026-12-06), and the fifth, unboxed floats
(2026-12-08). [PROGRESS.md, "The optimizing JIT
designed"](PROGRESS.md#the-optimizing-jit-designed-road-step-9-2026-11-05),
["first
stage"](PROGRESS.md#the-optimizing-tiers-foundation-road-step-9s-first-stage-2026-11-06),
["second stage"](PROGRESS.md#speculation-road-step-9s-second-stage-2026-11-07),
["third stage"](PROGRESS.md#inlining-road-step-9s-third-stage-2026-11-09),
["`Float` in machine code"](PROGRESS.md#float-in-machine-code-2026-11-09), ["The
profile's findings"](PROGRESS.md#the-profiles-findings-2026-12-06), ["Unboxed
floats"](PROGRESS.md#unboxed-floats-road-step-9s-fifth-stage-2026-12-08);
[execution.md](design/execution.md), "The optimizing JIT", "The optimizing
tier's foundation", "Speculation", "Inlining", "Floats in machine code",
"Numbers", "On-stack replacement into optimized code".

Splitting at a fast path's merge, the eleventh stage, decided on
2026-12-08 ([issue
75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md)),
comes after the free slots of standing optimized frames ([issue
444](issues/0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md);
[execution.md](design/execution.md), "Standing optimized frames"), the
road's next work, designed on 2026-12-22; in the order the user decided
on 2026-12-14
([OPEN-WORK.md](OPEN-WORK.md), "Next") it comes before hot swap's batch
B ([issue
1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md)) and the
formal model's open work: the grammar's remaining proofs (issues 423
and 424) and the later layers (issues 425 to 428). Open after it, in the
stages' order: the fourth, inlined frame objects and the non-local return
into an inlined home ([issue
3](issues/0003-optimized-code-makes-no-frame-object-for-an.md)); the
seventh, counting at polymorphic and megamorphic sites ([issue
47](issues/0047-polymorphic-and-megamorphic-sites-count-no-receiver-frequencies.md));
the eighth, the compiler thread ([issue
48](issues/0048-the-optimizing-compiler-runs-synchronously-at-the-safepoint.md));
the ninth, escape analysis with late inlining and the scalar replacement of
value objects ([issue
49](issues/0049-the-optimizing-tier-has-no-escape-analysis-and.md)); the tenth,
range analysis ([issue
50](issues/0050-the-optimizing-tier-has-no-range-analysis.md)). Left by the
stages built: [issue
51](issues/0051-optimized-code-takes-no-immediate-literal-as-an.md) to [issue
75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md), [issue
415](issues/0415-optimized-code-computes-every-smallinteger-chain-tagged.md)
and [issue
416](issues/0416-the-emitter-and-the-metadata-take-untyped-words-and-program-counters.md).

## After step 9: passing Java

A design of its own, made once the work planned before it is built: what
Newspeak guarantees and Java does not -- values without identity, immutable
slots without global state, a program that provably cannot change itself, images
that carry machine code -- and what it costs more today, memory and checks
([issue 468](issues/0468-no-design-says-how-ns-next-passes-java.md)).

## Last, after step 9: whether pointer compression pays

Decided from the heap composition of real programs, a comparison fair since
the optimizing JIT keeps floats unboxed (2026-12-08) ([issue
76](issues/0076-whether-pointer-compression-pays-is-unmeasured.md)).

## Last of all: machine-level experiments

Small gains, none worth a step of its own before the structural ones above, each
measured: `lea` for tagged arithmetic ([issue
77](issues/0077-tagged-arithmetic-does-not-use-lea.md)), `setcc`/`cmov` for a
Boolean result ([issue
78](issues/0078-a-comparison-whose-value-is-stored-or-answered.md)), prefetch at
allocation ([issue
79](issues/0079-allocation-does-not-prefetch-the-lines-past-the.md)), `rep
stosq` for a large object ([issue
80](issues/0080-a-large-object-is-filled-with-nil-store.md)), placement
tuned to the processor ([issue
410](issues/0410-code-placement-takes-no-account-of-the-processor.md)) and
`crc32` for the runtime's hash tables ([issue
81](issues/0081-the-runtimes-hash-tables-do-not-hash-with.md)).
