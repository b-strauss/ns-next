# Promises as VM records, and one function for every crossing between actors

When ns-next builds actors it would start from three results another
implementation reached by running the canonical actor tests: a promise
that crosses actors is a record the VM owns, with the queue of sends to
it kept at the record; every reference that moves between actors goes
through one function that applies the remote-representation rules; and
an eventual send is an ordinary send of a kernel method. It serves
specification conformance -- actors are a gap of the book,
`r[semantics.gap.actors]` -- and robustness of the isolation the model
promises.

## What it would bring

- **E-order under forwarding** (`r[semantics.actor.e-order]`). With the
  queue of pending sends kept in each actor's own promise object, a
  promise forwarded to another actor's promise lets a later send
  overtake an earlier one queued elsewhere. One queue at one record
  keeps every actor's sends in the order they were made.
- **Isolation by construction**
  (`r[semantics.actor.remote-representation]`). If only one function can
  hand a reference to another actor, the rule -- a value crosses as
  itself, a promise as its record, anything else as a far reference --
  is stated and checked once, and a debug build can verify at every
  crossing that nothing else got through.
- **No dispatch logic in `vm.rs`.** `<-:` lowered to a send of a method
  of the kernel's message loop goes through the caches and the JIT like
  any send, which is what `CLAUDE.md`'s "`vm.rs` holds no dispatch
  logic" asks.
- **A value's test is ready.** A value crosses as itself only when
  fully initialized; ns-next marks an instance of a value class as under
  construction until its factory returns
  (`r[semantics.value.under-construction]`), so the crossing function
  has the bit it needs to refuse a half-built value.

Eurasia reports 444 of the 445 tests of `ActorsTesting` agreeing with
Primordial Soup with this design, after a design with promises in the
library alone failed pipelining tests
(`prior-art/newspeak/EURASIA_ACTORS_DESIGN_2026-11-17.md:232-252`,
`:254-328`).

## What it would cost the running system

A program without actors pays nothing: no record exists and no crossing
happens. With actors, a crossing costs a test of the value mark per
reference passed and an allocation of a far reference for whatever is
no value; a send to a pending promise appends to the record's queue. A
promise record lives outside any one actor's heap, so it is collected
by whatever collects shared state -- a cohort-wide cost, however small
the records. An ordinary synchronous send is untouched.

## Where ns-next stands

- `<-:` is parsed, kept in the syntax tree and compiled to code that
  evaluates its operands and then signals the gap
  (`r[semantics.gap.actors]`).
- The actor rules are in the book as what Bracha requires
  (`r[semantics.actor]`, `r[semantics.actor.promise]`,
  `r[semantics.actor.turn]`, `r[semantics.actor.e-order]`,
  `r[semantics.actor.remote-representation]`).
- How a turn waits for a promise is open: callbacks and pipelining as
  Bracha and E have them, `await`, or a parked stack
  (`docs/OPEN-WORK.md`, the actors' entry; `docs/design/specification.md`,
  "The second batch's deviations", decision 4).
- Values are built and all four of §3.1.1's conditions enforced; every
  shipped module root is `= Value`, and the platform is a value
  (`docs/design/liveness-and-reflection.md`, "Value objects exist; the
  boundary they cross does not"). A platform object handed to another
  actor would therefore cross as itself.
- The runtime's futures -- §6.3.2's and `Future computing:` -- are pull
  futures inside one thread; they are not promises.
- An unhandled exception ends the run or stops the debugger, which
  stops the whole program (`docs/design/debugger.md`).

## What other systems do

Eurasia's actors are VM-level contexts with a mailbox and a heap each;
"Every path that moves a reference between actors goes through one VM
function implementing the RR rules, so isolation holds by construction,
not by library discipline"
(`prior-art/newspeak/EURASIA_ACTORS_DESIGN_2026-11-17.md:55-59`). Values
carry a bit, tested once at a crossing (`:171-175`).

A promise that crosses is a promise record, a hidden object kind
holding a state, a value, an owner, waiters and "a queue of eventual
sends made while it is pending"; later sends to a promise with a record
queue in the record, "so messages from every actor keep the order in
which they were sent" (`:256-268`, `:296-297`). Seven VM operations
make, resolve, break and query records and queue sends (`:272-282`).

Its platform is cloned per actor from a template (`:161-166`), and the
one test that differs from Primordial Soup follows from that: the
actors module's promise factory is a mutable platform object there, so
it crosses as a far reference
(`prior-art/eurasia/docs/EXPECTED_DIFFERENCES.md`). ns-next's platform
is a value, which is the alternative that document names.

An eventual send is a send kind of the V5 bytecode which Eurasia lowers
to a method of the message loop. An unhandled exception pauses its
actor, so that a debugger in another actor can inspect it
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:393-407`);
Eurasia keeps Primordial Soup's same-actor handling until its debugger
runs in an actor of its own
(`prior-art/newspeak/EURASIA_M6_REFLECTION_DESIGN_2026-11-18.md:335`).
For actors on several threads, Eastasia adds that a commit and a
cohort-wide query stop every actor
(`prior-art/newspeak/EASTASIA_DESIGN_2026-11-23.md:967-970`).

## How ns-next could build it

This is the design input to the actor work, not a step before it:

1. The record: a builtin format the collector knows
   (`heap/object.rs`'s `pointer_ranges`), holding only values, far
   references and records; where it lives follows
   [program-space-shared-by-actors.md](program-space-shared-by-actors.md).
2. The crossing: one function in `interpreter/` taking a value and two
   actors and answering what the receiver may hold, the only caller of
   the far reference's constructor; a debug build's verification after
   every delivery that the receiving heap names nothing of another
   actor's but through a far reference.
3. `<-:` lowered by the compiler to an ordinary send of a kernel
   method; the reference lowering lowers it the same way.
4. `Promise`, the resolver and the actor facet as Newspeak in a shipped
   module, its factory a value; the mirror rows for records are locked
   as every row is (`r[runtime.vm-mirror]`).
5. The book: `r[semantics.gap.actors]` goes; the actor rules gain their
   run-time operations; the formal semantics' three questions on broken
   promises, promise transport and value transfer are answered
   ([formal-semantics-cases-and-questions.md](formal-semantics-cases-and-questions.md)).
6. Tests: Primordial Soup's `ActorsTesting`
   ([conformance-against-primordial-soups-test-suites.md](conformance-against-primordial-soups-test-suites.md)),
   goldens for forwarding chains and pipelining, a stress mode that
   reorders deliveries wherever E-order allows.

An image of a world with actors writes records and mailboxes; the
decoder treats them as untrusted like every record (`r[image.untrusted]`).

## Open questions

- The open decision how a turn waits: does Bracha's own choice for the
  successor of the reference implementation -- callbacks and
  pipelining, no `await`, no parked stack -- settle it?
- Is the platform one value shared by every actor, or cloned per actor?
- Does an unhandled exception pause its actor for a debugger, end the
  actor, or end the program?
- Do other actors keep running while the debugger has one stopped?
