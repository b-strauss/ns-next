# Rules for resuming an image of a running world

The planned image with heap state -- a program suspended mid-run and
resumed later, in another process or on another machine -- would be
designed from the start with the rules another implementation found it
needed: what happens to objects bound to the old host, what the writer
reports about what it reached, how the running stack is laid out in the
file, and how an image knows which run it came from. It serves liveness
(the planned suspend and resume) and robustness (a resumed program
neither holds dead host objects nor carries state nobody meant to
save).

## What it would bring

- **A resumed program whose host objects work.** A file handle, a
  socket, a window or a timer saved in an image names something the new
  process does not have. A rule that every such object is recreated on
  demand after a resume means no program has to be written for it.
- **An image that holds what was meant.** An image taken from a live,
  edited, debugged program can reach what the session left behind: an
  object the debugger marked, a value an evaluation stored. A report by
  the writer of what it wrote makes that visible before the image
  ships.
- **A known layout for the stack.** The control state a suspended
  program needs beyond its frames is the part
  `docs/design/image-format.md`, "Planned: suspend and resume", names
  as missing; a format that has it is a worked example.
- **Identity of a run.** An id minted per start and carried as an
  image's lineage tells two resumptions of one image apart, and is what
  any later protocol between running worlds would build on.

Nothing here was measured by a source except that the format round
trips: Eurasia restores a checkpoint in the middle of a turn and
continues to the same outputs
(`prior-art/newspeak/EURASIA_M7_SNAPSHOTS_REPLAY_DESIGN_2026-11-18.md:139`).

## What it would cost the running system

A program that is never suspended pays nothing but, if lineage is
adopted, sixteen bytes of header per image and one read of the entropy
source per start that asks for its id. A suspension is a full trace of
the heap plus the writing of the stack; the report is counters kept
during that walk. Resetting host-bound lazy slots costs the resumed
program one recomputation per slot on first use. Writing objects in a
traversal order instead of the writer's present order costs nothing
extra if the writer's own walk is that order; whether it buys locality
after a load is unmeasured.

## Where ns-next stands

- An image is written just before `main:args:` (`image::package`), or
  from any roots a host hands over (`image::snapshot`, used by tests),
  and "cannot be taken mid-execution": missing are a yield path out of
  the run loop, a re-entry point, and an encoding of each activation's
  continuation, of the suspensions' side table and of the depth
  reserve (`docs/design/image-format.md:2808-2845`). Every frame an
  image carries has returned.
- The platform is written as a record, a value whose lazy slots are
  written as they stand (`docs/design/image-format.md`, "What is *not*
  serialized"), so a member not yet asked for is built by the loading
  process on first use. That is the host-object rule already, for the
  platform's members.
- The writer is deterministic (`r[image.write.deterministic]`), names
  the shipped world by declaration and refuses a graph reaching the
  mirror (`r[image.write.refusals]`). It reports nothing about what it
  reached.
- A weak array is written as a collection would leave it
  (`docs/design/core-library.md`, "Weak references").
- The header holds the format version, flags and the shipped world's
  fingerprint (`r[image.header]`, `r[image.header.fingerprint]`); a
  reader refuses a flag it does not implement (`r[image.header.flags]`).
- A debugger's marks are roots of the attachment
  (`docs/design/debugger.md`, "Marking objects"), and an evaluation can
  store into the program's objects.

## What other systems do

Bracha's contract and Eurasia's design for restoring into a new host:
the table of host objects starts empty, so every saved one is dead and
using it fails with a defined reason; the writer resets a lazy slot
whose value is a host object, so that its initializer looks the object
up again; and after the restore a designated object is notified in a
turn of its own, so the program can rebuild what it created
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:183`,
section 6;
`prior-art/newspeak/EURASIA_M7_SNAPSHOTS_REPLAY_DESIGN_2026-11-18.md:92-101`).

Eurasia's snapshot has a machine section that makes a file a
checkpoint: the operand stack, the frames, every actor with its mailbox
and timers, and counters
(`prior-art/eurasia/docs/SNAPSHOT_FORMAT.md:77-82`, `:147-154`). Two
findings from running it: a checkpoint's heap must keep what the roots
reach weakly, or the restored run clears weak references the running
one still holds
(`EURASIA_M7_SNAPSHOTS_REPLAY_DESIGN_2026-11-18.md:190-191`); and every
start mints a sixteen-byte incarnation id from the host's entropy, the
id an image was saved with becoming its lineage, while a base image
saves none and stays reproducible (`:222-226`).

Its deployment from a live IDE guards the written image three ways: a
comparison of every method's bytecode against a build from source; a
report of "the count and size of what it wrote" and of "any reached
object that is an instance of an application module class (a module
instance means session state got in)"; and a provenance note that the
image came from a live one
(`prior-art/newspeak/EURASIA_BUILD_AND_DEPLOY_DESIGN_2026-11-21.md:425-443`).

Eastasia writes objects in a canonical depth-first order from the
roots, so that file order is the loaded heap's locality
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:226-241`), and allows
sections a reader may skip (`:260-262`).

## How ns-next could build it

With the suspend and resume work, as parts of its design:

1. **Host-bound objects.** A class of the shipped library whose
   instances wrap a host resource is marked so; the writer writes such
   an instance as dead, and a lazy slot holding one as unfilled, as the
   platform's members are written today. Using a dead one signals an
   `Error` of its own class.
2. **A resumption notice.** The program's root may declare a method the
   loader sends after `load` and before the stack continues -- an
   arrangement of Newspeak classes, as the principles prefer, not a
   runtime rule.
3. **The stack.** The continuation kinds, the suspensions and the depth
   reserve get records, decoded as untrusted input: every frame's
   program counter verified against its body, every continuation
   against the frame it sits on (`r[image.untrusted]`,
   `r[image.bound.sizing]`).
4. **The report.** The writer counts objects and bytes per class
   declaration; `ns-next` prints it on request, and the debugger's
   marks and an evaluation's leftovers are named when reached.
5. **Lineage.** An id per run in the header of a running-world image;
   a started image, which must stay byte-identical, carries none.
6. **Weak references and order.** Whether a suspension keeps weakly
   reachable objects matters only if a resumed run must match a
   recorded one
   ([record-and-replay-at-the-host-boundary.md](record-and-replay-at-the-host-boundary.md));
   a traversal order for locality is a measurement on a large image.

A skippable section is not taken: an unimplemented flag stays refused,
since an untrusted image must have no part its reader cannot verify.

## Open questions

- Is a host-bound object dead after a resume, or recreated eagerly from
  a description it carries?
- Does a program get a resumption notice, and as what: a method of its
  root, or an event of the platform?
- Does a running-world image carry an incarnation id and a lineage?
- May an image be written while a debugger is attached, and what does
  the writer do with marks?
- Should the writer's order be depth first from the roots, once a load
  of a large image can be measured?
