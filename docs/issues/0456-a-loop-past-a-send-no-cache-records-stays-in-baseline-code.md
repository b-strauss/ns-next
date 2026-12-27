---
title: "A loop past a send no cache records never reaches optimized code in the frame that runs it"
kind: performance
areas: [jit]
priority: P2
status: open
opened: 2026-12-27
origin: "Review of the inlining corpus's draw, 2026-12-27, branch feature/standing-frames; older than the branch, filed on the user's word of that day"
related: [74]
---

### What is slow or unexplained

A method called once runs a send that no inline cache records and then a hot
loop. The site reads as never run, though it ran, so the optimizing compiler
lays out a trap for it and builds nothing past it: the copy holds no poll at the
loop's head. The frame in the loop asks to switch into the copy at every
run-out of its budget and is refused every time, `reason=no-poll`, which
`refusal_lasts` counts among the refusals that last. The frame is past the send
and never meets the trap, so the site's trapped bit is never set, no compile
sees the site otherwise, and the loop runs in baseline code to its end. The
program's result is right.

A send no cache records is, for example, one that a slot named
`doesNotUnderstand` answers:

```newspeak
class Refused = () (
  class Base = (
    |
      doesNotUnderstand ::= nil.
    |
  ) ()

  class Counter = Base () (
    public count: limit = (
      |
        sum ::= 0.
      |
      super zork.
      [sum < limit] whileTrue: [ sum:: sum + 1. ].
      ^sum.
    )
  )

  public main: platform args: arguments = (
    platform transcript show: (Counter new count: 200000) printString.
  )
)
```

### Measurement

Not timed. `ns-next run --trace=osr,optimize,deoptimize` over the program,
with a release build of the branch of 2026-12-26 and with a debug build of
2026-12-14, from before it, answers alike: `count:` is optimized once, and
every later line of it is an `osr-optimized-refused at=4 reason=no-poll`
followed by an `osr-entered at=4`, the baseline code again. Without the line
`super zork.`, and with `self hash.` in its place, the frame switches in at
the first try, `osr-optimized-entered`.

### Proposal or hypotheses

Two places could end it, neither tried:

- the site records that it ran, though no cache holds its resolution, so that
  the first copy sends there instead of trapping;
- a switch refused for want of a poll at a loop the frame stands in says that
  the code before the loop did run: the refusal tells the next compile, which
  takes no site before the loop for one that never ran.

The first keeps the cause at the site and helps every copy, not only one a
frame wants to switch into.

### Where

`refusal_lasts` and `switch_refusal` in `crates/ns-runtime/src/jit/mod.rs`;
the guards of a site that never ran in `crates/ns-runtime/src/jit/optimizing/`;
[execution.md](../design/execution.md), "On-stack replacement into optimized
code", "Guards and traps".
