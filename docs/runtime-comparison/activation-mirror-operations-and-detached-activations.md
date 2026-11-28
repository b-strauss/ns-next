# The activation mirror's operations, and what an activation is after its run

The planned `ActivationMirror` would be designed against a complete
inventory of the operations Bracha's protocol gives an activation, each
with its right and its failure, and with a decided answer to what a
mirror refers to once the run that owned its frame has ended. It serves
specification conformance -- reaching an activation is a gap of the
book, `r[semantics.gap.reflection.activation]` -- and liveness and
tooling: a debugger written in Newspeak, and a failed computation that
stays inspectable.

## What it would bring

- **The gap closed against a list.** Bracha §8.2 lets a program reach
  the current activation and its properties, its continuation among
  them. The debugger's API in Rust already does most of what such a
  mirror needs; a list of the protocol's operations says which the
  mirror offers, which it refuses and why, before the mirror is
  written.
- **A broken computation that survives its turn.** An exception nothing
  handled, in a program with an event loop, ends its turn. If something
  holds an activation of that turn -- an inspector the program opened,
  a logged error object -- the frames can stay as a record that is read,
  stepped and resumed later, instead of being gone. A frame nothing
  holds dies as cheaply as now.
- **A defined answer for a stale mirror.** Every read or write through
  a mirror on an activation that has returned fails the same way.

No measurement applies; this is a capability.

## What it would cost the running system

Nothing for a program that reaches no activation: frames stay words on
the activation stack and are reified only on demand
(`Heap::reify`; `docs/design/execution.md`, "Activations"). A reached
activation is a frame object -- its registers, its header, the object's
two header words -- which the collector traces while a mirror holds it.
Detaching the frames of an ended run costs one reification per frame
that something still references, at the end of that run, and nothing
when nothing references any. A write through a mirror sends the frame
on interpreted (`r[vm.machine.written-frame-goes-on-interpreted]`), so
a debugged computation loses its machine code for the frames written.
No cost to an image beyond the frame records it can already hold.

## Where ns-next stands

- No mirror reaches an activation
  (`r[semantics.gap.reflection.activation]`); `ActivationMirror` is
  stage 6 of the debugger (`docs/design/debugger.md`, "Planned: the
  order of building it").
- The debugging API has the operations in Rust: a stop's frames, each
  frame's receiver, method, position and named variables
  (`debugger/`), setting a variable (`Command::SetVariable`, refused
  where a block may hold a copy), restarting a frame and forcing a
  return through the one unwinder (`debugger/unwinding.rs`), evaluation
  in a frame (`debugger/evaluation.rs`).
- A frame object is reified once and married to its activation; a pop
  divorces it, after which it holds its registers as they were
  (`r[vm.activation.reify-once]`, `r[vm.activation.marriage]`,
  `r[vm.activation.divorce-on-pop]`). A closure's captured frame and a
  suspended computation are such objects.
- Whole stacks can be suspended into frames and resumed lazily
  (`Heap::suspend_activations`; `docs/design/execution.md`, "Suspending
  and resuming").
- A frame the debugger may write goes on interpreted; a stop at a poll
  of optimized code deoptimizes the stopped frame
  (`docs/design/debugger.md`, "The debugging API at the safepoint").
- Every frame an image carries has returned, and the decoder holds it
  to that (`docs/design/image-format.md`, "Planned: suspend and
  resume").

## What other systems do

Bracha's operations document lists the activation protocol, each
operation with its category, the right it needs and the rule of the
formal semantics it implements
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:266-312`):
reads of the sender, method, receiver, closure, position, depth and
temporaries (right: inspect); writes of a temporary, the sender, the
position and the depth (right: edit activation); `markUncontinuable:`;
`continueAt:with:` (right: control continuation); the making of a fresh
activation for a method, receiver, closure and position, which replaces
setters for method, closure and receiver on a live activation --
"Changing them on an activation that is already running is not
offered". All "fail with `#dead` on an activation that has returned".
Positions are bytecode positions, "never machine addresses". Stack
images -- `stackOf:`, `replaceStackOf:with:` -- are operations on a
paused actor (`:393-407`).

Eurasia runs Primordial Soup's debugger, a simulator of the bytecode
written in Newspeak, over these operations. `continueAt:with:` leaves
the frames above its target "detached activations rather than dead
ones", and "When a turn ends while something holds an activation of it,
the turn's frames become a stack image of detached activations instead
of dying"; the debugger inspects, steps and resumes that thread
(`prior-art/newspeak/EURASIA_M6_REFLECTION_DESIGN_2026-11-18.md:299-303`,
`:346-350`).

Eastasia's design reads optimized frames for a mirror through scope
descriptors "without deoptimizing. An exception's search for a handler
is such a read. Only a write ... deoptimizes the frame"
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:932-934`); it has no
descriptors yet. Primordial Soup's `ActivationMirrorTesting.ns` states
the protocol as tests (`prior-art/primordialsoup/newspeak/`).

## How ns-next could build it

1. A table in `docs/design/debugger.md` of Bracha's operations against
   the debugging API's commands: offered as is, offered with a
   refusal (a captured variable's write), not offered (setting a live
   activation's method), with the reason.
2. `ActivationMirror` in `MirrorsFactory.ns` over a `FrameReference`,
   never an `ActivationReference` (`r[vm.handle.activation-never-stored]`):
   reaching an activation reifies it. Its rows run as exits, so a read
   sees the interpreter's frame (`r[vm.machine.observers-after-exit]`).
3. Dead and detached, decided: a mirror on a frame whose activation was
   popped either signals for every operation, or reads the divorced
   frame's last registers and refuses only to continue it. The end of a
   run suspends the frames something references
   (`Heap::suspend_activations` restricted to them) and lets the rest
   go.
4. The withheld values: a mirror hands out no value of a shipped level
   and no kernel-private activation object, as every mirror
   (`r[runtime.vm-mirror]`).
5. The book: the gap rule goes, the reflection part gains the activation's
   operations and their failures. Tests: as much of `ActivationMirrorTesting.ns`
   as the protocol offers
   ([conformance-against-primordial-soups-test-suites.md](conformance-against-primordial-soups-test-suites.md)),
   goldens for a dead mirror and for a broken computation resumed.

Images: a detached, unreturned frame would be the first frame an image carries
that has not returned, which is the running-world image's question
([resume-rules-for-a-running-world-image.md](resume-rules-for-a-running-world-image.md)).

## Open questions

- Which of the writing operations does the mirror offer: the sender,
  the position, a fresh activation?
- After its run ended, is an activation dead, or detached and
  resumable?
- Does a read through a mirror of a frame running optimized code send
  the frame on interpreted, as a write does, or read through the
  metadata and leave it?
- Is the activation mirror a capability of its own, apart from
  `platform mirrors`, since it reaches other code's variables?
