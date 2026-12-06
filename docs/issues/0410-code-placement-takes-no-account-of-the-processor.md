---
title: "Code placement takes no account of the processor it runs on"
kind: research
areas: [jit]
priority: P3
status: open
opened: 2026-12-06
origin: "Split out of the placement policy with the user on 2026-12-06: the policy is built processor-independent first, everything that depends on the processor later"
related: [245, 409]
---

### The direction

The placement policy ([issue
409](0409-machine-code-lands-in-the-code-zone-wherever.md)) aligns bodies, loop
heads and stubs to 64 bytes on every processor, by the user's decision of
2026-12-06: the mechanism holds on every core, the best parameters differ by
microarchitecture, and the one machine measurements run on (an Intel Core Ultra
9 285K) cannot justify a parameter tuned to it. What depends on the processor
was split out to here, to be weighed once machines of other kinds can be
measured -- Zen, Apple silicon, Neoverse -- and only by a measurement on them.

### Options and prior art

- **The alignment by microarchitecture.** HotSpot lowers `CodeEntryAlignment`
  from 64 to 32 on Ampere 1A/1B and Neoverse V1 to V3
  (`prior-art/jdk/src/hotspot/cpu/aarch64/vm_version_aarch64.cpp:251-253`,
  `:373-374`) and keeps 32 on x86 with C2; V8 aligns arm64 loop headers to 8,
  and to nothing on macOS
  (`prior-art/v8/src/codegen/arm64/assembler-arm64.cc:566-586`).
- **A padding limit.** HotSpot sets `MaxLoopPad` to 11 on new Intel server
  cores and Zhaoxin: a loop head is not aligned when the padding exceeds 11
  bytes and its first four instructions fit before the boundary
  (`cpu/x86/vm_version_x86.cpp:1684-1693`, `share/opto/block.hpp:234-251`).
- **NOP forms by vendor.** HotSpot's `Assembler::nop` chooses between Intel's,
  AMD's and Zhaoxin's sequences, and whether address NOPs follow each other
  (`cpu/x86/assembler_x86.cpp:4342` ff., `UseAddressNop`).
- **The Intel JCC erratum.** On Skylake-derived cores a jump, or a fused
  compare and jump, that crosses or ends at a 32-byte boundary falls out of the
  micro-op cache; HotSpot (`cpu/x86/c2_intelJccErratum_x86.cpp`) and V8
  (`AlignForJCCErratum`, `src/codegen/x64/assembler-x64.cc:604-631`) pad such
  branches only on the models Intel lists. The development machine is not
  among them.
- The choice at run time would read `ns-tooling`'s `processor.rs`, which
  already reads CPUID at each binary's start.

### Where

- [execution.md](../design/execution.md), "Where machine code lands"
- `crates/ns-assembler/src/x64.rs`, `aarch64.rs`; `crates/ns-runtime/src/jit/`
