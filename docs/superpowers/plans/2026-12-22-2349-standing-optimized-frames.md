# Standing optimized frames, steps 3 to 7 — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Optimized frames stand while the collector, the unwinder and the debugger look at them and while a callee runs interpreted, hold their values in free slots, and lie with every other tier's frames on one stack of ns-next's own; arguments travel in registers, known callees are called directly, and methods whose blocks escape and `on:do:` and `ensure:` are inlined.

**Architecture:** Four parts on one branch, each measured before the next. Part A builds what needs no new stack: the rule for a variable's lifetime, one cursor every reader walks frames by, a description at every point of optimized code, and templates that take operands instead of register numbers. Part B turns the activation stack round and moves the return addresses and, on x64, the stack pointer onto it. Part C lets frames stand. Part D passes arguments in registers, calls directly and inlines escaping blocks and handlers.

**Tech Stack:** Rust 1.100.0, edition 2024; `ns-runtime` (`heap/`, `interpreter/`, `jit/`), `ns-memory`, `ns-assembler`; no new external dependency.

**Spec:** `docs/design/execution.md`, "Standing optimized frames": its ten decisions, "How the parts work together", "What it changes in the book", "Conditions" and steps 3 to 7 of "The order of building it". Issues 3, 10, 17, 82 and 444. Step 8, the second entry for raw floats, is not part of this plan; Task 36 makes the count it waits for.

**Working notes:** five investigation reports hold the functions and line numbers of every place a task touches, as of commit `8aea1792`. They lie on the development machine only, in `.temp/frame-evidence/plan-1` to `plan-5`, beside `decisions.md`; `.temp/frame-evidence/` is kept until the branch is merged. A brief names the sections its task needs. Where a report and the design disagree, the design holds.

## Global Constraints

- One branch for the whole plan, `feature/standing-frames`, created before its first commit, and one pull request, merged after Task 36 (decided with the user on 2026-12-22). The user has allowed pushing this branch and opening its pull request where the plan needs the checks (2026-12-22). Merging it, and pushing anything else, waits for the user's word.
- Before every commit that changes more than Markdown: `cargo xtask gates commit`; `cargo xtask gates memory` too where `crates/ns-memory` changes. The stress modes a task names run as `cargo xtask gates stress --only "stress <MODE>"`. `cargo xtask gates codegen` where a task says so.
- No interim mechanism: nothing is built that a later task takes away, but for what a task names as unused until its successor.
- What a program prints changes in Task 5 alone, as the rule there says. No other golden changes.
- A rule of the book changes in the commit that makes it untrue, and a new test names its rule in a `// spec:` line.
- `unsafe` only in `ns-memory`. No file under `jit/` but `macro_assembler.rs` names an architecture's registers.
- Both architectures change in the same commit. AArch64 runs only in the CI's macOS job, which a pull request starts. So at the end of Tasks 2, 12, 17, 26 and 35 the controller pushes the branch to its draft pull request, opened after Task 2, and what the checks find is fixed before the next task. Subagents never push.
- Every change holds under both lowerings, with `NS_NEXT_NO_JIT=1` and in a build without `cfg(ns_jit)`.
- Names written out, English, comments say why (`CLAUDE.md`, "Conventions"). Documents describe the current state.
- Timings from release builds only, by the `measuring-performance` skill. A slowdown the builds separate is diagnosed and fixed before the part is finished.

## Review Focus

1. A send whose `call` wrote a return address into the caller's window and was then refused, followed by a collection: no code address is ever traced as an object (Task 16, test 2).
2. An install or a `become:` in a callee while an optimized caller with an inlined scope stands: the scope's private and `super` sends go to the class of the time of the call (Task 22, test 5).
3. A copy freed under a standing frame, then a full collection, then the return: the ids, literals and applications the frame needs are still its own (Task 22, test 6).
4. `ensure:` left by `^`, `return:`, a second exception and the depth limit, with a collection inside its block: the block runs exactly once (Task 5, test 4; Task 34, test 3).
5. A recursion through compiled and interpreted methods in turn, to the depth limit, on a thread with little stack: the program gets its error, the process does not die (Task 23, test 3).

---

# Part A: The groundwork

### Task 1: The nightly collect run in two jobs

**Files:**
- Modify: `xtask/src/main.rs` (the run of one suite behind `--only`, `run_stress_suites`), `.github/workflows/stress.yml` (the three matrices), `docs/design/README.md` ("The gates in the CI"), `CLAUDE.md` ("The gates", `--only`), `docs/issues/0446-*.md`

**Interfaces:**
- Produces: the labels `stress COLLECT 1/2` and `stress COLLECT 2/2`, each passing `--partition hash:<part>/2` to nextest; `stress COLLECT` runs the whole suite as today, and so do the group `stress` run whole and a pull request's `stress-optimized`.

- [ ] **Step 1: Write the failing tests** in `xtask/src/main.rs`:
  1. `half_a_stress_run_partitions_the_suite`: the arguments of `stress COLLECT 1/2` are those of `stress COLLECT` plus `--partition hash:1/2`.
  2. `an_unknown_part_is_refused`: `stress COLLECT 3/2` and `stress MOVES 1/2` are refused naming the label.
  3. `the_stress_workflows_run_every_stress_run`: a matrix that holds a mode's parts holds all of them and not the whole.
- [ ] **Step 2: Run** `cargo nextest run -p xtask`. Expected: FAIL.
- [ ] **Step 3: Implement**, and in the three nightly matrices replace `COLLECT` with `COLLECT 1/2, COLLECT 2/2`. The corpus under COLLECT runs in the first part only.
- [ ] **Step 4: Run** the tests (PASS), then list both halves (`cargo nextest list` with the same arguments): together they are the whole suite, and neither holds more than 55% of it.
- [ ] **Step 5: Commit:** `ci: the nightly collect run is two jobs a platform`.

### Task 2: The trial's open conditions

**Files:**
- Modify: `crates/ns-memory/tests/own_stack.rs`; create `crates/ns-memory/tests/own_stack/x64.rs`, `aarch64.rs`, `posix.rs`
- Modify: `docs/design/execution.md` ("Conditions")

**Interfaces:**
- Produces: the verdict Part B starts from. The AArch64 code under test keeps `sp` on the thread's stack, addresses its frames through `x19`, stores `x30` at the frame's return word and loads it before `ret`.

- [ ] **Step 1: Split** the architecture's part from the general tests, so that the general ones run on x64 everywhere and on AArch64 on Linux and Apple.
- [ ] **Step 2: Write the tests:**
  1. `a_frame_is_returned_into_after_its_entry_ended` (every system): code entered once lays a frame, stores its return address in it and leaves for Rust with the frame standing; a second `CodeZone::enter` loads the stored address and jumps to it; the frame answers its own word. The same with 8 frames left standing and returned into one after another, and with a leaf that uses the thread's stack in between.
  2. `a_signal_on_an_alternate_stack_leaves_the_own_stack_alone` and `a_signal_on_the_own_stack_returns_to_the_code` (x64, unix): `pthread_kill` from a second thread while the code loops; the first with `SA_ONSTACK`, the second without. The handler records a local's address; the code answers right, and the second prints how far below the stack pointer the local lay and holds it under 64 KiB.
  3. `a_signal_leaves_the_own_stack_alone` (AArch64, unix), without `SA_ONSTACK`.
  4. `a_fault_on_the_own_stack_ends_the_process` for unix, in a child: a read of address 0 and a push past the end each end by SIGSEGV or SIGBUS.
  5. `a_backtrace_in_a_leaf_ends`: `Backtrace::force_capture` in a leaf returns.
- [ ] **Step 3: Run** `cargo nextest run -p ns-memory --test own_stack` here. Linux and macOS run in the pull request's checks.
- [ ] **Step 4: Write** what was found into "Conditions", and that AArch64 is covered once the macOS job has passed.
- [ ] **Step 5: Commit** (`commit`, `memory`): `test(memory): a frame is returned into after its entry has ended`.

If test 1 fails on any system, the controller stops: decision 3's calls into the interpreter rest on it, and the user decides.

### Task 3: Where machine code does not run

**Files:**
- Modify: `crates/ns-runtime/build.rs` (`has_a_back_end`), `crates/ns-runtime/src/jit/mod.rs` (`jit::available`), `crates/ns-memory/src/platform/` (posix, windows), `crates/ns-cli/src/main.rs`, `docs/design/execution.md` ("The foundation and the one extension point", "Conditions"), `CLAUDE.md` (`ns-runtime`'s targets)
- Test: `crates/ns-memory/src/shadow_stack.rs` (new), `crates/ns-cli/tests/shadow_stack.rs` (new)

**Interfaces:**
- Produces: `ns_memory::shadow_stack::refuses_rewritten_returns() -> bool`: Linux x86_64 by `arch_prctl(ARCH_SHSTK_STATUS)`, Linux AArch64 by `prctl(PR_GET_SHADOW_STACK_STATUS)`, any active one; Windows by `GetProcessMitigationPolicy`, the strict mode only; `false` elsewhere and where the kernel does not know the call.

- [ ] **Step 1: Write the tests:** `a_process_started_as_usual_has_no_strict_shadow_stack`; Windows, in a child created with the strict policy: `under_a_strict_shadow_stack_a_program_runs_interpreted`, whose output is the program's, whose standard error is exactly one line naming the shadow stack, and which counts no compile in a second run with `--jit-statistics`, skipped with a printed reason where the processor has none; `the_executables_are_not_marked_for_a_shadow_stack`, which reads the built `ns-next`'s PE debug directory for `CETCOMPAT` or its ELF note `.note.gnu.property` for `SHSTK` and `GCS`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement**; macOS on x86_64 sets no `cfg(ns_jit)`. **Step 4: Run:** PASS; `cargo clippy -p ns-runtime --target aarch64-pc-windows-msvc` shows the build without a JIT still compiles.
- [ ] **Step 5: Commit** (`commit`, `memory`): `feat: a strict shadow stack and macOS on x86_64 run interpreted`.

### Task 4: What a body still needs, computed

**Files:**
- Modify: `crates/ns-runtime/src/bytecode/leftovers.rs`, `bytecode/leftovers/tests.rs`
- Modify: `crates/ns-runtime/core-library/Kernel.ns` (`WeakMap>>at:`, `removeKey:`), `crates/ns-runtime/tests/fixtures/golden-image.bin`

**Interfaces:**
- Produces: `leftovers::dead_before(code: &CompiledCode, retaining: bool) -> DeadSets`, answering for each program counter the ranges of registers no path reads before writing them, or that are tainted, or outside their inlined lifetime. `retaining` is the form for an activation whose `retains_registers` flag is set: it keeps every register a by-reference block names. Unused until Task 5.

Kept in both forms, stated here once: every register of a body with an `unwind_marker` that Rust reads (its arguments, `handlerActive`, `complete`); the arguments of a factory body until its `InitializeInstance`; argument 0 of `Object>>doesNotUnderstand:`.

- [ ] **Step 1: Commit first and alone** the library's fix: both methods read the key after the value, so that the entry's key lives until the value is out. Golden `goldens/library/weak/a_weak_map_answers_a_key_read_last_in_the_call.ns`. `fix(library): a weak map keeps the key it is asked for until it answers`.
- [ ] **Step 2: Write the failing tests:** an oracle that decides each register by walking every path of a small body, and `the_needed_registers_agree_with_the_oracle` over the crafted bodies and every golden's bodies in both lowerings; one test each for a loop's variable, a setter's value read after the send, a captured variable, a vector, an inlined block's temporaries, the three exemptions, and `retaining`; `a_crafted_body_s_cost_stays_within_the_bound`, by the counting way `the_flat_worst_case_stays_within_the_bound` uses.
- [ ] **Step 3: Run:** FAIL. **Step 4: Implement** as a backward pass over `successors`, `registers_read` and `register_written`, two passes a loop nest, bounded as `PENDING_LIMIT` bounds the forward one; past the bound the answer is "nothing is dead but what the forward pass says". `check`'s refusals stay as they are.
- [ ] **Step 5: Run:** PASS. **Commit:** `feat(runtime): what a body still reads of its registers`.

### Task 5: A variable keeps its object until its last read

**Files:**
- Modify: `crates/ns-runtime/src/heap.rs` (`trace_stack`, `FrameWindow`, `divorce`, `suspend_activations`), `bytecode.rs` (the sets a body keeps), `jit/optimizing/snapshot.rs`, `graph.rs`, `liveness.rs`, `metadata.rs`, `debugger/mod.rs` (`attach_debugger`), `debugger/stack.rs`, `interpreter/unwind.rs` (`restart_frame`)
- Modify: `docs/spec/runtime.md` (new `r[runtime.memory.variable-lifetime]` beside `r[runtime.memory.weak]`), `docs/spec/vm-invariants.md` (`r[vm.activation.dead-registers-nilled]`, `r[vm.activation.debugger-reads-no-dead-register]`), `docs/design/memory.md` ("What the collector traces"), `compiler.md` ("What a callee leaves"), `debugger.md`
- Modify: the five goldens below; create goldens under `goldens/runtime/lifetime/`

**Interfaces:**
- Consumes: `leftovers::dead_before`.
- Produces: `CompiledCode::dead_before(program_counter: u32, retaining: bool)`, which every reader asks in place of `tainted_before`; `Interpreter::keeps_every_variable(&self) -> bool`, set by `attach_debugger` and never by a stress mode.

The rule is decision 8's text. A callee's argument and its sender's slot are one word, which is dead only where neither needs it: `trace_stack` carries the callee's dead arguments to the sender and decides them there.

- [ ] **Step 1: Write the failing tests:**
  1. Goldens, both lowerings, each holding its object by a `WeakArray` and collecting: an argument, a temporary, a loop's variable and a vector's variable are gone after their last read; `self`, a running block's captured value and a value a setter answered are not.
  2. The same goldens' outcome under `NS_NEXT_NO_JIT=1`, OPTIMIZE and COLLECT.
  3. `retry_after_a_collection_finds_its_arguments`.
  4. `an_unwind_block_runs_once_with_a_collection_inside`, for `ensure:` and `ifCurtailed:`, by `^`, `return:` and the depth limit.
  5. `tests/debugger.rs`: `a_variable_past_its_last_read_is_shown_under_a_debugger`; `a_debugger_attached_in_a_run_shows_a_dropped_variable_as_not_available`; `a_frame_without_an_argument_refuses_a_restart`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement.** Attaching throws out all optimized code (`invalidate_all_optimized`) and clears every body's sets.
- [ ] **Step 4: Bring the five goldens up to the rule.** `a_weak_array_forgets_an_object_after_a_collection`, `a_weak_array_answers_its_size_and_elements` (`goldens/library/weak/`), `a_float_a_weak_array_holds_lives_through_a_loop`, `a_float_two_variables_hold_is_one_float`, `a_float_stored_and_then_weakly_stored_is_one_float` (`goldens/runtime/optimizer/`) each read the variable once more after the collection, and their recorded output stays. No recorded output is changed.
- [ ] **Step 5: Run** the suite; stress COLLECT, SCAVENGE, MOVES, SUSPEND, OPTIMIZE, DEOPT, PAUSE, STEP, NO_JIT.
- [ ] **Step 6: Commit:** `feat(runtime): a variable keeps its object until its last read`.

### Task 6: One cursor over frames

**Files:**
- Create: `crates/ns-runtime/src/heap/walk.rs`
- Modify: `heap.rs`, `heap/reclaim.rs`, `interpreter/unwind.rs`, `interpreter/mod.rs`, `interpreter/checked.rs`, `builtins/activation.rs`, `debugger/{stack,evaluation,unwinding,stepping,memory,exceptions}.rs`, `jit/{mod,cut,materialize}.rs`, `vm.rs`

**Interfaces:**
- Produces, and every later task uses:

```rust
pub(crate) struct StackPosition(u32);          // words from the outermost end
pub(crate) struct PhysicalFrame(StackPosition); // its header; one or more scopes
pub(crate) struct ScopeCursor<'gc> { /* physical frame, scope in it */ }
pub(crate) enum Place {
    Tagged(StackPosition), Raw(StackPosition),
    ShadowOrRaw { tagged: StackPosition, raw: StackPosition },
    Constant(u64), Register(u8), FloatRegister(u8), Virtual(u16), Dead,
}
impl<'gc> ScopeCursor<'gc> {
    fn innermost(heap: &Heap<'gc>) -> Option<Self>;
    fn sender(self, heap: &Heap<'gc>) -> Option<Self>;
    fn code(&self, heap: &Heap<'gc>) -> Rc<CompiledCode>;
    fn program_counter(&self, heap: &Heap<'gc>) -> u32;
    fn place(&self, heap: &Heap<'gc>, register: u16) -> Place;
    fn unwind_marker(&self, heap: &Heap<'gc>) -> Option<UnwindMarker>;
}
impl<'gc> Heap<'gc> { fn lies_above(&self, frame: ActivationReference<'gc>, floor: StackPosition) -> bool; }
```

Today every frame is the interpreter's, so `place` answers `Tagged` or `Dead` alone. No behaviour changes.

- [ ] **Step 1: Write the tests** in `heap/walk.rs`: the cursor visits a stack built by hand innermost first, across suspended frames, and answers each register's place; `lies_above` at, above and below a floor.
- [ ] **Step 2: Implement**, and move every reader of report 3's table 1.3 onto it. Afterwards no file but `heap.rs`, `heap/frames.rs` and `heap/walk.rs` compares two stack offsets or follows a `CALLER` word: a test in `crates/ns-runtime/tests/` greps for `caller_offset_of`, `activation_position` and `.offset <`, as `jit_architecture_split.rs` does for registers.
- [ ] **Step 3: Run** the suite; `cargo xtask gates codegen`; stress SUSPEND, STEP, PAUSE, COLLECT.
- [ ] **Step 4: Commit:** `refactor(runtime): every reader of frames walks them by one cursor`.

### Task 7: A description at every point

**Files:**
- Create: `crates/ns-runtime/src/jit/optimizing/description.rs`
- Modify: `jit/optimizing/metadata.rs`, `emit.rs` (`site_of`), `jit/mod.rs` (`OptimizedMetadata`)

**Interfaces:**
- Produces: `Descriptions`, one a copy, offsets relative to the body's start:
  - `fn tagged_slots(&self, return_offset: u32) -> Option<SlotMap<'_>>`: a bitmap from a pool in which equal ones are stored once;
  - `fn point(&self, return_offset: u32) -> Option<Point>`: `Point { result: ResultKind, scopes: Vec<ScopeDescription>, objects: Vec<VirtualObject> }`, innermost first;
  - `ScopeDescription { scope: u16, program_counter: u32, resumes: Resumes, receiver: Place, guard: Option<StackPosition>, protected: Vec<ProtectedScope>, registers: Vec<(u16, Place)> }`; `protected` stays empty until Task 34; a register not named is dead;
  - `VirtualObject::Block { code_id, home: u16, copied: Vec<Place> }`.
- Encoding: a call map sorted by return offset, and a stream of variable-length numbers in which an equal scope record is stored once.

- [ ] **Step 1: Write the failing tests:** `a_description_reads_back_as_it_was_written` over generated points, seeded and printed (the `generating-test-inputs` skill; nothing generated is committed); `every_call_poll_trap_and_exit_of_every_golden_body_has_a_description`; `a_caller_s_record_is_stored_once`; `a_description_lists_the_registers_the_rule_keeps_and_no_other`, against `CompiledCode::dead_before`, captured values of an inlined block included.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement** for today's layout: a register's word is its tagged slot. `metadata::replay` checks the decoded form.
- [ ] **Step 4: Run:** PASS; stress OPTIMIZE, DEOPT, SWITCH. Record the descriptions' bytes against the code's bytes over the Are We Fast Yet programs in the commit message.
- [ ] **Step 5: Commit:** `feat(jit): optimized code describes every call, poll, trap and exit`.

### Task 8: The exit rebuilds from the description

**Files:**
- Modify: `jit/materialize.rs`, `jit/stubs.rs` (the exit stub saves every machine and float register), `jit/optimizing/emit.rs` (`trap_stores`, `trap_raw_stores` go), `jit/mod.rs` (`switch_into_optimized`, `EntryFacts`)

**Interfaces:**
- Consumes: `Descriptions::point`.
- Produces: `materialize::rebuild(mutator: &mut Mutator<'gc>, frame: PhysicalFrame, point: &Point, result: Option<Value<'gc>>) -> Resumption`: reads every place into a buffer, then writes the scopes as interpreter frames outermost first, boxes a raw value without a shadow once, makes the virtual blocks after their homes, stores the result last, and allocates without collecting. `EntryFacts` names (scope, register) instead of a physical word.

- [ ] **Step 1: Write the failing tests:** `a_rebuild_allocates_with_eden_full`; `a_float_in_two_registers_is_one_box_after_a_rebuild`; `a_block_names_the_home_rebuilt_before_it`; `a_trap_reads_values_from_machine_registers`; `a_switch_in_fills_every_kind_of_place`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement.** Every frame is still rebuilt at every exit.
- [ ] **Step 4: Run** the suite; stress DEOPT, EXIT, SWITCH, OPTIMIZE, COLLECT. **Commit:** `refactor(jit): an exit rebuilds its frames from their descriptions`.

### Tasks 9 to 11: Templates and leaves take operands

Three tasks of one form, each a commit with its own review:

| Task | Instructions | Leaves |
|---|---|---|
| 9 | `LoadLiteral`, `MakeVector`, `MakeArray`, `LoadVector`, `StoreVector`, `LoadEnclosingObject`, `InitializeSlot`, `InitializeSlotProvisionally`, `LoadOwnSlot`, `ReturnSlotIfFilled`, `AllocateInstance`, `CompleteInstance`, `CheckAppliedClause` | `step`, `own_slots`, `allocate` |
| 10 | every send, `InitializeInstance`, `InitializeSuperclass`, `InitializeAppliedLevel`, `Return`, `ImplicitReturn` | `initializer`, `decide_miss`, `act` |
| 11 | `SendMirror`, `NonLocalReturn`, `MakeFuture`, `ResolveFuture`, `LoadOuterLocal`, `StoreOuterLocal` | `mirror`, `mirror_method`, `forcing`, `divorce` |

**Files:**
- Modify: `jit/baseline.rs`, `jit/sends.rs`, `jit/closures.rs`, `jit/cut.rs`, `jit/leaves.rs`, `jit/materialize.rs` (`leaf_frame`, `sender_leaf_frame`), `jit/optimizing/emit.rs`

**Interfaces:**
- Produces: `Operands { reads: &[Operand], result: Option<Operand> }`, `Operand::{Slot(StackPosition), Register(Register)}`, passed by `BodyAssembler` to each template. A leaf takes the body, the program counter and operands, answers its result, and the template stores it. Baseline code passes its frame registers. `leaf_frame` and `sender_leaf_frame` go with their last user, in Task 11.

For each of the three:

- [ ] **Step 1: Write the failing tests:** for each instruction of the row, baseline and optimized code answer the interpreter's result with every operand in a slot no register names; `a_leaf_that_declines_leaves_every_operand_unchanged`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement.** A declining template has spoilt no operand's register (`r[vm.machine.decline-before-write]`).
- [ ] **Step 4: Compare the baseline code** of every golden body before and after through `--print-code`: it differs only where a leaf's result is now stored by the template.
- [ ] **Step 5: Run** the suite; `codegen`; stress JIT, EXIT, OPTIMIZE, and for Task 11 also BREAKPOINTS. **Commit:** `refactor(jit): <the row's family> take operands instead of register numbers`.

### Task 12: Part A measured

- [ ] **Step 1: Verify:** `cargo xtask gates benchmarks`. **Step 2: Time** every Are We Fast Yet program and the micro sources against `master`, three builds a side, by the `measuring-performance` skill; count scavenges and survivors for the effect of Task 5. **Step 3:** Diagnose and fix a slowdown. **Step 4: Write** the results into "What is measured, and what is not"; bring step 4's text of the order up to date; `docs/PROGRESS.md`. **Step 5:** a review of the whole part, its findings fixed, before the next part begins; the ledger says where the work stands.

---

# Part B: The one stack

**The layout**, *a* arguments, `F` the address of register 0, addresses falling:

```
        64 zero bytes above the outermost frame
F                 register 0, the caller's first slot
F - 8(a-1)        the last argument
F - 8a            RETURN_ADDRESS, header word 0
F - 8(a+1) ...    RECEIVER, CURRENT_CLASS, OPERAND, REIFIED, FLAGS, CODE, PROGRAM_COUNTER,
                  FEEDBACK_BASE, CALLER, CONTINUATION, GUARD, ENTERED_LEVEL, REGISTER_COUNT
F - 8(a+14) ...   copied values, temporaries, vector, scratch
                  raw area, optimized code only
F - extent        x64: the stack pointer while the body runs
```

Register *n* lies at `F - 8n`. Positions stay words from the outermost end, so only the mapping from a position to an address turns, and every comparison of positions keeps its meaning.

### Task 13: The stack grows downwards

**Files:** Modify `crates/ns-memory/src/{lib,page_map}.rs`; `crates/ns-runtime/src/heap/{frames,layout,world,machine_words}.rs`, `heap.rs`, `jit/{macro_assembler,sends,stubs,targets,closures,cut,leaves,materialize,baseline,mod}.rs`, `jit/optimizing/emit.rs`; `docs/design/memory.md` ("The cage"), `execution.md` ("Activations").

**Interfaces:**
- Produces: `Reservation::accessible_suffix`, a reservation committed and lent from its high end; `MachineWord::OrdinaryStackEnd`, now the lowest allowed address, with which the prologue compares `F - extent`.

- [ ] **Step 1: Write the failing tests:** `ns-memory`: a suffix grows, shrinks, and a read past its low end is refused; `ns-runtime`: `a_register_s_address_is_the_same_in_rust_and_in_machine_code`, for arguments, temporaries and an inlined scope. **Step 2: Run:** FAIL.
- [ ] **Step 3: Implement**, Rust and machine code in one commit. Every slice and every address in `heap.rs` follows and every sign in the JIT. `layout.rs` assigns its nibbles for a stack that is hot at its high end. Return addresses and raw areas stay on the thread's stack.
- [ ] **Step 4: Run** the suite; `codegen`, `memory`; stress MOVES, COLLECT, SUSPEND, OPTIMIZE, NO_JIT. **Commit:** `refactor(runtime): the activation stack grows downwards`.

### Task 14: The exit and the cut walk by frames

**Files:** Modify `jit/{materialize,cut,macro_assembler,closures,mod,stubs}.rs`.

**Interfaces:**
- Produces: `materialize::caller_of(callee: StackPosition, past_slots: bool, call: &ReturnCall) -> StackPosition`, both positions a frame's register 0, `past_slots` whether the callee is a block a closure stub laid past the send's slots, and `ReturnCall` carrying what the site's placement needs, so that a frame costs one lookup (a callee's header does not say which of a method, a block and a passed level's initializer it is, and a refused call has none: found in Task 14); `walk_exit` and `cut_frame` both use it. The return addresses are still read where they lie. `branch_on_stretch_entry` compares frames.

- [ ] Test: `the_walk_finds_every_frame_of_a_stretch`, with a block's shift, an initializer of a passed level and an inlined scope among them. FAIL, implement, PASS; stress EXIT, DEOPT. **Commit:** `refactor(jit): the exit and the cut walk by frames`.

### Task 15: A word for the return address

**Files:** Modify `heap/frames.rs`, `heap.rs`, `bytecode.rs`, `bytecode/compact.rs`, `image/{encode,decode}.rs`, `crates/ns-runtime/tests/fixtures/golden-image.bin`; `r[vm.activation.header-one-size]`, `r[bytecode.register.layout]`, `r[bytecode.register.argument-window]`; `docs/design/image-format.md`.

**Interfaces:**
- Produces: `frame_header::RETURN_ADDRESS = 0`, `HEADER_REGISTERS = 14`, `FORMAT_VERSION` one higher. The word is 0 where the frame's caller is interpreted, which is every frame until Task 16. The trace, suspension and the debugger skip it by position, whatever it holds.

- [ ] Tests: `the_header_is_fourteen_words_in_every_build`; `the_trace_skips_the_return_word`, with a word that would be a pointer in it; `an_image_of_the_old_version_is_refused`. FAIL, implement, PASS; profile `images`; stress WIDE, COLLECT. **Commit:** `feat(runtime): a frame's header has a word for its return address`.

### Task 16: The return addresses lie in the frames

One commit: call, return, prologue, entry, exit, cut, miss, stubs, raw area and leaf call must agree on where the address is.

**Files:** Modify `crates/ns-memory/src/{code_zone,native_stack}.rs` and `platform/posix.rs`, `crates/ns-assembler/src/{x64,aarch64}.rs`; `heap/frames.rs`, `heap.rs`, `jit/{macro_assembler,sends,stubs,targets,closures,cut,leaves,materialize,mod}.rs`, `jit/optimizing/emit.rs`; the remaining rules under decision 3 in "What it changes in the book"; `execution.md` ("The native stack carries the return addresses").

**Interfaces:**
- Produces: `BlockWord::LeafFrame`, the thread's stack pointer aligned once at the entry; `FrameStack::fault_room() -> usize`: 64 KiB, on Linux x64 the larger of that and `AT_MINSIGSTKSZ` + 128 + 16 KiB.

The mechanism:

- *x64.* A send sets the stack pointer to its last argument, calls, and sets it back to its extent. A leaf call loads `LeafFrame`.
- *AArch64.* `sp` stays on the thread's stack. The prologue stores `x30` into the word, the return loads it; `enter_called`, `return_` and `call_unentered` take the word's place as an operand.
- *The raw area* lies below the registers, and a callee of such a frame below it: `caller_link_word` allows a start past the top, and the trace skips the gap.
- *A refused send* leaves the address its `call` wrote in the caller's window: whoever answers "run the send again" nils that word.
- *An exit* writes 0 into the word of every frame it leaves to the interpreter.
- *The entry* checks both stacks, the frames and the fault room on the own one, the leaves' room on the thread's.
- *What goes:* `native_stack::machine_word`, `enter_at`, `leave_to`.

- [ ] **Step 1: Write the failing tests:**
  1. `a_body_entered_in_its_middle_stands_at_its_extent`, at a push, a loop head, a poll and after a send.
  2. `a_refused_send_leaves_no_code_address_in_a_register`: a refused push, a declined miss, a declined mirror row and a declined closure stub, each followed by a collection.
  3. `an_initializer_of_a_passed_level_returns_exits_and_collects`.
  4. `a_block_of_none_to_three_arguments_returns_exits_and_is_cut`, through each closure stub.
  5. `a_copy_with_a_raw_area_calls`: the callee exits, collects, returns non-locally past it, is refused and meets the depth limit; the doubles are the same bit for bit.
  6. `a_leaf_at_the_depth_limit_has_room_on_a_small_thread`.
  7. `an_entry_is_refused_where_either_stack_lacks_room`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement.** In a debug build the trace refuses a word inside the code zone's range.
- [ ] **Step 4: Run** the suite; `codegen`, `memory`; every stress mode. **Commit:** `feat(jit): machine code's frames and return addresses lie on one stack`.

### Task 17: Part B measured

- [ ] As Task 12, against Part A's head, with a microbenchmark of calls between small compiled methods, a deep recursion and the store-to-load collision check of `memory.md`. The stack pointer's two moves a call are the cost to look for, the shorter prologue the gain. Then the review of the part. This part is the one the macOS job matters most for: it moves AArch64's return addresses.

---

# Part C: Frames stand

**Blocks that read their method's registers by reference** (decided by the user, 2026-12-24). A conditional whose receiver is no Boolean makes such a block in compiled code: `test ifTrue: [count:: count + 1]` where `test`'s class defines `ifTrue:`. Leaving optimized code there made such a loop 5.7 times slower (0.075 s to 0.43 s). They keep reading by reference, bytecode and baseline code stay as they are, and the optimizer builds the rest of the scope twice from the making on: before it the variables are free, after it they lie in fixed tagged slots. The alternative, a second copy in the bytecode that reads a vector, left running code level but cost programs that never take a fallback 25 % more bytecode, 28 % more baseline code and about 1 ms a process. Tasks 20, 21, 22, 24, 24a and 32 build it.

### Task 18: Code that is left and code that is gone

**Files:** Modify `jit/mod.rs` (`InstalledBody`), `jit/zone.rs`, `heap/literal_rows.rs`; rule `r[vm.machine.code-ids-kept-with-code]`.

**Interfaces:**
- Produces: `BodyState::{Entrant, NotEntrant, Reclaimed}` for the flag `free`; `JitState::unlink(&mut self, body: BodyIndex, cause)`, after which nothing enters the body, its return sites, descriptions, code ids, applications and literals staying; `JitState::reclaim(&mut self, body: BodyIndex)`, which drops those and fills the bytes with stops at once; `Heap::standing_bodies(&self) -> Vec<BodyIndex>`, empty at every safepoint so far, so that `reclaim` follows `unlink` in the same call.

- [ ] **Step 1: Write the failing tests:** `an_unlinked_body_keeps_what_its_frames_need`: its ids, applications and literal rows survive a full collection until `reclaim`; `a_reclaimed_body_s_bytes_are_stops`; `the_holders_check_refuses_an_entry_into_an_unlinked_body`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement**; each reader of `free` asks either "entrant" or "not reclaimed", by report 3's list in 2.7. **Step 4: Run** the suite; stress ZONE, INVALIDATE, COLLECT. **Commit:** `refactor(jit): code is unlinked first and reclaimed when no frame needs it`.

### Task 19: A slide of the feedback sites rewrites the code

**Files:** Modify `jit/sends.rs`, `jit/zone.rs` (`free_code_of_moved_bases`), `jit/mod.rs`, `ns-assembler` (fixed-length displacements); `r[vm.machine.moved-base-frees-code]` becomes `r[vm.machine.moved-base-rewrites-code]`; `docs/design/dispatch.md` ("A moved family loses its machine code").

**Interfaces:**
- Produces: `SitePlace { offset: u32, kind: SitePlaceKind }`, a list a body; `JitState::rewrite_moved_bases(&mut self, slide: &SiteSlide)`.

- [ ] **Step 1: Write the failing tests:** `a_slide_of_the_sites_frees_no_code`: compiled and optimized bodies with inlined callees, a slide, no compile afterwards, every send's cell the right one; `the_check_finds_a_place_left_out`, with one place removed by a test seam. **Step 2: Run:** FAIL.
- [ ] **Step 3: Implement**, every place at a fixed length on both architectures; a debug build decodes every place after a slide and compares it with its base. **Step 4: Run** `codegen`; stress COLLECT, ZONE, CACHES. **Commit:** `perf(jit): a slide of the feedback sites keeps the machine code`.

### Task 19a: One closure body per block literal

**Files:** Modify `compiler/{lower,capture,control_flow,mod}.rs`, `bytecode.rs`, `bytecode/{compact,leftovers}.rs`, `heap.rs`, `heap/object.rs`, `interpreter/locals.rs`, `vm.rs` (`make_closure_into`), `jit/closures.rs`, `jit/optimizing/{snapshot,plan,build,metadata}.rs`, `jit/materialize.rs`, `image/{encode,decode,opcodes,inspect}.rs`, `shipped_code/{encode,decode}.rs`, `debugger/{evaluation,stack,stepping}.rs`, `debugger/metadata/`, `trace_events/names.rs`; the rules below; `docs/design/execution.md` ("Fallback blocks"), `compiler.md` ("Limits"); issue 380.

Decided by the user on 2026-12-24: a P1 bug older than the branch, cured here because Tasks 20, 21, 24 and 32 would otherwise be built for fallback frames named by reference, which the cure takes away.

**The cure:** a fallback closure keeps its maker's frame and names a second one, whose variables it uses, so that every access has depth 1 and one body a literal serves every maker. The work of a compile is bounded by the nesting depth, at most 128, times the source.

**Interfaces:**
- Produces: `CompiledCode::stands_in(&self) -> bool`, a fallback closure's body, a code kind of its own on the wire; `Heap::closure_variables_frame(closure) -> Option<FrameReference>`, a typed word only such a closure has: the frame that made it, or, made by a fallback body, that body's own; `Heap::frame_outward(frame) -> Option<FrameReference>`, one step out, counting no fallback body's frame. `closure_captured_frame` stays the maker.
- A fallback body lowers its arm as an inlined block of itself. Each literal is lowered once a family, in the context of the method's path, and shared. What a body past the register ceiling lowered is forgotten with its numbers.
- `outer_reach_of(instructions, stands_in)`: a fallback body passes a block's reach on undiminished, and is not marked for the blocks it makes.

- [ ] **Step 1: Write the failing tests:**
  1. `nested_conditionals_compile_one_body_a_literal`: issue 380's program at ten levels has 21 bodies; at 60 levels it compiles, is written into an image, loaded, listed and debugged, each within a count of steps.
  2. `every_maker_of_a_literal_makes_the_same_body`: in a debug build, over every golden.
  3. `a_fallback_block_shares_its_own_temporary_with_an_inner_one`: with the inner block kept and run after both returned; split, in a loop, and in a vector.
  4. `a_real_block_between_two_fallback_blocks_carries_what_the_inner_one_needs`.
  5. `a_step_over_in_a_fallback_block_stops_in_the_inner_one`, and a step out of the inner one stops in the outer.
  6. `a_body_too_large_gives_its_call_sites_back`: no two sends of the family share a number.
  7. `an_image_of_a_shared_body_keeps_it_shared`, the shipped code too; `an_image_whose_makers_disagree_is_refused`; `an_image_whose_closure_names_a_wrong_variables_frame_is_refused`.
  8. `an_evaluated_nested_fallback_block_reaches_the_stopped_frame`.
  9. `a_fallback_block_shows_the_temporaries_of_the_one_around_it`: stopped in the inner one, the debugger shows a temporary of the outer one that the inner does not use, read through the maker's frame and its metadata, as it does today.
  10. `many_literals_and_many_variables_compile_in_linear_steps`: counted steps at *n* and 2*n*. The enclosing layouts and name lists are shared, not cloned a literal.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement**; every walk over nested bodies visits a shared one once.
- [ ] **Step 4: Run** the suite, profile `images`; `codegen`; stress BREAKPOINTS, STEP, OPTIMIZE, SUSPEND, COLLECT. No golden's outcome changes. Regenerate `golden-image.bin`. **Step 5: Close** issue 380; **commit:** `fix(compiler): a block literal is compiled once however its conditionals nest`.

**Rules:** `r[vm.compiler.fallback-closure-by-reference]`, `r[vm.activation.outer-reach]`, `r[vm.compiler.reach-derived-never-read]`, `r[bytecode.instruction.make-closure]`, `r[bytecode.instruction.load-outer-local]`, `r[bytecode.instruction.store-outer-local]`, `r[bytecode.wire.call-sites]`, `r[bytecode.wire.tags]`, `r[image.verify.frames]`, and the image chapter's closure record.

### Task 20: A frame object of ten fields

**Files:** Modify `heap.rs` (`reify`, `divorce`, `suspend_activations`, `resume_activation`), `heap/object.rs` (`frame_field`), `jit/closures.rs`, `image/encode.rs`; rules `r[vm.activation.frame-object-full-register-file]`, `r[vm.activation.suspension-copies-registers]`, `r[vm.activation.divorce-on-pop]`; `docs/design/object-model.md`.

**Interfaces:**
- Produces: `reify` allocates `frame_field::COUNT` words, or every register where the activation retains registers. `MARRIED` while running: the stack offset in its low 32 bits, the distance of the scope's register 0 above them, 0 for the frame's own body. A suspension's row names a second object, an `Array` no program reaches, with the registers. An activation whose object was made without registers and which then makes a retaining block puts them into such an `Array` at its end, which `MARRIED` names in place of `true`; every reader of an ended activation's register takes both forms.

**For blocks that name their method's registers** (the decision before Task 18; "add" is meant beside what this task says):

**Interfaces**, add:
- The stack offset in `MARRIED` is the position of the activation's register 0; register *n* lies *n* words below it. An outer access reads no flags word.
- An activation whose by-reference registers do not lie at those positions has a negative `MARRIED`, naming a row of the side table, as a suspended one has: `StoredRegisters::{Suspended, Apart}`, each with the `Array` that holds them. `Heap::frame_activation` answers a frame whose row is `Apart` as running. Machine code takes one slow way, a leaf, for every negative word.
- What an ended activation's `Array` keeps is what its blocks name (`named_by_blocks`), every other element the dead word.

**Step 1**, add: `an_outer_access_finds_a_register_in_all_its_places`: running, suspended, resumed, ended and apart, read and written, by the interpreter and by machine code, each followed by a scavenge.

**Rules**, beside the three named there: `r[vm.machine.outer-local-at-its-frame]`, `r[vm.activation.divorce-on-pop]` (what is kept).

- [ ] **Step 1: Write the failing tests:** `a_frame_object_has_ten_fields_whatever_its_method`; `a_suspended_activation_resumes_with_its_registers`, a collection in between; `an_activation_with_a_by_reference_block_keeps_its_registers_after_its_end`. `a_block_that_retains_after_the_object_was_made_finds_its_registers`, after the activation's end and across a collection. **Step 2: Run:** FAIL.
- [ ] **Step 3: Implement**; the image's bytes for the goldens do not change. **Step 4: Run** the suite, profile `images`; stress SUSPEND, COLLECT, SCAVENGE. **Commit:** `perf(runtime): a frame object holds no registers`.

### Task 21: Optimized code makes its own frame's object

**Files:** Modify `jit/closures.rs`, `jit/mod.rs` (`optimized_twin`), `jit/optimizing/{mod,build,emit,plan}.rs`, `docs/spec/vm-invariants.md` (`r[vm.machine.reify-only-in-twin]`, `r[vm.activation.closure-home-derived]`), `docs/design/execution.md` ("A reified frame enters the copy's twin" goes).

**Interfaces:**
- Produces: `Node::MakeClosure`, whose first run in an activation makes the ten-field object, stores it in the frame's `REIFIED` word and names it as the block's home; later ones share it. A copy with such a node tests the word at its returns and ends the object. `compile_twin`, `free_optimized_twins` and `jit::optimized_twin` go. The baseline body's twin stays.

A reified frame switches only into a copy that tests the word; Task 22 lets every other in.

**For blocks that name their method's registers** (the decision before Task 18; "add" is meant beside what this task says):

**Interfaces**, add: the node makes a block that names registers by reference too: the variables are stored into their registers first, and the frame is marked. Frames still have the interpreter's layout here, so the access needs nothing new. A frame that arrives marked or with an object enters a copy whose code tests for both.

**Step 1**, add: `a_kept_fallback_block_and_its_method_share_a_variable`: the block writes while the method runs in optimized code, and after its end; `a_marked_frame_enters_the_copy_at_its_loop`.

**Rules**, add: `r[vm.machine.fallback-closure-as-interpreter]` (the twin goes from its third point), `r[vm.machine.switch-into-optimized-code]`.

- [ ] **Step 1: Write the failing tests:** `two_blocks_of_an_optimized_method_share_one_home`; `a_block_returns_from_its_optimized_method_while_it_runs`, and after its end answers `cannotReturn:`; `a_reified_loop_enters_the_copy_itself`. The outcomes of the tests of the optimized twin are kept, what they assert of a twin becomes a statement about the copy. **Step 2: Run:** FAIL.
- [ ] **Step 3: Implement. Step 4: Run** the suite; stress OPTIMIZE, SWITCH, INVALIDATE, SUSPEND, MOVES. **Commit:** `feat(jit): optimized code makes the object its blocks name`.

### Task 22: Optimized frames survive a collection

Four commits, 22a to 22d, each a task of its own with its review (changed on 2026-12-26; it said one commit, since between two of its parts a collection would meet a frame nobody can read). What makes the cut possible: until Task 24 an optimized frame has the interpreter's layout, so today's full exit, which writes every frame of the stretch, stays for whatever a commit does not cover yet, and no commit leaves a frame its readers cannot read. That exit is not built for the purpose; each commit takes cases from it, and 22d removes what no case is left for. Nothing below changes in what is built.

- **22a, a collection finds the frames standing.** *A poll is a call* and *The collector*, for a safepoint that does nothing but collect or move objects; every other request takes the full exit. A push refused because a safepoint is asked for, and an allocation that finds eden full, are such safepoints too. A full collection that frees code unlinks a body a frame stands in, and reclaims it when none does. Tests 1, 2, 3, 12, 13. `feat(jit): optimized frames survive a collection`.
- **22b, code is left at the return, and moves under its frames.** `leave_at_return`, `LeavingFrame`, the exit stub's rebuilding with a result, *The compaction*, the stress mode LEAVE, and a reified frame let into a copy that does not test for its object. What is invalidated, retired or compacted at a safepoint is so with frames standing; when a leaving frame goes on in slower code, the frames below it take the full exit there. Tests 4 (by a retired and an invalidated copy), 6, 7, 10 (by the cut). `feat(jit): a frame of invalid code leaves at its return`.
- **22c, every reader reads a standing frame.** An exit rebuilds the frame on top alone and its callers stand; so the interpreter runs above them, and every reader of report 3's table 2.5, *Before* an install, the debugger's writes and *A block made for a standing frame* come here. Tests 4 (by an install, a `become:` and a breakpoint), 5, 8, 9, 10 (by the unwinder), 11, 14, 15. `feat(runtime): the interpreter runs above standing optimized frames`. Built in two commits (2026-12-27); nothing changes in what is built. **22c-1** has the exit that rebuilds the topmost physical frame alone, the stretches that stand below the interpreter, the return into one, their records, collections and compactions, and has a reader's frame rebuilt before it is read; tests 4, 10, 11, 15: `feat(runtime): an exit rebuilds the topmost frame alone`. **22c-2** has every reader read a standing frame through its description or its record, with the record's fields, a scope that runs named without an activation, and registers set apart, so that no reader has a frame rebuilt; tests 5, 8, 9, 14; under the message above.
- **22d, what goes.** The list under *What goes*, with its trace events, tools, plugin, documents and rules; the switch at a loop's head gets a way of its own to the state the poll holds before `poll_restores` goes. `refactor(jit): no frame leaves its code for a poll`.

**Files:**
- Modify: `heap/walk.rs`, `heap.rs` (`trace_stack`, `forward_everything`), `heap/reclaim.rs`, `jit/{mod,stubs,macro_assembler,materialize,zone,cut}.rs`, `jit/optimizing/{emit,build}.rs`, `vm.rs` (`run_from`, `run_stretch`, `take_safepoint`), `interpreter/{safepoint,install,unwind}.rs`, `builtins/{reflection,activation}.rs`, every reader of report 3's table 2.5
- Create: `crates/ns-runtime/src/jit/leaving.rs`
- Modify, for the stress mode LEAVE: `crates/ns-runtime/src/interpreter/{mod,safepoint}.rs`, `xtask/src/main.rs` (`STRESS_MODES`, `STRESS_SUITE_SECONDS`), the matrices of `.github/workflows/{stress,tests}.yml`, `docs/design/README.md`, `CLAUDE.md` and the detectors' table in `docs/spec/vm-invariants.md`
- Modify: the rules under decisions 1 and 9 in "What it changes in the book"

**Interfaces:**
- Consumes: `Descriptions`, `rebuild`, `unlink`, `reclaim`, `ScopeCursor`.
- Produces:

```rust
impl Mutator<'_> { fn leave_at_return(&mut self, frame: PhysicalFrame, cause: LeaveCause); }
struct LeavingFrame {
    slot: StackPosition, original: CodeOffset, body: BodyIndex,
    frames: Vec<(u16, Word)>,        // frame objects of inlined scopes
    blocks: Vec<(u16, Word)>,        // virtual blocks a reader had to make
    classes: Vec<(u16, Word)>,       // each scope's current class
    written: Vec<(u16, u16, Word)>,  // scope, register, value written meanwhile
}
```

  `JitState::leaving: Vec<LeavingFrame>`, innermost last, its words roots; `stubs::assemble_return_stub`, by which the run loop returns a value into a standing frame.

**The mechanism:**

- *A poll is a call.* A poll that finds a request, a budget that ran out and an allocation that finds eden full spill what lives in registers, call a stub that returns to the run loop with every frame standing, and reload. The loop serves the safepoint and goes back in through the return stub.
- *The collector* takes a standing frame's code from its callee's return word: a baseline frame's program counter from the return site, an optimized frame's tagged slots from `tagged_slots`. It touches no other slot. A debug build fills every slot a map leaves out with a poison word. No word the code reads after a call may be missing from its map: `liveness::lost_at_frame` keeps a `Float`'s shadow in a register only a by-reference block still reads, on the ground that no collection runs under a call, which ends here. It asks what a frame that made no such block needs instead, and where the run decides, code relies on no such shadow (found by Task 7). The body's own arguments need the same care: `materialize::drop_unwritten_registers` leaves the unlisted ones as they lie, stale once a collection has run under the call, so `rebuild` writes the dead word into each argument that neither the body's point nor its sender's lists (found by the review of Part A).
- *Leaving at the return.* `leave_at_return` swaps the return word for the exit stub's address and records the original. The stub hands the value to the loop, which calls `rebuild` with the record and goes on in baseline code, or interpreted where the debugger wrote. It serves invalidation, a debugger's write, a restart, a forced return, and an object the runtime makes for a scope of a frame whose code does not test for it.
- *Before* an install re-parents and before a bulk forward, the classes of every standing scope that the change can reach are recorded.
- *The compaction* remaps each standing frame's return word, or the record's original. A body with a standing frame is unlinked, never reclaimed; `free_by_usage` plans around it. `verify_code_zone_holders` walks the stack too.
- *The stress mode* `NS_NEXT_STRESS_LEAVE_CALLERS` makes every standing optimized frame leave at its return at every safepoint, and COMPACT_CODE moves every body at every safepoint with frames standing.
- *What goes:* `StoppedAtPoll`, `resumed_at_poll`, `poll_reentry`, `fold_inlined_scopes`, `poll_restores`, `arm_for_switch_back`, `ThrownOut`. An install's arming stays, and so does the switch at a loop's head.

**For blocks that name their method's registers** (the decision before Task 18; "add" is meant beside what this task says):

**Interfaces**, add to `LeavingFrame`: `apart: Vec<(u16, Word)>`, scope and the `Array` of its by-reference registers.

**The mechanism**, add:

- *A block made for a standing frame.* A reader may have to make a block the copy eliminated, and a debugger's evaluation may make one over a standing frame. The code still holds the variables where the description says, so a block that names them by reference would read a place nobody keeps. `Mutator::set_registers_apart(scope: RunningScope, code: &CompiledCode)` copies them, a raw float boxed, into an `Array`, gives the object an `Apart` row and calls `leave_at_return`. Every access, a debugger's write too, goes to the `Array` from then on; `rebuild` writes it back into the frame and marries the object to it.

**Step 1**, add:
  14. `a_block_made_over_a_standing_frame_shares_its_variables`: made by the unwinder and by an evaluation; it writes a pointer, a `SmallInteger` and a `Float`, a collection runs, the frame returns and goes on with the values written.
  15. `a_kept_block_finds_its_variable_after_its_copy_was_freed_and_moved`.

The note on `lost_at_frame` stays. **Rules**, add: `r[vm.machine.eliminated-block-made-once]`, `r[vm.machine.written-frame-goes-on-interpreted]`.

`RunningScope` is declared here, with scope 0 the only one that has an object until then.

- [ ] **Step 1: Write the failing tests**, both lowerings, each asserting that the same copy runs on and its exit count stays 0 where it says "stands":
  1. `an_optimized_caller_stands_through_a_scavenge_a_full_collection_and_a_move`, with a tagged value, a raw float, a float with a shadow and a virtual block live across the call.
  2. `a_loop_stands_at_its_own_poll`.
  3. `a_dead_slot_keeps_nothing_alive`.
  4. `a_frame_of_freed_code_leaves_at_its_return`, by an install, a `become:`, a breakpoint and a retired copy, the caller standing twice in recursion, with a pointer, a `SmallInteger` and a `Float` as the result.
  5. `a_scope_keeps_its_class_across_an_install_and_a_become`: private and `super` sends of the rebuilt scope.
  6. `a_freed_copy_keeps_its_ids_until_its_last_frame_returns`, a full collection and a compaction in between; afterwards its bytes are stops.
  7. `a_compaction_moves_the_code_of_standing_frames`.
  8. `the_handler_search_and_sender_name_an_inlined_scope`: the same object each time, ended after the return.
  9. `a_variable_set_three_frames_down_is_the_frame_s_when_it_goes_on`, twice; a virtual block shown there is the same object later.
  10. `a_non_local_return_past_a_leaving_frame_drops_its_record`.
  11. `a_rebuilt_frame_fits_at_the_depth_limit`.
  12. `a_baseline_frame_stands_through_a_collection`.
  13. `a_dead_argument_is_dropped_when_its_frame_is_rebuilt`: an argument dead across the call, a scavenge under it, then a debugger attached and the frame shown; the same with an argument the sender still reads, which keeps its value.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement**, in the four commits above, each passing every gate.
- [ ] **Step 4: Run** the suite; `codegen`; every stress mode, LEAVE_CALLERS among them from 22b on. **Step 5: Commit**, with the message of each part.

### Task 23: A callee without machine code leaves its caller standing

**Files:** Modify `jit/{stubs,targets,leaves,mod}.rs`, `vm.rs` (`run_stretch`, `resume_caller`), `interpreter/{mod,unwind}.rs`; `r[vm.machine.exited-frame-returns-through-loop]`; issue 82; for the stress mode INTERPRET_CALLEES the same files as LEAVE_CALLERS's.

**Interfaces:**
- Produces: `ExitKind::CallInterpreted`: nothing is materialized, the loop lays the callee on the caller's slots or below its raw area with the caller's return address in its header, and `resume_caller` returns into the caller by the return stub. `ExitKind::PushRefused` stays for the depth limit and a stack without room. The call spends none of the caller's exit budget. `NS_NEXT_STRESS_INTERPRET_CALLEES` gives every call from optimized code an interpreted callee.

- [ ] **Step 1: Write the failing tests:**
  1. `an_uncompiled_callee_leaves_its_caller_standing`: the caller's exit count stays 0, for baseline and optimized callers, for a method, a block, a factory and `doesNotUnderstand:`.
  2. `a_callee_that_unwinds_past_a_standing_caller`, by `^`, `return:` and `retry`.
  3. `machine_code_and_interpreter_alternate_to_the_depth_limit`, on a thread with the leaves' room alone; a collection, a debugger's stop and a handler search at several levels.
  4. `a_caller_goes_on_in_its_code_after_its_callee_was_compiled`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement. Step 4: Run** the suite; `codegen`; stress INTERPRET_CALLEES, LEAVE_CALLERS, EXIT_LOOPS, STEP_DEBUGGER, PAUSE_DEBUGGER, PATCH_STATEMENTS. Count `bench_signal`'s and Havlak's exits and abandoned bodies before and after, for issue 82. **Step 5: Close** issue 82; **commit:** `perf(jit): a call into an interpreted callee leaves its caller standing`.

### Task 24: Free slots

One commit over `jit/optimizing/`: the builder's rule that values live across a frame node breaks every other pass at once. No reader changes.

**Files:** Modify `jit/optimizing/{build,graph,liveness,allocate,represent,emit,metadata,verify}.rs` and their tests, `jit/sends.rs` (`place`), `jit/closures.rs`; the rules of decision 2 in the list, `r[vm.machine.optimized-frame-is-interpreters]` first.

**Interfaces:**
- Produces: two classes of slots, tagged and raw; a value has one slot for its life, stored once, at its definition or at the first call it crosses where that lies in a block entered less often. The frame, from `F` down: arguments, return address, receiver, raw slots, tagged slots, outgoing arguments, where on x64 the stack pointer already stands at a call. The prologue checks the larger of the frame and its rebuilt size. `Location::FrameWord`, `KeptRegisters`, `DirtyPoint`, `Overlay`, the generations of frame words and `shift_frame` go; the transfer into the baseline twin goes for optimized code.

**For blocks that name their method's registers** (the decision before Task 18; "add" is meant beside what this task says):

**Interfaces**, add: a scope that makes a by-reference block on a compiled way keeps each register such a block names (`leftovers::named_by_blocks`) in a **fixed slot**: tagged, at the register's own position below `F`, written at each assignment, a `Float` boxed, loaded again after each call. Slots between them are the allocator's. `Graph::shared_slots(&self, scope: ScopeId) -> &[(u16, FrameSlot)]`. Every description lists them as tagged while the scope runs. `Node::NoteRetained`'s bit moves from the flags word, which goes, into a word of the frame.

**Step 1**, add: `a_shared_variable_keeps_its_fixed_slot`: listed at every call and poll, a hole beside it holding another value; `the_replay_refuses_a_shared_variable_kept_across_a_call`.

**Rules**, add: `r[vm.machine.outer-local-at-its-frame]`, `r[vm.machine.float-shadow]`.

- [ ] **First**, a commit of its own (the same on `master`): `Allocator::merge` goes over every binding for every live value at each merge. It looks a value's binding up instead; the test holds a body with *n* and 2*n* values live across its merges to a count of steps, and every allocation of the suites stays equal. **Commit:** `perf(jit): a merge looks at each live value once`.
- [ ] **Step 1: Write the failing tests:** `a_value_across_two_sends_is_stored_once`; `a_loop_s_counter_keeps_its_slot_round_the_loop`; `the_replay_refuses_a_tagged_slot_missing_from_the_map` and `a_raw_slot_in_the_map`; `a_value_no_register_names_crosses_a_send`; `the_frame_holds_its_rebuilt_size`. Each test report 2 lists in section 6 under C9 is rewritten or removed, each named in the commit message with the reason.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement**, the reference passes with their passes. **Step 4: Run** the suite; `codegen`; every stress mode. **Step 5: Commit:** `perf(jit): an optimized frame's values lie in free slots`.

### Task 24a: The graph splits where a block shares its variables

**Files:** Modify `jit/optimizing/{snapshot,build,graph,plan,liveness,represent,metadata,description,verify}.rs`, `jit/mod.rs` (`switch_refusal`, `OptimizedSwitchRefusal`), `trace_events.rs`; the rules below; `docs/design/execution.md` ("Fallback blocks", "Inlining", "On-stack replacement into optimized code").

**Interfaces:**
- Produces: `SharingState::{Free, Noted, Open}`, a scope's, part of a block's identity in the graph. An eliminated block's making leads to `Noted`: no fixed slots, the named registers kept as the lifetime rule says. A made one's leads to `Open`. A state never goes back while the scope runs; at an inlined scope's return the ways merge. A way leaves a loop in the middle of a turn, finishes the turn and enters the loop of its own state at its head.
- `ScopeDescription::retained` goes where the way decides; it and `Node::NoteRetained` stay for a scope that does not split.
- `Limits::split: u32`, the steps splitting may add to a compile, counted on `Flat` before the graph is built. The compiled body's own scope is asked first, then inlined ones, outer before inner. A scope that does not fit does not split: its variables have fixed slots from its entry on, as Task 24 builds them. The same happens where `REGISTER_STEPS_LIMIT` would refuse the split compile. The plan's trace says `split` or `split-over-limit` for each such scope.
- `PollEntry::sharing: SharingState`: a marked frame enters only a poll of an `Open` way or of a scope that does not split, an unmarked one any other. A copy without such a poll refuses with `NoSharingWay`. The compile asked for at that run-out gets `SnapshotTree::arrives_marked: Option<u32>`, the loop's head, and builds an `Open` way there though no making leads to it: the frame may have been marked before the copy existed, or by an evaluation. It replaces the copy.

- [ ] **Step 1**, a commit of its own: `Snapshot::fallback_site` follows a `Jump`, so that a split block's fallback path that never ran is a trap before its `MakeVector`. Without it a second way would be built for code that never runs. Tests: `a_split_block_s_fallback_that_never_ran_is_a_trap`; `the_walk_ends_on_a_jump_back`. FAIL, implement, PASS. **Commit:** `fix(jit): a split block's fallback that never ran is a trap`.
- [ ] **Step 2: Write the failing tests:**
  1. `a_variable_stays_in_a_register_until_a_block_shares_it`: by the listing, a raw float among them.
  2. `an_inlined_fallback_block_leaves_its_variable_in_a_register`: no store in the loop, no `NoteRetained`.
  3. `a_way_that_shares_never_returns_to_the_one_that_does_not`, checked by `verify` on every graph; with the making in loops one, two and three deep.
  4. `a_split_callee_does_not_split_its_caller`.
  5. `a_scope_past_the_split_limit_keeps_its_slots_from_its_entry`: at one step below and above the limit, with equal outcomes.
  6. `a_marked_frame_enters_the_way_that_shares`, and an unmarked one the other; `a_marked_frame_a_copy_has_no_way_for_gets_one`: marked before the copy existed, and by an evaluation.
  7. `what_a_weak_array_shows_does_not_depend_on_the_split`: the same collection in the interpreter, baseline code and each way.
- [ ] **Step 3: Run:** FAIL. **Step 4: Implement. Step 5: Run** the suite; `codegen`; stress OPTIMIZE_EARLY, REENTER_LOOPS, FORCE_DEOPTS, LEAVE_CALLERS, COLLECT_HEAP, COLLECT_NURSERY.
- [ ] **Step 6: Measure** the limit: Task 11's programs `yes` and `heavy` and compile time and code size over the benchmarks at 0, 500, 2,000 and without a limit. Keep the smallest that loses no speed, and write the numbers into the design. **Step 7: Commit:** `perf(jit): a variable leaves its register only once a block shares it`.

**Rules:** `r[vm.machine.optimized-frame-is-interpreters]` (its last sentence, the mark), `r[vm.machine.fallback-closure-as-interpreter]`, `r[vm.machine.switch-into-optimized-code]`, `r[vm.machine.eliminated-block-made-once]`, `r[vm.machine.feedback-decides-layout]`; and a new one:

r[vm.machine.shared-variable-in-its-slot] While a block that names a variable of a running scope by reference exists, that variable lies in one place every reader finds from the scope's frame object: its fixed slot, or the array of a frame that leaves its code. Optimized code holds its value in a register from one call to the next at most.

Protects: `semantics.block.closure`, `runtime.memory.variable-lifetime`

`r[runtime.memory.variable-lifetime]` itself does not change. That is why `Noted` exists: the rule may not depend on whether a block was eliminated.

### Task 24d: A block keeps the variables it names, not the frame

Decided by the user on 2026-12-31. Task 24a's review found that a frame which made one by-reference block keeps what any block of its body names, and that the tiers differ in it. A variable such a block names is kept while the block is reachable or runs, as a captured value is, and the frame keeps nothing for blocks. This changes decision 8 of the design, which kept it to the activation's end, and it takes `Noted`, `Node::NoteRetained` and `RetainedRegisters` out of Task 24a.

**Files:** Modify `bytecode/leftovers.rs`, `heap.rs`, `heap/{frames,walk,object,header,compaction,scavenge}.rs`, `interpreter/`, `jit/{closures,materialize}.rs`, `jit/optimizing/`, `image/`; the rules `r[runtime.memory.variable-lifetime]`, `r[vm.activation.dead-registers-nilled]`, `r[vm.activation.divorce-on-pop]`, `r[vm.activation.outer-reach]` and a new one for the weak words; `docs/design/execution.md` (decision 8, "Fallback blocks"), `docs/design/memory.md` ("What the collector traces").

- [ ] The collector: a register only blocks need is a weak word of its frame; a closure that reads by reference and is reached traces the weak words it names; what is left unmarked at the end of a marking becomes the dead word. A scavenge keeps every weak word. A returned or suspended frame's registers follow the same rule. FAIL, implement, PASS. **Commit:** `fix(runtime): a block keeps the variables it names, not its frame`.
- [ ] The optimizer: two states, `Free` and `Open`; the shared words of an `Open` frame are listed in each description. FAIL, implement, PASS. **Commit:** `perf(jit): optimized code notes no block it does not make`.
- [ ] Then Task 24a's Steps 6 and 7. A full collection over many such blocks held above deep frames is measured with Step 6.

### Task 25: Blocks whose captured variable changes are eliminated too

**Files:** Modify `jit/optimizing/plan.rs` (`copied_source_written` goes); `r[vm.machine.eliminated-block-made-once]`.

- [ ] First, a commit of its own (found by Task 5's last review, the same on `master`): which blocks escape is decided in one pass over the instructions for all blocks together, not one a block (`Planner::escapes`, `decide_blocks`), and what `holdings_of` keeps, registers holding blocks times instructions, is bounded before it is kept, refused as `too-many-registers`. 1,000 locals holding a block and 1,000 sends take 17 s to plan, 4,000 and 6,000 over 6.5 GiB. The decisions stay equal to today's on every body of the suites; the test holds a body of 500 such locals to a count of steps. Correct `execution.md`, "The registers and steps of a compile". **Commit:** `fix(jit): which blocks escape is decided in one pass`.
- [ ] Turn `a_block_whose_copied_source_is_written_while_it_lives_is_created` round, and add `a_block_made_late_has_the_value_it_captured`. FAIL, implement, PASS; stress FORCE_DEOPTS, LEAVE_CALLERS. Record how many blocks the inlining corpus eliminates. **Commit:** `perf(jit): a block is eliminated though its captured variable changes`.

The late block's test runs with a fallback block too, whose variable the loop assigns after it was made.

### Task 26: Part C measured

- [ ] As Task 12, against Part B's head, with the four forms of issue 444's table, a call into an interpreted callee, and a deep recursion that allocates, which shows what finding a description costs a scavenge. Issue 444 gets the numbers. Record the time of a rebuild. Run Task 11's programs against Part B's head: `yes`, `heavy` and the control. Count the switches refused as `NoSharingWay` and the compiles they led to, over the suites and the benchmarks: each frame is refused once at most for a loop. Count the scopes split and those past the limit. Then the review of the part.

---

# Part D: Calls, blocks and handlers

### Task 26g: An unwind that ends with a value rebuilds no frame

Decided by the user on 2027-01-01, after Task 26e: the value of `return:`, of a handler that ends, of `resume:` and of a `^` the unwinder carries goes where the target's own return would take it. Where the target is a frame's own body, built here, it is popped as the frames above it are, and the frame below takes the value as a callee's answer. Where it is inlined in a larger frame, built by Tasks 32 and 34, optimized code goes on behind it. `retry`, a debugger's restart, forced return and step, and a target the run loop pushed keep the rebuild. It changes `r[vm.machine.standing-frames]`.

### Task 27: The callee knows its class

**Files:** Modify `jit/{sends,targets,stubs,mod}.rs`, `macro_assembler.rs` (`Roles`); `r[vm.machine.call-writes-receiver-and-class]`.

- [ ] A copy computes its current class from the receiver and its own level, and only where it is read; the send walks no chain for it. A baseline body is still given it. Test: `a_copy_at_each_level_reads_its_own_class`, with private, `super` and lexical sends at three levels. `codegen`; stress OPTIMIZE_EARLY, VERIFY_CACHES. **Commit:** `perf(jit): a copy computes the class it runs at`.

### Task 28: Arguments in registers

One commit; the convention is one for every tier and stub.

**Files:** Modify `jit/{macro_assembler,sends,stubs,targets,leaves,baseline}.rs`, `jit/optimizing/{liveness,allocate,emit}.rs`.

**Interfaces:**
- Produces: `Roles::callee_arguments: [Register; ARGUMENT_REGISTERS]`, numbered by position; `ARGUMENT_REGISTERS` is 3 (x64: R12, R13, RBP). A baseline body stores them after its last check. Whoever refuses or calls a leaf spills them first through one shared stub a count. The interpreter's entry loads them from the slots.

An argument a by-reference block names is stored into its slot where the way that shares it begins. Its test `every_way_in_passes_its_arguments` gets a case for it.

- [ ] **Step 1: Write the failing tests:** `every_way_in_passes_its_arguments`: 0 to 5 arguments through the cell, the polymorphic, megamorphic and dispatching stubs, the call stub, each closure stub and the entry at a push; `a_refused_entry_finds_its_arguments_in_their_slots`, at the depth, the room and for missing code; `a_setter_and_a_row_take_their_argument_from_the_register`.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement. Step 4: Run** the suite; `codegen`; every stress mode. **Step 5: Measure** 3 against 4, the fourth register being the one Task 27 freed for calls into copies; keep the faster, 3 where the builds do not separate them, and write both numbers into the design. **Commit:** `perf(jit): the first arguments travel in registers`.

### Task 29: Known callees without a check

**Files:** Modify `jit/optimizing/{plan,build,emit}.rs`, `jit/mod.rs` (`CopyDependencies`).

**Interfaces:**
- Produces: `ArmPlan::Call { target: CustomizationKey }` for `self`, `super`, a private send and an arm past a type check, through the callee's row of the tables that exist; the caller records the receiver's and the entered application.

- [ ] Tests: `a_known_callee_is_called_without_a_check`, by the listing; `a_call_of_a_known_callee_follows_an_edit_an_install_and_a_breakpoint`. FAIL, implement, PASS; stress VERIFY_CACHES, DISCARD_OPTIMIZED, PATCH_STATEMENTS, LEAVE_CALLERS. **Commit:** `perf(jit): a known callee is called without a check`.

### Task 30: Direct calls, or the table

**Files:** Modify `ns-assembler` (a call with a patchable target), `jit/{mod,zone,stubs}.rs`; issue 10.

**Interfaces:**
- Produces: `DirectCall { caller: BodyIndex, offset: u32 }`, a list a callee and one a caller; `JitState::retarget_callers(&mut self, callee: BodyIndex, target: CodeOffset)`, called where a callee is compiled again, unlinked, patched or moved; with no code to name, a resolve stub that finds the site by its return address and links it again. `set_jit_zone_bytes` refuses a zone a call cannot reach across.

- [ ] **Step 1: Write the failing tests:** `a_direct_call_follows_its_callee` through a second compile, retirement, an edit, a breakpoint, abandonment, a full collection and a compaction, with the caller standing; the holders' check covers every call site. **Step 2: Run:** FAIL. **Step 3: Implement. Step 4: Run** the suite; stress COMPACT_CODE, DISCARD_OPTIMIZED, PATCH_STATEMENTS, VERIFY_CACHES.
- [ ] **Step 5: Measure** against Task 29's head, three builds a side. If the direct call gains nothing the builds separate, this commit is not made: the branch stays at the table, as decision 5 says. Either way the numbers go into issue 10, which closes. **Commit:** `perf(jit): a known callee is called directly`.

### Task 31: The cut passes handlers

**Files:** Modify `jit/cut.rs`; `r[vm.machine.cut-pops-as-returns-pop]`; issue 17.

- [ ] The cut passes an `on:do:` activation, and an `ensure:` or `ifCurtailed:` whose block has run; at any other it exits to the unwinder. Tests: `a_return_out_of_a_protected_block_needs_no_exit`; `a_return_past_an_ensure_runs_its_block_once`; `a_return_past_a_finished_ensure_needs_no_exit`. Stress EXIT_LOOPS, LEAVE_CALLERS. **Commit:** `perf(jit): a non-local return passes handlers without an exit`.

### Task 32: An inlined scope's object, and the return into it

**Files:** Modify `jit/{closures,cut,mod}.rs`, `jit/optimizing/{build,emit,description}.rs`, `heap.rs` (`frame_activation`), `interpreter/unwind.rs`, `builtins/activation.rs`; `r[vm.activation.unwind-target-is-frame]`.

**Interfaces:**
- Produces: `Heap::frame_activation(frame) -> Option<RunningScope>`, `RunningScope { activation: ActivationReference, scope: u16 }`; a tagged slot a scope that can make a block, nil at the scope's entry, which the runtime fills too; `Descriptions::continuation(return_offset: u32, scope: u16) -> Option<CodeOffset>`, where a value returned to that scope goes on in optimized code.

An object ends on every way out of its scope: its return, a `^` through it, the cut, the unwinder. At a rebuild it is married to the rebuilt frame instead.

**For blocks that name their method's registers** (the decision before Task 18; "add" is meant beside what this task says):

**Interfaces**, change: the upper bits of `MARRIED` hold not the scope's number but how far below `F` the scope's **register 0** lies, 0 for the frame's own body. The scope's object slot lies directly above that place, so the distance is different for every scope that can make a block and names it: `Descriptions::scope_at(return_offset: u32, distance: u16) -> Option<u16>`. A by-reference register *n* of the scope lies *n* words below its register 0, by the same access as everywhere. An inlined block's scope has an object too.

A block made in an inlined fallback block names two scopes, its maker's and its variables'.

`MakeClosure` in an inlined scope is a node, on a fallback path too. A copy that inlines a callee whose fallback block escapes no longer exits there. Today `creates_a_block` skips fallback paths, so such a copy is retired five times, 320 exits, before the body stays in baseline code.

**Step 1**, add: `an_escaping_fallback_block_of_an_inlined_method_makes_no_exit`: an inlined method whose fallback block escapes, in a loop, exits 0 and no copy retired; `an_inlined_scope_s_variable_is_shared_with_its_kept_block`, in a recursion inlined into itself, across a compaction and a freed copy.

**Rules**, add: `r[vm.machine.fallback-closure-as-interpreter]` (its last point), `r[vm.machine.shared-variable-in-its-slot]`.

Between Task 24a and this one a fallback block of an inlined scope exits as it does on `master`; Part C is measured with it.

**For exceptions** (decided by the user on 2027-01-01):

- An unwind that ends with a value and whose target is an inlined scope goes on at `Descriptions::continuation`, as a `^` into that scope does; the frame is not rebuilt (Task 26g has the other half).
- A copy makes the object `currentActivation:` asks for itself, as it does for its blocks, for the frame's own body and for an inlined scope, in the scope's object slot. The refusal to optimize a body with that row goes, and with it that sentence of `r[vm.machine.reify-only-in-twin]`.

**Step 1**, add: `a_signal_runs_in_optimized_code_and_resumes_there`; `an_unwind_to_an_inlined_scope_makes_no_exit`, by `return:` and by `resume:`.

- [ ] **Step 1: Write the failing tests:** `two_blocks_of_an_inlined_activation_share_one_home`; `a_recursion_inlined_into_itself_keeps_two_homes_apart`; `a_block_returns_into_its_inlined_home`, directly and through three frames, the copy going on without an exit; `a_block_of_an_ended_scope_cannot_return`. The plan's rule still keeps such callees out, so the tests force them in through a test seam of `Planner`. **Step 2: Run:** FAIL. **Step 3: Implement. Step 4: Run** the suite; every stress mode. **Commit:** `feat(jit): a block of an inlined method names its scope`.

### Task 33: Methods whose blocks escape are inlined

**Files:** Modify `jit/optimizing/plan.rs` (`creates_a_block`, `InlineDecline::CreatesABlock` go); issue 3.

- [ ] Test: `a_callee_whose_block_escapes_is_inlined`; the seam of Task 32 goes. Run the inlining corpus (6 blocks with the old rule, 18 without) and time it, Richards and DeltaBlue. Stress OPTIMIZE_EARLY, FORCE_DEOPTS, LEAVE_CALLERS, MOVE_OBJECTS. Close issue 3. **Commit:** `perf(jit): a method whose block escapes is inlined`.

`creates_a_block`'s exception for fallback paths goes with it.

### Task 34: Inlined handlers and unwind blocks

One commit: search, unwinder and plan must agree on scopes.

**Files:** Modify `jit/optimizing/{plan,build,description,emit}.rs` (`is_observed`), `interpreter/unwind.rs` (`unwind_from`, `block_to_run`, `arrive`), `builtins/activation.rs`; `r[vm.machine.observed-never-inlined]`, `r[vm.activation.unwind-marker-from-code]`.

**Interfaces:**
- Produces: `ProtectedScope { scope: u16, marker: UnwindMarker, registers: Vec<(u16, StackPosition)> }` in each `ScopeDescription`. The marker's registers and the receiver and arguments of `on:do:` lie in tagged slots as long as the scope runs, and no load of them is folded across a call. A body with an `Activation` mirror row stays out. Changed on 2027-01-01: one whose only such row is `currentActivation:` is inlined, so that `Exception>>signal` is. A frame whose `ensure:` or `ifCurtailed:` block the unwinder runs stays standing under the block too, marked as run in place, where it is rebuilt today (3,370 of 39,206 instructions of a signal whose handler sends `return:`).

- [ ] **Step 1: Write the failing tests**, each with the protected method inlined, and two of them nested in one frame:
  1. `return_goes_on_in_optimized_code_behind_the_handler`.
  2. `retry_resume_and_pass_with_an_inlined_handler`; `retry` rebuilds the frame.
  3. `an_inlined_unwind_block_runs_once_by_every_way_out`: a normal end, `^`, `return:`, a second exception in the block, the depth limit; with a collection in the block, and with the block virtual when the unwinder needs it.
  4. `a_handler_disabled_while_it_runs_is_enabled_again`, inlined.
  5. every golden of `goldens/library/exception/` under OPTIMIZE_EARLY, FORCE_DEOPTS and LEAVE_CALLERS.
- [ ] **Step 2: Run:** FAIL. **Step 3: Implement. Step 4: Run** the suite; every stress mode. **Step 5: Bring** issue 17 up to date, closing it if a `^` several calls deep no longer costs a leaf call a frame, else leaving that part open. **Commit:** `perf(jit): handlers and unwind blocks are inlined`.

### Task 35: Part D measured

- [ ] As Task 12, against Part C's head, and the whole branch against `master` where it began. How often protected blocks stand in hot code is counted over the benchmarks and the corpus.

### Task 36: What is left, and the documents

**Files:** `docs/design/execution.md`, `docs/{OPEN-WORK,PROGRESS,ROADMAP}.md`, `CLAUDE.md`, issues 3, 9, 10, 17, 82, 143, 444, 445.

- [ ] **Step 1: Count** for step 8: over the Are We Fast Yet programs, how many calls that are not inlined pass or answer a `Float` the caller or callee holds raw. The count and a recommendation go to the user, who decides whether step 8 is built; if not, it becomes an issue.
- [ ] **Step 2: Rewrite the design section** as a description of what is built, each rejected option and reason that still holds kept, "Not built" and the order of building gone; merge it with the sections it replaced. `CLAUDE.md`'s paragraphs on the optimizing JIT, the exits, the twin and machine code's invariants say what holds now, those on the outer reach and the switch into optimized code included. "Fallback blocks" says why the variables stay in the frame and not in a vector, with the numbers; issues 9 and 143 say what that means for them.
- [ ] **Step 3: Close** issue 444 with its resolution and rationale; "Next" names splitting (issue 75).
- [ ] **Step 4:** `cargo xtask spec`, `cargo xtask issues --check`; the final review of the whole branch; `finishing-a-batch`.
