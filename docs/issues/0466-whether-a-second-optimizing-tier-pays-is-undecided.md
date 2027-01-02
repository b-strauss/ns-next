---
title: "Whether a second optimizing tier pays is undecided"
kind: design-question
areas: [jit]
priority: P3
status: open
opened: 2026-12-31
origin: "Asked by the user on 2026-12-31, on branch feature/standing-frames; rejected for the time being in road step 9's design, 2026-11-04 and 2026-11-05"
related: [48, 49, 50, 90]
---

### The question

ns-next has one optimizing tier above the baseline. Its design rejected two
"now" and kept the graph open for a second
([execution.md](../design/execution.md), "One tier, an SSA graph, the macro
assembler"). Does a second tier pay once the planned stages are built: one that
compiles only the hottest bodies, takes longer over each and makes better code?

The planned stages each make every optimizing compile longer: escape analysis
with late inlining ([issue
49](0049-the-optimizing-tier-has-no-escape-analysis-and.md)), range analysis
([issue 50](0050-the-optimizing-tier-has-no-range-analysis.md)), and the loop
optimizations and the better register allocator of [issue
90](0090-five-families-of-jit-techniques-beyond-the-stages.md), which are
options only. With one tier every body that runs hot pays for all of them.

### Options

- **One tier, every pass in it.** One pipeline, one set of descriptions and one
  kind of optimized copy. A body waits longer for its first optimized code, or
  the program for the compile where it is synchronous.
- **One tier, its effort chosen by the body.** The same pipeline leaves out its
  costly passes at a first compile and runs them when the body is compiled again
  after it has run on. Optimized code spends no budget today ("The budget"), so
  the first copy would have to count, as a second tier needs too.
- **A second tier on the same graph.** Its passes start from the graph the first
  tier builds, as V8's Turbolev builds TurboFan's input from Maglev's. It needs
  a trigger in the first tier's code, a way from a running first copy into the
  second at a loop's head, and the way back at a failed speculation.
- **A second tier with a form of its own.** A sea of nodes was rejected for
  ns-next, since nearly every node of a Newspeak body sits on an effect chain;
  the reasons are in the design section above.

Prior art, by default flags: V8 compiles with Maglev at 400 invocations and with
TurboFan at 3,000 (`src/flags/flag-definitions.h:1136-1156`), and can run with
Maglev as its top tier (`maglev_as_top_tier`, lines 639-644). HotSpot compiles
with C1 at 200 invocations and with C2 at 5,000
(`src/hotspot/share/compiler/compiler_globals.hpp:175-196`).

What each option means for an image, for the debugger and for the code zone's
size is not worked out.

### What decides it

Measurements, taken once the compiler thread ([issue
48](0048-the-optimizing-compiler-runs-synchronously-at-the-safepoint.md)) and
the planned stages are built, not before: the thread takes the compile's pause
from the program, which a cheap first tier would only shorten.

- the share of a run the optimizing compiler takes, by pass, and how long a body
  runs in baseline code while its compile waits or runs;
- what each costly pass gains, and on how many of the compiled bodies;
- the warm-up of short programs beside the steady state of long ones, by the
  protocol of "Against Java and CPython".

A second tier pays where the costly passes gain much on few bodies and the wait
for them is measurable on the others.

### Where

- [execution.md](../design/execution.md), "One tier, an SSA graph, the macro
  assembler", "The budget", "The optimizing JIT", "Stages"
- `jit/optimizing/`, `jit/budgets.rs`, `heap/optimization_budgets.rs`
