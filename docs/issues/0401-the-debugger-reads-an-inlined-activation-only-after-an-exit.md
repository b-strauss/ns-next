---
title: "The debugger reads an inlined activation only after an exit"
kind: enhancement
areas: [debugger, jit]
priority: P3
status: closed
opened: 2026-10-27
closed: 2026-12-30
resolution: "A debugger's stop leaves every frame below the topmost standing in its code, read through the copy's description; branch feature/standing-frames, pull request 31"
origin: "Road step 7c, the deoptimization contract, decided with the user 2026-10-27"
related: [188, 444]
---

### Motivation

From [execution.md](../design/execution.md), "The deoptimization contract",
"Observers": any other request for an inlined activation as an object runs after
an exit, which writes it as an activation, and its frame goes on in baseline
code -- the debugger, a stack trace, an activation mirror; every write to an
activation, a restart and a forced return likewise. No leaf reads an inlined
scope's activation: each is handed its operands' values.

### Proposal

Reading one through its metadata without leaving the code, as Strongtalk's
`vframe`s read (`prior-art/strongtalk/vm/prims/vframe_prims.cpp:67-214`), stays
open to the debugger.

### Where

- [execution.md](../design/execution.md), "The deoptimization contract",
  "Observers"
- `jit/materialize.rs`, `rebuild`, which writes an inlined scope's activation

### Resolution

A stop, a step, a breakpoint's decision and an evaluation rebuild the topmost
frame alone, by the exit that leads there. Every other frame stands in its code,
and work is done for it only when it is asked for. All of the debugger's
operations work on every frame.

- **A scope has a name without a header.** `RunningScope` (`heap/walk.rs`) is a
  physical frame and the scope's number in its copy. A cursor, the debugger's
  `StackFrame` and a step's `Holder` name a scope by it, and `stepping::rename`
  changes a step's names when the scope gets a frame of its own.
- **A read is answered from the code's description** (`heap/read_scopes.rs`,
  `Described` in `jit/materialize.rs`) and from what the frame's record keeps
  (`KeptOfScopes`, `heap/standing.rs`). Nothing is written into the frame. An
  inlined block's origin, home and depth come from the description too, without
  its closure.
- **A write sets the frame apart** (`held::set_apart`, `jit/held.rs`): an
  evaluation in it, a variable set, which is an evaluation, a value that must be
  an object though the code never made it, and a store of an object. The whole
  physical frame is taken, each block the code never made is made once, and each
  scope's registers go into an `Array` (`StoredRegisters::Apart`), from then on
  the only truth. The frame leaves its code at its callee's return and is
  rebuilt from there, on top.
- **An evaluation** opens its frame and those it reaches outward
  (`held::opened`, called by `evaluation::opened_for`), and no other.
- **The frame list** is read in pages (`StackTrace`'s `start` and `count`), and
  its length comes from the depth counter (`RunFrames::count`).
- **Whoever follows the pops meets each frame on top.** While a step, an
  evaluation or a method breakpoint does, machine code's non-local return hands
  over to the unwinder.
- **The rest of what rebuilt every frame is gone.** A suspension takes one frame
  at a time (`held::suspend`), and an install or a bulk forward keeps the guard
  and the level of an inlined scope that addresses its own slots in the record
  (`KeptOfScopes::guards`).

The rules `r[vm.machine.standing-frames]` and `r[vm.activation.registers-apart]`
say what holds.

**Counted frames.** Before, the first stop rebuilt every frame, and each stop
walked all of them. Now a stop with ten steps, one of them past a hundred
signals and one past an unwind, with five evaluations and a page of the frame
list, reads and rebuilds the same number of frames at 9,000 deep as at 20,
compared exactly, in optimized and in baseline code:

| Code | Frames read | Frames rebuilt |
|---|---|---|
| optimized, 20 and 9,000 deep | 6,355 | 12,625 |
| baseline, 20 and 9,000 deep | 21,764 | 12,624 |

They are the counts of the whole run, the program's own signals and unwinds
included. The last of 9,000 frames are walked to once a stop: 20 rounds of a
page, variables and an evaluation there set one frame apart, as one round does.
The home of a block that runs 9,000 frames below it is walked to once: each
further stop's variables read one frame and each further step out two or three,
as at 20 deep. A step into from a block that runs as its home's code asks three
frames for their sender, at 20 deep and at 9,000, and reads the home once for
all steps. No time was measured.

Tests:

- `a_stop_and_its_steps_read_no_more_frames_on_a_deep_stack`,
  `frames_far_below_are_walked_to_once_a_stop`,
  `the_home_of_a_block_far_below_is_walked_to_once`,
  `a_step_into_from_a_fallback_block_far_above_its_home_walks_to_no_other`,
  `a_forced_return_goes_on_in_the_machine_code_below`,
  `steps_stop_where_the_interpreter_stops` and
  `a_generated_program_debugged_at_every_depth_is_as_interpreted`
  (`tests/debugger.rs`), the last over generated programs with random commands
  in random frames;
- `a_scope_that_stands_is_read_as_the_interpreters`,
  `a_frame_set_apart_goes_on_from_there`,
  `a_block_a_debugger_made_shares_a_standing_frame_s_variables` and
  `an_inlined_scope_keeps_the_guard_of_its_own_slots` (`jit/leaving_tests.rs`),
  and the generated programs of `jit/opening_tests.rs`.

Built on the branch `feature/standing-frames`, pull request 31, from the commit
`0dc27d6e2` on. The mechanism is described in
[execution.md](../design/execution.md), "A stop leaves the frames standing".

Two things need no work of their own. The ids of a kept guard live as long as
the copy the frame stands in, which relied on them. And no step's name changes
where a loop's head takes frames into a copy: what a step waits for in a frame
it waits for in a patched body, which no copy holds, as a debug build checks at
each such switch.

A mirror on an activation, which can read one the same way, is [issue
188](0188-no-mirror-reaches-an-activation-or-a-thread.md).

### Rationale

- **In place** (the user, 2026-12-29). A debugger must be able to inspect every
  frame, and pay for a frame only when it is asked for. Of the options weighed
  no other leaves the frames alone at a stop and the program in optimized code
  after it.
- **Not by suspending the frames below the topmost.** Each stop would make a
  frame object, an `Array` and a table row for each scope, ten thousand of each
  at ten thousand frames, and all would go on interpreted though the user looked
  at one. A suspended frame's code could not be listed, and a step's stop in a
  factory, which reads the running sender, would be lost. It stays what a
  suspension does.
- **Not by moving the frames above to make room.** Everything that names a
  position would be rewritten: married words, caller words, held stretches,
  records, a step's names. It needs the room of every rebuilt frame at once,
  which the end of the stack does not have. Cog can move frames because its
  stack is made of pages
  (`prior-art/opensmalltalk-vm/src/spur64.cog/cointerp.c:29505`).
- **What others do.** HotSpot builds a compiled frame's locals from its scope
  description and lays deferred writes over them
  (`prior-art/jdk/src/hotspot/share/runtime/vframe_hp.cpp:50-79`), the frame
  told to leave when it is written (`prims/jvmtiImpl.cpp:564`). V8 computes an
  optimized frame off the stack
  (`prior-art/v8/src/deoptimizer/deoptimizer.cc:330-358`) and refuses to write a
  stack local of one. Strongtalk reads in place
  (`prior-art/strongtalk/vm/runtime/vframe.cpp:324`), and from a heap array once
  a frame leaves (`:831-935`), but writes interpreted frames alone (`:229`).
  None of them rebuilds a frame under a callee.
- **More than the proposal.** It asked for reading. Writing is built with it,
  since an evaluation needs both, and stops that rebuilt all frames for the one
  written would have kept the cost.
- **An array, not HotSpot's list of deferred writes.** A block that outlives the
  stop has to share the variable with its frame, and a list is searched
  linearly. With the array the only truth, a variable overwritten also lets go
  of what it held.
- **The whole physical frame, not one scope**, since two scopes may hold the
  same block the code never made, which must be one object.
