# An effect class on every row of the VM mirror

Each row of the VM mirror's table would say what its leaf may do: only
compute from its arguments, read the heap, write the heap, transfer
control, change the program, take a value from outside the VM, send one
out, or observe the VM's resources. It serves performance (what the
optimizing tier may fold, common and drop), tooling (an evaluation that
is guaranteed to change nothing) and robustness (one checked list of
everything nondeterministic a program can reach).

## What it would bring

Every builtin operation of a program reaches Rust through one table,
`MIRROR` (`crates/ns-runtime/src/builtins/primitive.rs:1163`), about 280
rows. A class per row, held by a test, gives three things:

- **The optimizing tier knows which rows are functions.** The planned
  stages name global value numbering, loop-invariant code motion and
  guards hoisted out of loops (`docs/OPEN-WORK.md`, the optimizing
  tier's later stages). Each needs to know that a string comparison, a
  `size`, a bit operation or a float function has no effect and depends
  only on its arguments, or on the heap unchanged since the last write.
  Today that knowledge exists per node kind for integer and float
  arithmetic only; a class on the row extends it to every row at once
  and keeps it true when a row is added.
- **The debugger can evaluate without side effects.** A hover is an
  evaluation nobody asked for; the DAP agent bounds it by time and
  aborts it (`crates/ns-cli/src/debug/agent.rs:98-104`), but until then
  it runs the program's code with every effect. With the classes, an
  evaluation of the context `hover` can refuse a row that writes the
  heap, changes the program or does output, and so show a getter's value
  without the getter's print or its cached write.
- **Everything nondeterministic is one list.** The rows of class input
  -- the clock, entropy, whatever a file or socket facet adds -- are
  exactly what a record and replay layer logs
  ([record-and-replay-at-the-host-boundary.md](record-and-replay-at-the-host-boundary.md)),
  and a test can hold that no other row reads the host.

No number was measured by any source: the gain in optimized code depends
on stages not built.

## What it would cost the running system

Nothing on any path: the class is a field of a `const` table row, read
when the optimizing tier builds a graph and when the debugger starts an
evaluation. A side-effect-free evaluation costs one test per mirror send
while such an evaluation runs, on the cold path that decides the leaf.
The binary grows by a byte a row.

## Where ns-next stands

- A row holds its mirror selector, the selector it reports, its leaf,
  its arity and `machine_call` (`primitive.rs:1002-1011`), whose three
  values -- `Leaf`, `Stub`, `Exit` -- answer one question, whether
  machine code may call the leaf through the shim
  (`primitive.rs:1027-1039`). A `Leaf` may allocate, write an object or
  read the clock; the classification does not say which.
- The leaf contract is stated for machine code: a leaf runs no Newspeak
  code, cannot collect, reads no other activation
  (`r[vm.machine.leaf-contract]`).
- The optimizing tier's nodes for `SmallInteger` and `Float` operations
  are known pure by their node kind
  (`crates/ns-runtime/src/jit/float_operations.rs`).
- The specification's run-time part states the mirror as a capability
  (`r[runtime.vm-mirror]`), not the effects of its rows.

## What other systems do

Bracha's kernel contract classifies every kernel operation as pure,
heap, control, reflective, turn, input, output or resource, and says the
class "matters for time travel ... and for efficiency"
(`prior-art/newspeak/VM_KERNEL_CONTRACT_DESIGN_2026-11-09.md:56-71`):
input is what a replay answers from its log, output what it compares,
pure and heap what a compiler may reason about. The operations document
lists each native with its class
(`prior-art/newspeak/VM_KERNEL_OPERATIONS_2026-11-10.md:164-247`,
`:597`). In Eurasia the natives are one catalog with an arity each and
three outcomes -- answer, a defined tail send, fail with a reason
(`prior-art/eurasia/crates/eurasia-core/src/natives.rs:617-625`) -- and
the effects that leave the VM go through the `Host` trait
(`prior-art/eurasia/crates/eurasia-core/src/host.rs:91-206`), which is
where the classes input and output become code.

## How ns-next could build it

1. An enum in `builtins/primitive.rs` -- pure, heap read, heap write
   (allocation included), control, reflective, input, output, resource
   -- and a field on `MirrorEntry`, given by the constructors beside
   `leaf`, `stub` and the default.
2. Each row classified from its leaf's code. A test in
   `crates/ns-runtime/tests/` pins the table as the wire tags are
   pinned, and a second holds the classes to the code where that can be
   checked mechanically: an input row is one whose leaf reaches
   `platform.rs`'s host functions; a `MachineCall::Exit` row that
   answers a step is control.
3. The book: a column in the run-time part's account of the mirror, and
   a `vm.*` rule that only rows of class input answer a value that is
   not a function of the program's state, protecting the rule that both
   lowerings and machine code agree (`r[vm.machine.stub-acts-as-interpreter]`).
4. The first user, either order: the debugger's hover refusing rows that
   write, do output or change the program
   (`debugger/evaluation.rs`, a new evaluation mode the agent asks for
   in the context `hover`); or the optimizing tier's value numbering
   reading pure and heap-read rows.

The mirror stays a capability: the class is metadata of the Rust table,
never reachable from Newspeak, and no lock of `CLAUDE.md`'s "The VM
mirror is a capability" loosens. Images are untouched; `SendMirror` has
no wire tag.

## Open questions

- Bracha's eight classes as they are, or ns-next's own split -- for
  instance heap read apart from heap write, which is what an optimizer
  asks?
- Is identity hash a resource row, as the contract has it, or a heap
  write, since the first request stores the hash?
- Does a side-effect-free hover refuse the evaluation at the first
  writing row, or run it against a scratch state?
- Which user is built first, the optimizer's or the debugger's?
