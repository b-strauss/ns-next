# Standing optimized frames, steps 1 and 2 — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A loop thrown out of its optimized code by a collection in a method it calls goes back in at its next backward jumps instead of a budget of 240,000 instructions later, and it is known whether machine code can run on a stack of ns-next's own on Windows.

**Architecture:** Step 1 reuses the switch into optimized code that exists (`jit::at_back_edge`): the exit a collection causes arms the budgets of the looping bodies it threw out so that they run out at once, and remembers the wait it replaced. Step 2 is a set of tests in `ns-memory` that run hand-assembled code on a stack of its own, calling Rust on the thread's stack. It changes no product code. Its result decides whether decision 3 of the design stands.

**Tech Stack:** Rust 1.100.0, edition 2024; `ns-runtime`'s JIT, `ns-memory`, `ns-assembler` (as a dev-dependency), `windows-sys` (dev features).

**Spec:** `docs/design/execution.md`, "Standing optimized frames", steps 1 and 2 of "The order of building it" and "Conditions"; for step 1 also "On-stack replacement into optimized code" and "Back into optimized code at a poll". Steps 3 to 8 get plans of their own after the trial's result.

## Global Constraints

- Branch `feature/standing-optimized-frames`; nothing is pushed.
- `cargo xtask gates commit` passes before every commit that changes more than Markdown; `cargo xtask gates memory` too where `crates/ns-memory` changes.
- `unsafe` only in `ns-memory`. No new external dependency.
- Names written out, English, comments say why (`CLAUDE.md`, "Conventions"). Documents describe the current state.
- What a program prints does not change; no golden changes.
- A changed `vm.*` rule changes in `docs/spec/vm-invariants.md` in the same commit, and a new test names its rule in a `// spec:` line.
- Timings from release builds only, by the `measuring-performance` skill.

## Review Focus

1. A body with a copy for one receiver class, run in baseline code for another class while collections come more often than its budget runs out: the second class still gets its copy (Task 1, test 3).
2. A callee that exits at every call for a reason that is no collection: the caller does not bounce between its copy and baseline code every turn (Task 1, test 4).
3. The loop stands in a method the thrown-out copy had inlined, which has no copy of its own (Task 1, test 2).
4. The caller's frame is reified: it goes back into the copy's optimized twin (Task 1, test 5).
5. Rust called from the own stack panics, faults or calls machine code again: the process ends with its usual exit status or goes on, and never hangs (Task 3, tests 3 to 6).

---

### Task 1: The switch back after a collection

**Files:**
- Modify: `crates/ns-runtime/src/jit/mod.rs` (`JitSlot::armed_for_switch`, `install_switch_arming`, the budget leaf around line 6406, `resumption_after_exit`'s `BudgetSpent` arm, `JitStatistics`), `crates/ns-runtime/src/jit/materialize.rs` (`Walk`, `materialize_frame`, `materialize_innermost`, `materialize_at_entry`)
- Modify: `docs/spec/vm-invariants.md` (`r[vm.machine.switch-into-optimized-code]`), `docs/design/execution.md` ("On-stack replacement into optimized code"; step 1 in "The order of building it")
- Test: `crates/ns-runtime/tests/jit.rs`

**Interfaces:**
- Produces: `JitStatistics::switch_back_armings: u64`, the bodies armed by this mechanism; Task 2 reads it.

**The mechanism:**

- *When.* At an exit that materializes frames, if a safepoint is requested (`Heap::safepoint_requested`) or the exit's kind is `ExitKind::EdenFull`. Every other exit arms nothing.
- *Which frames.* Every frame of optimized code the exit left -- callers and the innermost -- except one that goes back in at its poll (`StoppedAtPoll`).
- *Which bodies.* For each scope of such a frame's chain, the scope's body, if the copy (for a reified frame the copy's twin, or `twin_compile` where none is compiled yet) has a poll that takes frames (`!facts.refused`), whose innermost scope is that body and whose chain has that scope's length: the test `has_standing_poll` makes, for any loop head. A body without such a poll is not armed.
- *How.* The budget row is set to 0, and the slot remembers that a collection armed it and what was left in the row. `armed_for_switch` becomes a value that tells an install's arming from a collection's. A second arming before the first was spent keeps the remembered wait.
- *At the run-out*, for a row a collection armed:
  - at a backward jump, where the frame's pair is not refused and the switch is enabled, the leaf answers the exit, also where the pair has no copy (`Due::Optimize`), since a caller's copy may hold the loop;
  - at that exit, `switch_candidate` decides as today. Where it finds none, the row gets the remembered wait back, less what was spent, and no optimization is requested unless that wait has run out;
  - at a body's entry, the row gets the remembered wait back and nothing exits.

- [ ] **Step 1: Write the failing tests** in `crates/ns-runtime/tests/jit.rs`, beside `a_loop_sent_once_switches_into_its_optimized_copy`, each `// spec: vm.machine.switch-into-optimized-code`, under `for_each_lowering!`, their counts asserted where `pins_the_tiers(lowering)`:
  1. `a_caller_s_loop_goes_back_after_its_callee_s_collection`: `run` loops over a send of a method that is not inlined, allocates in a loop of its own and so meets the scavenge at its poll. With `scavenges` from `collector_statistics()` over the measured run, at least 20: `assert!(statistics.optimized_switches >= scavenges - 2)`, and the answer is the interpreter's.
  2. `an_inlined_loop_goes_back_after_its_callee_s_collection`: the loop stands in a method `run`'s copy inlines; the same bound on `optimized_switches_folding`.
  3. `a_collection_s_arming_keeps_another_class_s_wait`: one inherited looping method, a copy for class `First`, then frames of `First` and `Second` alternating, each `Second` frame shorter than the budget and a scavenge between any two: a copy for `Second` is installed within twice the turns it takes without a scavenge (`optimized_bodies` rises by one).
  4. `an_exit_that_is_no_collection_s_arms_nothing`: the callee exits at each call through a send answered by `doesNotUnderstand:` and allocates too little for a scavenge: `assert_eq!(statistics.switch_back_armings, 0)`.
  5. `a_reified_caller_goes_back_into_the_twin`: as 1, the loop's frame married by a block it made and keeps: `optimized_switches_into_twins >= scavenges - 2`.
- [ ] **Step 2: Run them:** `cargo nextest run -p ns-runtime --test jit -E 'test(goes_back) + test(collection_s)'`. Expected: 1, 2 and 5 fail on their bound, 3 passes or fails, 4 does not compile until `switch_back_armings` exists; add the field alone first.
- [ ] **Step 3: Implement the mechanism above.**
- [ ] **Step 4: Run the five tests** (PASS), then `cargo nextest run -p ns-runtime`.
- [ ] **Step 5: Run the modes that touch exits and budgets:** `cargo xtask gates stress --only "stress <MODE>"` for `SWITCH`, `EXIT`, `SCAVENGE`, `COLLECT`, `DEOPT`, `ZONE`. Expected: all pass. Where the gate names a mode otherwise, take its name from the group's list.
- [ ] **Step 6: Update the rule and the design section.** The rule says that a frame a collection's exit threw out tries at its next backward jump, any other a budget later, and that the arming keeps the wait it replaced. In "The order of building it", step 1 says it is built and names the section.
- [ ] **Step 7:** `cargo xtask gates commit`, then commit: `perf(jit): a loop a collection threw out goes back into its optimized code at once`.

### Task 2: What the switch back moved, an interim measurement

**Files:**
- Modify: `docs/issues/0444-every-optimized-frame-is-rebuilt-before-anything-observes-it.md` (its Motivation's numbers)

**Interfaces:**
- Consumes: `JitStatistics::switch_back_armings`, printed by `--jit-statistics`.

- [ ] **Step 1: Build both sides** by the `measuring-performance` skill's point 4, one pinned build a side, base `6019d03b`, head Task 1's reviewed commit, paths of equal length. Nothing else builds while anything is timed.
- [ ] **Step 2: Count**, in runs of their own with `--jit-statistics`: a program whose loop calls an allocating method, with 0, 5 and 50 turns of an inner loop, about 126 scavenges: switches, armings, refusals and budget exits on both sides. A fourth form collects nearly every turn of the caller's loop, where the one interpreted turn before the switch weighs most.
- [ ] **Step 3: Time** the four forms and the Are We Fast Yet programs that collect most (those with the most scavenges by `--jit-statistics` or the collector's statistics, at least four), 15 iterations, three rounds; the seconds-long ones left to Task 4.
- [ ] **Step 4: Judge.** A slowdown beyond the build spread is diagnosed and reported with its cause; the controller dispatches the fix.
- [ ] **Step 5: Write** the counts into the issue, `cargo xtask issues --check`, commit: `docs: how often the switch back after a collection is taken`.

### Task 3: The trial of a stack of our own on Windows

**Files:**
- Create: `crates/ns-memory/tests/own_stack.rs`
- Modify: `crates/ns-memory/Cargo.toml` (dev-dependencies: `ns-assembler` by path; the `windows-sys` features the tests need), `docs/design/execution.md` ("Conditions", "What is measured, and what is not", step 2 of the order), `docs/OPEN-WORK.md` ("Next")

**Interfaces:**
- Consumes: `CodeZone::{reserve, enter}`, `CodeWriter::write`, `EntryBlock`, `Leaf`, `Reservation`, and `ns_assembler`'s x64 assembler.
- Produces: the trial's verdict, which the plan of step 3 starts from.

The code under test, assembled once by a helper in the test file: entered through `CodeZone::enter`, it saves the callee-saved registers and the thread's stack pointer in the block, loads the stack pointer with the top of a `Reservation`, pushes a frame there, and for each leaf call saves its own stack pointer in the block, loads the thread's, aligned and with the convention's shadow space, calls the shim, and loads its own again. The file is `#![cfg(target_arch = "x86_64")]`; tests that use Windows' functions carry `#[cfg(windows)]`, the others run on every x64 system.

A test whose process may die runs itself again as a child (`std::env::current_exe()`, `--exact <name>`, an environment variable naming the case) and holds the child to its exit status within 30 seconds, killing only that child.

- [ ] **Step 1: Write the tests:**
  1. `code_on_its_own_stack_calls_rust_on_the_thread_s`: the leaf records the address of a local, which lies within the thread's limits, and the code answers the word it pushed before the call.
  2. `a_leaf_uses_a_deep_thread_stack`: on a thread of 8 MiB, the leaf touches 4 MiB of locals never touched before, so that Windows' stack probes and guard page work.
  3. `a_panic_caught_inside_a_leaf_goes_on`: `catch_unwind` in the leaf catches, and the code returns its answer.
  4. `a_panic_that_leaves_a_leaf_aborts`: in a child; the abort status the same panic gives when the code runs on the thread's stack.
  5. `a_leaf_enters_code_again`: a leaf calls `CodeZone::enter` with a second block, whose code goes on below the first's frames on the same own stack, eight deep; every level answers its own word. This is the callback from C.
  6. `a_fault_on_the_own_stack_ends_the_process`: in children; a read of address 0 and a push past the reservation's end with the stack pointer in the own stack, and a read of address 0 in a leaf: each ends with a failure status within the time, compared with the same fault on the thread's stack.
  7. `a_rewritten_return_address_is_taken`: the code replaces a return address on its own stack and returns to the new place; `GetProcessMitigationPolicy` with `ProcessUserShadowStackPolicy` says whether the process runs under CET's shadow stack, and the test prints it.
  8. `a_debugger_stops_the_code_and_lets_it_go_on`: a child started with `DEBUG_ONLY_THIS_PROCESS` runs `int3` on its own stack; the parent's `WaitForDebugEvent` loop reads the thread's context, finds the instruction pointer in the zone and the stack pointer in the own stack, reads the pushed word, continues, and the child exits with 0.
  9. `a_sampler_walks_a_thread_on_its_own_stack`: a second thread suspends the first 1,000 times while it alternates between the stacks, reads its context, walks it with `RtlLookupFunctionEntry` and `RtlVirtualUnwind` as a sampling profiler does, bounded to 64 frames, and resumes it; neither thread faults or hangs, and the code answers right.
  10. `the_switch_s_cost`, `#[ignore]`: 100,000,000 leaf calls with the switch and as many with today's save and realign on the thread's stack, five rounds each, alternating; prints nanoseconds a call.
- [ ] **Step 2: Run:** `cargo nextest run -p ns-memory --test own_stack`. A test that fails because of Windows and not because of the test is a result: find the cause, then try the test with the thread's stack limits in the TEB (`NT_TIB`'s `StackBase` and `StackLimit`) set to the own stack while the code runs on it, as fibers do, and record both outcomes. Leave no failing test: pin what Windows does.
- [ ] **Step 3: Measure the switch** with a release build: `cargo nextest run --release -p ns-memory --test own_stack --run-ignored only --no-capture`, the process pinned to the performance cores.
- [ ] **Step 4: Write the result** into "Conditions": what works, what needs the TEB's limits, what a debugger and a profiler see, whether CET's shadow stack is on, what could not be tried here (the kernel's own stack walk for ETW needs an elevated recording), and the verdict on decision 3. The first row of the table gets the measured cost, step 2 and `OPEN-WORK.md` the current state.
- [ ] **Step 5:** `cargo xtask gates commit memory`, then commit: `test(memory): machine code runs on a stack of its own on Windows` -- or, where the trial fails, a subject that says so.

A failed trial opens decision 3 again: the controller stops and puts it to the user.

### Task 4: The benchmarks at the batch's end

After the final whole-branch review and its fixes, so that the numbers are the reviewed code's (the user, 2026-12-22).

**Files:**
- Modify: `docs/design/execution.md` (the section Task 1 wrote)

- [ ] **Step 1: Verify** the programs: `cargo xtask gates benchmarks`. Expected: every program's outcome as recorded.
- [ ] **Step 2: Build** three builds a side by the `measuring-performance` skill, base `6019d03b`, head the reviewed commit, with its flags, paddings and paths of equal length.
- [ ] **Step 3: Time** every Are We Fast Yet program, the micro sources and Task 2's four forms, by the skill's points 3 to 8.
- [ ] **Step 4: Judge.** A slowdown the builds separate is diagnosed and fixed before the batch is finished; the fix is reviewed and what it can move is timed again.
- [ ] **Step 5: Write** the pooled times, the spread and what was not covered into the section; `cargo xtask spec`; commit: `docs: what the switch back after a collection moved`.
