---
title: "A call from machine code into a callee without machine code is a full exit"
kind: performance
areas: [jit, interpreter, memory]
priority: P2
status: open
opened: 2026-12-03
origin: "Decided with the user on 2026-12-03 as a topic of its own; the exit-budget rule (i) implemented once and reverted; Havlak's counts from the profile's findings, 2026-12-05."
related: [444]
---

### What is slow or unexplained

**A call from machine code into a callee without machine code as a transition,
Cog's arrangement** (decided with the user on 2026-12-03, a topic of its own).
Today such a call is a full exit: the stretch of compiled frames is materialized
(about seven frames per exit on `bench_signal`), the send is dispatched again by
the run loop, and each frame returns through the run loop, about 150 to 190 ns
more a call than running the caller interpreted.

### Measurement

It enables the exit-budget rule (i): a refusal at a call that the callee caused
spends no exit budget of the caller's. The user decided the rule; it was
implemented once and reverted, because without the transition it costs
`bench_signal` 17 to 20% (a caller no longer abandoned keeps exiting where
running interpreted would be faster), while it took Havlak from 147 abandoned
bodies an iteration to none; 74 are left since the profile's findings
(2026-12-05), each revived, `Som/Vector>>forEach:` entered interpreted 80,213
times. It is redone once the transition makes the exits cheap.

Related and open: the activation mirror rows (`currentActivation:`,
`activationNextHandler:`, `activationHandlerClass:`,
`activation:handlerActive:`, `exceptionCaught:at:`), each an exit today, would
run without one only if they read the activation stack from machine code;
`object:inheritsMixinOf:` could become a leaf independently of both.

### Proposal or hypotheses

The arrangement is Cog's: each compiled call keeps its return address in a word
of its activation frame, machine code runs on the activation stack, a frame is
materialized lazily when an observer needs it, and a code compaction remaps
those words. It changes `r[vm.machine.no-return-address-at-safepoint]`,
`r[vm.heap.no-native-frame-below-safepoint]`,
`r[vm.machine.entry-returns-to-its-caller]`,
`r[vm.machine.exited-frame-returns-through-loop]` and
`r[vm.machine.observers-after-exit]` (today every frame reads as interpreted
from the exit on; every observer -- the collector's pre-pass, the unwinder, the
debugger, the image writer, the handler search -- would map a frame's code and
program counter when it first looks), and
`r[vm.machine.compaction-remaps-every-holder]` gains the frame words. Prior art:
Cog's `interpretMethodFromMachineCode`
(`prior-art/opensmalltalk-vm/src/spur64.sista/cointerp.c:26737-26830`), which
gives the new interpreted frame the machine-code return address as its saved
instruction pointer, its return into a machine-code frame
(`maybeReturnToMachineCodeFrame`, `cointerp.c:5304-5328`) and the remap of
return addresses in stack frames at a compaction
(`updateStackZoneReferencesToCompiledCodePreCompaction`,
`cointerp.c:31665-31700`); HotSpot's c2i adapters (`gen_c2i_adapter`,
`prior-art/jdk/src/hotspot/cpu/x86/sharedRuntime_x86_64.cpp:867-1096`, which
moves the compiled caller's arguments into interpreter slots below its return
address and jumps to the interpreter entry); V8 Sparkplug's
`InterpreterEntryTrampoline`
(`prior-art/v8/src/builtins/x64/builtins-x64.cc:1147`), a call that is a call.
Each keeps the compiled caller's return address in a frame on the stack the
interpreter also runs on; ns-next keeps return addresses on the thread stack and
allows none at a safepoint, which is what makes its call into an interpreted
callee an exit.

Decided with the user on 2026-12-22
([execution.md](../design/execution.md), "Standing optimized frames",
decision 3): one stack of ns-next's own, growing downwards, holds the
frames and the return addresses of every tier, so that the caller's
frame stands at a call into a callee without machine code. A trial on
Windows comes first.

### Where

- `r[vm.machine.no-return-address-at-safepoint]`
- `r[vm.heap.no-native-frame-below-safepoint]`
- `r[vm.machine.entry-returns-to-its-caller]`
- `r[vm.machine.exited-frame-returns-through-loop]`
- `r[vm.machine.observers-after-exit]`
- `r[vm.machine.compaction-remaps-every-holder]`
- `prior-art/opensmalltalk-vm/src/spur64.sista/cointerp.c:26737-26830`
- `cointerp.c:5304-5328`
- `cointerp.c:31665-31700`
- `prior-art/jdk/src/hotspot/cpu/x86/sharedRuntime_x86_64.cpp:867-1096`
- `prior-art/v8/src/builtins/x64/builtins-x64.cc:1147`
