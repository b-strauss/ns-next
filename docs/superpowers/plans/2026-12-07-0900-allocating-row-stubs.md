# Allocating row stubs: `Array`, `Array new:` and `String`'s `,` in machine code

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `Array new: n` and `aString , anotherString` run in machine code
without a leaf call wherever the leaf would only allocate and copy -- the
send of a builtin class's name, the allocation and the concatenation --
closing issues 83 and 84 and the builtin-class part of issue 69.

**Architecture:** A table of every builtin class's class word among the
machine words, rewritten after every collection as the class words are
today, lets machine code answer a builtin class's accessor itself: a stub
per builtin class in baseline code, a node that loads the word in
optimized code. Two new row stubs, `ArrayNew` and `StringConcatenate`,
allocate in eden as a `Float` row's box does and decline to the row's
mirror method stub for every case they do not take; an `Array new:` is
also a node in optimized code, a `,` is sent there through its cell to
the row stub.

**Tech Stack:** Rust 1.100, `crates/ns-runtime` (`jit/`, `heap/`,
`builtins/`), `crates/ns-assembler` only if an operation is missing.

**Spec:** the decisions below, taken with the user on 2026-12-06/07
after the research reported in this session; each task writes its part
into `docs/design/execution.md` and the rule
`r[vm.machine.row-stub-as-leaf]` of `docs/spec/vm-invariants.md`.

## Decisions (taken by the user)

- **E1** -- every builtin class's accessor (`MethodFastPath::BuiltinClass`)
  is answered in machine code, from a table of class words among the
  machine words: a stub per builtin class, a node in optimized code.
- **E2** -- `Array new:` allocates inline for a `SmallInteger` size from 0
  to 253 (one header word, no overflow word); every larger or other size
  goes to the leaf.
- **E3** -- optimized code expresses `Array new:` as an allocating node,
  shaped as `Node::FloatOperation`: its decline goes to `fallback` or a
  trap.
- **E4** -- the `,` stub takes all four width combinations (byte+byte,
  wide+wide, byte+wide, wide+byte), both operands of a string format, a
  result of at most 253 field words.
- **E5** -- the `,` stub copies with loops inline, a new macro-assembler
  idiom; no call.
- **E6** -- optimized code sends `,` through its cell to the row stub; no
  new node.

## Global Constraints

- Every `CLAUDE.md` invariant of "Machine code is a lowering of the
  interpreter's instructions" holds: a stub stores nothing before its
  last decline (`r[vm.machine.decline-before-write]`), allocates as the
  interpreter does (`r[vm.machine.allocation-as-interpreter]`), and its
  declines are the leaf's (`r[vm.machine.row-stub-as-leaf]`).
- No machine word lives in `Mutator` (`r[vm.machine.machine-words-outside-mutator]`);
  every class word is rewritten after every scavenge, compaction and
  move (`r[vm.machine.class-words-rewritten]`).
- No file under `jit/` but `macro_assembler.rs` names a register or an
  encoder; a new register need is a named role.
- Names written out; a new test names its rules (`// spec: …` above the
  `#[test]`); a new golden's `.toml` recorded with `NS_NEXT_NO_JIT=1`.
- `cargo xtask gates commit` before every commit that changes more than
  Markdown; commits are work in progress until the pull request's checks
  pass; nothing is pushed.

## Review Focus

1. **The last word of a concatenated String**: its unused units must be
   zero, or `=` and `hash` against a String the leaf made answer wrong at
   exit status 0. Task 4's test compares `=` and `hash` with a literal at
   every length modulo 8 and modulo 2.
2. **A receiver that is a subclass of `Array` or of `String`**: the stub
   must decline it exactly as the leaf does (issue 306's subclass of
   `String` included), so that `super new:` / `super ,` runs. Tasks 2 and
   4 test both.
3. **Eden full**: the stub declines having written nothing, the leaf
   allocates through the cold path. Tasks 2 and 4 test it as
   `a_float_boxed_with_eden_full_is_the_leaf_s` does.
4. **A future as the size or the argument**: the leaf's, seen through by
   `after_a_failed_leaf`. Tasks 2 and 4 test it.
5. **A builtin class word after a collection**: a stub or node answering
   a stale word answers a moved class. Task 1 tests an accessor after a
   full collection and under the move stress mode's reach.

---

### Task 1: The builtin class words and their stubs and node

**Files:**
- Modify: `crates/ns-runtime/src/heap/machine_words.rs` (new
  `MachineWord::BuiltinClassWord(BuiltinClass)`, indexes past the last
  used word, `WORD_COUNT` raised to cover `BuiltinClass::ALL.len()` more)
- Modify: `crates/ns-runtime/src/heap.rs` (`Heap::set_builtin_classes`)
- Modify: `crates/ns-runtime/src/interpreter/mod.rs`
  (`rewrite_machine_classes`)
- Modify: `crates/ns-runtime/src/jit/targets.rs`
  (`assemble_accessor_stubs`, `AccessorEntries::builtin_classes`)
- Modify: `crates/ns-runtime/src/jit/mod.rs` (`stub_entry`'s
  `BuiltinClass` arm, `JitState::stub_at`'s classification)
- Modify: `crates/ns-runtime/src/jit/optimizing/{build.rs,graph.rs,emit.rs,plan.rs}`
- Test: `crates/ns-runtime/tests/profile.rs`,
  `crates/ns-runtime/src/jit/inlining_tests.rs`,
  `goldens/runtime/jit/builtin_classes_in_machine_code.ns` + `.toml`

**Interfaces:**
- Produces: `MachineWord::BuiltinClassWord(BuiltinClass)` -- the class
  object of that builtin as the word an object's class word stores;
  `Heap::set_builtin_classes(&mut self, classes: &[ClassReference<'gc>])`,
  indexed by `BuiltinClass as usize`;
  `MacroAssembler::load_builtin_class(&mut self, destination: Register, class: BuiltinClass)`;
  `Node::BuiltinClass { value: ValueId, class: BuiltinClass }`, a simple
  node; `Expressed::BuiltinClass(BuiltinClass)`.
- The words `ArrayClass` and `FloatClass` are replaced by
  `BuiltinClassWord(Array)` and `BuiltinClassWord(Float)` (their header
  words stay), so that no class has two words; the closure's and the
  future's class words stay as they are, since their setters decide
  more than the class.

- [ ] **Step 1: Write the failing tests**
  - `tests/profile.rs`: `builtin_class_accessors_call_no_leaf` -- a loop
    sending `Array`, `String` and `Float` from a program class, run hot,
    the profile counts no `Leaf::Act` call at those sites (copy
    `sizes_and_string_elements_call_no_leaf`'s shape).
  - `src/jit/inlining_tests.rs`: `a_builtin_class_accessor_is_expressed`
    -- the optimized graph of a method answering `Array` holds a
    `Node::BuiltinClass { class: BuiltinClass::Array, .. }` and no send.
  - golden `goldens/runtime/jit/builtin_classes_in_machine_code.ns`: every
    builtin class a program can name by `Object`'s accessors, compared
    with `==` against the class of an instance (`Array new: 0` class,
    `'' class`, `1.5 class`, `3 class`, …) before and after a full
    collection forced through allocation, printed; `rules =
    ["vm.machine.class-words-rewritten"]`.
- [ ] **Step 2:** Run `cargo nextest run -p ns-runtime -E 'test(builtin_class)'`;
  the profile and inlining tests fail (`Leaf::Act` counted; no node).
- [ ] **Step 3: Implement.** One stub per `BuiltinClass::ALL` entry,
  shaped as the getters: `enter_called`, `load_builtin_class(leaf_result,
  class)`, `return_`. `stub_entry` answers it for
  `MethodFastPath::BuiltinClass(class)`; the doc comment of
  `assemble_accessor_stubs` loses "a builtin class's accessor" from the
  leaf stub's list. `rewrite_machine_classes` writes every builtin's word.
  `Laying::expressed` answers `Expressed::BuiltinClass` for
  `AlwaysInlined::BuiltinClass`; the node loads the word.
- [ ] **Step 4:** Run the tests of step 2 and `cargo xtask gates commit`;
  all pass.
- [ ] **Step 5: Document.** `execution.md`, "Inlining" (a builtin class's
  accessor is expressed) and "The machine words" (the table); issue 69's
  text loses the builtin class's accessor (it stays open for the rest);
  `CLAUDE.md`'s stub list names the builtin class stubs.
- [ ] **Step 6: Commit** `perf: answer a builtin class's accessor in machine code`.

### Task 2: The `ArrayNew` row stub

**Files:**
- Modify: `crates/ns-runtime/src/builtins/primitive.rs` (`RowStub::ArrayNew`;
  the row `arrayClass:new:ifFail:` becomes `stubbed(…, RowStub::ArrayNew)`)
- Modify: `crates/ns-runtime/src/jit/macro_assembler.rs`
  (`allocate_nil_array`)
- Modify: `crates/ns-runtime/src/jit/targets.rs` (`emit_row_stub`'s arm)
- Modify: `docs/spec/vm-invariants.md` (`r[vm.machine.row-stub-as-leaf]`'s
  clause for `ArrayNew`)
- Test: `crates/ns-runtime/tests/jit.rs`, `crates/ns-runtime/tests/profile.rs`,
  `goldens/runtime/jit/array_new_in_machine_code.ns` + `.toml`

**Interfaces:**
- Consumes: `MachineWord::BuiltinClassWord(BuiltinClass::Array)` (Task 1),
  `MachineWord::ArrayHeader`, `bump_allocate` with `ObjectSize::Register`,
  `nil_fill_block`.
- Produces: `MacroAssembler::allocate_nil_array(&mut self, class: Register,
  size: Register, result: Register, scratch: [Register; N], decline: Label)`
  -- jumps to `decline` with nothing written unless `class` is the word of
  `BuiltinClassWord(Array)`, `size` a `SmallInteger` from 0 to
  `MAX_INLINE_ARRAY_ELEMENTS` (253, `pub(crate) const` in
  `macro_assembler.rs`, derived from the header's word-count overflow
  mark, one word for the class word) and the bump fits; otherwise answers
  the nil-filled `Array` in `result` and counts it in
  `MachineAllocations`. Task 3 calls it.

- [ ] **Step 1: Write the failing tests**
  - `tests/jit.rs`: `array_new_answers_as_the_leaf_at_every_bound`
    (`// spec: vm.machine.row-stub-as-leaf`) -- run hot under the JIT and
    under `NS_NEXT_NO_JIT`, the same answers or errors for sizes 0, 1,
    253, 254, 4,090, -1, `SmallInteger maxVal`, a `LargeInteger`, `1.5`,
    `nil`, a resolved and an unresolved future; each `Array`'s `size` and
    every element `nil`.
  - `tests/jit.rs`: `array_new_with_eden_full_is_the_leaf_s` -- as
    `a_float_boxed_with_eden_full_is_the_leaf_s`.
  - `tests/jit.rs`: `array_new_of_a_subclass_is_the_leaf_s` -- `new:` sent
    to a program class whose superclass is `Array`, through the stub's
    cell, signals what the interpreter signals.
  - `tests/profile.rs`: `array_new_calls_no_leaf` -- `Array new: 10` in a
    hot loop, no `MirrorMethod` and no `Act` leaf call counted.
  - golden `array_new_in_machine_code.ns`, `rules =
    ["vm.machine.row-stub-as-leaf", "vm.machine.allocation-as-interpreter"]`.
  - `AUDITED_LEAF_ROWS` in `tests/jit.rs` updated for the row's new kind.
- [ ] **Step 2:** Run `cargo nextest run -p ns-runtime -E 'test(array_new)'`;
  the profile test fails.
- [ ] **Step 3: Implement** `allocate_nil_array` and the row's arm of
  `emit_row_stub`: receiver from `callee_receiver`, size from argument
  slot 0, answer in `leaf_result`, decline to `fallback`. Borrow the roles
  the `Integer` arm borrows if the three scratch registers do not
  suffice. Add the clause to `r[vm.machine.row-stub-as-leaf]`.
- [ ] **Step 4:** Run step 2's tests and `cargo xtask gates commit`; all
  pass.
- [ ] **Step 5: Document.** `execution.md`, "Floats in machine code"'s
  list of stubbed rows and "What the profile's findings moved";
  `CLAUDE.md`'s row stub list.
- [ ] **Step 6: Commit** `perf: allocate an Array new: in a row stub`.

### Task 3: `Array new:` as an optimized node

**Files:**
- Modify: `crates/ns-runtime/src/jit/optimizing/{graph.rs,build.rs,plan.rs,emit.rs}`
- Test: `crates/ns-runtime/src/jit/inlining_tests.rs`, `crates/ns-runtime/tests/jit.rs`

**Interfaces:**
- Consumes: `MacroAssembler::allocate_nil_array` (Task 2),
  `Node::BuiltinClass` (Task 1).
- Produces: `Node::NewArray { program_counter: u32, destination_register: u16,
  value: ValueId, class: ValueId, size: ValueId, fallback: Option<BlockId> }`,
  its doc comment `Node::FloatOperation`'s rule; `Expressed::NewArray`,
  expressed only where `checks` holds; listed in `plan::expressed` and
  named `new-array` in `AlwaysInlined::name`'s listing.

- [ ] **Step 1: Write the failing tests**
  - `inlining_tests.rs`: `array_new_is_expressed` -- a speculating copy of
    `^Array new: 10` holds `Node::BuiltinClass` feeding `Node::NewArray`
    and no send; a copy that speculates nothing sends it.
  - `tests/jit.rs`: `an_array_new_node_s_trap_deoptimizes_exactly`
    (`// spec: vm.machine.row-stub-as-leaf`) -- as
    `a_float_node_s_trap_deoptimizes_exactly`, the size turning to `-1`
    after the copy is installed; the error the interpreter raises.
- [ ] **Step 2:** Run them; they fail.
- [ ] **Step 3: Implement** the node through `allocate_nil_array`, the
  decline to `fallback` or a trap as `FloatOperation`'s.
- [ ] **Step 4:** Run step 2's tests and `cargo xtask gates commit`; all
  pass.
- [ ] **Step 5: Document** `execution.md`, "Inlining": `Array new:`
  among the expressed rows.
- [ ] **Step 6: Commit** `perf: express Array new: as an optimized node`.

### Task 4: The `StringConcatenate` row stub

**Files:**
- Modify: `crates/ns-runtime/src/heap/machine_words.rs`
  (`MachineWord::ByteStringHeader`, `MachineWord::WideStringHeader`)
- Modify: `crates/ns-runtime/src/heap.rs`, `interpreter/mod.rs` (set with
  the class words)
- Modify: `crates/ns-runtime/src/builtins/primitive.rs`
  (`RowStub::StringConcatenate`; the row `string:concatenate:ifFail:`
  stubbed)
- Modify: `crates/ns-runtime/src/jit/macro_assembler.rs`
  (`concatenate_strings`, `copy_units`)
- Modify: `crates/ns-runtime/src/jit/targets.rs`
- Modify: `docs/spec/vm-invariants.md`
- Test: `crates/ns-runtime/tests/jit.rs`, `crates/ns-runtime/tests/profile.rs`,
  `goldens/runtime/jit/string_concatenation_in_machine_code.ns` + `.toml`

**Interfaces:**
- Consumes: `BuiltinClassWord(BuiltinClass::String)` (Task 1),
  `load_object_header`, `branch_on_string_format`, `count_code_points`,
  `bump_allocate` with `ObjectSize::Register`.
- Produces: `MachineWord::ByteStringHeader` / `WideStringHeader` -- the
  header of a byte or wide `String` of no words and no unused units,
  guarding on `String`'s dispatch id; the stub adds the word count and
  the unused units. `MacroAssembler::concatenate_strings(&mut self,
  receiver: Register, argument: Register, result: Register, scratch: …,
  decline: Label)` -- declines with nothing written unless both are of a
  string format (the class unread, as the leaf) and the result needs at
  most 253 field words (2,024 byte units, 506 wide units) and the bump
  fits; the result is a `String` whose width is wide exactly when either
  operand is, every field word written, the last word's unused units
  zero.

Copy rule (E5): the receiver's words are copied word by word when the
result has its width; every other unit -- the argument's, and any unit
widened from a byte -- is copied unit by unit (load `Byte` or `Word32`,
store at the result's width); the result's last word is zeroed before
the copy so that its unused units are zero.

- [ ] **Step 1: Write the failing tests**
  - `tests/jit.rs`: `string_concatenation_answers_as_the_leaf_for_every_width`
    (`// spec: vm.machine.row-stub-as-leaf`) -- hot under the JIT and
    under `NS_NEXT_NO_JIT`: byte+byte, wide+wide, byte+wide, wide+byte;
    lengths 0 to 17 on each side; a Symbol receiver and a Symbol
    argument; results of 2,024 and 2,025 byte units, 506 and 507 wide
    units; each result `=` to and with the same `hash` as the literal
    of its text, and its `class` `String`.
  - `tests/jit.rs`: `string_concatenation_declines_as_the_leaf` -- a
    non-string argument (`1`, `nil`, an `Array`), a resolved and an
    unresolved future, a receiver of a program subclass of `String`
    (issue 306), eden full: the interpreter's answers and errors.
  - `tests/profile.rs`: `string_concatenation_calls_no_leaf`.
  - golden `string_concatenation_in_machine_code.ns`, `rules =
    ["vm.machine.row-stub-as-leaf", "vm.machine.allocation-as-interpreter"]`.
  - `AUDITED_LEAF_ROWS` updated.
- [ ] **Step 2:** Run `cargo nextest run -p ns-runtime -E 'test(string_concatenation)'`;
  the profile test fails.
- [ ] **Step 3: Implement** the headers, `copy_units`, `concatenate_strings`
  and the row's arm; the clause in `r[vm.machine.row-stub-as-leaf]`.
  Optimized code needs nothing (E6): its send reaches the stub through
  the cell.
- [ ] **Step 4:** Run step 2's tests and `cargo xtask gates commit`; all
  pass.
- [ ] **Step 5: Document** `execution.md`'s list of stubbed rows, "What
  the profile's findings moved"; `CLAUDE.md`'s row stub list.
- [ ] **Step 6: Commit** `perf: concatenate Strings in a row stub`.

### Task 5: Measure and close

- [ ] **Step 1:** Measure by the `measuring-performance` skill, release
  builds of `master` and the branch: Storage, DeltaBlue, CD, Havlak and
  the Splay driver, and one `--trace=profile` reading each, recording the
  leaf counts issue 83 and 84 name.
- [ ] **Step 2:** Write the readings into `execution.md`, "What the
  profile's findings moved"; close issues 83 and 84 (`filing-an-issue`),
  their resolution the stubs and the readings; update issue 15's
  measurement text and `docs/PROGRESS.md`.
- [ ] **Step 3:** `cargo xtask gates commit`; commit
  `docs: record the allocating row stubs' readings and close 83 and 84`.
