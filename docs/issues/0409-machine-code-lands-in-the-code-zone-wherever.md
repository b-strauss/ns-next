---
title: "Machine code lands in the code zone wherever the bytes before it end"
kind: enhancement
areas: [jit, tooling]
priority: P2
status: open
opened: 2026-12-06
origin: "The placement policy decided with the user on 2026-12-06 in four decisions, after the profile's findings; the batch left unscheduled the same day"
related: [245, 410, 411]
---

### Motivation

A program in machine code measures where its bodies land in the code zone
([issue 245](0245-program-in-machine-code-measures-where-its-bodies.md), which
holds every measurement): the same machine code, instruction for instruction,
measured 2% to 17% apart by its place alone -- `bench_while.ns` 17% over
seventeen zone paddings, `bench_loop.ns` 5% when larger stubs moved its body,
`bench_send.ns` +2.1% and DeltaBlueTon80 +1.2% when the stubs grew by a few
hundred bytes, CD +2.2% when its hot `recurse:seen:voxel:motion:` moved from
64-byte phase 0 to 48 and two optimizing compiles swapped their install order.
Aligning every body to 64 bytes made CD level but `bench_while.ns` 9.6% and
Richards 1.9% slower: a body's start fixes the phase of its loops at whatever
the code before them makes it, a lottery moved into the body.

Today a body starts at a multiple of 16 bytes (`jit::BODY_ALIGNMENT`), its data
words at 64 (`macro_assembler::BODY_WORDS_ALIGNMENT`); the stubs are installed
back to back at 16 (`jit::zone_with_paddings`); a compaction keeps each body's
alignment (`zone::CompactionPlan`). `ns-assembler` aligns data only, with zero
bytes after the last instruction (`Assembler::align_data`), and has no NOP
beyond what an encoder emits for itself.

Measured while the one stack was built, 2026-12-25, three release builds a
side, processes interleaved, medians, "before" the tree without it
([execution.md](../design/execution.md), "The one stack, measured
2026-12-25"):

- **The baseline's bodies start on a line already.** One with data words
  begins and ends at a multiple of 64, so it takes up today's paddings, and
  the bodies of the three builds begin alike in their lines. The protocol's
  builds have not sampled a body's phase since the data words were aligned,
  and builds b and c can place the bodies alike altogether: on the tree before
  they begin at the same places modulo 2,048 in all three programs below.
- **64-byte starts can make things worse.** Classes of 9, 20 and 40 mixin
  levels instantiated, each level's initializer the same code a fixed distance
  on: with every optimized body at a multiple of 64 the tree before takes
  113.5, 24.2 and 90.5 ms where it takes 77, 18.7 and 50 at multiples of 16;
  the one stack 76.2, 20.0 and 49.1 against 81.9, 19.8 and 51.6.
- **The distance between bodies does that, not their start.** Bodies of 1,990
  bytes come to lie 2,048 apart. Free bytes after each body, no instruction
  touched, make the chain of 9 take 112 to 116 ms at 2,048, 3,072 and 4,096
  bytes on either tree, the chain of 20 24, 24 and 45, and the chain of 40
  74 to 96 at the first two and 138 to 173 at 4,096, against 50. Rounding
  starts to 64 makes such a distance likelier for bodies of one length, which
  a chain of alike callees has; a policy that aligns starts has to be measured
  on these three programs besides those below.
- **One sensitivity was no matter of placement**: a jump right after an
  initializer's call returned, over a store hardly run, cost the chain of 9
  up to 9% at some places three bytes apart. With the store out of line it
  takes 75.0 to 76.0 ms at sixteen places a byte apart.
- The counters show no more mispredicted branches in the slow runs. The
  return predictor, the frames' addresses and, for the chain of 9, the
  instruction cache's sets are excluded; the branch target buffer, the
  micro-op cache and a load predictor indexed by address are not.

### Proposal

Decided with the user on 2026-12-06, four decisions; not built. Scheduled by
the user on 2026-12-25 for right after the branch `feature/standing-frames`,
once that branch's code, which the policy places, is final. The design is
amended first and put to the user: the four decisions align starts, and
nothing in them keeps alike bodies from the distances measured above.

1. **Processor-independent, at 64 bytes.** The policy aligns to the cache
   line, 64 bytes, on x64 and AArch64 alike, with no switch by vendor, model or
   CPUID: the mechanism -- fetch windows, cache lines, micro-op cache windows --
   holds on every core, the best parameters differ by microarchitecture, and
   one development machine cannot justify a parameter tuned to it. Everything
   that depends on the processor is [issue
   410](0410-code-placement-takes-no-account-of-the-processor.md).
2. **What is aligned:** every body's start; every loop head, in baseline code
   (the target of a backward jump, `jit::baseline`) and in optimized code (a
   loop head block, `jit/optimizing/emit.rs`); and every stub the zone installs
   on its own (`zone_with_paddings`: the entry, call, closure call, exit, miss,
   refusing, cut, polymorphic, megamorphic and both dispatching stubs, and the
   start of the accessor stubs' block -- not each entry inside that block,
   hundreds of small ones). The baseline's loop heads are measured as a
   variant of their own and stay only if they pay (below).
3. **Every loop head, unconditionally**, as V8's TurboFan and Maglev align
   theirs: neither tier has a back edge's frequency, and a condition on it is
   [issue 411](0411-a-loop-head-is-aligned-however-rarely-it.md). The padding
   lies before the head, run once at each entry into the loop from above, not
   at each iteration.
4. **The padding** is NOPs: on x64 the multi-byte `0F 1F` forms of the Intel
   SDM (Vol. 2B, NOP), the largest first; on AArch64 the one `nop`
   (`D503201F`), both named and sourced in `ns-assembler` as every encoding
   constant is, checked against `iced-x86` and `yaxpeax-arm`. An assembler item
   aligns the next instruction from the code's start, the code's own alignment
   (`Assembled::alignment`) raised to it so that the zone places the body
   where the item counted; one pass still lays the code out, since a padding
   is sized where it stands and a backward branch is sized after it.

**The measurement that accepts it** (decision of 2026-12-06), by the
protocol of `execution.md`, "Measurements", release builds, `master` against
the branch:

- **Stability**, the batch's purpose: on the programs whose placement is
  measured to move them -- `bench_loop.ns`, `bench_while.ns`, `bench_send.ns`,
  `bench_running_maximum.ns`, CD, DeltaBlueTon80, RichardsTon80 -- a sweep over
  zone paddings on both sides, about eight, today's multiples of 16 and the
  multiples of 64 below; the policy's spread over the 16-byte paddings must be
  far smaller than `master`'s.
- **Speed:** the geometric mean over the suite no worse than `master`'s, and
  each program whose placement moves it compared against the median of
  `master`'s sweep, not against one of its layouts, which is one draw of the
  lottery. A program slower than that with its builds separated is a finding
  of the branch, fixed there.
- The baseline's loop heads stay only if the policy with them is no worse by
  both measures than the policy without them.

**The protocol afterwards** (decision of 2026-12-06): once every stub and body
starts at a multiple of 64, today's paddings, multiples of 16 (build b: 208 and
32, build c: 96 and 176), are absorbed by the alignment and every build lays
its zone out alike. What the policy leaves -- the install order, which body
lies beside which, and the conflicts the higher address bits decide in the
instruction cache's sets and the branch predictors' tables -- the three builds
go on sampling with paddings that are multiples of 64 and pairwise distinct in
bits 6 to 11, such as 0, 1088 and 2240 for the bodies; the test that pins the
three builds' paddings, `NS_NEXT_ZONE_STUB_PADDING` and
`NS_NEXT_ZONE_BODY_PADDING`, the `measuring-performance` skill and
`execution.md`, "Measurements", change with it.

### Prior art

- **V8** (`prior-art/v8`): every code object starts at `kCodeAlignment`, 64 on
  x64 "to allow 64-bytes loop header alignment" (`src/common/globals.h:1155`);
  TurboFan aligns every non-deferred loop header
  (`src/compiler/backend/instruction.cc:903-944`,
  `src/compiler/backend/code-generator.cc:300-307`) and Maglev every loop
  (`src/maglev/maglev-code-generator.cc:822-824`) by `LoopHeaderAlign`, 64 on
  x64, padded by `Nop(n)` with the Intel SDM's NOPs of at most 9 bytes
  (`src/codegen/x64/assembler-x64.cc:2192-2218`); Sparkplug aligns none.
- **HotSpot** (`prior-art/jdk/src/hotspot`): every blob's instructions start at
  `CodeEntryAlignment`, 32 on x86 with C2 and 64 on AArch64
  (`cpu/x86/globals_x86.hpp:49-51`, `cpu/aarch64/globals_aarch64.hpp:41-43`,
  `share/code/codeBlob.cpp:116-120`); every stub is aligned to it
  (`__ align(CodeEntryAlignment)` in the stub generators); C2 aligns an inner
  loop's head to `OptoLoopAlignment`, 16, unless its back edge is taken less
  than 1% of the time (`share/opto/block.cpp:87-109`), padding the block before
  it (`share/opto/output.cpp:1847-1860`); C1 aligns a backward branch's target
  to 8 on x86 only.
- **Cog** aligns methods and entries to 8 and loop heads only in four string
  primitives; **Strongtalk** aligns nothing beyond the word; **Eastasia**
  rounds each body to 16.

### Where

- `crates/ns-assembler/src/lib.rs` (`Item`, `Assembler::finish`), `x64.rs`,
  `aarch64.rs`
- `crates/ns-runtime/src/jit/mod.rs` (`BODY_ALIGNMENT`, `install_aligned`,
  `zone_with_paddings`, the padding test), `jit/zone.rs`
  (`CompactionPlan`), `jit/baseline.rs`, `jit/optimizing/emit.rs`,
  `jit/macro_assembler.rs`
- The listings (`trace_events/listings.rs`, `ns-cli`'s `listing/`), which show
  the padding as the NOPs it is
- [execution.md](../design/execution.md), "Where machine code lands",
  "Measurements"; `.claude/skills/measuring-performance/SKILL.md`
