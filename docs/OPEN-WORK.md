# ns-next — Open work

What comes next, under "Next", naming its issues. Everything else still to be
done is in [issues/](issues/README.md), one file an issue, and the order of the
large steps in [ROADMAP.md](ROADMAP.md); [PROGRESS.md](PROGRESS.md) records what
was done and when. Keep "Next" current: when its work is done, it names the next
piece of work.

## Next

**Standing optimized frames** (designed and ordered by the user on 2026-12-22;
[execution.md](design/execution.md), "Standing optimized frames"; [issue
444](issues/0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md)):
optimized frames stand while the collector, the unwinder and the debugger look
at them, hold their values in free slots, and lie with every other tier's frames
on one stack of ns-next's own. Eight steps, each measured before the next. The
first two are done: the immediate way back into optimized code after an exit,
and the trial on Windows, which accepts a stack of our own ("Conditions" there).
The third to the seventh have one
[plan](superpowers/plans/2026-12-22-2349-standing-optimized-frames.md), whose
first two parts are built and measured on the branch `feature/standing-frames`
("What is measured, and what is not" there): the groundwork -- a variable that
keeps its object until its last read, one walk over the frames, the descriptions
of optimized frames, and templates and leaves that take operands -- and the one
stack. Of the third part, frames stand through a collection, a compile and what
a debugger asks for that stops nothing ("Frames stand through a collection"
there), leave their code at the return ("Code is left at the return") and stand
below the interpreter, over a callee without machine code too ("The interpreter
runs above standing frames"), and a frame holds what its code uses and no more
("The allocation and the slots" there). Next are arguments in registers and
direct calls, and the escaping blocks of inlined methods ("The order of building
it" there). The eighth waits for its count.

**A shorter `CLAUDE.md`**, right after that branch (the user, 2026-12-24;
[issue 451](issues/0451-claude-md-is-too-long-to-be-read-as-rules.md)): the
rules that hold always stay in it, a crate's details go into a file of the
crate's own, and descriptions into the design documents, no rule lost.

**Markdown prose wrapped by a tool**, with it, once `CLAUDE.md` is rebuilt (the
user, 2026-12-27; [issue
458](issues/0458-markdown-prose-is-not-held-to-80-columns.md)): a formatter
wraps a paragraph that holds a line over 80 columns, the commit gate runs it,
for a commit of Markdown alone too, and the check covers every living document.

**Placing machine code in the code zone**, right after that branch too (the
user, 2026-12-25; [issue
409](issues/0409-machine-code-lands-in-the-code-zone-wherever.md)): the
policy decided on 2026-12-06 aligns starts and loop heads to 64 bytes, which
does not keep alike bodies from lying 2,048, 3,072 or 4,096 bytes apart,
where they run far slower, and can put them there. The design is amended for
that and put to the user before a plan is written.

**A design for fast ordinary blocks**, right after that placement (the user,
2026-12-31): blocks that leave optimized code, and those no conditional inlines.
One design covers four issues that decide each other: allocations that start
virtual and are made only where they escape, closures and indirection vectors
among them ([issue
49](issues/0049-the-optimizing-tier-has-no-escape-analysis-and.md)), a block
that needs nothing of its surroundings made once ([issue
114](issues/0114-clean-block-is-made-afresh-with-reified-frame.md)), where the
variables that blocks share and write lie, for speed and memory alike ([issue
465](issues/0465-a-block-keeps-every-variable-of-the-vector-it-shares.md)), and
a block handed to a method, whose body is to be inlined where it is called, for
under 10 ns instead of 32.5 for ten calls ([issue
472](issues/0472-a-block-handed-to-a-method-is-called-in-full-at-every-turn.md)).
It starts from what blocks still cost once standing optimized frames are
measured.

**Splitting at a fast path's merge**, after the step that builds the free
slots (decided with the user on 2026-12-08,
after road step 9's stage 5; [issue
75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md),
which takes [issue
53](issues/0053-a-fast-paths-merge-writes-back-and-reloads.md)
with it): wherever a fast path meets its taken fallback, or a type-case's
arms meet, every node after the merge tests again what one way knew. The
builder builds the steps after such a merge once per way in, up to the
next frame node, an outside merge, a loop head or a fixed budget, where a
way knows something a later node tests. It needs its design questions
-- the budget, what counts as a benefit, loop-carried values -- and a plan
of its own. It is planned together with keeping a value and its kind
across a send where no send and no block can write its register -- stage
5's repair for raw floats widened to tagged values -- since both recover
what one cause loses, at a merge and at a frame node (issue 75's body).

**Hot swap in the debugger, the second of hot swap's three batches** (batch B,
[issue 1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md), split with
the user on 2026-11-22;
[liveness-and-reflection.md](design/liveness-and-reflection.md), "The complete
install"; [debugger.md](design/debugger.md), "Hot swap and edit-and-continue",
"Exceptions"): a saved module's text installed into the running program over
DAP, the plugin and the MCP server through the complete install, which batch A
built (2026-11-27); breakpoints set again on the new bodies; frames running old
code marked; "Create Method" for an uncaught `MessageNotUnderstood` and the
forced `nil` from `Object>>doesNotUnderstand:` when it is declined. A hot swap
from text cannot tell a rename from a removal and an addition, so it takes a
rename from its client, and a breakpoint naming a module's old id or version is
its to set again (decisions 4 and 9 there). It needs its questions decided and a
plan of its own; batch C, developing a whole application in the debugger from an
empty world, follows it ([issue
2](issues/0002-a-whole-application-cannot-be-developed-in-the.md)).

**The debugger's stage 6: hot swap, then edit-and-continue of running
activations, and `ActivationMirror` for programs** (decided with the user on
2026-11-11: the debugger goes on before road step 9 resumes;
[debugger.md](design/debugger.md), "The order of building it"). Hot swap
installs a saved module's changed declarations through the MirrorBuilder's
atomic install and sets the breakpoints again on the new bodies;
edit-and-continue recompiles an edited method and moves its running activations
onto the new code at a statement boundary, its values moved by name through both
bodies' variable tables, a running activation's registers taken into an `Array`
of the new body's size, its frame object staying the same; and
`ActivationMirror` in `MirrorsFactory.ns` gives a program the access to
activations §8.2 asks of mirrors, withholding a shipped activation's values
("Hot swap and edit-and-continue", decision 1, "Evaluation never reaches the VM
mirror"; [issue 1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md),
[issue 9](issues/0009-edit-and-continue-of-running-activations-is-not.md),
[issue 188](issues/0188-no-mirror-reaches-an-activation-or-a-thread.md)). With
the install, "Create Method" for an uncaught `MessageNotUnderstood` and the
forced `nil` from `Object>>doesNotUnderstand:` when it is declined
("Exceptions"). Over DAP, requests of ns-next's own, and in the plugin a
hot-swap action. Hot swap is split into three batches, the complete install, hot
swap in the debugger and developing in an empty world; the first is built
(2026-11-27; [liveness-and-reflection.md](design/liveness-and-reflection.md),
"The complete install"), and the second is the item above ([issue
1](issues/0001-a-saved-modules-text-cannot-be-hot-swapped.md); the third [issue
2](issues/0002-a-whole-application-cannot-be-developed-in-the.md)). Stages 1 to
5 are built (2026-11-11 to 2026-11-17; "The debugging API at the safepoint",
"Launching, the start and the end", "The MCP server", "The JetBrains plugin"):
stage 5 evaluates expressions, sets variables, decides conditions and logpoints,
restarts frames and forces returns, smart-steps into a chosen send, marks
objects, shows the memory view and folds the shipped frames, in the VM, the DAP
agent and the plugin, and `ns-next mcp` lets an agent debug a program, several
numbered sessions served at once, and read a traced session's trace file through
four tools of its own (2026-11-22; "The MCP server", decisions 18 and 19). It
needs its questions decided and a plan of its own.

**The formal model's open work: the grammar's remaining proofs (issues
423 and 424) and the later layers (issues 425 to 428)** (decided with
the user on 2026-12-08; [formal-model.md](design/formal-model.md)). The
first layer, the grammar, is built in Lean 4 in two batches (2026-12-10
and 2026-12-14; [issue
417](issues/0417-the-grammar-and-the-semantics-are-checked-by-no-formal-model.md),
closed): the book's lexical structure and grammar, a lexer and a
reference parser of the book's PEG proved to compute exactly them, the
book's grammar blocks generated from the model, and `ns-syntax` held to
it by `cargo xtask gates lean`. Of that layer the proof that every
production is reachable and productive ([issue
423](issues/0423-not-every-grammar-production-is-proved-reachable-and-productive.md))
and the printer's round trip ([issue
424](issues/0424-the-printers-round-trip-is-proved-by-no-formal-model.md))
are not built. The later layers follow, each on the one before: the
static semantics ([issue
425](issues/0425-the-static-semantics-are-checked-by-no-formal-model.md)),
the dynamic semantics as an executable reference interpreter ([issue
426](issues/0426-the-dynamic-semantics-have-no-executable-reference-interpreter.md)),
algorithms of the runtime ([issue
427](issues/0427-the-runtimes-algorithms-are-proved-by-no-formal-model.md))
and a checker of the optional types proved sound ([issue
428](issues/0428-no-checker-of-the-optional-types-is-proved-sound.md)),
before which the where clause's future is decided ([issue
431](issues/0431-a-where-clause-is-a-type-language-of-its-own.md)).
Each needs its design questions decided with the user and a plan of its
own.

**The layout of a NewspeakNext class body** ([issue
438](issues/0438-a-newspeaknext-class-bodys-layout-is-not-decided.md)):
NewspeakNext's own syntax is built (2026-12-20; [issue
421](issues/0421-newspeaknext-has-no-syntax-of-its-own.md), closed),
its class body three groups in braces as Newspeak3's are three in
parentheses, since the user deferred how a class body is laid out --
the three groups or one body -- and decided that everything is built
regardless. The question waits for the user, unscheduled; its answer
changes the class body's rule and what reads or writes it, nothing
else. A map literal, which NewspeakNext's syntax left out, is a
question of its own, also waiting for the user ([issue
429](issues/0429-there-is-no-map-literal.md)).

**Road step 9, an optimizing JIT with type feedback, inlining and
deoptimization**, Strongtalk's and HotSpot's class: hot code recompiled along
the receiver types the inline caches recorded, built to the deoptimization
contract road step 7c wrote and on the feedback, frames, assembler and code zone
road step 8 left for it ([execution.md](design/execution.md), "JIT tiers", "The
deoptimization contract"; step 9 of [ROADMAP.md](ROADMAP.md)). Designed with the
user on 2026-11-04 and 2026-11-05 in fourteen decisions
([execution.md](design/execution.md), "The optimizing JIT"): one tier, an SSA
control-flow graph in Maglev's shape, the repository's own backend, a compiler
thread fed a snapshot, customization per receiver application, traps by default,
inlining planned by frequency, unboxed numbers, frame objects for inlined
activations, partial escape analysis and invalidation per application, in ten
stages. Its first stage, the foundation without speculation, is built
(2026-11-06; "The optimizing tier's foundation"): a budget per body that
baseline code spends, a snapshot compiled at the safepoint into an SSA graph, a
linear scan that keeps values in machine registers between interrupt points and
writes them back before each, the code emitted through the baseline's templates
and installed beside its baseline code, abandonment, and the stress modes
`OPTIMIZE_EARLY` and `FORCE_DEOPTS`; measured -1.45% on the geometric mean
against `master` ("What the optimizing tier's foundation moved"). Its second
stage, speculation, is built (2026-11-06 and 2026-11-07; "Speculation"): a
method body's copies per receiver application and entered application, reached
by receiver-guarded cells, the push and a dispatching entry for `super`, private
lexical and interpreted sends; own slots at fixed offsets; guards that trap at
arithmetic, conditionals and sites never executed; versions against
deoptimization loops, an abandonment one too, the last compiled without traps;
the invalidation of copies by an edit, a bulk forward and a reclaimed id, what a
copy whose key lives relied on kept across a full collection, and
`NS_NEXT_STRESS_DISCARD_OPTIMIZED`; measured -3.17% on the geometric mean
against `master` ("What speculation moved"). Its third stage, inlining, is built
(2026-11-07 to 2026-11-09; "Inlining"): a plan over a tree of snapshots of the
body and its callees, by frequency under limits measured; type-cases of up to
four inlined callees in the cache's order; accessors, quick methods, `==`,
`class`, `SmallInteger` operations and indexed access as nodes; every inlined
scope at the interpreter's position in the physical frame; blocks compiled with
their home and eliminated where nothing lets them escape, made by the exit that
finds them live; the recompilee found by walking up the stack; and a copy freed
when anything it inlined changes; measured -34.0% on the geometric mean against
`master` ("What inlining moved"). Beside it, `Float` in machine code is built
(2026-11-09; "Floats in machine code"): `Float`'s arithmetic, orderings, `=`,
`sqrt`, sign, class tests, roundings and `asInteger` and a `SmallInteger`'s
mixed rows computed bit for bit as their leaves compute them, through row stubs
in baseline code and as tagged nodes in optimized code, every x86_64 binary
built for x86-64-v2; measured -10.1% on the geometric mean against `master`,
Mandelbrot 75% and NBody 72% faster ("What floats in machine code moved"). Its
sixth stage, on-stack replacement into optimized code, is built ahead of its
turn (2026-12-05 and 2026-12-06; "On-stack replacement into optimized code"): a
frame interpreted at a loop's backward jump enters its copy at the poll of the
loop's head once every fact the code past the poll assumes holds, a reified
frame where the copy makes its frame's object ("Optimized code makes its own
frame's object"). Its fifth stage, unboxed floats, is built (2026-12-08;
"Numbers"): a `Float64` in a float register and, across a call, in a slot of the
frame's area, tagged only where a use needs its word, the word made of it kept
as a cache; measured -8.82% on the geometric mean against `master`, Mandelbrot
74.6%, NBody 51.3% and CD 23.2% faster, DeltaBlueTon80 +0.2 to +1.3% by the
sitting, its compiles 1.0% shorter than `master`'s and its steady state level
("What unboxed floats moved").

The step of standing optimized frames (above) that lets a block escape
from an inlined method is road step 9's **fourth stage, inlined
frame objects and the non-local return into an inlined home**, with
`NS_NEXT_STRESS_INLINED_FRAMES` ("The optimizing JIT", "Closures, frames and
non-local return in inlined scopes", "Stages"), which lifts the plan's rule that
sends every callee whose scope would create a block that escapes; it gets its
design questions and its plan when it comes up ([issue
3](issues/0003-optimized-code-makes-no-frame-object-for-an.md)). Beside them
stand what the first three stages left ([issue
51](issues/0051-optimized-code-takes-no-immediate-literal-as-an.md) to [issue
75](issues/0075-an-integerbinary-with-a-mixed-operation-answers-no.md)) and what
the baseline's stages left to the steps after them ([issue
10](issues/0010-whether-a-send-calls-through-its-cache-cell.md) to [issue
45](issues/0045-the-jits-third-stage-left-four-smaller-costs.md)).

Road step 8 is complete (2026-11-04): the baseline JIT, Cog's class, in six
stages ("The baseline JIT's foundation", "Sends, returns and the exit that
materializes", "The entry at a send", "Stage 4: closures, non-local return,
allocation and the barrier", "The code zone", "When a body is compiled", "Polls
and the depth check", "Stages"): `ns-memory`'s doubly mapped code zone and the
entry into machine code, `ns-assembler` with the x64 and AArch64 encoders, and
in `jit/` the macro assembler of the VM's idioms and its register roles, the
stubs and the baseline compiler's one exhaustive `match`; a cached send calls
through a machine-readable cell beside its cache entry into the callee's machine
code or a stub, the callee returns by `ret`, the miss leaf compiles a callee
from inside machine code, and an exit at any depth materializes every compiled
frame; an interpreter's send calls a compiled callee's machine code through a
call stub, and every compiled body is entered wherever it runs. Stage 4 put the
rest in machine code: eden's bump and the write barrier inline, the own slots,
instantiation and the initializers as compiled calls, `MakeClosure` and a
closure's activation as a compiled call through the closure stubs, the outer
locals, the futures and their forcing by `resolve`, and the cut of a non-local
return; every body compiles lean, its baseline frame reified only in a twin
compiled on demand. And it made everything that grows reclaimable: the code zone
is compacted and frees the code of dead bodies, the exit budget decays and an
abandoned body is revived, a program-made symbol takes no number and dies with
its object, every table beside the object space has a growth limit, the site
ranges slide at a full collection, and committed memory is given back by a band
and a damping. Measured with three builds a side, the geometric mean over
twenty-three sources is 54.6% faster than `master` and 5.7% faster than stage
4's tree before the reclamation ("What reclamation moved"); `bench_megamorphic`
(+2.8%, [issue 99](issues/0099-bench-megamorphic-ns-is-1-3-to-3.md)),
`bench_recursion` (+0.7%, [issue
247](issues/0247-bench-recursion-ns-is-0-7-slower-than.md)) and, against that
tree, `bench_signal` (+0.9%, [issue
246](issues/0246-bench-signal-ns-is-0-9-slower-for.md)) were slower. Stage 5
brought back into machine code the frames that ran interpreted to their return:
an interpreted backward jump switches its frame into the body's machine code at
the loop's head, the body compiled at its 40th such jump if it has none
(`jit::back_edge_ready`, `jit::at_back_edge`), a frame that left its machine
code for a poll's safepoint goes back into it once the safepoint is served, a
compiled push makes one compare for the depth and a safepoint request, and the
depth count, measured in `rbp`, stays in its machine word. Measured with three
builds a side, the geometric mean over the twenty-three sources is 8.6% faster
than `master`, stage 4's tree, `bench_megamorphic` 85.1%, `bench_new` 38.3%,
Havlak 2.9% and DeltaBlue 4.5%, Queens' +2.6% the code's placement ("What
on-stack replacement moved"; [issue
245](issues/0245-program-in-machine-code-measures-where-its-bodies.md)). Stage 6
is all of it on AArch64, on Linux and Apple's platforms, Windows on ARM staying
interpreted: the AAPCS64 roles mapped one to one from x64's, the return address
stored into its frame by the callee's prologue, `sp` on the thread's stack, and
the suite run under `qemu-aarch64` in Docker in the gate group `aarch64`, beside
`linux`, both at the end of a batch ("Fixed registers and the calling
convention", "The return addresses lie in the frames", "Tests"); AArch64 is
unmeasured, since QEMU times nothing ([issue
24](issues/0024-aarch64s-speed-is-unmeasured.md); Windows on ARM [issue
25](issues/0025-windows-on-arm-runs-interpreted.md)). Road step 8 as a whole,
Cog's class, for x64 and arm64, is step 8 of [ROADMAP.md](ROADMAP.md). Road step
7 is complete: 7c wrote the contract the JIT tiers build to
([execution.md](design/execution.md), "The deoptimization contract"). The step
between 7 and 8 is built: `Closure>>whileTrue:` and `whileFalse:` and
`Array>>do:` are Newspeak loops, whose sends the JIT sees through
([core-library.md](design/core-library.md), "Real bodies for control flow and
`do:`"); before the JIT they cost: `bench_do.ns` is 61% slower, Bounce 17%, CD
3.3%, the geometric mean 4.8%, which the baseline JIT is to recover by inlining
the loops' sends ([execution.md](design/execution.md), "What Newspeak loop
bodies moved").

7a′, 7b and 7a are built. The register windows overlap, in Cog's layout -- the
arguments, then the header, then the other registers, the header's words left
out of the register numbering and 14 words in every build -- so a send's own
callee lies on its caller's slots, which are its first registers, and its
arguments are copied into no window of its own
([execution.md](design/execution.md), "Overlapping register windows"). Built in
two stages, each measured against the tree before it: the first -- a send's
arguments contiguous slots or consecutive sources read in place, the argument
buffer gone -- no program slower than `master` with its builds separated and
twelve of twenty-four faster ("What contiguous arguments moved"); the second
level with the first on the geometric mean, -0.09%; of the two programs slower
with their builds separated, DeltaBlueTon80 is still 0.9% slower once its causes
the code could fix were fixed ([issue
250](issues/0250-deltablueton80-is-0-9-slower-after-overlapping-register.md)),
and Mandelbrot is level ("What overlapping windows moved"). Neither a push nor a
pop writes a scratch register: the leftover analysis finds what a frame may read
before writing it, the decoder refuses image code that reads it, and every trace
of the stack drops it ("What the leftover analysis moved";
[memory.md](design/memory.md), "What the collector traces"). A running
activation is suspended into its frame and resumed from it lazily, the landing
point of every later deoptimization, and a sixth stress mode runs every golden
on from suspended frames ([execution.md](design/execution.md), "Suspending and
resuming"); every running activation is a frame of tagged words in one
reservation of the heap's, every word of which but the return addresses is
traced, with no stack map but those of the compiled frames that stand through a
collection, walked frame by frame (`Heap::trace_stack`), and measured no slower
than the stack of entries before it -- nineteen of twenty-four programs faster,
the rest level, with three builds a side that vary the block layout inside
`vm::run` ([execution.md](design/execution.md), "What frames as words moved").
Road step 6 and `new` as compiled code are built, so a factory and the
initializers are compiled code the JIT tiers will compile like any other.

**What 5b1 cost.** Measured in release, three pinned builds a side, against
master (`4c6fe489`) and task by task: every program within noise, but
`bench_megamorphic.ns`, +1.3-2.1% after the private and super accessor check, at
the edge of build noise and not diagnosed ([issue
99](issues/0099-bench-megamorphic-ns-is-1-3-to-3.md)). Everything up to road
step 6 on the road is built, and `new` as compiled code, road steps 7b, 7a and
7a′, 7c's contract and the loops' Newspeak bodies after it; each step has its
entry in [PROGRESS.md](PROGRESS.md), and the whole road is
[ROADMAP.md](ROADMAP.md).

**Measuring.** The protocol is [execution.md](design/execution.md)'s "What
removing the re-entries moved"; every compared binary, the current tree
included, is built with the same explicit `RUSTFLAGS` (`CLAUDE.md`, "Working in
this repository"), and the three builds a side vary the block layout inside
`vm::run` as that section says, and the current tree's three lay the code zone
out at three paddings as "What reclamation moved" says. The measurement
sources under `benchmarks/micro/` are listed by mechanism in
[execution.md](design/execution.md), "The microbenchmarks"; four others --
`bench_new.ns`, `bench_new2.ns`,
`bench_newarg.ns` and `bench_do.ns` -- are not in the tree and must be written
out from [execution.md](design/execution.md), "What spec-conformant lookup
moved", never reconstructed from a prose description: a reconstruction runs and
prints the right answer while measuring something else. The Are We Fast Yet
benchmarks are in the tree and measured as [execution.md](design/execution.md),
"The Are We Fast Yet benchmarks", describes.
