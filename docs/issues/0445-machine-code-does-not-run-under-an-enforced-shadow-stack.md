---
title: "Machine code does not run under an enforced shadow stack"
kind: enhancement
areas: [jit, memory]
priority: P3
status: open
opened: 2026-12-22
origin: "The plan of steps 3 to 7 of standing optimized frames, decided with the user on 2026-12-22"
related: [444]
---

### Motivation

A shadow stack is a second, protected list of return addresses the
processor compares with at every return; a mismatch ends the process.
Standing optimized frames
([execution.md](../design/execution.md), "Standing optimized frames")
depart from it on purpose in three places:

- code that became invalid is left at the return, by a rewritten return
  address (decision 9);
- code moves under standing frames, their return addresses adjusted
  (decision 9);
- frames stand while the run loop runs, and are returned into later.

ns-next's builds stay unmarked for a shadow stack, and where one is
strictly in force all the same, the program runs interpreted and `ns-next`
says so in one line on standard error (decided with the user on 2026-12-22;
`r[vm.machine.no-strict-shadow-stack]`). It then runs several times slower
than with machine code. This issue is the support that lets machine code
run there.

How common it is, as of 2026-12-22:

- A paper of December 2026 names no operating system and no mainstream
  distribution that enables shadow stacks by default in user space
  (https://arxiv.org/html/2612.15916).
- Fedora plans to enable them on x86_64 for a process whose executable and
  libraries are all marked
  (https://discussion.fedoraproject.org/t/f45-change-proposal-enable-shadow-stack-by-default-on-x86-64-system-wide/195400).
  A third party names Fedora 46 as the target and finds a module built by
  Fedora's `rustc` marked and one built by rustup's stable one not
  (https://github.com/hexproofdev/python-shadow-stacks). Fedora's own
  decision was not read.
- Windows' default mode takes a mismatch in dynamic code that is not
  registered; the strict mode ends the process (the trial,
  [execution.md](../design/execution.md), "Conditions").

### Proposal

Not designed. The direction found, inferred and not tried:

- The own stack gets a shadow stack of its own, switched with it at an
  entry and an exit, so that standing frames keep their entries. Linux lets
  a process map one, on x86_64 and on AArch64. On Windows only a fiber gets
  one, by a summary of the paper.
- Invalid code is left through a jump patched into the code after the call
  instead of a rewritten return address.
- No code is moved under a standing frame in this mode.
- An exit that drops frames drops their entries (`incsspq`), and one that
  rebuilds frames makes entries for them.

The hardware's own cost by that paper, on SPECspeed integer: 1 to 2% on
Intel, 4 to 6% on AMD.

### Prior art

- **V8** has it for Windows on x64 only, off by default and named
  "incomplete and experimental" (`gni/v8.gni:281-284`, `BUILD.gn:977`). It
  patches the code after the call in place of the return address
  (`src/deoptimizer/deoptimizer.cc:408-411`), drops entries with `incsspq`
  when it unwinds (`src/builtins/x64/builtins-x64.cc:5085`) and makes
  entries for rebuilt frames by calls
  (`Generate_CallToAdaptShadowStackForDeopt`, same file, line 175).
- **Firefox** passes its tests with shadow stacks on, its JIT included, by
  the paper's abstract.
- **.NET** marks its hosts compatible since version 9
  (https://learn.microsoft.com/en-us/dotnet/core/compatibility/interop/9.0/cet-support);
  .NET 6 did not support the strict mode.
- **HotSpot** detects the processor's feature
  (`cpu/x86/vm_version_x86.cpp:3155`) and rewrites return addresses
  regardless (`share/runtime/frame.cpp:352`); no handling was found.
- **Cog, Strongtalk, Eastasia**: a search of their sources found nothing.

### Where

- [execution.md](../design/execution.md), "Standing optimized frames",
  decisions 3 and 9, "Conditions"
- `crates/ns-memory/src/shadow_stack.rs`, `jit::available` in
  `crates/ns-runtime/src/jit/mod.rs`, which keep machine code away from one
- `crates/ns-memory/src/code_zone.rs`, `crates/ns-memory/tests/own_stack.rs`
