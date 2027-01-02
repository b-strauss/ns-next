---
title: "An `IntegerBinary` with a mixed operation answers no known kind"
kind: performance
areas: [jit]
priority: P3
status: open
opened: 2026-11-09
origin: "`Float` in machine code, 2026-11-09, none a wrong answer"
related: [46, 47, 53, 417, 427, 444]
---

### What is slow or unexplained

An `Integer` arm whose row also takes a `Float` argument may answer a `Float`,
so a later node tests its tag again where it tested none before.

### Measurement

Measured level, Sieve +3.8% at forty iterations, not separated and without a
verdict ([execution.md](../design/execution.md), "What floats in machine code
moved").

### Proposal or hypotheses

A kind that says "a `SmallInteger` on the fast path's way" would remove the
test, and the mixed operation can only decline where the right operand is known
to be a `SmallInteger`, so it could be left out there.

Taken into road step 9's stage 5 with the user on 2026-12-07
([execution.md](../design/execution.md), "The optimizing JIT", "Numbers"):
the `mixed` `IntegerBinary` keeps its two ways apart up to their merge, the
fast way's value a known `SmallInteger`, the mixed way's a `Float64`.

Corrected on 2026-12-08, when stage 5's plan came to build it
(branch feature/numbers-unboxed): the cause is not the mixed operation
but the merge. Wherever a fast path meets its taken fallback, or a
type-case's arms meet, a phi joins a value of known kind with one of
unknown kind, and every node after the merge tests again what one way
knew -- and when the fallback is a send, every live register the fast
way had bound comes back from its frame word of unknown kind, so loop
counters, indices and flags lose theirs too. Keeping the mixed node's
two ways apart only up to the instruction after the send removes no
test: every later node reads the phi. The shapes, all one cause:

- an `IntegerBinary` instruction whose fallback has run (the optimized
  lowering lowers every ordinary `+ - * // < > <= >= =` as one);
- the mixed `IntegerBinary` node, made at a cascade's message, an
  eventual send, a `super` send and every arithmetic send under the
  reference lowering;
- the merge of a cached send's type-case arms, where the receiver's
  class is not kept as a kind at all;
- the non-Boolean third way of a conditional, and `and:` and `or:`;
- a loop-carried value, which only splitting the loop or a trap
  recovers.

The Sieve number above does not come from the mixed node: Sieve and the
`to:do:` it inlines contain only the instruction form, so its +3.8%
stays unexplained by this issue. Real code that meets the merge:
`index * 3.0` in CD (`CD.ns:533`, `:537`), a `SmallInteger` times a
`Float` whose fallback is taken, its `Float` result boxed at the merge;
Json's `current = ...` with `current` `nil` at the end of the input
(`Json.ns:118-128`, `:292`); the kernel's shared `Number` methods
(`max:`, `min:`, `between:and:`, `to:do:` with a `Float` limit,
`raisedTo:` overflowing into a `LargeInteger`); geometry mixing integer
indices with float coordinates; parsers comparing a possibly-`nil`
character.

Decided with the user on 2026-12-08: the cause is solved generally, by
splitting -- the builder builds the steps after such a merge once per
way in, each from its own bindings, as two shapes over the same steps,
up to the next frame node, an outside merge, a loop head or a fixed
budget, and only where a way knows something a later node tests -- as
a stage of its own after stage 5, which takes this issue and [issue
53](0053-a-fast-paths-merge-writes-back-and-reloads.md), whose
write-backs and reloads are the same merge's. Prior art: Self-90's
extended splitting under a cost limit; Strongtalk's merge splitting of
Booleans (`nodeBuilder.cpp:891`; its general splitter disabled,
`split.cpp:25`); C2's `split_if` and `split_thru_phi`, never at a loop
head; Turboshaft's copy of merge blocks of at most 13 operations and 8
predecessors (`branch-elimination-reducer.h:356-422`); Graal's
dominance-based duplication simulation, benefit times probability
against a growth budget. A budget weighted by how often each way runs
needs a count per way, which [issue
47](0047-polymorphic-and-megamorphic-sites-count-no-receiver-frequencies.md)
does not plan yet; a fixed budget does without it.

Widened with the user on 2026-12-08: the same planning takes a second
shape of the cause, the loss at a frame node. After every send the graph
does not inline, the builder reads every register back from its frame
word as a new value of unknown kind (`State::unbind_all`), because the
send may write the register -- by reference from a block, in its
argument window, through the debugger. For a register no send and no
block can write, that is a loss without a reason: the frame word is
already a slot the collector traces and rewrites, so after the send it
holds the same value, moved at most. Stage 5's repair (execution.md,
"Numbers", decision 5) proves exactly that for a raw `Float64`
(`represent::keeps`); widened to tagged values, the graph keeps one SSA
value with its kind and facts across the send and only reloads its word.
It keeps no handle across the node, needs no stack map and changes
neither the collector nor the debugger -- a frame the debugger writes
goes on interpreted (`r[vm.machine.written-frame-goes-on-interpreted]`),
and a bulk forward's effect on a value's class and identity is the
question to settle; a fact read from the heap, a field's value, stays
invalid past the send. It would let kinds survive sends, take part of
[issue 53](0053-a-fast-paths-merge-writes-back-and-reloads.md)'s
write-backs away and let a loop with a send hoist what the send cannot
touch. The splitting stage designs both shapes together: splitting
recovers what a merge loses, the widened repair what a frame node loses.

The splitting stage decides with it, as a design question of its own and
judged by the finished system alone -- the observable semantics and the
performance, never which is simpler (with the user on 2026-12-08): the
frame-bound graph with the widened repair, against a graph whose values
live freely across a send in spill slots described by a map at each
interrupt point, as C2's, Graal's, TurboFan's and Maglev's do. What is
known so far:

- **Across a send** both cost the same under the convention machine code
  has today, which keeps no value in a callee-saved register: a store
  before the send and a load after it, into a frame word or a spill slot,
  and with the widened repair the value keeps its kind and facts in both.
  The semantics bound both alike: a register a block may write by
  reference stays in its frame word in either.
- **Write-backs** are where they differ. The graph writes every dirty
  binding back before every interrupt point, a dead one included
  (execution.md, "The optimizing tier's foundation", "no store is left
  out"; `r[vm.machine.optimized-frame-is-interpreters]`), so that the
  frame is the interpreter's word for word: a store left out would leave
  the register's old object in its word, alive to the collector where
  the interpreter's frame lets a `WeakArray` see it gone, and the
  debugger would read that old value. A graph with spill slots stores
  only what lives past the send. The same saving is open to the
  frame-bound graph: an interrupt point's metadata naming the registers
  dead there, the collector's pre-pass dropping them as it drops what the
  leftover analysis taints, and the exit describing a dead register's
  value for the debugger as it describes a value in a machine register
  -- to be weighed against what a debugger promises to show of a local
  the code no longer reads.
- **Observation** favours the frame-bound graph: its exit reconstructs
  little, where a graph of spill slots rebuilds every frame from its
  description at each exit, which programs that unwind or reify often,
  and a running debugger, pay for.
- **A place to spill** is where they differ for tagged values. In the
  frame-bound graph a tagged value can be spilled only to the frame word
  of a register it is bound to, the one place the collector traces and
  rewrites without a map; the raw area holds raw `Float64`s only, which
  the collector never reads. A value bound to no register has nowhere to
  go: stage 5's final review found the allocator aborting when more
  taggings (`Node::FloatToTagged`), bound to none, were live at once than
  there are general registers (nine float accumulators answered as an
  array), fixed on the branch before its merge: such a value waits in a
  raw slot of its own (`Move::StoreWordRaw`, `Move::LoadWordRaw`), which
  holds it only between two interrupt points, since the collector never
  reads the raw area. A frame-bound graph could spill across an
  interrupt point too without a map: traced spill slots, tagged frame
  words above the interpreter's registers, which the collector traces as
  it traces the registers and an exit leaves behind as dead. A graph
  with stack maps
  spills any tagged value to a slot of its own the map describes. Neither
  may recompute a tagging in place of a spill: a new box is another
  allocation, one a turn in a loop, which is what the cached word of a
  `Float64` is kept to avoid (execution.md, "Numbers", decision 8).
- **Callee-saved registers** in machine code's convention would let a
  value live across a send in a register with no store and no load, in
  either graph; whether they pay -- a callee saves what it uses, an exit
  must find each saved value -- is measured as a question of its own.

The prior art to read for it: C2's `JVMState` and oop maps
(`prior-art/jdk/src/hotspot/share/opto/`), V8's safepoint tables and
deoptimization data (`prior-art/v8/src/codegen/safepoint-table.h`,
`prior-art/v8/src/deoptimizer/`), and Strongtalk's and Cog's stack slots
(execution.md, "The optimizing tier's foundation").

Answered with the user on 2026-12-22
([execution.md](../design/execution.md), "Standing optimized frames",
decision 2): the graph's values live in free slots, and a description at
each call says where each one is. The splitting stage comes after the
step that builds them.

### Where

`IntegerBinary`'s `mixed` operation; `build.rs`'s `merge`, `edge_state`,
`shapes_of` and `Laying::expressed`; `graph.rs`'s `find_phi_kinds`;
[execution.md](../design/execution.md), "Floats in machine code", "What
floats in machine code moved".
