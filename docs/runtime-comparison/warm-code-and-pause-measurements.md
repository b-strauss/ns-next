# Measurements of warm code, warm-up and pauses

ns-next would measure what an interactive program feels: how fast code
runs that is entered often but never long enough to become hot, how
long a program takes to reach its speed, and how long and how often the
collector and the compilers stop it. It serves performance, by making
visible costs the steady-state benchmarks cannot show.

## What it would bring

The benchmark figures are steady-state throughput: Are We Fast Yet's
programs after a warm-up, `--timed --warm-up 2000 --measure 3000`, and
`ns-next bench`'s iterations (`docs/design/execution.md`, "The Are We
Fast Yet benchmarks"). A loop that runs for seconds ends up in
optimized code with full caches. An editor, a language tool or a
server's request handler does not: it runs thousands of different short
paths per event, each a few times, across a large live heap, and then
waits. Its speed is the interpreter's and the baseline code's speed,
the cost of misses and compiles, and the length of pauses.

Three measurements would show it:

- **An event-driven workload**: a Newspeak program modelling an editor
  buffer or a tool -- many small, varied operations over a large object
  graph, driven as a stream of events, reporting the time per event and
  its distribution rather than a mean.
- **Warm-up curves**: the time of the first, tenth, hundredth iteration
  of each benchmark, and the time until the score is within a few
  percent of its final value.
- **Pause distributions**: every scavenge's, full collection's,
  compile's and code-zone compaction's duration, as percentiles, not
  only a total and a maximum.

Eurasia found by such a probe what its benchmarks hid: with a compiler
that made its benchmarks about twice as fast as Primordial Soup's, a
keystroke in its IDE took 832 ms against Primordial Soup's 205 ms,
because compiled code never ran inside host callbacks and sends that
are not understood were never cached; after both were fixed it took 183
ms (`prior-art/newspeak/EURASIA_COMPILER_DESIGN_2026-11-19.md:939-959`).
ns-next caches a `doesNotUnderstand:` and runs no callbacks, so those
two causes do not apply; what its own probe would find is unknown.

## What it would cost the running system

Nothing in a program not being measured: the event-driven workload is a
benchmark program, the warm-up curve is the harness printing times it
already takes, and per-pause records are a duration appended to a
buffer at each collection when statistics are on -- the collector takes
those two timestamps already for its totals.

## Where ns-next stands

- The harness measures after a warm-up and reports runs a second;
  `bench` reports per-iteration times (`docs/design/execution.md`,
  "The Are We Fast Yet benchmarks").
- `CollectorStatistics` holds the number of scavenges and full
  collections and, for each kind, the total and the longest pause
  (`crates/ns-runtime/src/heap.rs:2621-2628`), printed by `ns-next
  run`'s collector statistics (`crates/ns-cli/src/entry.rs:69-76`). No
  distribution, and no time of compiles or code-zone compactions.
- The trace reports every compile, optimization and code-zone event
  (`docs/design/developer-tool.md`, "Stage 1: tracing") without
  durations of the pauses they cause.
- The baseline JIT compiles at a body's second entry
  (`docs/design/execution.md`, "When a body is compiled"), a threshold
  chosen for exactly the warm case; no measurement of warm code holds
  it.
- No benchmark program is application-sized or event-driven: the
  analyzer and the formatter, the largest tools of the repository, are
  Rust.

## What other systems do

Eurasia drives its IDE in a headless browser through a scripted editing
session of 31 scenarios and reports wall time per keystroke beside its
benchmark table
(`prior-art/newspeak/EURASIA_COMPILER_DESIGN_2026-11-19.md:939`, section
19). Eastasia's design states the requirement -- "Short pauses before
throughput. A frame is 8 to 16 ms. The nursery must scavenge in well
under a millisecond" -- names as open whether warm code needs a
baseline compiler, "event-driven programs spend much of their time in
code that is warm but not hot", and lists among its open questions:
"An interactive VM is judged by frame times and pauses: typing in an
Emmanuel document, scrolling, opening a browser. These probes need
defining"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:1005-1009`,
`:506-510`, `:1197-1199`).

## How ns-next could build it

1. A benchmark program under `benchmarks/`: a text buffer as a tree of
   lines with an undo history and a tokenizer over it, driven by a
   recorded stream of edits; verified by an outcome file as every
   benchmark is (`crates/ns-cli/tests/run_benchmarks.rs`), timed per
   event.
2. The harness: an option that prints each iteration's time from the
   first, for the warm-up curve.
3. `CollectorStatistics` and `JitStatistics` gain a small histogram of
   pause durations (fixed logarithmic buckets, no allocation at a
   pause); the statistics options print percentiles; the trace file
   carries each pause as an event with its duration, so the plugin's
   tool window can show them on the run's timeline.
4. `docs/design/execution.md` gains the figures beside the
   steady-state ones, measured as the `measuring-performance` method
   prescribes.

No rule and no invariant is touched. The new benchmark runs under both
lowerings in the profile `benchmarks-verify`.

## Open questions

- Which program stands for interactive use: a synthetic editor model,
  or a real Newspeak application ported to run on ns-next?
- Is there a pause goal -- a scavenge under a millisecond, say -- that
  the gates should hold, or are the figures only reported?
- Do compiles count as pauses to be bounded, which is the planned
  compiler thread's reason?
