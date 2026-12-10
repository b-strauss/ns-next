# Unboxed floats: road step 9's stage 5

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Optimized code keeps a `Float` unboxed as a raw double from the
float operation that makes it to the use that needs a tagged word --
across loop phis, leaf calls and sends -- so that a loop over floats tags
and boxes nothing; with it, every NaN a `Float` object holds is the
canonical one (issue 220), and a `mixed` `IntegerBinary`'s fast way keeps
its known kind (issue 75). Closes issues 46, 75 and 220.

**Architecture:** Each SSA value gets a representation, `Tagged` or
`Float64`, decided by a pass after the graph is built; float operations
compute on float registers, conversions to tagged are lazy nodes at the
uses that need them. The linear scan gets a float register class over
every float register, the entry stub saving the ones the host convention
preserves. Across a send a `Float64` lives raw in the code's raw area on
the native stack below its return address; every interrupt point's
metadata describe it there, and the exit's walk writes it into its frame
word -- boxing in Rust what the `SmallFloat64` range does not hold -- so
that every observer reads the interpreter's frame.

**Tech Stack:** Rust 1.100, `crates/ns-runtime` (`jit/optimizing/`,
`jit/floats.rs`, `jit/stubs.rs`, `jit/materialize.rs`,
`jit/macro_assembler.rs`, `heap.rs`), `crates/ns-assembler` for any float
operation it lacks (moves between float registers and memory, `ucomisd`
of a register with itself).

**Spec:** `docs/design/execution.md`, "The optimizing JIT", "Numbers"
(decisions 1 to 7, committed in `d74eb805`), and "The deoptimization
contract", "Where a compiled frame lives". Read both before any task.

## Decisions (taken by the user on 2026-12-07)

- **N1** -- representations `Tagged` and `Float64` only; `SmallInteger`s
  stay tagged (untagged chains are issue 415).
- **N2** -- a `Float64` comes from a float operation answering a `Float`
  or a `Float` constant; conversion to tagged is lazy, once a value; a
  value that may be a `SmallInteger` is never `Float64`.
- **N3** -- a phi is `Float64` where every input is, found optimistically
  inside loops; a loop phi whose back edges all bring `Float64` and whose
  entry brings a tagged value converts that entry input, checked, before
  the loop, trapping for anything but a `Float`.
- **N4** -- a float register class over every float register but
  `Roles::float_scratch`; the entry stub saves Win64's `xmm6`-`xmm15`
  and AAPCS64's `d8`-`d15`, so machine code treats every float register
  as caller-saved, and a float in a register the host preserves lives
  across a leaf call.
- **N5** -- across a send a `Float64` is stored raw into a raw slot and
  reloaded after; every interrupt point's metadata describe a `Float64`
  as a raw slot; the exit's walk writes `SmallFloat64`-range values into
  their frame words and records the rest, which Rust boxes after the
  walk, as it makes eliminated blocks.
- **N6** -- the raw area lies on the native stack below the code's
  return address, reserved by the prologue and given back by the
  epilogue; a prologue that reserves one compares the stack pointer with
  a limit among the machine words and refuses the push
  (`ExitKind::PushRefused`) where the room is gone.
- **N7** -- every NaN a `Float` object holds is `0x7FF8000000000000`,
  written by `Heap::allocate_float`, `MacroAssembler::box_float` and the
  exit's boxing.

## Global Constraints

- Every `CLAUDE.md` invariant under "Machine code is a lowering of the
  interpreter's instructions" holds; wherever an observer reads a frame,
  it reads the interpreter's words (`r[vm.machine.observers-after-exit]`).
- A node writes nothing before its last decline
  (`r[vm.machine.decline-before-write]`); a float operation answers bit
  for bit what its row's leaf answers (`r[vm.machine.float-rows-as-leaf]`).
- No file under `jit/` but `macro_assembler.rs` names a register or an
  encoder (`tests/jit_architecture_split.rs`); a float register list is
  a field of `Roles`.
- No word machine code reads between two leaf calls lives inline in
  `Mutator`: the native stack limit is a machine word
  (`heap/machine_words.rs`), written through its writer
  (`r[vm.machine.machine-words-outside-mutator]`).
- Every encoding constant `ns-assembler` gains is a named `const` with
  its official source (`tests/encoding_sources.rs`).
- Names written out; every new test names its rules (`// spec: …` above
  its `#[test]`, `rules = [...]` in a golden's `.toml`); a new golden's
  `.toml` is recorded with `NS_NEXT_NO_JIT=1`; a golden whose output
  changes is a behaviour change, its new output established first.
- Every `.ns` edited is formatted with `cargo run -p ns-analyzer -- fmt
  <paths>`; a shipped module's comment changed regenerates
  `tests/fixtures/golden-image.bin` (`regenerate_the_golden_fixture`) in
  the same commit.
- A commit that changes a rule, a format or observable behaviour changes
  `docs/spec/` in the same commit; the design document says what is
  built in the present tense.
- `cargo xtask gates commit` before every commit that changes more than
  Markdown. Commits are work in progress until the pull request's checks
  pass; never pushed without the user's word.
- Performance is judged only from release builds by the
  `measuring-performance` skill.

## Review Focus

- **A float outside the `SmallFloat64` range across a send, then an
  exit below it** (1e300 or 1e-300 live across `sin`, a deopt in the
  callee): the exit boxes it, the frame goes on in baseline code with
  the same value. Pinned in Task 5.
- **A NaN, an infinity, `-0.0` through a raw chain and out**: a raw
  chain keeps `-0.0`'s sign and an infinity, a NaN comes out canonical,
  and each prints and compares as interpreted. Pinned in Tasks 1 and 7.
- **A loop phi whose entry value is a `SmallInteger` (`sum := 0`, then
  `sum := sum + 0.5`)**: the entry check traps, the interpreter runs it,
  the answer is a `Float` -- never `0.0` for the first value. Pinned in
  Task 4.
- **Deep recursion through a code with a raw area**: the prologue's room
  check refuses the push before the native stack ends; the program
  reaches the depth limit as interpreted. Pinned in Task 5.
- **A frame stopped by the debugger in or below optimized code holding
  a `Float64`**: the stack shows the value, a variable set goes on
  interpreted. Pinned in Task 5.

---

### Task 1: Every NaN object is the canonical NaN (N7, issue 220)

**Files:**
- Modify: `crates/ns-runtime/src/heap.rs` (`Heap::allocate_float`)
- Modify: `crates/ns-runtime/src/jit/macro_assembler.rs` (`box_float`)
- Modify: `crates/ns-runtime/core-library/platform/TypedArraysFactory.ns`
  (the doc comments of `Float32Array` and `Float64Array` that say "a NaN
  staying a NaN"), and `tests/fixtures/golden-image.bin` regenerated
- Modify: `docs/spec/vm-invariants.md` (`r[vm.heap.number-one-representation]`),
  `docs/spec/language/semantics.md` (`r[semantics.literal.float]`)
- Create: `goldens/library/number/float/nan_payload_is_canonical.ns` and `.toml`
- Modify: `docs/issues/0220-…md` (closed), `docs/design/core-library.md`
  ("The numeric tower", a NaN's bits), `docs/design/execution.md`
  ("Floats in machine code", the box)

**Interfaces:**
- Produces: `pub(crate) const CANONICAL_NAN_BITS: u64 = 0x7FF8_0000_0000_0000`
  in `heap/value.rs`, exported to machine code as a field of
  `Heap::machine_layout()` (`canonical_nan_bits`), which Task 5's exit
  boxing uses too.

- [ ] **Step 1: Write the failing golden.** Two NaNs with different
  payloads, made by writing their bits into a `Float64Array`'s
  `ByteArray` and reading them back; `+` and `*` of them, and `sin`,
  `negated` and `abs` of one, each stored into a fresh `Float64Array` and
  its eight bytes printed in hex; every line `0000000000F87F` read
  little-endian as `0x7FF8000000000000`. Each in a loop of 2000
  iterations so that the optimizer compiles it. `rules =
  ["vm.heap.number-one-representation", "semantics.literal.float"]`.
- [ ] **Step 2: Run it** with `cargo nextest run -p ns-cli goldens --
  nan_payload` (the goldens' test filter) under both `NS_NEXT_NO_JIT=1`
  and the JIT; expected: fails, the payloads differ.
- [ ] **Step 3: Canonicalize** in `Heap::allocate_float` (`value.is_nan()`
  → `CANONICAL_NAN_BITS`) and in `box_float` (before the bump: compare
  the double with itself, unordered → load `canonical_nan_bits` into the
  box's field instead of the register's bits; `ns-assembler` gains the
  self-compare if it lacks it). `Mutator::new_float` needs no change: a
  NaN is never `is_small_float_bits`.
- [ ] **Step 4: Run** the golden under both, then `cargo nextest run
  -p ns-runtime float` and the float goldens; expected: pass. Record the
  golden's `.toml` with `NS_NEXT_NO_JIT=1`.
- [ ] **Step 5: Rules and docs.** `vm.heap.number-one-representation`
  gains "and every NaN a float object holds is the one canonical NaN";
  `semantics.literal.float` says a NaN's payload is not kept: every NaN
  reads back, from a typed array too, as the canonical one. The typed
  arrays' comments say "a NaN becoming the canonical NaN"; regenerate the
  golden image fixture. Close issue 220 (`### Resolution`, `### Rationale`).
- [ ] **Step 6: Gate and commit** `fix: make every NaN object the
  canonical NaN (issue 220)`.

### Task 2: Float registers the host preserves are saved at entry (N4)

**Files:**
- Modify: `crates/ns-runtime/src/jit/macro_assembler.rs` (`Roles`)
- Modify: `crates/ns-runtime/src/jit/stubs.rs` (`assemble_entry_stub`,
  its doc comment at `:366-368`, and the exit stub's restore)
- Modify: `crates/ns-assembler/src/{x64,aarch64}.rs` if 128-bit stores
  (`movdqu`) or `stp`/`ldp` of `d` registers are missing
- Modify: `docs/design/execution.md` ("Floats in machine code", the
  entry stub's paragraph), `docs/spec/vm-invariants.md`
  (`r[vm.machine.entry-returns-to-its-caller]` or a new
  `r[vm.machine.host-float-registers-preserved]`)

**Interfaces:**
- Produces: `Roles::float_allocatable: &'static [FloatRegister]` -- every
  float register but `float_scratch`: x64 `xmm3`-`xmm15` under both
  conventions, AArch64 `d3`-`d7` and `d16`-`d31` then `d8`-`d15` (the
  host-preserved last, so a value that must live across a leaf call takes
  them first: Task 3 reads `float_survive_leaf_calls`).
- Produces: `Roles::float_survive_leaf_calls: usize` -- how many of
  `float_allocatable`'s *last* registers the host preserves across a
  leaf call: Win64 10 (`xmm6`-`xmm15`), SysV 0, AAPCS64 8.
- Produces: `Roles::host_preserved_floats: &'static [FloatRegister]` --
  what the entry stub saves: Win64 `xmm6`-`xmm15` (128 bits each),
  AAPCS64 `d8`-`d15` (64 bits each), SysV none.

- [ ] **Step 1: Measure first** (`measuring-performance`): a release
  build of `master` against this task's entry stub with the saves alone
  (no other change), the Are We Fast Yet programs and `benchmarks/micro`
  by the skill's protocol on this Windows machine. Record the numbers in
  `docs/design/execution.md` under a new "What saving the host's float
  registers moved". A slowdown beyond noise is diagnosed and fixed in
  this task (fix-perf-regressions-directly), not carried on.
- [ ] **Step 2: Failing test** in `jit/stubs.rs`'s tests: assemble the
  entry stub for each `Abi`, decode it (`iced-x86`, `yaxpeax-arm`, as the
  existing stub tests do) and assert one save and one restore of every
  register in `host_preserved_floats`, none for SysV. `// spec:` the rule
  of Step 4.
- [ ] **Step 3: Implement** the saves in the entry stub's prologue and
  the restores where it returns, the exit stub's path included (it
  returns through the entry stub's epilogue; check), the save area
  16-byte aligned on the native stack; the `Roles` fields above.
- [ ] **Step 4: Rule.** `r[vm.machine.host-float-registers-preserved]`:
  the entry stub saves every float register the host convention has its
  callee preserve and restores it on every way out, so machine code may
  clobber every float register. Detected by Step 2's test and the
  `aarch64` Docker gate's suite.
- [ ] **Step 5: Gate and commit** `perf: save the host's float registers
  at the entry into machine code`.

### Task 3: Representations in the graph (N1, N2, N3's selection)

**Files:**
- Modify: `crates/ns-runtime/src/jit/optimizing/graph.rs`
- Create: `crates/ns-runtime/src/jit/optimizing/represent.rs` (the pass)
- Modify: `crates/ns-runtime/src/jit/optimizing/build.rs` (Float
  constants, calling the pass), `verify.rs`
  (`check_representations`), `mod.rs`

**Interfaces:**
- Produces in `graph.rs`:
  - `pub(crate) enum Representation { Tagged, Float64 }`, a field
    `representation` of `ValueDefinition`.
  - `Node::FloatToTagged { program_counter: u32, value: ValueId, input: ValueId }`
    -- the lazy conversion; may box, so it is an interrupt point whose
    eden-full exit re-executes the instruction at `program_counter`,
    the use's.
  - `Node::TaggedToFloat { program_counter: u32, value: ValueId, input: ValueId }`
    -- the checked conversion on a loop's entry edge (N3), trapping at
    `program_counter`, the loop head's, for anything but a `Float`.
  - `Node::FloatConstant { value: ValueId, bits: u64 }` -- a `Float`
    literal as a `Float64`.
  - `FloatOperation`'s `receiver` and `argument` may name `Float64` or
    tagged values; its `value` is `Float64` exactly when
    `operation.answers_float()`.
- Produces in `represent.rs`: `pub(crate) fn choose_representations(graph: &mut Graph)`,
  run after the build and before liveness, which (1) marks every
  `FloatOperation` result and `FloatConstant` `Float64`; (2) finds phi
  representations optimistically, a loop phi assumed `Float64` and
  refuted by any input that is not, as `find_phi_kinds` does, except
  N3's entry input; (3) inserts a `TaggedToFloat` at the end of a loop's
  entry block for N3's entry input; (4) inserts one `FloatToTagged`
  before the first use of each `Float64` value that needs a tagged word
  on each path, reusing it where it dominates later uses.
- `ValueKind` stays what it is; a `Float64` value's kind is `Unknown`,
  and `Graph::is_float(value)` answers `true` for it, which the type-case
  folding (Step 4) reads.

- [ ] **Step 1: Failing tests** in `represent.rs`'s test module, on
  graphs built from Newspeak snippets as `build.rs`'s tests build them:
  `a_float_loop_accumulator_is_a_float64_phi` (`| s | s := 0.0. 1 to:
  100 do: [:index | s := s + 0.5]. ^s`), the phi `Float64`, one
  `FloatToTagged` after the loop, none inside;
  `a_slot_started_accumulator_converts_once_at_the_loop_entry`
  (`s := self start`), one `TaggedToFloat` in the entry block;
  `a_small_integer_input_keeps_a_phi_tagged` (`s := 0` then `s := s +
  0.5` inside an `ifTrue:`, not a loop), the phi `Tagged`;
  `a_tagged_back_edge_keeps_a_loop_phi_tagged`; `a_float_passed_to_a_send_is_tagged_once`.
  `// spec: vm.machine.float-rows-as-leaf` (renamed in Task 8).
- [ ] **Step 2: Run** `cargo nextest run -p ns-runtime represent`;
  expected: fail to compile.
- [ ] **Step 3: Implement** the types and the pass; `build.rs` makes a
  `FloatConstant` for a `Float` literal whose word is a `SmallFloat64`
  (a boxed literal stays a tagged literal-row load) and calls the pass.
- [ ] **Step 4: Fold a type-case on a `Float64` receiver** to its
  `Float` arm (the arm whose application is `Float`'s, the fall-through
  otherwise) in the pass, before step (4) of it.
- [ ] **Step 5: `verify::check_representations`**: every use of a
  `Float64` value is a `FloatOperation` operand, a `FloatToTagged` or an
  input of a `Float64` phi, every input of a `Float64` phi is a `Float64`
  value, and every other use names a `Tagged` value; called where
  `check_kinds` is. Emission still sees every value tagged: until Task 5
  the pass runs only in tests, behind `choose_representations`'s caller
  being `#[cfg(test)]`, so the build stays green.
- [ ] **Step 6: Run** the tests; expected: pass. Gate, commit `feat:
  choose a representation for every optimized value`.

### Task 4: Float operations on float registers (`floats.rs` in phases)

**Files:**
- Modify: `crates/ns-runtime/src/jit/floats.rs`
- Modify: `crates/ns-runtime/src/jit/macro_assembler.rs`
  (`tag_float`/`float_result`/`box_float` taking a `FloatRegister` already
  do; add `move_float`, `store_float`, `load_float_raw` to and from a
  native stack slot)

**Interfaces:**
- Produces: `pub(crate) enum FloatInput { Tagged(Register), Raw(FloatRegister) }`
  and `pub(crate) enum FloatAnswer { Tagged(Register), Raw(FloatRegister) }`.
- Produces: `pub(crate) fn emit_with(macro_assembler: &mut MacroAssembler,
  operation: FloatOperation, receiver: FloatInput, argument: FloatInput,
  answer: FloatAnswer, spare: Register, declines: Declines)` -- loads each
  `Tagged` input as `emit` does today (`load_float`, a `SmallInteger`
  argument converted where the operation takes one), takes each `Raw`
  input as it is, computes, and leaves a `Float` answer raw in
  `FloatAnswer::Raw` or tagged by `float_result`; a Boolean or
  `SmallInteger` answer (comparisons, class tests, `asInteger`) is always
  `FloatAnswer::Tagged`. `emit` becomes `emit_with` with both inputs and
  the answer `Tagged`, so the row stubs do not change.
- Constraint: a raw input register is never written; the answer register
  may be one of `float_scratch` only for a tagged answer.

- [ ] **Step 1: Failing tests** in `floats.rs`'s test module: for every
  `FloatOperation`, `emit_with` raw in and raw out answers the same bits
  as `emit` tagged in and out over the edge values the float goldens use
  (±0.0, the `SmallFloat64` bounds, 2^53, 2^59, an infinity, a NaN, a
  subnormal), run through the code zone as the existing float tests run
  generated code. `// spec: vm.machine.float-rows-as-leaf`.
- [ ] **Step 2: Run** `cargo nextest run -p ns-runtime floats`; expected:
  fail to compile.
- [ ] **Step 3: Implement** by splitting each of `arithmetic`, `compare`,
  `unary`, `round`, `rounded`, `sign`, `classify`, `as_integer` into its
  operand loading, which `FloatInput::Raw` skips, and its computation.
- [ ] **Step 4: Run** the tests, then every float golden under the JIT;
  expected: pass, the row stubs unchanged (the codegen listing of a row
  stub identical, compared with `--print-code` before and after).
- [ ] **Step 5: Gate and commit** `refactor: compute a float operation
  on raw float registers`.

### Task 5: Float64 values in registers, the raw area and the exit (N4, N5, N6)

The core: from here on the pass of Task 3 runs in every optimizing
compile.

**Files:**
- Modify: `jit/optimizing/liveness.rs`, `allocate.rs` (a float class),
  `metadata.rs` (`Location::RawSlot`), `emit.rs` (conversions, raw
  spills, prologue and epilogue), `mod.rs` (calling
  `choose_representations`)
- Modify: `jit/materialize.rs` (`materialize_frame` reads raw slots,
  `materialize_floats`), `jit/stubs.rs` (the exit stub hands the cursor
  to `Leaf::MaterializeFrame`), `jit/cut.rs` (pops raw areas),
  `jit/mod.rs` (a code's `raw_slots`, the native stack limit word)
- Modify: `heap/machine_words.rs` (`MachineWord::NativeStackLimit`)
- Modify: `docs/spec/vm-invariants.md`, `docs/design/execution.md`

**Interfaces:**
- Consumes: Task 2's `float_allocatable`, `float_survive_leaf_calls`;
  Task 3's `Representation` and nodes; Task 4's `emit_with`.
- Produces in `allocate.rs`: `Location::FloatRegister(FloatRegister)` for
  an allocation's moves, and `Location::RawSlot(u16)` -- a value's place
  across an interrupt point; `Allocation::raw_slots: u16`, the code's raw
  area in words, rounded up so the native stack stays 16-byte aligned.
  A `Float64` value is never bound clean to a frame word: at every
  interrupt point (frame node, trap, poll, eden-full exit) a live
  `Float64` is stored into its raw slot, one slot per value live there,
  slots reused between values not live at once; after a frame node it is
  reloaded from its slot. A leaf call keeps a `Float64` in a register
  among the last `float_survive_leaf_calls` or spills it to its raw slot.
- Produces in `metadata.rs`: `ScopeAtPoint::locations` may hold
  `Location::RawSlot(slot)` for a register bound to a `Float64` value;
  `verify_allocation`'s replay checks it against the interpreter's value
  (the double the interpreter's register holds).
- Produces in `jit/mod.rs`: `JitSlot`'s optimized code records
  `raw_slots`; `JitState::raw_slots_at(return_address) -> u16` for the
  walk.
- Produces in `materialize.rs`:
  `pub(crate) fn materialize_frame(mutator: &mut Mutator<'_>, return_address: u64, raw_area: u64)`
  -- `raw_area` the native stack address of the frame's raw slot 0
  (the cursor minus `raw_slots` words), 0 for a frame without one; it
  writes every `RawSlot` location whose double is `is_small_float_bits`
  into its frame words, tagged, and records the others as
  `PendingFloat { activation: ActivationReference, register: u16, bits: u64 }`
  in `Mutator`'s exit state beside the eliminated blocks' `BlocksAt`;
  `pub(crate) fn materialize_floats(mutator: &mut Mutator<'_>)` boxes them
  (`Mutator::new_float`, canonical by Task 1) once every frame is the
  stack's, before `materialize_blocks`, and writes each into its
  register through the frame's store accessor.
- Produces: `MachineWord::NativeStackLimit`, the lowest stack pointer a
  raw area may reach: the thread's lowest usable address plus the 64 KiB
  margin `NATIVE_STACK_NEED` keeps for leaves, written at each entry of
  `vm::run` from `ns_memory::native_stack`.

- [ ] **Step 1: Failing goldens** under `goldens/runtime/optimizer/` (run
  with `NS_NEXT_STRESS_OPTIMIZE` as that directory's goldens are), each
  `.toml` recorded with `NS_NEXT_NO_JIT=1`:
  - `a_float_lives_across_a_send.ns` -- a loop summing `x * x` where `x`
    is computed before a `sin` send and read after it, the values
    printed; `rules = ["vm.machine.raw-area", "runtime.send"]`.
  - `a_boxed_float_lives_across_an_exit.ns` -- `1.0e300` and `1.0e-300`
    live across a send whose callee raises and handles an exception
    (forcing an exit below the optimized frame), printed after.
  - `a_float_through_a_trap.ns` -- a `Float64` live at a trap of a
    later `IntegerBinary` that overflows to a `LargeInteger`.
  - `deep_recursion_with_a_raw_area.ns` -- a recursive method with a
    float live across its self-send, recursing to the depth limit; the
    output and status equal the interpreter's.
  - `signed_zero_and_infinity_through_a_raw_chain.ns` -- `-0.0` and
    `1.0e308 * 10` through three operations and a send, printed.
- [ ] **Step 2: A failing Rust test** in `tests/debugger.rs`:
  `a_float64_below_a_stop_reads_as_its_value` -- a breakpoint in a
  callee of an optimized loop holding a raw `Float64` across the send;
  the caller frame's variable reads as the `Float` the interpreter would
  hold. `// spec: vm.machine.raw-area`.
- [ ] **Step 3: Run them**; expected: they pass today by accident of
  everything being tagged -- confirm they run the optimized copy (trace
  `--trace=optimize`) -- and keep them as the oracle; then switch the
  pass on in `mod.rs` and watch them fail until Steps 4-8 are done.
- [ ] **Step 3a: SSA repair in the representations pass (decision of
  2026-12-08, `execution.md` "Numbers", decision 5's second paragraph).**
  After choosing, for each `Float64` value bound at a frame node to a
  register the node cannot write -- not its destination, not at or above
  its argument window, not one any block of the compile reads or writes
  by reference (`bytecode::outer_reach_of`, the twin's closures) --
  replace the `FrameRead`s of that register after the node (until it is
  written) with the value, inserting phis where ways meet (Braun et
  al.'s on-demand SSA construction), and choose representations again
  until nothing changes. `verify::check_frame_lifetimes` and
  `r[vm.machine.registers-held-between-frame-nodes]` allow exactly that
  kind of value across a frame node; tests in `represent.rs`: an
  accumulator live across a `sin` send keeps one `Float64` value across
  it; a register a block reaches by reference keeps its `FrameRead`; a
  register in the send's argument window keeps its `FrameRead`.
- [ ] **Step 3b: Emit `TaggedToFloat`** (moved here from Task 6, since
  the pass makes it from this task on): `load_float` accepting `Float`
  only, its decline a trap at the node's program counter.
- [ ] **Step 4: Allocator.** The float class in `liveness.rs`'s
  intervals and `allocate.rs`'s linear scan, its spill target the raw
  slot (never a frame word), `DirtyPoint` storing live `Float64` values
  raw, the reload after a frame node from the raw slot.
- [ ] **Step 5: Metadata.** `location_of` answers `RawSlot` for a
  register bound to a `Float64`; `poll_restores` gains
  `PollSource::RawSlot(u16)` into a `FloatRegister` (a poll's entry
  after its own exit's safepoint does not reach here: the exit wrote the
  frame word, and Task 6 makes the entry decode it -- until then a poll
  holding a `Float64` has no entry, as issue 73's unrestorable values
  have none).
- [ ] **Step 6: Emission.** The prologue of a code with `raw_slots > 0`:
  `sub` the area from the stack pointer, compare it with
  `NativeStackLimit`, and refuse the push below it (`PushRefused`, the
  stack pointer given back first); its returns `add` it back; the cut
  (`cut.rs`) gives back every popped frame's area as its return would
  (`r[vm.machine.cut-pops-as-returns-pop]`). `FloatToTagged` emits
  `float_result` with `EdenFull` as an exit re-executing at its
  `program_counter` with the value described as its raw slot; a
  `FloatOperation` with `Float64` operands or result calls `emit_with`.
- [ ] **Step 7: The exit.** The exit stub hands `Leaf::MaterializeFrame`
  the cursor as its second operand; `materialize_frame` reads the raw
  slots; `materialize_innermost` gains a `raw_area: u64` operand too, the
  stack pointer the exit stub was jumped to with, under which the
  innermost frame's raw area lies intact while the stub's leaf calls run
  below it -- the stub resets the native stack only after both leaves
  returned; then, after the reset, `materialize_floats`.
- [ ] **Step 8: Run** the goldens of Step 1, the debugger test, every
  golden under the JIT and the `stress` group's `DEOPT`, `EXIT`,
  `OPTIMIZE` and `SWITCH` modes with `--only`; expected: pass.
- [ ] **Step 9: Rules.** In `docs/spec/vm-invariants.md`:
  `r[vm.machine.optimized-frame-is-interpreters]` names the third
  location, a raw slot whose value the exit writes before anything reads
  the frame; new `r[vm.machine.raw-area]` (where it lies, what reserves
  and frees it, the cut, that only the exit's walk reads it; detected by
  Step 1's goldens under `NS_NEXT_STRESS_DEOPT` and the replay of
  `verify_allocation`); `r[vm.machine.native-stack-room]` adds the
  prologue's check; `r[vm.machine.float-rows-as-leaf]` loses "never
  across a leaf call, an exit or a node's end" for "a double lives only
  in a float register or a raw slot, never in a frame word or an
  object's field".
- [ ] **Step 10: Gate and commit** `feat: keep floats unboxed across
  optimized code, in registers and the raw area`.

### Task 6: A loop's entry check and the way back in (N3's entry)

**Files:**
- Modify: `jit/optimizing/emit.rs` (`TaggedToFloat`, the poll entry's
  decode), `metadata.rs` (`Holds::Float`, `PollSource`),
  `jit/mod.rs` (`switch_refusal`)

**Interfaces:**
- Consumes: Task 3's `TaggedToFloat`; Task 5's raw slots.
- Produces: `Holds::Float` -- the frame word is a `SmallFloat64` or a
  boxed `Float`, checked by `switch_refusal` with the tag and the class
  word; `PollRestore` gains `decode: bool`, the restore decoding the
  frame word into its `FloatRegister` by `load_float` (which cannot fail
  once the fact held).
- `TaggedToFloat` emits `load_float` accepting `Float` only, its decline
  a trap at the loop head's program counter, counted as every trap and
  retired by the copy's version as every repeated trap is.

- [ ] **Step 1: Failing goldens** under `goldens/runtime/optimizer/`:
  `a_loop_accumulator_started_by_an_integer_traps_once.ns` (`sum := 0.
  1 to: 1000 do: [:index | sum := sum + 0.5]`, then the same method
  called with `0.0`), output the interpreter's;
  `a_float_loop_entered_by_on_stack_replacement.ns` (a long first run
  switching in at the loop head with a `Float` accumulator);
  `a_float_loop_left_at_a_poll_and_entered_again.ns` (a loop with a
  safepoint requested inside, `NS_NEXT_STRESS_EXIT` style, by an
  allocation that fills eden). `rules =
  ["vm.machine.switch-into-optimized-code", "vm.machine.back-into-optimized-code"]`.
- [ ] **Step 2: Run** them with `--trace=osr,optimize,deoptimize` and
  check the trace shows the switch, the poll's re-entry and the single
  trap; expected before Step 3: no switch (the poll has no entry).
- [ ] **Step 3: Implement** `Holds::Float`, the decode, the entry check.
- [ ] **Step 4: Run** them and the `SWITCH` and `EXIT` stress modes;
  expected: pass, and the trace shows the entry.
- [ ] **Step 5: Rules** `r[vm.machine.switch-into-optimized-code]` and
  `r[vm.machine.back-into-optimized-code]` name the float fact; gate,
  commit `feat: enter a float loop's optimized code with its
  accumulators decoded`.

### Task 7: The mixed `IntegerBinary`'s two ways (issue 75)

> **Dropped on 2026-12-08, with the user.** The implementer found that a
> merge at the instruction after the send removes no tag test and that
> the mixed node is one shape of a general cause -- a value's kind lost
> where a fast path meets its taken fallback. That cause is solved by
> splitting, a stage of its own after this one (issue 75's body).

**Files:**
- Modify: `jit/optimizing/build.rs` (the `IntegerOrMixedFloat` arm),
  `graph.rs`, `represent.rs`, `emit.rs` (`emit_mixed_paths`)

**Interfaces:**
- The `mixed` operation becomes a `FloatOperation` node on a block of its
  own, entered from the `IntegerBinary`'s decline where the receiver is
  a `SmallInteger` and the argument is not, its result `Float64`; the
  two ways meet in a phi at the instruction after the send. The fast
  way's value keeps `ValueKind::SmallInteger`; the phi is `Tagged` with
  kind `Unknown`, and a use on the fast way alone (before the merge)
  tests no tag.
- `IntegerBinary::mixed` is removed; `ValueKind::of_operation` no longer
  needs the `mixed` exception (`graph.rs:711-717`).

- [ ] **Step 1: Failing test** in `build.rs`'s tests:
  `a_mixed_operation_s_fast_way_keeps_its_kind` -- `(a + b) + 1` with a
  site that saw a `SmallInteger` and a `Float` argument: the inner sum's
  value on the fast way has kind `SmallInteger`, and the outer
  `IntegerBinary`'s left operand there is tested for no tag.
- [ ] **Step 2: Run** it; expected: fail.
- [ ] **Step 3: Implement**; the mixed path's eden-full exit is
  `FloatToTagged`'s now.
- [ ] **Step 4: Run** it, the mixed goldens under
  `goldens/library/number/` and the `optimizer` goldens; expected: pass.
- [ ] **Step 5: Measure** Sieve and the mixed microbenchmarks against
  the commit before (`measuring-performance`); record the numbers in
  issue 75's `### Resolution` and close it. Gate, commit `perf: keep a
  mixed operation's fast way a known SmallInteger (issue 75)`.

### Task 8: Differential number tests and the representation verifier at every pass

**Files:**
- Create: `crates/ns-runtime/tests/number_differential.rs`
- Modify: `jit/optimizing/verify.rs` (run `check_representations` after
  every pass that rewrites the graph)

**Interfaces:**
- The test generates, from a fixed seed, Newspeak methods of 2 to 6
  arithmetic operations (`+ - * / < = sqrt negated abs floor
  asFloat`) over operands drawn from `SmallInteger` at 0, ±1, ±2^59,
  ±(2^60 - 1), `LargeInteger` at ±2^60, ±2^63, ±2^64, `SmallFloat64` at
  its bounds (exponents 897 and 1151), boxed `Float`s just outside them,
  ±0.0, the infinities and a NaN; each method run 3000 times in a loop
  under `NS_NEXT_STRESS_OPTIMIZE` and once with `NS_NEXT_NO_JIT=1`, the
  printed results compared line for line.

- [ ] **Step 1: Write the test**, 200 generated methods; `// spec:
  vm.machine.float-rows-as-leaf`, `semantics.number.exact`.
- [ ] **Step 2: Run** `cargo nextest run -p ns-runtime
  number_differential`; expected: pass. A failure is a defect of this
  branch, fixed before the commit.
- [ ] **Step 3: Gate, commit** `test: compare optimized and interpreted
  arithmetic at the numbers' bounds`.

### Task 9: The stage measured, documented and closed

**Files:**
- Modify: `docs/design/execution.md` ("Numbers" rewritten as built, a
  new "What unboxed floats moved", the stage list's 5 built, "Floats in
  machine code"'s sentence "Stage 5 makes the node's ends conversions"),
  `docs/ROADMAP.md` (step 9: stages 1 to 3, 5 and 6 built),
  `docs/PROGRESS.md` (an entry), `docs/OPEN-WORK.md`,
  `docs/issues/0046-…md` (closed), `CLAUDE.md` (the `ns-runtime` entry:
  the representations, the raw area on the native stack, the float
  register class)

- [ ] **Step 1: Measure** (`measuring-performance`) `master` against the
  branch: every Are We Fast Yet program and `benchmarks/micro`, release
  builds, the skill's protocol; NBody, Mandelbrot and CD are where the
  gain is expected. A slowdown beyond noise anywhere is diagnosed and
  fixed before the next step.
- [ ] **Step 2: Write** the numbers into "What unboxed floats moved",
  the design in the present tense, and close issue 46 with its
  `### Resolution` and `### Rationale`.
- [ ] **Step 3: `cargo xtask issues --check`, `cargo xtask spec`**, gate,
  commit `docs: unboxed floats built and measured (issue 46)`.
