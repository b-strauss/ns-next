---
title: "The search for an exception's handler runs in full at every signal"
kind: performance
areas: [jit, library]
priority: P2
status: open
opened: 2027-01-01
origin: "Reading and counting for two design questions on exceptions, 2027-01-01, branch feature/standing-frames; filed on the user's word, for after that branch"
related: [17, 49, 468]
---

### What is slow or unexplained

Every signal searches for its handler at run time, step by step, in the kernel's
own methods and the builtin operations they call, even where the `on:do:`, the
code that signals and the handler lie in one optimized method:

```
number:: [self parse: text] on: ParseError do: [:error | error return: 0].
```

HotSpot makes such a throw a jump where thrower and handler are compiled
together, with a class test if more than one handler can match
(`opto/doCall.cpp`, `Parse::catch_inline_exceptions`). ns-next cannot be faster
than Java at exceptions while it searches (issue 468).

Where the signal comes from a method that is not inlined, a search at run time
is needed, and there too it costs more than it must: it asks for one frame after
another, each through a call of its own from machine code, and the next signal
at the same place starts again. HotSpot and V8 look a frame's handler up in a
table kept with its code, in one call of the runtime, and HotSpot keeps the
answer for the next throw (`opto/runtime.cpp`, `handle_exception_C_helper`; V8's
`execution/isolate.cc`, `Isolate::UnwindAndFindHandler`).

### Measurement

Instructions of one handled signal, by single-stepping, x64, a release build of
`4e2d79335` with the unwind's target popped in place instead of rebuilt, a
prototype of what the branch builds next; no timing. The handler block ends with
its value, and the protected block is `Error new signal. 0`:

| Part | Instructions | Share |
|---|---|---|
| Rust functions called from machine code, most of them rows that read frames | 20,209 | 70 % |
| The unwind and the way back into machine code | 4,714 | 16 % |
| Generated machine code | 4,101 | 14 % |
| One signal | 28,742 | |

The parts overlap by 282. With `error return:` in the handler the whole is
35,508. Java's own count was not taken.

### Proposal or hypotheses

Two ways, designed together, since the second takes what the first leaves
(decided with the user 2027-01-01).

**1. Decided while compiling.** Where the optimizer has inlined `on:do:`, the
protected block and `signal` into one copy, it knows the handlers between them
in their order, and the exception's class where it is made there. Then:

- the search becomes the class tests of those handlers, and none where the class
  is known;
- the handler block is inlined where the signal stands, and `return:` or its end
  becomes a jump behind the `on:do:`, with the `ensure:` and `ifCurtailed:`
  blocks between inlined on the way;
- `resume:` becomes the value of `signal`;
- the exception, and the object of `signal`'s frame, are not made where nothing
  keeps them (issue 49).

A search that leaves the copy, past its outermost handler or from a callee that
is not inlined, goes on by the second way.

**2. Found by a table at run time.** The compiler keeps, for each place of a
call, which handlers and unwind blocks stand there, in their order. One call
from machine code, or a stub, walks the standing frames by their return
addresses, reads the tables and answers the handler, without an object or a
record for a frame it only passes. What it found may be kept for the signal's
place and the exception's class, as far as the frames between are the same; what
makes such an answer stale is part of the design. A search costs the frames it
passes, and n handlers at n levels must not become quadratic.

Rust keeps what is rare: a debugger attached, code that was given up, the depth
limit.

**One builtin operation for the search** is the likely form of both, and is
decided with them, not before (with the user 2027-01-01). `invokeNextHandler`
loops in Newspeak over `activationNextHandler:`, `activationHandlerClass:` and
`object:inheritsMixinOf:`, and walks the same range again to collect the
handlers it passed. One operation that answers the handler and those passed
would be the one call of the second way, and for the first a meaning the
optimizer can fold, where it would have to see through a loop. What runs the
program's code stays Newspeak: the handler block, `defaultAction`, the unwind
blocks, and `return:`, `resume:`, `retry` and `pass`. No step stops in the
search, and the two operations that exception breakpoints hang on stay.

The design begins with a count: how the 70 % divide into reading the stack and
into crossing from machine code to Rust and back, with one handler and with many
nested ones. The first speaks for the tables, the second for the one operation.

The search is Newspeak since 2026-09-25, because the specification calls
exceptions a library issue (§8.6), because Newspeak methods can be optimized,
and because mirrors and the debugger share its foundation (core-library.md,
"Exceptions"). The second reason does not hold for a search over the stack:
generated code is 14 % of a signal, and optimizing it leaves the rest.

What a design has to answer for both: how the kernel's methods of the search are
understood by the optimizer, as builtin operations it folds or as a search it
knows, without a second definition of what a handler is; a handler disabled
while it runs, `pass`, `retry`, a signal within a handler or an `ensure:` block,
an overridden `signal` or `defaultAction` (what a handler catches no program
changes: the exception's class chain alone decides, `isHandledAt:`); a
debugger's exception breakpoints and steps; what a frame shows when a debugger
stops in the handler; and how much code the handlers of a deep nest may add,
which must stay linear in them.

It rests on handlers, unwind blocks and `signal` being inlined, which the plan
for standing optimized frames builds in its Tasks 32 and 34 (issue 444).

### Where

- `crates/ns-runtime/core-library/Kernel.ns`, `Exception>>signal`,
  `invokeNextHandler` and the methods they send
- `crates/ns-runtime/src/jit/optimizing/plan.rs` and `build.rs`
- `crates/ns-runtime/src/builtins/activation.rs`, the rows that read frames
- [execution.md](../design/execution.md), "Inlining"
