---
title: "A loop past a send no cache records never reaches optimized code in the frame that runs it"
kind: performance
areas: [jit]
priority: P2
status: closed
opened: 2026-12-27
closed: 2026-12-28
resolution: "A switch refused for want of a poll is recorded as feedback, and the copy that replaces the refusing one lays the way to the loop out; branch feature/standing-frames, pull request #31"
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

### Resolution

The issue's second proposal, as one case of what every refusal at a loop's head
now does (`r[vm.machine.refusal-is-feedback]`;
[execution.md](../design/execution.md), "A refused switch leads to a copy that
takes the frame"). Where a frame's own copy has no poll at the head the frame
stands at, `note_refused_switch` in `crates/ns-runtime/src/jit/mod.rs` records
the head as reached (`arrivals::RefusedAt::NoPoll`, in `JitSlot::arrivals`, by
the copy's key) and arms the body's budget at four times the copy's wait. The
run-out asks for a compile in the copy's place (`request_replacement`). Before
it builds, `build::run_to_reached_loops` takes the traps that keep the graph
from a jump back to the reached head, and from which one can be reached, for
sites that trapped, so that the sends there are sent and the loop past them is
laid out with its poll. No other site is touched. `replace_copy` installs the
new copy in the old one's place without raising the version, a frame that stands
in the old one going on there. A head whose new copy still has no poll there
asks for no other compile (`ArrivalRecords::settle`).

The program above, by `ns-next run --trace=osr,optimize` with debug builds:
before, one compile of `count:` and ten refusals with `reason=no-poll`, the loop
in baseline code to its end; after, one refusal, one replacing compile and one
entry into the copy, whose code grew from 435 to 1316 bytes. The answer is the
same. Not timed.

Pinned by `a_loop_reached_past_a_site_no_cache_saw_run_gets_its_poll` in
`crates/ns-runtime/tests/refused_switch.rs` and by
`a_head_no_compile_helps_asks_no_more` in
`crates/ns-runtime/src/jit/arrivals.rs`. A site no cache records still reads as
one that never ran in every other compile: a caller that inlines the body traps
there, which its own trap then tells it.

### Rationale

The user decided on 2026-12-28 that a refused switch is feedback, recorded with
the copy that refused, and that a head reached without a poll belongs to the
same record. The frame at the loop is the evidence: it stands past the send, so
the code before the loop ran, whatever kept the caches from recording it. That
holds for every cause of a missing poll, not for a send answered by a
`doesNotUnderstand` slot alone, and needs no word in the caches and no store on
a send's path.

The first proposal, a site that records that it ran though no cache holds its
resolution, would have helped the first compile too and saved the second one. It
was not built: it writes at the sends no cache records alone, and leaves every
other loop without a poll where it was. Raising the copy's version instead, as a
trap does, was rejected, since the copy did nothing wrong and a version more
brings it closer to the one that speculates nothing.
