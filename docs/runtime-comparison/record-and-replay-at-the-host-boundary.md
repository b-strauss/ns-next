# Recording a run at the host boundary and replaying it

ns-next would be able to record everything that enters a running
program from outside -- clock readings, entropy, arguments, input, what
a collection cleared -- and run the program again from that log to the
same states, reporting the first output that differs. It serves
robustness (a failure seen once is reproduced exactly), tooling (the
basis of stepping backwards in the debugger) and testing (a recorded
session is a regression test of every tier).

## What it would bring

- **A failing run that fails again.** A golden that fails once under a
  stress mode, a benchmark whose result is wrong one run in a hundred, a
  report from a user: with a log, the run is repeated to the same
  instruction count and examined under the debugger.
- **Time travel.** A debugger that can restart from a snapshot and
  replay to any earlier stop can step backwards; `docs/design/debugger.md`
  plans none today.
- **A check of machine code on long, interactive runs.** A log recorded
  interpreted and replayed under the JIT must produce the same outputs; with
  [heap-digest-oracle-between-tiers.md](heap-digest-oracle-between-tiers.md) the
  same heaps.

Eurasia reports a recorded session of its IDE in a browser -- 395
top-level events, about 105,000 log events -- replaying on the command
line with identical outputs, from the start and from a checkpoint in
the middle
(`prior-art/newspeak/EURASIA_M7_SNAPSHOTS_REPLAY_DESIGN_2026-11-18.md:139`,
section 6). ns-next has no such measurement.

## What it would cost the running system

Not recording: one indirection where a leaf reads the host, if the host
functions become a table a recorder can wrap; those leaves are the
clock, the transcript and the like, none on a hot path but
`platform time`'s readings in a benchmark's own harness.

Recording: a log entry per input and per output, bytes appended to a
buffer; and, for weak structures, clearing restricted to announced
points, which lets a `WeakArray` hold a dead object until the next
point -- memory held longer, by a bound the recorder chooses.

The lasting cost is a discipline on the whole system, even when nothing
records: no tier may make a program-visible difference, and the VM's own
allocations may never reach a program-visible count. ns-next holds most
of that already; where it would bind is the collector's schedule, which
differs between the tiers today because optimized code eliminates
allocations, so a weak reference clears at different instants under
different tiers.

## Where ns-next stands

- Every effect of a program goes through a mirror row; nothing
  re-enters the run loop from Rust, and there are no host callbacks
  (`docs/design/core-library.md`, "The VM mirror is the whole Rust
  boundary"). The host is reached from a few places:
  `crates/ns-runtime/src/platform.rs` writes the transcript to standard
  output and reads the clock (`:110`, `:153`).
- Identity hashes do not depend on the tier
  (`r[runtime.memory.identity-hash]`); maps and sets iterate in
  insertion order.
- Collections are triggered by memory and by table growth
  (`crates/ns-runtime/src/heap/limits.rs`; `docs/design/memory.md`,
  "The trigger and the growth policy"). Both collectors clear weak
  slots and mourn ephemerons whenever they run
  (`r[runtime.memory.weak]`, `r[runtime.memory.ephemeron]`), so what a
  program reads from a `WeakArray` without an explicit
  `platform kernel garbageCollect` depends on the schedule.
- Every mirror row has an effect class, and only an input row answers a
  value taken from outside the VM -- the host's clock, whether the
  operating system grants memory -- and only an output row sends one out
  (`r[vm.mirror.effect-classified]`; `crates/ns-runtime/src/builtins/effect.rs`;
  `docs/design/core-library.md`, "The VM mirror is the whole Rust
  boundary"). There is no log and no replaying host.

## What other systems do

Bracha's contract keeps a ledger of nondeterminism: clocks, randomness,
host calls and callbacks are inputs; the scheduler's choice is fixed or
logged; collection timing as seen through weak clearing, the order of
population queries and the identity hash must be deterministic or
logged
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:160-182`).

Eurasia puts the log at its `Host` trait: a `Recorder` wraps a real
host and appends every input and output in the order the VM meets them;
a `Replayer` answers inputs from the log, calls no host, and reports the
first output that differs as a `Divergence`
(`prior-art/eurasia/crates/eurasia-core/src/replay.rs:4-18`, `:221`,
`:432-449`). Its collections fall due by a count of allocations, which a
checkpoint saves, so a replay collects at the same points
(`prior-art/eurasia/crates/eurasia-core/src/interpreter.rs:541`, `:764`).

Eastasia's contract then frees the collector and the optimizer: weak
references clear only at clearing points -- an explicit collection, or
the first safepoint after an announced budget of allocations -- and what
cleared is a logged input, so "its schedule, its generations and whether
it runs concurrently are invisible"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:113-135`, `:137-160`);
a logical allocation clock ticks for an allocation the optimizer elided
and never for one the VM makes for itself, "an allocation ticks only if
the program's semantics makes it, never a cache" (`:243-259`); and
compiled code allocates inline only within an allowance to the next
clock event. For parallel actors it adds the order of deliveries as an
input (`:969-979`).

## How ns-next could build it

1. The boundary first:
   [one-host-interface-for-every-effect.md](one-host-interface-for-every-effect.md)
   and the input and output rows the mirror's effect classes name
   (`r[vm.mirror.effect-classified]`).
2. A `vm.*` rule with a test: nothing the VM allocates for itself -- a
   cache's entry, the JIT's records, a trace's names -- is visible to a
   program.
3. A recording host and a replaying host in `ns-cli`, `run --record`
   and `run --replay`, the log a file beside the program; a replay's
   divergence is an exit status of its own and a line naming the event.
4. Weak structures: a decision between clearing points with a logged
   clearing, an allocation clock every tier ticks alike (which costs
   optimized code an add per eliminated allocation), or a recording mode
   that runs interpreted with an allocation-count trigger.
5. Snapshots as checkpoints, once an image can hold a running world
   ([resume-rules-for-a-running-world-image.md](resume-rules-for-a-running-world-image.md)),
   so a replay starts in the middle.

Invariants to keep: the leaves stay leaves
(`r[vm.machine.leaf-contract]`), a host function is not Newspeak code;
the brand and `r[vm.heap.no-native-frame-below-safepoint]` are
untouched, since logging happens inside a leaf. Tests: every golden
recorded and replayed under each tier; a replay with one log entry
altered must diverge.

## Open questions

- Is replay a goal of ns-next, or only determinism rules that keep it
  possible?
- How do weak references stay deterministic across tiers: clearing
  points, an allocation clock, or an interpreted recording mode?
- Does a recording cover the debugger's commands, so that a debugging
  session replays too?
- With actors on several threads, is the order of deliveries logged, as
  Eastasia proposes?
