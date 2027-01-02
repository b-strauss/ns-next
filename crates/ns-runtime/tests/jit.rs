//! The baseline JIT's compile trigger and its state per interpreter
//! (`docs/design/execution.md`, "The baseline JIT", "When a body
//! is compiled"). What a compiled body computes is the goldens' to pin,
//! under both lowerings; these pin when a body is compiled, whose zone it
//! runs from, and what happens when the zone is full.
#![cfg(ns_jit)]

use std::cell::RefCell;
use std::rc::Rc;

use indoc::{formatdoc, indoc};
use ns_runtime::{
    CallSiteState, EntryCounts, HostResult, HostSignal, Interpreter, JitStatistics, Lowering,
    MethodSide, Printing, Root, SourceOrigin, StressMode, Symbol, TraceCategories, TraceCategory,
    TraceEvent, TraceEventKind, TraceFilter, TraceSettings, TraceSink, Value, ValueKind,
};
use unattended::attach_unattended;

/// A trace sink that keeps every event it receives where the test reads
/// it.
struct Collector(Rc<RefCell<Vec<TraceEvent>>>);

impl TraceSink for Collector {
    fn event(&mut self, event: &TraceEvent) {
        self.0.borrow_mut().push(event.clone());
    }
}

/// `source` loaded under `lowering`, with every body's optimization
/// budget parked: these pin what baseline code does, which a request for
/// an optimization -- the leaf's call and the safepoint's exit -- would
/// change in every long loop. The budget's own tests load with
/// `load_spending_with`.
fn load_with(source: &str, lowering: Lowering) -> (Interpreter, Root) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    interpreter.set_optimization_budget(i64::MAX);
    (interpreter, class)
}

/// `source` loaded under `lowering`, every body's optimization budget the
/// JIT's own.
fn load_spending_with(source: &str, lowering: Lowering) -> (Interpreter, Root) {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .expect("resolve");
    let mut interpreter = Interpreter::bootstrap_with(lowering);
    // On whatever the environment says: these pin the JIT, and the stress
    // gate runs the suite once with `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(true);
    // Off whatever the environment says, for the same reason: a body the
    // stress mode `PATCH_STATEMENTS` patched is neither optimized nor inlined,
    // and its baseline code exits at every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    // The stress mode `STEP_DEBUGGER` is off for the same reason: a body a
    // step's one-shot breakpoints patched loses its machine code and every copy
    // that inlined it.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::StepDebugger, false);
    let class = interpreter.load_module(&resolved);
    (interpreter, class)
}

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// Instantiates `class` and sends the instance `run`, answering the
/// `SmallInteger` it answers.
fn run(interpreter: &mut Interpreter, class: &Root) -> i64 {
    let instance = expect_ok(interpreter.instantiate(class, &[]), "instantiate");
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    })
}

/// `run`, but what the JIT did while `run` ran, after the instance was
/// made, whose initializers call leaves of their own.
fn run_measured(interpreter: &mut Interpreter, class: &Root) -> (i64, JitStatistics) {
    let instance = expect_ok(interpreter.instantiate(class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let done = since(interpreter.jit_statistics(), before);
    let answer = interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    });
    (answer, done)
}

const THREE_ANSWERS: &str = indoc! {"
    class Subject = Object new () (
      answer = (
        ^14
      )
      public run = (
        ^self answer + self answer + self answer
      )
    ) : ()
"};

/// What the JIT has done since `before`.
fn since(after: JitStatistics, before: JitStatistics) -> JitStatistics {
    JitStatistics {
        compiled_bodies: after.compiled_bodies - before.compiled_bodies,
        compiled_twins: after.compiled_twins - before.compiled_twins,
        refused_bodies: after.refused_bodies - before.refused_bodies,
        bodies_exiting_at_once: after.bodies_exiting_at_once - before.bodies_exiting_at_once,
        machine_back_edges: after.machine_back_edges - before.machine_back_edges,
        safepoint_exits: after.safepoint_exits - before.safepoint_exits,
        machine_entries: after.machine_entries - before.machine_entries,
        compiled_calls: after.compiled_calls - before.compiled_calls,
        miss_leaf_calls: after.miss_leaf_calls - before.miss_leaf_calls,
        resumed_entries: after.resumed_entries - before.resumed_entries,
        materialized_frames: after.materialized_frames - before.materialized_frames,
        send_exits: after.send_exits - before.send_exits,
        breakpoint_exits: after.breakpoint_exits - before.breakpoint_exits,
        act_leaf_calls: after.act_leaf_calls - before.act_leaf_calls,
        abandoned_bodies: after.abandoned_bodies - before.abandoned_bodies,
        site_slot_hits: after.site_slot_hits - before.site_slot_hits,
        called_entries: after.called_entries - before.called_entries,
        exits: after.exits - before.exits,
        interpreted_calls: after.interpreted_calls - before.interpreted_calls,
        callees_from_cells: after.callees_from_cells - before.callees_from_cells,
        pushes_refused: after.pushes_refused - before.pushes_refused,
        stack_growths: after.stack_growths - before.stack_growths,
        stack_growth_refusals: after.stack_growth_refusals - before.stack_growth_refusals,
        leaf_calls: after.leaf_calls - before.leaf_calls,
        cuts: after.cuts - before.cuts,
        zone_compactions: after.zone_compactions - before.zone_compactions,
        freed_bodies: after.freed_bodies - before.freed_bodies,
        freed_twins: after.freed_twins - before.freed_twins,
        moved_bytes: after.moved_bytes - before.moved_bytes,
        revived_bodies: after.revived_bodies - before.revived_bodies,
        abandoned_entries_out_of_line: after.abandoned_entries_out_of_line
            - before.abandoned_entries_out_of_line,
        back_edge_switches: after.back_edge_switches - before.back_edge_switches,
        back_edge_stretch_exits: after.back_edge_stretch_exits - before.back_edge_stretch_exits,
        back_edge_compiles: after.back_edge_compiles - before.back_edge_compiles,
        safepoint_resumptions: after.safepoint_resumptions - before.safepoint_resumptions,
        compile_nanoseconds: after.compile_nanoseconds - before.compile_nanoseconds,
        optimization_requests: after.optimization_requests - before.optimization_requests,
        optimized_bodies: after.optimized_bodies - before.optimized_bodies,
        optimized_exits: after.optimized_exits - before.optimized_exits,
        abandoned_optimized_bodies: after.abandoned_optimized_bodies
            - before.abandoned_optimized_bodies,
        internal_refusals: after.internal_refusals - before.internal_refusals,
        optimize_nanoseconds: after.optimize_nanoseconds - before.optimize_nanoseconds,
        optimized_frames_materialized: after.optimized_frames_materialized
            - before.optimized_frames_materialized,
        inlined_frames_materialized: after.inlined_frames_materialized
            - before.inlined_frames_materialized,
        inlined_sites: after.inlined_sites - before.inlined_sites,
        inlined_scopes: after.inlined_scopes - before.inlined_scopes,
        type_case_arms: after.type_case_arms - before.type_case_arms,
        eliminated_blocks: after.eliminated_blocks - before.eliminated_blocks,
        materialized_blocks: after.materialized_blocks - before.materialized_blocks,
        optimized_bodies_resumed: after.optimized_bodies_resumed - before.optimized_bodies_resumed,
        customized_copies: after.customized_copies - before.customized_copies,
        dispatched_calls: after.dispatched_calls - before.dispatched_calls,
        forced_exits: after.forced_exits - before.forced_exits,
        deepest_forced_exit: after.deepest_forced_exit,
        traps: after.traps - before.traps,
        eden_full_exits: after.eden_full_exits - before.eden_full_exits,
        made_not_entrant: after.made_not_entrant - before.made_not_entrant,
        refused_for_good: after.refused_for_good - before.refused_for_good,
        invalidated_copies: after.invalidated_copies - before.invalidated_copies,
        budget_exits: after.budget_exits - before.budget_exits,
        recompilees_above: after.recompilees_above - before.recompilees_above,
        optimized_switches: after.optimized_switches - before.optimized_switches,
        optimized_switches_folding: after.optimized_switches_folding
            - before.optimized_switches_folding,
        optimized_switches_reified: after.optimized_switches_reified
            - before.optimized_switches_reified,
        optimized_switch_refusals: after.optimized_switch_refusals
            - before.optimized_switch_refusals,
        replaced_copies: after.replaced_copies - before.replaced_copies,
        scopes_left_interpreted: after.scopes_left_interpreted - before.scopes_left_interpreted,
        raw_area_frames_materialized: after.raw_area_frames_materialized
            - before.raw_area_frames_materialized,
        raw_area_frames_refused: after.raw_area_frames_refused - before.raw_area_frames_refused,
        entries_without_room: entries_since(
            after.entries_without_room,
            before.entries_without_room,
        ),
        entries_returned: entries_since(after.entries_returned, before.entries_returned),
        stands: after.stands - before.stands,
        stretches_held: after.stretches_held - before.stretches_held,
        operations_called: after.operations_called - before.operations_called,
        operations_unwound: after.operations_unwound - before.operations_unwound,
        operations_pushed: after.operations_pushed - before.operations_pushed,
        operations_by_the_loop: after.operations_by_the_loop - before.operations_by_the_loop,
        returns_into_standing: after.returns_into_standing - before.returns_into_standing,
        frames_peeled: after.frames_peeled - before.frames_peeled,
        frames_set_apart: after.frames_set_apart - before.frames_set_apart,
        frames_read: after.frames_read - before.frames_read,
        frames_passed: after.frames_passed - before.frames_passed,
        compactions_under_frames: after.compactions_under_frames - before.compactions_under_frames,
        copies_freed_under_frames: after.copies_freed_under_frames
            - before.copies_freed_under_frames,
        leaving_frames: after.leaving_frames - before.leaving_frames,
        exits_at_a_return: after.exits_at_a_return - before.exits_at_a_return,
        folding_entries_returned: after.folding_entries_returned - before.folding_entries_returned,
    }
}

/// `since`, for a count of each way into machine code.
fn entries_since(after: EntryCounts, before: EntryCounts) -> EntryCounts {
    EntryCounts {
        at_a_push: after.at_a_push - before.at_a_push,
        after_a_send: after.after_a_send - before.after_a_send,
        at_a_loop_head: after.at_a_loop_head - before.at_a_loop_head,
        by_a_call: after.by_a_call - before.by_a_call,
        by_a_closure_call: after.by_a_closure_call - before.by_a_closure_call,
        after_standing: after.after_standing - before.after_standing,
    }
}

/// The bodies the JIT compiled or found exiting at once: those it
/// took up at their second entry.
fn taken_up(statistics: JitStatistics) -> u64 {
    statistics.compiled_bodies + statistics.bodies_exiting_at_once
}

ns_runtime::for_each_lowering! {
    fn a_body_is_taken_up_at_its_second_entry(lowering) {
        let (mut interpreter, class) = load_with(THREE_ANSWERS, lowering);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        let done = since(interpreter.jit_statistics(), before);
        assert!(taken_up(done) >= 1, "`answer`, entered three times, is taken up");
        assert_eq!(done.refused_bodies, 0);
    }
}

ns_runtime::for_each_lowering! {
    /// The wall time of the baseline compiler is counted, so that a
    /// compiler thread of its own can be judged by what it would take off
    /// the mutator.
    fn compiling_takes_time_that_is_counted(lowering) {
        let (mut interpreter, class) = load_with(THREE_ANSWERS, lowering);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.compiled_bodies >= 1, "`answer` is compiled");
        assert!(done.compile_nanoseconds > 0);
    }
}

ns_runtime::for_each_lowering! {
    /// `COMPILE_EARLY`'s setting compiles every body at its first
    /// entry and enters machine code that exits at once, so that a program
    /// runs the entry stub, the exit and the resumption on every push and
    /// still answers right. The optimized lowering's `self answer` is a
    /// cached lexical send, which `run`'s machine code makes itself; the
    /// reference lowering leaves every send uncached, so that `run` leaves
    /// its machine code at its first send and the interpreter's sends call
    /// `answer`'s (`jit::called`). `OPTIMIZE_EARLY` is off: the run-out of
    /// `answer`'s budget would leave `run`'s machine code, whose next send
    /// the interpreter makes, and pushes where a compaction freed
    /// `answer`'s code meanwhile.
    fn the_stress_setting_enters_machine_code_on_every_push(lowering) {
        let (mut interpreter, class) = load_with(THREE_ANSWERS, lowering);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized {
            assert_eq!(
                done.machine_entries, 2,
                "the two base activations the host pushes, the factory's and `run`'s, run \
                 their machine code from the first"
            );
            if !a_stress_mode_is_on() {
                assert_eq!(
                    done.miss_leaf_calls + done.compiled_calls,
                    3,
                    "`run` calls `answer`'s machine code three times, the first through the miss"
                );
            }
        } else if !the_stress_mode_compact_code_is_on() {
            assert_eq!(
                done.machine_entries, 3,
                "the two base activations the host pushes, the factory's and `run`'s, and \
                 `answer`'s first push, which compiles it, run their machine code from the first"
            );
            assert_eq!(
                done.called_entries, 2,
                "the interpreter's next two sends of `answer` call its machine code"
            );
        }
        assert_eq!(done.bodies_exiting_at_once, 0, "installed, not left out");
        assert!(done.compiled_bodies >= 1);
        assert_eq!(done.refused_bodies, 0);
    }
}

ns_runtime::for_each_lowering! {
    /// A body entered while the JIT is off is refused at once, so that
    /// its later pushes never reach the JIT again: a second run refuses
    /// nothing more, and takes up fewer bodies than a run of an
    /// interpreter whose JIT was never off.
    fn a_body_entered_while_the_jit_is_off_is_refused_for_good(lowering) {
        let (mut interpreter, class) = load_with(THREE_ANSWERS, lowering);
        interpreter.set_jit_enabled(false);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.refused_bodies >= 1, "`run` and `answer` are refused");
        assert_eq!(taken_up(done), 0, "the JIT is off");

        interpreter.set_jit_enabled(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        let revived = since(interpreter.jit_statistics(), before);
        assert_eq!(revived.refused_bodies, 0, "refused once, at the first entry");

        // The same program with the JIT on from the start: whatever else
        // either run takes up -- a kernel body entered for the first
        // time -- the control also takes up `answer`, which the first
        // interpreter refused for good.
        let (mut control, control_class) = load_with(THREE_ANSWERS, lowering);
        let before = control.jit_statistics();
        assert_eq!(run(&mut control, &control_class), 42);
        let controlled = since(control.jit_statistics(), before);
        assert!(
            taken_up(revived) < taken_up(controlled),
            "not revived by turning the JIT on"
        );
    }
}

ns_runtime::for_each_lowering! {
    // spec: vm.machine.body-entered-in-its-zone
    fn a_second_interpreter_takes_up_its_own_bodies(lowering) {
        let (mut first, first_class) = load_with(THREE_ANSWERS, lowering);
        let (mut second, second_class) = load_with(THREE_ANSWERS, lowering);
        assert_eq!(run(&mut first, &first_class), 42);
        assert_eq!(run(&mut first, &first_class), 42);
        let before = second.jit_statistics();
        assert_eq!(run(&mut second, &second_class), 42);
        let done = since(second.jit_statistics(), before);
        assert!(taken_up(done) >= 1, "the second interpreter takes up `answer` itself");
    }
}

ns_runtime::for_each_lowering! {
    /// A program with more bodies than a zone holds that has room for only
    /// a few past its stubs, each starting with a template and installed
    /// by the stress setting, fills the zone, which is compacted rather
    /// than any body refused, with the output unchanged.
    fn a_zone_with_room_for_a_few_bodies_leaves_the_output_right(lowering) {
        let count: i64 = 300;
        let methods: String = (0..count)
            .map(|index| format!("  m{index} = (\n    ^{index}\n  )\n"))
            .collect();
        let sends: String = (0..count)
            .map(|index| format!("    sum:: sum + self m{index} + self m{index}.\n"))
            .collect();
        let source = formatdoc! {"
            class Subject = Object new () (
            {methods}  public run = (
                | sum |
                sum:: 0.
            {sends}    ^sum
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(&source, lowering);
        // The room past the stubs, not the zone's size, is what the test
        // fixes, since the stubs' size is the architecture's: two of the
        // program's methods, 704 bytes each on x64 with debug assertions.
        interpreter.set_jit_zone_bytes(1 << 20);
        let stubs = interpreter.table_sizes().zone_used_bytes;
        interpreter.set_jit_zone_bytes(stubs + 1_472);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), count * (count - 1));
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.compiled_bodies >= 1, "the zone holds the stubs and a body");
        assert!(done.zone_compactions >= 1, "the zone fills");
    }
}

/// Instantiates `class`, sends the instance `run` and answers what it
/// answers as the run loop's errors describe a value, each element of an
/// `Array` on its own.
fn run_described(interpreter: &mut Interpreter, class: &Root) -> Vec<String> {
    let instance = expect_ok(interpreter.instantiate(class, &[]), "instantiate");
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    interpreter.enter(|mutator| {
        let value = mutator.fetch(&answer);
        let heap = mutator.heap();
        match value.kind() {
            ValueKind::Object(object) => match heap.array_elements(object) {
                Some(elements) => elements
                    .into_iter()
                    .map(|element| heap.describe(element))
                    .collect(),
                None => vec![heap.describe(value)],
            },
            _ => vec![heap.describe(value)],
        }
    })
}

ns_runtime::for_each_lowering! {
    /// `goldens/runtime/jit/counting_loop.ns`'s loop, compiled at its
    /// first entry: its moves, constants, compares, adds and jumps are
    /// templates, so the loop runs in machine code, every iteration a
    /// back edge. The reference lowering sends `whileTrue:`, whose loop
    /// starts with a send and so runs interpreted.
    fn a_counting_loop_runs_in_machine_code(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public run = (
                |
                  sum ::= 0.
                  index ::= 1.
                |
                [index <= 1000000] whileTrue: [
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 500_000_500_000);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized {
            assert!(
                done.machine_back_edges > 0,
                "the loop closes in machine code"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The default trigger, without the stress setting: `run`'s counting
    /// loop is all templates, so its code can jump back before it exits,
    /// and the second run -- `run`'s second entry -- compiles it and enters
    /// its machine code. The reference lowering's loop starts with a send,
    /// so there `run` exits at once and is never entered. The backward
    /// jumps' trigger is set past the loop's 1,000 turns, so that the
    /// first run's loop does not compile `run` first (`jit::at_back_edge`).
    /// The stress modes that compile every body at its first entry
    /// (`MODES_THAT_COMPILE_AT_FIRST_ENTRY`) compiled it in the first run.
    fn a_body_that_loops_is_entered_at_its_second_entry(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public run = (
                |
                  sum ::= 0.
                  index ::= 1.
                |
                [index <= 1000] whileTrue: [
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_compile_at_back_jump(u32::MAX);
        assert_eq!(run(&mut interpreter, &class), 500_500);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 500_500);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized {
            assert!(done.machine_entries > 0, "the loop runs in machine code");
            assert!(
                done.compiled_bodies >= 1
                    || MODES_THAT_COMPILE_AT_FIRST_ENTRY
                        .into_iter()
                        .any(StressMode::is_on_in_environment),
                "`run`, at its second entry"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The default trigger, without the stress setting: `run` has no
    /// loop, but its code runs to a compiled send and a return before it
    /// exits, so the second run compiles it and the third, a push by the
    /// host, enters its machine code. `Subject`'s factory body, which the
    /// host's instantiation runs (`Mutator::decide_instantiation`), is
    /// compiled at its second entry too. The reference lowering sends
    /// uncached, so there `run` exits at once.
    fn a_straight_line_method_with_a_send_is_entered_at_a_push(lowering) {
        let (mut interpreter, class) = load_with(THREE_ANSWERS, lowering);
        interpreter.set_jit_counting(true);
        assert_eq!(run(&mut interpreter, &class), 42);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 42);
        assert_eq!(run(&mut interpreter, &class), 42);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(
                done.compiled_bodies, 2,
                "`run` and the host's factory body, at their second entries"
            );
            assert_eq!(done.bodies_exiting_at_once, 0);
            assert!(done.machine_entries >= 2, "a push enters `run`: {}", done.machine_entries);
        }
    }
}

/// How many elements `a_straight_line_body_is_entered_at_a_push`'s `do:`
/// visits.
const ELEMENTS: i64 = 1000;

ns_runtime::for_each_lowering! {
    /// The block `[:each | each]` runs straight to its return: `do:`'s
    /// `value:` activates it once per element, and from its second
    /// activation on, compiled, every one runs its machine code, which
    /// returns at once -- entered at an interpreter's push or called by an
    /// interpreted send or a compiled one.
    fn a_straight_line_body_is_entered_at_a_push(lowering) {
        let source = formatdoc! {"
            class Subject = Object new () (
              public run = (
                |
                  elements = Array new: {ELEMENTS}.
                |
                elements do: [:each | each].
                ^elements size.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(&source, lowering);
        interpreter.set_jit_counting(true);
        assert_eq!(run(&mut interpreter, &class), ELEMENTS);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), ELEMENTS);
        let done = since(interpreter.jit_statistics(), before);
        if !a_stress_mode_is_on() {
            let ran = done.machine_entries + done.called_entries + done.compiled_calls;
            assert!(
                ran >= ELEMENTS as u64,
                "every activation of the block runs its machine code: {ran}"
            );
            if lowering == Lowering::Optimized {
                assert_eq!(done.send_exits, 0, "no closure stub declined");
            }
        }
    }
}

ns_runtime::for_each_lowering! {
    /// `goldens/runtime/jit/overflow.ns` in brief: the largest
    /// `SmallInteger` plus one, inside a loop body run compiled, declines
    /// to the send, which answers the `LargeInteger`.
    // spec: vm.machine.decline-before-write
    fn integer_overflow_in_machine_code_answers_a_large_integer(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public run = (
                |
                  value ::= 1152921504606846973.
                  index ::= 0.
                |
                [index < 4] whileTrue: [
                  value:: value + 1.
                  index:: index + 1.
                ].
                ^value.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        assert_eq!(
            run_described(&mut interpreter, &class),
            ["1152921504606846977"]
        );
    }
}

ns_runtime::for_each_lowering! {
    /// Templated moves, then a send, at which the machine code exits, then
    /// more moves, which the interpreter runs: the frame the exit hands
    /// over is the interpreter's own, so every local the program reads
    /// afterwards is what the interpreter alone computes.
    // spec: vm.machine.baseline-frame-current
    fn a_body_exiting_mid_way_matches_the_interpreter(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              triple: value = (
                ^value * 3.
              )
              public run = (
                |
                  first ::= 5.
                  second ::= first.
                  third
                  fourth
                  fifth ::= true.
                |
                third:: self triple: second.
                fourth:: third.
                second:: nil.
                ^{first. second. third. fourth. fifth}.
              )
            ) : ()
        "};
        let (mut compiled, compiled_class) = load_with(source, lowering);
        compiled.set_stress(StressMode::CompileEarly, true);
        let before = compiled.jit_statistics();
        let in_machine_code = run_described(&mut compiled, &compiled_class);
        assert!(since(compiled.jit_statistics(), before).machine_entries >= 1);

        let (mut interpreted, interpreted_class) = load_with(source, lowering);
        interpreted.set_jit_enabled(false);
        let before = interpreted.jit_statistics();
        let by_the_interpreter = run_described(&mut interpreted, &interpreted_class);
        assert_eq!(since(interpreted.jit_statistics(), before).machine_entries, 0);

        assert_eq!(in_machine_code, by_the_interpreter);
        assert_eq!(in_machine_code, ["5", "nil", "15", "15", "true"]);
    }
}

/// A loop of 100,000 turns, each allocating an `Array` through the
/// generic leaf, so that the allocations fill eden, whose request for a
/// scavenge only a back edge's poll can notice in a loop that makes no
/// send.
const ALLOCATING_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          index ::= 0.
          last
        |
        [index < 100000] whileTrue: [
          last:: {index. index. index. index. index. index. index. index. index. index. index. index. index. index. index. index}.
          index:: index + 1.
        ].
        ^(last at: 16) + index.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Where the safepoint takes the exit, the machine code exits at the poll
    /// that found the scavenge requested, the interpreter takes the safepoint,
    /// and the frame goes back into the machine code at the loop's head, where
    /// the rest of the loop runs.
    // spec: vm.machine.safepoint-request-bits
    fn a_back_edge_poll_takes_the_safepoint(lowering) {
        let (mut interpreter, class) = load_with(ALLOCATING_LOOP, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_every_safepoint_exits(true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 199_999);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized {
            assert!(done.safepoint_exits >= 1, "a back edge found the scavenge requested");
        }
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.safepoint_resumptions >= 1,
                "the frame went back into machine code after a safepoint: {done:?}"
            );
            assert!(
                done.machine_back_edges >= 99_000,
                "the loop closes in machine code after its scavenges: {done:?}"
            );
            assert_eq!(
                done.safepoint_resumptions, done.safepoint_exits,
                "every poll's exit went back into machine code: {done:?}"
            );
        }
    }
}

/// `ALLOCATING_LOOP` with a send to a compiled method in each turn, right
/// after the allocation that may request a scavenge.
const ALLOCATING_LOOP_WITH_A_CALL: &str = indoc! {"
    class Subject = Object new () (
      successorOf: value = (
        | successor |
        successor:: value + 1.
        ^successor.
      )
      public run = (
        |
          index ::= 0.
          last
        |
        [index < 100000] whileTrue: [
          last:: {index. index. index. index. index. index. index. index. index. index. index. index. index. index. index. index}.
          index:: self successorOf: index.
        ].
        ^(last at: 16) + index.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A compiled call made while a safepoint that takes the exit is
    /// requested is refused by
    /// its callee's one depth compare, the request having lowered the
    /// depth limit word, and the interpreter takes the push.
    // spec: vm.machine.decline-before-write
    fn a_compiled_call_at_a_requested_safepoint_is_refused(lowering) {
        let (mut interpreter, class) = load_with(ALLOCATING_LOOP_WITH_A_CALL, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_every_safepoint_exits(true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 199_999);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.pushes_refused >= 1,
                "a call found the scavenge requested: {done:?}"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// An interpreted backward jump that finds a safepoint requested stops
    /// the frame at its loop's head, and once the safepoint is served the
    /// frame switches into machine code there, as the jump would have
    /// switched it: the counting loop sent once, its body compiled at its
    /// first interpreted backward jump, run while the stress mode
    /// `CLEAR_CACHES` holds the request, so that no interpreted backward jump
    /// gets past the safepoint's test -- every compile at a backward jump, and
    /// every switch, is the safepoint's. The allocating loop, with no request
    /// held, switches at its first backward jump, its scavenges' requests
    /// found by machine code's polls.
    // spec: vm.machine.switch-is-safepoint
    fn an_interpreted_back_jump_at_a_safepoint_switches_after_it(lowering) {
        let (mut interpreter, class) = load_with(ALLOCATING_LOOP, lowering);
        interpreter.set_jit_compile_at_back_jump(1);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 199_999);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.back_edge_switches >= 1, "the frame switches: {done:?}");
        }
        #[cfg(debug_assertions)]
        {
            let (mut interpreter, class) = load_with(COUNTING_LOOP, lowering);
            interpreter.set_jit_compile_at_back_jump(1);
            interpreter.set_stress(StressMode::ClearCaches, true);
            let (answer, done) = run_measured(&mut interpreter, &class);
            assert_eq!(answer, 500_500);
            if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                assert_eq!(
                    done.back_edge_compiles, 1,
                    "compiled after the first jump's safepoint: {done:?}"
                );
                assert_eq!(
                    done.back_edge_stretch_exits, 0,
                    "no interpreted jump got past the request: {done:?}"
                );
                assert!(
                    done.safepoint_resumptions >= 1,
                    "the frame went into machine code after the safepoint: {done:?}"
                );
            }
        }
    }
}

/// `ALLOCATING_LOOP` in a method of its own, `allocate:`, sent by
/// `allocateFrom:`, which `run` sends forty times from a loop the
/// interpreter runs: `allocate:`'s machine code runs below
/// `allocateFrom:`'s, called through its cell, or below the interpreter's
/// send. From the twentieth round on, `allocate:` first sends `start`,
/// whose machine code exits at its send of a message the setter of the
/// class's slot `doesNotUnderstand` answers, so that `allocate:`'s frame,
/// which stands below it, goes on in its machine code when `start`
/// returns to it, and its loop runs there.
const ALLOCATING_CALLEE: &str = indoc! {"
    class Subject = Object new (
      | public doesNotUnderstand ::= nil. |
    ) (
      allocate: round = (
        |
          index ::= round < 20 ifTrue: [0] ifFalse: [self start].
          last
        |
        [index < 10000] whileTrue: [
          last:: {index. index. index. index. index. index. index. index. index. index. index. index. index. index. index. index}.
          index:: index + 1.
        ].
        ^(last at: 16) + index.
      )
      allocateFrom: round = (
        ^self allocate: round
      )
      start = (
        self unknownStart.
        ^0
      )
      public run = (
        |
          sum ::= 0.
          round ::= 0.
        |
        [round < 40] whileTrue: [
          sum:: sum + (self allocateFrom: round).
          round:: round + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A poll that finds a safepoint requested in a called body, which takes the
/// exit, stops the body's frame at its loop's head, and once the safepoint is
/// served the frame goes back into machine code there, wherever the stop
/// reached the run loop: as the stop of a body called below a compiled sender,
/// the exit materializing both frames, or below the interpreter's send, in the
/// first twenty rounds, and as the stop of the machine code a frame went on in
/// when a send returned to it, in the last twenty. The safepoint clears the
/// request it served, so that the turn after it finds no poll to stop at: a
/// scavenge takes one poll's exit at most, and each such exit is a called
/// body's stop that goes back in here, since no request left standing stops
/// the frame again for another way back to take it. Only the optimized
/// lowering: the reference lowering's sends exit, and its answer is the same.
// spec: vm.machine.switch-is-safepoint
#[test]
fn a_called_body_goes_back_into_machine_code_after_its_safepoint() {
    let (mut interpreter, class) = load_with(ALLOCATING_CALLEE, Lowering::Optimized);
    // `run` stays interpreted, its sends calling machine code.
    interpreter.set_jit_compile_at_back_jump(u32::MAX);
    interpreter.set_jit_counting(true);
    interpreter.set_every_safepoint_exits(true);
    let scavenges = interpreter.collector_statistics().scavenges;
    let (answer, done) = run_measured(&mut interpreter, &class);
    let scavenges = interpreter.collector_statistics().scavenges - scavenges;
    assert_eq!(answer, 40 * 19_999);
    if !a_stress_mode_is_on() {
        assert!(
            done.safepoint_exits >= 1,
            "a called body's poll found the scavenge requested: {done:?}"
        );
        assert!(
            u64::try_from(scavenges).expect("a small count") >= done.safepoint_exits,
            "no poll found a served request still standing: {scavenges} scavenges, {done:?}"
        );
        assert_eq!(
            done.safepoint_resumptions, done.safepoint_exits,
            "every poll's exit went back into machine code: {done:?}"
        );
    }
}

/// A counting loop all of templates, so that its body is entered at its
/// second entry wherever the thread has the room.
#[cfg(debug_assertions)]
const COUNTING_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 1000] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// `source`'s `run` as `run_compiled` runs it with the JIT on, every
/// body's optimization budget the JIT's own.
fn run_spending(source: &str, lowering: Lowering) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_jit_counting(true);
    let before = interpreter.jit_statistics();
    let answer = run(&mut interpreter, &class);
    (answer, since(interpreter.jit_statistics(), before))
}

/// A loop of 200,000 turns, which spends far more than a body's budget
/// at its back jumps.
const HOT_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 200000] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A body that runs once and returns.
const RETURN_THREE: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        ^3
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The loop's back jumps spend `run`'s budget until it runs out: its
    /// optimization is requested, once, and its row parked, so that the
    /// rest of the loop requests nothing more. The reference lowering
    /// inlines neither block: each turn sends `value` to both, whose
    /// bodies are requested as well -- the condition's and the loop's,
    /// `run`'s own back jump spending less than either.
    fn a_hot_loop_requests_its_body_s_optimization(lowering) {
        let (answer, statistics) = run_spending(HOT_LOOP, lowering);
        assert_eq!(answer, 20_000_100_000);
        // The stress mode `DISCARD_OPTIMIZED` frees the copies the requests
        // made, and each body asks for its copy again at its next spend.
        if StressMode::DiscardOptimized.is_on_in_environment() {
            return;
        }
        let requested = match lowering {
            Lowering::Optimized => 1,
            Lowering::Reference => 2,
        };
        if spends_no_budget_in_a_loop(lowering) {
            assert!(statistics.optimization_requests <= requested);
        } else {
            assert_eq!(statistics.optimization_requests, requested);
        }
    }
}

/// Whether a stress mode keeps a hot loop's bodies from running a budget
/// out: only machine code spends one. `SUSPEND_FRAMES`'s held request stops the
/// loop at every backward jump, and the safepoint suspends its frame and
/// resumes it, a frame that goes on interpreted rather than switch back into
/// machine code at the loop's head (`vm::run`), so that after its first poll
/// the loop never runs in machine code again. Under the stress mode
/// `COMPACT_CODE` the reference lowering's `run` runs each turn in machine code
/// only up to its first send, uncached, which exits, so that it never reaches
/// its backward jump there, while its blocks, which no activation runs at a
/// safepoint, are freed at every compaction, which clears their budgets
/// (`docs/issues/0332-compaction-that-frees-live-body-forgets-optimization-budget.md`).
fn spends_no_budget_in_a_loop(lowering: Lowering) -> bool {
    let suspending = StressMode::SuspendFrames.is_on_in_environment();
    suspending || (lowering == Lowering::Reference && the_stress_mode_compact_code_is_on())
}

/// A loop whose every turn sends a method without a loop of its own,
/// which spends its budget only at its entries.
#[cfg(debug_assertions)]
const STEPPING: &str = indoc! {"
    class Subject = Object new () (
      step: value = (
        ^value + 1
      )
      public run = (
        |
          index ::= 0.
        |
        [index < 100] whileTrue: [
          index:: self step: index.
        ].
        ^index.
      )
    ) : ()
"};

/// The budget `STEPPING`'s test arms every body with: a few dozen runs'
/// worth.
#[cfg(debug_assertions)]
const STEPPING_BUDGET: i64 = 50_000;

/// An interpreter with `STEPPING` loaded under `lowering`, every body's
/// budget `STEPPING_BUDGET`, and an instance to send `run` to: the
/// stress mode `OPTIMIZE_EARLY` off, whatever the environment says, since it
/// arms every budget at 0 by design, and these pin what a budget carries.
#[cfg(debug_assertions)]
fn stepping(lowering: Lowering) -> (Interpreter, Root) {
    let (mut interpreter, class) = load_spending_with(STEPPING, lowering);
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    interpreter.set_optimization_budget(STEPPING_BUDGET);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    (interpreter, instance)
}

/// Sends `instance` `run` once, answering whether the JIT has requested
/// an optimization since `before`.
#[cfg(debug_assertions)]
fn run_stepping(interpreter: &mut Interpreter, instance: &Root, before: JitStatistics) -> bool {
    expect_ok(
        interpreter.send(instance, Symbol::intern("run"), &[]),
        "run",
    );
    since(interpreter.jit_statistics(), before).optimization_requests > 0
}

/// A full collection frees the code ids of the bodies no activation runs
/// -- `run` and `step:` between two runs -- and mints new ones for them,
/// whose rows are armed with what was left of the old: a budget spent
/// across the collection runs out at the same total as one spent without
/// it, so that a body called a little between every two collections is
/// still requested. The optimized lowering's: under the reference
/// lowering every body `STEPPING` runs would exit at once, so that none
/// is compiled and none spends. A debug build's, as `collect_now` is.
#[cfg(debug_assertions)]
// spec: vm.machine.budget-words-name-own-row
#[test]
fn a_full_collection_keeps_what_is_left_of_a_budget() {
    let lowering = Lowering::Optimized;
    {
        if the_stress_mode_compact_code_is_on() {
            // No budget runs out: the compactions free `step:`, which no
            // activation runs between two of its calls, and clear its
            // budget, so that its next compile arms a full one
            // (`docs/issues/0332-compaction-that-frees-live-body-forgets-optimization-budget.md`);
            // the exemption goes with that issue. `run` spends nothing
            // either: its first
            // call of `step:` after each compaction misses and finds it
            // uncompiled, counting its entries afresh, so that the miss
            // refuses the call (`jit::note_entry_by_call`) and `run`
            // exits at the send, and is abandoned at its sixty-fourth
            // such exit.
            return;
        }
        let (mut interpreter, instance) = stepping(lowering);
        let before = interpreter.jit_statistics();
        let runs_to_request = (1..=10_000)
            .find(|_| run_stepping(&mut interpreter, &instance, before))
            .expect("the budget runs out");
        assert!(runs_to_request >= 10, "{runs_to_request} runs");
        let (mut interpreter, instance) = stepping(lowering);
        let before = interpreter.jit_statistics();
        let half = runs_to_request * 6 / 10 + 1;
        for _ in 0..half {
            assert!(
                !run_stepping(&mut interpreter, &instance, before),
                "requested before the collection"
            );
        }
        interpreter.collect_now();
        let requested = (0..half).any(|_| run_stepping(&mut interpreter, &instance, before));
        assert!(
            requested,
            "{half} runs on either side of the collection, {runs_to_request} running out"
        );
    }
}

ns_runtime::for_each_lowering! {
    /// A body run once spends a few instructions of its budget, which
    /// requests nothing.
    fn a_body_run_once_requests_nothing(lowering) {
        let (answer, statistics) = run_spending(RETURN_THREE, lowering);
        assert_eq!(answer, 3);
        assert_eq!(statistics.optimization_requests, 0);
    }
}

/// The budget the optimizing tests arm every body with: a few thousand
/// instructions, so that a body a loop calls a few hundred times runs out.
const OPTIMIZING_BUDGET: i64 = 5_000;

/// `source`'s `run` sent `runs` times to one instance, as `run_compiled`
/// runs it with the JIT on -- every body compiled at its first entry, so
/// that the reference lowering's, which mostly exit at once, are too --
/// and every body's budget `OPTIMIZING_BUDGET`: a body whose budget runs
/// out is optimized at the safepoint its request asks for, and the pushes
/// and calls after it enter its optimized code. Answers each run's answer,
/// what the JIT did over all of them, and what it did in the last, which
/// runs after the first run's optimizations.
fn run_optimizing(
    source: &str,
    lowering: Lowering,
    runs: usize,
) -> (Vec<i64>, JitStatistics, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_jit_counting(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let mut last = before;
    let mut answers = Vec::new();
    for _ in 0..runs {
        last = interpreter.jit_statistics();
        answers.push(send_unary(&mut interpreter, &subject, "run"));
    }
    let after = interpreter.jit_statistics();
    (answers, since(after, before), since(after, last))
}

/// Whether the decisions about optimized code are pinned here: under the
/// optimized lowering with no stress mode that changes which copy of a
/// body runs when (`MODES_THAT_CHANGE_THE_COPY`). The stress mode
/// `WIDEN_INSTRUCTIONS` keeps the pins, so that it holds the tiers' decisions
/// too.
fn pins_the_tiers(lowering: Lowering) -> bool {
    lowering == Lowering::Optimized
        && !MODES_THAT_CHANGE_THE_COPY
            .into_iter()
            .any(StressMode::is_on_in_environment)
}

/// The stress modes that change which copy of a body runs when: by their
/// compactions, collections, suspensions, moves and stops, by compiling or
/// optimizing every body at once, or by leaving machine code at every
/// poll or interrupt point -- the stress mode `CLEAR_CACHES` among them, since
/// it holds the safepoint request, which every poll takes, and vacates the
/// caches there -- and by freeing the copies at every tenth interrupt point
/// optimized code passes, the stress mode `DISCARD_OPTIMIZED`. The stress mode
/// `WIDEN_INSTRUCTIONS` changes no machine code's decision. The stress mode
/// `REENTER_LOOPS` leaves baseline code at every backward jump of a body with a
/// copy, the stress mode `LEAVE_CALLERS` a copy where its frames' callees
/// return, and the stress mode `INTERPRET_CALLEES` has a copy's callees
/// interpreted.
const MODES_THAT_CHANGE_THE_COPY: [StressMode; 15] = [
    StressMode::MoveObjects,
    StressMode::CollectHeap,
    StressMode::CollectNursery,
    StressMode::SuspendFrames,
    StressMode::CompactCode,
    StressMode::CompileEarly,
    StressMode::ExitLoops,
    StressMode::OptimizeEarly,
    StressMode::ForceDeopts,
    StressMode::ClearCaches,
    StressMode::DiscardOptimized,
    StressMode::PauseDebugger,
    StressMode::ReenterLoops,
    StressMode::LeaveCallers,
    StressMode::InterpretCallees,
];

/// The squares of 1 to 100,000 summed in one loop: `run`'s back jumps
/// spend its budget in its first run, so that the second and third push
/// `run` into its optimized code.
const SUM_OF_SQUARES_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          sum:: sum + (index * index).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// The sum of the squares of 1 to 100,000.
fn expected_sum_of_squares() -> i64 {
    let count: i64 = 100_000;
    count * (count + 1) * (2 * count + 1) / 6
}

ns_runtime::for_each_lowering! {
    /// A body whose budget ran out is optimized at the next safepoint,
    /// once, and the runs that push it afterwards answer what its first
    /// run, in baseline code, answered. The optimized lowering inlines the
    /// loop's blocks, so that `run` is the only body optimized; the
    /// reference lowering's blocks are optimized as well.
    fn a_hot_body_runs_optimized_and_answers_the_same(lowering) {
        let (answers, statistics, _) = run_optimizing(SUM_OF_SQUARES_LOOP, lowering, 3);
        assert_eq!(answers, vec![expected_sum_of_squares(); 3]);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.optimized_bodies, 1);
        } else {
            assert_some_optimized(&statistics, lowering);
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A body sent once whose loop runs its budget out switches into its
    /// optimized copy within that one call, at the backward jump after the
    /// copy's install, rather than at its next push, which never comes:
    /// the answer is the interpreter's.
    // spec: vm.machine.switch-into-optimized-code
    fn a_loop_sent_once_switches_into_its_optimized_copy(lowering) {
        let (answers, statistics, _) = run_optimizing(SUM_OF_SQUARES_LOOP, lowering, 1);
        assert_eq!(answers, vec![expected_sum_of_squares()]);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_bodies, 1, "{statistics:?}");
            // One exit in all: the run-out that asks for the compile, after
            // which the frame's next backward jump is the switch.
            assert_eq!(statistics.optimization_requests, 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switches, 1, "{statistics:?}");
            assert_eq!(statistics.budget_exits, 1, "{statistics:?}");
            assert_eq!(statistics.exits, 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
        }
    }
}

/// `allocate:` makes `count` arrays in a loop of its own and is too large
/// to be inlined, so that a scavenge due meanwhile is met at its poll, its
/// senders stopped at their sends below it -- every eighth turn or so,
/// since a frame that left for the switch back runs one turn interpreted
/// first, up to the backward jump that switches it. `run:` loops over it
/// in its own frame, `through:` in that of `loop:`, which its copy
/// inlines, and `keeping:` in a frame married by a block it made and
/// keeps: its first 3,000 turns allocate nothing, which is where its
/// budget runs out and it switches into its copy.
#[cfg(debug_assertions)]
const A_LOOP_OVER_AN_ALLOCATING_LOOP: &str = indoc! {"
    class Subject = Object new (
      |
        arrays ::= 100.
        rounds ::= 2.
        kept
      |
    ) (
      public none = (
        arrays:: 0.
        rounds:: 400.
      )
      public many = (
        arrays:: 100.
        rounds:: 2.
      )
      allocate: count = (
        |
          index ::= 0.
          sum ::= 0.
          last
        |
        [index < count] whileTrue: [
          last:: {index. index. index. index. index. index. index. index}.
          sum:: sum + (last at: 1) + (last at: 2) - (last at: 3).
          sum:: sum + (last at: 4) + (last at: 5) - (last at: 6).
          sum:: sum - (last at: 7) - (last at: 8) + 1.
          index:: index + 1.
        ].
        ^sum
      )
      loop: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        [turn < turns] whileTrue: [
          total:: total + (self allocate: arrays).
          turn:: turn + 1.
        ].
        ^total
      )
      public run: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        [turn < turns] whileTrue: [
          total:: total + (self allocate: arrays).
          turn:: turn + 1.
        ].
        ^total
      )
      public through: turns = (
        |
          total ::= 0.
          round ::= 0.
        |
        [round < rounds] whileTrue: [
          total:: total + (self loop: turns).
          round:: round + 1.
        ].
        ^total
      )
      public keeping: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        kept:: [total].
        [turn < (3000 + turns)] whileTrue: [
          total:: total + (self allocate: (turn < 3000 ifTrue: [0] ifFalse: [arrays])).
          turn:: turn + 1.
        ].
        ^kept value
      )
    ) : ()
"};

/// Sends `selector` with `turns` to a `Subject` of
/// `A_LOOP_OVER_AN_ALLOCATING_LOOP` whose bodies have their copies, from
/// sends of it with `warming_turns` that make no arrays, every
/// budget then armed at `budget` and a scavenge due every 64 KiB: answers
/// what the JIT did and how many scavenges ran, the answer held to the
/// interpreter's. Every safepoint takes the exit, as one that does more
/// than collect does.
#[cfg(debug_assertions)]
fn run_over_collections(
    lowering: Lowering,
    selector: &str,
    (warming_turns, turns): (i64, i64),
    budget: i64,
) -> (JitStatistics, u64) {
    let interpreted = {
        let (mut interpreter, class) = load_with(A_LOOP_OVER_AN_ALLOCATING_LOOP, lowering);
        interpreter.set_jit_enabled(false);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        send_integer(&mut interpreter, &subject, selector, turns)
    };
    let (mut interpreter, class) = load_spending_with(A_LOOP_OVER_AN_ALLOCATING_LOOP, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_every_safepoint_exits(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    // `allocate:` gets its copy from its own loop, then its senders from
    // turns that make nothing -- `through:` one that inlines `loop:`, since
    // short loops spend their budget with a share of `through:`'s own.
    send_integer(&mut interpreter, &subject, selector, 20);
    class_answered(&mut interpreter, &subject, "none");
    for _ in 0..10 {
        send_integer(&mut interpreter, &subject, selector, warming_turns);
    }
    class_answered(&mut interpreter, &subject, "many");
    interpreter.set_optimization_budget(budget);
    interpreter.set_scavenge_threshold(64 * 1024);
    let scavenges = interpreter.collector_statistics().scavenges;
    let before = interpreter.jit_statistics();
    assert_eq!(
        send_integer(&mut interpreter, &subject, selector, turns),
        interpreted
    );
    let done = since(interpreter.jit_statistics(), before);
    let scavenges = interpreter.collector_statistics().scavenges - scavenges;
    (done, u64::try_from(scavenges).expect("a count"))
}

/// The JIT's own budget, which no loop below spends in its measured run.
#[cfg(debug_assertions)]
const PLAIN_BUDGET: i64 = 240_000;

ns_runtime::for_each_lowering! {
    /// A frame whose callee takes the exit for a scavenge at its own poll
    /// stands in its copy, while the callee's loop goes back into its own at
    /// its next backward jump, at every scavenge.
    #[cfg(debug_assertions)]
    // spec: vm.machine.standing-frames
    // spec: vm.machine.back-into-optimized-code
    fn a_caller_s_loop_stands_through_its_callee_s_exits(lowering) {
        let (statistics, scavenges) = run_over_collections(lowering, "run:", (2_000, 500), PLAIN_BUDGET);
        if pins_the_tiers(lowering) {
            assert!(scavenges >= 20, "{scavenges} scavenges");
            assert!(
                statistics.optimized_switches >= scavenges - 2,
                "{scavenges} scavenges, {statistics:?}"
            );
            assert!(statistics.returns_into_standing >= scavenges - 2, "{statistics:?}");
            assert_eq!(statistics.budget_exits, 0, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The same for a loop its caller's copy inlined.
    #[cfg(debug_assertions)]
    // spec: vm.machine.standing-frames
    fn an_inlined_loop_stands_through_its_callee_s_exits(lowering) {
        let (statistics, scavenges) = run_over_collections(lowering, "through:", (5, 250), PLAIN_BUDGET);
        if pins_the_tiers(lowering) {
            assert!(scavenges >= 20, "{scavenges} scavenges");
            assert!(
                statistics.returns_into_standing >= scavenges - 2,
                "{scavenges} scavenges, {statistics:?}"
            );
            assert_eq!(statistics.inlined_frames_materialized, 0, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The same for a reified frame, whose copy makes a block over it.
    #[cfg(debug_assertions)]
    // spec: vm.machine.standing-frames
    fn a_reified_caller_stands_through_its_callee_s_exits(lowering) {
        let (statistics, scavenges) = run_over_collections(lowering, "keeping:", (2_000, 500), 20_000);
        if pins_the_tiers(lowering) {
            assert!(scavenges >= 20, "{scavenges} scavenges");
            assert!(
                statistics.returns_into_standing >= scavenges - 2,
                "{scavenges} scavenges, {statistics:?}"
            );
            assert!(statistics.optimized_switches_reified <= 1, "{statistics:?}");
        }
    }
}

/// `work:`, inherited by `First` and `Second`, loops 20 times over
/// `allocate:`, the module's, which is too large to be inlined and makes
/// as many arrays as it is told to.
#[cfg(debug_assertions)]
const ONE_LOOP_OF_TWO_CLASSES: &str = indoc! {"
    class Subject = Object new () (
      class Base = Object new () (
        public work: count = (
          |
            total ::= 0.
            turn ::= 0.
          |
          [turn < 20] whileTrue: [
            total:: total + (allocate: count).
            turn:: turn + 1.
          ].
          ^total
        )
      ) : ()
      class First = Base new () () : ()
      class Second = Base new () () : ()
      allocate: count = (
        |
          index ::= 0.
          sum ::= 0.
          last
        |
        [index < count] whileTrue: [
          last:: {index. index. index. index. index. index. index. index}.
          sum:: sum + (last at: 1) + (last at: 2) - (last at: 3).
          sum:: sum + (last at: 4) + (last at: 5) - (last at: 6).
          sum:: sum - (last at: 7) - (last at: 8) + 1.
          index:: index + 1.
        ].
        ^sum
      )
      public first = (
        ^First new
      )
      public second = (
        ^Second new
      )
    ) : ()
"};

/// How many turns -- `work:` sent to a `First`, making `count` arrays a
/// turn of its loop, then to a `Second`, making none -- it takes until
/// `work:`'s copy for `Second` is installed, the one for `First` there
/// from the start, `None` past 1,000 turns, and how many scavenges ran
/// meanwhile.
#[cfg(debug_assertions)]
fn turns_to_the_second_copy(lowering: Lowering, count: i64) -> (Option<u64>, u64) {
    let (mut interpreter, class) = load_spending_with(ONE_LOOP_OF_TWO_CLASSES, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_every_safepoint_exits(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let first = class_answered(&mut interpreter, &subject, "first");
    let second = class_answered(&mut interpreter, &subject, "second");
    // `allocate:` gets its copy from its own loop, then `work:` the one for
    // `First` from turns that make nothing.
    send_integer(&mut interpreter, &first, "work:", 50);
    for _ in 0..1_000 {
        send_integer(&mut interpreter, &first, "work:", 0);
    }
    interpreter.set_optimization_budget(20_000);
    interpreter.set_scavenge_threshold(64 * 1024);
    let scavenges = interpreter.collector_statistics().scavenges;
    let before = interpreter.jit_statistics();
    let turns = (1..=1_000).find(|_| {
        assert_eq!(
            send_integer(&mut interpreter, &first, "work:", count),
            20 * count
        );
        assert_eq!(send_integer(&mut interpreter, &second, "work:", 0), 0);
        since(interpreter.jit_statistics(), before).optimized_bodies > 0
    });
    let scavenges = interpreter.collector_statistics().scavenges - scavenges;
    (turns, u64::try_from(scavenges).expect("a count"))
}

ns_runtime::for_each_lowering! {
    /// The budget is one per body, and a collection below a frame of `First`
    /// keeps what frames of `Second` had spent of it: `Second`'s copy comes
    /// as soon as it would without a scavenge, though one runs between any two
    /// of its frames, none of which spends the whole of the budget.
    #[cfg(debug_assertions)]
    // spec: vm.machine.switch-into-optimized-code
    fn a_collection_below_a_loop_keeps_another_class_s_wait(lowering) {
        let (undisturbed, _) = turns_to_the_second_copy(lowering, 0);
        let (turns, scavenges) = turns_to_the_second_copy(lowering, 50);
        if pins_the_tiers(lowering) {
            let undisturbed = undisturbed.expect("a copy without a scavenge");
            let turns = turns.expect("a copy across scavenges");
            assert!(undisturbed >= 5, "{undisturbed} turns");
            assert!(scavenges >= turns - 1, "{scavenges} scavenges in {turns} turns");
            assert!(turns <= 2 * undisturbed, "{turns} turns, {undisturbed} undisturbed");
        }
    }
}

/// `run:` loops over `ask:`, whose send the `Answerer` that `exiting` sets
/// does not understand and the setter of its slot `doesNotUnderstand`
/// answers: machine code leaves there, at every call. The `Understanding` that
/// `staying` sets understands it, so that `run:` gets its copy.
#[cfg(debug_assertions)]
const A_LOOP_OVER_AN_EXITING_CALLEE: &str = indoc! {"
    class Subject = Object new (
      |
        answerer ::= Understanding new.
      |
    ) (
      class Understanding = Object new () (
        public unknown = (
          ^1
        )
      ) : ()
      class Answerer = Object new (
        | public doesNotUnderstand ::= nil. |
      ) () : ()
      ask: value = (
        | answer |
        answer:: answerer unknown.
        ^value + (answer == answerer ifTrue: [1] ifFalse: [answer])
      )
      public staying = (
        answerer:: Understanding new.
      )
      public exiting = (
        answerer:: Answerer new.
      )
      public run: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        [turn < turns] whileTrue: [
          total:: (self ask: total).
          turn:: turn + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An exit at a send throws its frame out of its copy at every call, where
    /// going back at the loop's head at once would only be thrown out again:
    /// no scope is left interpreted for that.
    #[cfg(debug_assertions)]
    // spec: vm.machine.back-into-optimized-code
    fn an_exit_at_a_send_leaves_no_scope_for_a_switch(lowering) {
        let (mut interpreter, class) = load_spending_with(A_LOOP_OVER_AN_EXITING_CALLEE, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // Both receivers seen before the copy is made, so that neither traps.
        for setting in ["exiting", "staying"] {
            expect_ok(interpreter.send(&subject, Symbol::intern(setting), &[]), setting);
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 4), 4);
        }
        for _ in 0..100 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 100);
        }
        expect_ok(interpreter.send(&subject, Symbol::intern("exiting"), &[]), "exiting");
        interpreter.set_optimization_budget(PLAIN_BUDGET);
        let scavenges = interpreter.collector_statistics().scavenges;
        let before = interpreter.jit_statistics();
        for _ in 0..10 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 40), 40);
        }
        let done = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert_eq!(interpreter.collector_statistics().scavenges, scavenges);
            assert!(done.optimized_frames_materialized > 0, "{done:?}");
            assert_eq!(done.scopes_left_interpreted, 0, "{done:?}");
        }
    }
}

/// `run:` loops over `ask:`, which its copy inlines, and over `allocate:`,
/// which is too large to be: at its 11th turn `allocate:` makes `arrays`
/// arrays, and from its 31st on `ask:` is handed `other`, which `changing`
/// makes of a class it was never handed before, so that the copy traps
/// there.
/// `run:`'s frame begins its stretch, since the host pushes it.
#[cfg(debug_assertions)]
const A_LOOP_THAT_COLLECTS_THEN_TRAPS: &str = indoc! {"
    class Subject = Object new (
      |
        arrays ::= 100.
        usual = Usual new.
        other ::= Usual new.
      |
    ) (
      class Usual = Object new () (
        public weight = (
          ^1
        )
      ) : ()
      class Other = Object new () (
        public weight = (
          ^1
        )
      ) : ()
      ask: value = (
        ^value weight
      )
      allocate: count = (
        |
          index ::= 0.
          sum ::= 0.
          last
        |
        [index < count] whileTrue: [
          last:: {index. index. index. index. index. index. index. index}.
          sum:: sum + (last at: 1) + (last at: 2) - (last at: 3).
          sum:: sum + (last at: 4) + (last at: 5) - (last at: 6).
          sum:: sum - (last at: 7) - (last at: 8) + 1.
          index:: index + 1.
        ].
        ^sum
      )
      public collecting = (
        arrays:: 2000.
      )
      public changing = (
        other:: Other new.
      )
      public run: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        [turn < turns] whileTrue: [
          total:: total + (self allocate: (turn = 10 ifTrue: [arrays] ifFalse: [0])).
          total:: total + (self ask: (turn < 30 ifTrue: [usual] ifFalse: [other])).
          turn:: turn + 1.
        ].
        ^total
      )
    ) : ()
"};

/// What the JIT did, and how many scavenges ran, while `run:` of
/// `A_LOOP_THAT_COLLECTS_THEN_TRAPS`, its copy made, ran 60 turns, after
/// each of `settings` was sent, every safepoint taking the exit.
#[cfg(debug_assertions)]
fn run_after(lowering: Lowering, settings: &[&str]) -> (JitStatistics, u64) {
    let (mut interpreter, class) = load_spending_with(A_LOOP_THAT_COLLECTS_THEN_TRAPS, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_every_safepoint_exits(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..10 {
        assert_eq!(
            send_integer(&mut interpreter, &subject, "run:", 2_000),
            2_100
        );
    }
    for setting in settings {
        expect_ok(
            interpreter.send(&subject, Symbol::intern(setting), &[]),
            setting,
        );
    }
    interpreter.set_optimization_budget(PLAIN_BUDGET);
    interpreter.set_scavenge_threshold(64 * 1024);
    let made = if settings.contains(&"collecting") {
        2_000
    } else {
        100
    };
    let scavenges = interpreter.collector_statistics().scavenges;
    let before = interpreter.jit_statistics();
    assert_eq!(
        send_integer(&mut interpreter, &subject, "run:", 60),
        60 + made
    );
    let done = since(interpreter.jit_statistics(), before);
    let scavenges = interpreter.collector_statistics().scavenges - scavenges;
    (done, u64::try_from(scavenges).expect("a count"))
}

ns_runtime::for_each_lowering! {
    /// Each exit decides for itself whether it says something against the
    /// copy: a trap in a frame that begins its stretch, which nothing walks,
    /// leaves no scope for a switch though the last exit before it was a
    /// collection's, so that the frame does not go straight back to the site
    /// it trapped at and have its copy retired for it.
    #[cfg(debug_assertions)]
    // spec: vm.machine.back-into-optimized-code
    fn a_trap_after_a_collection_s_exit_leaves_no_scope_for_a_switch(lowering) {
        let (collected, scavenges) = run_after(lowering, &["collecting"]);
        let (trapped, _) = run_after(lowering, &["collecting", "changing"]);
        if pins_the_tiers(lowering) {
            assert!(scavenges >= 1, "{scavenges} scavenges");
            assert!(collected.scopes_left_interpreted >= 1, "{collected:?}");
            assert_eq!(collected.traps, 0, "{collected:?}");
            assert_eq!(trapped.traps, 1, "{trapped:?}");
            assert_eq!(
                trapped.scopes_left_interpreted, collected.scopes_left_interpreted,
                "{trapped:?}"
            );
            assert_eq!(trapped.made_not_entrant, 0, "{trapped:?}");
        }
    }
}

/// `run:` makes an `Array` of 100 elements a turn, in its own frame, which
/// begins its stretch, since the host pushes it.
#[cfg(debug_assertions)]
const A_LOOP_MAKING_ARRAYS_ITSELF: &str = indoc! {"
    class Subject = Object new () (
      public run: turns = (
        |
          total ::= 0.
          turn ::= 0.
        |
        [turn < turns] whileTrue: [
          total:: total + (Array new: 100) size.
          turn:: turn + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Where every safepoint takes the exit, an allocation that finds eden
    /// full leaves for a collection, though
    /// no safepoint is requested yet, also where the frame begins its
    /// stretch and nothing walks it: after each such exit the loop goes on
    /// interpreted and back into the copy at its next backward jump, no
    /// budget spent in between.
    #[cfg(debug_assertions)]
    // spec: vm.machine.back-into-optimized-code
    // spec: vm.machine.switch-into-optimized-code
    fn a_loop_whose_allocation_finds_eden_full_goes_back_at_its_next_turn(lowering) {
        let (mut interpreter, class) = load_spending_with(A_LOOP_MAKING_ARRAYS_ITSELF, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_every_safepoint_exits(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..10 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 2_000), 200_000);
        }
        interpreter.set_optimization_budget(PLAIN_BUDGET);
        interpreter.set_scavenge_threshold(64 * 1024);
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 2_000), 200_000);
        let done = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert!(done.eden_full_exits >= 10, "{done:?}");
            assert_eq!(done.scopes_left_interpreted, done.eden_full_exits, "{done:?}");
            assert_eq!(done.optimized_switches, done.eden_full_exits, "{done:?}");
            assert_eq!(done.budget_exits, 0, "{done:?}");
        }
    }
}

/// `run`, sent once, a loop of 100,000 turns adding `0.5` to a `Float`
/// accumulator, which the copy keeps unboxed: `run` answers the sum
/// as an integer, 50,000.
const FLOAT_SUM_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          sum:: sum + 0.5.
          index:: index + 1.
        ].
        ^sum asInteger.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A body sent once whose loop keeps a `Float` accumulator unboxed
    /// switches into its optimized copy within that one call: the poll at
    /// the loop's head holds the accumulator in a float register, its
    /// entry decodes it from the frame word the switch checked to hold a
    /// `Float`, and no switch is refused. The answer is the interpreter's.
    // spec: vm.machine.switch-into-optimized-code
    fn a_float_loop_sent_once_switches_into_its_optimized_copy(lowering) {
        let (answers, statistics, _) = run_optimizing(FLOAT_SUM_LOOP, lowering, 1);
        assert_eq!(answers, vec![50_000]);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_bodies, 1, "{statistics:?}");
            assert!(statistics.optimized_switches >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
        }
    }
}

/// `run`, sent once, a loop of 100,000 turns adding `1.0e300` to a
/// `Float` accumulator that starts at `0.0` and leaves the `SmallFloat64`
/// range at its first turn, so that its frame word holds a boxed `Float`
/// from then on: `run` answers the sum over `1.0e300`, 100,000.
const BOXED_FLOAT_SUM_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          sum:: sum + 1.0e300.
          index:: index + 1.
        ].
        ^(sum / 1.0e300 + 0.5) floor asInteger.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A loop whose `Float` accumulator is a raw double on every way in --
    /// `0.0` in, a computed sum on the back edge -- switches into its
    /// optimized copy all the same when its frame word holds a boxed
    /// `Float`, which the switch decodes: it accepts any `Float` there.
    // spec: vm.machine.switch-into-optimized-code
    fn a_boxed_float_loop_sent_once_switches_into_its_optimized_copy(lowering) {
        let (answers, statistics, _) = run_optimizing(BOXED_FLOAT_SUM_LOOP, lowering, 1);
        assert_eq!(answers, vec![100_000]);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_bodies, 1, "{statistics:?}");
            assert!(statistics.optimized_switches >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
        }
    }
}

/// Loops the copy's compile knows one `Float` of only: `kept:rare:` takes it
/// across its loop, `reset:rare:from:` has its loop give the variable the
/// `Float` of another. A frame no call before showed brings 4.5 instead. Each
/// answers it doubled, and `reset:rare:from:` the other variable's sum with it.
const LOOPS_A_FRAME_BRINGS_ANOTHER_FLOAT_TO: &str = indoc! {"
    class Subject = Object new () (
      other = (
        ^4.5
      )

      kept: turns rare: rare = (
        | value ::= 0.5. index ::= 0. |
        turns = 2 ifTrue: [value:: 0.5].
        rare ifTrue: [value:: self other].
        [index < turns] whileTrue: [index:: index + 1].
        ^value
      )

      reset: turns rare: rare from: start = (
        | base ::= start * 2.0. value index ::= 0. |
        {base}.
        value:: base.
        rare ifTrue: [value:: self other].
        [index < turns] whileTrue: [
          (turns < 10) ifTrue: [value:: base].
          index:: index + 1.
        ].
        ^{value. base}
      )

      doubled: value = (
        ^(value * 2.0) floor asInteger
      )

      public kept: turns = (
        ^doubled: (kept: turns rare: turns > 10)
      )

      public reset: turns = (
        | both = reset: turns rare: turns > 10 from: 0.25. |
        ^(doubled: (both at: 1)) + (doubled: (both at: 2))
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame that switches in at a loop's head brings a `Float` of its own,
    /// and past the loop the code answers that one and not the one every way
    /// of the graph makes: neither of a variable the loop leaves alone nor of
    /// one it gives another's `Float`.
    // spec: vm.machine.float-shadow
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_s_own_float_is_answered_past_the_loop_it_switches_in_at(lowering) {
        for (selector, known, own) in [("kept:", 1, 9), ("reset:", 2, 10)] {
            let (mut interpreter, class) =
                load_spending_with(LOOPS_A_FRAME_BRINGS_ANOTHER_FLOAT_TO, lowering);
            interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_jit_counting(true);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            for turn in 0..20_000 {
                let answer = send_integer(&mut interpreter, &subject, selector, turn % 7);
                assert_eq!(answer, known, "{selector}");
            }
            let before = interpreter.jit_statistics();
            let answer = send_integer(&mut interpreter, &subject, selector, 200_000);
            assert_eq!(answer, own, "{selector}");
            if pins_the_tiers(lowering) {
                let done = since(interpreter.jit_statistics(), before);
                assert!(done.optimized_switches >= 1, "{selector} {done:?}");
            }
        }
    }
}

/// `call:of:` calls the block it reads out of an array, which lies in the last
/// of x64's registers a value outlives a leaf call in, past the index and the
/// array, and in no slot: the receiver of a call the depth limit refuses, at
/// each of the frames of a turn as `down:below:` puts more frames below them.
const A_BLOCK_CALLED_FROM_THE_THIRD_REGISTER: &str = indoc! {"
    class Subject = Object new () (
      call: index of: blocks = (
        | block |
        {index}.
        block:: blocks at: index.
        index < 1 ifTrue: [^0].
        ^(block value) + index + (blocks at: 2)
      )

      step: count = (
        ^count = 0
          ifTrue: [0]
          ifFalse: [call: 1 of: {[step: count - 1]. count}]
      )

      down: count below: frames = (
        ^frames = 0
          ifTrue: [step: count]
          ifFalse: [(down: count below: frames - 1) + 0]
      )

      public down: count = (
        ^down: count below: 0
      )

      public overflow: frames = (
        ^[down: 100000000 below: frames] on: Error do: [:error | error return: 7]
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A refused call of a block leaves the block where the send names it, so
    /// that the interpreter sends to it again: the registers a call hands its
    /// callee something in are none an operand may lie in.
    // spec: vm.machine.decline-before-write
    fn a_block_call_refused_at_the_depth_limit_keeps_its_receiver(lowering) {
        let (mut interpreter, class) =
            load_spending_with(A_BLOCK_CALLED_FROM_THE_THIRD_REGISTER, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..200 {
            assert_eq!(send_integer(&mut interpreter, &subject, "down:", 50), 1_325);
        }
        let before = interpreter.jit_statistics();
        for frames in 0..6 {
            assert_eq!(send_integer(&mut interpreter, &subject, "overflow:", frames), 7);
        }
        let done = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert!(done.pushes_refused >= 1, "{done:?}");
        }
    }
}

/// `go:` calls `run:`, inlined into it, on blocks it makes at the send, so that
/// a block lies in a register alone when `run:` calls it; and the blocks leave
/// by a non-local return.
#[cfg(debug_assertions)]
const BLOCKS_CALLED_WHERE_THEY_ARE_MADE: &str = indoc! {"
    class Subject = Object new () (
      same: value = (
      )

      run: block = (
        ^block value
      )

      go: seed = (
        | first ::= seed. second ::= 0. third ::= seed. answer ::= seed. round ::= 0. turn ::= 0. |
        [round < (seed \\\\ 5)] whileTrue: [
          [turn < 1.5] whileTrue: [
            seed \\\\ 13 = 3 ifTrue: [second < (same: second) ifTrue: 0].
            run: [third * first \\\\ 1000 < (second - third \\\\ 1000) ifTrue: [^{}]].
            seed \\\\ 7 = 0 ifFalse: [run: [seed \\\\ 2 = [^{answer}]]].
            turn:: turn + 1.
          ].
          round:: round + 1.
        ].
        ^{}
      )

      public down: count = (
        | sum ::= 0. |
        1 to: count do: [:index |
          sum:: sum + ([(go: index) size] on: Error do: [:error | error return: 0])].
        ^sum
      )
    ) : ()
"};

/// A block's call refused while the stress mode `SUSPEND_FRAMES` holds
/// safepoints requested finds its receiver where it was, whichever of a
/// call's stubs and checks refused it.
#[cfg(debug_assertions)]
// spec: vm.machine.decline-before-write
#[test]
fn a_block_call_refused_at_a_safepoint_keeps_its_receiver() {
    let answers = |stressed: bool| {
        let (mut interpreter, class) =
            load_spending_with(BLOCKS_CALLED_WHERE_THEY_ARE_MADE, Lowering::Optimized);
        interpreter.set_jit_enabled(stressed);
        interpreter.set_stress(StressMode::OptimizeEarly, stressed);
        interpreter.set_stress(StressMode::SuspendFrames, stressed);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        send_integer(&mut interpreter, &subject, "down:", 500)
    };
    assert_eq!(answers(true), answers(false));
}

/// Loops that need the word of one `Float` outside the range an immediate
/// holds at every turn: `unchanged:` stores it into an array, `largest:` the
/// largest of three that take turns, `passed:` hands it to a send, `kept:`
/// keeps it across one and stores it, `swapped:` swaps two across one and
/// stores both, and `either:` stores it on one of two ways and once more where
/// they meet. Each answers 1 where the `Float`s are the ones it computed.
#[cfg(debug_assertions)]
const LOOPS_OF_ONE_FLOAT: &str = indoc! {"
    class Subject = Object new (
      |
        store = Array new: 3.
      |
    ) (
      scaled: turns = (
        ^(turns * 1.0e300) + 1.0
      )

      down: count with: value = (
        count = 0 ifTrue: [^value].
        ^self down: count - 1 with: value
      )

      public unchanged: turns = (
        | large = self scaled: turns. turn ::= 0. |
        [turn < turns] whileTrue: [
          store at: 1 put: large.
          turn:: turn + 1.
        ].
        ^(store at: 1) = (self scaled: turns) ifTrue: [1] ifFalse: [0]
      )

      public largest: turns = (
        | large ::= self scaled: turns. largest ::= 0.0. turn ::= 0. |
        [turn < turns] whileTrue: [
          large:: 9.0e304 - large.
          large > largest ifTrue: [largest:: large].
          store at: 1 put: largest.
          turn:: turn + 1.
        ].
        ^(store at: 1) = (9.0e304 - (self scaled: turns)) ifTrue: [1] ifFalse: [0]
      )

      public passed: turns = (
        | large = self scaled: turns. turn ::= 0. right ::= true. |
        [turn < turns] whileTrue: [
          (self down: 12 with: large) = large ifFalse: [right:: false].
          turn:: turn + 1.
        ].
        ^right ifTrue: [1] ifFalse: [0]
      )

      public kept: turns = (
        | large = self scaled: turns. turn ::= 0. |
        [turn < turns] whileTrue: [
          self down: 12 with: turn.
          store at: 1 put: large.
          turn:: turn + 1.
        ].
        ^(store at: 1) = (self scaled: turns) ifTrue: [1] ifFalse: [0]
      )

      public swapped: turns = (
        | one ::= self scaled: turns. other ::= (self scaled: turns) * 2.0. held turn ::= 0. |
        [turn < turns] whileTrue: [
          held:: one.
          one:: other.
          other:: held.
          store at: 1 put: one.
          self down: 12 with: turn.
          store at: 2 put: other.
          turn:: turn + 1.
        ].
        ^((store at: 1) = (self scaled: turns) and: [(store at: 2) = ((self scaled: turns) * 2.0)])
          ifTrue: [1] ifFalse: [0]
      )

      public either: turns = (
        | large = self scaled: turns. turn ::= 0. |
        [turn < turns] whileTrue: [
          turn \\\\ 2 = 0 ifTrue: [store at: 1 put: large].
          store at: 2 put: large.
          turn:: turn + 1.
        ].
        ^((store at: 1) = large and: [(store at: 2) = large]) ifTrue: [1] ifFalse: [0]
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Optimized code keeps the word it made of a `Float64`, across turns,
    /// ways that meet and calls: a loop that needs the word of an unchanged
    /// one at every turn makes one `Float`, not one a turn, and every use has
    /// the value.
    #[cfg(debug_assertions)]
    // spec: vm.machine.float-shadow
    // spec: semantics.number.exact
    fn a_loop_makes_one_float_of_a_double_it_needs_every_turn(lowering) {
        for loops in ["unchanged:", "largest:", "passed:", "kept:", "swapped:", "either:"] {
            let (mut interpreter, class) = load_spending_with(LOOPS_OF_ONE_FLOAT, lowering);
            interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
            interpreter.set_stress(StressMode::CompileEarly, true);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            for _ in 0..4 {
                assert_eq!(send_integer(&mut interpreter, &subject, loops, 2_000), 1, "{loops}");
            }
            interpreter.set_scavenge_threshold(64 * 1024);
            interpreter.scavenge_now();
            let before = interpreter.collector_statistics().scavenges;
            // One `Float` a turn would fill the threshold seven times.
            let answer = send_integer(&mut interpreter, &subject, loops, 20_000);
            assert_eq!(answer, 1, "{loops}");
            let scavenges = interpreter.collector_statistics().scavenges - before;
            if pins_the_tiers(lowering) {
                assert_eq!(scavenges, 0, "{loops}");
            }
        }
    }
}

/// A loop that stores one unchanged `Float64` makes one `Float` of it in a
/// body of as many registers as one may have, whose frame has words for the
/// values its code holds and none for a variable nothing reads. The bound of a
/// frame is `represent`'s
/// `a_frame_too_wide_for_a_map_to_name_a_word_is_refused`. In the optimized
/// lowering alone, since the reference lowering makes a loop of sends to
/// blocks, each a body of its own.
#[cfg(debug_assertions)]
// spec: vm.machine.float-shadow
// spec: vm.machine.raw-area
#[test]
fn a_body_of_as_many_registers_as_there_may_be_is_optimized() {
    for locals in [65_450, 65_508] {
        let declared: Vec<String> = (0..locals).map(|index| format!("local{index}")).collect();
        let source = formatdoc! {"
            class Subject = Object new (
              |
                store = Array new: 1.
              |
            ) (
              scaled: turns = (
                ^(turns * 1.0e300) + 1.0
              )
              public down: count = (
                ^count = 0 ifTrue: [0] ifFalse: [self down: count - 1]
              )
              public unchanged: turns = (
                | large = self scaled: turns. turn ::= 0. {declared} |
                [turn < turns] whileTrue: [
                  store at: 1 put: large.
                  self down: 1.
                  turn:: turn + 1.
                ].
                ^(store at: 1) = (self scaled: turns) ifTrue: [1] ifFalse: [0]
              )
            ) : ()
        ", declared = declared.join(" ")};
        let (mut interpreter, class) = load_spending_with(&source, Lowering::Optimized);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..4 {
            assert_eq!(
                send_integer(&mut interpreter, &subject, "unchanged:", 2_000),
                1
            );
        }
        interpreter.set_scavenge_threshold(64 * 1024);
        interpreter.scavenge_now();
        let before = interpreter.collector_statistics().scavenges;
        // One `Float` a turn would fill the threshold several times.
        assert_eq!(
            send_integer(&mut interpreter, &subject, "unchanged:", 20_000),
            1
        );
        let scavenges = interpreter.collector_statistics().scavenges - before;
        if pins_the_tiers(Lowering::Optimized) {
            let statistics = interpreter.jit_statistics();
            assert_eq!(scavenges, 0, "{locals} locals");
            let refused = statistics.optimization_requests - statistics.optimized_bodies;
            assert_eq!(refused, 0, "{statistics:?}");
        }
    }
}

/// `run:` keeps one `Float` outside an immediate's range in two locals, one of
/// which a block it stores at every turn copies: it answers 1 where both hold
/// what it computed.
#[cfg(debug_assertions)]
const A_FLOAT_A_BLOCK_COPIES: &str = indoc! {"
    class Subject = Object new (
      |
        store = Array new: 1.
      |
    ) (
      public run: turns = (
        | large ::= (turns * 1.0e300) + 1.0. copied = large. sum ::= 0.0. turn ::= 0. |
        [turn < turns] whileTrue: [
          store at: 1 put: [copied].
          sum:: large - copied.
          turn:: turn + 1.
        ].
        ^(sum = 0.0 and: [(store at: 1) value = large]) ifTrue: [1] ifFalse: [0]
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An exit may box one double twice, for a register whose word was made
    /// already and for one that holds it raw: the frame goes back into the code
    /// that holds one value for both, since two boxes of one double are one
    /// value.
    #[cfg(debug_assertions)]
    // spec: vm.machine.float-shadow
    // spec: vm.machine.switch-into-optimized-code
    fn a_double_an_exit_boxed_twice_is_one_value_at_the_switch(lowering) {
        let (mut interpreter, class) = load_spending_with(A_FLOAT_A_BLOCK_COPIES, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::ForceDeopts, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        for _ in 0..4 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 2_000), 1);
        }
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 20_000), 1);
        let done = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert!(done.forced_exits > 100 && done.optimized_switches > 10, "{done:?}");
            assert_eq!(done.optimized_switch_refusals, 0, "{done:?}");
        }
    }
}

/// `sumFrom:by:count:` adds `step` to `start` `count` times: `warm`
/// sends it with `Float`s, so that its copy keeps the sum unboxed, and
/// `run` with `SmallInteger`s, the sum staying one, answering 100,000.
const A_SUM_OF_EITHER_KIND: &str = indoc! {"
    class Subject = Object new () (
      sumFrom: start by: step count: count = (
        |
          sum ::= start.
          index ::= 1.
        |
        [index <= count] whileTrue: [
          sum:: sum + step.
          index:: index + 1.
        ].
        ^sum.
      )

      public warm = (
        1 to: 50 do: [:round | self sumFrom: 0.0 by: 0.5 count: 1000].
      )

      public run = (
        ^self sumFrom: 0 by: 1 count: 100000.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame whose word holds a `SmallInteger` where the copy keeps a
    /// `Float64` is refused the switch at the loop's head, as a value of
    /// another kind -- the head's entry decodes the word unchecked -- and
    /// goes on in baseline code until a copy that takes either replaces that
    /// one, answering the interpreter's sum.
    // spec: vm.machine.refusal-is-feedback
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_holding_an_integer_where_the_copy_keeps_a_float_is_refused(lowering) {
        let (mut interpreter, class) = load_spending_with(A_SUM_OF_EITHER_KIND, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        expect_ok(interpreter.send(&subject, Symbol::intern("warm"), &[]), "warm");
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 100_000);
        let done = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert_eq!(done.optimized_switch_refusals, 1, "{done:?}");
            assert_eq!(done.replaced_copies, 1, "{done:?}");
            // The addition's site has seen `Float`s alone, since a sum of two
            // `SmallInteger`s takes the baseline's fast path, which records
            // nothing: the copy that takes the frame traps there and is retired
            // for one that sends.
            assert_eq!(done.made_not_entrant, 1, "{done:?}");
            assert_eq!(done.optimized_switches, 3, "{done:?}");
        }
    }
}

/// `count:from:` counts the turns that begin with `state` holding the `mark`,
/// which every turn from `at` on leaves in it, the first having run the method
/// to the end with no such turn: the copy compiled meanwhile knows `found` as
/// a send that never ran, and `ASSIGNED` as the one way `state` comes round.
const A_VARIABLE_THAT_COMES_ROUND_ONE_WAY: &str = indoc! {"
    class Subject = Object new (
      | mark = Object new. |
    ) (
      found = (
        ^mark.
      )
      count: turns from: at = (
        |
          state ::= mark.
          index ::= 0.
          seen ::= 0.
        |
        [index < turns] whileTrue: [
          state == mark ifTrue: [seen:: seen + 1].
          index < at
            ifTrue: [state:: ASSIGNED]
            ifFalse: [
              index = at ifTrue: [self count: 100000 from: 100000].
              state:: self found.
            ].
          index:: index + 1.
        ].
        ^seen.
      )
      public run = (
        ^self count: 100000 from: 10.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// What a frame that switches at a loop's head must hold is read off what
    /// the head takes, not off what the back edge brings it: a variable every
    /// compiled way round leaves a constant, a number, a Boolean or another
    /// variable's value in, but the way into the loop anything, holds an
    /// object as the frame comes, and the frame enters, the object counted in
    /// the turn it enters at.
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_enters_with_what_only_the_back_edge_never_brings(lowering) {
        for assigned in ["3", "index", "index < turns", "seen"] {
            let source = A_VARIABLE_THAT_COMES_ROUND_ONE_WAY.replace("ASSIGNED", assigned);
            let (mut interpreter, class) = load_spending_with(&source, lowering);
            interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
            interpreter.set_stress(StressMode::CompileEarly, true);
            let (answer, statistics) = run_measured(&mut interpreter, &class);
            assert_eq!(answer, 100_000 - 10, "{assigned}");
            if pins_the_tiers(lowering) {
                assert_eq!(statistics.optimized_switch_refusals, 0, "{assigned}: {statistics:?}");
                assert!(statistics.optimized_switches >= 2, "{assigned}: {statistics:?}");
            }
        }
    }
}

/// `run`, sent once, whose loop sends `count:` 4,000 times, each a loop
/// of 100 turns: `count:`'s budget runs out first, inside one of its
/// calls, and the walk up the stack asks for `run`'s copy, which inlines
/// `count:` -- `run` having spent a share of its own in its turns.
const INNER_LOOP_SENT_FROM_A_LOOP: &str = indoc! {"
    class Subject = Object new () (
      count: limit = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          total:: total + index.
          index:: index + 1.
        ].
        ^total
      )
      public run = (
        |
          sum ::= 0.
          round ::= 0.
        |
        [round < 4000] whileTrue: [
          sum:: sum + (self count: 100).
          round:: round + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame of `count:` at its loop's backward jump switches, with
    /// `run`'s frame below it, into `run`'s copy, which inlined `count:`:
    /// at the inlined loop's head, `count:`'s activation folded into the
    /// copy's frame, and the answer is the interpreter's.
    // spec: vm.machine.switch-into-optimized-code
    fn an_inlined_loop_s_frame_switches_into_its_caller_s_copy(lowering) {
        let (answers, statistics, _) = run_optimizing(INNER_LOOP_SENT_FROM_A_LOOP, lowering, 1);
        assert_eq!(answers, vec![4_000 * (99 * 100 / 2)]);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_switches_folding >= 1, "{statistics:?}");
        }
    }
}

/// `keeping`, sent once, whose loop makes a block a turn, stores it and calls
/// it: its frame is reified at the first turn, long before its copy is
/// compiled, which makes the block over it. `run`'s block goes nowhere, so
/// that its copy eliminates it and tests for no frame's object.
const LOOPS_MAKING_A_BLOCK: &str = indoc! {"
    class Subject = Object new (
      | kept |
    ) (
      public keeping = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          kept:: [sum:: sum + index].
          kept value.
          index:: index + 1.
        ].
        ^sum.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 1.
          block
        |
        [index <= 100000] whileTrue: [
          block:: [sum:: sum + index].
          block value.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame reified by the block its loop makes every turn switches,
    /// once `keeping`'s copy is installed, into the copy, whose `MakeClosure`
    /// makes the closure over the frame's object, made in the interpreter,
    /// and whose return ends it, and answers the
    /// interpreter's sum, refused nothing.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.reify-only-in-twin
    fn a_reified_loop_enters_the_copy_itself(lowering) {
        let (answers, statistics) = send_optimizing(LOOPS_MAKING_A_BLOCK, lowering, &["keeping"]);
        assert_eq!(answers, vec![100_000 * 100_001 / 2]);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_switches_reified >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
            assert!(statistics.budget_exits <= 2, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A frame reified by a block its copy eliminates enters that copy, whose
    /// returns test for no object, refused nothing.
    // spec: vm.machine.switch-into-optimized-code
    fn a_reified_loop_enters_a_copy_that_makes_no_block(lowering) {
        let (answers, statistics) = send_optimizing(LOOPS_MAKING_A_BLOCK, lowering, &["run"]);
        assert_eq!(answers, vec![100_000 * 100_001 / 2]);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_switches_reified, 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
            assert!(statistics.budget_exits <= 2, "{statistics:?}");
        }
    }
}

/// `run` makes a block every turn, which reifies its frame, and hands
/// `check:with:` another, `HANDED`, which its copy eliminates. Where that is
/// `pass`, the copy holds it at the loop's head: it takes no frame there, so
/// that it can never take `run`'s.
const A_REIFIED_FRAME_BESIDE_AN_ELIMINATED_BLOCK: &str = indoc! {"
    class Subject = Object new () (
      check: value with: block = (
        block value: value.
      )
      public run = (
        |
          index ::= 0.
          pass = [:value | value].
          kept
        |
        [index < 100000] whileTrue: [
          kept:: [index].
          index:: index + 1.
          self check: index with: HANDED.
        ].
        ^kept value.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A reified frame whose own copy can never take it -- the copy takes a
    /// frame at none of its loops' heads -- is not sent to the interpreter at every budget
    /// to find no copy there: its run-outs wait the plain wait in its
    /// baseline twin.
    // spec: vm.machine.switch-into-optimized-code
    fn a_reified_frame_no_copy_takes_is_not_sent_to_switch(lowering) {
        let source = A_REIFIED_FRAME_BESIDE_AN_ELIMINATED_BLOCK.replace("HANDED", "pass");
        let (answers, statistics, _) = run_optimizing(&source, lowering, 1);
        assert_eq!(answers, vec![100_000]);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switches, 0, "{statistics:?}");
            // The exits of the run-outs that asked for the copies, not
            // one at each of the hundreds of run-outs after them.
            assert!(statistics.budget_exits < 10, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// An eliminated block that lives within a turn alone keeps no frame out:
    /// the back edge leaves it in a register that nothing reads from the
    /// loop's head on, and a frame, reified or not, enters there.
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_enters_past_an_eliminated_block_the_head_needs_no_more(lowering) {
        let source =
            A_REIFIED_FRAME_BESIDE_AN_ELIMINATED_BLOCK.replace("HANDED", "[:value | value]");
        let (answers, statistics, _) = run_optimizing(&source, lowering, 1);
        assert_eq!(answers, vec![100_000]);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_switches_reified >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_switch_refusals, 0, "{statistics:?}");
            assert!(statistics.budget_exits < 10, "{statistics:?}");
        }
    }
}

/// `chosen` hands a block to `evaluate:`, a lexical send past depth 0 --
/// its receiver the enclosing `Subject`, which only the send's own walk
/// out finds -- and the block's non-local return answers `chosen`'s
/// value; `run` sends `chosen` in a loop, so that a copy holding the send
/// is optimized.
const A_BLOCK_HANDED_TO_A_LEXICAL_SEND_PAST_DEPTH_ZERO: &str = indoc! {"
    class Subject = Object new () (
      class Holder = () (
        public chosen = (
          ^(evaluate: [^7]) + 100
        )
      )
      evaluate: block = (
        block value.
        ^0
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          holder ::= Holder new.
        |
        [index < 100000] whileTrue: [
          sum:: sum + holder chosen.
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block handed to a lexical send past depth 0 is created: the
    /// graph sends such a site, whose receiver it does not test, so the
    /// plan inlines nothing there and lets the block escape through it,
    /// and the send hands `evaluate:` the closure, never the `nil` an
    /// eliminated block's register holds.
    // spec: vm.machine.eliminated-block-made-once
    fn a_block_handed_to_a_lexical_send_past_depth_zero_is_created(lowering) {
        let (answers, statistics, _) =
            run_optimizing(A_BLOCK_HANDED_TO_A_LEXICAL_SEND_PAST_DEPTH_ZERO, lowering, 3);
        assert_eq!(answers, vec![700_000; 3]);
        assert_some_optimized(&statistics, lowering);
    }
}

/// Assignments through a setter of the program's own, `keep:`, which
/// evaluates the block it is handed, each read for its value, the block:
/// `returned` answers it, `handed` hands it on and `chosen` takes one of
/// two, a round adding 1, 4 and 8 or 16; `valued` sends it `value` in a
/// loop of its own, adding 2 a turn, so that it runs its budget out
/// whatever becomes of the methods it sends: the stress mode `COMPACT_CODE`
/// frees those, and their budgets with them, at every compaction.
const A_BLOCK_AN_ASSIGNMENT_ANSWERS: &str = indoc! {"
    class Subject = Object new (
      | kept ::= 0. |
    ) (
      keep: block = (
        kept:: block value
      )
      evaluate: block = (
        ^block value
      )
      returned = (
        ^keep:: [1]
      )
      valued = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (keep:: [2]) value.
          index:: index + 1.
        ].
        ^sum
      )
      handed = (
        ^evaluate: (keep:: [4])
      )
      chosen: first = (
        ^(first ifTrue: [keep:: [8]] ifFalse: [keep:: [16]]) value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + returned value + handed + (chosen: index \\\\ 2 = 0).
          index:: index + 1.
        ].
        ^sum + valued
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An assignment through a setter answers what was assigned, a block
    /// the compile knows as any other value, though the setter is inlined
    /// with it: the block outlives the send in its argument slot, so that
    /// what reads the assignment reads the block, never the `nil` an
    /// eliminated block's register holds.
    // spec: vm.machine.eliminated-block-made-once
    // spec: vm.compiler.argument-slots-top-live-registers
    fn a_block_an_assignment_through_a_setter_answers_is_the_block(lowering) {
        let (answers, statistics, _) =
            run_optimizing(A_BLOCK_AN_ASSIGNMENT_ANSWERS, lowering, 3);
        assert_eq!(answers, vec![3_000 * (1 + 2 + 4 + 12); 3]);
        assert_some_optimized(&statistics, lowering);
    }
}

/// `answer` hands a block to a method inlined with it and stops, if at
/// all, past that send, where it adds; it loops itself, so that it runs
/// its budget out whatever becomes of the methods it sends. `named` does
/// so with a block a local holds, after a send whose answer lies in the
/// slot: a callee with a frame has the block copied there, and one
/// answered without a frame leaves the answer.
const A_BLOCK_HANDED_ON_BEFORE_AN_ADDITION: &str = indoc! {"
    class Subject = Object new (
      | turns = 3000. |
    ) (
      evaluate: block = (
        ^block value
      )
      one = (
        ^1
      )
      answer = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < turns] whileTrue: [
          sum:: (evaluate: [6]) + one + sum.
          index:: index + 1.
        ].
        ^sum
      )
      named = (
        | block = [3]. |
        one.
        ^(evaluate: block) + one
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < turns] whileTrue: [
          sum:: sum + named.
          index:: index + 1.
        ].
        ^sum + answer
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// While a debugger keeps every variable, a frame past a send keeps
    /// the send's argument slot as well, and optimized code says of the
    /// block the compile eliminated there that it is the block. Where the
    /// slot may hold the block or what it held before, the block is made,
    /// since no description could say which. The replay, which reads every
    /// description back, refuses a compile that forgets a block a slot
    /// holds.
    // spec: vm.machine.optimized-frame-is-interpreters
    fn a_block_in_a_slot_is_described_past_its_send_under_a_debugger(lowering) {
        let (mut interpreter, class) =
            load_spending_with(A_BLOCK_HANDED_ON_BEFORE_AN_ADDITION, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let _remote = attach_unattended(&mut interpreter);
        assert!(interpreter.keeps_every_variable());
        let before = interpreter.jit_statistics();
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3_000 * (7 + 4));
        }
        let statistics = since(interpreter.jit_statistics(), before);
        assert_some_optimized(&statistics, lowering);
    }
}

/// `run` makes two blocks over `sum` before its loop, which reifies its
/// frame, keeps them in slots, and adds every index through one of them;
/// `afterwards`, sent after `run` returned, adds through the one and
/// reads through the other: the blocks reach `sum` wherever the frame
/// keeps it -- its registers by reference, under the reference lowering,
/// which the frame's divorce keeps for the frame object -- before the
/// switch into the copy, after it, and after the return.
const BLOCKS_OVER_A_SWITCHED_FRAME: &str = indoc! {"
    class Subject = Object new (
      |
        writer
        reader
      |
    ) (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        writer:: [:value | sum:: sum + value].
        reader:: [sum].
        [index <= 100000] whileTrue: [
          writer value: index.
          index:: index + 1.
        ].
        ^reader value.
      )
      public afterwards = (
        writer value: 1000.
        ^reader value.
      )
    ) : ()
"};

/// `selectors`, each a unary send to one instance of `source`'s class, in
/// order, as `run_optimizing` runs `run`: answers each answer and what the
/// JIT did over all of them.
fn send_optimizing(
    source: &str,
    lowering: Lowering,
    selectors: &[&str],
) -> (Vec<i64>, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_jit_counting(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let answers = selectors
        .iter()
        .map(|selector| send_unary(&mut interpreter, &subject, selector))
        .collect();
    (answers, since(interpreter.jit_statistics(), before))
}

ns_runtime::for_each_lowering! {
    /// Blocks made before the switch write and read the frame's variables after
    /// the frame switched into its copy, and after its return divorced it, as
    /// the interpreter's would.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.reify-only-in-twin
    fn blocks_made_before_the_switch_see_the_copy_s_frame(lowering) {
        let (answers, statistics) =
            send_optimizing(BLOCKS_OVER_A_SWITCHED_FRAME, lowering, &["run", "afterwards"]);
        let sum = 100_000 * 100_001 / 2;
        assert_eq!(answers, vec![sum, sum + 1000]);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.optimized_switches_reified, 1, "{statistics:?}");
        }
    }
}

/// `add:to:`, called in `run`'s loop, makes two blocks past index 9000, long
/// after its copy was compiled, and `keep:and:or:` stores both. `add:to:` is
/// too large to be inlined into `run`'s copy, which would leave the making to
/// the interpreter. `warmed` makes them once, and `both` runs the last two.
const TWO_BLOCKS_PAST_THE_COPY: &str = indoc! {"
    class Subject = Object new (
      |
        public first
        public second
      |
    ) (
      keep: one and: other or: sum = (
        first:: one.
        second:: other.
        ^sum
      )
      add: index to: total = (
        | padding ::= 0. |
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        ^padding + (self
          keep: (index > 9000 ifTrue: [[total]] ifFalse: [nil])
          and: (index > 9000 ifTrue: [[index]] ifFalse: [nil])
          or: total + index)
      )
      public warmed = (
        ^self add: 9001 to: 0
      )
      public both = (
        ^first value + second value
      )
      public run = (
        |
          total ::= 0.
          index ::= 1.
        |
        [index <= 10000] whileTrue: [
          total:: self add: index to: total.
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Optimized code makes the frame object its first block names and hands
    /// the second the same one, without the baseline body's twin: no
    /// activation of `add:to:` in machine code made a block before its copy
    /// was compiled, so that one would be compiled now.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.activation.reify-once
    fn two_blocks_of_an_optimized_method_share_one_home(lowering) {
        let (mut interpreter, class) = load_spending_with(TWO_BLOCKS_PAST_THE_COPY, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // A first entry, interpreted, so that the copy expects the blocks
        // though no machine code of the body's has made one.
        interpreter.set_stress(StressMode::CompileEarly, false);
        assert_eq!(send_unary(&mut interpreter, &subject, "warmed"), 9_001);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 50_005_000);
        let statistics = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert_some_optimized(&statistics, lowering);
            assert_eq!(statistics.compiled_twins, 0, "{statistics:?}");
        }
        let blocks = ["first", "second"].map(|selector| {
            expect_ok(
                interpreter.send(&subject, Symbol::intern(selector), &[]),
                selector,
            )
        });
        interpreter.enter(|mutator| {
            let homes = blocks.each_ref().map(|block| {
                let heap = mutator.heap();
                let closure = mutator.fetch(block).as_object().expect("a closure");
                let mut frame = heap.closure_captured_frame(closure).expect("a captured frame");
                while let Some(home) = heap.frame_home(frame) {
                    frame = home;
                }
                frame
            });
            assert!(homes[0].same(homes[1]), "the blocks of one activation name one home");
        });
        assert_eq!(send_unary(&mut interpreter, &subject, "both"), 50_005_000);
    }
}

/// `find:`, called in `run`'s loop, makes a block that returns from it past
/// index 9000 and hands it on: `keep:` stores it and runs it while `find:`
/// runs. Both are too large to be inlined, as a method's block that ends an
/// inlined scope, or passes one, is returned from by the interpreter.
/// `afterwards` runs the last one once `find:` has returned, and `warmed` makes
/// and runs one.
const A_BLOCK_THAT_RETURNS_FROM_OPTIMIZED_CODE: &str = indoc! {"
    class Subject = Object new (
      | kept |
    ) (
      keep: block = (
        | padding ::= 0. |
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        kept:: block.
        ^block isNil ifTrue: [padding] ifFalse: [block value]
      )
      find: index = (
        | padding ::= 0. |
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        ^(self keep: (index > 9000 ifTrue: [[^index * 2]] ifFalse: [nil])) + index + padding
      )
      public warmed = (
        ^self find: 9001
      )
      public run = (
        |
          total ::= 0.
          index ::= 1.
        |
        [index <= 10000] whileTrue: [
          total:: total + (self find: index).
          index:: index + 1.
        ].
        ^total
      )
      public afterwards = (
        ^kept value
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The `^` of a block optimized code made returns from the activation
    /// that made it while it runs, ending the object the block names, so
    /// that the same block answers `cannotReturn:` once the method is gone.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.machine.cut-pops-as-returns-pop
    // spec: runtime.unwind
    fn a_block_returns_from_its_optimized_method_while_it_runs(lowering) {
        let source = A_BLOCK_THAT_RETURNS_FROM_OPTIMIZED_CODE;
        let (mut interpreter, class) = load_spending_with(source, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // A first entry, interpreted, so that the copy expects the blocks
        // though no machine code of the body's has made one.
        interpreter.set_stress(StressMode::CompileEarly, false);
        assert_eq!(send_unary(&mut interpreter, &subject, "warmed"), 18_002);
        interpreter.set_stress(StressMode::CompileEarly, true);
        let before = interpreter.jit_statistics();
        let twice_past_nine_thousand: i64 = (9_001..=10_000).sum();
        assert_eq!(
            send_unary(&mut interpreter, &subject, "run"),
            10_000 * 10_001 / 2 + twice_past_nine_thousand
        );
        let statistics = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert_some_optimized(&statistics, lowering);
            assert_eq!(statistics.compiled_twins, 0, "{statistics:?}");
            assert!(statistics.cuts >= 900, "{statistics:?}");
        }
        match interpreter.send(&subject, Symbol::intern("afterwards"), &[]) {
            Err(HostSignal::Error(error)) => {
                assert!(error.message.contains("cannotReturn"), "{}", error.message);
            }
            Ok(_) => panic!("a block returned from a method that had ended"),
            Err(HostSignal::Return) => panic!("a non-local return escaped"),
        }
    }
}

/// `keeping`, no Boolean, keeps the closure a conditional on it makes, which
/// reads and writes its method's variable by reference, and runs it at each
/// `value`: in the loop of the method, which reads and writes the variable
/// too, and once the method has returned. What the variable holds differs:
/// `tagged:` a `SmallInteger`; `raw:` a `Float` the loop computes; `cased:`
/// what `twice:` sends `+` to, a `Float` until the block writes a `Vec` at
/// some turns; `checked:` a `Float` until the block writes a
/// `SmallInteger`. `beside:` computes a `Float` no block names, beside one
/// a block does.
const A_BLOCK_AND_ITS_METHOD_SHARE_A_VARIABLE: &str = indoc! {"
    class Subject = Object new (
      |
        keeping = Keeping new.
        vec = Vec new.
      |
    ) (
      class Keeping = Object new (
        | held ::= nil. |
      ) (
        public ifTrue: action = (
          held:: action.
        )
        public value = (
          ^held value
        )
      )
      class Vec = Object new () (
        public + other = (
          ^41
        )
      )
      twice: value = (
        ^value + value
      )
      tagged: limit = (
        |
          shared ::= 0.
          sum ::= 0.
          index ::= 0.
        |
        keeping ifTrue: [
          shared:: shared + 3.
          shared
        ].
        [index < limit] whileTrue: [
          shared:: shared + index.
          keeping value.
          sum:: sum + shared.
          index:: index + 1.
        ].
        ^sum
      )
      raw: limit = (
        |
          shared ::= 0.5.
          sum ::= 0.0.
          index ::= 0.
        |
        keeping ifTrue: [
          shared:: shared + 3.0.
          shared asInteger
        ].
        [index < limit] whileTrue: [
          shared:: shared + 1.0.
          keeping value.
          sum:: sum + shared.
          index:: index + 1.
        ].
        ^sum asInteger
      )
      cased: limit = (
        |
          shared ::= 0.5.
          sum ::= 0.0.
          index ::= 0.
        |
        keeping ifTrue: [
          index \\\\ 7 = 3 ifTrue: [shared:: vec].
          index
        ].
        [index < limit] whileTrue: [
          shared:: 1.5 * 2.0.
          keeping value.
          sum:: sum + (self twice: shared).
          index:: index + 1.
        ].
        ^sum asInteger
      )
      checked: limit = (
        |
          shared ::= 0.5.
          sum ::= 0.0.
          index ::= 0.
        |
        keeping ifTrue: [
          index \\\\ 7 = 3 ifTrue: [shared:: index].
          index
        ].
        [index < limit] whileTrue: [
          shared:: 1.5 * 2.0.
          keeping value.
          sum:: sum + (shared * 2.0).
          index:: index + 1.
        ].
        ^sum asInteger
      )
      beside: limit = (
        |
          shared ::= 0.
          alone ::= 0.5.
          index ::= 0.
        |
        keeping ifTrue: [
          shared:: shared + 3.
          shared
        ].
        [index < limit] whileTrue: [
          alone:: alone + 1.0.
          keeping value.
          alone:: alone * 1.0.
          index:: index + 1.
        ].
        ^alone asInteger + shared
      )
      public tagged = (
        ^(self tagged: 20000) + keeping value + keeping value
      )
      public raw = (
        ^(self raw: 20000) + keeping value + keeping value
      )
      public cased = (
        ^(self cased: 20000) + keeping value + keeping value
      )
      public checked = (
        ^(self checked: 20000) + keeping value + keeping value
      )
      public beside = (
        ^(self beside: 20000) + keeping value + keeping value
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A kept fallback block and the method whose variable it names see each
    /// other's writes while the method runs in optimized code, whatever the
    /// copy would otherwise have kept of the variable across the block's run,
    /// and the block goes on with the variable once the method has returned.
    // spec: vm.machine.fallback-closure-as-interpreter
    // spec: vm.machine.reify-only-in-twin
    fn a_kept_fallback_block_and_its_method_share_a_variable(lowering) {
        let source = A_BLOCK_AND_ITS_METHOD_SHARE_A_VARIABLE;
        for selector in ["tagged", "raw", "cased", "checked", "beside"] {
            let (mut interpreter, class) = load_with(source, lowering);
            interpreter.set_jit_enabled(false);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let interpreted = send_unary(&mut interpreter, &subject, selector);
            let (answers, statistics) = send_optimizing(source, lowering, &[selector, selector]);
            assert_eq!(answers, [interpreted, interpreted], "{selector}");
            if pins_the_tiers(lowering) {
                assert!(
                    statistics.optimized_switches_reified >= 1,
                    "{selector}: {statistics:?}"
                );
            }
        }
    }
}

/// `ending:`, called in `run`'s loop, keeps a fallback block that names
/// `shared`, writes `shared`, and returns by the `^` of a block its copy
/// inlines, before anything but the copy's own registers has the last value
/// written; `run` then runs the kept block on what the return left. `ending:`
/// is too large to be inlined into `run`'s copy.
const A_RETURN_FROM_AN_INLINED_BLOCK_PAST_A_KEPT_ONE: &str = indoc! {"
    class Subject = Object new (
      | keeping = Keeping new. |
    ) (
      class Keeping = Object new (
        | held ::= nil. |
      ) (
        public ifTrue: action = (
          held:: action.
        )
        public value = (
          ^held value
        )
      )
      apply: action with: value = (
        ^action value: value
      )
      ending: limit = (
        |
          shared ::= 0.
          index ::= 0.
          padding ::= 0.
        |
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        keeping ifTrue: [
          shared:: shared + 3.
          shared
        ].
        [true] whileTrue: [
          index:: index + 1.
          shared:: shared + index.
          self apply: [:each | each >= limit ifTrue: [^each]] with: index.
        ].
        ^padding
      )
      public run = (
        |
          sum ::= 0.
          turn ::= 0.
        |
        [turn < 4000] whileTrue: [
          sum:: sum + (self ending: 10) + keeping value + keeping value.
          turn:: turn + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The `^` of a block a copy inlined returns from a frame whose
    /// variables a kept block names with every one of them as the code last
    /// wrote it, so that the block goes on with those values.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.machine.fallback-closure-as-interpreter
    fn a_return_from_an_inlined_block_leaves_a_kept_block_its_variable(lowering) {
        let source = A_RETURN_FROM_AN_INLINED_BLOCK_PAST_A_KEPT_ONE;
        let (mut interpreter, class) = load_spending_with(source, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // The kept block answers 55 + 3, then 58 + 3, after `ending:` 10.
        let expected = 4_000 * (10 + 58 + 61);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
        let statistics = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            assert_eq!(
                (statistics.compiled_twins, statistics.materialized_blocks),
                (0, 0),
                "the copy makes, runs and returns: {statistics:?}"
            );
            assert!(statistics.optimized_exits < 100, "{statistics:?}");
        }
    }
}

/// `run` loops with a block that returns from it non-locally, made every turn,
/// which reifies its frame: `check:ifFound:`, too large to be inlined, stores
/// the block and runs it at 99,999, whose `^` returns from `run`'s frame in its
/// copy; `around` is the home of a block `inner`'s loop runs at 99,999, whose
/// `^` passes `inner`'s frame in the copy.
const A_NON_LOCAL_RETURN_THROUGH_A_REIFIED_COPY: &str = indoc! {"
    class Subject = Object new (
      | kept |
    ) (
      check: value ifFound: block = (
        | padding ::= 0. |
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        padding:: padding + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1 + 1 - 1.
        kept:: block.
        value = 99999 ifTrue: [block value: value].
        ^padding
      )
      public run = (
        | index ::= 1. |
        [index <= 100000] whileTrue: [
          self check: index ifFound: [:value | ^value * 2].
          index:: index + 1.
        ].
        ^0.
      )
      inner: block = (
        | index ::= 1. |
        [index <= 100000] whileTrue: [
          kept:: [index].
          self check: index ifFound: block.
          index:: index + 1.
        ].
        ^0.
      )
      public around = (
        self inner: [:value | ^value * 3].
        ^1.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A non-local return whose home is a reified frame in its copy
    /// returns from it, divorcing it, and one that passes such a frame
    /// pops it on the way, as the interpreter's unwinder would.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_non_local_return_goes_through_a_reified_copy(lowering) {
        let (answers, statistics) =
            send_optimizing(A_NON_LOCAL_RETURN_THROUGH_A_REIFIED_COPY, lowering, &["run", "around"]);
        assert_eq!(answers, vec![99_999 * 2, 99_999 * 3]);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_switches_reified >= 2, "{statistics:?}");
        }
    }
}

/// Conditionals on a receiver that is no Boolean, `Keeping`, which keeps
/// the fallback closure: one that reads and writes its frame by reference,
/// so that the frame retains its registers, and that runs again once the
/// frame is gone, on what its divorce copied. `short:then:`'s frame moves
/// into its body's baseline twin at the closure, `long:then:`'s from its
/// loop on into its copy; each then returns, or is passed
/// by the `^` of the block it is handed. `longHome:`'s is itself the home
/// of such a `^`.
const A_FRAME_THAT_RETAINS_ITS_REGISTERS: &str = indoc! {"
    class Subject = Object new (
      |
        keeping = Keeping new.
      |
    ) (
      class Keeping = Object new (
        | held ::= nil. |
      ) (
        public ifTrue: action = (
          held:: action.
        )
        public value = (
          ^held value
        )
      )
      short: start then: block = (
        | count ::= start. |
        keeping ifTrue: [
          count:: count + 1.
          count
        ].
        block value.
        ^count
      )
      shortPassed: start = (
        self short: start then: [
          ^start + 1000
        ].
        ^0
      )
      long: limit then: block = (
        |
          count ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          count:: count + index.
          keeping ifTrue: [
            count:: count + 1.
            count
          ].
          index:: index + 1.
        ].
        block value.
        ^count
      )
      run: block = (
        ^block value
      )
      longHome: limit = (
        |
          count ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          count:: count + index.
          keeping ifTrue: [
            count:: count + 1.
            count
          ].
          index:: index + 1.
        ].
        self run: [
          ^count + 1000
        ].
        ^0
      )
      longPassed: limit = (
        self long: limit then: [
          ^limit + 1000
        ].
        ^0
      )
      public shortReturns = (
        | sum ::= 0. |
        1 to: 50 do: [:start |
          sum:: sum + (self short: start then: [0]).
          sum:: sum + (keeping value * 2) + keeping value
        ].
        ^sum
      )
      public shortCuts = (
        | sum ::= 0. |
        1 to: 50 do: [:start |
          sum:: sum + (self shortPassed: start).
          sum:: sum + (keeping value * 2) + keeping value
        ].
        ^sum
      )
      public longReturns = (
        | sum ::= 0. |
        1 to: 12 do: [:round |
          sum:: sum + (self long: round * round * 100 then: [0]).
          sum:: sum + (keeping value * 2) + keeping value
        ].
        ^sum
      )
      public longHomeOfACut = (
        | sum ::= 0. |
        1 to: 12 do: [:round |
          sum:: sum + (self longHome: round * round * 100).
          sum:: sum + (keeping value * 2) + keeping value
        ].
        ^sum
      )
      public longPassed = (
        | sum ::= 0. |
        1 to: 12 do: [:round |
          sum:: sum + (self longPassed: round * round * 100).
          sum:: sum + (keeping value * 2) + keeping value
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame that retains its registers is divorced with them copied out
    /// wherever machine code pops it -- at its return from its body's baseline
    /// twin and from its copy, where a cut passes it and where a cut ends at it
    /// -- so that the closure that kept it goes on with the variables as the
    /// interpreter's does. The optimized lowering's half is the one that finds
    /// a missing divorce: the reference lowering's holds the answers alone, and
    /// stayed green with each of the divorces left out.
    // spec: vm.machine.cut-pops-as-returns-pop
    // spec: vm.machine.fallback-closure-as-interpreter
    // spec: vm.machine.reify-only-in-twin
    fn a_frame_that_retains_its_registers_leaves_them_to_its_closure(lowering) {
        for (selector, in_the_copy, cut) in [
            ("shortReturns", false, false),
            ("shortCuts", false, true),
            ("longReturns", true, false),
            ("longHomeOfACut", true, true),
            ("longPassed", true, true),
        ] {
            let source = A_FRAME_THAT_RETAINS_ITS_REGISTERS;
            let (mut interpreter, class) = load_with(source, lowering);
            interpreter.set_jit_enabled(false);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let interpreted = send_unary(&mut interpreter, &subject, selector);
            let (answers, statistics) = if in_the_copy {
                send_optimizing(source, lowering, &[selector])
            } else {
                let (mut interpreter, class) = load_with(source, lowering);
                let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
                let warmed = send_unary(&mut interpreter, &subject, selector);
                let before = interpreter.jit_statistics();
                let answer = send_unary(&mut interpreter, &subject, selector);
                assert_eq!(warmed, interpreted, "{selector}");
                (vec![answer], since(interpreter.jit_statistics(), before))
            };
            assert_eq!(answers, [interpreted], "{selector}");
            if pins_the_tiers(lowering) {
                let reified = statistics.optimized_switches_reified;
                assert_eq!(reified > 0, in_the_copy, "{selector}: {statistics:?}");
                assert_eq!(statistics.cuts > 0, cut, "{selector}: {statistics:?}");
                if !in_the_copy {
                    assert_eq!(
                        statistics.exits, statistics.safepoint_exits,
                        "{selector}: {statistics:?}"
                    );
                }
            }
        }
    }
}

/// `run` keeps a block made before its loop, which reifies its frame, and
/// sends `step:` every turn, which its copy inlines: at 50,000 the inlined
/// `step:` makes a block that escapes into a slot, which optimized code
/// leaves to the interpreter, the exit materializing the inlined scope's
/// frame above `run`'s, which goes on in its body's baseline twin until
/// it switches again.
const AN_EXIT_FROM_A_REIFIED_COPY: &str = indoc! {"
    class Subject = Object new (
      |
        kept
        last
      |
    ) (
      step: value = (
        value = 50000 ifTrue: [last:: [value]].
        ^value.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        kept:: [sum].
        [index <= 100000] whileTrue: [
          sum:: sum + (self step: index).
          index:: index + 1.
        ].
        ^kept value + last value.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An exit from an inlined scope of a copy whose frame is reified
    /// materializes the scope's frame above that, which keeps the
    /// program counter its inlined send stored, and the run goes on to the
    /// interpreter's answer.
    // spec: vm.machine.switch-into-optimized-code
    // spec: vm.machine.exit-writes-every-scope
    fn an_exit_from_a_reified_copy_materializes(lowering) {
        let (answers, statistics) = send_optimizing(AN_EXIT_FROM_A_REIFIED_COPY, lowering, &["run"]);
        assert_eq!(answers, vec![100_000 * 100_001 / 2 + 50_000]);
        if pins_the_tiers(lowering) {
            // The frame switches into the copy again after the exit.
            assert!(statistics.optimized_switches_reified >= 1, "{statistics:?}");
            assert!(statistics.inlined_frames_materialized >= 1, "{statistics:?}");
        }
    }
}

/// `run` calling `three` twice: under the stress mode `OPTIMIZE_EARLY` `three`
/// is compiled at its first entry, a push, which spends nothing, and its
/// second, a call through its prologue, spends its budget, armed at 0.
const RETURN_THREE_TWICE: &str = indoc! {"
    class Subject = Object new () (
      three = (
        ^3
      )
      public run = (
        ^self three + self three
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The stress mode `OPTIMIZE_EARLY` arms every budget at 0 whatever the
    /// test parked it at, so that a body run twice is optimized: at the
    /// safepoint its request asks for, which the reference lowering's
    /// `run`, interpreted and with no loop, first reaches in its second
    /// run, at its push.
    fn under_optimize_early_a_body_run_twice_is_optimized(lowering) {
        let (mut interpreter, class) = load_with(RETURN_THREE_TWICE, lowering);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        assert_eq!(run(&mut interpreter, &class), 6);
        assert_eq!(run(&mut interpreter, &class), 6);
        let statistics = interpreter.jit_statistics();
        // Under the stress mode `COMPACT_CODE` the safepoint between the
        // reference lowering's sends frees `three`, which no activation runs,
        // so that each send compiles it afresh and enters it at a push,
        // which spends nothing.
        if lowering == Lowering::Reference && the_stress_mode_compact_code_is_on() {
            return;
        }
        assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
    }
}

/// A loop whose body is split at a conditional's fallback path: its
/// inlined blocks' temporaries -- `held`, `receiver` and their vector --
/// live only within their stretches, so at the loop's head, past the
/// turn's last read of them, the collector's pre-pass drops their frame
/// words.
#[cfg(debug_assertions)]
const A_SPLIT_LOOP_BODY: &str = indoc! {"
    class Subject = Object new () (
      class Truthy = () (
        public ifTrue: block = (
          ^block value
        )
      )
      public run = (
        |
          truthy = Truthy new.
          turn ::= 0.
          sum ::= 0.
        |
        [turn < 40] whileTrue: [
          |
            held
            receiver
          |
          held:: turn.
          receiver:: (turn \\\\ 7) = 0 ifTrue: [truthy] ifFalse: [true].
          receiver ifTrue: [held:: held + 1].
          sum:: sum + held.
          turn:: turn + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame interpreted at the loop's backward jump switches into the
    /// optimized copy at its head after a collection there, which dropped
    /// the words of the inlined blocks' temporaries: the head's entry reads
    /// none of them back, and the sum is the
    /// interpreter's.
    #[cfg(debug_assertions)]
    // spec: vm.compiler.inlined-temporaries-fresh
    // spec: vm.machine.switch-into-optimized-code
    fn a_loop_head_s_entry_reads_no_word_of_an_ended_inlined_temporary(lowering) {
        let (mut interpreter, class) = load_with(A_SPLIT_LOOP_BODY, lowering);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        interpreter.set_stress(StressMode::CollectHeap, true);
        assert_eq!(run(&mut interpreter, &class), 820);
    }
}

/// `first` and `second` are one value, and past the conditional nothing reads
/// either but the block in it, which the copy eliminates and its frame is
/// marked for: at the loop's head the value lies in both words where the
/// frame was marked, and in neither for certain.
const TWO_NAMES_ONLY_A_BLOCK_READS: &str = indoc! {"
    class Subject = Object new () (
      class Runner = () (
        public ifTrue: block = (
          ^block value
        )
      )
      run: count from: start = (
        |
          runner = Runner new.
          first
          second
          sum ::= 0.
          index ::= 0.
        |
        first:: start + 1.
        second:: first.
        runner ifTrue: [sum:: first + second].
        [index < count] whileTrue: [index:: index + 1].
        ^sum + index
      )
      public run = (
        |
          sum ::= 0.
        |
        1 to: 40 do: [:start | sum:: sum + (self run: 20 from: start)].
        ^sum + (self run: 2000 from: 0)
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A loop's head brings a value two registers hold for a block alone from
    /// whichever of them the frame still keeps it in, and the copy is not
    /// refused for it.
    // spec: vm.machine.switch-into-optimized-code
    fn a_loop_head_s_entry_brings_a_value_two_registers_keep_for_a_block(lowering) {
        let (mut interpreter, class) = load_with(TWO_NAMES_ONLY_A_BLOCK_READS, lowering);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
        // Twice the sum of 2 to 41 and twenty turns each, then two and 2,000.
        assert_eq!(run(&mut interpreter, &class), 1720 + 800 + 2002);
        assert_eq!(interpreter.jit_statistics().internal_refusals, 0);
    }
}

/// Whether the copies a test counts are pinned here: under no stress mode
/// that frees or compiles again the code a run made -- by its
/// compactions, collections, suspensions and moves, or by leaving machine
/// code at every poll -- beside the stress modes `OPTIMIZE_EARLY`,
/// `COMPILE_EARLY` and `FORCE_DEOPTS`, which these tests set or which change no
/// copy's key.
fn counts_the_copies() -> bool {
    !MODES_THAT_CHANGE_THE_COPY
        .into_iter()
        .filter(|mode| {
            !matches!(
                mode,
                StressMode::OptimizeEarly | StressMode::CompileEarly | StressMode::ForceDeopts
            )
        })
        .any(StressMode::is_on_in_environment)
}

/// `source` loaded under `lowering` with every body compiled at its first
/// entry, installed whatever it exits at, and optimized at the first
/// spend of its budget, so that a body's every key is optimized once it
/// has run.
fn load_customizing(source: &str, lowering: Lowering) -> (Interpreter, Root) {
    let (mut interpreter, class) = load_with(source, lowering);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    (interpreter, class)
}

/// The class `subject`'s unary `selector` answers.
fn class_answered(interpreter: &mut Interpreter, subject: &Root, selector: &str) -> Root {
    expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &[]),
        selector,
    )
}

/// `total`, a method of `A`, summing `A`'s slot in a loop, run on an `A`
/// and on a `B`, a subclass of `A` with a slot of its own: one body, run
/// on two receivers' applications and entered at `A`'s for both.
const ONE_METHOD_ON_TWO_APPLICATIONS: &str = indoc! {"
    class Subject = Object new () (
      class A step: value = Object new (
        |
          step = value.
        |
      ) (
        public total = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            sum:: sum + step.
            index:: index + 1.
          ].
          ^sum.
        )
      )

      class B = A step: 3 (
        |
          own = 5.
        |
      ) ()

      public aClass = (
        ^A.
      )

      public run = (
        ^(A step: 2) total + B new total.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A method body run on receivers of two applications has a copy for
    /// each: its key is the receiver's application and the one it was
    /// entered at, and the copy made for an `A` is never entered for a
    /// `B`, which runs the baseline code until its own copy is made.
    // spec: vm.machine.copy-per-receiver-and-level
    fn a_method_run_on_two_applications_has_two_copies(lowering) {
        let (mut interpreter, class) = load_customizing(ONE_METHOD_ON_TWO_APPLICATIONS, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        if !counts_the_copies() {
            return;
        }
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        let total = Symbol::intern("total");
        assert_eq!(
            interpreter.jit_customized_copies(&base_class, MethodSide::Instance, total),
            2
        );
        assert!(interpreter.jit_statistics().customized_copies >= 2);
    }
}

/// `M`'s `total` summing `M`'s private lazy slot in a loop, `M` applied
/// twice in `Twice`'s chain: sent publicly it runs at the upper level,
/// whose slot holds 10, and sent by `super` from `Middle` at the lower
/// one, whose slot holds 1 -- one body on one receiver at two levels, and
/// one getter, which reads its level's own field.
const ONE_MIXIN_APPLIED_TWICE: &str = indoc! {"
    class Subject = Object new () (
      class Base = Object new () ()

      class M step: value = Object new (
        |
          private seed = value.
        |
      ) (
        lazy private step = seed.

        public total = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            sum:: sum + step.
            index:: index + 1.
          ].
          ^sum.
        )
      )

      class Middle = Object new () (
        public lowerTotal = (
          ^super total.
        )
      )

      class Twice = Base new <: M step: 1 <: Middle <: M step: 10.

      public mClass = (
        ^M.
      )

      public run = (
        |
          twice = Twice new.
        |
        ^twice total + twice lowerTotal.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A mixin applied twice in one chain runs its method's one body on
    /// one receiver at two levels, and each level has a copy of its own:
    /// the key's entered application tells them apart, so that neither
    /// level runs the copy made for the other. The lazy slot's getter
    /// reads its slot at the field its copy's level fixes, so a level that
    /// ran the other's copy would read the other's slot: the sum of 100
    /// tens and 100 ones holds at every run only if each runs its own.
    // spec: vm.machine.copy-per-receiver-and-level
    fn a_mixin_applied_twice_has_a_copy_per_level(lowering) {
        let (mut interpreter, class) = load_customizing(ONE_MIXIN_APPLIED_TWICE, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 1100);
        }
        if !counts_the_copies() {
            return;
        }
        let mixin_class = class_answered(&mut interpreter, &subject, "mClass");
        for selector in ["total", "step"] {
            assert_eq!(
                interpreter.jit_customized_copies(
                    &mixin_class,
                    MethodSide::Instance,
                    Symbol::intern(selector)
                ),
                2,
                "{selector}: a copy per level"
            );
        }
    }
}

/// `run` reading `Holder`'s lazy slot a hundred times: its getter, whose
/// initializer counts its evaluations, computes it at the first read and
/// answers the slot's value at every later one.
const A_LAZY_SLOT_READ_IN_A_LOOP: &str = indoc! {"
    class Subject = Object new () (
      class Holder = Object new (
        |
          public evaluations ::= 0.
        |
      ) (
        lazy public cached = count.

        count = (
          evaluations:: evaluations + 1.
          ^evaluations * 7.
        )
      )

      public holderClass = (
        ^Holder.
      )

      public run = (
        |
          holder = Holder new.
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + holder cached.
          index:: index + 1.
        ].
        ^sum * 1000 + holder evaluations.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A lazy slot's getter run as a customized copy, which reads the
    /// slot at a fixed field with no guard, computes the slot once and
    /// answers its value from then on: a hundred reads of 7, one
    /// evaluation.
    // spec: vm.machine.unguarded-slot-reads-verified
    fn a_lazy_slot_read_by_a_copy_answers_its_value_once_filled(lowering) {
        let (mut interpreter, class) = load_customizing(A_LAZY_SLOT_READ_IN_A_LOOP, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 700_001);
        }
        if !counts_the_copies() {
            return;
        }
        let holder_class = class_answered(&mut interpreter, &subject, "holderClass");
        assert_eq!(
            interpreter.jit_customized_copies(
                &holder_class,
                MethodSide::Instance,
                Symbol::intern("cached")
            ),
            1,
            "the getter runs as a copy"
        );
    }
}

/// `A` and an unrelated `D`, each summing its slot in its `total`, and
/// `edit`, which adds a slot to `A` through a MirrorBuilder and gives
/// `step` another initial value: `run` sums both totals of fresh
/// instances, 500 before the edit and 700 after it.
const AN_EDIT_OF_ONE_OF_TWO_CLASSES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class A = Object new (
        |
          public step ::= 2.
        |
      ) (
        public total = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            sum:: sum + step.
            index:: index + 1.
          ].
          ^sum.
        )
      )

      class D = Object new (
        |
          public step ::= 3.
        |
      ) (
        public total = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            sum:: sum + step.
            index:: index + 1.
          ].
          ^sum.
        )
      )

      public aClass = (
        ^A.
      )

      public dClass = (
        ^D.
      )

      public run = (
        ^A new total + D new total.
      )

      public edit = (
        | builder |
        builder:: (ClassMirror reflecting: A) mixin declaration asBuilder.
        builder header source: 'class A = Object new (| public added ::= 5. public step ::= 4. |)'.
        builder install.
        ^0.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An install frees the copies keyed on the applications it rebuilds,
    /// and only those: `A`'s `total` has its copy freed, `D`'s keeps its
    /// own, and the program answers what the edit says.
    // spec: vm.machine.stale-copies-freed
    fn an_edit_frees_the_copies_of_the_applications_it_rebuilds(lowering) {
        let (mut interpreter, class) = load_customizing(AN_EDIT_OF_ONE_OF_TWO_CLASSES, lowering);
        let platform = interpreter.platform();
        let subject = expect_ok(
            interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
            "usingPlatform:",
        );
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        }
        let total = Symbol::intern("total");
        let d_class = class_answered(&mut interpreter, &subject, "dClass");
        let counted = counts_the_copies();
        if counted {
            let a_class = class_answered(&mut interpreter, &subject, "aClass");
            assert_eq!(
                interpreter.jit_customized_copies(&a_class, MethodSide::Instance, total),
                1
            );
            assert_eq!(
                interpreter.jit_customized_copies(&d_class, MethodSide::Instance, total),
                1
            );
        }
        // Only the statistic shows the copy freed: no receiver carries the
        // old application's id after the install, so a copy left keyed on
        // it would never be entered again. `invalidate_applications` frees
        // its memory early; it prevents no wrong answer, which the
        // reclaim's dropping of the rows does
        // (`a_copy_keyed_on_a_reclaimed_id_is_freed`).
        let statistics_before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "edit"), 0);
        let statistics_after = since(interpreter.jit_statistics(), statistics_before);
        if counted {
            assert_eq!(statistics_after.invalidated_copies, 1, "{statistics_after:?}");
            assert_eq!(
                interpreter.jit_customized_copies(&d_class, MethodSide::Instance, total),
                1,
                "`D`'s copy stays"
            );
        }
        let expected_after_edit = 700;
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected_after_edit);
        }
    }
}

/// `run:`, summing `helper:` of an `A` over `0` to `count - 1` in a loop,
/// `helper:` a method of `A`'s superclass `Base` small enough to be
/// inlined into `run:`'s copy, and the edits and collections the copies'
/// dependencies answer to: `replaceInBase` and `overrideInA` give
/// `helper:` another body at its definer and below it, `editD` gives the
/// unrelated `D` another method, and `collect` asks for a full
/// collection. `victim` and `editVictim` give the collection after them a
/// thousand freed sites to slide the ranges over. `run: 100`
/// answers 5050 with `helper:`'s first body, 5250 with `replaceInBase`'s
/// and 5150 with `overrideInA`'s.
const AN_INLINED_CALLEE_AND_ITS_EDITS: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        kernel = platform kernel.
      |
    ) (
      class Base = Object new () (
        public helper: value = (
          ^value + 1.
        )
      )

      class A = Base new () ()

      class D = Object new () (
        public answer = (
          ^3.
        )
      )

      class Victim = Object new () (
        public answer = (
          ^self yourself yourself yourself yourself yourself yourself yourself yourself yourself yourself.
        )
      )

      public baseClass = (
        ^Base.
      )

      public run: count = (
        |
          receiver = A new.
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (receiver helper: index).
          index:: index + 1.
        ].
        ^sum.
      )

      public collect = (
        kernel garbageCollect.
        ^0.
      )

      public replaceInBase = (
        | builder |
        builder:: (ClassMirror reflecting: Base) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public helper: value = ( ^value + 3 )'.
        builder install.
        ^0.
      )

      public overrideInA = (
        | builder |
        builder:: (ClassMirror reflecting: A) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public helper: value = ( ^value + 2 )'.
        builder install.
        ^0.
      )

      public editD = (
        | builder |
        builder:: (ClassMirror reflecting: D) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public answer = ( ^4 )'.
        builder install.
        ^0.
      )

      public victim = (
        ^Victim new answer == nil ifTrue: [1] ifFalse: [0].
      )

      public editVictim = (
        | builder |
        builder:: (ClassMirror reflecting: Victim) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public answer = ( ^0 )'.
        builder install.
        ^0.
      )
    ) : ()
"};

/// The module above with `Victim>>answer` a family of a thousand sites,
/// so that the collection after `editVictim` frees enough of the ranges
/// to slide them.
fn an_inlined_callee_and_a_victim() -> String {
    AN_INLINED_CALLEE_AND_ITS_EDITS.replace(
        "^self yourself yourself yourself yourself yourself yourself yourself yourself yourself yourself.",
        &format!("^self{}.", " yourself".repeat(1_000)),
    )
}

/// `AN_INLINED_CALLEE_AND_ITS_EDITS`'s subject, made with the platform.
fn subject_using_platform(interpreter: &mut Interpreter, class: &Root) -> Root {
    let platform = interpreter.platform();
    expect_ok(
        interpreter.send(class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    )
}

/// Runs `run: 100` three times, each answering `expected`, and answers
/// whether the copies are pinned and `run:`'s copy inlines a body: only
/// the optimized lowering's caches give the plan the receivers it
/// inlines for, and a stress mode that frees or compiles copies again
/// changes which copy there is (`counts_the_copies`).
fn run_until_inlined(
    interpreter: &mut Interpreter,
    class: &Root,
    subject: &Root,
    lowering: Lowering,
    expected: i64,
) -> bool {
    run_until_inlining(interpreter, class, subject, lowering, ("run:", expected), 1)
}

/// `run_until_inlined` for the loop `selector` names, answering
/// `expected` for 100, whose copy inlines at least `bodies` bodies.
fn run_until_inlining(
    interpreter: &mut Interpreter,
    class: &Root,
    subject: &Root,
    lowering: Lowering,
    (selector, expected): (&str, i64),
    bodies: usize,
) -> bool {
    for _ in 0..3 {
        assert_eq!(send_integer(interpreter, subject, selector, 100), expected);
    }
    if lowering != Lowering::Optimized || !counts_the_copies() {
        return false;
    }
    let symbol = Symbol::intern(selector);
    assert_eq!(
        interpreter.jit_customized_copies(class, MethodSide::Instance, symbol),
        1,
        "`{selector}` runs as a copy"
    );
    let inlined = interpreter.jit_inlined_bodies(class, MethodSide::Instance, symbol);
    assert!(
        inlined >= bodies,
        "`{selector}`'s copy inlines {inlined} bodies"
    );
    true
}

/// Questions about when a variable lets its object go, each answering in
/// how many of `count` rounds the object was gone after a collection that
/// followed the variable's last read in the method. A block that names a
/// variable by reference keeps it for as long as the block is reachable: every
/// block under the reference lowering, and under the optimized one the block of
/// a conditional that assigns the variable, made only where the receiver is no
/// Boolean. Of these methods, only `heldByABlockOverTurns`' holds its block
/// past the collection.
const LIFETIMES: &str = indoc! {"
    class Lifetimes usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        weak = kernel WeakArray new: 1.
      |
    ) (
      class NoBoolean = Object new () (
        public ifTrue: block = (
          ^nil.
        )
      )

      private gone = (
        ^(weak at: 1) isNil ifTrue: [1] ifFalse: [0].
      )

      private namedByABlock = (
        |
          object = Object new.
          block = [:other | object == other].
        |
        weak at: 1 put: object.
        block value: nil.
        kernel garbageCollect.
        ^gone.
      )

      private assignedUnless: receiver = (
        |
          object ::= Object new.
          turns ::= 0.
        |
        weak at: 1 put: object.
        receiver ifTrue: [object:: object].
        [turns < 100] whileTrue: [
          turns:: turns + 1.
          turns \\\\ 90 = 1 ifTrue: [kernel garbageCollect].
        ].
        ^gone.
      )

      public assignedBrieflyUnless: receiver = (
        |
          object ::= {nil}.
        |
        weak at: 1 put: object.
        receiver ifTrue: [object:: object].
        kernel garbageCollect.
        ^weak at: 1.
      )

      private assignedByABlock = (
        |
          object ::= nil.
          assign = [:other | object:: other].
        |
        assign value: Object new.
        weak at: 1 put: object.
        kernel garbageCollect.
        ^gone.
      )

      private heldByABlockOverTurns = (
        |
          object = Object new.
          block = [:other | object == other].
          turns ::= 0.
        |
        weak at: 1 put: object.
        [turns < 3] whileTrue: [
          turns:: turns + 1.
          kernel garbageCollect.
        ].
        ^(block value: (weak at: 1)) ifTrue: [0] ifFalse: [1].
      )

      public named: count = (
        |
          sum ::= 0.
        |
        1 to: count do: [:round | sum:: sum + namedByABlock].
        ^sum.
      )

      public assignedUnderTrue: count = (
        |
          sum ::= 0.
        |
        1 to: count do: [:round | sum:: sum + (assignedUnless: true)].
        ^sum.
      )

      public assignedUnderNoBoolean: count = (
        |
          sum ::= 0.
          receiver = NoBoolean new.
        |
        1 to: count do: [:round | sum:: sum + (assignedUnless: receiver)].
        ^sum.
      )

      public assignedBriefly: count = (
        |
          sum ::= 0.
          round ::= 0.
          receiver = NoBoolean new.
        |
        [round < count] whileTrue: [
          round:: round + 1.
          (self assignedBrieflyUnless: receiver) isNil ifTrue: [sum:: sum + 1].
        ].
        ^sum.
      )

      public assignedByABlock: count = (
        |
          sum ::= 0.
        |
        1 to: count do: [:round | sum:: sum + assignedByABlock].
        ^sum.
      )

      public held: count = (
        |
          sum ::= 0.
        |
        1 to: count do: [:round | sum:: sum + heldByABlockOverTurns].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// When a variable lets its object go is decided by the bytecode and by
    /// the blocks that are reachable, never by the tier.
    // spec: runtime.memory.variable-lifetime
    // spec: vm.activation.dead-registers-nilled
    fn a_variable_lives_as_long_in_optimized_code_as_interpreted(lowering) {
        for (selector, kept) in [
            ("named:", false),
            ("assignedUnderTrue:", false),
            // The first exits as a frame called from machine code, the
            // second as a scope its caller's copy inlined.
            ("assignedUnderNoBoolean:", false),
            ("assignedBriefly:", false),
            ("assignedByABlock:", false),
            ("held:", true),
        ] {
            for tier in [
                "interpreted",
                "baseline",
                "optimized",
                "optimized, then baseline",
            ] {
                let (mut interpreter, class) = load_with(LIFETIMES, lowering);
                match tier {
                    "interpreted" => interpreter.set_jit_enabled(false),
                    "optimized" => interpreter.set_optimization_budget(2_000),
                    // A frame that left the copy never goes back into it.
                    "optimized, then baseline" => {
                        interpreter.set_optimization_budget(2_000);
                        interpreter.set_optimized_switch(false);
                        interpreter.set_stress(StressMode::CompileEarly, true);
                    }
                    _ => {}
                }
                let subject = subject_using_platform(&mut interpreter, &class);
                assert_eq!(
                    send_integer(&mut interpreter, &subject, selector, 200),
                    if kept { 0 } else { 200 },
                    "{selector} {tier}"
                );
            }
        }
    }
}

/// `x` and `y` are read by nothing but the block `keeper`, no Boolean,
/// keeps, and hold one value on every pass while `flag` is `true` and two
/// values while it is not. `floats` is the same over `Float`s.
const TWO_VARIABLES_OF_ONE_VALUE: &str = indoc! {"
    class Subject = Object new (
      |
        keeper = Keeper new.
      |
    ) (
      class Keeper = Object new (
        |
          kept ::= nil.
        |
      ) (
        public ifTrue: block = (
          kept:: block.
          ^nil.
        )
        public run = (
          ^kept value.
        )
      )

      private other: value = (
        ^value + 2.
      )

      private integers: flag times: times = (
        |
          x ::= 1.
          y ::= 2.
          index ::= 0.
        |
        keeper ifTrue: [
          x:: x + 0.
          y:: y + 0.
          x * 10 + y
        ].
        [index < times] whileTrue: [
          index:: index + 1.
          x:: index \\\\ 7.
          y:: flag ifTrue: [x] ifFalse: [other: x].
        ].
        ^keeper run.
      )

      private floats: flag times: times = (
        |
          x ::= 1.5.
          y ::= 2.5.
          index ::= 0.
        |
        keeper ifTrue: [
          x:: x + 0.0.
          y:: y + 0.0.
          (x * 10.0 + y) asInteger
        ].
        [index < times] whileTrue: [
          index:: index + 1.
          x:: index * 1.0.
          y:: flag ifTrue: [x] ifFalse: [other: x].
        ].
        ^keeper run.
      )

      public integersOfOne: times = (
        ^integers: true times: times.
      )

      public integersOfTwo: times = (
        ^integers: false times: times.
      )

      public floatsOfOne: times = (
        ^floats: true times: times.
      )

      public floatsOfTwo: times = (
        ^floats: false times: times.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Code compiled where two variables held one value takes no frame in
    /// which they hold two, though nothing but a block that reads them by
    /// reference reads either: the frame made that block, and would answer
    /// it one variable's value for the other's.
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_enters_no_copy_that_took_two_of_its_variables_for_one(lowering) {
        for (one, two, answer) in [
            ("integersOfOne:", "integersOfTwo:", 24),
            ("floatsOfOne:", "floatsOfTwo:", 24),
        ] {
            let (mut interpreter, class) = load_with(TWO_VARIABLES_OF_ONE_VALUE, lowering);
            interpreter.set_optimization_budget(5_000);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::ReenterLoops, true);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            for _ in 0..5 {
                send_integer(&mut interpreter, &subject, one, 100_000);
            }
            for round in 0..2 {
                assert_eq!(
                    send_integer(&mut interpreter, &subject, two, 2),
                    answer,
                    "{two} round {round}"
                );
            }
        }
    }
}

/// `run: count` adds, `count` times in each of two rounds, an element of an
/// array only the block of `to:do:` holds, the round, to a sum, which is
/// `count`: once `run:`'s copy inlines `to:do:` and the block, the block is
/// made nowhere, the method's own register was read for the last time as
/// the block was made, and the scavenges the arrays ask for stop the loop
/// at its poll.
#[cfg(debug_assertions)]
const AN_ELIMINATED_BLOCK_S_VALUE: &str = indoc! {"
    class Subject = Object new () (
      public run: count = (
        |
          sum ::= 0.
          round ::= 0.
          last
        |
        [round < 2] whileTrue: [
          | held = {round}. |
          1 to: count do: [:step |
            last:: {step. step. step. step. step. step. step. step}.
            sum:: sum + (held at: 1).
          ].
          round:: round + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A value a block captured is kept while the block lives, though
    /// optimized code made no closure that would hold it: a scavenge at a
    /// poll the frame stands at, the block still unmade, finds it in its home's
    /// register. Pinned only under no stress mode. Debug builds only, where a
    /// test sets the scavenge threshold.
    #[cfg(debug_assertions)]
    // spec: runtime.memory.variable-lifetime
    // spec: vm.machine.standing-frames
    fn a_scavenge_at_a_poll_keeps_what_an_eliminated_block_captured(lowering) {
        let (mut interpreter, class) = load_customizing(AN_ELIMINATED_BLOCK_S_VALUE, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let pinned =
            run_until_inlining(&mut interpreter, &class, &subject, lowering, ("run:", 100), 2);
        interpreter.set_scavenge_threshold(64 * 1024);
        let scavenges = interpreter.collector_statistics().scavenges;
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 20_000), 20_000);
        let done = since(interpreter.jit_statistics(), before);
        let scavenges = interpreter.collector_statistics().scavenges - scavenges;
        if !pinned || a_stress_mode_is_on() {
            return;
        }
        assert!(scavenges >= 2, "{scavenges} scavenges");
        assert!(done.stands >= 2, "{done:?}");
        assert_eq!(done.exits, 0, "{done:?}");
        assert_eq!(done.materialized_blocks, 0, "{done:?}");
    }
}

/// `run:` and `runLexical:`, summing `helper:` and `lexical:` of an `A`
/// over `0` to `count - 1`, whose copies inline more than one scope deep:
/// `A>>helper:` sends `super helper:`, taken without a test, and
/// `Base>>helper:` the private `step:`, a lexical send at depth 0, taken
/// without a test too; `Base>>lexical:` sends `outerTwice:`, the
/// enclosing module's, a lexical send at depth 1 that the copy sends.
/// `run: 100` answers 10100, 15050 once `replaceStep` makes `step:`
/// triple, and 15150 once `replaceHelper` then makes `Base>>helper:` add
/// 2; `runLexical: 100` answers 10000, and 10100 once `replaceLexical`
/// makes `lexical:` add 2.
const NESTED_INLINES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
        kernel = platform kernel.
      |
    ) (
      class Base = Object new () (
        public helper: value = (
          ^(step: value) + 1.
        )

        private step: value = (
          ^value + value.
        )

        public lexical: value = (
          ^(outerTwice: value) + 1.
        )
      )

      class A = Base new () (
        public helper: value = (
          ^(super helper: value) + 1.
        )
      )

      outerTwice: value = (
        ^value * 2.
      )

      public run: count = (
        |
          receiver = A new.
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (receiver helper: index).
          index:: index + 1.
        ].
        ^sum.
      )

      public runLexical: count = (
        |
          receiver = A new.
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (receiver lexical: index).
          index:: index + 1.
        ].
        ^sum.
      )

      public collect = (
        kernel garbageCollect.
        ^0.
      )

      public replaceStep = (
        | builder |
        builder:: (ClassMirror reflecting: Base) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'private step: value = ( ^value + value + value )'.
        builder install.
        ^0.
      )

      public replaceHelper = (
        | builder |
        builder:: (ClassMirror reflecting: Base) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public helper: value = ( ^(step: value) + 2 )'.
        builder install.
        ^0.
      )

      public replaceLexical = (
        | builder |
        builder:: (ClassMirror reflecting: Base) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public lexical: value = ( ^(outerTwice: value) + 2 )'.
        builder install.
        ^0.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A copy whose inlined callee sends outward -- `lexical:`'s
    /// `outerTwice:`, a lexical send at depth 1, which the copy sends
    /// rather than inlines -- keeps only the scopes it laid out, so that a
    /// full collection keeps the copy and a debug build's check that no
    /// id a live copy inlined was freed holds
    /// (`jit::verify_inlined_code_ids`). An edit of `lexical:` frees the
    /// copy, and the program answers what the edit says.
    fn an_inlined_callee_sending_outward_keeps_its_copy_until_an_edit_of_it(lowering) {
        let (mut interpreter, class) = load_customizing(NESTED_INLINES, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let run = Symbol::intern("runLexical:");
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("runLexical:", 10000),
            1,
        );
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "collect"), 0);
        let collected = since(interpreter.jit_statistics(), before);
        if pinned {
            assert_eq!(collected.invalidated_copies, 0, "{collected:?}");
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                1,
                "the collection keeps the copy"
            );
        }
        assert_eq!(
            send_integer(&mut interpreter, &subject, "runLexical:", 100),
            10000
        );
        assert_eq!(send_unary(&mut interpreter, &subject, "replaceLexical"), 0);
        if pinned {
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                0,
                "the edit frees the copy"
            );
        }
        assert_eq!(
            send_integer(&mut interpreter, &subject, "runLexical:", 100),
            10100
        );
    }
}

ns_runtime::for_each_lowering! {
    /// An edit of a method inlined without a test inside an inlined
    /// callee frees the copy: `step:`, which `Base>>helper:`'s private
    /// lexical send reaches, and then `Base>>helper:`, which
    /// `A>>helper:`'s `super` send reaches, each replaced in turn, the
    /// copy compiled again between them, after a collection run while it
    /// lives. The program answers what each edit says.
    // spec: vm.machine.stale-copies-freed
    fn an_edit_of_a_super_or_private_inline_inside_an_inlined_callee_frees_the_copy(lowering) {
        let (mut interpreter, class) = load_customizing(NESTED_INLINES, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let run = Symbol::intern("run:");
        let pinned =
            run_until_inlining(&mut interpreter, &class, &subject, lowering, ("run:", 10100), 3);
        assert_eq!(send_unary(&mut interpreter, &subject, "collect"), 0);
        for (edit, expected) in [("replaceStep", 15050), ("replaceHelper", 15150)] {
            let before = interpreter.jit_statistics();
            assert_eq!(send_unary(&mut interpreter, &subject, edit), 0);
            let edited = since(interpreter.jit_statistics(), before);
            if pinned {
                assert_eq!(
                    interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                    0,
                    "{edit}: `run:`'s copy is freed"
                );
                assert!(edited.invalidated_copies >= 1, "{edit}: {edited:?}");
            }
            let inlined_again = run_until_inlining(
                &mut interpreter,
                &class,
                &subject,
                lowering,
                ("run:", expected),
                3,
            );
            assert_eq!(inlined_again, pinned, "{edit}: `run:` is optimized again");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// An edit that gives an inlined callee another body frees the copy
    /// it is inlined in at once, whether it replaces the method at its
    /// definer, `Base`, or adds an override below it, in `A`: both
    /// rebuild the receiver's application the copy's type-case relied
    /// on. The program answers what each edit says.
    // spec: vm.machine.stale-copies-freed
    fn an_edit_of_an_inlined_callee_frees_the_copy(lowering) {
        let (mut interpreter, class) = load_customizing(AN_INLINED_CALLEE_AND_ITS_EDITS, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let run = Symbol::intern("run:");
        let pinned = run_until_inlined(&mut interpreter, &class, &subject, lowering, 5050);
        for (edit, expected) in [("replaceInBase", 5250), ("overrideInA", 5150)] {
            let before = interpreter.jit_statistics();
            assert_eq!(send_unary(&mut interpreter, &subject, edit), 0);
            let edited = since(interpreter.jit_statistics(), before);
            if pinned {
                assert_eq!(
                    interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                    0,
                    "{edit}: `run:`'s copy is freed"
                );
                assert!(edited.invalidated_copies >= 1, "{edit}: {edited:?}");
            }
            let inlined_again =
                run_until_inlined(&mut interpreter, &class, &subject, lowering, expected);
            assert_eq!(inlined_again, pinned, "{edit}: `run:` is optimized again");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// An edit of a class no copy relied on frees no copy: `run:`'s copy
    /// inlines `helper:` of an `A`, and `D` is on no chain it looked up.
    fn an_edit_of_an_unrelated_class_keeps_the_copy(lowering) {
        let (mut interpreter, class) = load_customizing(AN_INLINED_CALLEE_AND_ITS_EDITS, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let pinned = run_until_inlined(&mut interpreter, &class, &subject, lowering, 5050);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "editD"), 0);
        let edited = since(interpreter.jit_statistics(), before);
        if pinned {
            assert_eq!(edited.invalidated_copies, 0, "{edited:?}");
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, Symbol::intern("run:")),
                1,
                "`run:`'s copy stays"
            );
        }
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 5050);
    }
}

/// `runEdited:` and `runUntouched:`, each summing `helper:` of an
/// instance of its class over `0` to `count - 1`, `helper:` small enough
/// to be inlined into each loop's copy, and `editEdited`, which gives
/// `Edited`'s `helper:` another body. `runEdited: 100` answers 5050, and
/// 5250 after the edit; `runUntouched: 100` answers 5150.
const TWO_COPIES_INLINING_TWO_CLASSES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class Edited = Object new () (
        public helper: value = (
          ^value + 1.
        )
      )

      class Untouched = Object new () (
        public helper: value = (
          ^value + 2.
        )
      )

      public runEdited: count = (
        |
          receiver = Edited new.
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (receiver helper: index).
          index:: index + 1.
        ].
        ^sum.
      )

      public runUntouched: count = (
        |
          receiver = Untouched new.
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (receiver helper: index).
          index:: index + 1.
        ].
        ^sum.
      )

      public editEdited = (
        | builder |
        builder:: (ClassMirror reflecting: Edited) mixin declaration asBuilder.
        builder instanceSide methods addFromSource: 'public helper: value = ( ^value + 3 )'.
        builder install.
        ^0.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An install frees the copies depending on an application it
    /// re-applies, found through the dependency index, and only those:
    /// `runEdited:`'s copy inlined `Edited`'s `helper:` and is freed,
    /// `runUntouched:`'s inlined `Untouched`'s alone and stays.
    // spec: vm.machine.stale-copies-freed
    fn an_install_frees_only_the_copies_depending_on_it(lowering) {
        let (mut interpreter, class) =
            load_customizing(TWO_COPIES_INLINING_TWO_CLASSES, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("runEdited:", 5050),
            1,
        );
        let pinned_untouched = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("runUntouched:", 5150),
            1,
        );
        assert_eq!(pinned, pinned_untouched);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "editEdited"), 0);
        let edited = since(interpreter.jit_statistics(), before);
        if pinned {
            // `Edited`'s own `helper:` has its copy, keyed on `Edited`,
            // freed with it.
            assert!(edited.invalidated_copies >= 1, "{edited:?}");
            assert_eq!(
                interpreter.jit_customized_copies(
                    &class,
                    MethodSide::Instance,
                    Symbol::intern("runEdited:")
                ),
                0,
                "`runEdited:`'s copy is freed"
            );
            assert_eq!(
                interpreter.jit_customized_copies(
                    &class,
                    MethodSide::Instance,
                    Symbol::intern("runUntouched:")
                ),
                1,
                "`runUntouched:`'s copy stays"
            );
        }
        assert_eq!(send_integer(&mut interpreter, &subject, "runEdited:", 100), 5250);
        assert_eq!(send_integer(&mut interpreter, &subject, "runUntouched:", 100), 5150);
    }
}

ns_runtime::for_each_lowering! {
    /// A full collection keeps an inlining copy and the code ids of the
    /// bodies it inlined: no activation of `helper:` runs, every one of its
    /// calls being inlined, but the copy names its id, so `collect`'s
    /// collection frees neither -- the id stays the one `helper:` had --
    /// and the next run enters the copy with no compile. Once an edit
    /// frees the copy -- `overrideInA` puts `A`'s own `helper:` below
    /// `Base`'s -- no copy names an id any more, and the next collection
    /// may free them. A debug build checks at every collection that no id
    /// a live copy names was freed (`jit::verify_inlined_code_ids`).
    // spec: vm.machine.code-ids-kept-with-code
    fn a_full_collection_keeps_an_inlining_copy_and_its_inlined_code_ids(lowering) {
        let (mut interpreter, class) = load_customizing(AN_INLINED_CALLEE_AND_ITS_EDITS, lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        let base = class_answered(&mut interpreter, &subject, "baseClass");
        let run = Symbol::intern("run:");
        let helper = Symbol::intern("helper:");
        let pinned = run_until_inlined(&mut interpreter, &class, &subject, lowering, 5050);
        let helper_id = interpreter.jit_code_id(&base, MethodSide::Instance, helper);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "collect"), 0);
        let collected = since(interpreter.jit_statistics(), before);
        if pinned {
            assert!(helper_id.is_some(), "`helper:` has a code id");
            assert!(interpreter.jit_code_id_named_by_a_copy(&base, MethodSide::Instance, helper));
            assert_eq!(collected.invalidated_copies, 0, "{collected:?}");
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                1,
                "`run:`'s copy stays"
            );
            assert_eq!(
                interpreter.jit_code_id(&base, MethodSide::Instance, helper),
                helper_id,
                "`helper:`'s code id stays its own"
            );
        }
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 5050);
        let rerun = since(interpreter.jit_statistics(), before);
        if pinned {
            assert_eq!(rerun.optimized_bodies, 0, "no compile: {rerun:?}");
            assert!(rerun.machine_entries > 0, "the copy is entered: {rerun:?}");
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                1,
                "`run:`'s copy is the one entered"
            );
        }
        assert_eq!(send_unary(&mut interpreter, &subject, "overrideInA"), 0);
        if pinned {
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, run),
                0,
                "the edit freed `run:`'s copy"
            );
            assert!(
                !interpreter.jit_code_id_named_by_a_copy(&base, MethodSide::Instance, helper),
                "no copy names `helper:`'s id any more"
            );
        }
        assert_eq!(send_unary(&mut interpreter, &subject, "collect"), 0);
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 5150);
    }
}

ns_runtime::for_each_lowering! {
    /// A slide that moves the feedback base of a body a copy inlined keeps
    /// the copy, whose inlined scope's sends address their cells from the
    /// new base from then on: `run:`'s range is minted before `Victim`'s
    /// thousand sites, `helper:`'s after them, so the collection after
    /// `editVictim` slides `helper:`'s down and leaves `run:`'s.
    // spec: vm.machine.moved-base-rewrites-code
    fn a_slide_of_an_inlined_callee_s_feedback_base_keeps_the_copy(lowering) {
        let (mut interpreter, class) = load_customizing(&an_inlined_callee_and_a_victim(), lowering);
        let subject = subject_using_platform(&mut interpreter, &class);
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 0), 0);
        assert_eq!(send_unary(&mut interpreter, &subject, "victim"), 0);
        let pinned = run_until_inlined(&mut interpreter, &class, &subject, lowering, 5050);
        assert_eq!(send_unary(&mut interpreter, &subject, "editVictim"), 0);
        let slides = interpreter.cache_statistics().site_slides;
        assert_eq!(send_unary(&mut interpreter, &subject, "collect"), 0);
        let before = interpreter.jit_statistics();
        if pinned {
            assert!(
                interpreter.cache_statistics().site_slides > slides,
                "the collection slid the ranges"
            );
            assert_eq!(
                interpreter.jit_customized_copies(&class, MethodSide::Instance, Symbol::intern("run:")),
                1,
                "`run:`'s copy stays"
            );
        }
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 5050);
        if pinned {
            let ran = since(interpreter.jit_statistics(), before);
            assert_eq!(ran.miss_leaf_calls, 0, "every send finds its own cell: {ran:?}");
            assert_eq!(ran.exits, 0, "and its guard there: {ran:?}");
        }
        if let Err(message) = interpreter.verify_cells() {
            panic!("after the slide: {message}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// Under the stress mode `DISCARD_OPTIMIZED` optimized code leaves for a
    /// safepoint at every tenth interrupt point it passes, which frees
    /// the copies before it installs what was requested since, and the
    /// bodies are optimized afresh at their next run-out: copies are
    /// installed and freed run after run, and the answers hold.
    // spec: vm.machine.stale-copies-freed
    fn under_discard_optimized_copies_are_freed_and_the_answer_holds(lowering) {
        let (mut interpreter, class) = load_with(ONE_METHOD_ON_TWO_APPLICATIONS, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::DiscardOptimized, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        }
        if counts_the_copies() {
            let statistics = interpreter.jit_statistics();
            assert!(statistics.customized_copies >= 2, "{statistics:?}");
            assert!(statistics.invalidated_copies >= 1, "{statistics:?}");
            assert_eq!(statistics.made_not_entrant, 0, "{statistics:?}");
        }
    }
}

/// `Cell`'s lazy slot `step`, whose getter reads the slot and fills it
/// with 2 when it is nil, `Cell` applied over whichever class `Box`'s
/// factory is given: over `Narrow`, which has no slot, the slot is the
/// instance's first field; over `Wide`, whose three slots hold 100, its
/// fourth. Every `Box` makes its own class object of `Cell`, and the
/// application over a base dies with the last of them.
#[cfg(debug_assertions)]
const ONE_MIXIN_OVER_TWO_BASES: &str = indoc! {"
    class Subject = Object new () (
      class Narrow = Object new () ()

      class Wide = Object new (
        |
          public first ::= 100.
          public second ::= 100.
          public third ::= 100.
        |
      ) ()

      class Box on: base = Object new (
        |
          base = base.
        |
      ) (
        public class Cell = base new () (
          lazy public step = 2.

          public sum = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 100] whileTrue: [
              sum:: sum + step.
              index:: index + 1.
            ].
            ^sum.
          )
        )
      )

      public bases = (
        ^Narrow == Wide ifTrue: [1] ifFalse: [0].
      )

      public narrow = (
        ^(Box on: Narrow) Cell new.
      )

      public wide = (
        ^(Box on: Wide) Cell new.
      )

      public sumOf: cell = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + cell step.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// `subject`'s `sumOf:` of `cell`, a `SmallInteger`.
#[cfg(debug_assertions)]
fn sum_of(interpreter: &mut Interpreter, subject: &Root, cell: &Root) -> i64 {
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern("sumOf:"),
            std::slice::from_ref(cell),
        ),
        "sumOf:",
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("sumOf:: expected a small integer"),
    })
}

/// `Cell`, a class nested in `Box` and so made afresh with every `Box`,
/// over `Narrow` or over `Wide`, whose `step` answers 2; and `sumOf:`, a
/// method of the `Subject`, which lives, summing a cell's `step` in a
/// loop: its copy, keyed on the `Subject`, inlines `step` behind a
/// type-case arm on the cell's application -- Havlak's `Dictionary`
/// copies and their `IdentityEntry` in small.
#[cfg(debug_assertions)]
const A_COPY_OVER_A_CLASS_PER_INSTANCE: &str = indoc! {"
    class Subject = Object new () (
      class Narrow = Object new () ()

      class Wide = Object new (
        |
          public first ::= 100.
        |
      ) ()

      class Box on: base = Object new (
        |
          base = base.
        |
      ) (
        public class Cell = base new () (
          public step = (
            ^2.
          )
        )
      )

      public bases = (
        ^Narrow == Wide ifTrue: [1] ifFalse: [0].
      )

      public narrow = (
        ^(Box on: Narrow) Cell new.
      )

      public wide = (
        ^(Box on: Wide) Cell new.
      )

      public sumOf: cell = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + cell step.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A copy whose key lives keeps the applications it relied on, so that
    /// a full collection never frees the copy of a program that makes the
    /// class again at once: `sumOf:`'s copy, keyed on the `Subject`,
    /// inlines `step` behind a type-case arm on the application of `Cell`
    /// over `Narrow`, which loses its last class object with its last
    /// `Box`. The collection keeps it and frees no copy; `Cell` over
    /// `Wide`, made first after it, takes an id of its own, and the next
    /// `Box` on `Narrow` finds the kept application in the application
    /// cache under its old id.
    // spec: vm.heap.id-reclaimed-only-when-unnamed
    // spec: vm.machine.stale-copies-freed
    fn a_copy_whose_key_lives_keeps_the_applications_it_relied_on(lowering) {
        let (mut interpreter, class) =
            load_customizing(A_COPY_OVER_A_CLASS_PER_INSTANCE, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_unary(&mut interpreter, &subject, "bases"), 0);
        interpreter.collect_now();
        let mut narrow_id = None;
        for _ in 0..3 {
            let cell = class_answered(&mut interpreter, &subject, "narrow");
            assert_eq!(sum_of(&mut interpreter, &subject, &cell), 200);
            narrow_id = Some(dispatch_id_and_application(&mut interpreter, &cell).0);
        }
        let statistics_before = interpreter.jit_statistics();
        interpreter.collect_now();
        let collected = since(interpreter.jit_statistics(), statistics_before);
        let wide = class_answered(&mut interpreter, &subject, "wide");
        assert_eq!(sum_of(&mut interpreter, &subject, &wide), 200);
        let narrow = class_answered(&mut interpreter, &subject, "narrow");
        assert_eq!(sum_of(&mut interpreter, &subject, &narrow), 200);
        // Only the optimized lowering inlines `step`, and only where the
        // tiers are pinned is the copy still there at the collection.
        if pins_the_tiers(lowering) {
            assert_eq!(collected.invalidated_copies, 0, "{collected:?}");
            let id = dispatch_id_and_application(&mut interpreter, &narrow).0;
            assert_eq!(Some(id), narrow_id, "the same application, kept");
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A full collection that reclaims the id of an application frees
    /// the copies keyed on it and drops their rows: `Cell` over `Narrow`
    /// has a copy of its own `sum`, which reads `step`'s slot at the first
    /// field, sent from the host, so that no copy of a live key relies on
    /// the application; the application dies with its last `Box`, the
    /// collection frees its id, and `Cell` over `Wide` is minted it again
    /// -- a copy left keyed on it would answer `Wide`'s first slot, 100, for
    /// `Cell`'s 2.
    // spec: vm.machine.stale-copies-freed
    fn a_copy_keyed_on_a_reclaimed_id_is_freed(lowering) {
        let (mut interpreter, class) = load_customizing(ONE_MIXIN_OVER_TWO_BASES, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // Both bases' applications minted before either `Cell`'s, and the
        // ids that died before collected, so that `Cell` over `Narrow`
        // takes the smallest free id, which its death frees for `Cell`
        // over `Wide` to take (`DispatchIdAllocator::mint`).
        assert_eq!(send_unary(&mut interpreter, &subject, "bases"), 0);
        interpreter.collect_now();
        for _ in 0..3 {
            let cell = class_answered(&mut interpreter, &subject, "narrow");
            assert_eq!(send_unary(&mut interpreter, &cell, "sum"), 200);
        }
        interpreter.collect_now();
        let expected_of_the_new_class = 200;
        for _ in 0..3 {
            let cell = class_answered(&mut interpreter, &subject, "wide");
            assert_eq!(
                send_unary(&mut interpreter, &cell, "sum"),
                expected_of_the_new_class
            );
        }
    }
}

/// `total`, a method of `A`, adding `A`'s slot in a block it hands
/// `repeat:`, which runs it a hundred times: one block body, run by the
/// closures of an `A` and of a `B`.
const ONE_BLOCK_ON_TWO_RECEIVERS: &str = indoc! {"
    class Subject = Object new () (
      class A step: value = Object new (
        |
          step = value.
        |
      ) (
        repeat: block = (
          |
            index ::= 0.
          |
          [index < 100] whileTrue: [
            block value.
            index:: index + 1.
          ].
        )

        public total = (
          |
            sum ::= 0.
          |
          self repeat: [sum:: sum + step].
          ^sum.
        )
      )

      class B = A step: 3 (
        |
          own = 5.
        |
      ) ()

      public aClass = (
        ^A.
      )

      public run = (
        ^(A step: 2) total + B new total.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block body has one optimized copy whatever its closures'
    /// receivers: it is never customized, so that the block `total`
    /// makes, run by an `A`'s closure and a `B`'s, is optimized once and
    /// has no copies.
    // spec: vm.machine.copy-per-receiver-and-level
    fn a_block_has_one_copy_whatever_its_receivers(lowering) {
        let (mut interpreter, class) = load_customizing(ONE_BLOCK_ON_TWO_RECEIVERS, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 500);
        if !counts_the_copies() {
            return;
        }
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        let total = Symbol::intern("total");
        let blocks = interpreter.jit_block_tiers(&base_class, MethodSide::Instance, total);
        assert_eq!(blocks, vec![(true, 0)], "optimized once, no copies");
        assert!(interpreter.jit_statistics().optimized_bodies >= 1);
    }
}

/// `sum`, a private method of `A` summing `A`'s slot in a loop, sent
/// lexically ten times by the public `total`, run on an `A` and on a `B`,
/// a subclass of `A` with a slot of its own: a private lexical site,
/// whose cell's guard is `A`'s application word, reaching one body on two
/// receivers' applications.
const A_PRIVATE_METHOD_ON_TWO_APPLICATIONS: &str = indoc! {"
    class Subject = Object new () (
      class A step: value = Object new (
        |
          step = value.
        |
      ) (
        private sum = (
          |
            total ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            total:: total + step.
            index:: index + 1.
          ].
          ^total.
        )

        public total = (
          |
            result ::= 0.
            index ::= 0.
          |
          [index < 10] whileTrue: [
            result:: result + sum.
            index:: index + 1.
          ].
          ^result.
        )
      )

      class B = A step: 3 (
        |
          own = 5.
        |
      ) ()

      public aClass = (
        ^A.
      )

      public run = (
        ^(A step: 2) total + B new total.
      )
    ) : ()
"};

/// The machine entries `selector`'s body's dispatching rows name, and
/// those of its customized copies, sorted alike, for a comparison of the
/// two sets.
fn dispatching_entries(
    interpreter: &mut Interpreter,
    class: &Root,
    selector: &str,
) -> (Vec<u64>, Vec<u64>) {
    let (mut rows, copies) =
        interpreter.jit_dispatching_entries(class, MethodSide::Instance, Symbol::intern(selector));
    rows.sort_unstable();
    (rows, copies)
}

ns_runtime::for_each_lowering! {
    /// A private method sent lexically reaches each receiver's copy: the
    /// site's cell, guarded by `A`'s application word, names the body's
    /// dispatching entry once it has a copy, whose rows hold the copy of
    /// an `A`'s and of a `B`'s.
    // spec: vm.machine.dispatching-rows
    fn a_private_method_reaches_each_receiver_s_copy(lowering) {
        let (mut interpreter, class) =
            load_customizing(A_PRIVATE_METHOD_ON_TWO_APPLICATIONS, lowering);
        interpreter.set_jit_counting(true);
        // `total`'s frame never switches into its copy, which would inline
        // `sum`, so that `sum` is called through the dispatching entry.
        interpreter.set_optimized_switch(false);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5000);
        }
        if !counts_the_copies() {
            return;
        }
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        assert_eq!(
            interpreter.jit_customized_copies(&base_class, MethodSide::Instance, Symbol::intern("sum")),
            2
        );
        let (rows, copies) = dispatching_entries(&mut interpreter, &base_class, "sum");
        assert_eq!(copies.len(), 2);
        assert_eq!(rows, copies, "a row for each copy");
        // The optimized lowering's cell names the entry; the reference
        // lowering's sends are uncached, and its interpreted send enters
        // the entry through the call stub (`jit::called`).
        assert!(interpreter.jit_statistics().dispatched_calls > 0);
    }
}

/// `total`, a method of `A` summing `A`'s slot in a loop, which `B`, a
/// subclass of `A` with a slot of its own, overrides by a `super` send:
/// the `super` site's cell, guarded by `A`'s application word, reaches
/// `A`'s body on a `B`, whose copy is customized for a `B` entered at `A`.
const A_SUPER_SEND_ON_A_SUBCLASS: &str = indoc! {"
    class Subject = Object new () (
      class A step: value = Object new (
        |
          step = value.
        |
      ) (
        public total = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 100] whileTrue: [
            sum:: sum + step.
            index:: index + 1.
          ].
          ^sum.
        )
      )

      class B = A step: 3 (
        |
          own = 5.
        |
      ) (
        public total = (
          ^super total + 1.
        )
      )

      public aClass = (
        ^A.
      )

      public run = (
        |
          b = B new.
          result ::= 0.
          index ::= 0.
        |
        [index < 10] whileTrue: [
          result:: result + b total.
          index:: index + 1.
        ].
        ^(A step: 2) total + result.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A `super` send reaches its copy: `A`'s `total` run on a `B` by
    /// `B`'s `super total` has the copy for a `B` entered at `A`, which the
    /// body's dispatching rows name, as they name an `A`'s own.
    // spec: vm.machine.dispatching-rows
    fn a_super_send_reaches_its_copy(lowering) {
        let (mut interpreter, class) = load_customizing(A_SUPER_SEND_ON_A_SUBCLASS, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3210);
        }
        if !counts_the_copies() {
            return;
        }
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        let (rows, copies) = dispatching_entries(&mut interpreter, &base_class, "total");
        assert!(!copies.is_empty(), "the body has a copy");
        assert_eq!(rows, copies, "a row for each copy");
        // The optimized lowering's cell names the entry; the reference
        // lowering's sends are uncached, and its interpreted send enters
        // the entry through the call stub (`jit::called`).
        assert!(interpreter.jit_statistics().dispatched_calls > 0);
    }
}

/// `pick:`, a method of `A` that answers `other` when its argument is
/// `true` and sums a loop otherwise, run on `B1` to `B9`, nine subclasses
/// of `A` and so nine receivers' applications: each its own copy, whose
/// `other` site, never executed while the argument was `false`, traps.
/// A method entered once, its first entry interpreted, sends `pick:` as
/// an interpreted send, which calls the body through the call stub
/// (`jit::called`); so does every send under the reference lowering,
/// whose sends are uncached.
const PICK_ON_NINE_APPLICATIONS: &str = indoc! {"
    class Subject = Object new (
      |
        receivers = {B1 new. B2 new. B3 new. B4 new. B5 new. B6 new. B7 new. B8 new. B9 new}.
        chosen ::= 1.
      |
    ) (
      class A = Object new () (
        public pick: flag = (
          |
            sum ::= 0.
            index ::= 0.
          |
          flag ifTrue: [^self other].
          [index < 100] whileTrue: [
            sum:: sum + index.
            index:: index + 1.
          ].
          ^sum.
        )

        public other = (
          ^7.
        )
      )

      class B1 = A new () ()

      class B2 = A new () ()

      class B3 = A new () ()

      class B4 = A new () ()

      class B5 = A new () ()

      class B6 = A new () ()

      class B7 = A new () ()

      class B8 = A new () ()

      class B9 = A new () ()

      class C = A new () ()

      public aClass = (
        ^A.
      )

      public pickTwo = (
        ^((receivers at: 1) pick: false) + ((receivers at: 2) pick: false).
      )

      public pickAll = (
        ^pickEach: false.
      )

      public choose: index = (
        chosen:: index.
      )

      public pickChosenTaking = (
        ^(receivers at: chosen) pick: true.
      )

      public pickFirstTaking = (
        ^(receivers at: 1) pick: true.
      )

      public pickOnAnother = (
        ^C new pick: true.
      )

      pickEach: flag = (
        |
          total ::= 0.
          index ::= 1.
        |
        [index <= receivers size] whileTrue: [
          total:: total + ((receivers at: index) pick: flag).
          index:: index + 1.
        ].
        ^total.
      )
    ) : ()
"};

/// Whether a copy's trap is what a send that runs it takes: no stress
/// mode changes the copy, and none forces the exits that would leave it
/// before its trap.
fn a_copy_runs_to_its_trap() -> bool {
    counts_the_copies() && !StressMode::ForceDeopts.is_on_in_environment()
}

/// Ends `load_customizing`'s stress once its copies are made: no key is
/// optimized from here on, and a body is compiled at its second entry
/// again, so that a method entered once runs interpreted.
fn stop_customizing(interpreter: &mut Interpreter) {
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    interpreter.set_stress(StressMode::CompileEarly, false);
}

/// An interpreted send into a body with a copy for its receiver enters
/// the body's dispatching entry, whose rows find the copy: the answer
/// holds, and the calls through the entry are counted.
// spec: vm.machine.copy-per-receiver-and-level
#[test]
fn an_interpreted_send_reaches_its_copy_through_the_dispatching_entry() {
    let (mut interpreter, class) = load_customizing(PICK_ON_NINE_APPLICATIONS, Lowering::Reference);
    interpreter.set_jit_counting(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(send_unary(&mut interpreter, &subject, "pickTwo"), 9900);
    }
    if !counts_the_copies() {
        return;
    }
    let base_class = class_answered(&mut interpreter, &subject, "aClass");
    assert_eq!(
        interpreter.jit_customized_copies(
            &base_class,
            MethodSide::Instance,
            Symbol::intern("pick:")
        ),
        2
    );
    let before = interpreter.jit_statistics().dispatched_calls;
    assert_eq!(send_unary(&mut interpreter, &subject, "pickTwo"), 9900);
    assert!(
        interpreter.jit_statistics().dispatched_calls >= before + 2,
        "each interpreted send enters its copy through the entry"
    );
}

/// An interpreted send whose receiver has no copy of a body that has
/// copies for others finds no row and runs the baseline code, with the
/// right answer, so that no copy traps at its `other` site; one whose
/// receiver has a copy runs it to that trap.
#[test]
fn an_interpreted_send_without_a_copy_runs_the_baseline_code() {
    let (mut interpreter, class) = load_customizing(PICK_ON_NINE_APPLICATIONS, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(send_unary(&mut interpreter, &subject, "pickTwo"), 9900);
    }
    // No copy is made for a `C`, whose first send spends no budget now.
    stop_customizing(&mut interpreter);
    let before = interpreter.jit_statistics().traps;
    assert_eq!(send_unary(&mut interpreter, &subject, "pickOnAnother"), 7);
    let between = interpreter.jit_statistics().traps;
    assert_eq!(send_unary(&mut interpreter, &subject, "pickFirstTaking"), 7);
    if !a_copy_runs_to_its_trap() {
        return;
    }
    let base_class = class_answered(&mut interpreter, &subject, "aClass");
    assert_eq!(
        interpreter.jit_customized_copies(
            &base_class,
            MethodSide::Instance,
            Symbol::intern("pick:")
        ),
        2
    );
    assert_eq!(between, before, "no copy ran the send on a `C`");
    assert_eq!(
        interpreter.jit_statistics().traps,
        between + 1,
        "a `B1`'s copy ran the send on a `B1`"
    );
}

/// A body with more copies than its dispatching rows hold: an interpreted
/// send reaches every receiver's copy all the same, the one past the
/// eighth row too, by the key's lookup. Each receiver is tried in an
/// interpreter of its own, with all nine copies installed, since a
/// second trap at the `other` site makes the copy that takes it not
/// entrant: the copy runs to its trap there, which the baseline code a
/// send past the rows would run does not take.
// spec: vm.machine.dispatching-rows
#[test]
fn an_interpreted_send_reaches_a_copy_past_the_dispatching_rows() {
    for index in 1..=9 {
        let (mut interpreter, class) =
            load_customizing(PICK_ON_NINE_APPLICATIONS, Lowering::Optimized);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "pickAll"), 44550);
        }
        stop_customizing(&mut interpreter);
        let chosen = interpreter.enter(|mutator| mutator.stash(Value::small_integer(index)));
        expect_ok(
            interpreter.send(&subject, Symbol::intern("choose:"), &[chosen]),
            "choose:",
        );
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        let copies = interpreter.jit_customized_copies(
            &base_class,
            MethodSide::Instance,
            Symbol::intern("pick:"),
        );
        let before = interpreter.jit_statistics().traps;
        assert_eq!(
            send_unary(&mut interpreter, &subject, "pickChosenTaking"),
            7
        );
        if !a_copy_runs_to_its_trap() {
            continue;
        }
        assert_eq!(copies, 9, "a copy for each receiver");
        assert_eq!(
            interpreter.jit_statistics().traps,
            before + 1,
            "the send on receiver {index} ran its copy"
        );
    }
}

ns_runtime::for_each_lowering! {
    /// A compaction of the code zone moves the copies a body's
    /// dispatching rows name, and the rows move with them: under the stress
    /// mode `COMPACT_CODE`, which compacts at its safepoints, the program's
    /// answer holds at every run, and after a compaction between runs that
    /// frees the lean bodies and slides the optimized code down into their room
    /// the rows name the same copies at their new addresses. The second half
    /// runs in an interpreter of its own, without the mode: which bodies the
    /// first half's compactions left optimized, and which of them inlined
    /// `sum`, depends on where the mode's schedule fell, and the body must have
    /// copies before the compaction for the check to say anything. Debug builds
    /// only, where the stress mode `COMPACT_CODE` exists.
    #[cfg(debug_assertions)]
    // spec: vm.machine.dispatching-rows
    // spec: vm.machine.compaction-remaps-every-holder
    fn a_compaction_remaps_the_dispatching_rows(lowering) {
        let (mut interpreter, class) =
            load_customizing(A_PRIVATE_METHOD_ON_TWO_APPLICATIONS, lowering);
        interpreter.set_stress(StressMode::CompactCode, true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..4 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5000);
        }
        let (mut interpreter, class) =
            load_customizing(A_PRIVATE_METHOD_ON_TWO_APPLICATIONS, lowering);
        interpreter.set_stress(StressMode::CompactCode, false);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5000);
        let base_class = class_answered(&mut interpreter, &subject, "aClass");
        let before = dispatching_entries(&mut interpreter, &base_class, "sum");
        let copy_count = interpreter.jit_customized_copies(
            &base_class,
            MethodSide::Instance,
            Symbol::intern("sum"),
        );
        interpreter.compact_jit_zone_sparing_optimized();
        let (rows, copies) = dispatching_entries(&mut interpreter, &base_class, "sum");
        let copies_kept = interpreter.jit_customized_copies(
            &base_class,
            MethodSide::Instance,
            Symbol::intern("sum"),
        );
        assert_eq!(rows, copies, "the rows name the copies where they lie now");
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5000);
        if counts_the_copies() {
            assert!(!before.1.is_empty(), "the body had copies before the compaction");
            assert_eq!(copies_kept, copy_count, "the compaction kept every copy");
            assert_eq!(before.0.len(), rows.len(), "a row for each copy still");
            assert_ne!(before.0, rows, "the compaction moved the copies the rows name");
        }
    }
}

/// The squares of 1 to 100,000 summed by a loop that sends `square:` for
/// each, whose send is an interrupt point of its optimized code: every
/// call pushes `square:` into its optimized code afresh, so that
/// `FORCE_DEOPTS`'s countdown meets its point at every turn.
const SUM_OF_SQUARES_BY_SENDS: &str = indoc! {"
    class Subject = Object new () (
      square: value = (
        ^self times: value with: value
      )
      times: left with: right = (
        ^left * right
      )
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          sum:: sum + (self square: index).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Under the stress mode `FORCE_DEOPTS` optimized code leaves at every n-th
    /// interrupt point it passes, writing its frame back and handing the
    /// instruction to the interpreter, and the answer is the interpreter's.
    /// With the stress mode `COMPILE_EARLY`, as `run_optimizing`, so
    /// that the reference lowering's bodies, which exit at once at their
    /// uncached sends, are compiled and optimized too.
    fn under_force_deopts_every_point_leaves_and_the_answer_holds(lowering) {
        let (mut interpreter, class) = load_with(SUM_OF_SQUARES_BY_SENDS, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::ForceDeopts, true);
        assert_eq!(run(&mut interpreter, &class), expected_sum_of_squares());
        let statistics = interpreter.jit_statistics();
        // Under the stress mode `COMPACT_CODE` the reference lowering's bodies
        // spend no budget: each is compiled afresh at its push, which spends
        // nothing, and exits at its first send, uncached, before it
        // spends at a back jump (`spends_no_budget_in_a_loop`).
        if lowering == Lowering::Reference && the_stress_mode_compact_code_is_on() {
            return;
        }
        assert!(
            statistics.forced_exits > 100,
            "{} forced exits of optimized code",
            statistics.forced_exits
        );
    }
}

/// `FORCE_DEOPTS`'s forced exits never count against the optimized code's
/// `EXIT_BUDGET`, as `EXIT_LOOPS`'s forced poll exits never do: outside the
/// stress mode `COMPILE_EARLY`, which abandons nothing, `square:`'s optimized
/// code leaves thousands of times and stays installed. The optimized
/// lowering's: the reference lowering's uncached sends exit at once, so that no
/// body of it is compiled outside the stress mode `COMPILE_EARLY`.
#[test]
fn the_forced_exits_of_force_deopts_abandon_nothing() {
    let (mut interpreter, class) = load_with(SUM_OF_SQUARES_BY_SENDS, Lowering::Optimized);
    interpreter.set_stress(StressMode::ForceDeopts, true);
    assert_eq!(run(&mut interpreter, &class), expected_sum_of_squares());
    let statistics = interpreter.jit_statistics();
    assert!(
        statistics.forced_exits > 100,
        "{} forced exits of optimized code",
        statistics.forced_exits
    );
    if !a_stress_mode_is_on() {
        assert_eq!(statistics.abandoned_optimized_bodies, 0, "{statistics:?}");
    }
}

/// `block` copies two values and keeps a temporary of its own that it reads
/// before it assigns it: `run` calls it over and over, so that its optimized
/// code is entered at its first instruction each time.
const BLOCK_OVER_COPIED_VALUES: &str = indoc! {"
    class Subject = Object new () (
      blockOver: first with: second = (
        ^[:value |
          | seen |
          (seen isNil) ifTrue: [seen:: first].
          seen:: seen + (self scaled: value).
          seen - second
        ]
      )
      scaled: value = (
        ^value * 3
      )
      public run = (
        |
          block = blockOver: 1000 with: 7.
          sum ::= 0.
          index ::= 0.
        |
        [index < 3000] whileTrue: [
          sum:: sum + (block value: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Optimized code of a block holds none of the registers a push fills --
    /// the values its closure copied and its temporaries' `nil` --, so that an
    /// exit at its entry, which `FORCE_DEOPTS` forces, fills them.
    // spec: vm.machine.optimized-frame-is-interpreters
    fn an_exit_at_the_entry_of_a_block_fills_its_registers_as_a_push(lowering) {
        let (mut interpreter, class) = load_spending_with(BLOCK_OVER_COPIED_VALUES, lowering);
        interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_stress(StressMode::ForceDeopts, true);
        let sum = (0..3000_i64).map(|index| 1000 + 3 * index - 7).sum::<i64>();
        assert_eq!(run(&mut interpreter, &class), sum);
        let statistics = interpreter.jit_statistics();
        // `COMPACT_CODE` compiles the reference lowering's bodies afresh at
        // every push (`under_force_deopts_every_point_leaves_and_the_answer_holds`).
        if lowering == Lowering::Reference && the_stress_mode_compact_code_is_on() {
            return;
        }
        assert!(statistics.forced_exits > 10, "{} forced exits", statistics.forced_exits);
    }
}

/// `sweep:` runs a loop of `turns` turns whose every turn sends `step:`
/// three times -- three interrupt points of its optimized code, and its
/// back edge's poll a fourth -- while `step:`, which only answers its
/// argument, has none: `run` calls it a hundred times, each call one
/// long activation of `sweep:`'s optimized code, so that the points it
/// passes are the only ones counted down between two safepoints.
const LONG_OPTIMIZED_LOOP: &str = indoc! {"
    class Subject = Object new () (
      step: value = (
        ^value
      )
      sweep: turns = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < turns] whileTrue: [
          sum:: sum + (self step: index) + (self step: 1) + (self step: 2).
          index:: index + 1.
        ].
        ^sum
      )
      public run = (
        |
          total ::= 0.
          call ::= 0.
        |
        [call < 100] whileTrue: [
          total:: total + (self sweep: 300).
          call:: call + 1.
        ].
        ^total
      )
    ) : ()
"};

/// The stress mode `FORCE_DEOPTS` forces exits deep in one long activation of
/// optimized code, not only within its first few points: a forced exit
/// leaves the activation's optimized code for good, so that its n-th
/// point is forced only by a countdown of n, and the draw reaches
/// 987 -- the 247th turn of `sweep:`'s loop, past many a write-back of the
/// values its back edge carries. The optimized lowering's, which inlines
/// the loop's blocks into `sweep:`.
/// A first run, with nothing optimized, records every site, so that the
/// optimized code speculates on none: compiled at its first spend, before
/// its sends ran, it would trap at the first, and each activation would
/// leave it at its first turn.
#[test]
fn force_deopts_forces_exits_deep_in_a_long_optimized_activation() {
    let (mut interpreter, class) = load_with(LONG_OPTIMIZED_LOOP, Lowering::Optimized);
    // Whatever stress mode the environment sets, the first run optimizes
    // nothing.
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    let turn = (0..300).sum::<i64>() + 3 * 300;
    assert_eq!(run(&mut interpreter, &class), 100 * turn);
    interpreter.set_stress(StressMode::ForceDeopts, true);
    assert_eq!(run(&mut interpreter, &class), 100 * turn);
    let statistics = interpreter.jit_statistics();
    assert!(statistics.forced_exits > 0, "no forced exit");
    // Under a mode beside it whose every poll leaves machine code, each
    // activation of `sweep:` leaves its optimized code for good at its
    // first back edge, and the safepoint there sets the next countdown,
    // so that no point past the first few is ever reached.
    if a_stress_mode_beside_force_deopts_polls_out() {
        return;
    }
    assert!(
        statistics.forced_exits >= 50,
        "{} forced exits",
        statistics.forced_exits
    );
    assert!(
        statistics.deepest_forced_exit >= 610,
        "the deepest forced exit at point {}",
        statistics.deepest_forced_exit
    );
}

/// `turn:` sending each of `CALLEES` loopless callees once in its first
/// two turns, which fill the sends' caches and compile the callees, and
/// once a turn from the `STAGGER * index`-th on, which `run`'s loop calls `TURNS` times,
/// so that `turn:` runs in machine code: with a budget of
/// `OPTIMIZING_BUDGET`, the callees' budgets run out one after another,
/// each in an activation of `turn:` of its own, each request raising a
/// real safepoint request, at which `turn:`'s next compiled send is
/// refused at the callee's prologue.
fn callees_optimized_one_after_another() -> String {
    let callees: String = (0..CALLEES)
        .map(|index| {
            formatdoc! {"
                  callee{index}: value = (
                    ^value + {index}
                  )
            "}
        })
        .collect();
    let sends: String = (0..CALLEES)
        .map(|index| {
            let from = STAGGER * index;
            format!(
                "    ((value < 2) | (value >= {from})) ifTrue: [sum:: sum + (self callee{index}: value)].\n"
            )
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {callees}  turn: value = (
            | sum ::= 0. |
        {sends}    ^sum
          )
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < {TURNS}] whileTrue: [
              sum:: sum + (self turn: index).
              index:: index + 1.
            ].
            ^sum
          )
        ) : ()
    "}
}

/// More callees than a body's `EXIT_BUDGET` of 64 exits.
const CALLEES: i64 = 100;

/// The turns between the first sends of two callees.
const STAGGER: i64 = 30;

/// Enough turns for the last callee to run its budget out.
const TURNS: i64 = 6000;

/// A caller whose callees keep requesting their optimization is not
/// abandoned, however many there are: each callee's run-out leaves its
/// prologue for the walk (`stubs::ExitKind::BudgetSpent`), an exit
/// counted against no budget, and a push refused at a callee's prologue
/// because a real safepoint request lowered the depth limit word -- the
/// request of a callee whose budget ran out -- is not counted against
/// the caller, whose code it says nothing of.
#[test]
fn a_caller_whose_callees_keep_requesting_optimization_is_not_abandoned() {
    let source = callees_optimized_one_after_another();
    let (mut interpreter, class) = load_spending_with(&source, Lowering::Optimized);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let expected: i64 = (0..CALLEES)
        .map(|index| {
            (0..TURNS)
                .filter(|value| *value < 2 || *value >= STAGGER * index)
                .map(|value| value + index)
                .sum::<i64>()
        })
        .sum();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
    let statistics = interpreter.jit_statistics();
    if a_stress_mode_is_on() {
        return;
    }
    assert!(
        statistics.optimization_requests > 64,
        "{} optimization requests",
        statistics.optimization_requests
    );
    assert!(statistics.budget_exits > 64, "{statistics:?}");
    assert_eq!(statistics.abandoned_bodies, 0, "{statistics:?}");
    assert_eq!(statistics.abandoned_optimized_bodies, 0, "{statistics:?}");
}

/// `sweep:`, compiled by its first two calls, whose loops turn no turn,
/// then called once more to turn `CALLEES` turns, each of which sends a
/// callee it never sent before: every one of those calls finds a callee
/// that has no machine code yet, and every refusal leaves `sweep:`'s
/// frame to the interpreter until its loop's back edge enters the
/// machine code again.
fn a_caller_of_callees_never_compiled() -> String {
    let callees: String = (0..CALLEES)
        .map(|index| {
            formatdoc! {"
                  callee{index}: value = (
                    ^value + {index}
                  )
            "}
        })
        .collect();
    let sends: String = (0..CALLEES)
        .map(|index| {
            format!(
                "      index = {index} ifTrue: [sum:: sum + (self callee{index}: 1)].
"
            )
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {callees}  sweep: turns = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < turns] whileTrue: [
        {sends}      index:: index + 1.
            ].
            ^sum
          )
          public run = (
            ^(self sweep: 0) + (self sweep: 0) + (self sweep: {CALLEES})
          )
        ) : ()
    "}
}

/// A callee that has no machine code yet -- never compiled, or freed by a
/// compaction and counting its entries again -- runs above its caller, which
/// leaves nothing: a caller of more such callees than its exit budget is
/// not abandoned. Under the stress mode `COMPACT_CODE`, whose compactions
/// free every callee between two of its caller's calls, every call of a loop
/// was refused this way, and the loop's body abandoned.
#[test]
fn a_caller_of_callees_never_compiled_is_not_abandoned() {
    let source = a_caller_of_callees_never_compiled();
    let (mut interpreter, class) = load_with(&source, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let expected: i64 = (0..CALLEES).map(|index| 1 + index).sum();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
    let statistics = interpreter.jit_statistics();
    // The stress mode `COMPACT_CODE` alone frees every callee between two
    // calls, the very case the rule is for.
    if !a_stress_mode_is_on() || only_the_stress_mode_compact_code_is_on() {
        assert_eq!(statistics.abandoned_bodies, 0, "{statistics:?}");
    }
    if a_stress_mode_is_on() {
        return;
    }
    assert!(statistics.interpreted_calls >= 64, "{statistics:?}");
    assert_eq!(statistics.pushes_refused, 0, "{statistics:?}");
}

/// Whether the stress mode `COMPACT_CODE` is the one stress mode the
/// environment turns on.
fn only_the_stress_mode_compact_code_is_on() -> bool {
    the_stress_mode_compact_code_is_on()
        && StressMode::ALL
            .into_iter()
            .all(|mode| mode == StressMode::CompactCode || !mode.is_on_in_environment())
}

/// `sweep:`, compiled by its first two calls, whose loops turn no turn,
/// then called once more to turn `TURNS_PAST_THE_BUDGET` turns, each of
/// which calls `large:`, a body of many additions and no send to compile
/// beside it; `measureSweep` and `measureLarge` compile only `sweep:` and
/// only `large:`, which the second of their two calls compiles.
fn a_caller_of_a_callee_the_zone_cannot_hold() -> String {
    let additions: String = (0..200)
        .map(|index| format!("    sum:: sum + value + {index}.\n"))
        .collect();
    formatdoc! {"
        class Subject = Object new () (
          large: value = (
            | sum ::= 0. |
        {additions}    ^sum
          )
          sweep: turns = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < turns] whileTrue: [
              sum:: sum + (self large: index).
              index:: index + 1.
            ].
            ^sum
          )
          public measureSweep = (
            ^(self sweep: 0) + (self sweep: 0)
          )
          public measureLarge = (
            ^(self large: 0) + (self large: 0)
          )
          public run = (
            ^(self sweep: 0) + (self sweep: 0) + (self sweep: {TURNS_PAST_THE_BUDGET})
          )
        ) : ()
    "}
}

/// More turns than a body's `EXIT_BUDGET` of 64 exits.
const TURNS_PAST_THE_BUDGET: i64 = 200;

/// How many bytes of a fresh zone `selector` leaves used past its stubs,
/// sent to a fresh instance of `source`'s class.
fn zone_bytes_compiled_by(source: &str, selector: &str) -> usize {
    let (mut interpreter, class) = load_with(source, Lowering::Optimized);
    interpreter.set_jit_zone_bytes(1 << 20);
    let stubs = interpreter.table_sizes().zone_used_bytes;
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    send_unary(&mut interpreter, &subject, selector);
    interpreter.table_sizes().zone_used_bytes - stubs
}

/// A callee whose compile the exhausted zone holds, to be tried again only
/// after a growing number of held ones, runs above its caller, which stays in
/// its code however often it calls it: what the zone does spends nothing of
/// the caller's budget.
/// The zone holds its stubs, `large:` and half of `sweep:`: `large:`
/// fits the zone emptied -- a body larger than that is refused for good,
/// and its calls refused by the refusing stub -- but not beside
/// `sweep:`, which the compaction keeps while it runs.
#[test]
fn a_caller_of_a_callee_the_exhausted_zone_holds_is_not_abandoned() {
    let source = a_caller_of_a_callee_the_zone_cannot_hold();
    let expected: i64 = (0..TURNS_PAST_THE_BUDGET)
        .map(|value| (0..200).map(|index| value + index).sum::<i64>())
        .sum();
    let sweep_bytes = zone_bytes_compiled_by(&source, "measureSweep");
    let large_bytes = zone_bytes_compiled_by(&source, "measureLarge");
    let (mut interpreter, class) = load_with(&source, Lowering::Optimized);
    interpreter.set_jit_zone_bytes(1 << 20);
    let stubs = interpreter.table_sizes().zone_used_bytes;
    let checked = !a_stress_mode_is_on();
    if checked {
        interpreter.set_jit_zone_bytes(stubs + large_bytes + sweep_bytes / 2);
    }
    // Under `NS_NEXT_NO_JIT=1` the bootstrap ran with the JIT off, which
    // refused the bodies it entered: the run refuses none.
    let refused_before = interpreter.jit_statistics().refused_bodies;
    assert_eq!(run(&mut interpreter, &class), expected);
    if !checked {
        return;
    }
    let statistics = interpreter.jit_statistics();
    assert_eq!(statistics.abandoned_bodies, 0, "{statistics:?}");
    assert_eq!(statistics.exits, 0, "{statistics:?}");
    let calls = TURNS_PAST_THE_BUDGET.unsigned_abs();
    assert_eq!(statistics.interpreted_calls, calls, "{statistics:?}");
    assert_eq!(statistics.refused_bodies, refused_before, "{statistics:?}");
}

/// Holds `statistics` to some body optimized -- but under a stress mode
/// that keeps a loop's bodies from spending their budgets
/// (`spends_no_budget_in_a_loop`).
fn assert_some_optimized(statistics: &JitStatistics, lowering: Lowering) {
    if spends_no_budget_in_a_loop(lowering) {
        return;
    }
    assert!(statistics.optimized_bodies >= 1, "a body is optimized");
}

/// A loop calling `guarded` 10,000 times, whose budget runs out after a
/// few hundred calls: from then on the loop's calls enter its optimized
/// code, whose `on:do:` send's callee signals a resumable exception, so
/// that the exit materializes `guarded`'s optimized frame, and the
/// handler's `resume:` returns into it.
const SIGNAL_IN_A_HOT_LOOP: &str = indoc! {"
    class Subject = Object new () (
      warn = (
        ^(Exception signal) + 1
      )
      guarded = (
        ^[self warn] on: Exception do: [:e | e resume: 0]
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 10000] whileTrue: [
          total:: total + self guarded.
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame of optimized code that an exit materialized is returned to
    /// in its baseline code, the only code with an entry at every
    /// instruction, and the answer is the interpreter's: in the second
    /// run, after the first optimized `guarded` and `warn`, every signal
    /// materializes frames that stood in optimized code, and the frames
    /// returned to are those of bodies with optimized code, which go on in
    /// their baseline code.
    // spec: vm.machine.exited-frame-returns-through-loop
    // spec: vm.machine.entered-only-at-entries
    fn a_frame_returned_to_resumes_in_baseline_code(lowering) {
        let (answers, statistics, last) = run_optimizing(SIGNAL_IN_A_HOT_LOOP, lowering, 2);
        assert_eq!(answers, vec![10_000; 2]);
        // The stress mode `COMPACT_CODE` compacts several times a turn here, by
        // a schedule the frames' size sets, and each compaction clears the
        // budgets of the bodies it frees: whether one ever runs out is an
        // accident of the two rhythms
        // (`docs/issues/0332-compaction-that-frees-live-body-forgets-optimization-budget.md`).
        if !the_stress_mode_compact_code_is_on() {
            assert_some_optimized(&statistics, lowering);
        }
        if pins_the_tiers(lowering) {
            assert!(
                last.optimized_frames_materialized >= 10_000,
                "{} frames of optimized code materialized",
                last.optimized_frames_materialized
            );
            // One a turn: the `on:do:` frame, which the search for the handler
            // gave an object and which so leaves its code at its return. Those
            // of `warn` and `guarded` are returned into as they stand.
            assert!(
                last.optimized_bodies_resumed >= 9_990,
                "{} frames of optimized bodies resumed in baseline code",
                last.optimized_bodies_resumed
            );
            assert!(
                last.returns_into_standing >= 19_990,
                "{} returns into frames that stand",
                last.returns_into_standing
            );
        }
    }
}

/// A loop whose every turn calls `add:to:`, which sends `evaluate:or:`
/// with `nil`, and from its 9,001st call on with a block capturing its
/// arguments, which `evaluate:or:` keeps in a slot and evaluates: the
/// send has run from the first call, so the block escapes into it, and
/// by the 9,001st call `add:to:`'s budget has run out and it is optimized,
/// so that its optimized code makes the first of its closures.
const CLOSURE_IN_A_HOT_LOOP: &str = indoc! {"
    class Subject = Object new (
      | kept |
    ) (
      evaluate: block or: sum = (
        kept:: block.
        ^block isNil ifTrue: [sum] ifFalse: [block value]
      )
      add: index to: total = (
        ^self evaluate: (index > 9000 ifTrue: [[total + index]] ifFalse: [nil]) or: total + index
      )
      public run = (
        |
          total ::= 0.
          index ::= 1.
        |
        [index <= 10000] whileTrue: [
          total:: self add: index to: total.
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `add:to:`'s optimized code makes its block, which `evaluate:or:`
    /// keeps and so lets escape -- its send ran before the copy was
    /// compiled, with `nil`, the block a branch made only past index
    /// 9000 -- and the answer is the interpreter's. Only a frame that left
    /// the copy, which had never seen the branch taken, goes on in the
    /// body's twin, compiled once.
    // spec: vm.machine.reify-only-in-twin
    fn a_closure_first_made_past_the_copy_s_compile_answers_as_the_interpreter(lowering) {
        let (answers, statistics, last) = run_optimizing(CLOSURE_IN_A_HOT_LOOP, lowering, 2);
        assert_eq!(answers, vec![50_005_000; 2]);
        assert_some_optimized(&statistics, lowering);
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.compiled_twins, 1, "{statistics:?}");
            assert_eq!(last.compiled_twins, 0, "{last:?}");
        }
    }
}

/// A loop calling `step:at:` 3,100 times, whose budget runs out after a
/// few hundred calls, so that the loop's calls enter its optimized code;
/// from the 3,001st call on `step:at:` sends `probe:`, a site that ran on
/// `self` alone, to a `Stranger`, where the setter of its slot
/// `doesNotUnderstand` answers it, which machine code leaves to the
/// interpreter: an exit of the optimized code at every call. The site
/// ran, so its send is no trap: a send never executed is one, which
/// counts against no budget. `self`'s `probe:` weighs more than the
/// inlining plan inlines, so that the site stays its send rather than a
/// type-case whose receiver it never saw traps.
const EXITING_HOT_LOOP: &str = indoc! {"
    class Subject = Object new (
      | stranger = Stranger new. |
    ) (
      class Stranger = (
        | public doesNotUnderstand ::= nil. |
      ) ()
      step: target at: value = (
        target probe: value.
        ^1
      )
      public probe: value = (
        ^value + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 3100] whileTrue: [
          sum:: sum + (self step: (index < 3000 ifTrue: [self] ifFalse: [stranger]) at: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `source`'s `run` with the JIT on and every body's budget
/// `OPTIMIZING_BUDGET`, outside the stress mode `COMPILE_EARLY`, which never
/// abandons a body; and what the JIT did meanwhile.
fn run_abandoning(source: &str, lowering: Lowering) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    // `run`'s frame never switches into its copy, which would inline
    // `step:at:`.
    interpreter.set_optimized_switch(false);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_jit_counting(true);
    let before = interpreter.jit_statistics();
    let answer = run(&mut interpreter, &class);
    if let Err(message) = interpreter.verify_cells() {
        panic!("after the run: {message}");
    }
    (answer, since(interpreter.jit_statistics(), before))
}

ns_runtime::for_each_lowering! {
    /// `step:at:`'s optimized code exits at each of the last hundred calls:
    /// the exits count against its own budget, never its baseline code's,
    /// so that at the sixty-fourth its optimized code alone is abandoned
    /// and the rest of the calls run its baseline code, whose thirty-six
    /// exits abandon nothing. The reference lowering's sends are uncached
    /// and exit, so that its bodies are never compiled.
    fn an_optimized_body_that_keeps_exiting_is_abandoned_and_baseline_stays(lowering) {
        let (answer, statistics) = run_abandoning(EXITING_HOT_LOOP, lowering);
        assert_eq!(answer, 3100);
        if pins_the_tiers(lowering) {
            assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
            assert_eq!(statistics.optimized_exits, 64, "{statistics:?}");
            assert_eq!(statistics.abandoned_optimized_bodies, 1, "{statistics:?}");
            assert_eq!(statistics.abandoned_bodies, 0, "{statistics:?}");
            assert_eq!(statistics.traps, 0, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A loop sending `add:` to an object whose `add:` adds: the send's
    /// cell names the callee's machine entry once the miss has compiled
    /// it, so the loop's calls reach machine code by `call` and come back
    /// by `ret`, and the sum is the interpreter's. The reference
    /// lowering's sends are uncached and exit.
    // spec: vm.machine.return-address-slot
    fn a_compiled_send_calls_compiled_code(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              class Adder = () (
                public add: value = (
                  ^value + 1
                )
                public sumWith: adder = (
                  |
                    sum ::= 0.
                    index ::= 0.
                  |
                  [index < 10000] whileTrue: [
                    sum:: sum + (adder add: index).
                    index:: index + 1.
                  ].
                  ^sum.
                )
              )
              public run = (
                |
                  adder = Adder new.
                |
                ^adder sumWith: adder.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 50_005_000);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized {
            // A stress mode that exits at every poll, or that holds the
            // safepoint request so that every compiled push is refused,
            // leaves the loop to the interpreter after its first round.
            let expected = if a_stress_mode_is_on() { 0 } else { 9_000 };
            assert!(
                done.compiled_calls >= expected,
                "the loop's sends call compiled code: {}",
                done.compiled_calls
            );
            assert!(done.miss_leaf_calls >= 1, "the first send missed");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// `fib:` recurses without a loop. `run`, entered once, stays
    /// interpreted, and so does the first `fib:`, whose sends' pushes
    /// compile the body; from then
    /// on an interpreted frame's send of `fib:` calls its machine code
    /// (`jit::called`), whose own sends call it through their cells, so
    /// that the recursion runs in machine code below an interpreted root.
    fn a_recursion_rooted_in_an_interpreted_frame_runs_in_machine_code(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public fib: n = (
                n < 2 ifTrue: [^1].
                ^(self fib: n - 1) + (self fib: n - 2).
              )
              public run = (
                ^self fib: 20.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 10_946);
        let done = since(interpreter.jit_statistics(), before);
        let (mut interpreted, class) = load_with(source, lowering);
        interpreted.set_jit_enabled(false);
        assert_eq!(run(&mut interpreted, &class), 10_946);
        // The reference lowering's sends are uncached and leave machine
        // code; a stress mode leaves it far more often than the program
        // needs to.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.called_entries > 0,
                "an interpreted send called `fib:`'s machine code"
            );
            assert!(
                done.compiled_calls > 10_000,
                "the recursion ran in machine code: {}",
                done.compiled_calls
            );
        }
    }
}

/// An interpreted `run:`'s send of `first:with:`, called in machine code
/// once `first:with:` is compiled, whose own send of `second:with:`
/// reaches, at the run's last round, the closure `second:with:` makes
/// there and runs, which machine code does not run: `second:with:`'s frame and
/// `first:with:`'s wait above the interpreted sender, and the unhandled error
/// the closure raises records the stack.
const CALLED_THEN_CLOSURE: &str = indoc! {"
    class Subject = Object new () (
      class Chain = () (
        public first: value with: chain = (
          ^(chain second: value + 1 with: chain) + 1
        )
        public second: value with: chain = (
          value > 100 ifTrue: [^[nil frobnicate] value].
          ^value * 2
        )
        public run: chain = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 200] whileTrue: [
            sum:: sum + (chain first: index with: chain).
            index:: index + 1.
          ].
          ^sum.
        )
      )
      public run = (
        |
          chain = Chain new.
        |
        ^chain run: chain.
      )
    ) : ()
"};

/// What each line of a stack trace names, without where it stands.
fn methods_of(lines: &[String]) -> Vec<&str> {
    let named = |line| str::split_once(line, " at ").map_or(line, |(method, _)| method);
    lines.iter().map(|line| named(line.as_str())).collect()
}

/// The stack `CALLED_THEN_CLOSURE`'s unhandled error recorded, with the JIT
/// on or off, and what the JIT did meanwhile.
fn called_then_closure_stack(
    lowering: Lowering,
    jit: bool,
) -> (Vec<String>, Vec<String>, JitStatistics) {
    let (mut interpreter, class) = load_with(CALLED_THEN_CLOSURE, lowering);
    interpreter.set_jit_enabled(jit);
    let before = interpreter.jit_statistics();
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    match interpreter.send(&instance, Symbol::intern("run"), &[]) {
        Err(HostSignal::Error(error)) => {
            assert!(error.message.contains("frobnicate"), "{}", error.message);
        }
        _ => panic!("run: expected the unhandled error"),
    }
    let done = since(interpreter.jit_statistics(), before);
    let in_code = interpreter.compiled_frames_of_the_stack_trace();
    (interpreter.stack_trace(), in_code, done)
}

ns_runtime::for_each_lowering! {
    // spec: vm.machine.observers-after-exit
    // spec: vm.machine.standing-frames
    fn a_called_body_waits_above_its_interpreted_sender_to_the_end_of_the_run(lowering) {
        let (compiled, in_code, statistics) = called_then_closure_stack(lowering, true);
        let (interpreted, ..) = called_then_closure_stack(lowering, false);
        assert_eq!(compiled, interpreted);
        // The stress mode `SUSPEND_FRAMES` suspends every activation into its
        // frame object at a safepoint and resumes only the top one, and
        // the trace (`Interpreter::stack_trace`) names only the
        // activations on the stack: there, with the JIT on as off, it
        // holds only those pushed since the last suspension --
        // `defaultAction`'s alone -- and none of the two frames.
        if StressMode::SuspendFrames.is_on_in_environment()
        {
            return;
        }
        assert!(
            compiled.iter().any(|frame| frame.starts_with("second:with:")),
            "the innermost method's frame: {compiled:?}"
        );
        assert!(
            compiled.iter().any(|frame| frame.starts_with("first:with:")),
            "the called body's frame: {compiled:?}"
        );
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                statistics.called_entries > 0,
                "`run:`'s send called `first:with:`'s machine code"
            );
            let in_code: Vec<&str> = methods_of(&in_code);
            for method in ["first:with:", "second:with:"] {
                assert!(in_code.contains(&method), "it waits in machine code: {in_code:?}");
            }
            // The error's end of the run only passes both.
            assert_eq!(statistics.materialized_frames, 0, "{statistics:?}");
            assert!(statistics.frames_passed >= 2, "{statistics:?}");
        }
    }
}

/// Whether the environment turns a stress mode on (`NS_NEXT_STRESS_*`
/// set, and neither empty nor `0`), under which machine code leaves for
/// the interpreter far more often than a program needs it to.
fn a_stress_mode_is_on() -> bool {
    StressMode::any_is_on_in_environment()
}

/// Whether the environment turns the stress mode `COMPACT_CODE` on, which frees
/// and compiles again every body no activation runs at its safepoints, so that
/// a body's entries and calls are not those of its one compile.
fn the_stress_mode_compact_code_is_on() -> bool {
    StressMode::CompactCode.is_on_in_environment()
}

/// The stress modes beside the stress mode `FORCE_DEOPTS` under which every
/// poll leaves machine code (`a_stress_mode_polls_out`): the stress mode
/// `EXIT_LOOPS`, whose polls exit unconditionally, and every mode that holds
/// the safepoint request, which a poll takes
/// (`Interpreter::hold_safepoints_for_stress`), but the stress modes
/// `PATCH_STATEMENTS` and `STEP_DEBUGGER`, which `load_spending_with` switches
/// off, so that they hold nothing here; and the stress mode `REENTER_LOOPS`,
/// under which a body with a copy leaves its baseline code at every backward
/// jump.
const MODES_THAT_POLL_OUT: [StressMode; 10] = [
    StressMode::ExitLoops,
    StressMode::MoveObjects,
    StressMode::ClearCaches,
    StressMode::CollectHeap,
    StressMode::CollectNursery,
    StressMode::SuspendFrames,
    StressMode::CompactCode,
    StressMode::PauseDebugger,
    StressMode::ReenterLoops,
    StressMode::LeaveCallers,
];

/// The stress modes under which every body is compiled at its first
/// entry: the stress mode `COMPILE_EARLY`, and the stress mode
/// `OPTIMIZE_EARLY`, which the stress modes `FORCE_DEOPTS`,
/// `DISCARD_OPTIMIZED`, `REENTER_LOOPS`, `LEAVE_CALLERS` and
/// `INTERPRET_CALLEES` turn on with them.
const MODES_THAT_COMPILE_AT_FIRST_ENTRY: [StressMode; 7] = [
    StressMode::CompileEarly,
    StressMode::OptimizeEarly,
    StressMode::ForceDeopts,
    StressMode::DiscardOptimized,
    StressMode::ReenterLoops,
    StressMode::LeaveCallers,
    StressMode::InterpretCallees,
];

/// Whether the environment turns on a stress mode, other than the stress mode
/// `FORCE_DEOPTS` a test sets itself, under which every poll leaves machine
/// code.
fn a_stress_mode_beside_force_deopts_polls_out() -> bool {
    MODES_THAT_POLL_OUT
        .into_iter()
        .any(StressMode::is_on_in_environment)
}

/// Whether the environment turns on a stress mode under which every poll
/// leaves machine code: the stress mode `EXIT_LOOPS`, whose polls exit
/// unconditionally, and every mode that holds the safepoint request, which a
/// poll takes (`Interpreter::hold_safepoints_for_stress`), and the stress mode
/// `FORCE_DEOPTS`, whose every forced exit holds it until the next
/// safepoint resets the countdown. The JIT's, the optimize and the wide
/// encoding's stress modes leave the polls alone.
fn a_stress_mode_polls_out() -> bool {
    a_stress_mode_beside_force_deopts_polls_out() || StressMode::ForceDeopts.is_on_in_environment()
}

/// A chain of compiled sends three deep -- `run:`, `first:with:`,
/// `second:with:`, `third:with:` -- whose innermost body sends a message
/// nothing understands,
/// unhandled: the exit at that send materializes every compiled frame, so
/// the stack the unhandled exception ends the run on reads as the
/// interpreter's.
const THREE_DEEP: &str = indoc! {"
    class Subject = Object new () (
      class Chain = () (
        public first: value with: chain = (
          ^(chain second: value + 1 with: chain) + 1
        )
        public second: value with: chain = (
          ^(chain third: value + 1 with: chain) + 1
        )
        public third: value with: chain = (
          |
            index ::= 0.
          |
          [index < value] whileTrue: [index:: index + 1].
          index > 100 ifTrue: [^nil frobnicate].
          ^index
        )
        public run: chain = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 200] whileTrue: [
            sum:: sum + (chain first: index with: chain).
            index:: index + 1.
          ].
          ^sum.
        )
      )
      public run = (
        |
          chain = Chain new.
        |
        ^chain run: chain.
      )
    ) : ()
"};

/// The stack `THREE_DEEP`'s unhandled exception ended the run on, with the
/// JIT on (under its stress setting, so that every body is compiled at its
/// first entry) or off.
fn three_deep_stack(lowering: Lowering, jit: bool) -> (Vec<String>, Vec<String>, JitStatistics) {
    let (mut interpreter, class) = load_with(THREE_DEEP, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    let before = interpreter.jit_statistics();
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    match interpreter.send(&instance, Symbol::intern("run"), &[]) {
        Err(HostSignal::Error(error)) => {
            assert!(error.message.contains("frobnicate"), "{}", error.message);
        }
        _ => panic!("run: expected the unhandled error"),
    }
    let done = since(interpreter.jit_statistics(), before);
    let in_code = interpreter.compiled_frames_of_the_stack_trace();
    (interpreter.stack_trace(), in_code, done)
}

ns_runtime::for_each_lowering! {
    // spec: vm.machine.observers-after-exit
    // spec: vm.machine.return-address-slot
    fn the_trace_of_an_unhandled_error_names_every_compiled_frame(lowering) {
        // The stress mode `SUSPEND_FRAMES` suspends the frames below a
        // safepoint into their frame objects, which the trace
        // (`Interpreter::stack_trace`, the activations on the stack) does
        // not walk, with the JIT off as on.
        if StressMode::SuspendFrames.is_on_in_environment() {
            return;
        }
        let (compiled, in_code, statistics) = three_deep_stack(lowering, true);
        let (interpreted, ..) = three_deep_stack(lowering, false);
        assert_eq!(compiled, interpreted);
        assert!(
            compiled.iter().any(|frame| frame.starts_with("third:with:")),
            "the innermost body's frame: {compiled:?}"
        );
        assert!(
            compiled.iter().any(|frame| frame.starts_with("run:")),
            "the entry's frame: {compiled:?}"
        );
        // A stress mode's exits make some of them the interpreter's before.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let in_code: Vec<&str> = methods_of(&in_code);
            for selector in ["third:with:", "second:with:", "first:with:", "run:"] {
                assert!(in_code.contains(&selector), "{selector} waits in machine code: {in_code:?}");
            }
            // The termination is called by machine code too, and makes the frames
            // whose blocks it runs the interpreter's.
            assert!(statistics.operations_unwound >= 1, "{statistics:?}");
            assert!(statistics.frames_peeled >= 1, "{statistics:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// `step:`'s send of a message the setter of its class's slot
    /// `doesNotUnderstand` answers, which machine code leaves to the
    /// interpreter, leaves machine code inside the callee at every call:
    /// `loop:`'s frame stands, and once `step:` returns, `loop:` goes on in
    /// its machine code, so that its loop runs there rather than in the
    /// interpreter.
    // spec: vm.machine.exited-frame-returns-through-loop
    fn a_returned_to_frame_resumes_in_machine_code(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              class Stepper = (
                | public doesNotUnderstand ::= nil. |
              ) (
                public step: value = (
                  self nothing.
                  ^value printString size
                )
                public loop: stepper = (
                  |
                    sum ::= 0.
                    index ::= 0.
                  |
                  [index < 1000] whileTrue: [
                    sum:: sum + (stepper step: index).
                    index:: index + 1.
                  ].
                  ^sum.
                )
              )
              public run = (
                |
                  stepper = Stepper new.
                |
                ^stepper loop: stepper.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        // A copy of `loop:` inlines `step:`.
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 2890);
        let done = since(interpreter.jit_statistics(), before);
        // A stress mode whose polls leave at every back edge sends `loop:`'s
        // loop on in the interpreter after its first exit.
        if lowering == Lowering::Optimized && !a_stress_mode_polls_out() {
            assert!(
                done.resumed_entries + done.returns_into_standing >= 900,
                "`loop:` went on in machine code after each call: {done:?}"
            );
            assert!(
                done.machine_back_edges >= 900,
                "its loop closes in machine code: {}",
                done.machine_back_edges
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The default trigger, without the stress setting: `add:` has run
    /// once, interpreted, when `sumWith:count:`'s machine code first sends
    /// it, so the miss leaf counts its second entry, compiles it and
    /// installs it from inside the entry, and the send calls it; every
    /// later send of the loop calls it through the cell the miss rewrote,
    /// and the interpreter enters no other body but at its two pushes.
    // spec: vm.machine.install-appends
    fn a_callee_the_miss_compiles_is_entered_at_its_next_call(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              class Adder = () (
                public add: value = (
                  |
                    index ::= 0.
                  |
                  [index < 1] whileTrue: [index:: index + 1].
                  ^value + index
                )
                public sumWith: adder count: count = (
                  |
                    sum ::= 0.
                    index ::= 0.
                  |
                  [index < count] whileTrue: [
                    sum:: sum + (adder add: index).
                    index:: index + 1.
                  ].
                  ^sum.
                )
              )
              public run: count = (
                |
                  adder = Adder new.
                |
                ^adder sumWith: adder count: count.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_counting(true);
        let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let run_with = |interpreter: &mut Interpreter, count: i64| {
            let count = interpreter.enter(|mutator| {
                mutator.stash(ns_runtime::Value::small_integer(count))
            });
            let answer = expect_ok(
                interpreter.send(&instance, Symbol::intern("run:"), &[count]),
                "run:",
            );
            interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
                ValueKind::SmallInteger(integer) => integer,
                _ => panic!("run: expected a small integer"),
            })
        };
        assert_eq!(run_with(&mut interpreter, 1), 1);
        let before = interpreter.jit_statistics();
        assert_eq!(run_with(&mut interpreter, 10_000), 50_005_000);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.compiled_bodies >= 2, "`sumWith:count:`, then `add:` by the miss");
            // `Adder`'s accessor answers the class in its stub; `new`, the
            // factory's first send from machine code, has the miss count its
            // body's first entry and refuse the call, so that the
            // interpreter runs it above `run:`; the misses of
            // `sumWith:count:` and `add:` compile them.
            assert_eq!(
                done.miss_leaf_calls, 3,
                "the three sends that found no machine entry"
            );
            assert!(done.compiled_calls >= 9_000, "{}", done.compiled_calls);
            assert_eq!(done.interpreted_calls, 1, "`new`");
            assert_eq!(done.exits, 0, "`run:` stands below it");
            assert_eq!(
                done.machine_entries, 1,
                "`run:`, compiled at the host's push, is entered there; the others only through \
                 compiled calls"
            );
        }
        // The factory's second send from machine code: its miss counts the
        // body's second entry, which no interpreter's push counted, and
        // compiles it, so that nothing leaves machine code.
        let before = interpreter.jit_statistics();
        assert_eq!(run_with(&mut interpreter, 10), 55);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(done.send_exits, 0, "the factory is compiled and called");
            assert_eq!(done.exits, 0, "nothing left machine code");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A callee whose send of a message the setter of its class's slot
    /// `doesNotUnderstand` answers, which machine code leaves to the
    /// interpreter, leaves its machine code on every call: the interpreted loop of the first
    /// run calls it once it is compiled (`jit::called`), the exit
    /// materializes it and the interpreter runs the rest of it. Once it
    /// has spent its exit budget the JIT abandons it, and the loop's call
    /// of it in the loop's own machine code, compiled at its second entry
    /// and refused since, leaves at that send on every run and spends the
    /// loop's budget, so that the program goes on interpreted rather than
    /// paying an exit and an entry per turn -- but for a revival of
    /// `step:` now and then, each waiting twice as many interpreted entries
    /// as the one before.
    fn a_body_that_keeps_leaving_is_abandoned(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              | public doesNotUnderstand ::= nil. |
            ) (
              twice: value = (
                ^value + value
              )
              step: value = (
                |
                  doubled = self twice: value.
                |
                ^doubled + ((self one == self) ifTrue: [1] ifFalse: [0]).
              )
              public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                [index < 1000] whileTrue: [
                  sum:: sum + (self step: index).
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), 1_000_000);
        for _ in 0..80 {
            assert_eq!(run(&mut interpreter, &class), 1_000_000);
        }
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.resumed_entries < 200,
                "resumed only until the budgets are spent: {}",
                done.resumed_entries
            );
            // `step:`, then `run`; and `step:` again after each revival
            // its interpreted entries earn it, at 4,096 of them and then
            // twice as many each time: at most five in 81,000.
            assert!(done.abandoned_bodies >= 2, "`step:`, then `run`");
            assert!(done.revived_bodies <= 5, "revived {} times", done.revived_bodies);
            assert!(
                done.abandoned_bodies <= done.revived_bodies + 2,
                "abandoned again only after a revival: {done:?}"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A setter's call stores in the setter stub, which writes the field
    /// through the inline barrier and answers the receiver, so that the
    /// next message sent to the setter's answer goes to it.
    // spec: vm.machine.stub-acts-as-interpreter
    fn a_setter_runs_in_the_setter_stub(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              |
                box = Box new.
              |
            ) (
              class Box = (
                |
                  public contents ::= 0.
                |
              ) ()
              public run = (
                |
                  index ::= 0.
                |
                [index < 100] whileTrue: [
                  (box contents: box contents + index) contents: box contents + 1.
                  index:: index + 1.
                ].
                ^box contents.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_counting(true);
        assert_eq!(run(&mut interpreter, &class), 5050);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 5050);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(done.leaf_calls, 0, "both setters of every turn store in their stub");
            assert_eq!(done.send_exits, 0, "no setter's call is refused");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// `Array>>at:` and `at:put:`, methods whose fast path is a leaf-safe
    /// mirror row with a stub of its own, run in that stub without
    /// deciding the send again; an index out of range, the eleventh
    /// turn's, goes on to the row's leaf, which declines, and the
    /// interpreter, running the send, raises the error it raises with the
    /// JIT off.
    fn a_mirror_method_runs_in_its_stub(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              |
                elements = Array new: 10.
              |
            ) (
              public run = (
                |
                  index ::= 1.
                  sum ::= 0.
                |
                [index <= 10] whileTrue: [
                  elements at: index put: index.
                  sum:: sum + (elements at: index).
                  index:: index + 1.
                ].
                ^sum.
              )
              public overrun = (
                |
                  index ::= 1.
                  sum ::= 0.
                |
                [index <= 11] whileTrue: [
                  sum:: sum + (elements at: index).
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_counting(true);
        assert_eq!(run(&mut interpreter, &class), 55);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 55);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(done.leaf_calls, 0, "both sends of every turn run in their stubs");
            assert_eq!(done.send_exits, 0, "no call is refused");
        }
        let overrun = |interpreter: &mut Interpreter| {
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            match interpreter.send(&instance, Symbol::intern("overrun"), &[]) {
                Err(HostSignal::Error(error)) => error.message,
                _ => panic!("overrun: expected the index error"),
            }
        };
        let first = overrun(&mut interpreter);
        let before = interpreter.jit_statistics();
        let compiled = overrun(&mut interpreter);
        let done = since(interpreter.jit_statistics(), before);
        assert_eq!(compiled, first);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.machine_entries >= 1, "`overrun`, which loops, is entered");
            // The bodies that raise the index error, compiled by the first
            // overrun, are entered at their pushes and leave at sends of
            // their own.
            assert!(
                done.send_exits >= 1,
                "the eleventh `at:` declines and its call is refused"
            );
        }
        let (mut interpreted, interpreted_class) = load_with(source, lowering);
        interpreted.set_jit_enabled(false);
        let instance = expect_ok(interpreted.instantiate(&interpreted_class, &[]), "instantiate");
        match interpreted.send(&instance, Symbol::intern("overrun"), &[]) {
            Err(HostSignal::Error(error)) => assert_eq!(error.message, compiled),
            _ => panic!("overrun: expected the index error"),
        }
    }
}

/// Implicit-receiver sends at lexical depths 0 to 3 -- `self` included --
/// a private one and an explicit `outer` one, each callee's body taking
/// its argument, so that it has no fast path and a compiled call enters
/// its machine code; a second `Middle` makes the depth-1 sites see
/// another enclosing object.
const LEXICAL_DEPTHS: &str = indoc! {"
    class Subject = Object new () (
      class Outer = () (
        class Middle offset: offset = (
          |
            middleOffset = offset.
          |
        ) (
          class Inner = () (
            atOwn: value = (
              ^value + 1
            )
            private secret: value = (
              ^value + 1000000
            )
            public sumOver: count = (
              |
                total ::= 0.
                index ::= 0.
              |
              [index < count] whileTrue: [
                total:: total + (atOwn: index) + (self atOwn: index)
                    + (atMiddle: index) + (outer Middle atMiddle: index)
                    + (atOuter: index) + (atModule: index) + (secret: index).
                index:: index + 1.
              ].
              ^total.
            )
          )
          atMiddle: value = (
            ^value + middleOffset
          )
          public inner = (
            ^Inner new
          )
        )
        atOuter: value = (
          ^value + 100
        )
        public middle: offset = (
          ^Middle offset: offset
        )
      )
      atModule: value = (
        ^value + 1000
      )
      public run = (
        |
          container = Outer new.
        |
        ^((container middle: 10) inner sumOver: 1000)
            + ((container middle: 20) inner sumOver: 1000)
      )
    ) : ()
"};

/// `source`'s `run` with the JIT on, every body compiled at its first
/// entry and the compiled calls counted, or with the JIT off; and what
/// the JIT did meanwhile.
fn run_compiled(source: &str, lowering: Lowering, jit: bool) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_with(source, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_jit_counting(jit);
    let before = interpreter.jit_statistics();
    let answer = run(&mut interpreter, &class);
    (answer, since(interpreter.jit_statistics(), before))
}

ns_runtime::for_each_lowering! {
    /// Every lexical send of `sumOver:`'s loop calls its callee through
    /// its site's cell once the miss leaf has decided its first send --
    /// seven sends an iteration, two thousand iterations -- and the sum is
    /// the interpreter's.
    // spec: vm.dispatch.unguarded-sends-receiver-independent
    // spec: vm.machine.call-writes-receiver-and-class
    fn a_lexical_send_in_machine_code_matches_the_interpreter_at_every_depth(lowering) {
        let (compiled, statistics) = run_compiled(LEXICAL_DEPTHS, lowering, true);
        let (interpreted, _) = run_compiled(LEXICAL_DEPTHS, lowering, false);
        assert_eq!(interpreted, 2_009_257_000);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                statistics.compiled_calls >= 13_000,
                "the lexical sends call through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// A mixin applied twice in one chain, whose method's `super` send starts
/// at the Middle level from the upper application and at Base from the
/// lower one, and whose `outer` send reaches the module from both.
const SUPER_AT_TWO_LEVELS: &str = indoc! {"
    class Subject = Object new () (
      class Base = Object new () (
        public step: value = (
          ^value + 1
        )
      )
      class Marker = Object new () (
        public step: value = (
          ^(super step: value) * 2 + (bonus: value)
        )
      )
      class Middle = Object new () (
        public step: value = (
          ^(super step: value) + 1000
        )
      )
      class Twice = Base new <: Marker <: Middle <: Marker () ()
      bonus: value = (
        ^value + 3
      )
      sumWith: twice = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + (twice step: index).
          index:: index + 1.
        ].
        ^sum
      )
      public run = (
        ^self sumWith: Twice new
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `Marker`'s `bonus:` send calls its callee through its cell at both
    /// of its levels, and `Middle`'s `super step:` through its own; the
    /// `super` site of `Marker`, which sees two superclasses, is
    /// polymorphic and decided by the miss leaf at every send. The sum is
    /// the interpreter's.
    // spec: vm.machine.call-writes-receiver-and-class
    fn a_super_send_in_machine_code_matches_the_interpreter_at_both_levels(lowering) {
        let (compiled, statistics) = run_compiled(SUPER_AT_TWO_LEVELS, lowering, true);
        let (interpreted, _) = run_compiled(SUPER_AT_TWO_LEVELS, lowering, false);
        assert_eq!(interpreted, 5_509_500);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                statistics.compiled_calls >= 3_900,
                "`twice step:`, `Middle`'s `super` send and `Marker`'s `bonus:` call through \
                 their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// Three compiled frames deep, `third:` allocates in a loop: under the
/// stress mode `COLLECT_NURSERY` its back edge polls a held request, exits, the
/// exit materializes `second:`, `first:` and `third:` above `run:`, and
/// the scavenge -- its remembered set and cells verified first -- traces
/// them; each frame goes on, and the sum is the interpreter's.
#[cfg(debug_assertions)]
const COLLECTED_DEEP: &str = indoc! {"
    class Subject = Object new () (
      class Chain = () (
        public first: value with: chain = (
          ^(chain second: value with: chain) + 1
        )
        public second: value with: chain = (
          ^(chain third: value with: chain) + 1
        )
        public third: value with: chain = (
          |
            index ::= 0.
            sum ::= 0.
            pair
          |
          [index < 20] whileTrue: [
            pair:: {index. value}.
            sum:: sum + (pair at: 1) + (pair at: 2).
            index:: index + 1.
          ].
          ^sum
        )
        public run: chain = (
          |
            sum ::= 0.
            index ::= 0.
          |
          [index < 30] whileTrue: [
            sum:: sum + (chain first: index with: chain).
            index:: index + 1.
          ].
          ^sum.
        )
      )
      public run = (
        |
          chain = Chain new.
        |
        ^chain run: chain.
      )
    ) : ()
"};

/// `COLLECTED_DEEP` under the stress mode `COLLECT_NURSERY`, with the JIT on
/// (its stress setting) or off, and its frames left standing at a scavenge or,
/// as `exits` says, materialized: the answer and what the JIT did.
#[cfg(debug_assertions)]
fn collected_deep(lowering: Lowering, jit: bool, exits: bool) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_with(COLLECTED_DEEP, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_stress(StressMode::CollectNursery, true);
    interpreter.set_every_safepoint_exits(exits);
    let before = interpreter.jit_statistics();
    let answer = run(&mut interpreter, &class);
    interpreter.set_stress(StressMode::CollectNursery, false);
    (answer, since(interpreter.jit_statistics(), before))
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    // spec: vm.machine.observers-after-exit
    // spec: vm.machine.class-words-rewritten
    fn a_scavenge_inside_a_three_deep_compiled_stretch_matches_the_interpreter(lowering) {
        let (compiled, statistics) = collected_deep(lowering, true, true);
        let (interpreted, _) = collected_deep(lowering, false, false);
        let (standing, stood) = collected_deep(lowering, true, false);
        assert_eq!(compiled, interpreted);
        assert_eq!(standing, interpreted);
        if lowering == Lowering::Optimized {
            assert!(statistics.safepoint_exits >= 1, "a back edge took the held request");
            assert!(
                statistics.materialized_frames >= 3,
                "the stretch was three compiled frames deep: {}",
                statistics.materialized_frames
            );
            if !a_stress_mode_is_on() {
                assert!(stood.stands >= 1, "{stood:?}");
                assert_eq!(stood.materialized_frames, 0, "{stood:?}");
            }
        }
    }
}

/// One site, `sendStep:to:`'s, sent receivers of `count` classes in turn
/// from `sumWith:`'s loop, each class's `step:` its argument plus a
/// distinct power of ten, so that a receiver sent the wrong method changes
/// the sum.
fn polymorphic_source(count: usize) -> String {
    let names = ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"];
    let classes: String = names[..count]
        .iter()
        .zip([1, 10, 100, 1000, 10_000, 100_000])
        .map(|(name, offset)| {
            formatdoc! {"
                  class {name} = () (
                    public step: value = (
                      ^value + {offset}
                    )
                  )
            "}
        })
        .collect();
    let keyword = |position: usize| if position == 0 { "sumWith" } else { "with" };
    let parameters: Vec<String> = names[..count]
        .iter()
        .enumerate()
        .map(|(position, name)| format!("{}: {}", keyword(position), name.to_lowercase()))
        .collect();
    let sends: Vec<String> = names[..count]
        .iter()
        .map(|name| format!("(sendStep: {} to: index)", name.to_lowercase()))
        .collect();
    let arguments: Vec<String> = names[..count]
        .iter()
        .enumerate()
        .map(|(position, name)| format!("{}: {name} new", keyword(position)))
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {classes}  sendStep: receiver to: value = (
            ^receiver step: value
          )
          {parameters} = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 1000] whileTrue: [
              sum:: sum + {sends}.
              index:: index + 1.
            ].
            ^sum.
          )
          public run = (
            ^{arguments}
          )
        ) : ()
        ",
        parameters = parameters.join(" "),
        sends = sends.join(" + "),
        arguments = arguments.join(" "),
    }
}

/// `source`'s `run` twice with the JIT on, every body compiled at its
/// first entry and the compiled calls counted, or with the JIT off: the
/// answers, and what the JIT did in each run.
fn run_twice_compiled(
    source: &str,
    lowering: Lowering,
    jit: bool,
) -> ([i64; 2], [JitStatistics; 2]) {
    let (mut interpreter, class) = load_with(source, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_jit_counting(jit);
    let before = interpreter.jit_statistics();
    let first = run(&mut interpreter, &class);
    let middle = interpreter.jit_statistics();
    let second = run(&mut interpreter, &class);
    let after = interpreter.jit_statistics();
    (
        [first, second],
        [since(middle, before), since(after, middle)],
    )
}

/// `polymorphic_source(count)` compiled and interpreted: the answers are
/// the interpreter's; in the first run the polymorphic site meets the
/// miss leaf once per receiver class, beside `run`'s first send, which
/// leaves machine code, and the first send of each of `sumWith:`'s
/// `count` sites; and in the second, which sends each class a thousand
/// times more, not at all -- every send hits in machine code -- while
/// `sumWith:` calls `sendStep:to:`'s machine code at every send.
fn assert_hits_in_machine_code(count: usize, lowering: Lowering) {
    let source = polymorphic_source(count);
    let (compiled, statistics) = run_twice_compiled(&source, lowering, true);
    let (interpreted, _) = run_twice_compiled(&source, lowering, false);
    let offsets: i64 = [1, 10, 100, 1000, 10_000, 100_000][..count].iter().sum();
    let classes = i64::try_from(count).expect("a few classes");
    let expected = classes * 499_500 + 1000 * offsets;
    assert_eq!(interpreted, [expected, expected]);
    assert_eq!(compiled, interpreted);
    if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
        let [first, second] = statistics;
        let classes = classes.unsigned_abs();
        assert_eq!(
            first.miss_leaf_calls,
            classes + 1 + classes,
            "the polymorphic site met the miss leaf once per class"
        );
        assert_eq!(
            second.miss_leaf_calls, 0,
            "every send of the second run hit in machine code"
        );
        assert!(
            second.compiled_calls >= 1000 * classes,
            "`sumWith:` calls `sendStep:to:` through its cells: {}",
            second.compiled_calls
        );
    }
}

ns_runtime::for_each_lowering! {
    /// Four receiver classes at one site: its block of four cells, which
    /// the polymorphic stub scans.
    fn a_polymorphic_site_hits_in_machine_code(lowering) {
        assert_hits_in_machine_code(4, lowering);
    }
}

ns_runtime::for_each_lowering! {
    /// Six receiver classes at one site, which has gone megamorphic: the
    /// global cache's mirror, which the megamorphic stub probes.
    fn a_megamorphic_site_hits_in_machine_code(lowering) {
        assert_hits_in_machine_code(6, lowering);
    }
}

ns_runtime::for_each_lowering! {
    /// The entry block is kept from one entry to the next, its global
    /// cache's mask among its words: after the cache is resized between
    /// two runs, the megamorphic stub probes the new one -- the answers
    /// are the interpreter's, and once the resized cache is filled a run
    /// meets the miss leaf nowhere, which a stale mask probing the wrong
    /// group would not.
    // spec: vm.machine.entry-block-current
    fn the_entry_block_follows_a_resized_global_cache(lowering) {
        let source = polymorphic_source(6);
        let (mut interpreter, class) = load_with(&source, lowering);
        interpreter.set_stress(StressMode::CompileEarly, true);
        interpreter.set_jit_counting(true);
        let offsets: i64 = [1, 10, 100, 1000, 10_000, 100_000].iter().sum();
        let expected = 6 * 499_500 + 1000 * offsets;
        assert_eq!(run(&mut interpreter, &class), expected);
        interpreter.set_global_cache_size(4096);
        let before = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), expected, "filling the resized cache");
        let middle = interpreter.jit_statistics();
        assert_eq!(run(&mut interpreter, &class), expected, "hitting in it");
        let filled = since(middle, before);
        let hitting = since(interpreter.jit_statistics(), middle);
        assert!(filled.machine_entries >= 1, "machine code ran after the resize");
        assert!(hitting.machine_entries >= 1, "machine code ran after the resize");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(
                hitting.miss_leaf_calls, 0,
                "every send hit in machine code, the megamorphic one in the resized cache"
            );
        }
    }
}

/// A mixin applied over six superclasses, whose one compiled `step:`
/// makes a `super` send to six S, a private lexical send under six N and
/// a public lexical one to receivers of six classes: three megamorphic
/// sites, keyed by S's application, by N's, and by the receiver's with
/// N's in the rule.
const MARKED_SIX: &str = indoc! {"
    class Subject = Object new () (
      class First = () (
        public step: value = (
          ^value + 1
        )
      )
      class Second = () (
        public step: value = (
          ^value + 10
        )
      )
      class Third = () (
        public step: value = (
          ^value + 100
        )
      )
      class Fourth = () (
        public step: value = (
          ^value + 1000
        )
      )
      class Fifth = () (
        public step: value = (
          ^value + 10000
        )
      )
      class Sixth = () (
        public step: value = (
          ^value + 100000
        )
      )
      class Marker = () (
        private secret: value = (
          ^value * 2
        )
        public bump: value = (
          ^value + 7
        )
        public step: value = (
          ^(super step: value) + (secret: value) + (bump: value)
        )
      )
      class MarkedFirst = First new <: Marker () ()
      class MarkedSecond = Second new <: Marker () ()
      class MarkedThird = Third new <: Marker () ()
      class MarkedFourth = Fourth new <: Marker () ()
      class MarkedFifth = Fifth new <: Marker () ()
      class MarkedSixth = Sixth new <: Marker () ()
      sumWith: first with: second with: third with: fourth with: fifth with: sixth = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + (first step: index) + (second step: index) + (third step: index)
              + (fourth step: index) + (fifth step: index) + (sixth step: index).
          index:: index + 1.
        ].
        ^sum.
      )
      public run = (
        ^sumWith: MarkedFirst new with: MarkedSecond new with: MarkedThird new
            with: MarkedFourth new with: MarkedFifth new with: MarkedSixth new
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `Marker`'s `super`, private and public lexical sites, each
    /// megamorphic, hit in machine code: the megamorphic stub finds S's
    /// and N's dispatch ids from their application words, and the second
    /// run meets the miss leaf nowhere.
    // spec: vm.dispatch.unguarded-sends-receiver-independent
    fn a_megamorphic_super_or_lexical_site_hits_in_machine_code(lowering) {
        let (compiled, statistics) = run_twice_compiled(MARKED_SIX, lowering, true);
        let (interpreted, _) = run_twice_compiled(MARKED_SIX, lowering, false);
        // Per index 4 index + 7 plus its class's offset, for six classes.
        let expected = 6 * (4 * 499_500 + 7000) + 111_111_000;
        assert_eq!(interpreted, [expected, expected]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let [_, second] = statistics;
            assert_eq!(
                second.miss_leaf_calls, 0,
                "every send of the second run hit in machine code"
            );
            assert!(
                second.compiled_calls >= 6000,
                "`sumWith:with:with:with:with:with:` calls `step:` through its cells: {}",
                second.compiled_calls
            );
        }
    }
}

/// `run` sent three times to one instance of `source`'s `Subject`, with the
/// JIT on -- every body compiled at its first entry, the compiled calls
/// counted -- or off: the answers, and what the JIT did in the third run,
/// once every site the program reaches was filled by the two before. The
/// instance is made once, so that no factory's exit falls into the runs.
fn run_thrice_on_one_instance(
    source: &str,
    lowering: Lowering,
    jit: bool,
) -> ([i64; 3], JitStatistics) {
    run_thrice_configured(source, lowering, jit, |_| {})
}

/// `run_thrice_on_one_instance`, the interpreter set up by `configure`
/// once the module is loaded.
fn run_thrice_configured(
    source: &str,
    lowering: Lowering,
    jit: bool,
    configure: impl FnOnce(&mut Interpreter),
) -> ([i64; 3], JitStatistics) {
    let (mut interpreter, class) = load_with(source, lowering);
    configure(&mut interpreter);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_jit_counting(jit);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let mut answers = [0; 3];
    let mut before = interpreter.jit_statistics();
    for answer in &mut answers {
        before = interpreter.jit_statistics();
        let result = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        *answer = interpreter.enter(|mutator| match mutator.fetch(&result).kind() {
            ValueKind::SmallInteger(integer) => integer,
            _ => panic!("run: expected a small integer"),
        });
    }
    (answers, since(interpreter.jit_statistics(), before))
}

/// A getter sent a thousand times from a compiled loop, and a quick
/// method of the kernel's -- `yourself`, answering the receiver -- beside
/// it: its cell names the getter stub, which loads the field.
const GETTERS: &str = indoc! {"
    class Subject = Object new (
      | holder = Holder new. |
    ) (
      class Holder = Object new (
        | public count ::= 3. |
      ) ()
      sumOver: aHolder = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + aHolder yourself count.
          index:: index + 1.
        ].
        ^sum.
      )
      public run = (
        ^sumOver: holder
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A public getter runs in its stub: the third run's thousand sends of
    /// `count` and `yourself` leave machine code for nothing and call no
    /// leaf, and the sum is the interpreter's.
    // spec: vm.machine.stub-acts-as-interpreter
    fn a_getter_runs_in_its_stub(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(GETTERS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(GETTERS, lowering, false);
        assert_eq!(interpreted, [3000, 3000, 3000]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.act_leaf_calls, 0, "the getter and `yourself` called no leaf");
            assert_eq!(statistics.miss_leaf_calls, 0);
            assert!(
                statistics.compiled_calls >= 2000,
                "`sumOver:` calls through its cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// `Array>>do:` over a thousand elements, filled by `at:put:` first: the
/// size is `do:`'s `SendMirror` of a leaf-safe row, each element `at:`, a
/// kernel method forwarding to one, and each `value:` a compiled method
/// whose getter and setter run in their stubs.
const ROWS: &str = indoc! {"
    class Subject = Object new (
      | elements = Array new: 1000. summer = Summer new. |
    ) (
      class Summer = Object new (
        | public total ::= 0. |
      ) (
        public value: element = (
          self total: self total + element.
        )
      )
      fill: array summing: aSummer = (
        |
          index ::= 1.
        |
        [index <= 1000] whileTrue: [
          array at: index put: index.
          index:: index + 1.
        ].
        aSummer total: 0.
        array do: aSummer.
        ^aSummer total.
      )
      public run = (
        ^fill: elements summing: summer
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A leaf-safe row runs without an exit: in the third run `do:`,
    /// `at:`, `at:put:`, `value:` and the accessors all stay in machine
    /// code, and the sum is the interpreter's.
    fn a_leaf_row_runs_without_an_exit(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(ROWS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(ROWS, lowering, false);
        assert_eq!(interpreted, [500_500, 500_500, 500_500]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.miss_leaf_calls, 0);
            assert!(
                statistics.act_leaf_calls <= 1,
                "`at:`, `at:put:` and the setter ran in their stubs, and only `do:`'s one \
                 `size` in its row's leaf: {}",
                statistics.act_leaf_calls
            );
        }
    }
}

/// `Float`'s `* + - / <` sent five thousand times from a compiled loop,
/// every operand and result a `SmallFloat64`: each cell names its row's
/// stub, which computes the operation in machine code.
const FLOAT_ARITHMETIC: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          value ::= 1.5.
          count ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          value:: value * 1.25 + 0.5 - 0.25 / 1.125.
          value < 100.0 ifTrue: [count:: count + 1] ifFalse: [value:: value / 1000.0].
          index:: index + 1.
        ].
        ^count.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `Float`'s arithmetic and orderings run in their rows' stubs: the
    /// third run's sends leave machine code for nothing and call no leaf,
    /// and the count is the interpreter's.
    // spec: vm.machine.float-rows-as-leaf
    fn float_arithmetic_calls_no_leaf(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(FLOAT_ARITHMETIC, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(FLOAT_ARITHMETIC, lowering, false);
        assert!(interpreted[0] > 0 && interpreted[0] < 1000, "{interpreted:?}");
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.miss_leaf_calls, 0);
            assert_eq!(
                statistics.act_leaf_calls, 0,
                "every float operation ran in its row's stub"
            );
        }
    }
}

/// `Float`'s unary and rounding operations sent from a compiled loop,
/// every operand and result a `SmallFloat64` or a `SmallInteger`: each
/// cell names its row's stub.
const FLOAT_UNARY_OPERATIONS: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          value ::= 0.75.
          scaled ::= 0.0.
          count ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          value:: (value + 1.5) sqrt negated abs.
          value isNaN ifFalse: [count:: count + 1].
          value isFinite ifTrue: [count:: count + 1].
          value isInfinite ifFalse: [count:: count + 1].
          scaled:: value * 10.0.
          count:: count + scaled floor asInteger + scaled ceiling asInteger.
          count:: count + scaled rounded asInteger + scaled truncated asInteger.
          index:: index + 1.
        ].
        ^count.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `Float`'s `sqrt negated abs isNaN isFinite isInfinite floor
    /// ceiling rounded truncated asInteger` run in their rows' stubs: the
    /// third run's sends leave machine code for nothing and call no leaf,
    /// and the count is the interpreter's.
    fn float_unary_operations_call_no_leaf(lowering) {
        let (compiled, statistics) =
            run_thrice_on_one_instance(FLOAT_UNARY_OPERATIONS, lowering, true);
        let (interpreted, _) =
            run_thrice_on_one_instance(FLOAT_UNARY_OPERATIONS, lowering, false);
        assert!(interpreted[0] > 3000, "{interpreted:?}");
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.miss_leaf_calls, 0);
            assert_eq!(
                statistics.act_leaf_calls, 0,
                "every float operation ran in its row's stub"
            );
        }
    }
}

/// A `SmallInteger` receiver's `+ - * / < > <= >= =` with a `Float`
/// argument, and its `asFloat`, sent from a compiled loop: each cell
/// names its row's stub.
const MIXED_ARITHMETIC: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.0.
          count ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + (index + 0.5) + (index - 0.25) + (index * 1.5).
          sum:: sum + (index / 4.0) + index asFloat.
          (index < 500.5) ifTrue: [count:: count + 1].
          (index > 500.5) ifTrue: [count:: count + 1].
          (index <= 500.0) ifTrue: [count:: count + 1].
          (index >= 500.0) ifTrue: [count:: count + 1].
          (index = 500.0) ifTrue: [count:: count + 1].
          index:: index + 1.
        ].
        ^count + sum asInteger.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A `SmallInteger`'s arithmetic, orderings and `=` with a `Float`,
    /// and its `asFloat`, run in their rows' stubs: the third run's sends
    /// leave machine code for nothing and call no leaf, and the answer is
    /// the interpreter's.
    // spec: vm.machine.float-rows-as-leaf
    fn mixed_arithmetic_calls_no_leaf(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(MIXED_ARITHMETIC, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(MIXED_ARITHMETIC, lowering, false);
        assert!(interpreted[0] > 2001, "{interpreted:?}");
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.miss_leaf_calls, 0);
            assert_eq!(
                statistics.act_leaf_calls, 0,
                "every mixed operation ran in its row's stub"
            );
        }
    }
}

/// How many boxed `Float`s `FLOAT_BOXES`' loop makes per run.
#[cfg(debug_assertions)]
const FLOAT_BOX_COUNT: u64 = 2000;

/// A loop whose every sum is a `Float` outside the `SmallFloat64` range,
/// boxed in eden, and one `asInteger`, of a `SmallInteger`'s value, at
/// its end.
#[cfg(debug_assertions)]
const FLOAT_BOXES: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          value ::= 1.0e300.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          value:: value + 1.0e290.
          index:: index + 1.
        ].
        ^(value / 1.0e290) asInteger.
      )
    ) : ()
"};

/// A `Float` boxed by a row's stub with eden past its scavenge threshold
/// declines to the row's leaf, which allocates where the interpreter does
/// and asks for the scavenge: with a threshold of a few hundred floats,
/// the answers are the interpreter's, some sums boxed inline and some by
/// the leaf. Debug builds only, where a test sets the scavenge
/// threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.allocation-as-interpreter
#[test]
fn a_float_boxed_with_eden_full_is_the_leaf_s() {
    let small_eden = |interpreter: &mut Interpreter| interpreter.set_scavenge_threshold(4096);
    let (compiled, statistics) =
        run_thrice_configured(FLOAT_BOXES, Lowering::Optimized, true, small_eden);
    let (interpreted, _) =
        run_thrice_configured(FLOAT_BOXES, Lowering::Optimized, false, small_eden);
    assert_eq!(compiled, interpreted);
    assert!(interpreted[0] > 10_000_000_000, "{interpreted:?}");
    if !a_stress_mode_is_on() {
        // Every leaf call is a box that found eden full.
        assert!(
            statistics.act_leaf_calls > 1,
            "some boxes found eden full: {}",
            statistics.act_leaf_calls
        );
        assert!(
            statistics.act_leaf_calls < FLOAT_BOX_COUNT / 2,
            "most boxes were made inline: {}",
            statistics.act_leaf_calls
        );
    }
}

/// How many Arrays `ARRAYS_ALLOCATED`' loop makes per run.
#[cfg(debug_assertions)]
const ARRAYS_ALLOCATED_COUNT: u64 = 2000;

/// A loop that makes an `Array` of three `nil`s at every turn, stores the
/// turn into it, and sums what it reads back.
#[cfg(debug_assertions)]
const ARRAYS_ALLOCATED: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          array ::= nil.
        |
        [index < 2000] whileTrue: [
          array:: Array new: 3.
          array at: 2 put: index.
          (array at: 1) == nil ifTrue: [sum:: sum + (array at: 2) + array size].
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// An `Array new:` allocated by the row's stub with eden past its
/// scavenge threshold declines to the row's leaf, which allocates where
/// the interpreter does and asks for the scavenge: with a threshold of a
/// few dozen Arrays, the answers are the interpreter's, some Arrays made
/// inline and some by the leaf. Debug builds only, where a test sets the
/// scavenge threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.allocation-as-interpreter
#[test]
fn array_new_with_eden_full_is_the_leaf_s() {
    let small_eden = |interpreter: &mut Interpreter| interpreter.set_scavenge_threshold(4096);
    let (compiled, statistics) =
        run_thrice_configured(ARRAYS_ALLOCATED, Lowering::Optimized, true, small_eden);
    let (interpreted, _) =
        run_thrice_configured(ARRAYS_ALLOCATED, Lowering::Optimized, false, small_eden);
    assert_eq!(compiled, interpreted);
    assert_eq!(interpreted[0], 1999 * 2000 / 2 + 3 * 2000);
    if !a_stress_mode_is_on() {
        // Every leaf call is an Array that found eden full.
        assert!(
            statistics.act_leaf_calls > 1,
            "some Arrays found eden full: {}",
            statistics.act_leaf_calls
        );
        assert!(
            statistics.act_leaf_calls < ARRAYS_ALLOCATED_COUNT / 2,
            "most Arrays were made inline: {}",
            statistics.act_leaf_calls
        );
    }
}

/// How many Strings `STRINGS_CONCATENATED`' loop makes per run.
#[cfg(debug_assertions)]
const STRINGS_CONCATENATED_COUNT: u64 = 8000;

/// A loop that concatenates Strings of every pair of widths at every
/// turn -- byte and byte, wide and byte, byte and wide, wide and wide --
/// and sums the sizes and a code point of each.
#[cfg(debug_assertions)]
const STRINGS_CONCATENATED: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          text ::= nil.
        |
        [index < 2000] whileTrue: [
          text:: 'abc' , 'défg'.
          sum:: sum + text size + (text at: 4).
          text:: 'Ω' , 'xy'.
          sum:: sum + text size + (text at: 1).
          text:: 'xy' , 'Ω'.
          sum:: sum + text size + (text at: 3).
          text:: 'Ω' , 'Σ'.
          sum:: sum + text size + (text at: 2).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A `,` concatenated by the row's stub with eden past its scavenge
/// threshold declines to the row's leaf, which allocates where the
/// interpreter does and asks for the scavenge: with a threshold of a few
/// dozen Strings, the answers are the interpreter's, some Strings made
/// inline and some by the leaf. Debug builds only, where a test sets the
/// scavenge threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.allocation-as-interpreter
// spec: vm.machine.row-stub-as-leaf
#[test]
fn string_concatenation_with_eden_full_is_the_leaf_s() {
    let small_eden = |interpreter: &mut Interpreter| interpreter.set_scavenge_threshold(4096);
    let (compiled, statistics) =
        run_thrice_configured(STRINGS_CONCATENATED, Lowering::Optimized, true, small_eden);
    let (interpreted, _) =
        run_thrice_configured(STRINGS_CONCATENATED, Lowering::Optimized, false, small_eden);
    assert_eq!(compiled, interpreted);
    // 7 + $d, 3 + Ω, 3 + Ω and 2 + Σ, two thousand times.
    assert_eq!(
        interpreted[0],
        2000 * (7 + 100 + 3 + 937 + 3 + 937 + 2 + 931)
    );
    if !a_stress_mode_is_on() {
        // Every leaf call is a String that found eden full.
        assert!(
            statistics.act_leaf_calls > 1,
            "some Strings found eden full: {}",
            statistics.act_leaf_calls
        );
        assert!(
            statistics.act_leaf_calls < STRINGS_CONCATENATED_COUNT / 2,
            "most Strings were made inline: {}",
            statistics.act_leaf_calls
        );
    }
}

/// `source`'s `run` sent `runs` times to one instance, the JIT on or
/// off, under the stress mode `OPTIMIZE_EARLY`
/// (`StressMode::OptimizeEarly`), which optimizes every body run
/// twice: the answers, what the JIT did over all the runs, and what it did in
/// the last.
fn run_optimized_early(
    source: &str,
    lowering: Lowering,
    jit: bool,
    runs: usize,
) -> (Vec<i64>, JitStatistics, JitStatistics) {
    run_optimized_early_configured(source, lowering, jit, runs, |_| {})
}

/// `run_optimized_early`, the interpreter set up by `configure` once
/// the module is loaded.
fn run_optimized_early_configured(
    source: &str,
    lowering: Lowering,
    jit: bool,
    runs: usize,
    configure: impl FnOnce(&mut Interpreter),
) -> (Vec<i64>, JitStatistics, JitStatistics) {
    let (mut interpreter, class) = load_with(source, lowering);
    configure(&mut interpreter);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_jit_counting(jit);
    interpreter.set_stress(StressMode::OptimizeEarly, jit);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let mut last = before;
    let mut answers = Vec::new();
    for _ in 0..runs {
        last = interpreter.jit_statistics();
        answers.push(send_unary(&mut interpreter, &subject, "run"));
    }
    let after = interpreter.jit_statistics();
    (answers, since(after, before), since(after, last))
}

/// A body's two points orbiting a centre, as NBody's `advance:` moves
/// them: every operand and result a `Float` -- `+ - * /`, `sqrt`, `<`, a
/// `SmallInteger` receiver's `*` with a `Float` and `Number`'s `/`,
/// `rounded` and `asInteger` -- in one loop.
const FLOAT_ORBIT: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          x ::= 0.5.
          y ::= 1.25.
          velocityX ::= 0.01.
          velocityY ::= -0.02.
          distance ::= 1.0.
          energy ::= 0.0.
          scaled ::= 0.
          count ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          distance:: (x * x + (y * y)) sqrt.
          velocityX:: velocityX - (x * 0.01 / distance).
          velocityY:: velocityY - (y * 0.01 / distance).
          x:: x + (velocityX * 0.01).
          y:: y + (velocityY * 0.01).
          energy:: energy + (velocityX * velocityX + (velocityY * velocityY) * 0.5)
            - (1.0 / distance) + (index * 0.000001) + (index / 1000000.0).
          energy < 0.0 ifTrue: [count:: count + 1].
          scaled:: (energy * 1000.0) rounded asInteger.
          index:: index + 1.
        ].
        ^count + scaled.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Under the stress mode `OPTIMIZE_EARLY` `run` is optimized, its every
    /// float operation a node of its copy: past the optimization the loop sends
    /// nothing through a cell, calls no leaf and never leaves its machine
    /// code, and the answers are the interpreter's.
    fn an_optimized_float_loop_sends_nothing(lowering) {
        let (compiled, statistics, last) =
            run_optimized_early(FLOAT_ORBIT, lowering, true, 6);
        let (interpreted, _, _) = run_optimized_early(FLOAT_ORBIT, lowering, false, 6);
        assert_eq!(compiled, interpreted);
        assert!(interpreted[0] != 0, "{interpreted:?}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
            assert_eq!(last.compiled_calls, 0, "no send reached a cell: {last:?}");
            assert_eq!(last.leaf_calls, 0, "no leaf was called: {last:?}");
            assert_eq!(last.optimized_exits, 0, "nothing trapped: {last:?}");
            assert_eq!(last.send_exits, 0, "{last:?}");
        }
    }
}

/// A loop whose `Float` operations take a `Float` until its 1500th turn,
/// and then a `String` -- which `=` answers `false` for -- and a
/// `LargeInteger` -- which `+` takes in the row's leaf.
const FLOATS_TURNING_INTO_STRINGS: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          value ::= 0.5.
          other ::= 0.25.
          addend ::= 1.0.
          scaled ::= 0.
          count ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          index = 1500 ifTrue: [
            other:: 'a string'.
            addend:: 1000000000000000000000.
          ].
          value:: value * 1.0001 + addend.
          value = other ifFalse: [count:: count + 1].
          scaled:: (value / 1.0e18) truncated asInteger.
          index:: index + 1.
        ].
        ^count + scaled.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A float operation whose operand turns into one it does not take
    /// traps, running its send again in the interpreter, whose leaf
    /// decides: every run answers what the interpreter's does.
    // spec: vm.machine.float-rows-as-leaf
    fn a_float_node_s_trap_deoptimizes_exactly(lowering) {
        let (compiled, statistics, _) =
            run_optimized_early(FLOATS_TURNING_INTO_STRINGS, lowering, true, 3);
        let (interpreted, _, _) =
            run_optimized_early(FLOATS_TURNING_INTO_STRINGS, lowering, false, 3);
        assert_eq!(compiled, interpreted);
        assert!(interpreted[0] > 2000, "{interpreted:?}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(statistics.traps >= 1, "a float operation trapped: {statistics:?}");
        }
    }
}

/// A loop that makes an Array of 10 through `make:` until its 1500th
/// turn, and then asks for one of `turned` -- one past the sizes machine
/// code allocates, or a negative one, whose `ArgumentError` the loop
/// counts with its description's size. The size is computed, never
/// branched on, so that no conditional's trap stands in for the
/// allocation's.
fn array_sizes_turning_into(turned: i64) -> String {
    let step = turned - 10;
    formatdoc! {"
        class Subject = Object new () (
          make: size = (
            ^(Array new: size) size.
          )
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 2000] whileTrue: [
              | size = 10 + (index // 1500 * {step}). |
              sum:: sum + ([make: size] on: Error do: [:error | 1000 + error description size]).
              index:: index + 1.
            ].
            ^sum.
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// An Array allocation whose size turns past the bound machine code
    /// allocates, or negative, after its copy was installed traps,
    /// running `new:` again in the interpreter, whose leaf allocates the
    /// Array or raises the error: every run answers what the
    /// interpreter's does. The size past the bound raises nothing, so
    /// that its trap is the allocation's alone.
    // spec: vm.machine.row-stub-as-leaf
    fn an_array_new_node_s_trap_deoptimizes_exactly(lowering) {
        for (turned, least) in [(300, 1500 * 10 + 500 * 300), (-1, 1500 * 10 + 500 * 1000)] {
            let source = array_sizes_turning_into(turned);
            let (compiled, statistics, _) = run_optimized_early(&source, lowering, true, 3);
            let (interpreted, _, _) = run_optimized_early(&source, lowering, false, 3);
            assert_eq!(compiled, interpreted, "turned into {turned}");
            assert!(interpreted[0] >= least, "turned into {turned}: {interpreted:?}");
            if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                assert!(
                    statistics.traps >= 1,
                    "turned into {turned}, an Array allocation trapped: {statistics:?}"
                );
            }
        }
    }
}

/// A loop whose `make:` makes Arrays of 300 and of 10 by turns, 300 first:
/// its `Array new:` takes a size past the ones machine code allocates
/// inline from its first send on.
const ARRAY_SIZES_PAST_THE_INLINE_ONES: &str = indoc! {"
    class Subject = Object new () (
      make: size = (
        ^(Array new: size) size.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          sum:: sum + (make: 300 - (index \\\\ 2 * 290)).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A site whose `Array new:` took a size past the ones machine code
    /// allocates inline before any copy inlining it was compiled -- the
    /// row stub's fallback records the decline -- is sent `new:` in every
    /// copy: no copy traps there, none is retired, and every run answers
    /// what the interpreter's does.
    // spec: vm.machine.feedback-decides-layout
    // spec: vm.machine.row-stub-as-leaf
    fn a_site_that_declined_the_inline_allocation_takes_no_trap(lowering) {
        let (compiled, statistics, _) =
            run_optimized_early(ARRAY_SIZES_PAST_THE_INLINE_ONES, lowering, true, 3);
        let (interpreted, _, _) =
            run_optimized_early(ARRAY_SIZES_PAST_THE_INLINE_ONES, lowering, false, 3);
        assert_eq!(compiled, interpreted);
        assert_eq!(interpreted[0], 1000 * 300 + 1000 * 10);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
            assert_eq!(
                (statistics.traps, statistics.made_not_entrant),
                (0, 0),
                "no copy trapped at the allocation: {statistics:?}"
            );
        }
    }
}

/// `source`'s `run` sent six times under the stress mode `OPTIMIZE_EARLY`, with
/// eden's scavenge threshold a few dozen objects, and again with eden as
/// it is: asserts that the answers are the interpreter's, and that the
/// full edens -- one every few dozen allocations of the loop -- found the
/// copies' frames standing, which went on in them with no exit, or left
/// them, where every safepoint takes the exit, by one that is no trap: they
/// trapped no more often and retired no copy more than the roomy eden's
/// runs did, which trap only where a site had never run, and the last run,
/// every site run before it, met full edens in the copy again and again
/// without a trap. Answers the first run's answer.
#[cfg(debug_assertions)]
fn assert_eden_full_traps_nothing(source: &str) -> i64 {
    let small_eden = |interpreter: &mut Interpreter| interpreter.set_scavenge_threshold(4096);
    let (interpreted, _, _) =
        run_optimized_early_configured(source, Lowering::Optimized, false, 6, small_eden);
    for exits in [false, true] {
        let configure = |interpreter: &mut Interpreter| {
            small_eden(interpreter);
            interpreter.set_every_safepoint_exits(exits);
        };
        let (compiled, statistics, last) =
            run_optimized_early_configured(source, Lowering::Optimized, true, 6, configure);
        assert_eq!(compiled, interpreted);
        if a_stress_mode_is_on() {
            continue;
        }
        let (_, roomy, _) = run_optimized_early(source, Lowering::Optimized, true, 6);
        assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
        assert_eq!(roomy.eden_full_exits, 0, "{roomy:?}");
        // A compile is asked for at a poll, whose frame stands meanwhile.
        assert!(roomy.stands <= roomy.optimization_requests, "{roomy:?}");
        assert_eq!(
            (statistics.traps, statistics.made_not_entrant),
            (roomy.traps, roomy.made_not_entrant),
            "a full eden trapped nothing: {statistics:?}"
        );
        assert_eq!(statistics.abandoned_optimized_bodies, 0, "{statistics:?}");
        assert_eq!(last.traps, 0, "{last:?}");
        let (met, other) = if exits {
            (last.eden_full_exits, last.stands)
        } else {
            (last.stands, last.eden_full_exits)
        };
        assert!(
            met > 1,
            "the copy still allocates and finds eden full: {last:?}"
        );
        assert_eq!(other, 0, "{last:?}");
    }
    interpreted[0]
}

/// An optimized `Array new:` whose eden is past its scavenge threshold
/// takes no trap: its frame stands while eden is emptied and allocates
/// again, or leaves its copy by an exit, the interpreter running the send
/// again, whose leaf allocates and asks for the scavenge; the site's
/// trapped bit stays clear and the copy is neither made not entrant nor
/// abandoned, however often eden fills; and the answers are the
/// interpreter's. Debug builds only, where a test sets the scavenge
/// threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.row-stub-as-leaf
// spec: vm.machine.allocation-as-interpreter
#[test]
fn an_optimized_array_new_with_eden_full_takes_no_trap() {
    let answer = assert_eden_full_traps_nothing(ARRAYS_ALLOCATED);
    assert_eq!(answer, 1999 * 2000 / 2 + 3 * 2000);
}

/// `array` is dead at the loop's head and named by the fallback closure of
/// the conditional, which never runs: at the head's poll only a frame that
/// made such a block keeps it, so a frame switches back into its copy there
/// with the word a scavenge dropped, which no code reads, where the
/// safepoint takes the exit.
#[cfg(debug_assertions)]
// spec: vm.machine.switch-into-optimized-code
// spec: runtime.memory.variable-lifetime
#[test]
fn a_frame_goes_back_in_past_a_word_only_a_block_never_made_reads() {
    let scavenging = |interpreter: &mut Interpreter| {
        interpreter.set_stress(StressMode::CollectNursery, true);
        interpreter.set_every_safepoint_exits(true);
    };
    let (compiled, statistics, _) =
        run_optimized_early_configured(ARRAYS_ALLOCATED, Lowering::Optimized, true, 3, scavenging);
    assert_eq!(compiled, vec![1999 * 2000 / 2 + 3 * 2000; 3]);
    if !a_stress_mode_is_on() {
        assert!(statistics.optimized_switches > 0, "{statistics:?}");
    }
}

/// An optimized `Float` sum stored into a slot -- the addition answers a
/// raw `Float64`, which boxes nothing, and the tagging before the store
/// (`Node::FloatToTagged`) boxes it -- with eden past its scavenge
/// threshold leaves its copy by an exit that is no trap, as `Array new:`'s
/// node does: no site trapped for it, no copy retired, and the answers
/// are the interpreter's. Debug builds only, where a test sets the
/// scavenge threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.float-rows-as-leaf
// spec: vm.machine.allocation-as-interpreter
#[test]
fn an_optimized_float_box_with_eden_full_takes_no_trap() {
    let answer = assert_eden_full_traps_nothing(FLOAT_BOXES_STORED);
    assert!(answer > 10_000_000_000, "{answer}");
}

/// A loop whose `Float` power runs through one arm of a conditional while
/// the copy is compiled -- the other arm's send never ran, so the copy
/// traps there -- and through the other later: the trap at the end of
/// the arm's block stores the power and the arm's `2.0` raw before it
/// leaves.
const POWER_THROUGH_A_TRAPPED_ARM: &str = indoc! {"
    class Subject = Object new () (
      twoRaisedTo: exponent = (
        |
          power ::= 1.0.
          count ::= 0.
        |
        [count < exponent abs] whileTrue: [
          power:: exponent < 0 ifTrue: [power / 2.0] ifFalse: [power * 2.0].
          count:: count + 1.
        ].
        ^power.
      )
      public run = (
        ^(((twoRaisedTo: 5) + (twoRaisedTo: -3)) * 8.0) asInteger.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Optimized code that traps at the end of a block whose `Float64`
    /// registers are dirty writes them into the raw area first, which the
    /// exit boxes into their frame words: every run answers the
    /// interpreter's.
    // spec: vm.machine.raw-area
    fn a_trap_at_a_block_s_end_stores_its_floats_raw(lowering) {
        let (compiled, _, _) =
            run_optimized_early(POWER_THROUGH_A_TRAPPED_ARM, lowering, true, 4);
        let (interpreted, _, _) =
            run_optimized_early(POWER_THROUGH_A_TRAPPED_ARM, lowering, false, 4);
        assert_eq!(compiled, interpreted);
        assert_eq!(interpreted, vec![257; 4]);
    }
}

/// A loop whose inlined `scaled:` holds its `y`, a `Float64`, across a
/// conditional whose arm never ran while the copy was compiled: from the
/// fourth run on the copy traps there, inside the inlined scope, with `y`
/// live, which the trap stores raw and the exit writes into the inlined
/// frame's word.
const RAW_FLOAT_IN_AN_INLINED_SCOPE: &str = indoc! {"
    class Subject = Object new (
      |
        calls ::= 0.
      |
    ) (
      scaled: x = (
        |
          y ::= x * 2.0.
        |
        calls > 40 ifTrue: [y:: y + 0.25].
        ^y + 1.0
      )
      public run = (
        |
          sum ::= 0.0.
          index ::= 0.
        |
        calls:: calls + 1.
        [index < 100] whileTrue: [
          sum:: sum + (scaled: index * 0.5).
          index:: index + 1.
        ].
        ^sum asInteger
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A trap inside an inlined scope while a `Float64` of the scope is
    /// live stores it raw, and the exit writes it into the frame word the
    /// scope's own register names, past the inlined frame's header and
    /// arguments: every run answers the interpreter's.
    // spec: vm.machine.raw-area
    fn a_trap_in_an_inlined_scope_writes_its_raw_float_into_the_scope_s_frame(lowering) {
        let (mut interpreter, class) = load_spending_with(RAW_FLOAT_IN_AN_INLINED_SCOPE, lowering);
        interpreter.set_optimization_budget(100);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let start = interpreter.jit_statistics();
        let answers: Vec<i64> = (0..80)
            .map(|_| send_unary(&mut interpreter, &subject, "run"))
            .collect();
        let statistics = since(interpreter.jit_statistics(), start);
        let expected: Vec<i64> = (1..=80)
            .map(|calls| if calls > 40 { 5075 } else { 5050 })
            .collect();
        assert_eq!(answers, expected);
        if pins_the_tiers(lowering) {
            assert!(statistics.traps >= 1, "{statistics:?}");
            assert!(statistics.inlined_frames_materialized >= 1, "{statistics:?}");
        }
    }
}

/// `FLOAT_BOXES` with its sum in a slot, which every iteration stores and
/// so boxes: optimized code keeps a local `Float` sum unboxed across the
/// loop, allocating nothing.
#[cfg(debug_assertions)]
const FLOAT_BOXES_STORED: &str = indoc! {"
    class Subject = Object new (
      |
        value ::= 1.0e300.
      |
    ) (
      public run = (
        |
          index ::= 0.
        |
        value:: 1.0e300.
        [index < 2000] whileTrue: [
          value:: value + 1.0e290.
          index:: index + 1.
        ].
        ^(value / 1.0e290) asInteger.
      )
    ) : ()
"};

/// A loop whose every product of a `SmallInteger` and a `Float` lies
/// outside the `SmallFloat64` range, boxed in eden by the integer
/// operation's mixed path: the product is a cascade's message, a send
/// rather than an `IntegerBinary` instruction, whose inlined row is the
/// integer fast path with its mixed operation. The sum lies in a slot,
/// which every iteration stores and so boxes too: optimized code keeps a
/// local `Float` sum unboxed across the loop.
#[cfg(debug_assertions)]
const MIXED_BOXES: &str = indoc! {"
    class Subject = Object new (
      |
        value ::= 0.0.
      |
    ) (
      public run = (
        |
          index ::= 1.
        |
        value:: 0.0.
        [index <= 2000] whileTrue: [
          value:: value + (index yourself; * 1.0e290).
          index:: index + 1.
        ].
        ^(value / 1.0e290) asInteger.
      )
    ) : ()
"};

/// A `SmallInteger`'s operation whose mixed path boxes a `Float` with
/// eden past its scavenge threshold takes no trap, as a `Float`
/// operation's node does. Debug builds only, where a
/// test sets the scavenge threshold.
#[cfg(debug_assertions)]
// spec: vm.machine.float-rows-as-leaf
// spec: vm.machine.allocation-as-interpreter
#[test]
fn an_optimized_mixed_box_with_eden_full_takes_no_trap() {
    let answer = assert_eden_full_traps_nothing(MIXED_BOXES);
    assert!((2_000_000..=2_002_000).contains(&answer), "{answer}");
}

/// `make:` sends `new:` to the class it is given with the same class as
/// the size, which the loop gives `Array`, counting each error the leaf
/// raises: the allocation's class and size are one value.
const ARRAY_NEW_OF_ITSELF: &str = indoc! {"
    class Subject = Object new () (
      make: class = (
        ^(class new: class) size.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          sum:: sum + ([make: Array] on: Error do: [:error | 1 + error description size]).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An optimized `Array new:` whose class and size are the same value
    /// -- both in one register -- goes to the send, since a class object
    /// is no `SmallInteger`, and the leaf raises what the interpreter
    /// raises: every run answers the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    fn an_array_new_node_of_its_own_class_goes_to_the_leaf(lowering) {
        let (compiled, statistics, _) =
            run_optimized_early(ARRAY_NEW_OF_ITSELF, lowering, true, 3);
        let (interpreted, _, _) = run_optimized_early(ARRAY_NEW_OF_ITSELF, lowering, false, 3);
        assert_eq!(compiled, interpreted);
        assert!(interpreted[0] > 2000, "{interpreted:?}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(statistics.optimized_bodies >= 1, "{statistics:?}");
        }
    }
}

/// A public setter sent a thousand times from a compiled loop, of field
/// 0 and of a field holding Arrays: its cell names the setter stub, which
/// stores through the inline barrier.
const SETTERS: &str = indoc! {"
    class Subject = Object new (
      | holder = Holder new. |
    ) (
      class Holder = Object new (
        |
          public count ::= 0.
          public item ::= nil.
        |
      ) ()
      bump: aHolder = (
        |
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          aHolder count: aHolder count + 1.
          aHolder item: {index}.
          index:: index + 1.
        ].
        ^aHolder count + (aHolder item at: 1).
      )
      public run = (
        ^bump: holder
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A setter stores in its stub: the third run's two thousand setter
    /// sends call no leaf, and what they stored reads back as the
    /// interpreter's.
    fn a_setter_stores_without_a_leaf_call(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(SETTERS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(SETTERS, lowering, false);
        assert_eq!(interpreted, [1999, 2999, 3999]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "bump:");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.leaf_calls, 0, "no setter called a leaf");
            assert!(
                statistics.compiled_calls >= 2000,
                "`bump:` calls its setters through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// A private slot's setter and getter sent from a nested class, and a
/// slot's setter and getter sent to `super`, a thousand times each from
/// compiled loops: their cells name the guarded stubs, which compare the
/// receiver's guard with the one the entry recorded and store through the
/// inline barrier.
const GUARDED_ACCESSORS: &str = indoc! {"
    class Subject = Object new (
      |
        private hidden ::= 0.
        reader = Reader new.
        doubling = Doubling new.
      |
    ) (
      class Reader = Object new () (
        public sum = (
          |
            index ::= 0.
            total ::= 0.
          |
          [index < 1000] whileTrue: [
            hidden: {index}.
            total:: total + (hidden at: 1).
            index:: index + 1.
          ].
          ^total
        )
      )
      class Base = Object new (
        |
          public count ::= 0.
        |
      ) ()
      class Doubling = Base new () (
        public count: value = (
          super count: value * 2.
        )
        public count = (
          ^super count + 1
        )
        public sum = (
          |
            index ::= 0.
            total ::= 0.
          |
          [index < 1000] whileTrue: [
            self count: index.
            total:: total + self count.
            index:: index + 1.
          ].
          ^total
        )
      )
      public run = (
        ^reader sum + doubling sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A private and a `super` accessor run in their guarded stubs: the
    /// third run's four thousand accessor sends call no leaf, and the
    /// sums are the interpreter's.
    fn a_private_setter_stores_without_a_leaf_call(lowering) {
        let (compiled, statistics) =
            run_thrice_on_one_instance(GUARDED_ACCESSORS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(GUARDED_ACCESSORS, lowering, false);
        assert_eq!(interpreted, [1_499_500; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "sum");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.leaf_calls, 0, "no private or `super` accessor called a leaf");
            assert!(
                statistics.compiled_calls >= 4000,
                "the loops call the accessors through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// `at:put:` and `at:` on an Array and on a ByteArray, each sent a
/// thousand times from a compiled loop at every index, the Array's
/// elements Arrays themselves.
const INDEXING: &str = indoc! {"
    class Subject = Object new (
      |
        elements = Array new: 1000.
        bytes = ByteArray new: 1000.
      |
    ) (
      fill: array and: byteArray = (
        |
          index ::= 1.
          byte ::= 1.
          sum ::= 0.
        |
        [index <= 1000] whileTrue: [
          array at: index put: {index}.
          byteArray at: index put: byte.
          sum:: sum + ((array at: index) at: 1) + (byteArray at: index).
          index:: index + 1.
          byte:: byte + 1.
          byte = 256 ifTrue: [byte:: 0].
        ].
        ^sum.
      )
      public run = (
        ^fill: elements and: bytes
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `at:put:` and `at:` run in their stubs: the third run's four
    /// thousand sends to the Array and the ByteArray call no leaf, and
    /// the sum is the interpreter's.
    fn at_put_on_an_array_runs_inline(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(INDEXING, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(INDEXING, lowering, false);
        let expected = 500_500 + (0..1000).map(|index| (index + 1) % 256).sum::<i64>();
        assert_eq!(interpreted, [expected; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "fill:and:");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.leaf_calls, 0, "no `at:` or `at:put:` called a leaf");
            assert!(
                statistics.compiled_calls >= 4000,
                "`fill:and:` calls `at:` and `at:put:` through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// `store:at:` compiled by a thousand stores in range, then sent an index
/// past the Array and one past the ByteArray.
const OUT_OF_RANGE: &str = indoc! {"
    class Subject = Object new (
      |
        elements = Array new: 10.
        bytes = ByteArray new: 10.
      |
    ) (
      store: indexable at: index = (
        indexable at: index put: 7.
      )
      public run = (
        |
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          store: elements at: index \\\\ 10 + 1.
          store: bytes at: index \\\\ 10 + 1.
          index:: index + 1.
        ].
        ^0
      )
      public storeInArrayAt: index = (
        store: elements at: index.
        ^0
      )
      public storeInBytesAt: index = (
        store: bytes at: index.
        ^0
      )
      public storePastArray = (
        store: elements at: 11.
      )
      public storePastBytes = (
        store: bytes at: 0.
      )
    ) : ()
"};

/// The message of the error `selector` raises, sent to a `Subject` of
/// `OUT_OF_RANGE` once `run` has compiled `store:at:` -- with the JIT on
/// or off.
fn out_of_range_message(selector: &str, jit: bool) -> String {
    let (mut interpreter, class) = load_with(OUT_OF_RANGE, Lowering::Optimized);
    interpreter.set_jit_enabled(jit);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    match interpreter.send(&instance, Symbol::intern(selector), &[]) {
        Err(HostSignal::Error(error)) => error.message,
        Err(HostSignal::Return) => panic!("{selector}: a non-local return escaped"),
        Ok(_) => panic!("{selector}: the store past the end succeeded"),
    }
}

/// A store past the end of an Array or a ByteArray from compiled code
/// raises the interpreter's error: the stub hands every index it does not
/// store at to the row's leaf, which refuses, and the interpreter runs
/// the send again and raises it.
// spec: vm.dispatch.declining-leaf-changes-nothing
// spec: vm.machine.decline-before-write
#[test]
fn at_put_out_of_range_fails_as_the_interpreter_does() {
    for selector in ["storePastArray", "storePastBytes"] {
        let compiled = out_of_range_message(selector, true);
        assert_eq!(compiled, out_of_range_message(selector, false));
        assert!(compiled.contains("out of range"), "{selector}: {compiled}");
    }
}

/// The message of the error `selector` raises, sent `past` to a `Subject` of
/// `OUT_OF_RANGE` once it has a copy of its own, which inlines `store:at:` and
/// its receiver's `at:put:` -- with the JIT on or off -- and how many traps the
/// send took.
fn inlined_out_of_range_message((selector, past): (&str, i64), jit: bool) -> (String, u64) {
    let (mut interpreter, class) = load_customizing(OUT_OF_RANGE, Lowering::Optimized);
    interpreter.set_jit_enabled(jit);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for index in 1..=10 {
        for _ in 0..10 {
            assert_eq!(
                send_integer(&mut interpreter, &instance, selector, index),
                0
            );
        }
    }
    let before = interpreter.jit_statistics().traps;
    let past = interpreter.stash(ns_runtime::Value::small_integer(past));
    let message = match interpreter.send(&instance, Symbol::intern(selector), &[past]) {
        Err(HostSignal::Error(error)) => error.message,
        Err(HostSignal::Return) => panic!("{selector}: a non-local return escaped"),
        Ok(_) => panic!("{selector}: the store past the end succeeded"),
    };
    (message, interpreter.jit_statistics().traps - before)
}

/// A store past the end of an Array or a ByteArray inlined in optimized
/// code checks its bounds as a trap, which runs the send again in the
/// interpreter, and the interpreter raises its own error: machine code
/// holds no error text.
#[test]
fn an_array_at_put_out_of_bounds_traps_and_raises_the_interpreter_s_error() {
    for store in [("storeInArrayAt:", 11), ("storeInBytesAt:", 0)] {
        let (compiled, traps) = inlined_out_of_range_message(store, true);
        let (interpreted, _) = inlined_out_of_range_message(store, false);
        assert_eq!(compiled, interpreted);
        assert!(compiled.contains("out of range"), "{store:?}: {compiled}");
        if a_copy_runs_to_its_trap() {
            assert_eq!(traps, 1, "{store:?}: the inlined bounds check traps");
        }
    }
}

/// `same:as:`'s `==`, run hot on a `Thing` and then once against an
/// unresolved future of that `Thing`, which the identity's leaf declines
/// for and the interpreter sees through.
const IDENTITY_AND_A_FUTURE: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        Future = platform kernel Future.
        thing = Thing new.
      |
    ) (
      class Thing = Object new () ()

      same: left as: right = (
        ^left == right.
      )

      public run = (
        |
          index ::= 0.
          count ::= 0.
        |
        [index < 1000] whileTrue: [
          (same: thing as: thing) ifTrue: [count:: count + 1].
          (same: thing as: nil) ifTrue: [count:: count + 1000].
          index:: index + 1.
        ].
        ^count.
      )

      public sameAsFuture = (
        ^(same: thing as: (Future computing: [thing])) ifTrue: [1] ifFalse: [0].
      )
    ) : ()
"};

/// `IDENTITY_AND_A_FUTURE`'s answer to `sameAsFuture` once `run` has
/// optimized `same:as:`, whose copy inlines `Thing`'s `==` -- with the JIT
/// on or off -- and how many traps that send took.
fn identity_with_a_future(jit: bool) -> (i64, u64) {
    let (mut interpreter, class) = load_customizing(IDENTITY_AND_A_FUTURE, Lowering::Optimized);
    interpreter.set_jit_enabled(jit);
    let subject = subject_using_platform(&mut interpreter, &class);
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 1000);
    let before = interpreter.jit_statistics().traps;
    let answer = send_unary(&mut interpreter, &subject, "sameAsFuture");
    (answer, interpreter.jit_statistics().traps - before)
}

/// The inlined `==` cannot answer `false` for a future, which may stand
/// for its receiver: it traps, and the interpreter's leaf declines, sees
/// through the future and answers what it stands for -- `true` here, the
/// interpreter's answer.
// spec: vm.dispatch.future-seen-through
#[test]
fn an_inlined_identity_with_a_future_traps_and_answers_the_interpreter_s_result() {
    let (compiled, traps) = identity_with_a_future(true);
    let (interpreted, _) = identity_with_a_future(false);
    assert_eq!(compiled, interpreted);
    assert_eq!(compiled, 1);
    if a_copy_runs_to_its_trap() {
        // The future's forcing may meet another speculation; the `==`
        // traps at least.
        assert!(traps >= 1, "the inlined `==` traps at the future");
    }
}

/// The rows marked leaf-safe -- `MachineCall::Leaf`, or `Stub` with a
/// stub of their own -- are exactly those this list names, each with why
/// its leaf is leaf-safe: a row marked without being read
/// fails here, and so does one the list names that is not marked.
// spec: vm.machine.leaf-contract
#[test]
fn every_leaf_row_is_audited() {
    use ns_runtime::builtins::primitive::{MIRROR, MachineCall, ROW_STUB_COUNT, row_stub_index};
    let marked: std::collections::BTreeSet<&str> = MIRROR
        .iter()
        .filter(|entry| entry.machine_call.is_leaf_safe())
        .map(|entry| entry.selector)
        .collect();
    let mut audited = std::collections::BTreeSet::new();
    for (why, selectors) in AUDITED_LEAF_ROWS {
        assert!(!why.is_empty());
        for selector in *selectors {
            assert!(audited.insert(*selector), "{selector} is listed twice");
        }
    }
    let unaudited: Vec<_> = marked.difference(&audited).collect();
    let unmarked: Vec<_> = audited.difference(&marked).collect();
    assert!(
        unaudited.is_empty(),
        "marked Leaf but not audited: {unaudited:?}"
    );
    assert!(
        unmarked.is_empty(),
        "audited but not marked Leaf: {unmarked:?}"
    );
    // Each row marked with a stub has one of its own, numbered densely in
    // row order, which the zone's table of row stubs is indexed by.
    let stubbed: Vec<usize> = MIRROR
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches!(entry.machine_call, MachineCall::Stub(_)))
        .map(|(row, _)| row)
        .collect();
    assert_eq!(stubbed.len(), ROW_STUB_COUNT);
    for row in 0..=MIRROR.len() {
        let expected = stubbed.iter().position(|stubbed_row| *stubbed_row == row);
        assert_eq!(row_stub_index(row), expected, "row {row}");
    }
}

/// Every mirror row machine code runs through the leaf shim, by why its
/// leaf is leaf-safe (`builtins::primitive::MachineCall::Leaf`): each was
/// read before it was marked, and a row marked since must be read and
/// added here.
const AUDITED_LEAF_ROWS: &[(&str, &[&str])] = &[
    (
        "looks a slot up along the class chain and answers a count, a slot or a Boolean, raises before it reads one or declines, and writes and allocates nothing",
        &[
            "valueSlotCount:asking:of:ifFail:",
            "value:slotAt:asking:of:ifFail:",
            "valueHashUnfolds:ifFail:",
        ],
    ),
    (
        "reads the host's clock",
        &["clockMonotonicNanoseconds:ifFail:"],
    ),
    (
        "sets the flag and the machine word that say a future exists, and never declines",
        &["futureMade:ifFail:"],
    ),
    (
        "answers an instance recorded, or checks one before it records it in the shipped world's tables, which no machine code reads",
        &["moduleInstanceNamed:ifFail:", "recordShippedModule:ifFail:"],
    ),
    (
        "declines for a subject of another shape before it allocates, and allocates its answer and at most the one reified mixin there is of a mixin",
        &[
            "reflectionMixinOf:ifFail:",
            "reflectionIsMetaclass:ifFail:",
            "reflectionEnclosingObjectOf:ifFail:",
            "reflectionSlotNamesOf:ifFail:",
            "reflectionSlotOf:named:ifFail:",
            "reflectionMixinName:ifFail:",
            "reflectionMixinIsMeta:ifFail:",
            "reflectionMixinEnclosing:ifFail:",
            "reflectionMixinInstanceSide:ifFail:",
            "reflectionMixinClassSide:ifFail:",
            "reflectionMixinSlots:ifFail:",
            "reflectionMixinMethods:ifFail:",
            "reflectionMixinNested:ifFail:",
            "reflectionMixinAccess:ifFail:",
            "reflectionMixin:methodSource:ifFail:",
            "reflectionMixinSource:ifFail:",
            "reflectionMixinIsShipped:ifFail:",
            "reflectionObject:identicalTo:ifFail:",
            "reflectionSymbolText:ifFail:",
        ],
    ),
    (
        "a value's derived equality and hash read the states on a bounded work stack of their own, allocate no object and send nothing, or decline having written nothing",
        &["value:sameAs:ifFail:", "valueHash:ifFail:"],
    ),
    (
        "reads its operand's class word and answers a Boolean, never declining and writing nothing",
        &["objectIsFuture:ifFail:"],
    ),
    (
        "walks a class chain and compares mixins, answers a Boolean or declines, and writes and allocates nothing",
        &["object:inheritsMixinOf:ifFail:"],
    ),
    (
        "reads or writes only its future's two fields, through the write barrier, allocates nothing and pushes nothing, or declines having written nothing",
        &[
            "futureState:ifFail:",
            "futureComputation:ifFail:",
            "futureTakeOver:ifFail:",
            "future:resolveTo:ifFail:",
            "futureAbandon:ifFail:",
        ],
    ),
    (
        "answers the class, an identity, the identity hash or a new String, or declines for a future, having written nothing",
        &[
            "objectClass:ifFail:",
            "object:identicalTo:ifFail:",
            "object:equals:ifFail:",
            "objectHash:ifFail:",
            "objectPrintString:ifFail:",
        ],
    ),
    (
        "a number's leaf reads its operands and allocates at most what it answers",
        &[
            "integer:add:ifFail:",
            "integer:subtract:ifFail:",
            "integer:multiply:ifFail:",
            "integer:floorDivide:ifFail:",
            "integer:lessThan:ifFail:",
            "integer:greaterThan:ifFail:",
            "integer:lessOrEqual:ifFail:",
            "integer:greaterOrEqual:ifFail:",
            "integer:equals:ifFail:",
            "integerNegated:ifFail:",
            "integerAbsolute:ifFail:",
            "integerPrintString:ifFail:",
            "integerAsString:ifFail:",
            "largeInteger:add:ifFail:",
            "largeInteger:subtract:ifFail:",
            "largeInteger:multiply:ifFail:",
            "largeInteger:floorDivide:ifFail:",
            "largeInteger:lessThan:ifFail:",
            "largeInteger:greaterThan:ifFail:",
            "largeInteger:lessOrEqual:ifFail:",
            "largeInteger:greaterOrEqual:ifFail:",
            "largeInteger:equals:ifFail:",
            "largeIntegerHash:ifFail:",
            "largeIntegerNegated:ifFail:",
            "largeIntegerAbsolute:ifFail:",
            "largeIntegerPrintString:ifFail:",
            "largeIntegerAsString:ifFail:",
            "float:add:ifFail:",
            "float:subtract:ifFail:",
            "float:multiply:ifFail:",
            "float:divide:ifFail:",
            "float:lessThan:ifFail:",
            "float:greaterThan:ifFail:",
            "float:equals:ifFail:",
            "floatHash:ifFail:",
            "floatPrintString:ifFail:",
            "floatAsString:ifFail:",
            "float:lessOrEqual:ifFail:",
            "float:greaterOrEqual:ifFail:",
            "integer:modulo:ifFail:",
            "largeInteger:modulo:ifFail:",
            "integer:bitAnd:ifFail:",
            "largeInteger:bitAnd:ifFail:",
            "integerAsFloat:ifFail:",
            "largeIntegerAsFloat:ifFail:",
            "float:asStringFixed:ifFail:",
            "float:asStringExponential:ifFail:",
            "float:asStringPrecision:ifFail:",
            "floatClass:parse:ifFail:",
            "integer:bitOr:ifFail:",
            "largeInteger:bitOr:ifFail:",
            "integer:bitXor:ifFail:",
            "largeInteger:bitXor:ifFail:",
            "integer:shiftLeft:ifFail:",
            "largeInteger:shiftLeft:ifFail:",
            "integer:gcd:ifFail:",
            "integer:shiftRight:ifFail:",
            "integer:digitAt:ifFail:",
            "integerDigitLength:ifFail:",
            "integer:asStringRadix:ifFail:",
            "integerClass:parse:radix:ifFail:",
            "floatSquareRoot:ifFail:",
            "floatSine:ifFail:",
            "floatCosine:ifFail:",
            "floatTangent:ifFail:",
            "floatArcSine:ifFail:",
            "floatArcCosine:ifFail:",
            "floatArcTangent:ifFail:",
            "float:arcTangent:ifFail:",
            "floatExponential:ifFail:",
            "floatNaturalLogarithm:ifFail:",
            "floatLogarithm:ifFail:",
            "float:raisedTo:ifFail:",
            "floatFloor:ifFail:",
            "floatCeiling:ifFail:",
            "floatRounded:ifFail:",
            "floatTruncated:ifFail:",
            "floatNegated:ifFail:",
            "floatAbsolute:ifFail:",
            "floatIsNaN:ifFail:",
            "floatIsFinite:ifFail:",
            "floatIsInfinite:ifFail:",
            "floatAsInteger:ifFail:",
            "fractionNumerator:ifFail:",
            "fractionDenominator:ifFail:",
            "fractionClass:numerator:denominator:ifFail:",
            "fractionClass:reducedNumerator:denominator:ifFail:",
            "number:lessThan:ifFail:",
            "number:greaterThan:ifFail:",
            "number:lessOrEqual:ifFail:",
            "number:greaterOrEqual:ifFail:",
            "number:equals:ifFail:",
            "numberHash:ifFail:",
            "number:add:ifFail:",
            "number:subtract:ifFail:",
            "number:multiply:ifFail:",
            "number:divide:ifFail:",
            "number:floorDivide:ifFail:",
            "number:modulo:ifFail:",
            "number:quotient:ifFail:",
            "number:remainder:ifFail:",
            "numberAsFloat:ifFail:",
        ],
    ),
    (
        "reads the text and allocates at most what it answers, writing no object",
        &[
            "stringSize:ifFail:",
            "string:concatenate:ifFail:",
            "string:equals:ifFail:",
            "stringHash:ifFail:",
            "stringAsSymbol:ifFail:",
            "stringPrintString:ifFail:",
            "symbolAsString:ifFail:",
            "symbol:equals:ifFail:",
            "symbolHash:ifFail:",
            "symbolPrintString:ifFail:",
            "string:at:ifFail:",
            "string:copyFrom:to:ifFail:",
            "string:indexOf:startingAt:ifFail:",
            "string:lastIndexOf:startingAt:ifFail:",
            "stringClass:withAll:ifFail:",
            "stringClass:with:ifFail:",
            "stringAsUtf8:ifFail:",
            "stringClass:fromUtf8:from:to:ifFail:",
            "stringUtf8Size:ifFail:",
        ],
    ),
    (
        "reads or allocates an Array, and stores into one only once the index or the range is checked",
        &[
            "collectionSize:ifFail:",
            "collection:at:ifFail:",
            "collection:at:put:ifFail:",
            "collection:copyFrom:to:ifFail:",
            "collection:replaceFrom:to:with:startingAt:ifFail:",
            "arrayClass:new:ifFail:",
        ],
    ),
    (
        "reads a closure's parameter count",
        &["blockNumArgs:ifFail:"],
    ),
    (
        "reads a class object's parts, allocating at most the name's String",
        &[
            "className:ifFail:",
            "metaclassThisClass:ifFail:",
            "behavior:sharesApplicationWith:ifFail:",
            "behaviorEnclosing:ifFail:",
            "behaviorSuperclass:ifFail:",
            "behaviorLevelEnclosing:ifFail:",
        ],
    ),
    (
        "reads or allocates a ByteArray, and writes its bytes only once every index, range and value is checked",
        &[
            "byteArrayClass:new:ifFail:",
            "byteArrayClass:fits:ifFail:",
            "byteArraySize:ifFail:",
            "byteArray:at:ifFail:",
            "byteArray:at:put:ifFail:",
            "byteArray:copyFrom:to:ifFail:",
            "byteArray:replaceFrom:to:with:startingAt:ifFail:",
            "byteArray:concatenate:ifFail:",
            "byteArray:indexOf:startingAt:ifFail:",
            "byteArray:lastIndexOf:startingAt:ifFail:",
            "byteArray:startsWith:ifFail:",
            "byteArray:endsWith:ifFail:",
            "byteArray:at:putCodePoint:ifFail:",
        ],
    ),
    (
        "reads or writes one element of a ByteArray once the offset and the element are checked",
        &[
            "byteArray:int8ElementAt:ifFail:",
            "byteArray:int8ElementAt:put:ifFail:",
            "byteArray:int16ElementAt:ifFail:",
            "byteArray:int16ElementAt:put:ifFail:",
            "byteArray:uint16ElementAt:ifFail:",
            "byteArray:uint16ElementAt:put:ifFail:",
            "byteArray:int32ElementAt:ifFail:",
            "byteArray:int32ElementAt:put:ifFail:",
            "byteArray:uint32ElementAt:ifFail:",
            "byteArray:uint32ElementAt:put:ifFail:",
            "byteArray:int64ElementAt:ifFail:",
            "byteArray:int64ElementAt:put:ifFail:",
            "byteArray:uint64ElementAt:ifFail:",
            "byteArray:uint64ElementAt:put:ifFail:",
            "byteArray:float32ElementAt:ifFail:",
            "byteArray:float32ElementAt:put:ifFail:",
            "byteArray:float64ElementAt:ifFail:",
            "byteArray:float64ElementAt:put:ifFail:",
            "byteArray:int8At:ifFail:",
            "byteArray:int8At:put:ifFail:",
            "byteArray:uint8At:ifFail:",
            "byteArray:uint8At:put:ifFail:",
            "byteArray:littleEndianInt16At:ifFail:",
            "byteArray:littleEndianInt16At:put:ifFail:",
            "byteArray:littleEndianUint16At:ifFail:",
            "byteArray:littleEndianUint16At:put:ifFail:",
            "byteArray:littleEndianInt32At:ifFail:",
            "byteArray:littleEndianInt32At:put:ifFail:",
            "byteArray:littleEndianUint32At:ifFail:",
            "byteArray:littleEndianUint32At:put:ifFail:",
            "byteArray:littleEndianInt64At:ifFail:",
            "byteArray:littleEndianInt64At:put:ifFail:",
            "byteArray:littleEndianUint64At:ifFail:",
            "byteArray:littleEndianUint64At:put:ifFail:",
            "byteArray:littleEndianFloat32At:ifFail:",
            "byteArray:littleEndianFloat32At:put:ifFail:",
            "byteArray:littleEndianFloat64At:ifFail:",
            "byteArray:littleEndianFloat64At:put:ifFail:",
            "byteArray:bigEndianInt16At:ifFail:",
            "byteArray:bigEndianInt16At:put:ifFail:",
            "byteArray:bigEndianUint16At:ifFail:",
            "byteArray:bigEndianUint16At:put:ifFail:",
            "byteArray:bigEndianInt32At:ifFail:",
            "byteArray:bigEndianInt32At:put:ifFail:",
            "byteArray:bigEndianUint32At:ifFail:",
            "byteArray:bigEndianUint32At:put:ifFail:",
            "byteArray:bigEndianInt64At:ifFail:",
            "byteArray:bigEndianInt64At:put:ifFail:",
            "byteArray:bigEndianUint64At:ifFail:",
            "byteArray:bigEndianUint64At:put:ifFail:",
            "byteArray:bigEndianFloat32At:ifFail:",
            "byteArray:bigEndianFloat32At:put:ifFail:",
            "byteArray:bigEndianFloat64At:ifFail:",
            "byteArray:bigEndianFloat64At:put:ifFail:",
        ],
    ),
    (
        "reads, allocates or stores into a WeakArray or an Ephemeron, a store only once it is checked",
        &[
            "weakArrayClass:new:ifFail:",
            "weakArraySize:ifFail:",
            "weakArray:at:ifFail:",
            "weakArray:at:put:ifFail:",
            "objectIsValue:ifFail:",
            "ephemeronKey:ifFail:",
            "ephemeron:key:ifFail:",
            "ephemeronValue:ifFail:",
            "ephemeron:value:ifFail:",
            "ephemeronFinalizer:ifFail:",
            "ephemeron:finalizer:ifFail:",
        ],
    ),
    (
        "with no debugger attached answers at once; with one, reads the exception's class chain and messageText slot, records the stop on the Mutator and sets the request bit under the arming lock, runs no code, collects nothing, reads no other activation and pushes nothing",
        &["exceptionUnhandled:ifFail:"],
    ),
];

ns_runtime::for_each_lowering! {
    /// A private slot's accessors, sent in a loop to an instance of a
    /// subclass of the class whose instance filled the site, miss their
    /// guarded stubs' compare -- the entry recorded the first receiver's
    /// guard -- and run in the leaf stub's leaf straight from the entry of
    /// the send's own site: the cell the send hit is its own, at a site of
    /// the body's family, never site 0. Two subjects with private slots at
    /// different fields share no site, so a stub or a leaf that read
    /// another site's cell or entry would answer the other's field.
    // spec: vm.machine.stub-acts-as-interpreter
    fn a_private_accessor_runs_from_its_own_sites_entry(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              |
                counter = Counter new.
                derived = Derived new.
                other = Other new.
              |
            ) (
              class Counter = (
                |
                  private padding ::= 0.
                  private count ::= 0.
                |
              ) (
                public step: index = (
                  count: count + index.
                  ^count
                )
              )
              class Derived = Counter new () ()
              class Other = (
                |
                  private count ::= 1000.
                |
              ) (
                public peek = (
                  ^count
                )
              )
              public run = (
                |
                  index ::= 0.
                  sum ::= 0.
                |
                [index < 200] whileTrue: [
                  sum:: sum + (counter step: index) + (derived step: index) + other peek.
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        // One instance throughout, so that no instantiation -- whose
        // superclass initializer still exits -- falls into the third run.
        let (compiled, done) = run_thrice_on_one_instance(source, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(source, lowering, false);
        let first = (0..200i64).map(|index| index * (index + 1) + 1000).sum::<i64>();
        assert_eq!(interpreted[0], first);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.site_slot_hits >= 400,
                "the private getter and setter of every `derived` turn run from their sites' own \
                 entries: {}",
                done.site_slot_hits
            );
            assert_eq!(done.send_exits, 0, "no accessor's call is refused");
            assert_eq!(done.machine_entries, 1, "`run` runs whole in machine code");
        }
    }
}

/// `count` classes whose `step:` sends a message the setter of
/// their slot `doesNotUnderstand` answers, which machine code leaves to the
/// interpreter, sent at one site of a loop in turn: with two to four the site
/// is polymorphic, its callee reached through its block's cells; with five
/// or more it is megamorphic, reached through the global cache's rows.
fn leaving_through(count: usize) -> String {
    let fills: String = (1..=count)
        .map(|index| {
            format!(
                "      steppers at: {index} put: Stepper{index} new.
"
            )
        })
        .collect();
    let classes: String = (2..=count)
        .map(|index| {
            format!(
                "      class Stepper{index} = Stepper1 () ()
"
            )
        })
        .collect();
    formatdoc! {"
        class Subject = Object new (
          |
            steppers = Array new: {count}.
          |
        {fills}    ) (
              class Stepper1 = (
                | public doesNotUnderstand ::= nil. |
              ) (
                twice: value = (
                  ^value + value
                )
                public step: value = (
                  |
                    doubled = self twice: value.
                  |
                  ^doubled + ((self one == self) ifTrue: [1] ifFalse: [0]).
                )
              )
        {classes}      public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                [index < 1000] whileTrue: [
                  sum:: sum + ((steppers at: index \\\\ {count} + 1) step: index).
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A callee that keeps leaving, sent from a polymorphic site (three
    /// classes) and from a megamorphic one (five), is abandoned while the
    /// site is in that state, like one sent from a site with a cell of its
    /// own, and every cell that named its machine entry -- the site's
    /// block cells, the global rows -- is written
    /// afresh from its entry, so that every cell still agrees with its
    /// entry afterwards (`Interpreter::verify_cells`, which reads every
    /// site's cell, every block's cells and every global row).
    // spec: vm.machine.cells-follow-entries
    fn abandoned_bodies_leave_no_cell_naming_them(lowering) {
        for (count, polymorphic) in [(3, true), (5, false)] {
            let source = leaving_through(count);
            let (mut interpreter, class) = load_with(&source, lowering);
            let before = interpreter.jit_statistics();
            assert_eq!(run(&mut interpreter, &class), 1_000_000);
            for _ in 0..10 {
                assert_eq!(run(&mut interpreter, &class), 1_000_000);
            }
            let done = since(interpreter.jit_statistics(), before);
            if let Err(message) = interpreter.verify_cells() {
                panic!("{count} classes, after the abandonment: {message}");
            }
            if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                assert!(
                    done.abandoned_bodies >= 1,
                    "{count} classes: `step:`, which exits on every call"
                );
                let states = interpreter.call_site_states(
                    &class,
                    MethodSide::Instance,
                    Symbol::intern("run"),
                    Symbol::intern("step:"),
                );
                let expected = |state: &CallSiteState| {
                    if polymorphic {
                        matches!(state, CallSiteState::Polymorphic(entries) if entries.len() == count)
                    } else {
                        matches!(state, CallSiteState::Megamorphic)
                    }
                };
                assert!(
                    states.iter().any(expected),
                    "{count} classes: the site's state"
                );
            }
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A callee found never compilable -- its body makes a future at once,
    /// which the test hook has machine code leave to the interpreter
    /// (`Interpreter::set_jit_futures_exit`), so it exits at once -- is
    /// refused by the miss leaf, which writes the cells the decision went
    /// through afresh, naming the refusing stub: the site's later sends
    /// have the interpreter run it at once rather than calling the miss leaf
    /// again. `run` sends it once, before its loop, which only makes `run`
    /// worth compiling.
    // spec: vm.machine.interpreted-callee
    fn a_callee_never_compiled_is_refused_without_the_miss_leaf(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              step: value = (
                ||
                  next = value + 1.
                ||
                ^next.
              )
              public run = (
                |
                  sum ::= self step: 0.
                  index ::= 0.
                |
                [index < 100] whileTrue: [
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        interpreter.set_jit_futures_exit(true);
        assert_eq!(run(&mut interpreter, &class), 4951);
        assert_eq!(run(&mut interpreter, &class), 4951);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 4951);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.machine_entries >= 1, "`run`, which loops, is entered");
            assert_eq!(done.interpreted_calls, 1, "the call of `step:` is refused");
            assert_eq!(done.exits, 0, "and leaves `run` standing");
            assert_eq!(done.miss_leaf_calls, 0, "by the refusing stub, not the miss leaf");
        }
    }
}

/// `count` classes sharing a `step:` whose body makes a future at once, so
/// that it exits at once and is never compiled once the test hook has
/// machine code leave a future's making to the interpreter
/// (`Interpreter::set_jit_futures_exit`) -- sent at one site once per run,
/// before `run`'s loop, each run to the next class: with two to four the
/// site is polymorphic, its callee reached through its block's slots; with
/// five or more megamorphic, reached through the global cache's rows. The
/// loop only makes `run` worth compiling.
fn refused_through(count: usize) -> String {
    let fills: String = (1..=count)
        .map(|index| format!("      steppers at: {index} put: Stepper{index} new.\n"))
        .collect();
    let classes: String = (2..=count)
        .map(|index| format!("      class Stepper{index} = Stepper1 () ()\n"))
        .collect();
    formatdoc! {"
        class Subject = Object new (
          |
            steppers = Array new: {count}.
            start ::= 0.
          |
        {fills}    ) (
              class Stepper1 = () (
                public step: value = (
                  ||
                    next = value + 1.
                  ||
                  ^next.
                )
              )
        {classes}      public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                start: start + 1.
                sum:: (steppers at: start \\\\ {count} + 1) step: 0.
                [index < 100] whileTrue: [
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// The refusal of a callee never compiled rewrites the cell the send
    /// reached it through when that is a polymorphic block's slot (three
    /// classes) or a global row (five), not only a site's own cell: once
    /// every class's slot or row has been refused once -- each run's first
    /// call refused, from a different class -- a full turn of runs, each
    /// first calling another class, is refused by the refusing stub
    /// alone, without the miss leaf, and every cell agrees with its entry.
    /// A slot filled while the callee could still be compiled names the
    /// miss stub until the refusal rewrites it.
    fn a_callee_never_compiled_is_refused_through_a_block_or_a_row(lowering) {
        for count in [3, 5] {
            let source = refused_through(count);
            let (mut interpreter, class) = load_with(&source, lowering);
            interpreter.set_jit_futures_exit(true);
            let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let run_once = |interpreter: &mut Interpreter| {
                let answer = expect_ok(
                    interpreter.send(&instance, Symbol::intern("run"), &[]),
                    "run",
                );
                interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
                    ValueKind::SmallInteger(integer) => integer,
                    _ => panic!("run: expected a small integer"),
                })
            };
            for _ in 0..count + 2 {
                assert_eq!(run_once(&mut interpreter), 4951);
            }
            // A full turn of the classes, each run's first call another's.
            let before = interpreter.jit_statistics();
            for _ in 0..count {
                assert_eq!(run_once(&mut interpreter), 4951);
            }
            let done = since(interpreter.jit_statistics(), before);
            if let Err(message) = interpreter.verify_cells() {
                panic!("{count} classes: {message}");
            }
            if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
                assert!(done.machine_entries >= 1, "{count} classes: `run` is entered");
                assert_eq!(
                    done.interpreted_calls, count as u64,
                    "{count} classes: each run's call is refused"
                );
                assert_eq!(done.exits, 0, "{count} classes: `run` stands");
                assert_eq!(
                    done.miss_leaf_calls, 0,
                    "{count} classes: by the refusing stub, not the miss leaf"
                );
                let states = interpreter.call_site_states(
                    &class,
                    MethodSide::Instance,
                    Symbol::intern("run"),
                    Symbol::intern("step:"),
                );
                assert!(
                    states.iter().any(|state| if count <= 4 {
                        matches!(state, CallSiteState::Polymorphic(entries) if entries.len() == count)
                    } else {
                        matches!(state, CallSiteState::Megamorphic)
                    }),
                    "{count} classes: the site's state"
                );
            }
        }
    }
}

/// How many locals `fill:` keeps in its indirection vector: an `Array` of
/// 1022 fields, whose block -- an overflow word, the header, the class
/// word and the fields -- is 1025 words, about 8 KiB.
const VECTOR_LOCALS: usize = 1022;

/// How many vectors `run` makes: about three times what eden holds.
const VECTORS: usize = 3000;

/// `fill:` makes an indirection vector at its every activation, since the
/// block of its branch never taken writes every local; it writes two of
/// them and answers their sum read back from the vector. `run` sends it
/// `VECTORS` times from a loop and answers what the first and the last
/// vector answered. `run` is entered once, and the backward jumps'
/// trigger is set past its loop's turns (`run_vectors`), so it stays
/// interpreted and takes every safepoint the allocations request in its
/// own loop, and
/// `fill:`, compiled at its second entry, runs from its first instruction
/// to its return without a poll.
fn vectors_source() -> String {
    let locals: Vec<String> = (0..VECTOR_LOCALS)
        .map(|index| format!("v{index}"))
        .collect();
    let declarations = locals.join(" ");
    let writes: String = locals
        .iter()
        .map(|local| format!("{local}:: n. "))
        .collect();
    let last = &locals[VECTOR_LOCALS - 1];
    formatdoc! {"
        class Subject = Object new () (
          fill: n = (
            | {declarations} |
            n < 0 ifTrue: [^[{writes}]].
            v0:: n.
            {last}:: n + n.
            ^v0 + {last}
          )
          public run = (
            | first last index |
            index:: 0.
            [index < {VECTORS}] whileTrue: [
              index:: index + 1.
              last:: self fill: index.
              index = 1 ifTrue: [first:: last]].
            ^first + last
          )
        ) : ()
    "}
}

/// `vectors_source`'s `run` with the JIT on or off: its answer, what the
/// JIT did, and the heap's occupancy and scavenges after it.
fn run_vectors(jit: bool) -> (i64, JitStatistics, ns_runtime::HeapStatistics, usize) {
    let (mut interpreter, class) = load_with(&vectors_source(), Lowering::Optimized);
    interpreter.set_jit_enabled(jit);
    interpreter.set_jit_compile_at_back_jump(u32::MAX);
    let before = interpreter.jit_statistics();
    let scavenges = interpreter.collector_statistics().scavenges;
    let answer = run(&mut interpreter, &class);
    (
        answer,
        since(interpreter.jit_statistics(), before),
        interpreter.heap_statistics(),
        interpreter.collector_statistics().scavenges - scavenges,
    )
}

/// `MakeVector` in machine code bumps eden's cursor inline and, past its
/// limit, calls the leaf that decides as the interpreter's cold path
/// does: the same objects young and old, the same scavenges requested
/// and taken at the same safepoints, the same counts. The optimized
/// lowering only: the reference one sends `ifTrue:` with a closure, whose
/// creation leaves machine code.
// spec: vm.machine.allocation-as-interpreter
#[test]
fn machine_code_allocates_past_eden_as_the_interpreter_does() {
    let (compiled, statistics, compiled_heap, compiled_scavenges) = run_vectors(true);
    let (interpreted, _, interpreted_heap, interpreted_scavenges) = run_vectors(false);
    let last = i64::try_from(VECTORS).expect("a small count");
    assert_eq!(interpreted, 3 + 3 * last);
    assert_eq!(compiled, interpreted);
    assert!(statistics.compiled_bodies > 0, "`fill:` is compiled");
    // A stress mode's collections empty eden before the vectors fill it.
    if !a_stress_mode_is_on() {
        assert!(
            interpreted_scavenges >= 2,
            "the vectors fill eden more than once: {interpreted_scavenges}"
        );
        assert_eq!(compiled_scavenges, interpreted_scavenges);
        assert_eq!(compiled_heap, interpreted_heap);
        // `fill:` runs to its return at every call: the scavenge its
        // allocation requests is served at `run`'s next backward jump,
        // which clears the request before the next call, so no prologue
        // finds it standing and refuses the call.
        assert_eq!(
            statistics.exits, 0,
            "no call leaves machine code: {statistics:?}"
        );
        assert_eq!(statistics.safepoint_exits, 0, "`fill:` has no poll");
    }
}

/// A closure whose captured variables live in an indirection vector:
/// `writer`, which `prepare` answers, writes fresh arrays and a count
/// into them in a loop, which machine code runs once the block is
/// compiled at its second entry, and `reader` reads them back. The vector
/// outlives `prepare`'s activation in both closures, so a full collection
/// between two sends tenures it. The host sends the writer `value:`
/// itself, since a send of it from machine code leaves for the
/// interpreter until closures run in machine code.
#[cfg(debug_assertions)]
const BARRIER_SOURCE: &str = indoc! {"
    class Subject = Object new (
      | writer reader |
    ) (
      public prepare = (
        | first second count |
        count:: 0.
        writer:: [:limit |
          | index |
          index:: 0.
          [index < limit] whileTrue: [
            first:: {index. limit}.
            second:: {limit. index. index + 1}.
            count:: count + 1.
            index:: index + 1].
          count].
        reader:: [(first at: 1) + (first at: 2) + (second at: 3) + count].
        ^writer
      )
      public read = (
        ^reader value
      )
    ) : ()
"};

/// How many stores of each array `BARRIER_SOURCE`'s writer makes in one
/// measured send: far fewer bytes than eden's limit holds, so that no
/// allocation asks for a scavenge.
#[cfg(debug_assertions)]
const BARRIER_STORES: i64 = 1000;

/// `BARRIER_SOURCE`'s subject and its writer, prepared, the writer run
/// three times so that the block is compiled, and everything tenured by
/// a full collection.
#[cfg(debug_assertions)]
fn tenured_writer() -> (Interpreter, Root, Root) {
    let (mut interpreter, class) = load_with(BARRIER_SOURCE, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let writer = expect_ok(
        interpreter.send(&subject, Symbol::intern("prepare"), &[]),
        "prepare",
    );
    for _ in 0..3 {
        send_integer(&mut interpreter, &writer, "value:", 3);
    }
    // A full collection between entries compacts both generations into the
    // old space: the vector is old from here on, and remembered by nothing.
    interpreter.collect_now();
    (interpreter, subject, writer)
}

/// Sends `selector` to `subject` with the `SmallInteger` `argument`, or
/// with none for a unary selector, answering the `SmallInteger` it
/// answers.
fn send_integer(
    interpreter: &mut Interpreter,
    subject: &Root,
    selector: &str,
    argument: i64,
) -> i64 {
    let arguments: Vec<Root> = if selector.ends_with(':') {
        vec![interpreter.stash(ns_runtime::Value::small_integer(argument))]
    } else {
        Vec::new()
    };
    let answer = expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &arguments),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

/// Asserts that `statistics` show machine code entered and leaving only
/// at a poll that found a safepoint requested, which any stress mode
/// holding the request makes every poll do.
fn assert_ran_in_machine_code(statistics: &JitStatistics, what: &str) {
    assert!(
        statistics.machine_entries > 0,
        "{what}: the writer is entered"
    );
    assert_eq!(
        statistics.exits, statistics.safepoint_exits,
        "{what}: every exit is a safepoint's"
    );
}

/// A store machine code makes of a young array into the vector, which is
/// old, remembers the vector, as the interpreter's barrier does: the
/// scavenge after it finds the arrays through the remembered vector, and
/// they read back as written. A store that missed the barrier leaves the
/// vector naming nursery memory the scavenge vacated.
#[cfg(debug_assertions)]
// spec: vm.heap.barrier
#[test]
fn an_inline_store_of_a_young_value_into_an_old_object_remembers_it() {
    let (mut interpreter, subject, writer) = tenured_writer();
    let before = interpreter.jit_statistics();
    let count = send_integer(&mut interpreter, &writer, "value:", BARRIER_STORES);
    let statistics = since(interpreter.jit_statistics(), before);
    assert_eq!(count, 9 + BARRIER_STORES);
    interpreter.scavenge_now();
    let last = BARRIER_STORES - 1;
    assert_eq!(
        send_integer(&mut interpreter, &subject, "read", 0),
        last + BARRIER_STORES + (last + 1) + count
    );
    if !a_stress_mode_is_on() {
        assert_ran_in_machine_code(&statistics, "value:");
        assert_eq!(
            statistics.leaf_calls, 1,
            "the one store that remembered the vector"
        );
    }
}

/// Once the vector is remembered, a store into it calls no leaf: the
/// barrier's early out on the header's remembered bit takes every one,
/// and the arrays are bumped inline.
#[cfg(debug_assertions)]
#[test]
fn a_store_into_a_remembered_holder_calls_no_leaf() {
    let (mut interpreter, _, writer) = tenured_writer();
    send_integer(&mut interpreter, &writer, "value:", 1);
    let before = interpreter.jit_statistics();
    send_integer(&mut interpreter, &writer, "value:", BARRIER_STORES);
    let statistics = since(interpreter.jit_statistics(), before);
    if !a_stress_mode_is_on() {
        assert_ran_in_machine_code(&statistics, "value:");
        assert_eq!(statistics.leaf_calls, 0, "no store calls a leaf");
    }
}

/// A holder of a slot and an Array, written by `store:` through the
/// setter stub and the `at:put:` stub, and read back by `read`.
#[cfg(debug_assertions)]
const OLD_HOLDERS: &str = indoc! {"
    class Subject = Object new (
      |
        holder = Holder new.
        elements = Array new: 10.
      |
    ) (
      class Holder = Object new (
        |
          public item ::= nil.
        |
      ) ()
      public store: count = (
        |
          index ::= 0.
        |
        [index < count] whileTrue: [
          holder item: {index}.
          elements at: 10 put: {index + 1}.
          index:: index + 1.
        ].
        ^index
      )
      public read = (
        ^(holder item at: 1) + ((elements at: 10) at: 1)
      )
    ) : ()
"};

/// A store of a young Array into an old holder by the setter stub, and
/// into an old Array by the `at:put:` stub, remembers the holder, as the
/// interpreter's barrier does: the scavenge after them finds the young
/// Arrays through the remembered holders, and they read back as stored.
/// A store that missed the barrier leaves a holder naming nursery memory
/// the scavenge vacated.
#[cfg(debug_assertions)]
// spec: vm.heap.barrier
#[test]
fn a_stub_storing_into_an_old_holder_remembers_it() {
    let (mut interpreter, class) = load_with(OLD_HOLDERS, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        send_integer(&mut interpreter, &subject, "store:", 3);
    }
    // Everything old from here on, and remembered by nothing.
    interpreter.collect_now();
    let before = interpreter.jit_statistics();
    assert_eq!(
        send_integer(&mut interpreter, &subject, "store:", BARRIER_STORES),
        BARRIER_STORES
    );
    let statistics = since(interpreter.jit_statistics(), before);
    interpreter.scavenge_now();
    assert_eq!(
        send_integer(&mut interpreter, &subject, "read", 0),
        2 * BARRIER_STORES - 1
    );
    if !a_stress_mode_is_on() {
        assert_ran_in_machine_code(&statistics, "store:");
        assert_eq!(
            statistics.leaf_calls, 2,
            "the two stores that remembered the holder and the Array"
        );
    }
}

/// A lazy slot read and computed again a thousand times from a compiled
/// loop: `doubled`'s getter answers its filled slot, and `cell`'s, reset
/// to `nil` before each read, computes an Array and stores it through the
/// inline barrier.
const OWN_SLOTS: &str = indoc! {"
    class Subject = Object new (
      | holder = Holder new. |
    ) (
      class Holder = Object new (
        | public seed ::= 3. |
      ) (
        lazy public doubled = seed * 2.
        lazy public cell ::= {seed}.
      )
      readAll: aHolder = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          aHolder cell: nil.
          sum:: sum + aHolder doubled + (aHolder cell at: 1).
          index:: index + 1.
        ].
        ^sum.
      )
      public run = (
        ^readAll: holder
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The own-slot instructions run in machine code: in the third run the
    /// two thousand lazy getters' `ReturnSlotIfFilled` and `InitializeSlot`
    /// leave machine code for nothing and call no leaf, since the prologue
    /// verified each receiver against the getter's level, and the sum is
    /// the interpreter's.
    // spec: vm.machine.own-slot-access-guarded
    fn own_slot_access_runs_without_an_exit(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(OWN_SLOTS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(OWN_SLOTS, lowering, false);
        assert_eq!(interpreted, [9000; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "readAll:");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(statistics.leaf_calls, 0, "no own-slot instruction called a leaf");
            assert!(
                statistics.compiled_calls >= 3000,
                "`readAll:` calls the lazy getters through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// A lazy slot of `Base`, computed again a thousand times on a `Base` and
/// on a `Derived`, whose getter loads its String literal through the
/// generic leaf between the two own-slot instructions, the literal table
/// refusing its body a range (`Interpreter::set_literal_rows_refused`).
const INHERITED_OWN_SLOTS: &str = indoc! {"
    class Subject = Object new (
      |
        base = Base new.
        derived = Derived new.
      |
    ) (
      class Base = Object new () (
        lazy public label ::= 'label'.
      )
      class Derived = Base new () ()
      readAll: aHolder = (
        |
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          aHolder label: nil.
          aHolder label.
          index:: index + 1.
        ].
        ^index.
      )
      public run = (
        ^(readAll: base) + (readAll: derived)
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The guard a frame records survives a leaf call: each getter calls
    /// only the generic leaf, for its literal, on a `Base` and on a
    /// `Derived` alike -- the prologue records a `Derived`'s guard from
    /// its display, which holds the getter's level -- and the own-slot
    /// instruction after the literal's leaf hits.
    // spec: vm.machine.own-slot-access-guarded
    fn an_own_slot_guard_survives_a_leaf_call(lowering) {
        let refused = |interpreter: &mut Interpreter| interpreter.set_literal_rows_refused(true);
        let (compiled, statistics) =
            run_thrice_configured(INHERITED_OWN_SLOTS, lowering, true, refused);
        let (interpreted, _) =
            run_thrice_configured(INHERITED_OWN_SLOTS, lowering, false, refused);
        assert_eq!(interpreted, [2000; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "readAll:");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(
                statistics.leaf_calls, 2000,
                "a literal's leaf per getter, and no cold check"
            );
        }
    }
}

/// A thousand `Point`s and `Point3`s made in a compiled loop: each factory
/// send a compiled call of the factory's body, which bumps the instance
/// inline and calls the class's initializer, `Point3`'s calling `Point`'s.
/// The classes are read from slots, so that the factories alone are sent
/// (`IMPLICIT_POINTS` sends the accessors too).
const POINTS: &str = indoc! {"
    class Subject = Object new (
      |
        pointClass = Point.
        point3Class = Point3.
      |
    ) (
      class Point x: ax y: ay = Object new (
        |
          public x = ax.
          public y = ay.
        |
      ) ()
      class Point3 x: ax y: ay z: az = Point x: ax y: ay (
        |
          public z = az.
        |
      ) ()
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          point
          deep
        |
        [index < 1000] whileTrue: [
          point:: pointClass x: index y: 2.
          deep:: point3Class x: 1 y: index z: 3.
          sum:: sum + point x + point y + deep y + deep z.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Instantiation runs in machine code: in the third run every factory
    /// send of the loop calls the factory's body, whose `AllocateInstance`
    /// and `InitializeInstance`, and the initializers' own invocations,
    /// leave machine code for nothing, and the sum is the interpreter's.
    fn instantiation_runs_without_an_exit(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(POINTS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(POINTS, lowering, false);
        assert_eq!(interpreted, [1_004_000; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert_eq!(
                statistics.materialized_frames, 0,
                "no exit materialized a factory's or an initializer's frame"
            );
            assert!(
                statistics.compiled_calls >= 2000,
                "`run` calls both factories through their cells: {}",
                statistics.compiled_calls
            );
            // The five initializer invocations a turn hit their cells
            // inline, and `Point`'s initializer on a `Point3` records its
            // guard from the receiver's display: no leaf is called.
            assert_eq!(
                statistics.leaf_calls, 0,
                concat!(
                    "each instance is bumped inline and initialized through its cells, and no ",
                    "own-slot check is called"
                )
            );
        }
    }
}

/// A lazy slot of `Base`, which has a slot before it, computed on a
/// `Derived`, which declares slots of its own after `Base`'s, both made
/// in the compiled loop: the lazy slot is `Base`'s level's, at `Base`'s
/// slot base, and `Derived`'s own slots lie past it.
const SUPERCLASS_SLOT_BASE: &str = indoc! {"
    class Subject = Object new (
      |
        derivedClass = Derived.
      |
    ) (
      class Base = Object new (
        |
          public seed ::= 5.
        |
      ) (
        lazy public doubled = seed * 2.
      )
      class Derived = Base new (
        |
          public extra ::= 100.
          public other ::= 7.
        |
      ) ()
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          derived
        |
        [index < 1000] whileTrue: [
          derived:: derivedClass new.
          sum:: sum + derived doubled + derived extra + derived other + derived seed.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A superclass level's own slots are found at that level's slot base,
    /// not at the receiver's class's: `Base`'s initializer and its lazy
    /// getter, run on a `Derived` in machine code, write and read `seed`
    /// and `doubled` where `Base`'s layout has them, and `Derived`'s
    /// initializer its own slots past them.
    // spec: vm.compiler.mixin-relative-slot-index
    fn a_superclass_levels_slots_are_at_its_own_slot_base(lowering) {
        let (compiled, statistics) =
            run_thrice_on_one_instance(SUPERCLASS_SLOT_BASE, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(SUPERCLASS_SLOT_BASE, lowering, false);
        assert_eq!(interpreted, [122_000; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
        }
    }
}

/// `POINTS` with a send in `Point`'s initializer of a message the
/// setter of `Point`'s slot `doesNotUnderstand` answers, which machine code
/// leaves to the interpreter, and, past the hundredth instance, a message
/// nothing understands: every instantiation leaves machine code inside
/// the initializers the compiled factory calls, and the last one ends the
/// run.
const POINTS_LEAVING: &str = indoc! {"
    class Subject = Object new (
      |
        pointClass = Point.
        point3Class = Point3.
      |
    ) (
      class Point x: ax y: ay = Object new (
        |
          public doesNotUnderstand ::= nil.
          public x = ax + ((self zero == self) ifTrue: [0] ifFalse: [0]).
          public y = ay.
          public checked = ax > 100 ifTrue: [nil frobnicate].
        |
      ) ()
      class Point3 x: ax y: ay z: az = Point x: ax y: ay (
        |
          public z = az.
        |
      ) ()
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          deep
        |
        [index < 200] whileTrue: [
          deep:: point3Class x: index y: index z: 3.
          sum:: sum + deep x + deep y + deep z.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// The stack `POINTS_LEAVING`'s unhandled exception ended the run on, with
/// the JIT on, every body compiled at its first entry, or off.
fn points_leaving_stack(lowering: Lowering, jit: bool) -> (Vec<String>, JitStatistics) {
    let (mut interpreter, class) = load_with(POINTS_LEAVING, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    match interpreter.send(&instance, Symbol::intern("run"), &[]) {
        Err(HostSignal::Error(error)) => {
            assert!(error.message.contains("frobnicate"), "{}", error.message);
        }
        _ => panic!("run: expected the unhandled error"),
    }
    let done = since(interpreter.jit_statistics(), before);
    (interpreter.stack_trace(), done)
}

ns_runtime::for_each_lowering! {
    /// An exit inside an initializer a compiled factory called, which a
    /// compiled loop called, materializes that initializer's frame, the
    /// factory's and the other initializer's standing, so that the run goes on
    /// in the interpreter and back in machine code at the frame it returns to;
    /// and the stack its unhandled exception ends on, for which each is
    /// written with its kind, reads as the interpreter's.
    // spec: vm.machine.frame-records-kind
    fn an_exit_in_a_compiled_initializer_materializes_its_frames(lowering) {
        // The stress mode `SUSPEND_FRAMES` suspends the frames below a
        // safepoint into their frame objects, which the trace
        // (`Interpreter::stack_trace`, the activations on the stack) does
        // not walk, with the JIT off as on: it would not name the
        // initializers' and the factory's frames this pins.
        if StressMode::SuspendFrames.is_on_in_environment() {
            return;
        }
        let (compiled, statistics) = points_leaving_stack(lowering, true);
        let (interpreted, _) = points_leaving_stack(lowering, false);
        assert_eq!(compiled, interpreted);
        assert_eq!(
            compiled
                .iter()
                .filter(|frame| frame.starts_with("initializer"))
                .count(),
            2,
            "`Point3`'s and `Point`'s initializers: {compiled:?}"
        );
        assert!(
            compiled.iter().any(|frame| frame.starts_with("factory")),
            "the factory's frame: {compiled:?}"
        );
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                statistics.materialized_frames >= 100
                    && statistics.stretches_held >= 100,
                "one initializer's frame left its code each time, the frames below it stood: \
                 {statistics:?}"
            );
            assert!(
                statistics.returns_into_standing >= 100,
                "the frames returned to went on in machine code: {statistics:?}"
            );
        }
    }
}

/// How many slots `Wide` declares: more than a header's count holds, so
/// that its instances need an overflow word and its row records no
/// instance header.
const WIDE_SLOTS: usize = 260;

/// A module instantiating, from a compiled loop, every kind of class whose
/// instance `AllocateInstance`'s inline bump does not make -- `Array` and
/// `String`, builtins that make their own, an `Ephemeron`, a class whose
/// count needs an overflow word -- beside ones it does: a user subclass of
/// `Array` and of `Ephemeron`, which hold no payload, and a class whose
/// levels run no code, whose instance the factory answers with no
/// initializer called; and, sent alone, the instantiations that are
/// refused: `Symbol new`, a value class whose enclosing object is no
/// value, and a class whose application refuses instantiation. Every
/// class is read from a slot.
fn builtins_and_refusals_source() -> String {
    let slots: String = (0..WIDE_SLOTS)
        .map(|index| format!("slot{index} ::= {index}. "))
        .collect();
    let last = WIDE_SLOTS - 1;
    formatdoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            arrayClass = Array.
            stringClass = String.
            myArrayClass = MyArray.
            myStringClass = MyString.
            symbolClass = Symbol.
            ephemeronClass = platform kernel Ephemeron.
            myEphemeronClass = MyEphemeron.
            wideClass = Wide.
            oddClass = Odd.
            emptyClass = Empty.
          |
        ) (
          class MyArray = Array new () ()
          class MyString = String new () ()
          class MyEphemeron = ephemeronClass new () ()
          class Wide = Object new (| {slots}|) (
            public last = (^slot{last})
          )
          class Odd = Value new () (
            public == other = (^true)
          )
          class Empty = Object new () ()
          public run = (
            |
              sum ::= 0.
              index ::= 0.
              empty
              previous
            |
            [index < 100] whileTrue: [
              sum:: sum + arrayClass new size + stringClass new size.
              myArrayClass new.
              ephemeronClass new.
              myEphemeronClass new.
              sum:: sum + wideClass new last.
              empty:: emptyClass new.
              empty == previous ifTrue: [sum:: sum + 1000000].
              previous:: empty.
              index:: index + 1.
            ].
            ^sum.
          )
          public symbol = (^symbolClass new)
          public myString = (^myStringClass new)
          public odd = (^oddClass new)
        ) : ()
    "}
}

/// `builtins_and_refusals_source`'s `run`, three times, with the JIT on --
/// every body compiled at its first entry, the compiled calls counted --
/// or off: the answers and what the JIT did in the third run; then the
/// error text of each refused instantiation, sent three times.
fn builtins_and_refusals(lowering: Lowering, jit: bool) -> ([i64; 3], JitStatistics, Vec<String>) {
    let source = builtins_and_refusals_source();
    let (mut interpreter, class) = load_with(&source, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    interpreter.set_jit_counting(jit);
    let platform = interpreter.platform();
    let instance = expect_ok(interpreter.instantiate(&class, &[platform]), "instantiate");
    let mut answers = [0; 3];
    let mut statistics = interpreter.jit_statistics();
    for answer in &mut answers {
        let before = interpreter.jit_statistics();
        let result = expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run",
        );
        statistics = since(interpreter.jit_statistics(), before);
        *answer = interpreter.enter(|mutator| match mutator.fetch(&result).kind() {
            ValueKind::SmallInteger(integer) => integer,
            _ => panic!("run: expected a small integer"),
        });
    }
    let mut errors = Vec::new();
    for selector in ["symbol", "myString", "odd"] {
        for _ in 0..3 {
            match interpreter.send(&instance, Symbol::intern(selector), &[]) {
                Err(HostSignal::Error(error)) => errors.push(error.message.to_string()),
                _ => panic!("{selector}: expected the instantiation refused"),
            }
        }
    }
    (answers, statistics, errors)
}

ns_runtime::for_each_lowering! {
    /// Each instantiation `AllocateInstance`'s inline bump does not make
    /// runs through the generic leaf, from the factory's machine code --
    /// a builtin's own instance, an ephemeron, an overflowing count -- or
    /// exits there so that the interpreter raises the refusal; a class
    /// whose levels run no code is answered by the stub answering its
    /// receiver, a fresh instance each time; all as with the JIT off.
    // spec: vm.dispatch.key-covers-every-dependency
    fn instantiations_the_inline_bump_does_not_make_answer_as_interpreted(lowering) {
        let (compiled, statistics, compiled_errors) = builtins_and_refusals(lowering, true);
        let (interpreted, _, interpreted_errors) = builtins_and_refusals(lowering, false);
        let last = i64::try_from(WIDE_SLOTS - 1).expect("small");
        assert_eq!(interpreted, [100 * last; 3]);
        assert_eq!(compiled, interpreted);
        assert_eq!(compiled_errors, interpreted_errors);
        assert!(
            interpreted_errors[0].contains("Symbol")
                && interpreted_errors[3].contains("enclosing objects must be values")
                && interpreted_errors[6].contains("Odd"),
            "{interpreted_errors:?}"
        );
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert!(
                statistics.compiled_calls >= 600,
                "`run` calls the factories through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// `POINTS` with the classes named by their accessors, the implicit
/// receiver's sends `Point` and `Point3`: a nested class's accessor send
/// whose class is cached in its hidden slot answers it in its stub.
const IMPLICIT_POINTS: &str = indoc! {"
    class Subject = Object new () (
      class Point x: ax y: ay = Object new (
        |
          public x = ax.
          public y = ay.
        |
      ) ()
      class Point3 x: ax y: ay z: az = Point x: ax y: ay (
        |
          public z = az.
        |
      ) ()
      public run = (
        |
          sum ::= 0.
          index ::= 0.
          point
          deep
        |
        [index < 1000] whileTrue: [
          point:: Point x: index y: 2.
          deep:: Point3 x: 1 y: index z: 3.
          sum:: sum + point x + point y + deep y + deep z.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The nested class accessor's stub: in the third run every `Point`
    /// and `Point3` send answers the cached class in machine code, and
    /// nothing leaves it but a safepoint.
    // spec: vm.machine.stub-acts-as-interpreter
    fn a_nested_class_accessor_answers_its_cached_class_in_its_stub(lowering) {
        let (compiled, statistics) = run_thrice_on_one_instance(IMPLICIT_POINTS, lowering, true);
        let (interpreted, _) = run_thrice_on_one_instance(IMPLICIT_POINTS, lowering, false);
        assert_eq!(interpreted, [1_004_000; 3]);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert!(
                statistics.compiled_calls >= 4000,
                "`run` calls both accessors and both factories through their cells: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// A thousand closures made in a compiled loop, each by a compiled call of
/// `make:`, whose `MakeClosure` reifies its frame and allocates the
/// closure in machine code, kept in an array the host then sums through:
/// `run` answers how many it made, `total` what they answer.
const CLOSURES: &str = indoc! {"
    class Subject = Object new (
      |
        blocks = Array new: 1000.
      |
    ) (
      make: value = (
        |
          doubled = value * 2.
        |
        ^[doubled + value]
      )
      public run = (
        |
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          blocks at: index + 1 put: (self make: index).
          index:: index + 1.
        ].
        ^index.
      )
      public total = (
        |
          sum ::= 0.
        |
        blocks do: [:block | sum:: sum + block value].
        ^sum.
      )
    ) : ()
"};

/// Sends `selector` to `subject`, answering the `SmallInteger` it answers.
fn send_unary(interpreter: &mut Interpreter, subject: &Root, selector: &str) -> i64 {
    let answer = expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &[]),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// `MakeClosure` runs in machine code: in the third run of the loop
    /// every closure is made with no exit, its frame reified and the
    /// closure allocated inline, and the closures answer what the
    /// interpreter's do.
    fn make_closure_runs_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(CLOSURES, lowering);
            interpreter.set_jit_enabled(jit);
            interpreter.set_jit_counting(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                assert_eq!(send_unary(&mut interpreter, &subject, "run"), 1000);
                statistics = since(interpreter.jit_statistics(), before);
            }
            (send_unary(&mut interpreter, &subject, "total"), statistics)
        };
        let (compiled, statistics) = run(true);
        let (interpreted, _) = run(false);
        assert_eq!(interpreted, 3 * (999 * 1000 / 2));
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every send stayed in machine code");
            assert!(
                statistics.compiled_calls >= 1000,
                "`run` calls `make:` through its cell: {}",
                statistics.compiled_calls
            );
            assert_eq!(
                statistics.leaf_calls, 0,
                "every frame object and closure is bumped inline, its site filled before"
            );
        }
    }
}

/// A hundred numbers summed by a block `do:` sends `value:` to, each
/// element in turn: `run` makes the block, which keeps its sum in an
/// `Array` it was handed as a copied value, and calls `do:`, whose loop
/// calls the block.
const SUMMED: &str = indoc! {"
    class Subject = Object new (
      |
        numbers = Array new: 100.
      |
    ) (
      public fill = (
        |
          index ::= 0.
        |
        [index < 100] whileTrue: [
          index:: index + 1.
          numbers at: index put: index.
        ].
        ^index.
      )
      public run = (
        |
          sum = Array new: 1.
        |
        sum at: 1 put: 0.
        numbers do: [:each | sum at: 1 put: (sum at: 1) + each].
        ^sum at: 1.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block a compiled `do:` sends `value:` is called as a method is,
    /// through the closure stub its cell names, and runs as a compiled
    /// call: by the third run the loop over the elements leaves machine
    /// code at no send.
    // spec: vm.machine.machine-entry-rows
    fn a_closure_value_runs_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(SUMMED, lowering);
            interpreter.set_jit_enabled(jit);
            interpreter.set_jit_counting(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            assert_eq!(send_unary(&mut interpreter, &subject, "fill"), 100);
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
                statistics = since(interpreter.jit_statistics(), before);
            }
            statistics
        };
        let statistics = run(true);
        let _ = run(false);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every `value:` stayed in machine code");
            assert!(
                statistics.compiled_calls >= 100,
                "`do:` calls the block through its cell: {}",
                statistics.compiled_calls
            );
        }
    }
}

/// `find:` returns out of the block `do:` sends `value:` with `^`, once
/// per element `run` looks for: the home, `find:`, lies in the stretch
/// `run` was entered at, with only `do:` between it and the block.
const FOUND: &str = indoc! {"
    class Subject = Object new (
      |
        numbers = Array new: 100.
      |
    ) (
      public fill = (
        |
          index ::= 0.
        |
        [index < 100] whileTrue: [
          index:: index + 1.
          numbers at: index put: index.
        ].
        ^index.
      )
      find: target = (
        numbers do: [:each | each = target ifTrue: [^each]].
        ^0.
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          index:: index + 1.
          sum:: sum + (self find: index).
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A `^` out of the block a compiled `do:` calls is cut by machine
    /// code: by the third run every one of the hundred returns pops `do:`
    /// and the block and returns from `find:` into `run` with no exit,
    /// each a cut, and the depth count ends where it began.
    // spec: vm.machine.cut-pops-as-returns-pop
    fn a_non_local_return_out_of_do_cuts_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(FOUND, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            assert_eq!(send_unary(&mut interpreter, &subject, "fill"), 100);
            let depth = interpreter.enter(|mutator| mutator.heap().counted_depth());
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
                statistics = since(interpreter.jit_statistics(), before);
            }
            assert_eq!(
                interpreter.enter(|mutator| mutator.heap().counted_depth()),
                depth,
                "every frame the returns popped left the count"
            );
            statistics
        };
        let statistics = run(true);
        let _ = run(false);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.exits, 0, "no return left machine code");
            assert_eq!(statistics.cuts, 100, "every return was cut");
        }
    }
}

/// A home an interpreted frame's send called through the call stub: `run`,
/// sent once, stays interpreted -- the backward jumps' trigger set past
/// its loop -- and calls `find:`, compiled at its second
/// entry, through the call stub, so that each later `^` out of `do:` is
/// cut into the call stub, which hands the value to `run`'s send as
/// `find:`'s return would.
// spec: vm.machine.return-address-slot
// spec: vm.machine.cut-pops-as-returns-pop
#[test]
fn a_non_local_return_into_an_interpreted_caller_cuts_into_the_call_stub() {
    let (mut interpreter, class) = load_with(FOUND, Lowering::Optimized);
    interpreter.set_jit_compile_at_back_jump(u32::MAX);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(send_unary(&mut interpreter, &subject, "fill"), 100);
    let depth = interpreter.enter(|mutator| mutator.heap().counted_depth());
    let before = interpreter.jit_statistics();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
    let statistics = since(interpreter.jit_statistics(), before);
    assert_eq!(
        interpreter.enter(|mutator| mutator.heap().counted_depth()),
        depth,
        "every frame the returns popped left the count"
    );
    if !a_stress_mode_is_on() {
        assert!(
            statistics.called_entries >= 90,
            "`run` calls `find:` through the call stub: {}",
            statistics.called_entries
        );
        assert!(
            statistics.cuts >= 90,
            "the returns into `run` are cut: {}",
            statistics.cuts
        );
    }
}

/// `findSeven` returns out of the block `do:` sends `value:`: sent from
/// the host, it is the frame the run loop pushes and, once compiled,
/// enters machine code at, so that its `^` is cut to the stretch's entry
/// frame and returns through the entry stub.
const SEVEN: &str = indoc! {"
    class Subject = Object new (
      |
        numbers = {1. 2. 3. 4. 5. 6. 7. 8. 9. 10}.
      |
    ) (
      public findSeven = (
        numbers do: [:each | each = 7 ifTrue: [^each]].
        ^0.
      )
    ) : ()
"};

/// A home the run loop entered machine code at is cut to as well: the cut
/// divorces it and takes its count off as its return would, the entry
/// stub adds the count back for the run loop's pop, and the depth count
/// ends where it began.
// spec: vm.machine.cut-pops-as-returns-pop
#[test]
fn a_non_local_return_to_the_entry_frame_is_cut() {
    let (mut interpreter, class) = load_with(SEVEN, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let depth = interpreter.enter(|mutator| mutator.heap().counted_depth());
    for _ in 0..3 {
        assert_eq!(send_unary(&mut interpreter, &subject, "findSeven"), 7);
    }
    let before = interpreter.jit_statistics();
    for _ in 0..5 {
        assert_eq!(send_unary(&mut interpreter, &subject, "findSeven"), 7);
    }
    let statistics = since(interpreter.jit_statistics(), before);
    assert_eq!(
        interpreter.enter(|mutator| mutator.heap().counted_depth()),
        depth,
        "the cut and the entry stub left the count as they found it"
    );
    if !a_stress_mode_is_on() {
        assert_eq!(
            statistics.machine_entries, 5,
            "each send enters at the push"
        );
        assert_eq!(statistics.exits, 0, "no return left machine code");
        assert_eq!(statistics.cuts, 5, "every return was cut");
    }
}

/// `scan`, sent once, stays interpreted, and its `value:` calls the
/// block, compiled at its second entry, through the closure call stub.
const INTERPRETED_VALUE: &str = indoc! {"
    class Subject = Object new () (
      public scan = (
        |
          check = [:each | each = 30 ifTrue: [^each]. 0].
          index ::= 0.
        |
        [index < 50] whileTrue: [
          index:: index + 1.
          check value: index.
        ].
        ^0.
      )
    ) : ()
"};

/// A `^` from a block an interpreted `value:` called is not cut: its
/// return address lies in the closure call stub, so its home -- the
/// interpreted sender -- runs no machine code to resume, and the block
/// exits so that the interpreter's unwinder returns from `scan`.
#[test]
fn a_non_local_return_from_a_block_an_interpreted_value_called_exits() {
    let (mut interpreter, class) = load_with(INTERPRETED_VALUE, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    assert_eq!(send_unary(&mut interpreter, &subject, "scan"), 30);
    let statistics = since(interpreter.jit_statistics(), before);
    if !a_stress_mode_is_on() {
        assert!(
            statistics.called_entries > 0,
            "the interpreted `value:` calls the compiled block"
        );
        assert_eq!(statistics.cuts, 0, "the return is not cut");
        assert!(statistics.exits >= 1, "the return exits");
    }
}

/// A loop of block literals, whose blocks the reference lowering
/// activates, each sent `value` by a `SendInlinable` of `run` itself, and
/// so exempt from the depth count; each reads `count`, a local of `run`,
/// in machine code, then sends `<` or `+` from an uncached site, which
/// leaves machine code.
const LOOP_OF_EXEMPT_BLOCKS: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          count ::= 0.
        |
        [count < 5] whileTrue: [count:: count + 1].
        ^count.
      )
    ) : ()
"};

/// A block the interpreter's `SendInlinable` calls in machine code,
/// exempt from the depth count, and whose code leaves machine code at
/// its first send, is materialized exempt: the interpreter's pop of its frame takes
/// nothing off the count, which ends where it began.
// spec: vm.machine.depth-count-agrees
#[test]
fn an_exit_inside_an_exempt_closure_call_materializes_it_exempt() {
    let (mut interpreter, class) = load_with(LOOP_OF_EXEMPT_BLOCKS, Lowering::Reference);
    interpreter.set_stress(StressMode::CompileEarly, true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let depth = interpreter.enter(|mutator| mutator.heap().counted_depth());
    let before = interpreter.jit_statistics();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5);
    let statistics = since(interpreter.jit_statistics(), before);
    assert_eq!(
        interpreter.enter(|mutator| mutator.heap().counted_depth()),
        depth,
        "the exempt frames left the count as they found it"
    );
    if the_stress_mode_compact_code_is_on() {
        return;
    }
    assert!(
        statistics.called_entries > 0,
        "the loop's blocks are called in machine code"
    );
    assert!(
        statistics.materialized_frames > 0,
        "an exit materialized a called block's frame"
    );
}

/// Every quick method that activates a block, sent blocks held in locals
/// -- which no lowering inlines -- of no parameter and of one, reading a
/// copied value: `ifTrue:`, `ifFalse:`, `ifTrue:ifFalse:`, `and:`,
/// `or:`, which hand a block nothing, and `ifNotNil:`, `ifNil:ifNotNil:`
/// and `ifNotNil:ifNil:`, which hand a block of one parameter the
/// receiver.
const SHAPES: &str = indoc! {"
    class Subject = Object new () (
      shapes: index = (
        |
          base = index * 2.
          none = [base].
          other = [base + 3].
          one = [:value | value + base].
          truth = [index > 50].
          even = index \\\\ 2 = 0.
        |
        ^(true ifTrue: none) + (false ifFalse: other) + (even ifTrue: none ifFalse: other)
          + ((even and: truth) ifTrue: [1] ifFalse: [0])
          + ((even or: truth) ifTrue: [1] ifFalse: [0]) + (index ifNotNil: one)
          + (index ifNotNil: none) + (index ifNil: none ifNotNil: one)
          + (index ifNotNil: none ifNil: one) + (index ifNil: one ifNotNil: none)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self shapes: index).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block a quick method activates is called by a closure stub, its
    /// frame shifted past all the send's slots: by the
    /// third run no send of `SHAPES` leaves machine code, and every one
    /// answers what the interpreter's does.
    fn every_block_a_quick_method_activates_runs_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(SHAPES, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut answer = 0;
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                answer = send_unary(&mut interpreter, &subject, "run");
                statistics = since(interpreter.jit_statistics(), before);
            }
            (answer, statistics)
        };
        let (compiled, statistics) = run(true);
        let (interpreted, _) = run(false);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every block is called in machine code");
        }
    }
}

/// A block only `ifNotNil:` activates, which the interpreter pushes above
/// its sender's window and never calls (`jit::called_closure`).
#[cfg(debug_assertions)]
const CULLED: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (index ifNotNil: [:value | value + 1]).
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A full collection frees the id of `CULLED`'s block, which nothing
/// names between runs, and the next run mints it again: the first push of
/// the block after it, the interpreter's once its closure stub found no
/// row, records the block's machine entry under the new id, so that the
/// run after it calls the block in machine code at every send.
#[cfg(debug_assertions)]
// spec: vm.machine.code-ids-read-from-sites
#[test]
fn a_culled_blocks_row_is_recorded_again_after_a_full_collection() {
    let (mut interpreter, class) = load_with(CULLED, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..3 {
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
    }
    interpreter.collect_now();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
    let before = interpreter.jit_statistics();
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 5050);
    let statistics = since(interpreter.jit_statistics(), before);
    if !a_stress_mode_is_on() {
        assert_eq!(
            statistics.send_exits, 0,
            "every `ifNotNil:` calls the block in machine code"
        );
    }
}

/// `assign` sends `ifNotNil:`, whose method in `Object` is the quick
/// method `^<parameter> cull: self`, as a setter: `ifNotNil:: [...]`'s
/// value is the setter's argument slot, the block, whatever `ifNotNil:`
/// answers (`compiler::lower`'s `lower_setter_assign`). The block takes
/// one argument, which `cull:` makes the receiver: never in the slot the
/// assignment's value is read from. `run` answers 1 for each block
/// `assign` answers, which answers 1 for its receiver.
const CULLED_BY_A_SETTER: &str = indoc! {"
    class Subject = Object new () (
      assign = (
        ^ifNotNil:: [:value | value == self ifTrue: [1] ifFalse: [-2]]
      )
      public run = (
        |
          index ::= 0.
          sum ::= 0.
          last
        |
        [index < 100] whileTrue: [
          last:: self assign.
          sum:: sum + (last == self ifTrue: [-1000] ifFalse: [last value: self]).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A setter send `ifNotNil:: [...]` that the closure stub of `cull:`
    /// serves answers the block as the assignment's value, as the
    /// interpreter's does, whose push of a culled block lands above the
    /// sender's window: the stub places the block's frame past the send's
    /// slots, so that the receiver it hands the block as its argument
    /// lands in none of them. The reference lowering's sends are
    /// uncached, so no stub serves them there; its outcome is held to the
    /// interpreter's all the same.
    fn a_setter_send_culled_in_machine_code_keeps_its_value(lowering) {
        let (mut interpreted, interpreted_class) = load_with(CULLED_BY_A_SETTER, lowering);
        interpreted.set_jit_enabled(false);
        let interpreted_subject =
            expect_ok(interpreted.instantiate(&interpreted_class, &[]), "instantiate");
        let expected = send_unary(&mut interpreted, &interpreted_subject, "run");
        assert_eq!(expected, 100, "the interpreter answers the block's value");
        let (mut interpreter, class) = load_with(CULLED_BY_A_SETTER, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
        }
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), expected);
        let statistics = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "the setter sends");
            assert_eq!(
                statistics.send_exits, 0,
                "every `ifNotNil:` is served by the closure stub"
            );
            assert!(
                statistics.compiled_calls >= 100,
                "every culled block is a compiled call"
            );
        }
    }
}

/// `make:` makes a closure, and `churn` registers bodies of its own --
/// each of its methods and blocks -- after a full collection freed the
/// ids of `make:`'s body and block, which nothing names once the closures
/// are gone.
#[cfg(debug_assertions)]
const CODE_IDS: &str = indoc! {"
    class Subject = Object new () (
      make: value = (
        ^[value + 1]
      )
      public run = (
        |
          index ::= 0.
          last
        |
        [index < 10] whileTrue: [
          last:: self make: index.
          index:: index + 1.
        ].
        ^last value.
      )
      first = (
        ^[:number | number * 3]
      )
      second = (
        ^[:left :right | left * right]
      )
      third = (
        ^[:number | number - 5]
      )
      fourth = (
        ^[nil]
      )
      public churn = (
        ^(self first value: 1) + (self second value: 2 value: 3) + (self third value: 4)
          + (self fourth value isNil ifTrue: [1] ifFalse: [2])
      )
    ) : ()
"};

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A compiled `MakeClosure` names its body and its block by the ids
    /// the heap has for them now, not the ones it had when its site was
    /// first filled: a full collection frees the ids nothing names, and
    /// the bodies `churn` runs take them, but the closures `run` makes
    /// after it still run `make:`'s block.
    // spec: vm.compiler.code-id-cache-current
    // spec: vm.machine.code-ids-kept-with-code
    fn a_full_collection_keeps_a_compiled_closures_code_id(lowering) {
        let (mut interpreter, class) = load_with(CODE_IDS, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 10);
        interpreter.collect_now();
        assert_eq!(send_unary(&mut interpreter, &subject, "churn"), 3 + 6 - 1 + 1);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 10);
    }
}

/// `make:`, which makes a closure and sends after it, so that the
/// interpreter stores a later program counter than the `MakeClosure`'s,
/// and `nest:`, whose block makes a closure in turn, whose frame's home is
/// `nest:`'s: called from a loop, so that both bodies and the outer block
/// run in machine code by the last round, whose closures `run` answers.
const DIVORCED: &str = indoc! {"
    class Subject = Object new () (
      make: value = (
        |
          block = [value + 1].
        |
        self touch: value.
        ^block
      )
      nest: value = (
        ^[[value + 2]]
      )
      touch: value = (
        ^value
      )
      public run = (
        |
          index ::= 0.
          made
          nested
        |
        [index < 10] whileTrue: [
          made:: self make: index.
          nested:: (self nest: index) value.
          index:: index + 1.
        ].
        ^{made. nested}.
      )
    ) : ()
"};

/// The frame objects `DIVORCED`'s closures keep, each described by what
/// its divorce left -- its program counter, whether it is continuable,
/// running or has a sender, its kind and receiver -- and its home's, with
/// the JIT on or off, and what the JIT did meanwhile.
///
/// The program counter is left out under a stress mode that holds the
/// safepoint request: the interpreter stores the one it goes on at when
/// it takes a safepoint at a return, which machine code, polling at its
/// backward jumps and its calls' prologues alone, never takes there, so
/// that the counter a returned frame records depends on when a safepoint
/// fell, with the JIT on as off.
fn divorced_frames(lowering: Lowering, jit: bool) -> (Vec<String>, JitStatistics) {
    let (mut interpreter, class) = load_with(DIVORCED, lowering);
    interpreter.set_jit_enabled(jit);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let closures = expect_ok(
        interpreter.send(&subject, Symbol::intern("run"), &[]),
        "run",
    );
    let statistics = since(interpreter.jit_statistics(), before);
    let described = interpreter.enter(|mutator| {
        let heap = mutator.heap();
        let array = mutator.fetch(&closures).as_object().expect("an Array");
        let describe = |frame| {
            let record = heap.frame_record(frame);
            let kind = match &record.kind {
                ns_runtime::FrameKind::Method(method) => method.selector.to_string(),
                ns_runtime::FrameKind::Closure(_) => "block".to_owned(),
                _ => "other".to_owned(),
            };
            let program_counter = if a_stress_mode_polls_out() {
                "-".to_owned()
            } else {
                record.program_counter.to_string()
            };
            format!(
                "{kind} at {program_counter} uncontinuable {} running {} sender {} receiver {}",
                record.uncontinuable,
                heap.frame_activation(frame).is_some(),
                record.sender.is_some(),
                heap.describe(record.receiver),
            )
        };
        (0..2)
            .flat_map(|index| {
                let closure = heap
                    .array_element(array, index)
                    .and_then(|element| element.as_object())
                    .expect("a closure");
                let frame = heap
                    .closure_captured_frame(closure)
                    .expect("a captured frame");
                let home = heap.frame_home(frame).map_or("no home".to_owned(), |home| {
                    format!("home {}", describe(home))
                });
                [describe(frame), home]
            })
            .collect()
    });
    (described, statistics)
}

ns_runtime::for_each_lowering! {
    /// A compiled callee that makes a closure -- its frame reified by its
    /// `MakeClosure` in machine code -- and returns by `ret` leaves its
    /// frame object divorced as the interpreter's pop leaves it: at the
    /// program counter the interpreter stored last, uncontinuable, married
    /// to nothing and without a sender; and a block's frame, reified in
    /// machine code too, has the home the interpreter's has.
    // spec: vm.machine.exited-frame-returns-through-loop
    fn a_compiled_closures_frame_is_divorced_as_the_interpreter_divorces_it(lowering) {
        let (compiled, statistics) = divorced_frames(lowering, true);
        let (interpreted, _) = divorced_frames(lowering, false);
        assert_eq!(compiled, interpreted);
        assert_eq!(compiled.len(), 4);
        assert!(
            compiled[0].starts_with("make: at ")
                && compiled[0].contains("uncontinuable true running false sender false"),
            "{compiled:?}"
        );
        assert_eq!(compiled[1], "no home");
        assert!(compiled[2].starts_with("block at "), "{compiled:?}");
        assert!(compiled[3].starts_with("home nest: at "), "{compiled:?}");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                statistics.called_entries > 0,
                "an interpreted send called a compiled body"
            );
        }
    }
}

/// Locals a block reaches by reference in the frame of the body that
/// made it -- under the optimized lowering a fallback block of an inlined
/// `ifTrue:`, which `Yes` and `Later` are sent since they are no Boolean,
/// and under the reference lowering every captured local: a block one
/// frame out and one two frames out, their creator running -- a method,
/// and a block a closure stub laid past its send's slots; and a block
/// `Later` keeps and runs once its creator has returned, its frame
/// divorced; each reaching a temporary and an argument. `sumShifted:` has
/// a loop of its own around the `do:` it inlines, so that its running
/// frame switches into the copy that eliminates the blocks: the stress mode
/// `COMPACT_CODE` frees every copy no frame runs within a few safepoints,
/// before another call could enter it.
const OUTER_LOCALS: &str = indoc! {"
    class Subject = Object new (
      |
        yes = Yes new.
        later = Later new.
      |
    ) (
      class Yes = Object new () (
        public ifTrue: block = (
          ^block value.
        )
      )
      class Later = Object new (
        |
          kept ::= nil.
        |
      ) (
        public ifTrue: block = (
          kept:: block.
          ^nil.
        )
        public run = (
          ^kept value.
        )
      )
      countUpTo: limit = (
        |
          count ::= 0.
          index ::= 0.
        |
        [index < limit] whileTrue: [
          yes ifTrue: [count:: count + index].
          yes ifTrue: [yes ifTrue: [count:: count + 1]].
          index:: index + 1.
        ].
        ^count.
      )
      keepFrom: start = (
        |
          count ::= start.
        |
        later ifTrue: [
          count:: count + start + 1.
          count.
        ].
        ^start.
      )
      sumShifted: numbers = (
        |
          total ::= 0.
          round ::= 0.
        |
        [round < 4] whileTrue: [
          numbers do: [:each |
            |
              local ::= each.
            |
            yes ifTrue: [local:: local + each + 1].
            total:: total + local.
          ].
          round:: round + 1.
        ].
        ^total.
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          total:: total + (self countUpTo: 10) + (self sumShifted: {index. 2. 3}).
          self keepFrom: index.
          total:: total + later run + later run.
          index:: index + 1.
        ].
        ^total.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `LoadOuterLocal` and `StoreOuterLocal` run in machine code, on a
    /// creator's frame still on the activation stack and on one divorced
    /// into its frame object alike: by the third run no exit leaves
    /// machine code under the optimized lowering, whose fallback blocks
    /// are the only ones reading by reference, and both lowerings answer
    /// what the interpreter does.
    // spec: vm.machine.outer-local-at-its-frame
    fn outer_locals_run_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(OUTER_LOCALS, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut answer = 0;
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                answer = send_unary(&mut interpreter, &subject, "run");
                statistics = since(interpreter.jit_statistics(), before);
            }
            (answer, statistics)
        };
        let (compiled, statistics) = run(true);
        let (interpreted, _) = run(false);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.send_exits, 0, "every block is called in machine code");
        }
    }
}

/// An exit at one point after another of code that eliminated blocks
/// naming their frame's registers by reference, one of them made inside
/// another, whose scope then runs a block with no closure yet: the exit
/// makes the closures, the frames that made such blocks stay on the stack
/// marked to retain their registers, and the answers are the interpreter's.
#[cfg(debug_assertions)]
// spec: vm.machine.optimized-frame-is-interpreters
// spec: vm.machine.eliminated-block-made-once
#[test]
fn an_exit_makes_the_blocks_that_name_their_frame_by_reference() {
    let exiting =
        |interpreter: &mut Interpreter| interpreter.set_stress(StressMode::ForceDeopts, true);
    let (compiled, statistics, _) =
        run_optimized_early_configured(OUTER_LOCALS, Lowering::Optimized, true, 6, exiting);
    let (interpreted, _, _) =
        run_optimized_early_configured(OUTER_LOCALS, Lowering::Optimized, false, 6, |_| ());
    assert_eq!(compiled, interpreted);
    assert!(statistics.materialized_blocks > 0, "{statistics:?}");
}

/// A recursion whose base case returns from an inlined `ifTrue:`: under
/// the optimized lowering the conditional's fallback makes the arm's
/// closure, for a receiver that is no Boolean, and every receiver here is
/// one.
const RECURSION: &str = indoc! {"
    class Subject = Object new () (
      fib: count = (
        count < 2 ifTrue: [^1].
        ^(self fib: count - 1) + (self fib: count - 2)
      )
      public run = (
        ^self fib: 15
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A body with an inlined conditional compiles lean -- no reifying
    /// prologue, no program counter stored at its sends, no test of the
    /// reified word at its returns -- and its Boolean path never transfers
    /// into the twin, so that no twin is compiled: the closure the
    /// conditional's fallback makes costs only the path that makes it.
    fn a_conditional_costs_its_boolean_path_no_reification(lowering) {
        let (mut interpreter, class) = load_with(RECURSION, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let mut statistics = interpreter.jit_statistics();
        for _ in 0..3 {
            let before = interpreter.jit_statistics();
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 987);
            statistics = since(interpreter.jit_statistics(), before);
        }
        let selector = Symbol::intern("fib:");
        let reifies = interpreter.jit_body_reifies(&class, MethodSide::Instance, selector);
        let twin = interpreter.jit_twin_offset(&class, MethodSide::Instance, selector);
        // The reference lowering inlines no conditional: its `ifTrue:` is a
        // send of a real closure, which every activation makes. The stress mode
        // `COMPACT_CODE` may have freed `fib:`'s code by the end of the run.
        if lowering == Lowering::Optimized {
            assert_eq!(twin, None, "no transfer compiled its twin");
            assert_eq!(statistics.compiled_twins, 0);
            if !a_stress_mode_is_on() {
                assert_eq!(reifies, Some(false), "`fib:` is compiled lean");
                assert_ran_in_machine_code(&statistics, "run");
            }
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A conditional sent to a receiver that is no Boolean -- `Yes`'s and
    /// `Later`'s `ifTrue:` -- transfers its frame into the body's twin at
    /// the fallback's `MakeClosure`, which spends no exit: the twin is
    /// compiled once, at the first transfer, the later runs make no exit
    /// but a safepoint's, and both lowerings answer what the interpreter
    /// does.
    // spec: vm.machine.fallback-closure-as-interpreter
    fn a_conditional_sent_to_a_non_boolean_runs_in_the_twin(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(OUTER_LOCALS, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut answers = Vec::new();
            let mut runs = Vec::new();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                answers.push(send_unary(&mut interpreter, &subject, "run"));
                runs.push(since(interpreter.jit_statistics(), before));
            }
            let twin = interpreter.jit_twin_offset(
                &class,
                MethodSide::Instance,
                Symbol::intern("countUpTo:"),
            );
            (answers, runs, twin)
        };
        let (compiled, runs, twin) = run(true);
        let (interpreted, _, _) = run(false);
        assert_eq!(compiled, interpreted);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(twin.is_some(), "`countUpTo:`'s transfer compiled its twin");
            assert!(runs[0].compiled_twins + runs[1].compiled_twins > 0);
            assert_eq!(runs[2].compiled_twins, 0, "each twin is compiled once");
            assert_ran_in_machine_code(&runs[2], "run");
            assert_eq!(runs[2].abandoned_bodies, 0);
        }
    }
}

/// A resumable exception signalled under a compiled `on:do:`: `signal`'s
/// mirror send exits and materializes the frames below it, the handler
/// search reifies the `on:do:` frame that exit left stopped in machine
/// code, and `resume:` returns through the protected block into it.
const RESUMED_HANDLER: &str = indoc! {"
    class Subject = Object new () (
      warn = (
        ^(Exception signal) + 1
      )
      guarded = (
        ^[self warn + 2] on: Exception do: [:e | e resume: 5]
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 20] whileTrue: [
          total:: total + self guarded.
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A frame the interpreter reified -- the `on:do:` frame the handler
    /// search reifies -- goes on in machine code only in its body's twin,
    /// compiled for it though `on:do:` makes no closure, so that its return
    /// divorces the frame as the interpreter's pop would: the twin is
    /// compiled once, the frame is resumed in machine code, no body is
    /// abandoned, and both lowerings answer what the interpreter does.
    // spec: vm.machine.reify-only-in-twin
    fn a_frame_the_handler_search_reified_resumes_in_the_twin(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(RESUMED_HANDLER, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut answers = Vec::new();
            let mut runs = Vec::new();
            for _ in 0..3 {
                let before = interpreter.jit_statistics();
                answers.push(send_unary(&mut interpreter, &subject, "run"));
                runs.push(since(interpreter.jit_statistics(), before));
            }
            let closure_class = interpreter.enter(|mutator| {
                let class = mutator.builtin_class(ns_runtime::BuiltinClass::Closure);
                mutator.stash(Value::object(class))
            });
            let twin = interpreter.jit_twin_offset(
                &closure_class,
                MethodSide::Instance,
                Symbol::intern("on:do:"),
            );
            (answers, runs, twin)
        };
        let (compiled, runs, twin) = run(true);
        let (interpreted, _, _) = run(false);
        assert_eq!(compiled, interpreted);
        assert_eq!(compiled[0], 20 * 8);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                twin.is_some(),
                "the reified `on:do:` frame, which makes no closure, went on in its twin"
            );
            assert_eq!(runs[2].compiled_twins, 0, "each twin is compiled once");
            assert!(runs[2].resumed_entries > 0, "frames resumed in machine code");
            assert_eq!(runs[2].abandoned_bodies, 0);
        }
    }
}

/// `make:` makes six closures, so that its twin, which reifies its frame
/// and allocates each closure inline, is several times its lean body,
/// which only transfers at each `MakeClosure`; `run` makes no closure.
const TWIN_TOO_LARGE: &str = indoc! {"
    class Subject = Object new () (
      make: x = (
        | first second third fourth fifth sixth |
        first:: [x].
        second:: [x + 1].
        third:: [x + 2].
        fourth:: [x + 3].
        fifth:: [x + 4].
        sixth:: [x + 5].
        ^x
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 20] whileTrue: [
          total:: total + (self make: index).
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A body whose twin the zone could not hold even empty is refused for
    /// good at the exit its transfer makes (`refuse_for_its_twin`): the
    /// zone is sized to end where a first interpreter placed `make:`'s
    /// twin, right after its lean body, so that the lean body fits and the
    /// twin does not. The lean body is compiled and transfers once; the
    /// body is then refused, its code freed, nothing abandoned, and no
    /// later run compiles it or a twin again -- though an abandoned body
    /// would be revived after one interpreted entry here -- while every
    /// run answers what the interpreter does.
    fn a_body_whose_twin_is_too_large_is_refused_for_good(lowering) {
        let make = Symbol::intern("make:");
        let (mut probe, probe_class) = load_with(TWIN_TOO_LARGE, lowering);
        assert_eq!(run(&mut probe, &probe_class), 190);
        let lean = probe.jit_body_offset(&probe_class, MethodSide::Instance, make);
        let twin = probe.jit_twin_offset(&probe_class, MethodSide::Instance, make);
        let (mut interpreted, interpreted_class) = load_with(TWIN_TOO_LARGE, lowering);
        interpreted.set_jit_enabled(false);
        let expected = run(&mut interpreted, &interpreted_class);
        let checked = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        let zone_bytes = match (lean, twin) {
            (Some(lean), Some(twin)) if checked => {
                assert!(lean < twin, "the twin follows its lean body");
                usize::try_from(twin).expect("small")
            }
            _ => 1 << 20,
        };
        let (mut interpreter, class) = load_with(TWIN_TOO_LARGE, lowering);
        interpreter.set_jit_zone_bytes(zone_bytes);
        interpreter.set_jit_revival_entries(1);
        let mut runs = Vec::new();
        for _ in 0..3 {
            let before = interpreter.jit_statistics();
            assert_eq!(run(&mut interpreter, &class), expected);
            runs.push(since(interpreter.jit_statistics(), before));
            if checked {
                assert_eq!(
                    interpreter.jit_body_offset(&class, MethodSide::Instance, make),
                    None,
                    "the refused body's code is freed and never compiled again"
                );
                assert_eq!(
                    interpreter.jit_twin_offset(&class, MethodSide::Instance, make),
                    None
                );
            }
        }
        assert_eq!(expected, 190);
        if checked {
            assert!(runs[0].compiled_bodies >= 1, "the lean body is compiled");
            assert!(runs[0].exits >= 1, "its transfer exits");
            assert!(runs[0].refused_bodies >= 1, "the body is refused");
            for (index, done) in runs.iter().enumerate() {
                assert_eq!(done.compiled_twins, 0, "run {index} compiles no twin");
                assert_eq!(done.abandoned_bodies, 0, "run {index} abandons nothing");
                assert_eq!(done.revived_bodies, 0, "run {index} revives nothing");
            }
        }
    }
}

/// Simultaneous slot clauses whose ends force seven futures a turn: two
/// for each `Cycle`, whose `first` holds `second`'s future unforced; one
/// for `Assigned`, whose `second` writes `first`, so that the end then
/// finds a value there; two for `thrice:`'s temporaries.
const SIMULTANEOUS: &str = indoc! {"
    class Subject = Object new () (
      class Cycle = Object new (
        ||
          public first = {second}.
          public second = 2.
        ||
      ) ()
      class Assigned = Object new (
        ||
          public second = first:: 5.
          public first ::= 1.
        ||
      ) ()
      thrice: number = (
        ||
          doubled = {half. number * 2}.
          half = number.
        ||
        ^(doubled at: 2) + half.
      )
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 10] whileTrue: [
          total:: total + Cycle new second + Cycle new first size.
          total:: total + Assigned new first + (self thrice: index).
          index:: index + 1.
        ].
        ^total.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `MakeFuture` and `ResolveFuture` run in machine code, and so does
    /// the forcing of every future: `ResolveFuture` calls the future's
    /// `resolve` as a compiled send, so that by the fifth run, once `run`
    /// and `resolve` are compiled, no exit leaves machine code under the
    /// optimized lowering but a safepoint's, and no body is abandoned.
    /// Both lowerings answer what the interpreter does; the reference
    /// lowering's uncached sends exit, so that only the optimized one
    /// runs the forcings without an exit.
    fn simultaneous_slots_run_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(SIMULTANEOUS, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let mut answer = 0;
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..5 {
                let before = interpreter.jit_statistics();
                answer = send_unary(&mut interpreter, &subject, "run");
                statistics = since(interpreter.jit_statistics(), before);
            }
            (answer, statistics)
        };
        let (compiled, statistics) = run(true);
        let (interpreted, _) = run(false);
        assert_eq!(compiled, interpreted);
        assert_eq!(compiled, 215);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(statistics.abandoned_bodies, 0, "no body is abandoned");
        }
    }
}

/// A slot clause whose first slot's block answers the second slot's
/// future, unresolved, so that the clause's end forcing `first` meets a
/// future of a future, instantiated more often per run than a body's exit
/// budget allows exits.
const ALIASING: &str = indoc! {"
    class Subject = Object new () (
      class Alias = Object new (
        ||
          public first = second.
          public second = 2.
        ||
      ) ()
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          total:: total + Alias new first.
          index:: index + 1.
        ].
        ^total.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A future whose computation answers another, unresolved future is
    /// resolved in machine code: `resolve` takes the inner future over
    /// through leaf-safe mirror rows, so it never exits, and so its exit
    /// budget is never spent and it stays compiled however many such
    /// clauses run. Over five runs of a hundred instances each, no body is
    /// abandoned, and the last run exits only at safepoints.
    fn a_future_of_a_future_resolves_without_an_exit(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(ALIASING, lowering);
            interpreter.set_jit_enabled(jit);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let first = interpreter.jit_statistics();
            let mut answer = 0;
            let mut statistics = interpreter.jit_statistics();
            for _ in 0..5 {
                let before = interpreter.jit_statistics();
                answer = send_unary(&mut interpreter, &subject, "run");
                statistics = since(interpreter.jit_statistics(), before);
            }
            (answer, statistics, since(interpreter.jit_statistics(), first))
        };
        let (compiled, statistics, overall) = run(true);
        let (interpreted, _, _) = run(false);
        assert_eq!(compiled, interpreted);
        assert_eq!(compiled, 200);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_ran_in_machine_code(&statistics, "run");
            assert_eq!(overall.abandoned_bodies, 0, "no body is abandoned");
        }
    }
}

/// A local of `prepare` that two blocks `Later` keeps write and read once
/// `prepare` has returned, its frame divorced: the optimized lowering's
/// fallback blocks of an inlined `ifTrue:`, which reach it by reference.
#[cfg(debug_assertions)]
const DIVORCED_HOLDER: &str = indoc! {"
    class Subject = Object new (
      |
        writer = Later new.
        reader = Later new.
      |
    ) (
      class Later = Object new (
        |
          kept ::= nil.
        |
      ) (
        public ifTrue: block = (
          kept:: block.
          ^nil.
        )
        public run = (
          ^kept value.
        )
      )
      public prepare = (
        |
          held ::= nil.
        |
        writer ifTrue: [
          held:: Array new: 5.
          held at: 1 put: 42.
          0.
        ].
        reader ifTrue: [(held at: 1) + held size].
        ^0.
      )
      public write = (
        ^writer run.
      )
      public read = (
        ^reader run.
      )
    ) : ()
"};

/// A store machine code makes of a young array into a register of a
/// divorced frame object, which is old, remembers the frame object, as
/// `Heap::frame_set_local`'s barrier does: the scavenge after it finds the
/// array through the remembered frame, and it reads back as written. A
/// store that missed the barrier leaves the frame naming nursery memory
/// the scavenge vacated.
#[cfg(debug_assertions)]
// spec: vm.heap.frame-copies-remembered
// spec: vm.machine.outer-local-at-its-frame
#[test]
fn an_outer_store_into_an_old_divorced_frame_remembers_it() {
    let (mut interpreter, class) = load_with(DIVORCED_HOLDER, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    assert_eq!(send_unary(&mut interpreter, &subject, "prepare"), 0);
    for _ in 0..3 {
        assert_eq!(send_unary(&mut interpreter, &subject, "write"), 0);
        assert_eq!(send_unary(&mut interpreter, &subject, "read"), 47);
    }
    // A full collection between entries compacts both generations into the
    // old space: the frame object is old from here on, and remembered by
    // nothing.
    interpreter.collect_now();
    let before = interpreter.jit_statistics();
    assert_eq!(send_unary(&mut interpreter, &subject, "write"), 0);
    let statistics = since(interpreter.jit_statistics(), before);
    interpreter.scavenge_now();
    assert_eq!(send_unary(&mut interpreter, &subject, "read"), 47);
    if !a_stress_mode_is_on() {
        assert_ran_in_machine_code(&statistics, "write");
        assert!(
            statistics.leaf_calls >= 1,
            "the store that remembered the frame object"
        );
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// `OUTER_LOCALS` with every safepoint suspending the run's
    /// activations into their frame objects and resuming only the top
    /// one: a creator below the running block is suspended, its married
    /// word the negative `SmallInteger` of its side-table row, and its
    /// registers lie in the `Array` that row names, where the outer-local
    /// templates' leaf reads and writes them as the interpreter's
    /// `frame_local` does -- never on the activation stack, which the word
    /// does not name.
    // spec: vm.machine.outer-local-at-its-frame
    fn outer_locals_reach_a_suspended_creator(lowering) {
        let run = |jit: bool| {
            let (mut interpreter, class) = load_with(OUTER_LOCALS, lowering);
            interpreter.set_jit_enabled(jit);
            interpreter.set_stress(StressMode::SuspendFrames, true);
            let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
            let suspensions = interpreter.stress_count(StressMode::SuspendFrames);
            let mut answer = 0;
            for _ in 0..3 {
                answer = send_unary(&mut interpreter, &subject, "run");
            }
            assert!(
                interpreter.stress_count(StressMode::SuspendFrames) > suspensions,
                "the run's activations were suspended"
            );
            answer
        };
        assert_eq!(run(true), run(false));
    }
}

/// The room past the stubs the tests of a small zone give bodies: a few
/// dozen small bodies, far fewer than the hundreds of methods those tests
/// make hot. It is fixed past the stubs (`zone_used_bytes`) rather than
/// as the zone's size, since the stubs' size differs by architecture and
/// grows with every row stub.
const SMALL_ZONE_ROOM: usize = 4_544;

/// Replaces `interpreter`'s zone with one of `room` bytes past its stubs.
fn set_zone_room(interpreter: &mut Interpreter, room: usize) {
    interpreter.set_jit_zone_bytes(1 << 20);
    let stubs = interpreter.table_sizes().zone_used_bytes;
    interpreter.set_jit_zone_bytes(stubs + room);
}

/// `count` methods `m0`, `m1`, ..., each answering its index and one, and
/// for each a method `hot` sending it a hundred times from a loop of its
/// own, which `run` sends one after another: each `m` is hot for a while
/// and then never sent again.
fn hot_in_turn(count: usize) -> String {
    let methods: String = (0..count)
        .map(|index| {
            formatdoc! {"
                  m{index} = (
                    ^{index} + 1
                  )
                  hot{index} = (
                    |
                      sum ::= 0.
                      index ::= 0.
                    |
                    [index < 100] whileTrue: [
                      sum:: sum + self m{index}.
                      index:: index + 1.
                    ].
                    ^sum
                  )
            "}
        })
        .collect();
    let sends: String = (0..count)
        .map(|index| format!("    total:: total + self hot{index}.\n"))
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {methods}  public run = (
            |
              total ::= 0.
            |
        {sends}    ^total
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A small zone holds a few of two hundred methods hot in
    /// turn: a compile that finds it full asks for a compaction, which
    /// frees the methods no longer sent, and every method is compiled once
    /// it is hot, none refused for want of room, the output the
    /// interpreter's.
    // spec: vm.machine.zone-compacted-at-safepoint
    fn a_full_zone_compacts_and_compiles_again(lowering) {
        let count = 200;
        let source = hot_in_turn(count);
        let (mut interpreter, class) = load_with(&source, lowering);
        set_zone_room(&mut interpreter, SMALL_ZONE_ROOM);
        let (answer, done) = run_measured(&mut interpreter, &class);
        let expected: i64 = (1..=200).map(|index: i64| 100 * index).sum();
        assert_eq!(answer, expected, "the interpreter's");
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.zone_compactions > 0, "the zone filled");
            let held = interpreter.table_sizes().zone_bodies as u64;
            assert!(
                done.compiled_bodies >= count as u64,
                "every hot method compiled: {}",
                done.compiled_bodies
            );
            assert!(
                done.compiled_bodies > held,
                "more than the zone holds at once ({held})"
            );
            assert_eq!(done.refused_bodies, 0, "no room refuses no body");
            assert!(done.freed_bodies > 0);
        }
    }
}

/// `a` exits at its send of a message the setter of the slot
/// `doesNotUnderstand` answers, after a loop
/// that has its body compiled under either lowering; `b` runs to its
/// return; `callB` sends `b`, and `callBOnce` sends it from a body run
/// only once, and so interpreted; `apply:` sends `value:` to a block
/// `makeBlock` makes; `makeAndRun` makes a block in its own machine code
/// and sends it.
const MOVING: &str = indoc! {"
    class Subject = Object new (
      | public doesNotUnderstand ::= nil. |
    ) (
      public a = (
        |
          index ::= 0.
        |
        [index < 3] whileTrue: [
          index:: index + 1.
        ].
        ^((self missing == self) ifTrue: [1] ifFalse: [0])
      )
      public b = (
        |
          index ::= 0.
        |
        [index < 3] whileTrue: [
          index:: index + 1.
        ].
        ^index + 4
      )
      public callB = (
        ^self b + 1
      )
      public callBOnce = (
        ^self b + 2
      )
      public makeBlock = (
        ^[:value | value + 1]
      )
      public apply: block = (
        ^block value: 3
      )
      public spin = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum
      )
      public makeAndRun = (
        |
          index ::= 0.
        |
        [index < 3] whileTrue: [
          index:: index + 1.
        ].
        ^[:value | value + index] value: 10
      )
    ) : ()
"};

/// Sends `a` to `subject` until its body, compiled first, is abandoned for
/// the exits it keeps making, so that it is freed.
fn abandon_a(interpreter: &mut Interpreter, subject: &Root) {
    for _ in 0..70 {
        assert_eq!(send_unary(interpreter, subject, "a"), 1);
    }
}

ns_runtime::for_each_lowering! {
    /// A compaction slides a body down over one freed below it, and the
    /// cell a compiled send calls it through, and an interpreter's send,
    /// still reach its machine code at its new place: no exit, no miss.
    // spec: vm.machine.cells-follow-entries
    fn a_compaction_moves_a_body_its_cells_call(lowering) {
        let (mut interpreter, class) = load_with(MOVING, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
        }
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "callB"), 8);
        }
        let offset = |interpreter: &mut Interpreter, selector: &str| {
            interpreter.jit_body_offset(&class, MethodSide::Instance, Symbol::intern(selector))
        };
        let freed_offset_before = offset(&mut interpreter, "a");
        let moved_offset_before = offset(&mut interpreter, "b");
        abandon_a(&mut interpreter, &subject);
        interpreter.compact_jit_zone();
        let moved_offset_after = offset(&mut interpreter, "b");
        if let Err(message) = interpreter.verify_cells() {
            panic!("after the compaction: {message}");
        }
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "callB"), 8);
        assert_eq!(send_unary(&mut interpreter, &subject, "callBOnce"), 9);
        let done = since(interpreter.jit_statistics(), before);
        // The reference lowering leaves every send uncached, `<` and `+`
        // among them, so that its bodies exit at their first send and are
        // never compiled.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let (
                Some(freed_offset_before),
                Some(moved_offset_before),
                Some(moved_offset_after),
            ) = (freed_offset_before, moved_offset_before, moved_offset_after)
            else {
                panic!("`a` and `b` were compiled, and `b` survives");
            };
            assert!(freed_offset_before < moved_offset_before, "`a` compiled first");
            assert_eq!(offset(&mut interpreter, "a"), None, "`a` is freed");
            assert!(
                moved_offset_after < moved_offset_before,
                "`b` moved down: {moved_offset_before:#x} to {moved_offset_after:#x}"
            );
            assert!(
                done.called_entries >= 1,
                "`callBOnce`'s send called `b`'s machine code"
            );
            assert_eq!(done.exits, 0, "nothing left machine code");
            assert_eq!(done.miss_leaf_calls, 0, "the cell names `b`'s new place");
            assert!(done.compiled_calls >= 1, "`callB` calls `b` through its cell");
        }
    }
}

/// A compaction slides a body's optimized code down with its baseline
/// code over a body freed below both, and the next run pushes it at its
/// new place: no optimization again, the same answer. `a`, compiled
/// first, is abandoned for its exits; `spin`, compiled after it, is
/// optimized after it is abandoned, its budget armed only then.
// spec: vm.machine.no-return-address-at-safepoint
#[test]
fn a_compaction_slides_optimized_code() {
    let (mut interpreter, class) = load_with(MOVING, Lowering::Optimized);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    for _ in 0..2 {
        assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
    }
    assert_eq!(send_unary(&mut interpreter, &subject, "spin"), 1_999_000);
    abandon_a(&mut interpreter, &subject);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    for _ in 0..2 {
        assert_eq!(send_unary(&mut interpreter, &subject, "spin"), 1_999_000);
    }
    let spin = Symbol::intern("spin");
    let optimized_before = interpreter.jit_optimized_offset(&class, MethodSide::Instance, spin);
    let before = interpreter.jit_statistics();
    interpreter.compact_jit_zone();
    let optimized_after = interpreter.jit_optimized_offset(&class, MethodSide::Instance, spin);
    if let Err(message) = interpreter.verify_cells() {
        panic!("after the compaction: {message}");
    }
    assert_eq!(send_unary(&mut interpreter, &subject, "spin"), 1_999_000);
    let done = since(interpreter.jit_statistics(), before);
    if !a_stress_mode_is_on() {
        let (Some(optimized_before), Some(optimized_after)) = (optimized_before, optimized_after)
        else {
            panic!("`spin` is optimized, and its optimized code survives the compaction");
        };
        assert!(
            optimized_after < optimized_before,
            "the optimized code moved down: {optimized_before:#x} to {optimized_after:#x}"
        );
        assert!(done.moved_bytes > 0);
        assert_eq!(done.optimized_bodies, 0, "not optimized again");
        assert_eq!(done.exits, 0, "nothing left machine code");
    }
}

ns_runtime::for_each_lowering! {
    /// A compaction that keeps a body keeps the exits its machine code
    /// made: `a`, which leaves at every call, is abandoned at its
    /// sixty-fourth exit, though forty of them came before the compaction,
    /// so that how often the zone fills never resets the exit budget.
    // spec: vm.machine.compaction-remaps-every-holder
    fn a_compaction_keeps_the_exits_of_a_surviving_body(lowering) {
        let (mut interpreter, class) = load_with(MOVING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let start = interpreter.jit_statistics();
        let mut sends = 0;
        while since(interpreter.jit_statistics(), start).exits < 40 && sends < 200 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
            sends += 1;
        }
        let before_compaction = since(interpreter.jit_statistics(), start);
        let offset = |interpreter: &mut Interpreter| {
            interpreter.jit_body_offset(&class, MethodSide::Instance, Symbol::intern("a"))
        };
        let offset_before = offset(&mut interpreter);
        interpreter.compact_jit_zone();
        let offset_after = offset(&mut interpreter);
        while since(interpreter.jit_statistics(), start).abandoned_bodies == 0 && sends < 200 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
            sends += 1;
        }
        let done = since(interpreter.jit_statistics(), start);
        // The reference lowering leaves every send uncached, `<` among
        // them, so that its body exits at once and is never compiled.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(before_compaction.abandoned_bodies, 0, "`a` still compiled");
            assert!(
                offset_before.is_some() && offset_after.is_some(),
                "`a` survives the compaction: {offset_before:?} to {offset_after:?}"
            );
            assert_eq!(done.zone_compactions, 1, "the one compaction");
            assert_eq!(done.abandoned_bodies, 1, "`a` is abandoned");
            assert_eq!(
                done.exits, 64,
                "at its sixty-fourth exit, those before the compaction counted"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A compaction slides a block's body down, and its machine entry row
    /// moves with it: the closure stub, and an interpreter's `value:`,
    /// enter its machine code at its new place.
    // spec: vm.machine.compaction-remaps-every-holder
    // spec: vm.machine.machine-entry-rows
    fn a_moved_block_body_is_called_through_its_row(lowering) {
        let (mut interpreter, class) = load_with(MOVING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
        }
        let block = expect_ok(
            interpreter.send(&subject, Symbol::intern("makeBlock"), &[]),
            "makeBlock",
        );
        let apply = |interpreter: &mut Interpreter| {
            let answer = expect_ok(
                interpreter.send(&subject, Symbol::intern("apply:"), std::slice::from_ref(&block)),
                "apply:",
            );
            interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
                ValueKind::SmallInteger(integer) => integer,
                _ => panic!("apply: expected a small integer"),
            })
        };
        for _ in 0..4 {
            assert_eq!(apply(&mut interpreter), 4);
        }
        let rows = |interpreter: &mut Interpreter| {
            interpreter.jit_block_rows(&class, MethodSide::Instance, Symbol::intern("makeBlock"))
        };
        let before_rows = rows(&mut interpreter);
        abandon_a(&mut interpreter, &subject);
        interpreter.compact_jit_zone();
        let after_rows = rows(&mut interpreter);
        let before = interpreter.jit_statistics();
        assert_eq!(apply(&mut interpreter), 4);
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let [(entry_before, Some(address_before))] = before_rows[..] else {
                panic!("the block is compiled and its row written: {before_rows:?}");
            };
            assert_eq!(entry_before, address_before, "the row names the block's code");
            let [(entry_after, Some(address_after))] = after_rows[..] else {
                panic!("the block survives the compaction: {after_rows:?}");
            };
            assert_eq!(entry_after, address_after, "the row moved with the block's code");
            assert!(address_after < address_before, "the block's code moved down");
            assert_eq!(done.exits, 0, "nothing left machine code");
            assert!(
                done.machine_entries + done.called_entries >= 1,
                "machine code ran"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A twin's closure site moves with its code: filled before the
    /// compaction, it is not filled again after it -- its words, the code
    /// table's epoch among them, are what they were -- and the body still
    /// makes the closure right.
    // spec: vm.machine.code-ids-read-from-sites
    fn a_moved_body_keeps_its_closure_sites(lowering) {
        let (mut interpreter, class) = load_with(MOVING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
        }
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "makeAndRun"), 13);
        }
        let selector = Symbol::intern("makeAndRun");
        let words_before = interpreter.jit_twin_words(&class, MethodSide::Instance, selector);
        let offset_before = interpreter.jit_twin_offset(&class, MethodSide::Instance, selector);
        abandon_a(&mut interpreter, &subject);
        interpreter.compact_jit_zone();
        let words_after = interpreter.jit_twin_words(&class, MethodSide::Instance, selector);
        let offset_after = interpreter.jit_twin_offset(&class, MethodSide::Instance, selector);
        assert_eq!(send_unary(&mut interpreter, &subject, "makeAndRun"), 13);
        let words_run = interpreter.jit_twin_words(&class, MethodSide::Instance, selector);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let Some(words_before) = words_before else {
                panic!("`makeAndRun` is compiled");
            };
            assert!(
                words_before.first().is_some_and(|epoch| *epoch != 0),
                "its site was filled: {words_before:?}"
            );
            assert!(offset_after < offset_before, "it moved down");
            assert_eq!(
                words_after.as_ref(),
                Some(&words_before),
                "moved with its code"
            );
            assert_eq!(words_run, Some(words_before), "not filled again");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A compaction moves a lean body and its twin, each down over the
    /// code freed below it, and writes the lean body's transfer word
    /// afresh: the next transfer reaches the twin at its new place, with
    /// no exit and no twin compiled again.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.machine.compaction-remaps-every-holder
    fn a_compaction_moves_a_body_and_its_twin(lowering) {
        let (mut interpreter, class) = load_with(MOVING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
        }
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "makeAndRun"), 13);
        }
        let selector = Symbol::intern("makeAndRun");
        let offsets = |interpreter: &mut Interpreter| {
            (
                interpreter.jit_body_offset(&class, MethodSide::Instance, selector),
                interpreter.jit_twin_offset(&class, MethodSide::Instance, selector),
            )
        };
        let (body_before, twin_before) = offsets(&mut interpreter);
        let transfer_before = interpreter.jit_body_words(&class, MethodSide::Instance, selector);
        abandon_a(&mut interpreter, &subject);
        interpreter.compact_jit_zone();
        let (body_after, twin_after) = offsets(&mut interpreter);
        let transfer_after = interpreter.jit_body_words(&class, MethodSide::Instance, selector);
        let before = interpreter.jit_statistics();
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "makeAndRun"), 13);
        }
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            let (Some(body_before), Some(twin_before), Some(body_after), Some(twin_after)) =
                (body_before, twin_before, body_after, twin_after)
            else {
                panic!("`makeAndRun` and its twin are compiled, and survive the compaction");
            };
            assert!(body_before < twin_before, "the twin compiled after its body");
            assert!(body_after < body_before, "the body moved down");
            assert!(twin_after < twin_before, "the twin moved down");
            assert_ne!(
                transfer_after, transfer_before,
                "the transfer word names the twin's new place"
            );
            assert_eq!(done.compiled_twins, 0, "the twin is not compiled again");
            assert_eq!(done.exits, 0, "nothing left machine code");
            assert!(done.machine_entries + done.called_entries > 0);
        }
    }
}

/// `count` methods, each sending the next and adding one to what it
/// answers, the last answering 0, each after a loop so that its body is
/// compiled under either lowering.
fn chain_of(count: usize) -> String {
    let methods: String = (0..count)
        .map(|index| {
            let next = if index + 1 == count {
                "0".to_string()
            } else {
                format!("(self m{}) + 1", index + 1)
            };
            formatdoc! {"
                  m{index} = (
                    |
                      index ::= 0.
                    |
                    [index < 1] whileTrue: [
                      index:: index + 1.
                    ].
                    ^{next}
                  )
            "}
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {methods}  public run = (
            ^self m0
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A recursion through more bodies than the zone holds fills it with
    /// active code: a compaction its compile asks for frees nothing it
    /// runs, and the zone, still full, compiles nothing more and is not
    /// compacted again at every safepoint -- each retry waits for twice
    /// the held compiles the last one did, so the compactions grow with
    /// the logarithm of the entries, not with them -- and a full
    /// collection lets it try once more.
    // spec: vm.machine.zone-compacted-at-safepoint
    fn a_zone_full_of_active_code_does_not_compact_at_every_safepoint(lowering) {
        let count = 300;
        let source = chain_of(count);
        let (mut interpreter, class) = load_with(&source, lowering);
        set_zone_room(&mut interpreter, SMALL_ZONE_ROOM);
        let before = interpreter.jit_statistics();
        let runs = 4;
        for _ in 0..runs {
            assert_eq!(run(&mut interpreter, &class), count as i64 - 1);
        }
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Reference || a_stress_mode_is_on() {
            return;
        }
        // Each run enters every body once, so at most that many compiles
        // are held; with the retries doubling from 64 held compiles, at
        // most log2(1,200 / 64) + 1 retries follow the first compaction.
        let held = (runs * count) as u64;
        let most = u64::from((held / 64).ilog2()) + 2;
        assert!(
            done.zone_compactions >= 1 && done.zone_compactions <= most,
            "compacted {} times, not at every safepoint",
            done.zone_compactions
        );
        #[cfg(debug_assertions)]
        {
            let compactions = done.zone_compactions;
            interpreter.collect_now();
            assert_eq!(run(&mut interpreter, &class), count as i64 - 1);
            let done = since(interpreter.jit_statistics(), before);
            assert!(
                done.zone_compactions > compactions,
                "tried once more after the collection"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// The stress mode `COMPACT_CODE` compacts at the safepoints its schedule
    /// picks, freeing every body no activation runs, and the program still
    /// answers what it answers without it: the mode the goldens run under
    /// (`NS_NEXT_STRESS_COMPACT_CODE`) does what it says.
    #[cfg(debug_assertions)]
    // spec: vm.machine.frame-names-body-by-code
    fn the_stress_mode_compact_code_frees_and_moves_bodies(lowering) {
        let source = hot_in_turn(20);
        let (mut interpreter, class) = load_with(&source, lowering);
        interpreter.set_stress(StressMode::CompactCode, true);
        let (answer, done) = run_measured(&mut interpreter, &class);
        let expected: i64 = (1..=20).map(|index: i64| 100 * index).sum();
        assert_eq!(answer, expected, "the interpreter's");
        assert!(interpreter.stress_count(StressMode::CompactCode) > 0, "the mode compacted");
        assert!(done.zone_compactions > 0);
        if lowering == Lowering::Optimized {
            assert!(done.freed_bodies > 0, "the hot methods are freed once cold");
        }
        // `spin`, compiled right after `a`, runs its loop while the mode
        // compacts: it is active, so it survives, and slides down over
        // `a`, which no activation runs, freed below it. The mode holds
        // the safepoint request, so that every interpreted backward jump
        // of `spin`'s first send stops at a safepoint, and a backward jump
        // stopped by a safepoint counts toward the body's compile as any
        // other does: the loop's head is where the frame would have
        // switched had nothing been requested (`vm::after_safepoint`). The
        // backward jumps' trigger is set past `spin`'s turns here, so
        // that the first send leaves `spin` uncompiled and its second
        // entry compiles it right after `a`.
        let (mut interpreter, class) = load_with(MOVING, lowering);
        interpreter.set_stress(StressMode::CompactCode, true);
        interpreter.set_jit_compile_at_back_jump(u32::MAX);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "spin"), 1999 * 1000);
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "a"), 1);
        }
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "spin"), 1999 * 1000);
        }
        let done = since(interpreter.jit_statistics(), before);
        // Another stress mode changes which bodies compile when.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.moved_bytes > 0, "a survivor slid down over freed code");
        }
    }
}

/// A program whose `answer` an `edit:` replaces through a MirrorBuilder
/// with a body that loops and then answers `number` more, and whose `run`
/// sends `answer` to a fresh `Edited`: every edit installs a new version,
/// whose old body dies with it.
const EDITED_ANSWER: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class Edited = Object new () (
        public answer = (
          |
            index ::= 0.
          |
          [index < 3] whileTrue: [
            index:: index + 1.
          ].
          ^index
        )
      )
      public edited = (
        ^Edited
      )
      public run = (
        ^Edited new answer
      )
      public edit: number = (
        | builder |
        builder:: (ClassMirror reflecting: Edited) mixin declaration asBuilder.
        builder instanceSide methods
            addFromSource: 'public answer = ( | index ::= 0. | [index < 3] whileTrue: [ index:: index + 1 ]. ^index + ' , number printString , ' )'.
        builder install.
        ^number
      )
    ) : ()
"};

/// `EDITED_ANSWER` loaded and instantiated with the platform, and its
/// `Edited` class.
fn edited_answer(lowering: Lowering) -> (Interpreter, Root, Root) {
    let (mut interpreter, class) = load_with(EDITED_ANSWER, lowering);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    let edited = expect_ok(
        interpreter.send(&subject, Symbol::intern("edited"), &[]),
        "edited",
    );
    (interpreter, subject, edited)
}

/// Sends `selector` to `subject` with the `SmallInteger` `number`,
/// answering the `SmallInteger` it answers.
fn send_number(interpreter: &mut Interpreter, subject: &Root, selector: &str, number: i64) -> i64 {
    let argument = interpreter.stash(Value::small_integer(number));
    let answer = expect_ok(
        interpreter.send(subject, Symbol::intern(selector), &[argument]),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// Thousands of edits of one hot method in a zone of 80 KiB: each
    /// edit's body dies with its version and is freed -- at a full
    /// collection, or by the compaction a full zone asks for -- so that
    /// every new version is compiled and runs in machine code, and the
    /// zone's bodies and returns stay within what the zone holds, not
    /// what the edits made.
    fn thousands_of_edits_keep_compiling_in_a_small_zone(lowering) {
        let zone_bytes = 81_920;
        let (mut interpreter, subject, edited) = edited_answer(lowering);
        interpreter.set_jit_zone_bytes(zone_bytes);
        let edits = 3_000;
        let checks = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        let mut most_bodies = 0;
        let mut most_returns = 0;
        for number in 1..=edits {
            assert_eq!(send_number(&mut interpreter, &subject, "edit:", number), number);
            let before = interpreter.jit_statistics();
            for _ in 0..10 {
                assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3 + number);
            }
            let done = since(interpreter.jit_statistics(), before);
            let sizes = interpreter.table_sizes();
            most_bodies = most_bodies.max(sizes.zone_bodies);
            most_returns = most_returns.max(sizes.zone_returns);
            assert!(sizes.zone_used_bytes <= zone_bytes, "within the zone");
            if checks {
                assert!(
                    done.machine_entries + done.called_entries >= 8,
                    "edit {number}: every run after the first two in machine code: {done:?}"
                );
                assert!(
                    interpreter
                        .jit_body_offset(&edited, MethodSide::Instance, Symbol::intern("answer"))
                        .is_some(),
                    "edit {number}: the new version is compiled"
                );
            }
        }
        // No body takes fewer than 64 bytes, so the zone holds at most
        // 1,280 of them, whatever the number of edits.
        let bound = zone_bytes / 64;
        assert!(most_bodies <= bound, "{most_bodies} bodies at most");
        assert!(most_returns <= bound, "{most_returns} returns at most");
        if checks {
            assert!(
                interpreter.jit_statistics().freed_bodies >= 1_500,
                "the edited-away bodies were freed"
            );
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A full collection frees the machine code of a body that died with
    /// its version, without waiting for the zone to fill: `freed_bodies`
    /// rises by the collection, which compacts nothing. Counted from
    /// before the edit, so that a collection a stress mode makes inside
    /// the edit, which frees the body first, counts as well.
    // spec: vm.machine.zone-keeps-no-body-alive
    fn a_full_collection_frees_the_code_of_a_dead_body(lowering) {
        let (mut interpreter, subject, edited) = edited_answer(lowering);
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3);
        }
        let compiled = interpreter
            .jit_body_offset(&edited, MethodSide::Instance, Symbol::intern("answer"))
            .is_some();
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "edit:", 1), 1);
        interpreter.collect_now();
        let done = since(interpreter.jit_statistics(), before);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 4);
        // The reference lowering's body exits at once and is never
        // installed. The stress mode `COMPACT_CODE` compacts, and may have
        // freed the body before the edit and compiled it no more.
        if lowering == Lowering::Optimized {
            if !the_stress_mode_compact_code_is_on() {
                assert!(compiled, "`answer` was compiled");
                assert_eq!(done.zone_compactions, 0, "without a compaction");
            }
            if compiled {
                assert!(done.freed_bodies >= 1, "the dead body's code is freed");
            }
        }
    }
}

/// `count` methods `leave0`, `leave1`, ..., each looping and then sending
/// a message the setter of the class's slot `doesNotUnderstand` answers, which
/// machine code leaves to the interpreter, and for each a `drive` sending it 70
/// times, past the exit budget; and `hot`, which loops and leaves nowhere.
fn leaving_bodies(count: usize) -> String {
    let methods: String = (0..count)
        .map(|index| {
            formatdoc! {"
                  leave{index} = (
                    |
                      index ::= 0.
                    |
                    [index < 2] whileTrue: [
                      index:: index + 1.
                    ].
                    ^((self missing{index} == self) ifTrue: [1] ifFalse: [0]) + index
                  )
                  drive{index} = (
                    |
                      sum ::= 0.
                      index ::= 0.
                    |
                    [index < 70] whileTrue: [
                      sum:: sum + self leave{index}.
                      index:: index + 1.
                    ].
                    ^sum
                  )
            "}
        })
        .collect();
    let sends: String = (0..count)
        .map(|index| format!("    total:: total + self drive{index}.\n"))
        .collect();
    formatdoc! {"
        class Subject = Object new (
          | public doesNotUnderstand ::= nil. |
        ) (
        {methods}  public run = (
            |
              total ::= 0.
            |
        {sends}    ^total
          )
          public hot = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 10] whileTrue: [
              sum:: sum + index.
              index:: index + 1.
            ].
            ^sum
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// Five hundred bodies, each abandoned for leaving on every call, do
    /// not fill the zone: each is freed when it is abandoned, the zone is
    /// compacted when a compile finds it full, and a body compiled after
    /// them all still finds room.
    fn abandoned_bodies_do_not_fill_the_zone(lowering) {
        let count = 500;
        let source = leaving_bodies(count);
        let (mut interpreter, class) = load_with(&source, lowering);
        // Room for a few dozen `leave` bodies, far fewer than the five
        // hundred, past the stubs, whose size differs by architecture
        // and grows with every row stub.
        set_zone_room(&mut interpreter, 20_928);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_unary(&mut interpreter, &subject, "run"),
            (count * 70 * 3) as i64
        );
        // `hot` compiles at its second entry. Whether that compile finds
        // room depends on where the last compaction left the zone's end,
        // which depends on the size of every `leave` body: a debug build's
        // are larger, each frame register's load checked for the poison of
        // a dead register, so the two builds end `run` at different places.
        // A compile that finds no room asks for a compaction and counts its
        // entries again, so the worst case is two entries more: four.
        for _ in 0..4 {
            assert_eq!(send_unary(&mut interpreter, &subject, "hot"), 45);
        }
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.abandoned_bodies >= count as u64,
                "every `leave` abandoned: {}",
                done.abandoned_bodies
            );
            assert!(done.zone_compactions > 0, "the zone compacted");
            assert!(
                done.compiled_bodies >= count as u64,
                "every `leave` compiled"
            );
            assert!(
                interpreter
                    .jit_body_offset(&class, MethodSide::Instance, Symbol::intern("hot"))
                    .is_some(),
                "`hot`, compiled after them all, found room"
            );
        }
    }
}

/// `hot`, a loop that leaves nowhere, and `runHot:`, which sends it
/// `count` times from a loop of its own.
const HOT_AFTERWARDS: &str = indoc! {"
      public hot = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 10] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum
      )
      public runHot: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + self hot.
          index:: index + 1.
        ].
        ^sum
      )
"};

ns_runtime::for_each_lowering! {
    /// A zone exhausted by active code compiles again once that code has
    /// returned, in a program that allocates nothing and so never runs a
    /// full collection: the compiles the exhausted zone holds ask for a
    /// compaction again, which frees the recursion's idle bodies, and a
    /// method hot only afterwards is compiled and runs in machine code,
    /// every call of it counted (`Interpreter::set_jit_counting`), whether
    /// its caller calls it from machine code or from the interpreter.
    // spec: vm.machine.zone-compacted-at-safepoint
    fn an_exhausted_zone_compiles_again_without_a_collection(lowering) {
        let count = 300;
        let source = chain_of(count).replacen(
            "  public run = (",
            &format!("{HOT_AFTERWARDS}  public run = ("),
            1,
        );
        let (mut interpreter, class) = load_with(&source, lowering);
        set_zone_room(&mut interpreter, SMALL_ZONE_ROOM);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let collections = interpreter.collector_statistics().collections;
        let before = interpreter.jit_statistics();
        // The second run compiles each body it enters, and so fills the
        // zone with the code of the frames it is in.
        for _ in 0..2 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), count as i64 - 1);
        }
        let filled = since(interpreter.jit_statistics(), before);
        assert_eq!(send_number(&mut interpreter, &subject, "runHot:", 1_000), 45_000);
        let after_hot = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "runHot:", 10), 450);
        let last = since(interpreter.jit_statistics(), after_hot);
        if lowering == Lowering::Reference || a_stress_mode_is_on() {
            return;
        }
        assert!(
            filled.zone_compactions >= 1,
            "the recursion filled the zone with active code"
        );
        assert_eq!(
            interpreter.collector_statistics().collections,
            collections,
            "no full collection ran"
        );
        assert!(
            interpreter
                .jit_body_offset(&class, MethodSide::Instance, Symbol::intern("hot"))
                .is_some(),
            "`hot` is compiled"
        );
        // `hot` is called from `runHot:`'s machine code through its cell
        // where the zone had room for `runHot:` at its loop's 40th backward
        // jump, and from the interpreter through the call stub otherwise:
        // a debug build's larger machine code leaves no room for it.
        assert!(
            last.compiled_calls + last.called_entries >= 10,
            "`hot` runs in machine code: {last:?}"
        );
        // A compiled call its callee refused would be counted too, and
        // would leave the machine code by an exit.
        assert_eq!(last.exits, 0, "no call was refused: {last:?}");
    }
}

/// `leave:`, which loops and then, when its argument is 0, sends a message
/// the setter of the class's slot `doesNotUnderstand` answers, which
/// machine code leaves to the interpreter; `callLeave:`, which sends it ten
/// times from a loop; and `drive:`, which sends it a thousand times, its
/// argument 0 -- an exit -- only at the turn `drive:`'s argument names.
#[cfg(debug_assertions)]
const DECAYING: &str = indoc! {"
    class Subject = Object new (
      | public doesNotUnderstand ::= nil. |
    ) (
      public leave: flag = (
        |
          index ::= 0.
        |
        [index < 2] whileTrue: [
          index:: index + 1.
        ].
        flag = 0 ifTrue: [^((self missing == self) ifTrue: [1] ifFalse: [0]) + index].
        ^index
      )
      public callLeave: flag = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 10] whileTrue: [
          sum:: sum + (self leave: flag).
          index:: index + 1.
        ].
        ^sum
      )
      public drive: exitAt = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + (self leave: index - exitAt).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// Sends `leave: 0` to `subject` 70 times, each leaving machine code once
/// the body is compiled: past the exit budget, so that it is abandoned.
#[cfg(debug_assertions)]
fn spend_the_exit_budget(interpreter: &mut Interpreter, subject: &Root) {
    for _ in 0..70 {
        assert_eq!(send_number(interpreter, subject, "leave:", 0), 3);
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A body abandoned for its exits counts them down at every scavenge,
    /// and once two have halved them below half the budget it is revived:
    /// it counts its entries again, is compiled at its second, and runs in
    /// machine code.
    fn an_abandoned_body_compiles_again_once_its_exits_decay(lowering) {
        let (mut interpreter, class) = load_with(DECAYING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        spend_the_exit_budget(&mut interpreter, &subject);
        let abandoned = since(interpreter.jit_statistics(), before);
        let before_scavenges = interpreter.jit_statistics();
        interpreter.scavenge_now();
        interpreter.scavenge_now();
        let decayed = since(interpreter.jit_statistics(), before_scavenges);
        if let Err(message) = interpreter.verify_cells() {
            panic!("after the revival: {message}");
        }
        for _ in 0..2 {
            assert_eq!(send_number(&mut interpreter, &subject, "leave:", 1), 2);
        }
        let before_hot = interpreter.jit_statistics();
        for _ in 0..10 {
            assert_eq!(send_number(&mut interpreter, &subject, "leave:", 1), 2);
        }
        let hot = since(interpreter.jit_statistics(), before_hot);
        // The reference lowering leaves every send uncached, `<` among
        // them, so that its body exits at once and is never compiled.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(abandoned.abandoned_bodies, 1, "`leave:` is abandoned");
            assert_eq!(decayed.revived_bodies, 1, "two scavenges revive it");
            assert!(
                interpreter
                    .jit_body_offset(&class, MethodSide::Instance, Symbol::intern("leave:"))
                    .is_some(),
                "`leave:` is compiled again"
            );
            assert_eq!(hot.machine_entries, 10, "every later run is in machine code");
            assert_eq!(hot.exits, 0, "and leaves it only by its returns");
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A caller's cached send of a callee the JIT abandoned names the
    /// refusing stub; once the callee is revived, the cell is written
    /// afresh from its entry and names the miss stub, which compiles the
    /// callee, and the send calls its machine code again rather than
    /// refusing the call and spending the caller's budget.
    fn a_revived_callee_is_called_from_machine_code_again(lowering) {
        let (mut interpreter, class) = load_with(DECAYING, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_number(&mut interpreter, &subject, "callLeave:", 1), 20);
        }
        spend_the_exit_budget(&mut interpreter, &subject);
        let before_scavenges = interpreter.jit_statistics();
        interpreter.scavenge_now();
        interpreter.scavenge_now();
        let decayed = since(interpreter.jit_statistics(), before_scavenges);
        if let Err(message) = interpreter.verify_cells() {
            panic!("after the revival: {message}");
        }
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "callLeave:", 1), 20);
        let first = since(interpreter.jit_statistics(), before);
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "callLeave:", 1), 20);
        let second = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(decayed.revived_bodies, 1, "`leave:` is revived");
            // The miss counts `leave:`'s first entry and refuses the first
            // call, whose push above `callLeave:` counts the second and
            // compiles it.
            assert_eq!(first.interpreted_calls, 1, "{first:?}");
            assert_eq!(first.exits, 0, "`callLeave:` stands: {first:?}");
            assert!(
                first.compiled_calls >= 1,
                "and called `leave:`'s machine code: {first:?}"
            );
            assert_eq!(second.send_exits, 0, "no call is refused: {second:?}");
            assert_eq!(second.exits, 0, "nothing leaves machine code");
            assert!(
                second.compiled_calls >= 10,
                "`callLeave:` calls `leave:` through its cell: {}",
                second.compiled_calls
            );
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A body that exits on every run is abandoned, revived after two
    /// scavenges, compiled at its second entry and abandoned again: over
    /// twenty scavenges it is compiled at most once per two of them.
    fn a_body_that_always_exits_compiles_at_most_once_per_two_scavenges(lowering) {
        let (mut interpreter, class) = load_with(DECAYING, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // Compiles `leave:` once, and abandons it.
        spend_the_exit_budget(&mut interpreter, &subject);
        let before = interpreter.jit_statistics();
        for _ in 0..20 {
            interpreter.scavenge_now();
            spend_the_exit_budget(&mut interpreter, &subject);
        }
        let done = since(interpreter.jit_statistics(), before);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.compiled_bodies <= 11,
                "`leave:` compiled at most once per two scavenges: {}",
                done.compiled_bodies
            );
            assert_eq!(done.revived_bodies, 10, "revived at every second scavenge");
            assert_eq!(done.abandoned_bodies, 10, "and abandoned again");
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// A hot body that leaves machine code once in a thousand entries,
    /// two hundred thousand times with a scavenge after every thousand,
    /// never spends its exit budget: the scavenges halve its count, so that
    /// the budget bounds the exits of a stretch of the run, not of its
    /// lifetime, and the end of the run is in machine code.
    fn a_rare_exit_no_longer_ends_a_long_run_interpreted(lowering) {
        let (mut interpreter, class) = load_with(DECAYING, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        // The long run only where its assertions are checked: the
        // reference lowering, whose body is never compiled, and a stress
        // mode, which collects or scavenges at every safepoint, check the
        // answers over a stretch of it.
        let measured = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        let rounds = if measured { 200 } else { 10 };
        let before = interpreter.jit_statistics();
        for _ in 0..rounds {
            assert_eq!(send_number(&mut interpreter, &subject, "drive:", 999), 2001);
            interpreter.scavenge_now();
        }
        let long_run = since(interpreter.jit_statistics(), before);
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "drive:", -1), 2000);
        let last = since(interpreter.jit_statistics(), before);
        if measured {
            assert!(long_run.exits >= 200, "`leave:` left once per thousand");
            assert_eq!(long_run.abandoned_bodies, 0, "no body spent its budget");
            assert_eq!(last.exits, 0, "the last thousand entries stay in machine code");
            assert!(
                last.compiled_calls >= 1000,
                "`drive:` calls `leave:` through its cell: {}",
                last.compiled_calls
            );
        }
    }
}

/// `hot:`, which loops and then, when its argument is 0, sends itself a message
/// the setter of the class's slot `doesNotUnderstand` answers, which machine
/// code leaves for the interpreter: an exit that counts, as a call of a builtin
/// operation's does not. The message
/// is all `hot: 0` allocates, so that eden holds those of a whole run, and
/// `hot: 1` neither exits nor allocates.
/// `run:exitEvery:` sends `hot:` `count` times from a loop, its argument 0
/// at every `period`th turn.
const COLLECTION_FREE: &str = indoc! {"
    class Subject = Object new (
      | public doesNotUnderstand ::= nil. |
    ) (
      public hot: value = (
        |
          index ::= 0.
        |
        [index < 2] whileTrue: [
          index:: index + 1.
        ].
        ^value = 0
          ifTrue: [self missing == self ifTrue: [2] ifFalse: [0]]
          ifFalse: [index]
      )
      public run: count exitEvery: period = (
        |
          sum ::= 0.
          index ::= 0.
          countdown ::= period.
        |
        [index < count] whileTrue: [
          countdown:: countdown - 1.
          sum:: sum + (self hot: (countdown = 0
            ifTrue: [
              countdown:: period.
              0
            ]
            ifFalse: [1])).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// Sends `run: count exitEvery: period` to `subject`, answering what the
/// JIT did meanwhile and whether a scavenge or a full collection ran.
fn run_collection_free(
    interpreter: &mut Interpreter,
    subject: &Root,
    count: i64,
    period: i64,
) -> (JitStatistics, bool) {
    let collector = interpreter.collector_statistics();
    let before = interpreter.jit_statistics();
    let count_argument = interpreter.stash(Value::small_integer(count));
    let period_argument = interpreter.stash(Value::small_integer(period));
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern("run:exitEvery:"),
            &[count_argument, period_argument],
        ),
        "run:exitEvery:",
    );
    let answer = interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run:exitEvery: expected a small integer"),
    });
    assert_eq!(answer, 2 * count);
    let done = since(interpreter.jit_statistics(), before);
    let after = interpreter.collector_statistics();
    let collected =
        after.scavenges != collector.scavenges || after.collections != collector.collections;
    (done, collected)
}

ns_runtime::for_each_lowering! {
    /// A run whose messages fit eden never scavenges, so its exit counts
    /// never decay; a hot body that leaves machine code once in a thousand
    /// calls is abandoned at its sixty-fourth exit all the same, and
    /// revived once it has been entered interpreted often enough, so that
    /// a long run goes on calling its machine code. Its caller, entered
    /// once and compiled by on-stack replacement, stays in its code while the
    /// interpreter runs the callee above it, and then calls the callee's
    /// again.
    fn a_rare_exit_without_a_collection_does_not_end_a_long_run_interpreted(lowering) {
        let (mut interpreter, class) = load_with(COLLECTION_FREE, lowering);
        interpreter.set_jit_counting(true);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let measured = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        // `hot:` is abandoned at about the 64,000th call and revived 4,096
        // interpreted calls later; its next abandonment comes 64,000 calls
        // after that, and its revival 8,192 calls later still.
        let count = if measured { 150_000 } else { 10_000 };
        let (long_run, collected) = run_collection_free(&mut interpreter, &subject, count, 1_000);
        let (last, _) = run_collection_free(&mut interpreter, &subject, 1_000, 2_000);
        if measured {
            assert!(!collected, "eden holds the run's messages");
            assert!(
                long_run.abandoned_bodies >= 2,
                "`hot:` spent its budget twice: {long_run:?}"
            );
            assert!(long_run.revived_bodies >= 1, "`hot:`'s entries revived it");
            assert_eq!(
                last.exits, 0,
                "the last thousand calls stay in machine code: {last:?}"
            );
            assert!(
                last.compiled_calls >= 1000,
                "every call of `hot:` enters its machine code: {last:?}"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A body that exits at every call, in a run whose messages fit eden, is
    /// revived by its entries after a wait that doubles at each abandonment up
    /// to sixteen times the first, so that it is compiled at a rate that falls
    /// geometrically and then stays at once per such a wait.
    fn an_always_exiting_body_recompiles_at_a_backed_off_rate(lowering) {
        let (mut interpreter, class) = load_with(COLLECTION_FREE, lowering);
        // A quarter of the wait a body really begins with, so that the run
        // reaches the longest before its messages fill eden.
        const FIRST_WAIT: u32 = 1_024;
        interpreter.set_jit_revival_entries(FIRST_WAIT);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let measured = lowering == Lowering::Optimized && !a_stress_mode_is_on();
        let count = if measured { 75_000 } else { 10_000 };
        let (done, collected) = run_collection_free(&mut interpreter, &subject, count, 1);
        if measured {
            assert!(!collected, "eden holds the run's messages");
            // The waits are 1,024, 2,048, 4,096, 8,192 and then 16,384 entries
            // each.
            let mut most = 0u64;
            let mut waited = 0u64;
            let mut wait = u64::from(FIRST_WAIT);
            while waited + wait <= count.unsigned_abs() {
                waited += wait;
                most += 1;
                wait = (wait * 2).min(16 * u64::from(FIRST_WAIT));
            }
            assert!(
                (3..=6 * most).contains(&done.revived_bodies),
                "revived {} times in {count} entries, at most {most} each: {done:?}",
                done.revived_bodies
            );
            assert!(
                done.compiled_bodies <= done.revived_bodies + 8,
                "one compile per revival: {} compiles",
                done.compiled_bodies
            );
            // The tens of thousands of interpreted pushes that waited are
            // counted inline: only the push that revives a body leaves the
            // run loop for it.
            assert!(
                (1..=done.revived_bodies).contains(&done.abandoned_entries_out_of_line),
                "{} pushes of an abandoned body out of line, {} revivals",
                done.abandoned_entries_out_of_line,
                done.revived_bodies
            );
        }
    }
}

/// A module whose `Victim>>answer` is a family of a thousand sites, run
/// first so that its range lies below every other, and whose `editVictim`
/// replaces it through a MirrorBuilder, freeing that range at the next
/// full collection; `run` loops and sends, a family above it.
#[cfg(debug_assertions)]
fn moved_family_source() -> String {
    let victim = format!("^self{}", " yourself".repeat(1_000));
    formatdoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            ClassMirror = platform mirrors ClassMirror.
          |
        ) (
          class Victim = Object new () (
            public answer = ( {victim} )
          )
          public victim = ( ^Victim new answer )
          public editVictim = (
            | builder |
            builder:: (ClassMirror reflecting: Victim) mixin declaration asBuilder.
            builder instanceSide methods addFromSource: 'public answer = ( ^0 )'.
            builder install.
          )
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 10] whileTrue: [
              sum:: sum + index yourself.
              index:: index + 1.
            ].
            ^sum
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// The machine code of a family a slide moved stays where it is and
    /// runs on: `run`'s body was compiled against its family's base, which
    /// the collection after the victim's edit moves down over the victim's
    /// freed range. The collection rewrites its code, so that nothing is
    /// compiled afterwards and every send finds its own cell.
    /// `collect_now` is a debug build's.
    #[cfg(debug_assertions)]
    // spec: vm.machine.moved-base-rewrites-code
    fn a_slide_of_the_sites_frees_no_code(lowering) {
        let (mut interpreter, class) = load_with(&moved_family_source(), lowering);
        let platform = interpreter.platform();
        let subject = expect_ok(
            interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
            "usingPlatform:",
        );
        expect_ok(
            interpreter.send(&subject, Symbol::intern("victim"), &[]),
            "victim",
        );
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 45);
        }
        let run = Symbol::intern("run");
        // Counted from before the edit: the stress mode `COLLECT_HEAP` may
        // slide the ranges inside it, before `collect_now`.
        let slides = interpreter.cache_statistics().site_slides;
        expect_ok(
            interpreter.send(&subject, Symbol::intern("editVictim"), &[]),
            "editVictim",
        );
        let compiled = interpreter.jit_body_offset(&class, MethodSide::Instance, run);
        interpreter.collect_now();
        let slid = interpreter.cache_statistics().site_slides > slides;
        let kept = interpreter.jit_body_offset(&class, MethodSide::Instance, run);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 45);
        let ran = since(interpreter.jit_statistics(), before);
        if let Err(message) = interpreter.verify_cells() {
            panic!("after the slide: {message}");
        }
        // The reference lowering's sends run uncached, so its families take
        // no range and nothing slides; its body exits at once. The stress mode
        // `COMPACT_CODE` frees and compiles bodies at its own safepoints.
        if lowering == Lowering::Optimized && !the_stress_mode_compact_code_is_on() {
            assert!(compiled.is_some(), "`run` was compiled");
            assert!(slid, "the collection slid the ranges");
            assert_eq!(kept, compiled, "its machine code stays");
            assert!(ran.machine_entries > 0, "`run` runs in it at once: {ran:?}");
            assert_eq!(ran.compiled_bodies, 0, "nothing is compiled: {ran:?}");
            // The stress mode `CLEAR_CACHES` vacates every cell at each
            // safepoint.
            if !StressMode::ClearCaches.is_on_in_environment() {
                assert_eq!(ran.miss_leaf_calls, 0, "every send finds its own cell: {ran:?}");
            }
        }
    }
}

/// `count` blocks, each of its own body, kept in `kept` so that their code
/// ids stay named across collections, and `callBlock:`, which makes a
/// block of a body of its own, sends it `value:` and lets it go, so that
/// a collection frees its id.
#[cfg(debug_assertions)]
fn many_blocks(count: usize) -> String {
    let blocks: String = (0..count).map(|index| format!("[{index}]. ")).collect();
    formatdoc! {"
        class Subject = Object new (
          |
            kept ::= nil.
            held ::= nil.
          |
        ) (
          public keepAll = ( kept:: {{ {blocks}}}. ^kept size )
          public callBlock: value = (
            | answer |
            held:: [:number | number + 1].
            answer:: held value: value.
            held:: nil.
            ^answer
          )
        ) : ()
    "}
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// After a full collection lowered the machine entry table's committed
    /// rows to the code table's length -- the shrink pair at nothing, so
    /// that every page past it goes -- the code ids of two hundred kept
    /// blocks take the table past the lowered bound, and the block
    /// `callBlock:` makes takes an id past it: machine code's send of
    /// `value:` compares that id with the bound
    /// (`MachineWord::MachineEntryRows`), which was lowered before the
    /// pages went, finds no row, and leaves the call to the interpreter,
    /// which answers right; a read past the bound would fault on a page
    /// given back.
    // spec: vm.machine.bounds-lowered-before-decommit
    fn a_machine_entry_row_past_the_lowered_bound_reads_as_none(lowering) {
        // The rows are committed by the page, a row 32 bytes, and lowered
        // to no less than one page: twice a page's rows keep the code ids
        // past the lowered bound on 16 KiB pages as on 4 KiB ones.
        let blocks = 200.max(ns_memory::Reservation::page_size() / 16);
        let (mut interpreter, class) = load_with(&many_blocks(blocks), lowering);
        interpreter.set_shrink_pairs(ns_runtime::ShrinkPairs {
            machine_entries: ns_runtime::Shrink {
                threshold: 0,
                headroom: 0,
            },
            // The band's end, not the damping's ramp, is what this pins.
            damped: false,
            ..ns_runtime::ShrinkPairs::default()
        });
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for value in 0..4 {
            assert_eq!(send_number(&mut interpreter, &subject, "callBlock:", value), value + 1);
        }
        let committed = interpreter.table_sizes().machine_entry_rows_committed;
        // The first collection sees the rows' growth, demand, and keeps
        // them; the next, after none, lowers them.
        interpreter.collect_now();
        interpreter.collect_now();
        let lowered = interpreter.table_sizes().machine_entry_rows_committed;
        assert_eq!(
            send_unary(&mut interpreter, &subject, "keepAll"),
            i64::try_from(blocks).expect("a block count")
        );
        let code_ids = interpreter.table_sizes().code_ids;
        for value in 10..14 {
            assert_eq!(send_number(&mut interpreter, &subject, "callBlock:", value), value + 1);
        }
        // The reference lowering's bodies exit at once and record no row;
        // a stress mode's collections free and mint the ids meanwhile.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                lowered < committed,
                "the collection lowered the rows from {committed} to {lowered}"
            );
            assert!(
                code_ids > lowered,
                "{code_ids} code ids past {lowered} committed rows"
            );
        }
    }
}

/// A method of twelve thousand locals, three of them used, whose optimized frame
/// is a few words and which the interpreter's in its place takes far more than
/// the headroom a shrink leaves. It hands on what `action` answers, and a
/// negative number goes a way no warm run took. `collected` hands it a block
/// that runs for the first time, collects and goes on for a while. What `keep`
/// keeps has the stress mode `SUSPEND_FRAMES` wait some forty safepoints.
fn wide_frame() -> String {
    let locals = (0..12_000).map(|number| format!("local{number}"));
    let locals = locals.collect::<Vec<_>>().join(" ");
    formatdoc! {"
        class Subject usingPlatform: platform = Object new (
          |
            platform = platform.
            kept ::= nil.
          |
        ) (
          wide: number action: action = (
            | {locals} |
            local0:: number.
            local6000:: number + 1.
            local11999:: action value.
            local11999 < 0 ifTrue: [^self cold: local11999 with: local0 + local6000].
            ^local0 + local6000 + local11999
          )
          cold: answer with: number = (
            ^answer * number
          )
          public run = (
            | actions sum ::= 0. |
            actions:: {{[1]. [2]. [3]. [4]. [5]. [6]. [7]. [8]. [9]}}.
            1 to: 12000 do: [:index |
              sum:: sum + (self wide: 1 action: (actions at: index \\\\ 9 + 1))].
            ^sum
          )
          public keep = (
            kept:: Array new: 40000.
            1 to: 40000 do: [:index | kept at: index put: Object new].
            platform kernel garbageCollect.
          )
          public collected = (
            ^self wide: 10 action: [
              platform kernel garbageCollect.
              platform kernel garbageCollect.
              1 to: 200 do: [:turn | self cold: turn with: turn].
              -2]
          )
        ) : ()
    "}
}

/// What `collected` of `wide_frame`'s answers, sent once `run` is warm, its
/// collections giving the stack back as far as they may; `before` it, once the
/// growth of the warm run is forgotten.
fn collected_under_a_wide_frame(
    lowering: Lowering,
    before: impl FnOnce(&mut Interpreter),
) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(&wide_frame(), lowering);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "instantiate",
    );
    assert_eq!(send_unary(&mut interpreter, &subject, "run"), 95_994);
    // The first collection after a growth keeps what grew.
    let kept = interpreter.send(&subject, Symbol::intern("keep"), &[]);
    expect_ok(kept, "keep");
    interpreter.set_shrink_pairs(ns_runtime::ShrinkPairs {
        stack: ns_runtime::Shrink {
            threshold: 0,
            headroom: 0,
        },
        damped: false,
        ..ns_runtime::ShrinkPairs::default()
    });
    before(&mut interpreter);
    let answer = send_unary(&mut interpreter, &subject, "collected");
    (answer, interpreter.jit_statistics())
}

ns_runtime::for_each_lowering! {
    /// A full collection under an optimized frame that waits for an
    /// interpreted callee gives the stack back only past what the
    /// interpreter's frame takes in its place, which the frame then leaves its
    /// code for.
    // spec: vm.machine.exit-writes-every-scope
    fn a_shrink_keeps_the_room_a_waiting_frame_is_rebuilt_in(lowering) {
        let (answer, statistics) = collected_under_a_wide_frame(lowering, |_| {});
        assert_eq!(answer, -42);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(statistics.stretches_held > 0, "a frame waited: {statistics:?}");
            assert!(statistics.optimized_bodies > 0, "it was optimized: {statistics:?}");
        }
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// The same where the frame is not returned into but suspended, at the
    /// safepoint that collected.
    // spec: vm.machine.exit-writes-every-scope
    fn a_shrink_keeps_the_room_a_waiting_frame_is_suspended_from(lowering) {
        let (answer, _) = collected_under_a_wide_frame(lowering, |interpreter| {
            interpreter.set_stress(StressMode::SuspendFrames, true);
        });
        assert_eq!(answer, -42);
    }
}

#[cfg(debug_assertions)]
ns_runtime::for_each_lowering! {
    /// Six hundred edits of a hot method fill the code zone with bodies
    /// that die with their versions; a full collection frees them, and a
    /// compaction slides the survivors down and gives the zone's pages
    /// back past their end and the headroom, the code zone's shrink pair
    /// lowered to 64 KiB and 16 KiB (`heap::limits::Shrink`). The next
    /// compile commits them again, and every run answers right.
    // spec: vm.machine.bounds-lowered-before-decommit
    fn the_zone_gives_back_its_pages_after_a_compaction(lowering) {
        let threshold = 64 << 10;
        let headroom = 16 << 10;
        // The zone commits and gives back in its own unit: a page, or a
        // chunk of 1 MiB on Windows.
        let page = (64 << 10).max(ns_memory::CodeZone::commit_granularity());
        let (mut interpreter, subject, _) = edited_answer(lowering);
        interpreter.set_shrink_pairs(ns_runtime::ShrinkPairs {
            code_zone: ns_runtime::Shrink {
                threshold,
                headroom,
            },
            // The band's end, not the damping's ramp, is what this pins.
            damped: false,
            ..ns_runtime::ShrinkPairs::default()
        });
        let edits = 600;
        for number in 1..=edits {
            assert_eq!(send_number(&mut interpreter, &subject, "edit:", number), number);
            for _ in 0..3 {
                assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3 + number);
            }
        }
        interpreter.collect_now();
        // After the collection, which frees the dead bodies but moves
        // none: only the compaction lowers the zone's next offset.
        let filled = interpreter.table_sizes().zone_committed_bytes;
        let before = interpreter.collector_statistics();
        interpreter.compact_jit_zone();
        let sizes = interpreter.table_sizes();
        let used = sizes.zone_used_bytes;
        // Shrunk, or within the threshold, or within one doubling of
        // what a shrink would keep (`heap::limits::Shrink`).
        assert!(
            sizes.zone_committed_bytes <= (used + threshold).max(2 * (used + headroom)) + 2 * page,
            "{} bytes committed past {used} used",
            sizes.zone_committed_bytes
        );
        let after = interpreter.collector_statistics();
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 3 + edits);
        }
        // The reference lowering's bodies exit at once and are never
        // installed; a stress mode compacts and collects on its own.
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                sizes.zone_committed_bytes <= used + headroom + page,
                "{} bytes committed past {used} used, {filled} before",
                sizes.zone_committed_bytes
            );
            assert!(sizes.zone_committed_bytes < filled, "the zone shrank");
            assert!(after.decommits > before.decommits, "the compaction decommitted");
        }
    }
}

/// A summing loop of 100,000 turns in `run`, which the host sends once:
/// its body is never entered a second time, so only its backward jumps can
/// bring its loop into machine code.
const LOOP_ENTERED_ONCE: &str = indoc! {"
    class Subject = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 100000] whileTrue: [
          sum:: sum + index.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// On-stack replacement: `run`'s interpreted loop counts its backward
    /// jumps, the 40th compiles the body and the frame switches into its
    /// machine code at the loop's head, where the rest of the loop runs.
    /// The reference lowering sends `whileTrue:`, so its loop has no
    /// backward jump.
    // spec: vm.machine.on-stack-replacement-at-loops
    fn a_loop_in_a_method_entered_once_runs_in_machine_code(lowering) {
        let (mut interpreter, class) = load_with(LOOP_ENTERED_ONCE, lowering);
        interpreter.set_jit_counting(true);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 5_000_050_000);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(done.back_edge_compiles, 1, "the 40th backward jump compiles `run`");
            assert_eq!(done.back_edge_switches, 1, "and the frame switches once");
            assert!(
                done.machine_back_edges >= 99_000,
                "the rest of the loop closes in machine code: {}",
                done.machine_back_edges
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A body compiled while one of its frames runs interpreted: the
    /// outer activation of `run:` sends itself once before its loop, and
    /// that inner activation, the body's second entry, compiles it. The
    /// outer frame, interpreted, switches into that machine code at its
    /// loop's first backward jump, counting nothing and compiling nothing.
    fn a_body_compiled_meanwhile_switches_at_its_next_back_jump(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public run: depth = (
                |
                  sum ::= 0.
                  index ::= 1.
                |
                depth > 0 ifTrue: [sum:: self run: depth - 1].
                [index <= 1000] whileTrue: [
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum.
              )
              public run = (
                ^self run: 1
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 1_001_000);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(
                done.back_edge_switches >= 1,
                "the outer frame switches: {}",
                done.back_edge_switches
            );
            assert_eq!(done.back_edge_compiles, 0, "the inner entry compiled the body");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A loop whose every turn leaves machine code -- a send its receiver
    /// answers by the setter of a slot `doesNotUnderstand`, which machine code
    /// hands to the interpreter -- switches back at each backward jump only
    /// until its body has spent its exit budget: the JIT then abandons it, and
    /// the rest of the 10,000 turns run interpreted, not an exit and an entry
    /// each.
    fn a_loop_that_always_exits_is_abandoned_not_reentered(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              | public doesNotUnderstand ::= nil. |
            ) (
              public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                [index < 10000] whileTrue: [
                  sum:: sum + ((self one == self) ifTrue: [1] ifFalse: [0]).
                  index:: index + 1.
                ].
                ^sum.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 10_000);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.abandoned_bodies >= 1, "`run` is abandoned: {done:?}");
            assert!(
                done.back_edge_switches <= 2 * 64,
                "switches bounded by the exit budget: {}",
                done.back_edge_switches
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A frame the interpreter reified -- its loop makes a block that
    /// reads `index` on every turn -- switches into the body's twin, which
    /// stores its sends' program counters and divorces it at its return.
    // spec: vm.machine.on-stack-replacement-at-loops
    // spec: vm.machine.reify-only-in-twin
    fn a_reified_frame_switches_into_the_twin(lowering) {
        let source = indoc! {"
            class Subject = Object new (
              |
                last ::= nil.
              |
            ) (
              public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                [index < 10000] whileTrue: [
                  last:: [index].
                  sum:: sum + index.
                  index:: index + 1.
                ].
                ^sum + last value.
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 50_005_000);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.compiled_twins >= 1, "the twin is compiled: {done:?}");
            assert!(done.back_edge_switches >= 1, "the frame switches: {done:?}");
        }
    }
}

/// A `Derived` whose loops each make a block every turn, which reifies
/// the frame, and leave it at 100,000 answering the block: through each
/// kind of step the copy lowers an instruction of its own by, at which
/// the interpreter stores the program counter, other than the
/// instruction's template -- a send inlined without a test (a `super`
/// send, a private lexical send at depth 0, the `value:` of a block the
/// copy eliminates, a public send to `self`, whose application the copy
/// knows (`bySelf`)), a send tested by a type-case, to a `Base` the copy
/// cannot know (`byTested`), a getter always inlined (`byGetter`), and a
/// `MakeClosure` whose block the copy eliminates (`byUnused`, after its
/// loop) -- whose program counter the frame's divorce records, the last
/// the frame stored; `byCut` through
/// the `^` of a block it stores into a slot, so that the copy cannot
/// eliminate it, which machine code's cut carries out, popping the frame
/// as its home; and `byReturn` through the `^` of a block the copy
/// eliminates, which returns from the frame.
const SENDS_WITHOUT_A_TEST_IN_A_REIFIED_COPY: &str = indoc! {"
    class Subject = Object new (
      |
        receiver = Derived new.
      |
    ) (
      class Base = Object new () (
        public reached: value = (
          ^value >= 100000
        )
      )

      class Derived = Base new (
        |
          public limit = 100000.
          public held
        |
      ) (
        public reached: value = (
          ^false
        )

        public atLeast: value = (
          ^value >= 100000
        )

        private stopped: value = (
          ^value >= 100000
        )

        public bySuper = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            (super reached: index) ifTrue: [^kept].
          ].
        )

        public byPrivate = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            (stopped: index) ifTrue: [^kept].
          ].
        )

        public byBlock = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            ([:value | value >= 100000] value: index) ifTrue: [^kept].
          ].
        )

        public byReturn = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            [:value | value >= 100000 ifTrue: [^kept]] value: index.
          ].
        )

        public bySelf = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            (self atLeast: index) ifTrue: [^kept].
          ].
        )

        public byTested = (
          |
            index ::= 0.
            kept
            other = Base new.
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            (other reached: index) ifTrue: [^kept].
          ].
        )

        public byGetter = (
          |
            index ::= 0.
            kept
          |
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            index >= self limit ifTrue: [^kept].
          ].
        )

        public byUnused = (
          |
            index ::= 0.
            kept
            unused
          |
          [index < 100000] whileTrue: [
            kept:: [index].
            index:: index + 1.
          ].
          unused:: [:value | value].
          ^kept
        )

        public byCut = (
          |
            index ::= 0.
            kept
            check
          |
          check:: [:value | value >= 100000 ifTrue: [^kept]].
          held:: check.
          [true] whileTrue: [
            kept:: [index].
            index:: index + 1.
            check value: index.
          ].
        )
      )

      public byReturn = (
        ^receiver byReturn
      )

      public bySuper = (
        ^receiver bySuper
      )

      public byPrivate = (
        ^receiver byPrivate
      )

      public byBlock = (
        ^receiver byBlock
      )

      public bySelf = (
        ^receiver bySelf
      )

      public byTested = (
        ^receiver byTested
      )

      public byGetter = (
        ^receiver byGetter
      )

      public byUnused = (
        ^receiver byUnused
      )

      public byCut = (
        ^receiver byCut
      )
    ) : ()
"};

/// `selector` sent to an instance of `SENDS_WITHOUT_A_TEST_IN_A_REIFIED_COPY`'s
/// class as `send_optimizing` sends it, with the JIT on or off: the
/// program counter the frame of the method that made the returned block
/// recorded at its divorce, and what the JIT did.
fn divorced_program_counter(
    lowering: Lowering,
    selector: &str,
    jit: bool,
) -> (usize, JitStatistics) {
    let (mut interpreter, class) =
        load_spending_with(SENDS_WITHOUT_A_TEST_IN_A_REIFIED_COPY, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    interpreter.set_jit_counting(true);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let before = interpreter.jit_statistics();
    let block = expect_ok(
        interpreter.send(&subject, Symbol::intern(selector), &[]),
        selector,
    );
    let statistics = since(interpreter.jit_statistics(), before);
    let program_counter = interpreter.enter(|mutator| {
        let heap = mutator.heap();
        let closure = mutator.fetch(&block).as_object().expect("a closure");
        // Under the reference lowering the block is made in the loop's
        // body's closure, whose home is the method's frame.
        let mut frame = heap
            .closure_captured_frame(closure)
            .expect("a captured frame");
        while let Some(home) = heap.frame_home(frame) {
            frame = home;
        }
        let record = heap.frame_record(frame);
        assert!(
            matches!(&record.kind, ns_runtime::FrameKind::Method(method) if method.selector.to_string() == selector),
            "the block's frame is `{selector}`'s"
        );
        record.program_counter
    });
    (program_counter, statistics)
}

ns_runtime::for_each_lowering! {
    /// A copy whose frame is reified stores the program counter of each
    /// instruction of its own at which the interpreter stores it, whatever
    /// step it lowers the instruction by -- a send inlined without a test (a
    /// `super` send, a private lexical send at depth 0, a `value:` of a
    /// block the copy eliminated, a public send to `self`), a send tested
    /// by a type-case, a getter
    /// always inlined, a `MakeClosure` whose block the copy eliminated --
    /// so that the frame's divorce, at its return or at a cut whose home
    /// it is, records the one the interpreter's records.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.activation.divorce-on-pop
    fn a_reified_copy_stores_the_program_counter_of_every_instruction_the_interpreter_stores_at(lowering) {
        let mut differing = Vec::new();
        for selector in [
            "bySuper",
            "byPrivate",
            "byBlock",
            "bySelf",
            "byTested",
            "byGetter",
            "byUnused",
            "byCut",
        ] {
            let (interpreted, _) = divorced_program_counter(lowering, selector, false);
            let (compiled, statistics) = divorced_program_counter(lowering, selector, true);
            if pins_the_tiers(lowering) {
                assert!(
                    statistics.optimized_switches_reified >= 1,
                    "`{selector}` switches reified: {statistics:?}"
                );
                assert!(
                    selector != "byCut" || statistics.cuts >= 1,
                    "`byCut`'s return is cut: {statistics:?}"
                );
            }
            // A stress mode that holds the safepoint request makes the
            // interpreter store the program counter it goes on at when it
            // takes a safepoint at a return (`divorced_frames`).
            if !a_stress_mode_polls_out() && compiled != interpreted {
                differing.push(format!("`{selector}` at {compiled}, not {interpreted}"));
            }
        }
        assert!(differing.is_empty(), "divorced frames: {differing:?}");
    }
}

ns_runtime::for_each_lowering! {
    /// The `^` of a block the copy eliminated, whose home is the copy's
    /// reified frame, divorces the frame in machine code as the
    /// copy's own return does -- a debug build refuses a frame machine
    /// code returns from reified -- recording the program counter the
    /// interpreter's unwinder records.
    // spec: vm.machine.reify-only-in-twin
    // spec: vm.activation.divorce-on-pop
    fn a_block_s_return_divorces_its_home_in_a_reified_copy(lowering) {
        let (interpreted, _) = divorced_program_counter(lowering, "byReturn", false);
        let (compiled, statistics) = divorced_program_counter(lowering, "byReturn", true);
        if pins_the_tiers(lowering) {
            assert!(
                statistics.optimized_switches_reified >= 1,
                "`byReturn` switches reified: {statistics:?}"
            );
        }
        if !a_stress_mode_polls_out() {
            assert_eq!(compiled, interpreted, "`byReturn`'s divorced frame");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A block's loop switches as a method's does: the block is entered
    /// once, its 40th backward jump compiles it, records its machine entry
    /// row and switches.
    // spec: vm.machine.on-stack-replacement-at-loops
    fn a_block_with_a_loop_entered_once_switches(lowering) {
        let source = indoc! {"
            class Subject = Object new () (
              public run = (
                ^[
                  |
                    sum ::= 0.
                    index ::= 1.
                  |
                  [index <= 100000] whileTrue: [
                    sum:: sum + index.
                    index:: index + 1.
                  ].
                  sum
                ] value
              )
            ) : ()
        "};
        let (mut interpreter, class) = load_with(source, lowering);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 5_000_050_000);
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert_eq!(done.back_edge_switches, 1, "{done:?}");
            assert_eq!(done.back_edge_compiles, 1, "{done:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// While the JIT is off a backward jump neither compiles nor switches:
    /// its body is refused, as a push refuses it.
    fn no_back_edge_switches_while_the_jit_is_off(lowering) {
        let (mut interpreter, class) = load_with(LOOP_ENTERED_ONCE, lowering);
        interpreter.set_jit_enabled(false);
        let (answer, done) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, 5_000_050_000);
        assert_eq!(done.back_edge_switches, 0);
        assert_eq!(done.back_edge_compiles, 0);
    }
}

/// `chain_of`'s recursion through `count` bodies, each looping 50 turns
/// before it sends the next, so that its 40th backward jump compiles it,
/// and the last sending `loop`, a loop of 10,000 turns: the first few
/// bodies fill a small zone with code that stays active below the rest,
/// so that every later body, `loop` among them, finds no room to compile
/// into.
fn chain_ending_in_a_loop(count: usize) -> String {
    let methods: String = (0..count)
        .map(|index| {
            let next = if index + 1 == count {
                "self loop".to_string()
            } else {
                format!("(self m{}) + 1", index + 1)
            };
            formatdoc! {"
                  m{index} = (
                    |
                      index ::= 0.
                    |
                    [index < 50] whileTrue: [
                      index:: index + 1.
                    ].
                    ^{next}
                  )
            "}
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
        {methods}  loop = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 10000] whileTrue: [
              sum:: sum + 1.
              index:: index + 1.
            ].
            ^sum
          )
          public run = (
            ^self m0
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A loop whose body cannot switch into machine code -- the zone, full
    /// of the active code of the chain below it, has no room to compile
    /// it into -- counts its backward jumps out of line and tries again
    /// only every 40th, and ends the run loop's stretch only to switch:
    /// never at every turn of its 10,000.
    fn a_loop_that_cannot_switch_never_leaves_its_stretch_at_every_turn(lowering) {
        let count = 300;
        let source = chain_ending_in_a_loop(count);
        let (mut interpreter, class) = load_with(&source, lowering);
        set_zone_room(&mut interpreter, SMALL_ZONE_ROOM);
        let expected = 10_000 + count as i64 - 1;
        let before = interpreter.jit_statistics();
        for _ in 0..3 {
            assert_eq!(run(&mut interpreter, &class), expected);
        }
        let done = since(interpreter.jit_statistics(), before);
        assert_eq!(
            done.back_edge_stretch_exits + done.safepoint_resumptions,
            done.back_edge_switches,
            "every stretch that ended at a backward jump switched: {done:?}"
        );
        if lowering == Lowering::Optimized && !a_stress_mode_is_on() {
            assert!(done.zone_compactions >= 1, "the zone filled: {done:?}");
            assert!(
                done.back_edge_compiles < 10,
                "the zone holds a few of the bodies: {done:?}"
            );
            assert!(
                done.back_edge_stretch_exits <= 10,
                "not at every turn of the 30,000: {done:?}"
            );
        }
    }
}

/// Three methods `warm` runs a thousand times on `SmallInteger`s and
/// Booleans alone, so that each is optimized with its fast paths'
/// fallbacks and its conditional's non-Boolean way never run; each of
/// the others then gives one of them, once, what it never saw.
const SPECULATED: &str = indoc! {"
    class Subject = Object new () (
      class Maybe = () (
        public ifTrue: trueBlock ifFalse: falseBlock = (
          ^3
        )
      )
      total: step = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 100] whileTrue: [
          sum:: sum + step.
          index:: index + 1.
        ].
        ^sum
      )
      double: number = (
        ^number + number
      )
      choose: flag = (
        ^flag ifTrue: [1] ifFalse: [2]
      )
      public warm = (
        |
          sum ::= 0.
          index ::= 1.
        |
        [index <= 1000] whileTrue: [
          sum:: sum + (self total: 1) + (self double: index) + (self choose: index < 500).
          index:: index + 1.
        ].
        ^sum
      )
      public withFloat = (
        ^((self total: 0.5) * 2) asInteger
      )
      public withOverflow = (
        | big |
        big:: 1152921504606846975.
        ^(self double: big) - big - big + 7
      )
      public withNonBoolean = (
        ^self choose: Maybe new
      )
    ) : ()
"};

/// The budget `SPECULATED`'s methods are armed with: each runs out
/// within `warm`'s thousand calls.
const SPECULATING_BUDGET: i64 = 1_000;

/// `SPECULATED` warmed up under `lowering`, then sent `selector`:
/// its answer, and what the JIT did while it ran.
fn after_warm_up(lowering: Lowering, selector: &str) -> (i64, JitStatistics) {
    let (mut interpreter, class) = load_spending_with(SPECULATED, lowering);
    // `warm`'s frame never switches into its copy, which would inline the
    // three: each is optimized on its own, as from a caller in baseline
    // code.
    interpreter.set_optimized_switch(false);
    interpreter.set_optimization_budget(SPECULATING_BUDGET);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    // 100 for `total: 1`, twice the index for `double:`, and 1 or 2 for
    // `choose:`, over a thousand indices.
    assert_eq!(send_unary(&mut interpreter, &subject, "warm"), 1_102_501);
    let before = interpreter.jit_statistics();
    let answer = send_unary(&mut interpreter, &subject, selector);
    (answer, since(interpreter.jit_statistics(), before))
}

/// That `statistics` counts one trap where the tiers are pinned, and
/// none under the reference lowering, whose sends run uncached and so
/// record no site to speculate on.
fn assert_trapped_once(statistics: &JitStatistics, lowering: Lowering) {
    if pins_the_tiers(lowering) {
        assert_eq!(statistics.traps, 1, "{statistics:?}");
        assert_eq!(
            statistics.abandoned_optimized_bodies, 0,
            "a trap counts against no exit budget"
        );
    } else if lowering == Lowering::Reference {
        assert_eq!(statistics.traps, 0, "{statistics:?}");
    }
}

ns_runtime::for_each_lowering! {
    /// `total:`'s sum, optimized on `SmallInteger`s, given a `Float`:
    /// the fast path's failure traps, and the interpreter, running the
    /// operation again, sends it, so that the sum is right.
    // spec: vm.machine.scope-resumes-at-boundary
    fn a_float_after_warm_up_traps_once_and_answers_right(lowering) {
        let (answer, statistics) = after_warm_up(lowering, "withFloat");
        assert_eq!(answer, 100);
        assert_trapped_once(&statistics, lowering);
    }
}

ns_runtime::for_each_lowering! {
    /// `double:`, optimized on `SmallInteger`s that never overflowed,
    /// given the largest: the overflow traps, and the interpreter's
    /// send answers the `LargeInteger`.
    // spec: vm.machine.scope-resumes-at-boundary
    fn an_overflow_after_warm_up_traps_once_and_answers_right(lowering) {
        let (answer, statistics) = after_warm_up(lowering, "withOverflow");
        assert_eq!(answer, 7);
        assert_trapped_once(&statistics, lowering);
    }
}

ns_runtime::for_each_lowering! {
    /// `choose:`, optimized on Booleans, given an object with an
    /// `ifTrue:ifFalse:` of its own: the conditional traps, and the
    /// interpreter sends it.
    // spec: vm.machine.fallback-closure-as-interpreter
    fn a_non_boolean_after_warm_up_traps_once_and_answers_right(lowering) {
        let (answer, statistics) = after_warm_up(lowering, "withNonBoolean");
        assert_eq!(answer, 3);
        assert_trapped_once(&statistics, lowering);
    }
}

/// `over:and:and:and:and:and:` sums each of its six arguments a hundred
/// times into an accumulator of its own, so that each sum is a site of
/// its own; `phase:` calls it fifty times with every argument 1 but the
/// one `phase` names, which is 0.5. Phase 0 gives none a `Float`.
const ONE_FLOAT_A_PHASE: &str = indoc! {"
    class Subject = Object new () (
      over: first and: second and: third and: fourth and: fifth and: sixth = (
        |
          one ::= 0.
          two ::= 0.
          three ::= 0.
          four ::= 0.
          five ::= 0.
          six ::= 0.
          index ::= 1.
        |
        [index <= 100] whileTrue: [
          one:: one + first.
          two:: two + second.
          three:: three + third.
          four:: four + fourth.
          five:: five + fifth.
          six:: six + sixth.
          index:: index + 1.
        ].
        ^one asInteger + two asInteger + three asInteger + four asInteger
          + five asInteger + six asInteger
      )
      argument: position in: phase = (
        ^position = phase ifTrue: [0.5] ifFalse: [1]
      )
      public phase: phase = (
        |
          total ::= 0.
          index ::= 1.
        |
        [index <= 50] whileTrue: [
          total:: total
            + (self
              over: (self argument: 1 in: phase)
              and: (self argument: 2 in: phase)
              and: (self argument: 3 in: phase)
              and: (self argument: 4 in: phase)
              and: (self argument: 5 in: phase)
              and: (self argument: 6 in: phase)).
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// Each phase of `ONE_FLOAT_A_PHASE` after the first feeds a `Float`
    /// to one more of `over:and:and:and:and:and:`'s sums, each long
    /// enough for the copy made not entrant to be compiled again: each
    /// phase's site traps twice and makes the copy not entrant, until the
    /// copy past the last version, compiled without a trap, takes the
    /// remaining phases as they come. The bound holds for each body's copy
    /// whatever the stress mode, read off the trace's retirements -- a
    /// stress mode that optimizes `phase:` before its arguments vary, and
    /// switches its frame into that copy, retires `phase:`'s copies too,
    /// within their own versions --; where the tiers are pinned
    /// `over:and:and:and:and:and:`'s alone is reached.
    fn alternating_types_settle_within_the_last_version(lowering) {
        let (mut interpreter, class) = load_spending_with(ONE_FLOAT_A_PHASE, lowering);
        interpreter.set_optimization_budget(SPECULATING_BUDGET);
        let events = Rc::new(RefCell::new(Vec::new()));
        interpreter.set_trace(
            TraceSettings {
                categories: TraceCategories::default().with(TraceCategory::Deoptimize),
                filter: TraceFilter::everything(),
                printing: Printing::default(),
                print_filter: TraceFilter::everything(),
                describe_bodies: false,
            },
            Box::new(Collector(Rc::clone(&events))),
        );
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        for phase in 0..=6 {
            // Every sum is 100 but the one fed 0.5, which is 50.
            let expected = if phase == 0 { 50 * 600 } else { 50 * 550 };
            for round in 0..10 {
                assert_eq!(
                    send_number(&mut interpreter, &subject, "phase:", phase),
                    expected,
                    "phase {phase}, round {round}"
                );
            }
        }
        let statistics = since(interpreter.jit_statistics(), before);
        let last = u64::from(ns_runtime::LAST_VERSION);
        let mut retirements = std::collections::HashMap::<_, u64>::new();
        for event in events.borrow().iter() {
            if let TraceEventKind::Retired { key, .. } = &event.kind {
                let body = event.body.as_ref().map(|body| body.name.clone());
                *retirements.entry((body, key.clone())).or_default() += 1;
            }
        }
        assert!(
            retirements.values().all(|count| *count <= last + 1),
            "{retirements:?}"
        );
        assert_eq!(statistics.refused_for_good, 0, "{statistics:?}");
        if pins_the_tiers(lowering) {
            assert_eq!(statistics.made_not_entrant, last + 1, "{statistics:?}");
            assert_eq!(retirements.len(), 1, "{retirements:?}");
            assert_eq!(statistics.traps, 2 * (last + 1), "{statistics:?}");
            assert_eq!(statistics.abandoned_optimized_bodies, 0, "{statistics:?}");
        }
    }
}

/// `step:at:` sends `probe:` to a `Stranger`, where the setter of its
/// slot `doesNotUnderstand` answers it, which machine code leaves to the
/// interpreter: an exit of its optimized code at every call, and of its
/// baseline code too. The site ran, so its send is no trap.
const ALWAYS_EXITING: &str = indoc! {"
    class Subject = Object new (
      | stranger = Stranger new. |
    ) (
      class Stranger = (
        | public doesNotUnderstand ::= nil. |
      ) ()
      step: target at: value = (
        target probe: value.
        ^1 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
      )
      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (self step: stranger at: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `step:at:`'s optimized code, compiled again after each
    /// abandonment for its exits, is abandoned at every version up to one
    /// past the last, which leaves its key in baseline code for good: a
    /// second run enters no optimized code of it, and so leaves none.
    fn a_copy_abandoned_past_its_last_version_stays_in_baseline_code(lowering) {
        let (mut interpreter, class) = load_spending_with(ALWAYS_EXITING, lowering);
        // `run:`'s frame never switches into its copy: only `step:at:`'s
        // copies are entered.
        interpreter.set_optimized_switch(false);
        interpreter.set_optimization_budget(100);
        interpreter.set_jit_revival_entries(64);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "run:", 40_000), 40_000);
        let statistics = since(interpreter.jit_statistics(), before);
        assert!(statistics.refused_for_good <= 1, "{statistics:?}");
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "run:", 1_000), 1_000);
        let again = since(interpreter.jit_statistics(), before);
        if pins_the_tiers(lowering) {
            let last = u64::from(ns_runtime::LAST_VERSION);
            assert_eq!(statistics.refused_for_good, 1, "{statistics:?}");
            assert_eq!(
                statistics.abandoned_optimized_bodies,
                last + 2,
                "{statistics:?}"
            );
            assert_eq!(statistics.traps, 0, "{statistics:?}");
            assert_eq!(again.optimized_exits, 0, "{again:?}");
            assert_eq!(again.refused_for_good, 0, "{again:?}");
        }
    }
}

/// `step:with:probing:leaving:`, a method of `A`, sums `number` twenty times
/// and adds what `target` answers `probe: value`: on an `A` it is given a `Stranger`,
/// where the setter of its slot `doesNotUnderstand` answers, an exit at every call;
/// on a `B`, a subclass of `A`, a `Prober`, which answers 1 with no
/// exit, `value` itself: a `Float` sum only where `runBFloat:` gives
/// one, and a `Float` answer only where `probeB:` gives one. `quietA:`
/// gives an `A` the `Prober` too, so that its frames run its baseline
/// code with no exit, spending the body's budget.
const ONE_KEY_REFUSED: &str = indoc! {"
    class Subject = Object new (
      |
        stranger = Stranger new.
        prober = Prober new.
        a = A new.
        b = B new.
      |
    ) (
      class Stranger = (
        | public doesNotUnderstand ::= nil. |
      ) ()
      class Prober = () (
        public probe: value = (
          ^value
        )
      )
      class A = () (
        public step: target with: number probing: value leaving: isLeaving = (
          |
            sum ::= 0.
            index ::= 1.
          |
          [index <= 20] whileTrue: [
            sum:: sum + number.
            index:: index + 1.
          ].
          isLeaving ifTrue: [
            target probe: value.
            ^sum asInteger + 1
          ].
          ^(sum asInteger + (target probe: value)) asInteger
        )
      )
      class B = A () ()
      public runA: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (a step: stranger with: 1 probing: 1 leaving: true).
          index:: index + 1.
        ].
        ^sum
      )
      public runB: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (b step: prober with: 1 probing: 1 leaving: false).
          index:: index + 1.
        ].
        ^sum
      )
      public runBFloat: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (b step: prober with: 0.5 probing: 1 leaving: false).
          index:: index + 1.
        ].
        ^sum
      )
      public probeB: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (b step: prober with: 1 probing: 0.5 leaving: false).
          index:: index + 1.
        ].
        ^sum
      )
      public quietA: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (a step: prober with: 1 probing: 1 leaving: false).
          index:: index + 1.
        ].
        ^sum
      )
      public mixed: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (self quietA: 10) + (b step: prober with: 1 probing: 1 leaving: false).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `step:with:probing:leaving:`'s copy for an `A` is refused for good, and
    /// its copy for a `B`, made not entrant by a trap at its sum
    /// afterwards, is compiled again while the frames on an `A`, ten for
    /// each on a `B` and none exiting, spend most of the body's budget: a
    /// run-out of the refused pair's leaves the budget armed for the
    /// other key's recompile, never parked. The recompiled copy is there
    /// to trap at the probe's sum, which it still speculates on.
    fn a_key_refused_for_good_does_not_starve_another_key(lowering) {
        let (mut interpreter, class) = load_spending_with(ONE_KEY_REFUSED, lowering);
        // The drivers' frames never switch into their copies, which would
        // inline `step:with:probing:leaving:`: only that body's copies are entered.
        interpreter.set_optimized_switch(false);
        interpreter.set_optimization_budget(100);
        interpreter.set_jit_revival_entries(64);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let start = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "runA:", 40_000), 40_000 * 21);
        let refused = since(interpreter.jit_statistics(), start);
        assert_eq!(send_number(&mut interpreter, &subject, "runB:", 2_000), 2_000 * 21);
        assert_eq!(send_number(&mut interpreter, &subject, "runBFloat:", 3), 3 * 11);
        let retired = since(interpreter.jit_statistics(), start);
        assert_eq!(
            send_number(&mut interpreter, &subject, "mixed:", 5_000),
            5_000 * (10 * 21 + 21)
        );
        let before = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "probeB:", 3), 3 * 20);
        let probed = since(interpreter.jit_statistics(), before);
        let after = since(interpreter.jit_statistics(), start);
        if pins_the_tiers(lowering) {
            assert_eq!(refused.refused_for_good, 1, "{refused:?}");
            assert_eq!(retired.made_not_entrant, 1, "{retired:?}");
            assert!(probed.traps >= 1, "the B copy compiled again: {probed:?}");
            assert_eq!(after.refused_for_good, 1, "{after:?}");
        }
    }
}

/// `add:`, a method of `A` that sums its argument twenty times, run on an
/// `A` and on a `B`, a subclass, so that it has a copy for each key, each
/// compiled while the sum's site never trapped: both speculate that the
/// sum is a `SmallInteger`'s, which a `Float` argument fails.
const TWO_COPIES_ONE_SITE: &str = indoc! {"
    class Subject = Object new (
      |
        a = A new.
        b = B new.
      |
    ) (
      class A = () (
        public add: number = (
          |
            sum ::= 0.
            index ::= 1.
          |
          [index <= 20] whileTrue: [
            sum:: sum + number.
            index:: index + 1.
          ].
          ^sum asInteger
        )
      )
      class B = A () ()
      public runA: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (a add: 1).
          index:: index + 1.
        ].
        ^sum
      )
      public runB: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (b add: 1).
          index:: index + 1.
        ].
        ^sum
      )
      public probeA: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (a add: 0.5).
          index:: index + 1.
        ].
        ^sum
      )
      public probeB: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (b add: 0.5).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A copy's first trap at a site is no repeat although another copy
    /// trapped there first: `add:`'s copy for an `A` traps at the sum and
    /// sets the site's trapped bit, which the copy for a `B`, compiled
    /// while it was clear, still expresses the check of. Its own first
    /// trap there leaves it entrant; its second, a check it expressed
    /// failing again, makes it not entrant.
    fn a_copys_first_trap_where_another_trapped_is_no_repeat(lowering) {
        let (mut interpreter, class) = load_spending_with(TWO_COPIES_ONE_SITE, lowering);
        // The drivers' frames never switch into their copies, which would
        // inline `add:`, nor do `add:`'s own frames go back into its copy
        // after a trap: only `add:`'s copies are entered, once a call.
        interpreter.set_optimized_switch(false);
        interpreter.set_optimization_budget(100);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_number(&mut interpreter, &subject, "runA:", 2_000), 2_000 * 20);
        assert_eq!(send_number(&mut interpreter, &subject, "runB:", 2_000), 2_000 * 20);
        let start = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "probeA:", 1), 10);
        let after_a = since(interpreter.jit_statistics(), start);
        assert_eq!(send_number(&mut interpreter, &subject, "probeB:", 1), 10);
        let after_b = since(interpreter.jit_statistics(), start);
        assert_eq!(send_number(&mut interpreter, &subject, "probeB:", 1), 10);
        let after_repeat = since(interpreter.jit_statistics(), start);
        if pins_the_tiers(lowering) {
            assert_eq!((after_a.traps, after_a.made_not_entrant), (1, 0), "{after_a:?}");
            assert_eq!((after_b.traps, after_b.made_not_entrant), (2, 0), "{after_b:?}");
            assert_eq!(
                (after_repeat.traps, after_repeat.made_not_entrant),
                (3, 1),
                "{after_repeat:?}"
            );
        }
    }
}

/// `add:`, whose sum starts at its argument and is added to `0.5` twenty
/// times, run with a `Float` start while its copy is compiled: the sum's
/// loop phi is a `Float64`, its entry checked (`Node::TaggedToFloat`),
/// which a `SmallInteger` start fails. The addition's receiver is always
/// the `Float`, so its site never sees another and a later compile would
/// speculate on the entry again, but for the trap's record.
const LOOP_ENTRY_TRAPS: &str = indoc! {"
    class Subject = Object new () (
      add: start = (
        |
          sum ::= start.
          index ::= 1.
        |
        [index <= 20] whileTrue: [
          sum:: 0.5 + sum.
          index:: index + 1.
        ].
        ^sum
      )
      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (add: 1.5) asInteger.
          index:: index + 1.
        ].
        ^sum
      )
      public probe: start = (
        ^(add: start) asInteger
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A loop's entry check rests on no site, yet the copy counts it as
    /// one (`jit::NO_SITE`): its first trap leaves the copy entrant, its
    /// second, the check failing again, makes it not entrant.
    // spec: vm.machine.raw-area
    fn a_copy_whose_loop_entry_traps_twice_is_retired(lowering) {
        let (mut interpreter, class) = load_spending_with(LOOP_ENTRY_TRAPS, lowering);
        // The driver's frame never switches into its copy, which would
        // inline `add:`: only `add:`'s copy is entered, once a call.
        interpreter.set_optimized_switch(false);
        interpreter.set_optimization_budget(100);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_number(&mut interpreter, &subject, "run:", 2_000), 2_000 * 11);
        let start = interpreter.jit_statistics();
        assert_eq!(send_number(&mut interpreter, &subject, "probe:", 1), 11);
        let first = since(interpreter.jit_statistics(), start);
        assert_eq!(send_number(&mut interpreter, &subject, "probe:", 1), 11);
        let second = since(interpreter.jit_statistics(), start);
        if pins_the_tiers(lowering) {
            assert_eq!((first.traps, first.made_not_entrant), (1, 0), "{first:?}");
            assert_eq!((second.traps, second.made_not_entrant), (2, 1), "{second:?}");
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A loop whose entry brings a `Float` and then, again and again, a
    /// `SmallInteger` retires its copy once: the trap is recorded on the
    /// body (`JitSlot::entries_trapped`), so the copy compiled next leaves
    /// the loop's phi tagged, converts nothing at its entry and traps
    /// there no more.
    // spec: vm.machine.raw-area
    fn a_loop_entry_that_traps_retires_its_copy_at_most_once(lowering) {
        let (mut interpreter, class) = load_spending_with(LOOP_ENTRY_TRAPS, lowering);
        interpreter.set_optimized_switch(false);
        interpreter.set_optimization_budget(100);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let start = interpreter.jit_statistics();
        let mut halfway = start;
        for round in 0..40 {
            if round == 20 {
                halfway = interpreter.jit_statistics();
            }
            assert_eq!(send_number(&mut interpreter, &subject, "run:", 200), 200 * 11);
            assert_eq!(send_number(&mut interpreter, &subject, "probe:", 1), 11);
        }
        let all = since(interpreter.jit_statistics(), start);
        let late = since(interpreter.jit_statistics(), halfway);
        if pins_the_tiers(lowering) {
            assert_eq!(all.made_not_entrant, 1, "{all:?}");
            assert!(all.optimized_bodies >= 2, "a copy was compiled again: {all:?}");
            assert_eq!(late.traps, 0, "{late:?}");
        }
    }
}

/// A module whose `make` answers an instance of a nested class whose
/// application only that instance's class object names: once the
/// instance is dropped, a full collection reclaims the application and
/// its dispatch id.
const DISPATCH_ID_TABLE: &str = indoc! {"
    class Outer = () (
      class Inner = () ()
      public make = (
        ^Inner new
      )
    )
"};

/// The dispatch id of `value`'s class's application, and that
/// application's index.
fn dispatch_id_and_application(
    interpreter: &mut Interpreter,
    value: &Root,
) -> (ns_runtime::DispatchId, ns_runtime::ApplicationIndex) {
    interpreter.enter(|mutator| {
        let value = mutator.fetch(value);
        let class = mutator.class_of(value);
        (
            mutator.heap().dispatch_id(value),
            mutator
                .heap()
                .class_application_index(class)
                .expect("an application"),
        )
    })
}

/// The table from dispatch id back to application answers, for the id an
/// application was minted, that application: what the optimizing
/// compiler's snapshot of a callee's receiver reads.
#[test]
fn a_minted_dispatch_id_answers_its_application() {
    let (mut interpreter, class) = load_with(DISPATCH_ID_TABLE, Lowering::Optimized);
    let outer = expect_ok(interpreter.instantiate(&class, &[]), "an Outer");
    let inner = expect_ok(
        interpreter.send(&outer, Symbol::intern("make"), &[]),
        "make",
    );
    for value in [&outer, &inner] {
        let (id, application) = dispatch_id_and_application(&mut interpreter, value);
        assert_eq!(
            interpreter.application_of_dispatch_id(id),
            Some(application)
        );
    }
}

/// A full collection that reclaims an application clears its id's row,
/// so that an id minted again never answers the application it named
/// before. A debug build's, as `collect_now` is.
#[cfg(debug_assertions)]
// spec: vm.dispatch.freed-ids-scrubbed
#[test]
fn a_reclaimed_dispatch_id_answers_none() {
    let (mut interpreter, class) = load_with(DISPATCH_ID_TABLE, Lowering::Optimized);
    let outer = expect_ok(interpreter.instantiate(&class, &[]), "an Outer");
    let inner = expect_ok(
        interpreter.send(&outer, Symbol::intern("make"), &[]),
        "make",
    );
    let (id, application) = dispatch_id_and_application(&mut interpreter, &inner);
    assert_eq!(
        interpreter.application_of_dispatch_id(id),
        Some(application)
    );
    drop(inner);
    drop(outer);
    interpreter.collect_now();
    assert_eq!(interpreter.application_of_dispatch_id(id), None);
}

/// `run: count` adds, `count` times over, twice each of 1 to 10 through
/// `apply:to:`, which values the block it is handed: the block `to:do:`
/// is handed makes a block at every pass, and both are eliminated where
/// `run:`'s copy inlines `to:do:`, `apply:to:` and the two blocks.
/// `run: count` answers `count * 110`.
const BLOCKS_IN_A_TO_DO_LOOP: &str = indoc! {"
    class Subject = Object new () (
      apply: action to: value = (
        ^action value: value
      )

      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          1 to: 10 do: [:step | sum:: sum + (self apply: [:value | value * 2] to: step)].
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A `to:do:` loop whose copy inlines `to:do:` with its block, and the
    /// block that block makes at every pass with the method it is handed
    /// to, creates neither: no exit makes a block, and the 1,000 passes
    /// allocate fewer objects than the 100 blocks `to:do:` is handed --
    /// counted as the objects the space holds, which nothing but a
    /// collection lowers, over a run no collection interrupts. The answer
    /// is the interpreter's.
    fn a_to_do_loop_inlined_with_its_block_creates_no_closure(lowering) {
        let (mut interpreter, class) = load_customizing(BLOCKS_IN_A_TO_DO_LOOP, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("run:", 11000),
            3,
        );
        let before = interpreter.jit_statistics();
        let collected = |interpreter: &Interpreter| {
            let collector = interpreter.collector_statistics();
            (collector.scavenges, collector.collections)
        };
        let collections = collected(&interpreter);
        let objects = interpreter.heap_statistics().live_objects;
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 11000);
        let allocated = interpreter
            .heap_statistics()
            .live_objects
            .saturating_sub(objects);
        let done = since(interpreter.jit_statistics(), before);
        // The stress mode `FORCE_DEOPTS` forces the copy out at its interrupt
        // points, which the counts below would see.
        if !pinned || StressMode::ForceDeopts.is_on_in_environment() {
            return;
        }
        assert_eq!(done.materialized_blocks, 0, "{done:?}");
        assert_eq!(done.optimized_exits, 0, "{done:?}");
        assert_eq!(
            collected(&interpreter),
            collections,
            "no collection lowered the count"
        );
        assert!(allocated < 100, "{allocated} objects for 1,000 passes");
    }
}

/// `find: target` answers ten times `target` from inside the block it
/// hands `to:do:`, by a `^` out of it; `run: count` sums `find: 7` over
/// `count` passes, answering `count * 70`.
const A_RETURN_FROM_A_TO_DO_BLOCK: &str = indoc! {"
    class Subject = Object new () (
      find: target = (
        1 to: 100 do: [:each | each = target ifTrue: [^each * 10]].
        ^0
      )

      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (self find: 7).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A `^` from a block inlined into the copy, whose home -- `find:` --
    /// the copy inlined too, is a jump to that home's return: no cut runs
    /// and no exit leaves the copy, where a block run as a closure cuts its
    /// way back to its home at every return. The answer is the
    /// interpreter's.
    fn a_non_local_return_from_an_inlined_block_jumps_to_its_home_s_return(lowering) {
        let (mut interpreter, class) = load_customizing(A_RETURN_FROM_A_TO_DO_BLOCK, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("run:", 7000),
            3,
        );
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 7000);
        let done = since(interpreter.jit_statistics(), before);
        // The stress mode `FORCE_DEOPTS` forces the copy out at its interrupt
        // points, which the counts below would see.
        if !pinned || StressMode::ForceDeopts.is_on_in_environment() {
            return;
        }
        assert_eq!(done.cuts, 0, "{done:?}");
        assert_eq!(done.optimized_exits, 0, "{done:?}");
    }
}

/// `remember:` makes a block that `keep:` stores in a slot, where
/// `apply:` finds it: the block escapes, so it is created -- by
/// `remember:`'s own code, which `run:`'s copy sends rather than inlines,
/// since an inlined scope would leave the copy at every `MakeClosure`.
/// `run: count` answers `count * (count - 1)`.
const AN_ESCAPING_BLOCK: &str = indoc! {"
    class Subject = Object new (
      | stored ::= nil. |
    ) (
      keep: action = (
        stored:: action.
        ^0
      )

      remember: index = (
        self keep: [:value | value * 2].
        ^index
      )

      apply: value = (
        ^stored value: value
      )

      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          self remember: index.
          sum:: sum + (self apply: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block that escapes -- stored in a slot -- is created by its
    /// `MakeClosure` in the code of the body that makes it, which the copy
    /// does not inline: the copy inlines the rest, never leaves its code
    /// and makes no block of its own. The answer is the interpreter's.
    fn a_block_that_escapes_is_made_by_a_body_the_copy_sends(lowering) {
        let (mut interpreter, class) = load_customizing(AN_ESCAPING_BLOCK, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("run:", 9900),
            1,
        );
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 9900);
        let done = since(interpreter.jit_statistics(), before);
        // The stress modes `FORCE_DEOPTS` and `DISCARD_OPTIMIZED` force the
        // copy out at its interrupt points, which the counts below would see.
        if !pinned
            || StressMode::ForceDeopts.is_on_in_environment()
            || StressMode::DiscardOptimized.is_on_in_environment()
        {
            return;
        }
        assert_eq!(done.optimized_exits, 0, "{done:?}");
        assert_eq!(done.materialized_blocks, 0, "{done:?}");
    }
}

/// `bump:` and `early:` hand a `Truthy` -- no Boolean, whose `ifTrue:`
/// evaluates its argument -- the fallback closure of an inlined
/// conditional, a block that reads and writes its home's `count` by
/// reference, and `early:`'s returns from its home; `bump:`'s sends `one`,
/// which weighs too much to inline, an interrupt point inside the inlined
/// block. `bump:` answers 11,
/// `early:` 400, and `run: count` sums both `count` times, `count * 411`.
const A_FALLBACK_BLOCK_WRITES_ITS_HOME_S_LOCAL: &str = indoc! {"
    class Subject = Object new (
      | truthy = Truthy new. |
    ) (
      class Truthy = () (
        public ifTrue: action = (
          ^action value
        )
      )

      one = (
        ^1 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
      )

      bump: condition = (
        | count ::= 0. |
        condition ifTrue: [count:: count + self one].
        count:: count + 10.
        ^count
      )

      early: condition = (
        | count ::= 3. |
        condition ifTrue: [
          count:: count + 1.
          ^count * 100
        ].
        ^count
      )

      public run: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (self bump: truthy) + (self early: truthy).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A fallback closure, which reaches its home's local by reference, is
    /// eliminated where the copy inlines the `ifTrue:` it is handed: its
    /// reads and writes of `count` are its home's register, and its `^`
    /// its home's return -- no exit makes a block, and 100 passes allocate
    /// none of the 200 closures, over a run no collection interrupts.
    /// Under the stress mode `FORCE_DEOPTS` the copy leaves inside the inlined
    /// blocks, whose closures the exits make, retaining their home's
    /// registers, and the interpreter's answer stands either way.
    fn a_fallback_block_reaching_its_home_by_reference_is_eliminated(lowering) {
        let (mut interpreter, class) =
            load_customizing(A_FALLBACK_BLOCK_WRITES_ITS_HOME_S_LOCAL, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        let pinned = run_until_inlining(
            &mut interpreter,
            &class,
            &subject,
            lowering,
            ("run:", 41100),
            5,
        );
        let before = interpreter.jit_statistics();
        let collected = |interpreter: &Interpreter| {
            let collector = interpreter.collector_statistics();
            (collector.scavenges, collector.collections)
        };
        let collections = collected(&interpreter);
        let objects = interpreter.heap_statistics().live_objects;
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 41100);
        let allocated = interpreter
            .heap_statistics()
            .live_objects
            .saturating_sub(objects);
        let done = since(interpreter.jit_statistics(), before);
        if pinned && !StressMode::ForceDeopts.is_on_in_environment() {
            assert_eq!(done.materialized_blocks, 0, "{done:?}");
            assert_eq!(done.optimized_exits, 0, "{done:?}");
            assert_eq!(collected(&interpreter), collections, "no collection lowered the count");
            assert!(allocated < 100, "{allocated} objects for 200 closures");
        }

        // Run first with nothing optimized, so that the copies the stress mode
        // `FORCE_DEOPTS` compiles afterwards read full caches and eliminate
        // the blocks: a copy compiled from empty ones would be left at its
        // forced exits before its speculations ever trapped.
        let (mut deoptimized, class) =
            load_with(A_FALLBACK_BLOCK_WRITES_ITS_HOME_S_LOCAL, lowering);
        deoptimized.set_stress(StressMode::CompileEarly, true);
        let subject = expect_ok(deoptimized.instantiate(&class, &[]), "instantiate");
        assert_eq!(send_integer(&mut deoptimized, &subject, "run:", 100), 41100);
        deoptimized.set_stress(StressMode::ForceDeopts, true);
        let before = deoptimized.jit_statistics();
        for _ in 0..5 {
            assert_eq!(send_integer(&mut deoptimized, &subject, "run:", 100), 41100);
        }
        let done = since(deoptimized.jit_statistics(), before);
        // A stress mode that compiles copies before the caches fill, or frees
        // them, leaves no copy that eliminates the blocks to be forced out.
        if pins_the_tiers(lowering) {
            assert!(done.materialized_blocks > 0, "{done:?}");
        }
    }
}

/// `source` loaded under `lowering`, every body's budget
/// `OPTIMIZING_BUDGET`, and an instance of its class: what the
/// recompilee walk's tests run, each body compiled at its second entry.
fn walking(source: &str, lowering: Lowering) -> (Interpreter, Root, Root) {
    let (mut interpreter, class) = load_spending_with(source, lowering);
    interpreter.set_optimization_budget(OPTIMIZING_BUDGET);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    (interpreter, class, subject)
}

/// How many optimized copies `selector`'s body on `class`'s instance
/// side has.
fn copies_of(interpreter: &mut Interpreter, class: &Root, selector: &str) -> usize {
    interpreter.jit_customized_copies(class, MethodSide::Instance, Symbol::intern(selector))
}

/// How many bodies the copies of `selector`'s body on `class`'s instance
/// side inlined.
fn inlined_by(interpreter: &mut Interpreter, class: &Root, selector: &str) -> usize {
    interpreter.jit_inlined_bodies(class, MethodSide::Instance, Symbol::intern(selector))
}

/// `run`'s loop sending `weigh:`, a body that spends about twice what a
/// turn of the loop spends and weighs less than a method callee's limit,
/// so that its budget runs out first while `run`'s plan would inline it.
/// `run` answers 4950.
const A_SMALL_HOT_CALLEE: &str = indoc! {"
    class Subject = Object new () (
      weigh: value = (
        ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self weigh: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The run-out of a callee the caller's inlining plan would inline
    /// requests the caller, whose copy inlines it, rather than the callee
    /// alone (`docs/design/execution.md`, "Inlining", "The recompilee walk"):
    /// `weigh:` is never optimized on its own. Pinned under the optimized
    /// lowering alone, whose caches give the plan its receivers, and under
    /// no stress mode that changes which copy runs when
    /// (`pins_the_tiers`): the stress mode `OPTIMIZE_EARLY` requests every body
    /// at its first spend, and the others free or compile again what the
    /// walk chose.
    fn a_small_hot_callee_requests_its_caller_s_optimization(lowering) {
        let (mut interpreter, class, subject) = walking(A_SMALL_HOT_CALLEE, lowering);
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 4950);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        assert_eq!(copies_of(&mut interpreter, &class, "run"), 1, "`run` is requested");
        assert_eq!(copies_of(&mut interpreter, &class, "weigh:"), 0, "`weigh:` is not");
        assert!(inlined_by(&mut interpreter, &class, "run") >= 1);
    }
}

/// `run` sending `sumOf` 300 times, which hands `each:upTo:` a block
/// that spends about twice what a turn of its loop spends, for ten
/// turns: the block's budget runs out first, while its home, `sumOf`,
/// called a few dozen times by then, spends a few instructions a call.
/// `once` hands it the same block for two hundred turns, from a home
/// called once a run, whose second call spends the block's budget, the
/// home compiled by then. `onceAfterALoop` hands it the block for a
/// thousand turns after a loop of its own. `run` answers 13500, `once`
/// 19900, `onceAfterALoop` 499500.
const A_HOT_BLOCK: &str = indoc! {"
    class Subject = Object new () (
      each: block upTo: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (block value: index).
          index:: index + 1.
        ].
        ^sum
      )
      sumOf = (
        ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: 10
      )
      public run = (
        |
          total ::= 0.
          count ::= 0.
        |
        [count < 300] whileTrue: [
          total:: total + self sumOf.
          count:: count + 1.
        ].
        ^total
      )
      public once = (
        ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: 200
      )
      public onceAfterALoop = (
        |
          warm ::= 0.
        |
        [warm < 100] whileTrue: [warm:: warm + 1].
        ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: 1000
      )
    ) : ()
"};

/// `few` and `several`, loopless homes that hand `each:upTo:` a block
/// spending about twice what a turn of its loop spends, sent by `calls:`
/// and `severalCalls:` from their loops: compiled code, whose calls enter
/// the homes' machine code through its prologue, which counts the call.
/// `few`'s block runs out within its home's first few such calls,
/// `several`'s after more than `LEAST_HOME_CALLS` of them. `few` answers
/// 4950, `several` 990.
const HOMES_CALLED_FROM_COMPILED_CODE: &str = indoc! {"
    class Subject = Object new () (
      each: block upTo: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (block value: index).
          index:: index + 1.
        ].
        ^sum
      )
      few = (
        ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: 100
      )
      several = (
        ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: 45
      )
      public calls: times = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < times] whileTrue: [
          total:: total + self few.
          index:: index + 1.
        ].
        ^total
      )
      public severalCalls: times = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < times] whileTrue: [
          total:: total + self several.
          index:: index + 1.
        ].
        ^total
      )
    ) : ()
"};

/// `selector` sent to `subject` with the `SmallInteger` `count`,
/// answering the `SmallInteger` it answers.
fn send_count(interpreter: &mut Interpreter, subject: &Root, selector: &str, count: i64) -> i64 {
    let argument = interpreter.stash(ns_runtime::Value::small_integer(count));
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern(selector),
            std::slice::from_ref(&argument),
        ),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// A home called from compiled code a few times -- each call through
    /// its prologue, which counts it -- is not requested, and one called
    /// more than `LEAST_HOME_CALLS` times is: `few`'s block runs out at
    /// its home's first counted call, `several`'s at its fifth. The
    /// callers run once with no call first, so that they are compiled.
    fn a_home_is_requested_at_its_least_calls(lowering) {
        let source = HOMES_CALLED_FROM_COMPILED_CODE;
        let (mut interpreter, class, subject) = walking(source, lowering);
        for _ in 0..2 {
            assert_eq!(send_count(&mut interpreter, &subject, "calls:", 0), 0);
        }
        let before = interpreter.jit_statistics();
        assert_eq!(send_count(&mut interpreter, &subject, "calls:", 3), 14_850);
        let after = interpreter.jit_statistics();
        if pins_the_tiers(lowering) {
            assert_eq!(copies_of(&mut interpreter, &class, "few"), 0, "a home called once");
            assert!(
                after.optimized_bodies > before.optimized_bodies,
                "its block is requested: {after:?}"
            );
            assert_eq!(after.recompilees_above, before.recompilees_above, "{after:?}");
        }
        // Each home in a world of its own, its callee's feedback and budget
        // the other's to share otherwise.
        let (mut interpreter, class, subject) = walking(source, lowering);
        for _ in 0..2 {
            assert_eq!(send_count(&mut interpreter, &subject, "severalCalls:", 0), 0);
        }
        assert_eq!(send_count(&mut interpreter, &subject, "severalCalls:", 6), 5_940);
        if pins_the_tiers(lowering) {
            assert_eq!(
                copies_of(&mut interpreter, &class, "several"),
                1,
                "a home called five times"
            );
        }
    }
}

ns_runtime::for_each_lowering! {
    /// A block's run-out walks to its home, not its sender: `sumOf`, whose
    /// plan inlines `each:upTo:` and the block in it, is requested, though its
    /// own budget is far from spent, called often enough for its copy to
    /// be entered (`LEAST_HOME_CALLS`), and `each:upTo:` is not. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn a_block_s_run_out_requests_its_home(lowering) {
        let (mut interpreter, class, subject) = walking(A_HOT_BLOCK, lowering);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 13_500);
        assert_eq!(send_unary(&mut interpreter, &subject, "run"), 13_500);
        if !pins_the_tiers(lowering) {
            return;
        }
        assert_eq!(copies_of(&mut interpreter, &class, "sumOf"), 1, "the home is requested");
        assert_eq!(copies_of(&mut interpreter, &class, "each:upTo:"), 0);
        assert!(
            inlined_by(&mut interpreter, &class, "sumOf") >= 2,
            "`each:` and the block"
        );
    }
}

ns_runtime::for_each_lowering! {
    /// A home whose calls its budget never counted is not requested: its
    /// running activation never enters a copy until on-stack replacement
    /// into optimized code, and the copy would wait for its next call,
    /// while the block's own is entered at the loop's next turn. `once`,
    /// sent from the host, whose push enters past the prologue, has
    /// counted no call when its block runs out in its second call; the
    /// block is requested itself. `a_home_is_requested_at_its_least_calls`
    /// pins the count itself.
    fn a_home_called_a_few_times_is_not_requested(lowering) {
        let (mut interpreter, class, subject) = walking(A_HOT_BLOCK, lowering);
        let before = interpreter.jit_statistics();
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "once"), 19_900);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        let after = interpreter.jit_statistics();
        assert_eq!(copies_of(&mut interpreter, &class, "once"), 0, "the home is not requested");
        assert!(
            after.optimized_bodies > before.optimized_bodies,
            "the block is: {after:?}"
        );
        assert_eq!(after.recompilees_above, before.recompilees_above, "{after:?}");
    }
}

ns_runtime::for_each_lowering! {
    /// A home's back edges spend its budget as its calls do, so a home
    /// with a loop of its own cannot show its calls: `onceAfterALoop`,
    /// called once, whose loop ran before it hands its block on and left
    /// the budget spent as by many calls, is not requested; its block is.
    fn a_home_whose_loop_ran_once_is_not_requested(lowering) {
        let (mut interpreter, class, subject) = walking(A_HOT_BLOCK, lowering);
        let before = interpreter.jit_statistics();
        assert_eq!(send_unary(&mut interpreter, &subject, "onceAfterALoop"), 499_500);
        if !pins_the_tiers(lowering) {
            return;
        }
        let after = interpreter.jit_statistics();
        assert_eq!(
            copies_of(&mut interpreter, &class, "onceAfterALoop"),
            0,
            "the home is not requested"
        );
        assert!(
            after.optimized_bodies > before.optimized_bodies,
            "the block is: {after:?}"
        );
        assert_eq!(after.recompilees_above, before.recompilees_above, "{after:?}");
    }
}

/// `apply:to:`, taking a block, sent by `relay:to:`, which `step:` sends
/// with a block of its own, `run` sending `step:` a hundred times:
/// `apply:to:` spends the most, weighs more than a method callee's limit
/// -- so that `relay:to:`'s own plan, in which the block is a parameter,
/// would not inline it -- and less than the limit a block made in the
/// compile raises it to, so that `step:`'s plan inlines it. `run`
/// answers 9900.
const A_METHOD_TAKING_A_BLOCK: &str = indoc! {"
    class Subject = Object new () (
      apply: block to: value = (
        ^(block value: value) + (value * 3) + (value * 5) + (value * 7) + (value * 11) + (value * 13) - (value * 39)
      )
      relay: block to: value = (
        ^self apply: block to: value
      )
      step: index = (
        ^self relay: [:each | each + each] to: index
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self step: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The run-out of a method that takes a block walks to the block's
    /// home, past its sender: `relay:to:` would not inline `apply:to:`,
    /// `step:`, the block's home, would, and is requested, or `run`, its
    /// sender, whose plan inlines it in turn. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn a_method_taking_a_block_requests_the_block_s_home(lowering) {
        let (mut interpreter, class, subject) = walking(A_METHOD_TAKING_A_BLOCK, lowering);
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 9900);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        let home = copies_of(&mut interpreter, &class, "step:");
        let sender = copies_of(&mut interpreter, &class, "run");
        assert_eq!(home + sender, 1, "the home, or its sender, is requested");
        assert_eq!(copies_of(&mut interpreter, &class, "apply:to:"), 0);
        assert_eq!(copies_of(&mut interpreter, &class, "relay:to:"), 0);
    }
}

ns_runtime::for_each_lowering! {
    /// A home standing inside a loop of its own spent its budget on that
    /// loop's back edges, which say nothing of how often it is called: the
    /// walk does not go up to it. `run`'s loop hands `relay:to:` a block of
    /// its own; `apply:to:`'s run-out requests `apply:to:` itself, where
    /// the walk from a home called often requests the home (above).
    fn a_home_inside_its_own_loop_is_not_requested(lowering) {
        let (mut interpreter, class, subject) =
            walking(A_METHOD_TAKING_A_BLOCK_IN_A_LOOP, lowering);
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 9900);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        assert!(
            copies_of(&mut interpreter, &class, "apply:to:") >= 1,
            "the walk answers the frame that ran out"
        );
    }
}

/// `A_METHOD_TAKING_A_BLOCK` with the block made in `run`'s own loop.
/// `run` answers 9900.
const A_METHOD_TAKING_A_BLOCK_IN_A_LOOP: &str = indoc! {"
    class Subject = Object new () (
      apply: block to: value = (
        ^(block value: value) + (value * 3) + (value * 5) + (value * 7) + (value * 11) + (value * 13) - (value * 39)
      )
      relay: block to: value = (
        ^self apply: block to: value
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self relay: [:each | each + each] to: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `run:` sending `weigh:` to the receivers of an array in turn: an `A`,
/// whose `weigh:` any plan inlines, and an `H`, whose `weigh:` weighs
/// more than any plan inlines, so that the site's type-case sends every
/// other receiver; then a `B`, whose `weigh:` a plan would inline. `run:`
/// answers 5000 for the first array and 4950 for the second.
const A_CALLER_OPTIMIZED_FIRST: &str = indoc! {"
    class Subject = Object new () (
      class A = Object new () (
        public weigh: value = (
          ^value + 1
        )
      )
      class B = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
        )
      )
      class H = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) + (value * 11) + (value * 13) + (value * 17) + (value * 19) - (value * 74)
        )
      )
      public first = (
        ^(Array new: 2)
          at: 1 put: A new;
          at: 2 put: H new;
          yourself
      )
      public second = (
        ^(Array new: 1)
          at: 1 put: B new;
          yourself
      )
      public classB = (
        ^B
      )
      public run: receivers = (
        |
          sum ::= 0.
          index ::= 0.
          count = receivers size.
        |
        [index < 100] whileTrue: [
          sum:: sum + ((receivers at: (index \\\\ count) + 1) weigh: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `subject`'s `run:` with `receivers`, answering the `SmallInteger` it
/// answers.
fn run_with(interpreter: &mut Interpreter, subject: &Root, receivers: &Root) -> i64 {
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern("run:"),
            std::slice::from_ref(receivers),
        ),
        "run:",
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("run: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// The walk stops at a caller running optimized code compiled lately:
    /// `run:`'s copy, installed while its site saw an `A` and an `H`,
    /// sends a `B`, whose `weigh:`'s run-out requests `weigh:` itself --
    /// a request for `run:` would be dropped, its key having a copy.
    /// Pinned as `a_small_hot_callee_requests_its_caller_s_optimization`
    /// is.
    fn the_walk_stops_at_young_optimized_code(lowering) {
        let (mut interpreter, class, subject) = walking(A_CALLER_OPTIMIZED_FIRST, lowering);
        let first = class_answered(&mut interpreter, &subject, "first");
        let second = class_answered(&mut interpreter, &subject, "second");
        for _ in 0..8 {
            assert_eq!(run_with(&mut interpreter, &subject, &first), 5000);
        }
        let pinned = pins_the_tiers(lowering);
        if pinned {
            assert_eq!(copies_of(&mut interpreter, &class, "run:"), 1, "`run:` first");
        }
        for _ in 0..8 {
            assert_eq!(run_with(&mut interpreter, &subject, &second), 4950);
        }
        if !pinned {
            return;
        }
        let class_b = class_answered(&mut interpreter, &subject, "classB");
        assert_eq!(copies_of(&mut interpreter, &class_b, "weigh:"), 1, "`B>>weigh:` alone");
        assert_eq!(copies_of(&mut interpreter, &class, "run:"), 1);
    }
}

/// `run` sending a chain of eleven sends, `link11:` to `link1:`, each
/// tiny, the last sending `weigh:`, which spends the most: every caller's
/// plan would inline the body it sends. `run` answers 4950.
fn a_long_chain() -> String {
    let links: String = (1..=11)
        .map(|link| {
            let next = if link == 1 {
                "weigh:".to_owned()
            } else {
                format!("link{}:", link - 1)
            };
            format!("  link{link}: value = (\n    ^self {next} value\n  )\n")
        })
        .collect();
    formatdoc! {"
        class Subject = Object new () (
          weigh: value = (
            ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
          )
        {links}  public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 100] whileTrue: [
              sum:: sum + (self link11: index).
              index:: index + 1.
            ].
            ^sum
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// The walk goes up at most `RECOMPILEE_SEARCH_LENGTH`, ten, frames:
    /// from `weigh:` to `link10:`, which is requested, though `link11:`
    /// and `run` would inline it too. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn the_walk_stops_after_ten_frames(lowering) {
        let (mut interpreter, class, subject) = walking(&a_long_chain(), lowering);
        // Three runs: `weigh:` runs out in the second, and a fourth would
        // run `run`'s own budget out.
        for _ in 0..3 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 4950);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        assert_eq!(copies_of(&mut interpreter, &class, "link10:"), 1, "ten frames up");
        for selector in ["weigh:", "link1:", "link9:", "link11:", "run"] {
            assert_eq!(copies_of(&mut interpreter, &class, selector), 0, "{selector}");
        }
    }
}

/// The number of subclasses of `Base` `many_keys` declares: more than a
/// body's exit budget, 64.
const KEY_COUNT: usize = 80;

/// `Base>>answer` run on an instance of each of `KEY_COUNT` subclasses,
/// one per `answerN`, so that each run-out of its budget is a new key's
/// and requests a copy. Each `answerN` answers 3.
fn many_keys() -> String {
    let classes: String = (1..=KEY_COUNT)
        .map(|key| format!("  class S{key} = Base new () ()\n"))
        .collect();
    let senders: String = (1..=KEY_COUNT)
        .map(|key| format!("  public answer{key} = (\n    ^S{key} new answer\n  )\n"))
        .collect();
    formatdoc! {"
        class Subject = Object new () (
          class Base = Object new () (
            public answer = (
              |
                one ::= 1.
              |
              ^one + 2
            )
          )
        {classes}{senders}  public baseClass = (
            ^Base
          )
        ) : ()
    "}
}

ns_runtime::for_each_lowering! {
    /// A budget's run-out leaves machine code for the walk, an exit that
    /// counts against no exit budget: `answer`'s baseline code runs its
    /// budget out once per key, more often than its exit budget, and is
    /// never abandoned -- a budget of one instruction runs out at every
    /// spend of a key without a copy. Its counts pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization`'s are.
    fn a_budget_exit_counts_against_no_budget(lowering) {
        let (mut interpreter, _, subject) = walking(&many_keys(), lowering);
        interpreter.set_optimization_budget(1);
        let before = interpreter.jit_statistics();
        for key in 1..=KEY_COUNT {
            assert_eq!(send_unary(&mut interpreter, &subject, &format!("answer{key}")), 3);
        }
        let done = since(interpreter.jit_statistics(), before);
        assert_eq!(done.abandoned_bodies, 0, "{done:?}");
        if !pins_the_tiers(lowering) {
            return;
        }
        assert!(done.budget_exits > 64, "{done:?}");
        let base = class_answered(&mut interpreter, &subject, "baseClass");
        assert!(copies_of(&mut interpreter, &base, "answer") > 64);
    }
}

/// `run:` sending `sum:` once, whose own loop spends its budget: `run:`,
/// sent three times in all, spends a few instructions a call. `run: 1`
/// answers 0, `run: 1000` 499500.
const A_RARE_CALLER: &str = indoc! {"
    class Subject = Object new () (
      sum: count = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          total:: total + index.
          index:: index + 1.
        ].
        ^total
      )
      public run: count = (
        ^self sum: count
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The walk stops at a sender that ran too rarely: `sum:` runs its
    /// budget out at a back jump, and `run:`, whose plan would inline it,
    /// has spent far less than a sixty-fourth of the budget it was armed
    /// with, so `sum:` is requested itself. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn the_walk_stops_at_a_caller_that_ran_too_rarely(lowering) {
        let (mut interpreter, class, subject) = walking(A_RARE_CALLER, lowering);
        // Two calls compile both bodies, the third runs `sum:` out.
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 1), 0);
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 1), 0);
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_integer(&mut interpreter, &subject, "run:", 1000),
            499_500
        );
        if !pins_the_tiers(lowering) {
            return;
        }
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.budget_exits >= 1, "{done:?}");
        assert_eq!(done.recompilees_above, 0, "{done:?}");
        assert_eq!(copies_of(&mut interpreter, &class, "sum:"), 1, "`sum:` itself");
        assert_eq!(copies_of(&mut interpreter, &class, "run:"), 0);
    }
}

/// `run`'s loop sending `apply:to:` a block, which `run`'s copy inlines
/// with the block eliminated, and `apply:to:` sending `weigh:` to five
/// receivers in turn, a megamorphic site no copy inlines: `weigh:`, one
/// body of `Base`'s, runs its budget out at its prologue under `run`'s
/// optimized frame, the block live in the inlined scope. `run` answers
/// 14950 once `fill` has made the receivers.
const A_CALLEE_SENT_FROM_AN_INLINED_SCOPE: &str = indoc! {"
    class Subject = Object new (
      |
        receivers = Array new: 5.
      |
    ) (
      class Base = Object new () (
        public weigh: value = (
          ^value + 1
        )
      )
      class S1 = Base new () ()
      class S2 = Base new () ()
      class S3 = Base new () ()
      class S4 = Base new () ()
      class S5 = Base new () ()
      public fill = (
        receivers at: 1 put: S1 new.
        receivers at: 2 put: S2 new.
        receivers at: 3 put: S3 new.
        receivers at: 4 put: S4 new.
        receivers at: 5 put: S5 new.
        ^0
      )
      public baseClass = (
        ^Base
      )
      apply: block to: value = (
        ^((receivers at: (value \\\\ 5) + 1) weigh: value) + (block value: value)
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self apply: [:each | each + each] to: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A callee that is not inlined, sent from inside an inlined scope
    /// that holds an eliminated block, runs its budget out: the optimized
    /// frame stands, its block unmade, while the walk stops at the scope,
    /// which runs no copy of its own, and every run answers what the
    /// interpreter does. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    // spec: vm.machine.standing-frames
    fn a_callee_sent_from_an_inlined_scope_runs_its_budget_out(lowering) {
        let (mut interpreter, class, subject) =
            walking(A_CALLEE_SENT_FROM_AN_INLINED_SCOPE, lowering);
        assert_eq!(send_unary(&mut interpreter, &subject, "fill"), 0);
        let before = interpreter.jit_statistics();
        for _ in 0..20 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 14950);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        let done = since(interpreter.jit_statistics(), before);
        assert_eq!(copies_of(&mut interpreter, &class, "run"), 1, "{done:?}");
        assert_eq!(copies_of(&mut interpreter, &class, "apply:to:"), 0);
        let base = class_answered(&mut interpreter, &subject, "baseClass");
        assert!(copies_of(&mut interpreter, &base, "weigh:") >= 1, "{done:?}");
        assert!(done.stretches_held >= 1, "{done:?}");
        assert_eq!(done.materialized_blocks, 0, "{done:?}");
        assert_eq!(done.inlined_frames_materialized, 0, "{done:?}");
    }
}

/// `run:` sending `pick:at:`, which sends `weigh:` to the receivers of
/// an array in turn, as `A_CALLER_OPTIMIZED_FIRST`'s `run:` does: `run:`'s
/// copy inlines `pick:at:` while its site has seen an `A` and an `H`;
/// `warm:` then runs `pick:at:` on `A`s alone in baseline code, so that
/// its own budget says it ran; then a `B` reaches `weigh:` through the
/// inlined scope's send. `run:` answers 5000 for `first`, 4950 for
/// `second`; `warm:` 11325 for `lights`.
const A_SCOPE_INLINED_FIRST: &str = indoc! {"
    class Subject = Object new () (
      class A = Object new () (
        public weigh: value = (
          ^value + 1
        )
      )
      class B = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
        )
      )
      class H = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) + (value * 11) + (value * 13) + (value * 17) + (value * 19) - (value * 74)
        )
      )
      public first = (
        ^(Array new: 2)
          at: 1 put: A new;
          at: 2 put: H new;
          yourself
      )
      public second = (
        ^(Array new: 1)
          at: 1 put: B new;
          yourself
      )
      public lights = (
        ^(Array new: 1)
          at: 1 put: A new;
          yourself
      )
      public classB = (
        ^B
      )
      pick: receivers at: index = (
        ^(receivers at: (index \\\\ receivers size) + 1) weigh: index
      )
      public warm: receivers = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 150] whileTrue: [
          sum:: sum + (self pick: receivers at: index).
          index:: index + 1.
        ].
        ^sum
      )
      public run: receivers = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (self pick: receivers at: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `subject`'s one-argument `selector` with `argument`, answering the
/// `SmallInteger` it answers.
fn send_with(
    interpreter: &mut Interpreter,
    subject: &Root,
    selector: &str,
    argument: &Root,
) -> i64 {
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern(selector),
            std::slice::from_ref(argument),
        ),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// The walk stops at a frame the exit wrote from a scope `run:`'s copy
    /// inlined: `B>>weigh:`'s run-out, sent from the inlined `pick:at:`,
    /// requests `B>>weigh:` itself, never `pick:at:`, whose copy `run:`'s
    /// copy would never enter, though `pick:at:`'s plan would inline it
    /// and its budget says it ran. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn the_walk_stops_at_a_frame_rebuilt_from_an_inlined_scope(lowering) {
        let (mut interpreter, class, subject) = walking(A_SCOPE_INLINED_FIRST, lowering);
        let first = class_answered(&mut interpreter, &subject, "first");
        let second = class_answered(&mut interpreter, &subject, "second");
        let lights = class_answered(&mut interpreter, &subject, "lights");
        for _ in 0..8 {
            assert_eq!(send_with(&mut interpreter, &subject, "run:", &first), 5000);
        }
        let pinned = pins_the_tiers(lowering);
        if pinned {
            assert_eq!(copies_of(&mut interpreter, &class, "run:"), 1, "`run:` first");
            assert!(inlined_by(&mut interpreter, &class, "run:") >= 1);
        }
        assert_eq!(send_with(&mut interpreter, &subject, "warm:", &lights), 11325);
        for _ in 0..8 {
            assert_eq!(send_with(&mut interpreter, &subject, "run:", &second), 4950);
        }
        if !pinned {
            return;
        }
        let class_b = class_answered(&mut interpreter, &subject, "classB");
        assert_eq!(copies_of(&mut interpreter, &class_b, "weigh:"), 1, "`B>>weigh:` itself");
        assert_eq!(copies_of(&mut interpreter, &class, "pick:at:"), 0);
    }
}

/// `each:` sending `value:` to a block a slot holds, whose home -- the
/// initializer -- has returned: the block runs its budget out at its
/// prologue, entered through the closure stub. `each: 100` answers 4950.
const A_STORED_BLOCK: &str = indoc! {"
    class Subject = Object new (
      |
        stored = [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)].
      |
    ) (
      public each: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (stored value: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A block entered through the closure stub runs its budget out at
    /// its prologue: the exit goes on interpreted at its first
    /// instruction, the walk finds no home running and a sender whose plan
    /// cannot inline a block it did not make, and the block is requested.
    /// Its counts pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization`'s are.
    fn a_block_entered_through_the_closure_stub_runs_its_budget_out(lowering) {
        let (mut interpreter, _, subject) = walking(A_STORED_BLOCK, lowering);
        let before = interpreter.jit_statistics();
        for _ in 0..5 {
            assert_eq!(send_integer(&mut interpreter, &subject, "each:", 100), 4950);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.budget_exits >= 1, "{done:?}");
        assert_eq!(done.recompilees_above, 0, "{done:?}");
        assert!(done.optimized_bodies >= 1, "{done:?}");
    }
}

/// `run` making a `Point` a turn, whose initializer computes its `y`
/// from its argument: the initializer spends the most. `run` answers
/// 4950.
const A_HOT_INITIALIZER: &str = indoc! {"
    class Subject = Object new () (
      class Point x: value = Object new (
        |
          y = (value * 3) + (value * 5) + (value * 7) - (value * 14).
        |
      ) (
        public height = (
          ^y
        )
      )
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 100] whileTrue: [
          sum:: sum + (Point x: index) height.
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// An initializer runs its budget out at its prologue: the exit goes
    /// on interpreted at its first instruction, and every instance is the
    /// interpreter's. Its counts pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization`'s are.
    fn an_initializer_runs_its_budget_out(lowering) {
        let (mut interpreter, _, subject) = walking(A_HOT_INITIALIZER, lowering);
        let before = interpreter.jit_statistics();
        for _ in 0..5 {
            assert_eq!(send_unary(&mut interpreter, &subject, "run"), 4950);
        }
        if !pins_the_tiers(lowering) {
            return;
        }
        let done = since(interpreter.jit_statistics(), before);
        assert!(done.budget_exits >= 1, "{done:?}");
        assert!(done.optimized_bodies >= 1, "{done:?}");
    }
}

/// `run:`'s loop, heavy enough to run its budget out first, sending
/// `pick:at:`, which sends `weigh:` to an `A` and a `B` in turn: `run:`'s
/// copy, inlining `pick:at:`, is installed while its first activation
/// goes on in baseline code, which pushes `pick:at:` as a frame of its
/// own; `B>>weigh:` runs out under such a frame later in that activation.
/// `run: 600` answers 180000.
const A_SENDER_ITS_CALLERS_COPY_INLINES: &str = indoc! {"
    class Subject = Object new () (
      class A = Object new () (
        public weigh: value = (
          ^value + 1
        )
      )
      class B = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
        )
      )
      public receivers = (
        ^(Array new: 2)
          at: 1 put: A new;
          at: 2 put: B new;
          yourself
      )
      public classB = (
        ^B
      )
      pick: receivers at: index = (
        ^(receivers at: (index \\\\ receivers size) + 1) weigh: index
      )
      public run: receivers = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 600] whileTrue: [
          sum:: sum + (self pick: receivers at: index) + ((index * 3) + (index * 5) - (index * 8)).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The walk stops at a sender whose body the copy of its own caller
    /// inlines, though no exit rebuilt it from an inlined scope:
    /// `B>>weigh:`'s run-out under `pick:at:`, pushed by `run:`'s baseline
    /// code after `run:`'s copy was installed, requests `B>>weigh:`
    /// itself -- a copy of `pick:at:` would never be entered from `run:`'s
    /// copy, which inlines it. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    fn the_walk_stops_at_a_sender_a_copy_below_inlines(lowering) {
        let (mut interpreter, class, subject) =
            walking(A_SENDER_ITS_CALLERS_COPY_INLINES, lowering);
        // `run:`'s frame never switches into its copy mid-loop.
        interpreter.set_optimized_switch(false);
        let receivers = class_answered(&mut interpreter, &subject, "receivers");
        assert_eq!(send_with(&mut interpreter, &subject, "run:", &receivers), 180_000);
        if !pins_the_tiers(lowering) {
            return;
        }
        assert_eq!(copies_of(&mut interpreter, &class, "run:"), 1, "`run:` first");
        assert!(inlined_by(&mut interpreter, &class, "run:") >= 1);
        let class_b = class_answered(&mut interpreter, &subject, "classB");
        assert_eq!(copies_of(&mut interpreter, &class_b, "weigh:"), 1, "`B>>weigh:` itself");
        assert_eq!(copies_of(&mut interpreter, &class, "pick:at:"), 0);
    }
}

/// `run:count:` sending `pick:at:` the receivers of an array in turn,
/// which `pick:at:` sends `weigh:`; `C>>weigh:` sends `deep:`, which
/// spends the most of the bodies `run:count:` reaches. `pick:at:`, whose
/// short loop spends its budget at its back jumps -- a push from the host
/// spends nothing -- gets a copy of its own first, sent from the host
/// while its site has seen an `H` alone, whose `weigh:` no plan inlines,
/// so that its copy sends every receiver; then `run:count:`'s copy,
/// installed while its first long activation goes on in baseline code,
/// inlines `pick:at:`, `C>>weigh:` and `deep:`. `pick:at:` answers its
/// index for an `H`; `run:count:` answers 0 for a count of 1 and 500250
/// for 1000 with `second`.
const A_SCOPE_WITH_A_COPY_OF_ITS_OWN: &str = indoc! {"
    class Subject = Object new () (
      class A = Object new () (
        public weigh: value = (
          ^value + 1
        )
      )
      class C = Object new () (
        public weigh: value = (
          ^self deep: value
        )
        deep: value = (
          ^(value * 3) + (value * 5) + (value * 7) - (value * 14)
        )
      )
      class H = Object new () (
        public weigh: value = (
          ^(value * 3) + (value * 5) + (value * 7) + (value * 11) + (value * 13) + (value * 17) + (value * 19) - (value * 74)
        )
      )
      public heavy = (
        ^H new
      )
      public second = (
        ^(Array new: 4)
          at: 1 put: C new;
          at: 2 put: A new;
          at: 3 put: A new;
          at: 4 put: A new;
          yourself
      )
      public classC = (
        ^C
      )
      public pick: receiver at: index = (
        | turn ::= 0. |
        [turn < 3] whileTrue: [turn:: turn + 1].
        ^(receiver weigh: index) + turn - 3
      )
      public run: receivers count: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < count] whileTrue: [
          sum:: sum + (self pick: (receivers at: (index \\\\ receivers size) + 1) at: index).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `subject`'s `selector` with `receivers` and the `SmallInteger`
/// `argument`, answering the `SmallInteger` it answers.
fn send_with_integer(
    interpreter: &mut Interpreter,
    subject: &Root,
    selector: &str,
    receivers: &Root,
    argument: i64,
) -> i64 {
    let integer = interpreter.stash(ns_runtime::Value::small_integer(argument));
    let answer = expect_ok(
        interpreter.send(
            subject,
            Symbol::intern(selector),
            &[receivers.clone(), integer],
        ),
        selector,
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ValueKind::SmallInteger(integer) => integer,
        _ => panic!("{selector}: expected a small integer"),
    })
}

ns_runtime::for_each_lowering! {
    /// The walk passes a copy below that does not inline the bodies
    /// above it, its frame standing in it, and stops at the one further down
    /// that does:
    /// `deep:`'s run-out under `C>>weigh:`, sent by `pick:at:`'s own copy
    /// -- which inlined nothing for a `C` -- from `run:count:`'s baseline
    /// code, whose copy inlines all three, requests `deep:` itself, never
    /// `C>>weigh:`. Pinned as
    /// `a_small_hot_callee_requests_its_caller_s_optimization` is.
    // spec: vm.machine.standing-frames
    fn the_walk_passes_a_copy_that_inlines_nothing_above(lowering) {
        let (mut interpreter, class, subject) =
            walking(A_SCOPE_WITH_A_COPY_OF_ITS_OWN, lowering);
        // `run:count:`'s frame never switches into its copy mid-loop.
        interpreter.set_optimized_switch(false);
        let heavy = class_answered(&mut interpreter, &subject, "heavy");
        let second = class_answered(&mut interpreter, &subject, "second");
        for index in 0..400 {
            assert_eq!(
                send_with_integer(&mut interpreter, &subject, "pick:at:", &heavy, index),
                index
            );
        }
        let pinned = pins_the_tiers(lowering);
        if pinned {
            assert_eq!(copies_of(&mut interpreter, &class, "pick:at:"), 1, "`pick:at:` first");
        }
        for _ in 0..2 {
            assert_eq!(
                send_with_integer(&mut interpreter, &subject, "run:count:", &second, 1),
                0
            );
        }
        assert_eq!(
            send_with_integer(&mut interpreter, &subject, "run:count:", &second, 1000),
            500_250
        );
        if !pinned {
            return;
        }
        assert_eq!(copies_of(&mut interpreter, &class, "run:count:"), 1);
        let class_c = class_answered(&mut interpreter, &subject, "classC");
        assert_eq!(copies_of(&mut interpreter, &class_c, "deep:"), 1, "`deep:` itself");
        assert_eq!(copies_of(&mut interpreter, &class_c, "weigh:"), 0);
    }
}

/// `run: count` sums 1 to `count` twice, each time through `to:do:`,
/// whose block allocates an `Array` at every pass: once `run:`'s copy
/// inlines `to:do:` and the block, the inner loop -- `to:do:`'s own, in
/// its inlined scope -- polls with the block eliminated and live in
/// `to:do:`'s parameter, and the scavenges the allocations ask for stop
/// it there. `rounds: count` sends `run: count` ten times from a loop of
/// its own, so that `run:`'s frame is a callee, which the exit's walk
/// materializes above its sender. `run: count` answers
/// `count * (count + 1)`.
#[cfg(debug_assertions)]
const AN_ALLOCATING_INLINED_LOOP: &str = indoc! {"
    class Subject = Object new () (
      public run: count = (
        |
          sum ::= 0.
          round ::= 0.
          last
        |
        [round < 2] whileTrue: [
          1 to: count do: [:step |
            last:: {step. step. step. step. step. step. step. step}.
            sum:: sum + (last at: 8).
          ].
          round:: round + 1.
        ].
        ^sum
      )

      public rounds: count = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 10] whileTrue: [
          sum:: sum + (self run: count).
          index:: index + 1.
        ].
        ^sum
      )
    ) : ()
"};

/// `AN_ALLOCATING_INLINED_LOOP` loaded customizing, its subject made and
/// `run:` run until its copy inlines `to:do:` and its block: the
/// interpreter, the subject and whether the copy is pinned
/// (`run_until_inlining`).
#[cfg(debug_assertions)]
fn an_allocating_inlined_loop(lowering: Lowering) -> (Interpreter, Root, bool) {
    let (mut interpreter, class) = load_customizing(AN_ALLOCATING_INLINED_LOOP, lowering);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let pinned = run_until_inlining(
        &mut interpreter,
        &class,
        &subject,
        lowering,
        ("run:", 10100),
        2,
    );
    (interpreter, subject, pinned)
}

/// The sum `run:` answers for `count`: twice 1 to `count`.
#[cfg(debug_assertions)]
fn twice_the_sum_to(count: i64) -> i64 {
    count * (count + 1)
}

ns_runtime::for_each_lowering! {
    /// A frame stands at a poll inside an inlined scope through every
    /// scavenge, the block its code keeps unmade across the poll not made:
    /// no exit, no entry, and the answer is the interpreter's, whether the run
    /// loop entered `run:` at its push or a compiled sender called it.
    /// Pinned only under no stress mode: each changes which code runs, or
    /// leaves it at every poll. Debug builds only, where a test sets the
    /// scavenge threshold.
    #[cfg(debug_assertions)]
    // spec: vm.machine.standing-frames
    fn a_scavenge_in_an_inlined_loop_leaves_the_frame_in_its_copy(lowering) {
        let (mut interpreter, subject, pinned) = an_allocating_inlined_loop(lowering);
        interpreter.set_scavenge_threshold(64 * 1024);
        let scavenges = interpreter.collector_statistics().scavenges;
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_integer(&mut interpreter, &subject, "run:", 20_000),
            twice_the_sum_to(20_000)
        );
        let done = since(interpreter.jit_statistics(), before);
        let scavenges = interpreter.collector_statistics().scavenges - scavenges;
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_integer(&mut interpreter, &subject, "rounds:", 2_000),
            10 * twice_the_sum_to(2_000)
        );
        let rounds = since(interpreter.jit_statistics(), before);
        if !pinned || a_stress_mode_is_on() {
            return;
        }
        assert!(scavenges >= 2, "{scavenges} scavenges");
        assert!(done.stands >= 2, "{done:?}");
        assert_eq!(done.exits, 0, "{done:?}");
        assert_eq!(done.materialized_blocks, 0, "{done:?}");
        assert_eq!(done.back_edge_switches, 0, "{done:?}");
        assert!(rounds.stands >= 1, "{rounds:?}");
        assert_eq!(rounds.safepoint_exits, 0, "{rounds:?}");
        assert_eq!(rounds.materialized_blocks, 0, "{rounds:?}");
    }
}

/// A loop that allocates an `Array` and adds `1.0` to a `Float`
/// accumulator at each turn: `run: count` answers `2 * count`, the sum
/// as an integer and the last array's last element.
#[cfg(debug_assertions)]
const A_FLOAT_LOOP_THAT_ALLOCATES: &str = indoc! {"
    class Subject = Object new () (
      public run: count = (
        |
          sum ::= 0.0.
          index ::= 1.
          last
        |
        [index <= count] whileTrue: [
          last:: {index. index. index. index. index. index. index. index}.
          sum:: sum + 1.0.
          index:: index + 1.
        ].
        ^sum asInteger + (last at: 8).
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A poll of optimized code that takes the exit for a scavenge while the
    /// loop holds its `Float` accumulator unboxed leaves, the exit boxing
    /// the accumulator into its frame word, and once the safepoint is
    /// served the frame switches back in at the loop's head, the accumulator
    /// decoded again: every exit goes back in, none is refused, and the
    /// answer is the interpreter's. Pinned only under no stress mode. Debug
    /// builds only, where a test sets the scavenge threshold.
    #[cfg(debug_assertions)]
    // spec: vm.machine.switch-into-optimized-code
    fn a_scavenge_in_a_float_loop_goes_back_into_its_optimized_code(lowering) {
        let (mut interpreter, class) = load_customizing(A_FLOAT_LOOP_THAT_ALLOCATES, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..3 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 200);
        }
        interpreter.set_scavenge_threshold(64 * 1024);
        interpreter.set_every_safepoint_exits(true);
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_integer(&mut interpreter, &subject, "run:", 20_000),
            40_000
        );
        let done = since(interpreter.jit_statistics(), before);
        if lowering != Lowering::Optimized || a_stress_mode_is_on() {
            return;
        }
        assert!(done.optimized_switches >= 1, "{done:?}");
        assert_eq!(done.optimized_switches, done.safepoint_exits, "{done:?}");
        assert_eq!(done.optimized_switch_refusals, 0, "{done:?}");
    }
}

ns_runtime::for_each_lowering! {
    /// A frame that left its optimized code at a poll goes back into it
    /// after a compaction of the code zone moved the code: under the stress
    /// mode `COMPACT_CODE`, which compacts the zone at its safepoints and every
    /// other time spares the bodies that have optimized code, sliding them,
    /// every poll of `run:`'s loop is made to leave -- the mode holds the
    /// safepoint request -- and the frame goes back in at the head's entry
    /// looked up afresh in the moved copy, answering the interpreter's sum.
    /// Debug builds only, where the stress mode `COMPACT_CODE` exists.
    #[cfg(debug_assertions)]
    // spec: vm.machine.switch-into-optimized-code
    fn a_frame_switches_back_into_moved_code(lowering) {
        let (mut interpreter, subject, pinned) = an_allocating_inlined_loop(lowering);
        interpreter.set_every_safepoint_exits(true);
        interpreter.set_stress(StressMode::CompactCode, true);
        let compactions = interpreter.stress_count(StressMode::CompactCode);
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 60), twice_the_sum_to(60));
        let done = since(interpreter.jit_statistics(), before);
        let compactions = interpreter.stress_count(StressMode::CompactCode) - compactions;
        interpreter.set_stress(StressMode::CompactCode, false);
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 10100);
        if !pinned || a_stress_mode_is_on() {
            return;
        }
        assert!(compactions >= 2, "{compactions} compactions");
        assert!(done.moved_bytes > 0, "{done:?}");
        assert!(done.optimized_switches >= 1, "{done:?}");
    }
}

ns_runtime::for_each_lowering! {
    /// Under the stress mode `SUSPEND_FRAMES`, which suspends every activation
    /// of the run into its frame at its safepoints, a frame leaves its
    /// optimized code at a poll: before the suspension the block the copy
    /// eliminated is made in the frame it is live in, and every scope goes on
    /// from its frame in baseline code or the interpreter, reading the block
    /// -- `nil` otherwise, which `value:` would not understand -- and
    /// answering the interpreter's sum. Debug builds only, where the stress
    /// mode `SUSPEND_FRAMES` exists.
    #[cfg(debug_assertions)]
    // spec: vm.machine.observers-after-exit
    fn the_stress_mode_suspend_frames_finds_the_interpreter_s_frames(lowering) {
        let (mut interpreter, subject, pinned) = an_allocating_inlined_loop(lowering);
        interpreter.set_stress(StressMode::SuspendFrames, true);
        let before = interpreter.jit_statistics();
        assert_eq!(send_integer(&mut interpreter, &subject, "run:", 300), twice_the_sum_to(300));
        let done = since(interpreter.jit_statistics(), before);
        let suspensions = interpreter.stress_count(StressMode::SuspendFrames);
        interpreter.set_stress(StressMode::SuspendFrames, false);
        if !pinned || a_stress_mode_is_on() {
            return;
        }
        assert!(suspensions >= 1, "{suspensions} suspensions");
        assert!(done.optimized_exits >= 1, "{done:?}");
        assert!(done.materialized_blocks >= 1, "{done:?}");
    }
}

/// `run: limit` counts the slot `index` up to the slot `count` in a loop
/// whose test is `self done`, a send at the loop's head, which the copy
/// inlines: the head's first instruction is the send, so that the loop's
/// poll stops the frame there -- at the send the scope is inlined at,
/// whose callee is not laid yet -- and the frame runs the send again.
/// Each turn allocates, so that its scavenges stop the loop. `run: limit`
/// answers `limit` plus the last array's last element, `limit - 1`.
#[cfg(debug_assertions)]
const A_LOOP_HEADED_BY_AN_INLINED_SEND: &str = indoc! {"
    class Subject = Object new (
      |
        index ::= 0.
        count ::= 0.
      |
    ) (
      done = (
        ^index >= count
      )

      public run: limit = (
        | last |
        index:: 0.
        count:: limit.
        [self done] whileFalse: [
          last:: {index. index. index. index. index. index. index. index}.
          index:: index + 1.
        ].
        ^index + (last at: 8)
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// A poll whose loop's head begins an inlined scope stops the frame,
    /// where the safepoint takes the exit, at
    /// the send that scope is inlined at, which runs again there: with no
    /// stress mode the frame switches back in at every poll -- the load of the
    /// slot `index` the loop stores, which crosses the back edge bound to
    /// a scratch register alone, whose frame word the collector's pre-pass
    /// drops, is read past the head by no code but its own stores, so that no
    /// entry brings it -- and under the stress mode `FORCE_DEOPTS`
    /// its forced exits at the polls go on in baseline code. Both answer the
    /// interpreter's. Debug builds only, where a test sets the scavenge
    /// threshold.
    #[cfg(debug_assertions)]
    fn a_poll_at_the_head_of_an_inlined_send_stops_at_the_send(lowering) {
        let (mut interpreter, class) =
            load_customizing(A_LOOP_HEADED_BY_AN_INLINED_SEND, lowering);
        let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
        for _ in 0..6 {
            assert_eq!(send_integer(&mut interpreter, &subject, "run:", 100), 199);
        }
        let copied = interpreter.jit_customized_copies(
            &class,
            MethodSide::Instance,
            Symbol::intern("run:"),
        ) == 1;
        interpreter.set_scavenge_threshold(64 * 1024);
        interpreter.set_every_safepoint_exits(true);
        let before = interpreter.jit_statistics();
        assert_eq!(
            send_integer(&mut interpreter, &subject, "run:", 20_000),
            39_999
        );
        let done = since(interpreter.jit_statistics(), before);
        interpreter.set_stress(StressMode::ForceDeopts, true);
        for _ in 0..3 {
            assert_eq!(
                send_integer(&mut interpreter, &subject, "run:", 2_000),
                3_999
            );
        }
        if lowering != Lowering::Optimized || !copied || a_stress_mode_is_on() {
            return;
        }
        assert!(done.optimized_switches >= 1, "{done:?}");
        assert_eq!(done.optimized_switches, done.safepoint_exits, "{done:?}");
        assert_eq!(done.optimized_switch_refusals, 0, "{done:?}");
    }
}

mod support;
#[path = "support/unattended.rs"]
mod unattended;

/// `nil`, `true` and `false` compared, by `=` and by `==`, with futures
/// whose values are `nil`, `true` and `3`, and with instances of the
/// constants' own classes, after each comparing method's cell has
/// recorded `Value>>=` for an argument that is neither; then, on the
/// receiver's side, futures, `3` and two equal `Point`s compared through
/// sites whose cells were filled for `nil` and for a `Point`, so that a
/// receiver other than the three constants reaches the stub: each answer
/// sets its bit when it is `true`. A `Probe` compares itself while it is
/// under construction, which the leaf refuses for the receiver whatever
/// the argument. The subject is a value, so that `Point` and `Probe`,
/// value classes, may be nested in it.
const CONSTANTS_AND_FUTURES: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      nilEquals: value = (
        ^nil = value.
      )

      nilIdentical: value = (
        ^nil == value.
      )

      trueEquals: value = (
        ^true = value.
      )

      falseIdentical: value = (
        ^false == value.
      )

      class Point x: abscissa y: ordinate = Value new (
        |
          public x = abscissa.
          public y = ordinate.
        |
      ) ()

      class Probe = Value new (
        |
          public refused = [(equal: self to: self) & false] on: Error do: [:error | true].
        |
      ) ()

      equal: left to: right = (
        ^left = right.
      )

      identical: left to: right = (
        ^left == right.
      )

      bit: boolean at: position = (
        ^boolean ifTrue: [position] ifFalse: [0].
      )

      receiverSide = (
        |
          future
          refusals ::= 0.
        |
        1 to: 10 do: [:index | Probe new refused ifTrue: [refusals:: refusals + 1]].
        1 to: 100 do: [:index |
          (equal: nil to: index) ifTrue: [^-1].
          (identical: nil to: index) ifTrue: [^-1].
          (equal: (Point x: 1 y: index) to: (Point x: 2 y: index)) ifTrue: [^-1].
          (identical: (Point x: 1 y: index) to: (Point x: 2 y: index)) ifTrue: [^-1].
        ].
        future:: Future computing: [3].
        ^(bit: (identical: (Future computing: [nil]) to: nil) at: 1)
            + (bit: (equal: (Future computing: [nil]) to: nil) at: 2)
            + (bit: (identical: (Future computing: [3]) to: nil) at: 4)
            + (bit: (equal: (Future computing: [3]) to: nil) at: 8)
            + (bit: (identical: future to: future) at: 16)
            + (bit: (equal: future to: future) at: 32)
            + (bit: (equal: 3 to: 3) at: 64)
            + (bit: (identical: 3 to: 3) at: 128)
            + (bit: (equal: (Point x: 1 y: 2) to: (Point x: 1 y: 2)) at: 256)
            + (bit: (identical: (Point x: 1 y: 2) to: (Point x: 1 y: 2)) at: 512)
            + (bit: (equal: (Point x: 1 y: 2) to: (Point x: 1 y: 3)) at: 1024)
            + (bit: refusals = 10 at: 2048).
      )

      public run = (
        | answer ::= 0. |
        1 to: 100 do: [:index |
          (nilEquals: 3) ifTrue: [answer:: answer + 1000000].
          (nilIdentical: index) ifTrue: [answer:: answer + 1000000].
          (trueEquals: false) ifTrue: [answer:: answer + 1000000].
          (falseIdentical: nil) ifTrue: [answer:: answer + 1000000].
        ].
        ^answer
            + (bit: (nilEquals: (Future computing: [nil])) at: 1)
            + (bit: (nilIdentical: (Future computing: [nil])) at: 2)
            + (bit: (trueEquals: (Future computing: [true])) at: 4)
            + (bit: (falseIdentical: (Future computing: [false])) at: 8)
            + (bit: (nilEquals: (Future computing: [true])) at: 16)
            + (bit: (trueEquals: (Future computing: [nil])) at: 32)
            + (bit: (nilEquals: (Future computing: [3])) at: 64)
            + (bit: (nilIdentical: (Future computing: [3])) at: 128)
            + (bit: (nilEquals: UndefinedObject new) at: 256)
            + (bit: (nilIdentical: UndefinedObject new) at: 512)
            + (bit: (trueEquals: True new) at: 1024)
            + (bit: (falseIdentical: True new) at: 2048)
            + (bit: (nilEquals: nil) at: 4096)
            + (bit: (trueEquals: true) at: 8192)
            + (receiverSide * 16384).
      )
    ) : ()
"};

/// `CONSTANTS_AND_FUTURES`'s `run` under `lowering`, every body compiled
/// at its first entry with the JIT on, or interpreted with it off.
fn constants_and_futures(lowering: Lowering, jit: bool) -> i64 {
    let (mut interpreter, class) = load_with(CONSTANTS_AND_FUTURES, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    let subject = subject_using_platform(&mut interpreter, &class);
    send_unary(&mut interpreter, &subject, "run")
}

ns_runtime::for_each_lowering! {
    /// The row stub of `value:sameAs:ifFail:` never answers `false` for a
    /// future, which may stand for the very constant it is compared with,
    /// nor for an instance of the constant's own class, which `=` finds
    /// equal: it goes on to the row's leaf, which forces the future and
    /// compares its value, and walks the instance, so that every answer is
    /// the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn constant_identity_answers_as_the_leaf_for_a_future(lowering) {
        // The reference lowering sends every send uncached, so its half
        // never reaches the stub: it holds the program to the interpreter
        // under the JIT, and the optimized half holds the stub.
        let interpreted = constants_and_futures(lowering, false);
        let receiver_side = 1 + 2 + 16 + 32 + 64 + 128 + 256 + 512 + 2048;
        assert_eq!(
            interpreted,
            1 + 2 + 4 + 8 + 256 + 512 + 1024 + 4096 + 8192 + receiver_side * 16384
        );
        assert_eq!(constants_and_futures(lowering, true), interpreted);
    }
}

/// Objects compared by `Object>>==` with futures on either side and with
/// themselves, after the comparing method's cell has recorded `Object>>==`
/// for a `Thing` and arguments that are no future: each answer sets its
/// bit when it is `true`. A future stands for its value (§6.3.2), so a
/// future of the thing is identical to it, from either side, and a future
/// to itself.
const IDENTITY_AND_FUTURES: &str = indoc! {"
    class Subject usingPlatform: platform = (
      |
        Future = platform kernel Future.
      |
    ) (
      class Thing = Object new () ()

      identical: left to: right = (
        ^left == right.
      )

      bit: boolean at: position = (
        ^boolean ifTrue: [position] ifFalse: [0].
      )

      public run = (
        |
          thing = Thing new.
          other = Thing new.
          future = Future computing: [thing].
          forced = Future computing: [thing].
          answer ::= 0.
        |
        1 to: 100 do: [:index |
          (identical: thing to: other) ifTrue: [answer:: answer + 1000000].
          (identical: thing to: index) ifTrue: [answer:: answer + 1000000].
          (identical: thing to: nil) ifTrue: [answer:: answer + 1000000].
          (identical: thing to: thing) ifFalse: [answer:: answer + 1000000].
        ].
        (identical: thing to: forced) ifFalse: [^-1].
        ^answer
            + (bit: (identical: thing to: (Future computing: [thing])) at: 1)
            + (bit: (identical: (Future computing: [thing]) to: thing) at: 2)
            + (bit: (identical: future to: future) at: 4)
            + (bit: (identical: thing to: (Future computing: [other])) at: 8)
            + (bit: (identical: thing to: (Future computing: [nil])) at: 16)
            + (bit: (identical: thing to: forced) at: 32)
            + (bit: (identical: forced to: thing) at: 64)
            + (bit: (identical: other to: forced) at: 128)
            + (bit: (identical: thing to: other) at: 256)
            + (bit: (identical: thing to: thing) at: 512).
      )
    ) : ()
"};

/// Symbols compared by `Symbol>>=` with Strings of their text, with
/// futures, with symbols a program made from text and with objects of
/// other classes, after the comparing method's cell has recorded
/// `Symbol>>=` for symbols: each answer sets its bit when it is `true`.
/// A Symbol is equal only to itself, one per text (§5.1.6), never to a
/// String, from either side, and a future stands for its value. An
/// instance of a program's subclass of `Symbol` is no Symbol: the leaf
/// declines for it, and `Symbol>>=` compares it as `Value>>=` does, by
/// its state. The subject is a value, so that `Mine`, a value class, may
/// be nested in it.
const SYMBOLS_AND_STRINGS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      class Mine = Symbol () ()

      equal: left to: right = (
        ^left = right.
      )

      bit: boolean at: position = (
        ^boolean ifTrue: [position] ifFalse: [0].
      )

      public run = (
        |
          made = ('ab', 'c') asSymbol.
          fresh = ('zq', 'x') asSymbol.
          mine = Mine new.
          answer ::= 0.
        |
        1 to: 100 do: [:index |
          (equal: #abc to: #def) ifTrue: [answer:: answer + 1000000].
          (equal: #abc to: #abc) ifFalse: [answer:: answer + 1000000].
          (equal: mine to: Mine new) ifFalse: [answer:: answer + 1000000].
          (equal: mine to: #abc) ifTrue: [answer:: answer + 1000000].
        ].
        ^answer
            + (bit: (equal: #abc to: 'abc') at: 1)
            + (bit: (equal: 'abc' to: #abc) at: 2)
            + (bit: (equal: #abc to: 'abc' asSymbol) at: 4)
            + (bit: (equal: #abc to: (Future computing: [#abc])) at: 8)
            + (bit: (equal: #abc to: (Future computing: [#def])) at: 16)
            + (bit: (equal: #abc to: (Future computing: ['abc'])) at: 32)
            + (bit: (equal: (Future computing: [#abc]) to: #abc) at: 64)
            + (bit: (equal: made to: #abc) at: 128)
            + (bit: (equal: #abc to: made) at: 256)
            + (bit: (equal: fresh to: ('zq', 'x') asSymbol) at: 512)
            + (bit: (equal: #abc to: 3) at: 1024)
            + (bit: (equal: #abc to: nil) at: 2048)
            + (bit: (equal: #abc to: #abc) at: 4096).
      )
    ) : ()
"};

/// `source`'s `run` under `lowering`, every body compiled at its first
/// entry with the JIT on, or interpreted with it off.
fn run_compared(source: &str, lowering: Lowering, jit: bool) -> i64 {
    let (mut interpreter, class) = load_with(source, lowering);
    interpreter.set_jit_enabled(jit);
    interpreter.set_stress(StressMode::CompileEarly, jit);
    let subject = subject_using_platform(&mut interpreter, &class);
    send_unary(&mut interpreter, &subject, "run")
}

ns_runtime::for_each_lowering! {
    /// The row stub of `object:identicalTo:ifFail:` never answers `false`
    /// for a future, which may stand for the very object it is compared
    /// with: it goes on to the row's leaf, which forces the future and
    /// compares its value, so that every answer is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn identity_answers_as_the_leaf_for_a_future(lowering) {
        // The reference lowering sends every send uncached, so its half
        // never reaches the stub: it holds the program to the interpreter
        // under the JIT, and the optimized half holds the stub.
        let interpreted = run_compared(IDENTITY_AND_FUTURES, lowering, false);
        assert_eq!(interpreted, 1 + 2 + 4 + 32 + 64 + 512);
        assert_eq!(run_compared(IDENTITY_AND_FUTURES, lowering, true), interpreted);
    }
}

ns_runtime::for_each_lowering! {
    /// The row stub of `symbol:equals:ifFail:` answers as the row's leaf:
    /// a Symbol is equal to itself alone, never to a String of its text,
    /// and a future goes on to the leaf, which forces it and compares its
    /// value, so that every answer is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn symbol_equals_a_string_as_the_leaf(lowering) {
        let interpreted = run_compared(SYMBOLS_AND_STRINGS, lowering, false);
        assert_eq!(interpreted, 4 + 8 + 64 + 128 + 256 + 512 + 4096);
        assert_eq!(run_compared(SYMBOLS_AND_STRINGS, lowering, true), interpreted);
    }
}

/// A String's elements and sizes probed at every bound after the reading
/// methods' cells recorded `String>>at:`, `String>>size` and `Array>>size`
/// for an index in range: index 0, 1, the size, one past it, a negative
/// one, the largest and the smallest `SmallInteger`, a `LargeInteger`,
/// indices that are no Integer -- `false` and `true` among them, whose
/// words shifted as a `SmallInteger`'s would be 1 and 2 -- and a future of
/// one, on a byte string, a string of code points above 255, an empty one
/// and a Symbol; an instance of a program's subclass of `String` and of
/// `Array`, of no
/// string's and no Array's format, whose `at:` and `size` the leaves
/// decline and the superclasses refuse; and a byte string and a wide one
/// long enough that their headers' counts lie in overflow words, and an
/// Array as long. Each probe answers the code point, the size, or -1 for
/// an error, folded into one number in order.
const STRING_ELEMENTS_AT_THE_BOUNDS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      class Text = String () ()

      class Row = Array () ()

      element: index of: text = (
        ^[text at: index] on: Error do: [:error | -1].
      )

      sizeOf: collection = (
        ^[collection size] on: Error do: [:error | -1].
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          text = 'forward'.
          wide = 'ΩmΣ'.
          empty = ''.
          warmed ::= 0.
          answer ::= 0.
          long ::= text.
          wideLong ::= wide.
        |
        1 to: 9 do: [:index |
          long:: long , long.
          wideLong:: wideLong , wideLong.
        ].
        1 to: 100 do: [:index |
          warmed:: warmed + (element: 2 of: text) + (element: 2 of: wide)
              + (sizeOf: text) + (sizeOf: wide) + (sizeOf: (Array new: 2)).
        ].
        answer:: fold: warmed into: answer.
        answer:: fold: (element: 0 of: text) into: answer.
        answer:: fold: (element: 1 of: text) into: answer.
        answer:: fold: (element: 7 of: text) into: answer.
        answer:: fold: (element: 8 of: text) into: answer.
        answer:: fold: (element: -1 of: text) into: answer.
        answer:: fold: (element: 1152921504606846975 of: text) into: answer.
        answer:: fold: (element: -1152921504606846976 of: text) into: answer.
        answer:: fold: (element: 100000000000000000000000 of: text) into: answer.
        answer:: fold: (element: nil of: text) into: answer.
        answer:: fold: (element: false of: text) into: answer.
        answer:: fold: (element: true of: text) into: answer.
        answer:: fold: (element: 1.0 of: text) into: answer.
        answer:: fold: (element: (Future computing: [2]) of: text) into: answer.
        answer:: fold: (element: 0 of: wide) into: answer.
        answer:: fold: (element: 1 of: wide) into: answer.
        answer:: fold: (element: 3 of: wide) into: answer.
        answer:: fold: (element: 4 of: wide) into: answer.
        answer:: fold: (element: 1 of: empty) into: answer.
        answer:: fold: (element: 0 of: empty) into: answer.
        answer:: fold: (element: 2 of: #forward) into: answer.
        answer:: fold: (element: 8 of: #forward) into: answer.
        answer:: fold: (sizeOf: empty) into: answer.
        answer:: fold: (sizeOf: wide) into: answer.
        answer:: fold: (sizeOf: #forward) into: answer.
        answer:: fold: (sizeOf: (Array new: 0)) into: answer.
        answer:: fold: (sizeOf: (Future computing: ['forward'])) into: answer.
        answer:: fold: (element: 1 of: Text new) into: answer.
        answer:: fold: (sizeOf: Text new) into: answer.
        answer:: fold: (sizeOf: Row new) into: answer.
        answer:: fold: (sizeOf: long) into: answer.
        answer:: fold: (element: 3584 of: long) into: answer.
        answer:: fold: (element: 3585 of: long) into: answer.
        answer:: fold: (sizeOf: wideLong) into: answer.
        answer:: fold: (element: 1536 of: wideLong) into: answer.
        answer:: fold: (element: 1537 of: wideLong) into: answer.
        answer:: fold: (sizeOf: (Array new: 300)) into: answer.
        ^answer.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The row stubs of `string:at:ifFail:`, `stringSize:ifFail:` and
    /// `collectionSize:ifFail:` answer as the rows' leaves at every bound:
    /// an index in range of a byte string or a wide one reads its code
    /// point, and every other index, receiver and argument goes on to the
    /// leaf, which raises or sees a future through, so that every answer
    /// is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn string_at_answers_as_the_leaf_at_every_bound(lowering) {
        let probes: [i64; 37] = [
            100 * (111 + 109 + 7 + 3 + 2),
            -1,
            102,
            100,
            -1,
            -1,
            -1,
            -1,
            -1,
            -1,
            -1,
            -1,
            -1,
            111,
            -1,
            937,
            931,
            -1,
            -1,
            -1,
            111,
            -1,
            0,
            3,
            7,
            0,
            7,
            -1,
            -1,
            -1,
            3584,
            100,
            -1,
            1536,
            931,
            -1,
            300,
        ];
        let expected = probes
            .iter()
            .fold(0_i64, |answer, probe| (answer * 31 + probe).rem_euclid(1_000_000_007));
        let interpreted = run_compared(STRING_ELEMENTS_AT_THE_BOUNDS, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(STRING_ELEMENTS_AT_THE_BOUNDS, lowering, true), interpreted);
    }
}

/// `Array new:` probed at every bound after its send's cell recorded
/// `Array class>>new:` for a small size: 0, 1, the largest size the row's
/// stub allocates inline (253, an Array whose header holds its count),
/// one past it, one whose block lies past the large-object threshold, a
/// negative size, the largest `SmallInteger`, a `LargeInteger`, sizes
/// that are no Integer -- a Float and `nil` -- and a resolved and an
/// unresolved future of one. Each probe answers the Array's size when
/// every element is `nil`, -2 when one is not, or -1 for an error, folded
/// into one number in order.
const ARRAY_NEW_AT_THE_BOUNDS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      make: size = (
        ^Array new: size.
      )

      measure: array = (
        1 to: array size do: [:index | (array at: index) == nil ifFalse: [^-2]].
        ^array size.
      )

      allocate: size = (
        ^[measure: (make: size)] on: Error do: [:error | -1].
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          resolved = Future computing: [3].
          warmed ::= 0.
          answer ::= 0.
        |
        resolved + 0.
        1 to: 100 do: [:index | warmed:: warmed + (allocate: 2)].
        answer:: fold: warmed into: answer.
        {0. 1. 253. 254. 4090. -1. 1152921504606846975. 100000000000000000000000. 1.5. nil}
          do: [:size | answer:: fold: (allocate: size) into: answer].
        answer:: fold: (allocate: resolved) into: answer.
        answer:: fold: (allocate: (Future computing: [5])) into: answer.
        ^answer.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The row stub of `arrayClass:new:ifFail:` answers as the row's leaf
    /// at every bound: a `SmallInteger` size from 0 to 253 allocates an
    /// Array of `nil`s inline, and every other size and argument goes on
    /// to the leaf, which allocates, raises or sees a future through, so
    /// that every answer is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn array_new_answers_as_the_leaf_at_every_bound(lowering) {
        let probes: [i64; 13] = [200, 0, 1, 253, 254, 4090, -1, -1, -1, -1, -1, 3, 5];
        let expected = probes
            .iter()
            .fold(0_i64, |answer, probe| (answer * 31 + probe).rem_euclid(1_000_000_007));
        let interpreted = run_compared(ARRAY_NEW_AT_THE_BOUNDS, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(ARRAY_NEW_AT_THE_BOUNDS, lowering, true), interpreted);
    }
}

/// `new:` sent to `Array` and to a program's subclass of it from one
/// send, whose cell serves `Array` through the row's stub: a subclass
/// inherits no class-side method, so the subclass's `new:` is not
/// understood, and neither the stub nor the leaf is reached. Each probe answers 1 for a `MessageNotUnderstood`, 2 for an
/// `ArgumentError`, 3 for any other error, plus ten times the error's
/// description's size, or the Array's size, folded into one number.
const ARRAY_SUBCLASS_NEW: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        MessageNotUnderstood = platform kernel MessageNotUnderstood.
        ArgumentError = platform kernel ArgumentError.
      |
    ) (
      class Row = Array () ()

      make: size of: class = (
        ^class new: size.
      )

      allocate: size of: class = (
        ^[(make: size of: class) size]
          on: MessageNotUnderstood
          do: [:error | 1 + (error description size * 10)].
      )

      probe: size of: class = (
        ^[allocate: size of: class]
          on: ArgumentError
          do: [:error | 2 + (error description size * 10)].
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          answer ::= 0.
        |
        1 to: 100 do: [:index | answer:: fold: (probe: 2 of: Array) into: answer].
        1 to: 3 do: [:index |
          answer:: fold: ([probe: 3 of: Row] on: Error do: [:error | 3]) into: answer.
          answer:: fold: (probe: 4 of: Array) into: answer.
        ].
        ^answer.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// `new:` sent to a program's subclass of `Array` at a send whose
    /// cell also serves `Array` through the row's stub: the class side is
    /// not inherited, so the subclass's send is not understood under the
    /// JIT as in the interpreter, and `Array`'s sends at the same site
    /// still answer their Arrays.
    // spec: vm.machine.row-stub-as-leaf
    // spec: semantics.class-side
    fn array_new_of_a_subclass_is_not_understood(lowering) {
        // A hundred Arrays of 2, then three times the subclass's
        // `MessageNotUnderstood`, 'an object does not understand #new:',
        // and an Array of 4.
        let mut probes = vec![2_i64; 100];
        probes.extend([1 + 35 * 10, 4].repeat(3));
        let expected = probes
            .iter()
            .fold(0_i64, |answer, probe| (answer * 31 + probe).rem_euclid(1_000_000_007));
        let interpreted = run_compared(ARRAY_SUBCLASS_NEW, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(ARRAY_SUBCLASS_NEW, lowering, true), interpreted);
    }
}

/// `,` sent from one site after its cell recorded `String>>,` for two
/// byte strings: every pair of widths -- byte and byte, wide and wide,
/// byte and wide, wide and byte -- at every length from 0 to 17 on each
/// side, so that the result's words begin and end at every unit; a
/// Symbol receiver and a Symbol argument; results of 2,024 and 2,025
/// byte units and of 506 and 507 wide ones, on both sides of the most
/// the row's stub allocates inline, and receivers past it, whose counts
/// lie in overflow words. Each result is compared with a String
/// of the same code points made without `,` -- or with the literal of its
/// text -- by `=`, by `hash` and by its class, read through mirrors, and
/// answers its size, or -1 when any of the three differs, folded into
/// one number in order.
const STRING_CONCATENATION_WIDTHS: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        mirrors = platform mirrors.
      |
    ) (
      joined: left with: right = (
        ^left , right.
      )

      codePointsOf: left and: right = (
        |
          codePoints = Array new: left size + right size.
        |
        1 to: left size do: [:index | codePoints at: index put: (left at: index)].
        1 to: right size do: [:index |
          codePoints at: left size + index put: (right at: index).
        ].
        ^codePoints.
      )

      textOf: count from: base = (
        |
          codePoints = Array new: count.
        |
        1 to: count do: [:index |
          codePoints at: index put: (base at: index - 1 \\\\ base size + 1).
        ].
        ^String withAll: codePoints.
      )

      isString: object = (
        ^(mirrors ObjectMirror reflecting: object) getClass
          = (mirrors ClassMirror reflecting: String).
      )

      check: result is: wanted = (
        ^(result = wanted and: [result hash = wanted hash and: [isString: result]])
          ifTrue: [result size]
          ifFalse: [-1].
      )

      probe: left with: right = (
        ^check: (joined: left with: right) is: (String withAll: (codePointsOf: left and: right)).
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          narrow = 'abcdéfghijklmnopÿ'.
          wide = 'ΩΣΔΠΦΨΛΘΞΓαβγδεζη'.
          bases = {narrow. wide}.
          answer ::= 0.
        |
        1 to: 100 do: [:index | answer:: fold: (probe: 'ab' with: 'cd') into: answer].
        bases do: [:leftBase |
          bases do: [:rightBase |
            0 to: 17 do: [:leftSize |
              0 to: 17 do: [:rightSize |
                answer:: fold: (probe: (leftBase copyFrom: 1 to: leftSize)
                    with: (rightBase copyFrom: 1 to: rightSize))
                  into: answer.
              ].
            ].
          ].
        ].
        answer:: fold: (check: (joined: 'abc' with: 'ΩΣ') is: 'abcΩΣ') into: answer.
        answer:: fold: (check: (joined: 'ΩΣ' with: 'abc') is: 'ΩΣabc') into: answer.
        answer:: fold: (check: (joined: 'ab' with: 'cd') is: 'abcd') into: answer.
        answer:: fold: (check: (joined: 'ΩΣ' with: 'ΔΠ') is: 'ΩΣΔΠ') into: answer.
        answer:: fold: (check: (joined: '' with: '') is: '') into: answer.
        answer:: fold: (check: (joined: 'abcdéfgh' with: 'ÿ') is: 'abcdéfghÿ') into: answer.
        answer:: fold: (check: (joined: #abc with: 'de') is: 'abcde') into: answer.
        answer:: fold: (check: (joined: 'ab' with: #cde) is: 'abcde') into: answer.
        answer:: fold: (check: (joined: #ab with: #cd) is: 'abcd') into: answer.
        answer:: fold: (check: (joined: #ab with: 'ΩΣ') is: 'abΩΣ') into: answer.
        answer:: fold: (probe: (textOf: 1000 from: narrow) with: (textOf: 1024 from: narrow))
          into: answer.
        answer:: fold: (probe: (textOf: 1000 from: narrow) with: (textOf: 1025 from: narrow))
          into: answer.
        answer:: fold: (probe: (textOf: 2024 from: narrow) with: '') into: answer.
        answer:: fold: (probe: '' with: (textOf: 2025 from: narrow)) into: answer.
        answer:: fold: (probe: (textOf: 250 from: wide) with: (textOf: 256 from: wide))
          into: answer.
        answer:: fold: (probe: (textOf: 250 from: wide) with: (textOf: 257 from: wide))
          into: answer.
        answer:: fold: (probe: (textOf: 250 from: narrow) with: (textOf: 256 from: wide))
          into: answer.
        answer:: fold: (probe: (textOf: 250 from: wide) with: (textOf: 257 from: narrow))
          into: answer.
        answer:: fold: (probe: (textOf: 506 from: wide) with: '') into: answer.
        answer:: fold: (probe: '' with: (textOf: 507 from: wide)) into: answer.
        answer:: fold: (probe: (textOf: 2025 from: narrow) with: '') into: answer.
        answer:: fold: (probe: (textOf: 507 from: wide) with: '') into: answer.
        ^answer.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The row stub of `string:concatenate:ifFail:` answers as the row's
    /// leaf for every pair of widths and every length: a String of the
    /// receiver's code points and then the argument's, wide exactly when
    /// either is, equal to the String of those code points and of its
    /// hash, and of class `String` for a Symbol receiver too; a result
    /// past the most the stub allocates inline goes on to the leaf, so
    /// that every answer is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.machine.allocation-as-interpreter
    fn string_concatenation_answers_as_the_leaf_for_every_width(lowering) {
        let mut probes = vec![4_i64; 100];
        for _ in 0..4 {
            for left in 0..=17 {
                for right in 0..=17 {
                    probes.push(left + right);
                }
            }
        }
        probes.extend([5, 5, 4, 4, 0, 9, 5, 5, 4, 4]);
        probes.extend([2024, 2025, 2024, 2025, 506, 507, 506, 507, 506, 507, 2025, 507]);
        let expected = probes
            .iter()
            .fold(0_i64, |answer, probe| (answer * 31 + probe).rem_euclid(1_000_000_007));
        let interpreted = run_compared(STRING_CONCATENATION_WIDTHS, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(STRING_CONCATENATION_WIDTHS, lowering, true), interpreted);
    }
}

/// `,` sent from one site after its cell recorded `String>>,` for two
/// byte strings, then with every argument the row's leaf refuses or sees
/// through -- a `SmallInteger`, `nil`, an Array, a Float, a resolved and
/// an unresolved future of a String -- and with a receiver and an
/// argument of a program's subclass of `String`, an instance of no
/// string's format. Each probe answers the result's size, or the
/// negated size of the error's description, folded into one number in
/// order.
const STRING_CONCATENATION_DECLINES: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      class Text = String () ()

      joined: left with: right = (
        ^left , right.
      )

      measure: left with: right = (
        ^[(joined: left with: right) size] on: Error do: [:error | 0 - error description size].
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          resolved = Future computing: ['cde'].
          answer ::= 0.
        |
        resolved size.
        1 to: 100 do: [:index | answer:: fold: (measure: 'ab' with: 'cd') into: answer].
        answer:: fold: (measure: 'ab' with: 1) into: answer.
        answer:: fold: (measure: 'ab' with: nil) into: answer.
        answer:: fold: (measure: 'ab' with: {1. 2}) into: answer.
        answer:: fold: (measure: 'ΩΣ' with: 1.5) into: answer.
        answer:: fold: (measure: 'ab' with: resolved) into: answer.
        answer:: fold: (measure: 'ab' with: (Future computing: ['fghi'])) into: answer.
        answer:: fold: (measure: Text new with: 'cd') into: answer.
        answer:: fold: (measure: 'ab' with: Text new) into: answer.
        answer:: fold: (measure: 'ab' with: 'cd') into: answer.
        ^answer.
      )
    ) : ()
"};

ns_runtime::for_each_lowering! {
    /// The row stub of `string:concatenate:ifFail:` goes on to the row's
    /// leaf for every argument of no string's format -- a future among
    /// them, which the leaf sees through -- and for a receiver of a
    /// program's subclass of `String`, which the leaf declines, so that
    /// every answer and every error is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn string_concatenation_declines_as_the_leaf(lowering) {
        // A hundred Strings of 4; the leaf's ArgumentError for `1`, `nil`,
        // the Array and the Float ('String concatenation (,) requires a
        // String argument, got …'); 5 and 6 through the futures; the
        // subclass's receiver not understanding `,` once the leaf
        // declined, and its argument refused; and a String of 4.
        let mut probes = vec![4_i64; 100];
        probes.extend([-58, -60, -70, -60, 5, 6, -32, -76, 4]);
        let expected = probes
            .iter()
            .fold(0_i64, |answer, probe| (answer * 31 + probe).rem_euclid(1_000_000_007));
        let interpreted = run_compared(STRING_CONCATENATION_DECLINES, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(STRING_CONCATENATION_DECLINES, lowering, true), interpreted);
    }
}

/// The `SmallInteger` bit operations, `\\` and `abs` probed at every edge
/// after their methods' cells recorded `Integer`'s methods for two small
/// operands: each of `bitAnd:`, `bitOr:`, `bitXor:` and `\\` on every pair
/// of 0, -1, 3 and -3 or 7 and -7, the largest and the smallest
/// `SmallInteger` and a `LargeInteger`; `<<` and `>>` of each receiver by
/// 0, 1, 61, 62, 63, 64, 200, -1 and a `LargeInteger` count; `abs` of each
/// receiver; arguments that are no integer -- `nil`, `true`, whose word
/// shifted as a `SmallInteger`'s would be 2, and a Float -- and futures of
/// integers, which the leaves see through. Each probe answers its result,
/// or -1 for an error, folded into one number in order.
const INTEGER_ROWS_AT_THE_EDGES: &str = indoc! {"
    class Subject usingPlatform: platform = Value new (
      |
        Future = platform kernel Future.
      |
    ) (
      and: left with: right = (
        ^[left bitAnd: right] on: Error do: [:error | -1].
      )

      or: left with: right = (
        ^[left bitOr: right] on: Error do: [:error | -1].
      )

      xor: left with: right = (
        ^[left bitXor: right] on: Error do: [:error | -1].
      )

      shift: value left: count = (
        ^[value << count] on: Error do: [:error | -1].
      )

      shift: value right: count = (
        ^[value >> count] on: Error do: [:error | -1].
      )

      modulo: left by: right = (
        ^[left \\\\ right] on: Error do: [:error | -1].
      )

      absolute: value = (
        ^[value abs] on: Error do: [:error | -1].
      )

      fold: probe into: answer = (
        ^answer * 31 + probe \\\\ 1000000007.
      )

      public run = (
        |
          large = 100000000000000000000000.
          receivers = {0. -1. 7. -7. 1152921504606846975. -1152921504606846976. large}.
          arguments = {0. -1. 3. -3. 1152921504606846975. -1152921504606846976. large}.
          counts = {0. 1. 61. 62. 63. 64. 200. -1. large}.
          warmed ::= 0.
          answer ::= 0.
        |
        1 to: 100 do: [:index |
          warmed:: warmed + (and: index with: 6) + (or: index with: 6)
              + (xor: index with: 6) + (shift: index left: 2)
              + (shift: index right: 1) + (modulo: index by: 7)
              + (absolute: 0 - index).
        ].
        answer:: fold: warmed into: answer.
        receivers do: [:receiver |
          arguments do: [:argument |
            answer:: fold: (and: receiver with: argument) into: answer.
            answer:: fold: (or: receiver with: argument) into: answer.
            answer:: fold: (xor: receiver with: argument) into: answer.
            answer:: fold: (modulo: receiver by: argument) into: answer.
          ].
          counts do: [:count |
            answer:: fold: (shift: receiver left: count) into: answer.
            answer:: fold: (shift: receiver right: count) into: answer.
          ].
          answer:: fold: (absolute: receiver) into: answer.
        ].
        {nil. true. 1.5} do: [:other |
          answer:: fold: (and: 7 with: other) into: answer.
          answer:: fold: (or: 7 with: other) into: answer.
          answer:: fold: (xor: 7 with: other) into: answer.
          answer:: fold: (shift: 7 left: other) into: answer.
          answer:: fold: (shift: 7 right: other) into: answer.
        ].
        {nil. true} do: [:other |
          answer:: fold: (modulo: 7 by: other) into: answer.
        ].
        answer:: fold: ((modulo: 7 by: 2.5) * 10) asInteger into: answer.
        answer:: fold: (and: 7 with: (Future computing: [6])) into: answer.
        answer:: fold: (or: 7 with: (Future computing: [6])) into: answer.
        answer:: fold: (xor: 7 with: (Future computing: [6])) into: answer.
        answer:: fold: (shift: 7 left: (Future computing: [3])) into: answer.
        answer:: fold: (shift: 7 right: (Future computing: [1])) into: answer.
        answer:: fold: (modulo: 7 by: (Future computing: [-3])) into: answer.
        answer:: fold: (absolute: (Future computing: [-5])) into: answer.
        ^answer.
      )
    ) : ()
"};

/// The modulus `INTEGER_ROWS_AT_THE_EDGES` folds its probes by.
const FOLD_PRIME: i128 = 1_000_000_007;

/// `value << count` reduced by `FOLD_PRIME`, for any count: the fold is
/// a ring homomorphism, so a result too large for `i128` folds as its
/// residue does.
fn shifted_left_residue(value: i128, count: u32) -> i128 {
    let power = (0..count).fold(1_i128, |power, _| power * 2 % FOLD_PRIME);
    value.rem_euclid(FOLD_PRIME) * power % FOLD_PRIME
}

/// `\\`: the remainder that takes the divisor's sign, or the error's -1
/// for a zero divisor.
fn floor_modulo(dividend: i128, divisor: i128) -> i128 {
    if divisor == 0 {
        return -1;
    }
    let remainder = dividend % divisor;
    if remainder != 0 && (remainder < 0) != (divisor < 0) {
        remainder + divisor
    } else {
        remainder
    }
}

/// What `INTEGER_ROWS_AT_THE_EDGES`'s `run` answers, its probes computed
/// as the rows' leaves answer them.
fn integer_rows_at_the_edges() -> i64 {
    let large: i128 = 100_000_000_000_000_000_000_000;
    let (largest, smallest): (i128, i128) = ((1 << 60) - 1, -(1 << 60));
    let receivers = [0, -1, 7, -7, largest, smallest, large];
    let arguments = [0, -1, 3, -3, largest, smallest, large];
    // `None` for the `LargeInteger` count.
    let counts: [Option<i32>; 9] = [
        Some(0),
        Some(1),
        Some(61),
        Some(62),
        Some(63),
        Some(64),
        Some(200),
        Some(-1),
        None,
    ];
    let warmed: i128 = (1..=100_i128)
        .map(|index| {
            (index & 6)
                + (index | 6)
                + (index ^ 6)
                + (index << 2)
                + (index >> 1)
                + index % 7
                + index
        })
        .sum();
    let mut probes = vec![warmed];
    for receiver in receivers {
        for argument in arguments {
            probes.extend([
                receiver & argument,
                receiver | argument,
                receiver ^ argument,
                floor_modulo(receiver, argument),
            ]);
        }
        for count in counts {
            probes.push(match count {
                Some(count) if count < 0 => -1,
                Some(count) => shifted_left_residue(receiver, count.unsigned_abs()),
                // A count too large to allocate the result of, but for 0.
                None if receiver == 0 => 0,
                None => -1,
            });
            probes.push(match count {
                Some(count) if count < 0 => -1,
                Some(count) => receiver >> count.min(127),
                None => receiver >> 127,
            });
        }
        probes.push(receiver.abs());
    }
    // `nil`, `true` and 1.5: errors.
    probes.extend([-1; 15]);
    // `\\` by `nil` and `true`, then by 2.5, 7 \\ 2.5 being 2.0.
    probes.extend([-1, -1, 20]);
    // The futures, of 6, 6, 6, 3, 1, -3 and -5.
    probes.extend([7 & 6, 7 | 6, 7 ^ 6, 7 << 3, 7 >> 1, floor_modulo(7, -3), 5]);
    let answer = probes.iter().fold(0_i128, |answer, probe| {
        (answer * 31 + probe.rem_euclid(FOLD_PRIME)).rem_euclid(FOLD_PRIME)
    });
    i64::try_from(answer).expect("a residue fits")
}

ns_runtime::for_each_lowering! {
    /// The row stubs of `Integer`'s `bitAnd:`, `bitOr:`, `bitXor:`, `<<`,
    /// `>>`, `\\` and `abs` answer as the rows' leaves at every edge: two
    /// `SmallInteger`s are computed in machine code, and every other
    /// operand -- a `LargeInteger`, a negative or oversized shift count, a
    /// shift out of the range, a zero divisor, the smallest
    /// `SmallInteger`'s `abs`, an argument that is no integer and a future
    /// -- goes on to the leaf, so that every answer is the interpreter's.
    // spec: vm.machine.row-stub-as-leaf
    // spec: vm.dispatch.future-seen-through
    fn bit_operations_answer_as_the_leaf_at_the_edges(lowering) {
        let expected = integer_rows_at_the_edges();
        let interpreted = run_compared(INTEGER_ROWS_AT_THE_EDGES, lowering, false);
        assert_eq!(interpreted, expected);
        assert_eq!(run_compared(INTEGER_ROWS_AT_THE_EDGES, lowering, true), interpreted);
    }
}

/// Two conditionals in a turn, each of which now and then has a `Keeper` make its
/// block, which names `own` by reference. The way from the second's making is met
/// by the one that made a block at the first already: on that one `large` may be
/// what the keeper answered, any object, on the other it is a raw `Float` past what
/// a `SmallFloat64` holds, whose word is made there, an object of its own.
const BOXED_PAST_A_MAKING: &str = indoc! {"
    class BoxedPastAMaking = Object new (
      |
        keeper = Keeper new.
      |
    ) (
      class Keeper = Object new (
        |
          kept ::= nil.
          answer = 3.5.
        |
      ) (
        public ifTrue: action ifFalse: another = (
          kept:: action.
          ^answer
        )
      )

      turning: start round: round = (
        | own ::= start. large ::= start * 1.0e200. index ::= 0. |
        [index < 40] whileTrue: [
          | made rest |
          index:: index + 1.
          large:: large * 1.0.
          made:: (index + round \\\\ 17 = 3 ifTrue: [keeper] ifFalse: [index \\\\ 2 = 0])
            ifTrue: [own:: own + index. 1.5]
            ifFalse: [2.5].
          rest:: index + round \\\\ 29.
          [rest = 0] whileTrue: [
            large:: made.
            rest:: 1.
          ].
          (index + round \\\\ 13 = 3 ifTrue: [keeper] ifFalse: [index \\\\ 2 = 0])
            ifTrue: [own:: own + index]
            ifFalse: [2.5].
        ].
        ^own + (large * 1.0e-200)
      )

      public run: rounds = (
        | round ::= 0. total ::= 0.0. |
        [round < rounds] whileTrue: [
          round:: round + 1.
          total:: total + (self turning: round * 0.5 round: round).
        ].
        ^total asInteger
      )

      public run = (^self run: ROUNDS)
    ) : ()
"};

/// A word made for the loop past a making, where eden is full as it is made, leaves
/// a frame that holds the block that making made, and not what its variable held
/// before: a frame rebuilt there goes on right, as every one is here, and in any
/// build where a debugger asked for the interpreter's frames, the copy was given
/// up while the safepoint was served, or a stack has no room left to enter the
/// code again (`jit::standing::resumed`).
// spec: vm.machine.exit-writes-every-scope
// spec: vm.activation.registers-apart
#[test]
fn a_float_boxed_past_a_making_leaves_the_frame_the_making_left() {
    // Without the threshold, which a debug build alone has, eden fills rarely.
    let (rounds, runs, least) = if cfg!(debug_assertions) {
        ("2000", 2, 100)
    } else {
        ("20000", 8, 1)
    };
    let source = BOXED_PAST_A_MAKING.replace("ROUNDS", rounds);
    let loaded = |compiles: bool| {
        let (mut interpreter, class) = load_spending_with(&source, Lowering::Optimized);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_jit_enabled(compiles);
        (interpreter, class)
    };
    let (mut interpreter, class) = loaded(false);
    let expected = run(&mut interpreter, &class);
    let (mut interpreter, class) = loaded(true);
    for _ in 0..2 {
        assert_eq!(run(&mut interpreter, &class), expected);
    }
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    interpreter.set_every_safepoint_exits(true);
    #[cfg(debug_assertions)]
    interpreter.set_scavenge_threshold(4096);
    let mut exits = 0;
    for _ in 0..runs {
        let (answer, statistics) = run_measured(&mut interpreter, &class);
        assert_eq!(answer, expected);
        exits += statistics.eden_full_exits;
    }
    if !a_stress_mode_is_on() {
        assert!(exits >= least, "{exits} rebuilt");
    }
}

/// A loop whose `action` holds a block its copy evaluates in line, and which now
/// and then has a `Keeper` make a block that names `sum`. `rare` is the turn a
/// keeper keeps the block that writes `action`, on a way no copy compiled before
/// has met: `touch` runs it from then on, and leaves it by an error, before its
/// `^`.
const A_BLOCK_WHERE_ANOTHER_WRITES: &str = indoc! {"
    class BlockWhereAnotherWrites = Object new () (
      class Million = Object new () (
        public value: number = (^1000000)
      )

      class Keeper = Object new (
        |
          kept ::= [3].
        |
      ) (
        public stop = (Error new signal)
        public touch = (^[kept value] on: Error do: [:error | error return: 3])
        public ifTrue: action = (
          kept:: action.
          ^nil
        )
      )

      keep: keeper and: other from: rare to: count = (
        | action sum ::= 0. index ::= 0. |
        [index < count] whileTrue: [
          index:: index + 1.
          action:: [:number | number + 1].
          (index = rare ifTrue: [keeper] ifFalse: [false])
            ifTrue: [action:: Million new. keeper stop. ^sum].
          (index = 15 ifTrue: [other] ifFalse: [false]) ifTrue: [sum:: sum + 1].
          keeper touch.
          sum:: sum + (action value: index).
        ].
        ^sum
      )

      public run = (
        | keeper = Keeper new. other = Keeper new. |
        1 to: 40 do: [:each | keep: keeper and: other from: 0 to: 30].
        ^self keep: keeper and: other from: 100 to: 3000
      )
    ) : ()
"};

/// Once a block that may write a register was made outside the code, its frame
/// goes on in no code that takes the register for a block it evaluates itself.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_frame_whose_block_writes_where_code_keeps_another_goes_on_right() {
    let source = A_BLOCK_WHERE_ANOTHER_WRITES;
    let (mut interpreter, class) = load_spending_with(source, Lowering::Optimized);
    interpreter.set_jit_enabled(false);
    let expected = run(&mut interpreter, &class);
    let (mut interpreter, class) = load_spending_with(source, Lowering::Optimized);
    interpreter.set_optimization_budget(2_000);
    for _ in 0..2 {
        assert_eq!(run(&mut interpreter, &class), expected);
    }
}

/// `block`, which the code of `turning:round:` evaluates itself, lies in a
/// register the block of a conditional names, so that the code shares it once a
/// `Passing` was met. Past there it hands the block to `act:at:`, inlined.
#[cfg(debug_assertions)]
const A_BLOCK_IN_A_SHARED_REGISTER: &str = indoc! {"
    class BlockInASharedRegister = Object new (
      |
        passing = Passing new.
        evaluating = Evaluating new.
        ignoring = Ignoring new.
      |
    ) (
      class Passing = Object new () (
        public ifTrue: action = (^action value)
      )

      class Evaluating = Object new () (
        public act: block at: index = (^block value: index)
      )

      class Ignoring = Object new () (
        public act: block at: index = (^index)
      )

      turning: start round: round = (
        | own ::= start. index ::= 0. rare block = [:each | each + start]. |
        [index < 40] whileTrue: [
          index:: index + 1.
          rare:: index + round \\\\ 17 = 3 ifTrue: [passing] ifFalse: [index \\\\ 2 = 0].
          index \\\\ 5 = 0
            ifTrue: [rare ifTrue: [own:: own + 1]]
            ifFalse: [
              own:: own + ((round = 40 ifTrue: [evaluating] ifFalse: [ignoring])
                act: block at: index)].
          own:: own + (ignoring act: [:each | ^own + each] at: index).
        ].
        ^own
      )

      public run = (
        | round ::= 0. total ::= 0. |
        [round < 100] whileTrue: [
          round:: round + 1.
          total:: total + (self turning: round \\\\ 10 round: round) \\\\ 1000003.
        ].
        ^total
      )
    ) : ()
"};

/// A register holds the block the code evaluates itself whatever its word in the
/// frame says, which a collection drops, since no instruction reads the block
/// there: what the code hands on past the collection is the block.
#[cfg(debug_assertions)]
// spec: vm.machine.shared-variable-in-its-slot
// spec: vm.machine.eliminated-block-made-once
#[test]
fn a_block_code_evaluates_itself_is_read_from_no_word() {
    let source = A_BLOCK_IN_A_SHARED_REGISTER;
    let (mut interpreter, class) = load_spending_with(source, Lowering::Optimized);
    interpreter.set_jit_enabled(false);
    let expected = run(&mut interpreter, &class);
    let (mut interpreter, class) = load_spending_with(source, Lowering::Optimized);
    for mode in [StressMode::OptimizeEarly, StressMode::MoveObjects] {
        interpreter.set_stress(mode, true);
    }
    for _ in 0..2 {
        assert_eq!(run(&mut interpreter, &class), expected);
    }
}
