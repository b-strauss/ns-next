# Running out of memory as an error a program can handle

A program that exhausts the object space, or asks for an object the
space has no room for, would get a Newspeak error it can handle, as it
gets one at the depth limit, instead of the process ending. It serves
robustness: every bound of the runtime answers in the language.

## What it would bring

A long-running program -- a server, an IDE, a notebook -- survives its
own mistakes when they are errors: a handler drops a cache, abandons
one request, tells the user. Today a runaway allocation or a single
oversized request ends the process, with whatever it held unsaved, and
an `ensure:` block does not run. With an error signalled while some
memory is still left, the unwinder runs, `ensure:` blocks release what
they guard, and the program decides. The known case where a length a
probe accepted still finds no room, and aborts where an `ArgumentError`
was meant (`docs/issues/0288-large-array-bytearray-or-weakarray-that-fits-old.md`),
would end in the error it intended.

Nothing to measure; the gain is that the process lives.

## What it would cost the running system

The reason for today's rule is cost: allocation is infallible, "so that
allocation stays infallible and no hot path carries a `Result`"
(`docs/issues/0289-running-out-of-memory-aborts-the-process.md`).
Keeping the hot path as it is means the error cannot come from the
allocation itself. It can come from the cold side: the inline bump
already compares against a limit below the scavenge threshold and
leaves for `allocate_block` when it fails
(`docs/design/memory.md`, "Inline allocation"), and collections are
requested at growth limits. An exhaustion test where a full collection
ends -- the live set after compaction is within a reserve of the
space's end -- costs one comparison per full collection and nothing
per allocation. The price is a reserve of memory kept back so that
signalling, unwinding and the handler have room, as the depth limit
keeps a reserve of frames; and an allocation between two safepoints
that would pass the reservation's end still has to abort, unless every
large request is probed first, as array creation is.

## Where ns-next stands

- "Running out of memory aborts the process; there is no Newspeak-level
  out-of-memory error": a commit the operating system refuses, or the
  reservation used up (64 GiB on a 64-bit target), ends in
  `std::alloc::handle_alloc_error` (`heap.rs`, `out_of_memory`,
  `crates/ns-runtime/src/heap.rs:2664`). "An error a program can
  handle, signalled before the space is exhausted, is not designed"
  (`docs/issues/0289-running-out-of-memory-aborts-the-process.md`).
- A size the program chose is probed before allocation --
  `Heap::array_fits`, `byte_array_fits`, `weak_array_fits` -- and
  answers an `ArgumentError`; the probe compares against the old
  space's size, not its free room.
- The depth limit is the model of a bound that signals: an ordinary
  Newspeak error, a reserve of frames held by a frame so that the
  signalling itself has room (`r[runtime.depth-limit]`,
  `r[vm.activation.depth-reserve-held-by-frame]`).
- The side tables beside the space have growth limits that request a
  full collection (`docs/design/memory.md`, "The trigger and the growth
  policy"); the Rust side's own `Vec`s abort as any Rust program's do.

## What other systems do

Bracha's contract requires it of every bound: "Out of memory, stack
depth, nesting depth and handle limits must each raise a defined
exception or end the VM in a defined way, never corrupt state", after
its triage "found silent corruption at three such limits"
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:353-358`).
Its natives fail with a reason, `#exhausted:` naming the resource,
through the one failure class
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:14-65`).
In Eurasia the frame limit ends the run with a VM error, which its
comment says is to become the failure `#exhausted: #stack`
(`prior-art/eurasia/crates/eurasia-core/src/interpreter.rs:43-45`).
ns-next's abort is a defined end in the contract's sense; the
exception is the stronger of the two answers it allows.

## How ns-next could build it

1. A reserve: the last part of the object space's usable extent, and
   of what the operating system will commit, set aside.
2. The test at the end of a full collection the growth policy ran
   because the space was short: if the survivors reach into the
   reserve, the run loop -- at that safepoint -- signals a kernel
   `Error` of a class of its own, through the path every VM error
   takes.
3. While the error is signalled and handled the reserve is usable; it
   is re-armed when a later full collection ends below it. Exhausting
   the reserve itself aborts as today.
4. The probes compare against free room after a collection would run,
   closing the open item above.
5. A refused commit by the operating system: `ensure_committed`
   answers its failure to the cold path that asked, which requests the
   same signal when a safepoint is reachable and aborts when not.
6. The book: a rule beside `r[runtime.depth-limit]`; the invariant
   that allocation between safepoints never fails stays, stated with
   its bound. Goldens: a program that allocates until the error and
   recovers, an `ensure:` block that runs on the way, under the
   stress modes `COLLECT_HEAP` and `COLLECT_NURSERY`; a test-only small
   reservation makes them fast.

Machine code's inline allocation is untouched: it bumps to a limit and
leaves for the cold path, which is where the decision lives. An image
is untouched.

## Open questions

- Reopen the decision that running out of memory aborts?
- How large is the reserve, and is it a fraction of the space or a
  fixed size?
- Does a host get to set a limit below the machine's memory -- a
  maximum heap option -- which makes the error reachable long before
  the operating system refuses?
- Is the error resumable, or only handled by unwinding?
