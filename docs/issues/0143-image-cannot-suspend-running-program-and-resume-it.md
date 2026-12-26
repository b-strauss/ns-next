---
title: "An image cannot suspend a running program and resume it"
kind: enhancement
areas: [image, interpreter]
priority: P2
status: open
opened: 2026-10-24
origin: "The decoder's refusal of continuable frames decided with the user on 2026-10-24; `image-format.md`, \"Planned: suspend and resume\"."
---

### Motivation

**Suspend and resume.** Needs a yield path out of `vm::run`, a re-entry that
continues a decoded frame, and an encoding for the side table of suspended
activations -- every `Continuation` variant (`NestedClass`, holding a
`NestedClassCreation`, `Unwind`, `VmErrorSignalled`, `Reexecute`,
`ReturnToSuspended`), the counting, the entered level -- and for
`depth_reserve`; suspending the whole stack into its frames exists
(`Heap::suspend_activations`). The decoder refuses every frame not marked
uncontinuable (decided with the user on 2026-10-24), so suspend and resume has
to lift that refusal, and verify everything a resumable frame carries before it
does: the program counter against the body, the entered level against its
application; `home` against `kind` is checked already. A top-level frame names
no code and so cannot be resumed (`Heap::resume_activation` takes the body from
the frame); the runtime never pushes one today, but a REPL's top-level
activation would. [image-format.md](../design/image-format.md), "Suspend and
resume".

From [image-format.md](../design/image-format.md), "Suspend and resume":

An image cannot be taken mid-execution, and the obstacle is control flow rather
than format. A reified frame is fully encoded, every running activation is an
entry on the explicit activation stack ([execution.md](../design/execution.md),
"Activations"), and nothing a running computation does holds a Rust frame: the
activation stack is its only copy, since sends do not recurse through the Rust
call stack ([execution.md](../design/execution.md), "The trampoline") and
nothing re-enters the run loop from Rust
([execution.md](../design/execution.md), "No re-entry from Rust"). What is
missing is a yield path out of `vm::run`, a re-entry point that would continue a
decoded frame at its `program_counter`, and an encoding for what each
activation's `Continuation` carries in Rust: a nested class's
`NestedClassCreation`, the unwind an `ensure:` block's return carries on
(`Unwind`, holding a `PendingUnwind`: its target frame and whether it returns a
value, restarts or terminates), the end of the run a VM error's `signal` returns
into (`VmErrorSignalled`) and the instruction a future's forcing runs again
(`Reexecute`) -- and, once the debugger evaluates expressions, the return of an
expression it evaluates into its stop, named here for completeness: no image is
written while an evaluation runs, so it is never encoded
([debugger.md](../design/debugger.md), "Evaluation"). An image records none of
them today, and a suspended activation without its continuation would resume
without the rest of the class creation, the unwind or the instruction it belongs
to. The depth limit's reserve (`Mutator.depth_reserve`), a frame held while an
error near the limit is signalled, would have to travel with the stack as well
([execution.md](../design/execution.md), "The depth limit"). A frame object has
ten fields whatever its code, and a suspended activation's registers lie in an
`Array` its row of the side table names
([object-model.md](../design/object-model.md), "The object layout"); a frame's
record has a word for every register of its body wherever they lie
(`Heap::frame_record`), and the decoder fills them into fields of the frame
object itself, where a resume, which reads the row's `Array`, does not look.
Suspending the whole stack into its frames exists (`Heap::suspend_activations`,
[execution.md](../design/execution.md), "Suspending and resuming"), which is the
same operation a debugger performs on the frames it touches — and the same
operation upstream performs, since Cog flushes its stack zone to contexts
(`divorceAllFrames`) before taking a snapshot — but what a suspended frame
cannot hold lives in the heap's side table of suspensions, and an image carries
nothing of it. An activation's `program_counter` being stored only at sends,
`MakeClosure`, `NonLocalReturn` and as the run loop leaves for a safepoint is
*not* an obstacle: a suspension happens only at a safepoint, where it is
current.

**Every frame an image carries has returned, and the decoder holds it to that**
(decided with the user on 2026-10-24; [execution.md](../design/execution.md),
"JIT tiers"). The runtime resumes a frame only while it is suspended, which its
married word records and the decoder never writes, so a decoded frame is never
married or resumed, and a `^` into a decoded home is `cannotReturn` whatever its
record says (`r[semantics.block.cannot-return]`; `tests/image.rs`,
`a_return_into_a_decoded_home_is_cannot_return`). An image is written only when
no activation runs -- no run outlives its suspended frames, and the encoder
debug-asserts that no frame it writes is suspended -- so every frame in one
belongs to an activation that has returned and is marked uncontinuable; a frame
that is not can only come from a crafted image. The decoder refuses one
(`r[image.verify.frames]`, `DecodeError::ContinuableFrame`) in both passes, the
sizing pass before it allocates any placeholder, so every frame a load builds is
marked uncontinuable. `verify_graph` holds a frame's `home` to its `kind`
(`DecodeError::FrameHomeMismatch`: a home exactly for a closure's activation),
since a decoded home is consulted as a return target. Suspend and resume is what
writes a continuable frame, so it has to lift that refusal, and before it does,
verify everything a resumable frame carries -- the program counter against the
body, the entered level against its application -- and encode the side table's
rows.

### Where

- [image-format.md](../design/image-format.md), "Suspend and resume"
- `vm::run`
- `Heap::suspend_activations`
- `Heap::resume_activation`
