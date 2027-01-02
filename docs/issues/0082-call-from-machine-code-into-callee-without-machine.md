---
title: "A call from machine code into a callee without machine code is a full exit"
kind: performance
areas: [jit, interpreter, memory]
priority: P2
status: closed
opened: 2026-12-03
closed: 2026-12-29
resolution: "The interpreter runs such a callee above its caller's standing frame, and the call spends none of the caller's exit budget; branch feature/standing-frames, pull request #31"
origin: "Decided with the user on 2026-12-03 as a topic of its own; the exit-budget rule (i) implemented once and reverted; Havlak's counts from the profile's findings, 2026-12-05."
related: [86, 444]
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

### Resolution

A call from machine code into a method, a block, a factory, an initializer or a
future's computation without machine code is no exit any more
(`r[vm.machine.interpreted-callee]`; [execution.md](../design/execution.md),
"The interpreter runs above standing frames", "A callee without machine code").
The call goes where it went before, to the refusing stub, the miss stub or a
closure stub, or through the initializer or the forcing leaf, and the refusal
says that the callee has no machine code (`REFUSED_WITHOUT_MACHINE_CODE` in
`crates/ns-runtime/src/jit/stubs.rs`). `interpreted_calls::call`
(`crates/ns-runtime/src/jit/interpreted_calls.rs`), asked by the exit stub's
leaf, then makes the interpreter's decision of the send and pushes the callee
where the call placed its arguments. The caller's whole stretch of frames
stands. The exit is `ExitKind::CallInterpreted`: the one run loop goes on in the
callee, and its return enters the caller's code where the call returns to.

The exit-budget rule is built with it. A refusal the callee caused, whatever
keeps it from machine code, spends nothing of the caller's budget, for the calls
that stay full exits too (`JitState::refused_for_an_uncompiled_callee`). Those
are: a call at the depth limit or without room on the stack, and a message not
understood that may need the reserve; a send without a call site; a send that
pushes no activation or not one alone; and every call during a step, an
evaluation or with a method breakpoint set.

Six runs of each program in one process with `--jit-statistics`, release
builds of `9a8cac257` and of the change, on Windows x64. Counts, no times:

| | `bench_signal` before | after | Havlak before | after |
|---|---|---|---|---|
| baseline exits | 5,761 | 1,805 | 25,587 | 3,306 |
| interpreted calls | -- | 148,730 | -- | 87,293 |
| bodies compiled | 95 | 43 | 497 | 187 |
| bodies optimized | 0 | 7 | 84 | 63 |
| switches at a loop | 665 | 254 | 3,834 | 5 |

One run traced (`--trace=compile`, `--trace=profile`):

| | `bench_signal` before | after | Havlak before | after |
|---|---|---|---|---|
| bodies abandoned | 38 | 14 | 116 | 5 |
| entries of abandoned bodies | 301,137 | 34,090 | 380,477 | 12,936 |

What is still abandoned leaves machine code by its own instructions: in
`bench_signal` the kernel's `Exception` methods that send the activation mirror
rows, in Havlak the creation of a nested class in `IdentityDictionary`.

Pinned by `crates/ns-runtime/src/jit/interpreted_call_tests.rs`, among its tests
`an_uncompiled_callee_leaves_its_caller_standing`,
`every_way_of_calling_an_interpreted_body_leaves_its_caller_standing`,
`machine_code_and_interpreter_alternate_to_the_depth_limit` and
`what_goes_through_the_stretches_takes_a_step_a_frame`, and by the stress mode
`NS_NEXT_STRESS_INTERPRET_CALLEES`, which has every call of optimized code go
this way. Not timed when it was closed.

Open: the activation mirror rows' exits, which [issue
86](0086-several-sends-still-leave-machine-code-after-profile.md) keeps.

### Rationale

The user decided on 2026-12-03 that such a call becomes a transition, Cog's
arrangement, and that a refusal the callee caused spends no budget of the
caller's. The rule alone had cost `bench_signal` 17 to 20%, since a caller that
is no longer abandoned kept paying for full exits, so the two were built
together. The user decided on 2026-12-22 that one stack holds the frames and the
return addresses of every tier. With it a caller's frame lies where the
interpreter's frame above it needs it, and nothing has to be moved, which is why
the proposal's separate words for return addresses in the activation frames were
not built.

The callee is run by the one run loop, after machine code has returned to it,
and not by a second one inside a leaf: machine code and interpreter may
alternate to the depth limit, which would nest a native frame for each turn and
would leave native frames below a safepoint. HotSpot's adapters and V8's
trampoline jump into an interpreter that is generated code on the same stack;
ns-next's is a Rust function, as Cog's is a C function, and Cog too leaves
machine code for its one interpreter there.

The leaf decides the send again, by the interpreter's own dispatch, instead of
taking the callee from the stub: a stub knows that the call is refused, not why,
and a second way to decide a send could disagree with the first. The caches make
that decision a hit.
