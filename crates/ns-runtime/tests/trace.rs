//! The developer tool's trace (`docs/design/developer-tool.md`, "Stage 1:
//! tracing"): the sink a host installs, and what it hears. These pin
//! what the JIT's sites record, so they run with the JIT on whatever the
//! environment says, as `tests/jit.rs` does.
#![cfg(ns_jit)]

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use indoc::{formatdoc, indoc};
use ns_runtime::trace_events::descriptions::source_checksum;
use ns_runtime::trace_events::{
    BodyDescription, BodyName, CodeTier, CompactionFreeing, CompileRefusal, CompileTrigger,
    Deferral, FreeCause, HoldReason, InlineDecline, InvalidationCause, OptimizedSwitchRefusal,
    OsrRefusal, ProfileKind, RecompileWalkEnd, RetireReason, SiteState, VacateCause,
};
use ns_runtime::{
    Command, DebugRemote, HostResult, HostSignal, Interpreter, LineBreakpoint, ModuleName,
    Printing, Root, SourceOrigin, StressMode, Symbol, TraceCategories, TraceCategory, TraceEvent,
    TraceEventKind, TraceFilter, TraceSettings, TraceSink,
};
use unattended::attach_unattended;

/// A sink that keeps every event it receives where the test reads it.
struct Collector(Rc<RefCell<Vec<TraceEvent>>>);

impl TraceSink for Collector {
    fn event(&mut self, event: &TraceEvent) {
        self.0.borrow_mut().push(event.clone());
    }
}

/// The settings that trace `categories` through `filter` and print
/// nothing: stage 1's.
fn tracing(categories: TraceCategories, filter: TraceFilter) -> TraceSettings {
    TraceSettings {
        categories,
        filter,
        printing: Printing::default(),
        print_filter: TraceFilter::everything(),
        describe_bodies: false,
    }
}

/// A loop hot enough that the JIT compiles its method and switches into
/// it, and sends that fill caches.
const HOT: &str = indoc! {"
    class Hot = Object new () (
      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + (self twice: index)].
        ^sum.
      )

      twice: number = (
        ^number * 2.
      )
    )
"};

fn expect_ok(result: HostResult, what: &str) -> Root {
    match result {
        Ok(root) => root,
        Err(HostSignal::Return) => panic!("{what}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{what}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// `HOT` loaded and run, after `prepare` was given the interpreter;
/// answers the interpreter after the run.
fn run_hot(prepare: impl FnOnce(&mut Interpreter)) -> Interpreter {
    run_source(HOT, prepare)
}

/// How a test's class makes its instance: its plain factory, or
/// `usingPlatform:` with the interpreter's platform, for a program that
/// reaches the mirrors.
#[derive(Clone, Copy)]
enum Factory {
    Plain,
    UsingPlatform,
}

/// `source`'s class loaded, instantiated and sent `run`, after `prepare`
/// was given the interpreter; answers the interpreter after the run.
fn run_source(source: &str, prepare: impl FnOnce(&mut Interpreter)) -> Interpreter {
    run_source_made_by(source, Factory::Plain, prepare, |_| false)
}

/// `run_source`, the instance made by `factory`, and sent `run` once more
/// when `again`, given the interpreter after the first run, says so.
fn run_source_made_by(
    source: &str,
    factory: Factory,
    prepare: impl FnOnce(&mut Interpreter),
    again: impl FnOnce(&mut Interpreter) -> bool,
) -> Interpreter {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    // On whatever the environment says: the sites that record are the
    // JIT's, and the stress gate runs the suite once with
    // `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(true);
    // Off whatever the environment says: a body the stress mode
    // `PATCH_STATEMENTS` or `STEP_DEBUGGER` patched loses its machine code at
    // every statement.
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::PatchStatements, false);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::StepDebugger, false);
    prepare(&mut interpreter);
    let class = interpreter.load_module(&resolved);
    let instance = match factory {
        Factory::Plain => expect_ok(interpreter.instantiate(&class, &[]), "instantiate"),
        Factory::UsingPlatform => {
            let platform = interpreter.platform();
            expect_ok(
                interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
                "usingPlatform:",
            )
        }
    };
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    if again(&mut interpreter) {
        expect_ok(
            interpreter.send(&instance, Symbol::intern("run"), &[]),
            "run again",
        );
    }
    interpreter
}

/// Tracing costs nothing it is not asked for: without a sink, and with a
/// sink for no category, a run that compiles records no event, so none
/// is delivered.
#[test]
fn no_sink_no_events_and_no_cost() {
    let mut without_sink = run_hot(|_| {});
    assert!(
        without_sink.jit_statistics().compiled_bodies > 0,
        "the run compiled"
    );
    assert_eq!(without_sink.trace_events_recorded(), 0);
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut without_categories = run_hot(|interpreter| {
        interpreter.set_trace(
            tracing(TraceCategories::default(), TraceFilter::everything()),
            Box::new(Collector(Rc::clone(&events))),
        );
    });
    assert!(without_categories.jit_statistics().compiled_bodies > 0);
    assert_eq!(without_categories.trace_events_recorded(), 0);
    assert!(events.borrow().is_empty());
}

/// The events of `categories` that `source`'s `run` delivers through
/// `filter`, after `prepare` was given the interpreter. The stress modes
/// `COMPILE_EARLY` and `OPTIMIZE_EARLY` are off whatever the environment says:
/// the first compiles every body at its first entry and abandons none, the
/// second optimizes every body at once, and these pin what the baseline
/// tier's thresholds decide.
fn traced(
    source: &str,
    categories: &[TraceCategory],
    filter: TraceFilter,
    prepare: impl FnOnce(&mut Interpreter),
) -> Vec<TraceEvent> {
    traced_under(source, categories, filter, |interpreter| {
        interpreter.set_optimization_budget(i64::MAX);
        prepare(interpreter);
    })
}

/// `traced`, every body's optimization budget the JIT's own, as
/// `tests/jit.rs`'s `load_spending_with` leaves it: what the optimizing
/// tier's events need.
fn traced_spending(
    source: &str,
    categories: &[TraceCategory],
    prepare: impl FnOnce(&mut Interpreter),
) -> Vec<TraceEvent> {
    traced_under(source, categories, TraceFilter::everything(), prepare)
}

/// `traced_spending`, the instance made by `usingPlatform:`.
fn traced_spending_using_platform(
    source: &str,
    categories: &[TraceCategory],
    prepare: impl FnOnce(&mut Interpreter),
) -> Vec<TraceEvent> {
    traced_made_by(
        source,
        Factory::UsingPlatform,
        categories,
        TraceFilter::everything(),
        prepare,
        |_| false,
    )
}

/// The events of `categories` that `source`'s `run` delivers through
/// `filter`, the stress modes `COMPILE_EARLY` and `OPTIMIZE_EARLY` off, after
/// `prepare` was given the interpreter.
fn traced_under(
    source: &str,
    categories: &[TraceCategory],
    filter: TraceFilter,
    prepare: impl FnOnce(&mut Interpreter),
) -> Vec<TraceEvent> {
    traced_made_by(source, Factory::Plain, categories, filter, prepare, |_| {
        false
    })
}

/// `traced_under`, the instance made by `factory`, and sent `run` once
/// more when `again` says so (`run_source_made_by`).
fn traced_made_by(
    source: &str,
    factory: Factory,
    categories: &[TraceCategory],
    filter: TraceFilter,
    prepare: impl FnOnce(&mut Interpreter),
    again: impl FnOnce(&mut Interpreter) -> bool,
) -> Vec<TraceEvent> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Box::new(Collector(Rc::clone(&events)));
    let categories = categories
        .iter()
        .fold(TraceCategories::default(), |set, category| {
            set.with(*category)
        });
    run_source_made_by(
        source,
        factory,
        |interpreter| {
            interpreter.set_stress(StressMode::CompileEarly, false);
            interpreter.set_stress(StressMode::OptimizeEarly, false);
            interpreter.set_trace(tracing(categories, filter), sink);
            prepare(interpreter);
        },
        again,
    );
    events.take()
}

/// The events about the body named `body`.
fn about<'events>(events: &'events [TraceEvent], body: &str) -> Vec<&'events TraceEvent> {
    events
        .iter()
        .filter(|event| event.body.as_ref().map(|body| body.name.as_str()) == Some(body))
        .collect()
}

/// A body is compiled at its second entry, an interpreted push: the event
/// names it as the debugger names its frame, says what triggered the
/// compile and how many bytes it took. A compile the boot asked for under a
/// stress mode that optimizes early is served at the run's first push, which
/// counts no entry then, hence a third send.
#[test]
fn a_body_is_traced_compiled_at_its_second_entry() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            ^self twice + self twice + self twice.
          )

          twice = (
            | sum ::= 1. |
            sum:: sum + sum.
            ^sum.
          )
        )
    "};
    let events = traced(
        source,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |_| {},
    );
    let compiled = about(&events, "Test>>twice")
        .into_iter()
        .find_map(|event| match event.kind {
            TraceEventKind::Compiled { trigger, bytes } => Some((event.category, trigger, bytes)),
            _ => None,
        });
    let Some((category, trigger, bytes)) = compiled else {
        panic!("no compile of `twice` traced: {events:?}");
    };
    assert_eq!(category, TraceCategory::Compile);
    assert_eq!(trigger, CompileTrigger::Entry);
    assert!(bytes > 0, "the body took bytes");
}

/// A loop sent once runs its budget out and is optimized within that
/// call, and its frame switches into the copy at the loop's head; once a
/// branch the copy never compiled makes `sum` a `Float`, the copy traps
/// there and the frame, back at the head, is refused the switch, since the
/// copy took `sum` for a `SmallInteger`: refused in the `osr` category and
/// counted in the profile by the reason, never a trap of its own.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_loop_is_traced_switching_into_and_refused_its_optimized_copy() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 300000] whileTrue: [
              index = 200000 ifTrue: [sum:: sum + 0.5].
              sum:: sum + 1.
              index:: index + 1.
            ].
            ^sum.
          )
        )
    "};
    let events = traced_spending(
        source,
        &[TraceCategory::Osr, TraceCategory::Profile],
        |interpreter| {
            interpreter.set_optimization_budget(5_000);
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::SuspendFrames, false);
        },
    );
    let run = about(&events, "Test>>run");
    assert!(
        run.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::OsrOptimizedEntered { folded: 0, .. }
        )),
        "the frame switched into its copy: {events:?}"
    );
    if a_stress_mode_changes_the_switch() {
        return;
    }
    assert!(
        run.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::OsrOptimizedRefused {
                reason: OptimizedSwitchRefusal::ValueKind,
                ..
            }
        )),
        "the frame holding a `Float` is refused: {events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Counted {
                kind: ProfileKind::OptimizedSwitchRefused(OptimizedSwitchRefusal::ValueKind),
                ..
            }
        )),
        "the refusal is counted in the profile: {events:?}"
    );
}

/// A frame whose caller's copy inlined its body at another send is
/// refused that copy for good -- its scope chain is another -- so its
/// run-out asks for the walk rather than the switch: its own body is
/// optimized and the frame switches into that copy, with no refusal at
/// every budget. `drive:count:`'s copy inlines `spin:` at the send its
/// short calls ran; the long call runs the other send.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_frame_refused_a_callers_copy_for_good_is_optimized_on_its_own() {
    let source = indoc! {"
        class Test = Object new () (
          class A = Object new () (
            public spin: count = (
              |
                sum ::= 0.
                index ::= 0.
              |
              [index < count] whileTrue: [
                sum:: sum + 1.
                index:: index + 1.
              ].
              ^sum.
            )
          )

          drive: receiver count: count = (
            count > 1000 ifTrue: [^(receiver spin: count) + 1].
            ^receiver spin: count.
          )

          public run = (
            |
              a = A new.
              total ::= 0.
            |
            1 to: 20000 do: [:turn | total:: total + (self drive: a count: 40)].
            ^total + (self drive: a count: 3000000).
          )
        )
    "};
    let events = traced_spending(
        source,
        &[TraceCategory::Osr, TraceCategory::Optimize],
        // The stress switch exists in a debug build only.
        |#[cfg_attr(
            not(debug_assertions),
            expect(
                unused_variables,
                reason = "the stress mode it switches off exists in a debug build only"
            )
        )]
         interpreter| {
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::SuspendFrames, false);
        },
    );
    if a_stress_mode_changes_the_switch() {
        return;
    }
    let spin = about(&events, "Test/A>>spin:");
    let refused = spin
        .iter()
        .filter(|event| matches!(event.kind, TraceEventKind::OsrOptimizedRefused { .. }))
        .count();
    assert!(refused <= 1, "refused once at most: {events:?}");
    assert!(
        spin.iter()
            .any(|event| matches!(event.kind, TraceEventKind::Optimized { .. })),
        "`spin:` is optimized on its own: {events:?}"
    );
    assert!(
        spin.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::OsrOptimizedEntered { folded: 0, .. }
        )),
        "the frame switches into its own copy: {events:?}"
    );
}

/// `keep:turns:in:whileAway:` makes a block that names `object` by reference,
/// for `keeper`, no Boolean, and loops. `run` has its copy inline the one
/// `ifTrue:` it has seen, and so eliminate the block. Its last send runs a
/// frame of that copy which leaves it at a branch that never ran, below
/// which `away` brings five more classes of keeper, so that the copy is
/// retired and the next one sends `ifTrue:`, making the block itself.
/// `object` is read by nothing but the block, which no one holds, so that the
/// frame, which asks a weak array before it returns, no longer has it.
const A_BLOCK_OF_A_RETIRED_COPY: &str = indoc! {"
    class Test usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
        unread = kernel WeakArray new: 1.
        first = First new.
      |
    ) (
      class First = Object new () (
        public ifTrue: block = (
          ^nil.
        )
      )
      class Second = First new () ()
      class Third = First new () ()
      class Fourth = First new () ()
      class Fifth = First new () ()
      class Sixth = First new () ()

      keep: keeper turns: turns in: weak whileAway: isAway = (
        |
          object ::= {nil}.
          index ::= 0.
        |
        weak at: 1 put: object.
        keeper ifTrue: [object:: object].
        [index < turns] whileTrue: [
          index:: index + 1.
          index = 20 ifTrue: [isAway ifTrue: [away]].
        ].
        isAway ifTrue: [kernel garbageCollect].
        ^(weak at: 1) isNil.
      )

      away = (
        | keepers = {Second new. Third new. Fourth new. Fifth new. Sixth new}. |
        1 to: 4000 do: [:turn |
          self keep: (keepers at: turn \\\\ 5 + 1) turns: 40 in: unread whileAway: false.
        ].
      )

      public run = (
        1 to: 4000 do: [:turn | self keep: first turns: 40 in: unread whileAway: false].
        (self keep: first turns: 1000000 in: (kernel WeakArray new: 1) whileAway: true)
          ifFalse: [self theFrameKeepsWhatNoBlockIsLeftToRead].
        ^nil.
      )
    )
"};

/// `keep:turns:` makes a block that names `count` by reference, for a
/// `keeper` that is no Boolean, in the interpreter, which reifies its
/// frame, and loops long enough to be optimized within that one call. The
/// keeper stores the block, so that no copy eliminates it.
const A_BLOCK_OF_A_REIFIED_FRAME: &str = indoc! {"
    class Test = Object new () (
      class Keeper = Object new (
        |
          kept ::= nil.
        |
      ) (
        public ifTrue: block = (
          kept:: block.
          ^nil.
        )
      )

      keep: keeper turns: turns = (
        |
          count ::= 1.
          index ::= 0.
        |
        keeper ifTrue: [count:: count + 1].
        [index < turns] whileTrue: [index:: index + 1].
        ^index.
      )

      public run = (
        ^self keep: Keeper new turns: 1000000.
      )
    )
"};

/// The reasons the frames of `body`, a method of `source`'s, were refused
/// an optimized copy for while `run` ran, how often one entered a copy, and
/// how many reified frames of any body entered theirs.
fn optimized_switches_of(
    body: &str,
    source: &str,
    factory: Factory,
) -> (Vec<OptimizedSwitchRefusal>, usize, u64) {
    let mut reified = 0;
    let events = traced_made_by(
        source,
        factory,
        &[TraceCategory::Osr],
        TraceFilter::everything(),
        |#[cfg_attr(
            not(debug_assertions),
            expect(
                unused_variables,
                reason = "the stress mode it switches off exists in a debug build only"
            )
        )]
         interpreter| {
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::SuspendFrames, false);
        },
        |interpreter| {
            reified = interpreter.jit_statistics().optimized_switches_reified;
            false
        },
    );
    let refused = about(&events, body)
        .iter()
        .filter_map(|event| match event.kind {
            TraceEventKind::OsrOptimizedRefused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect();
    let entered = about(&events, body)
        .iter()
        .filter(|event| matches!(event.kind, TraceEventKind::OsrOptimizedEntered { .. }))
        .count();
    (refused, entered, reified)
}

/// A frame that made a block naming its registers by reference in a copy
/// that eliminated it, and so is marked but not reified, enters the next
/// copy, whose own `MakeClosure` decides the mark, and is refused by none
/// for it. The variable the block reads goes with the block, not the frame.
// spec: vm.machine.switch-into-optimized-code
// spec: runtime.memory.variable-lifetime
#[test]
fn a_marked_frame_enters_the_copy_that_makes_its_blocks() {
    let (refused, entered, _) = optimized_switches_of(
        "Test>>keep:turns:in:whileAway:",
        A_BLOCK_OF_A_RETIRED_COPY,
        Factory::UsingPlatform,
    );
    if a_stress_mode_changes_the_switch() {
        return;
    }
    assert!(
        !refused.contains(&OptimizedSwitchRefusal::RegistersRetained),
        "for its mark: {refused:?}"
    );
    assert!(entered >= 1, "the marked frame switches into the new copy");
}

/// A frame that made the block in the interpreter is reified, and enters
/// its copy marked as it is: the copy's own `MakeClosure` decides the mark
/// and shares with the block the registers it names.
// spec: vm.machine.switch-into-optimized-code
#[test]
fn a_marked_reified_frame_enters_its_copy() {
    let (refused, _, reified) = optimized_switches_of(
        "Test>>keep:turns:",
        A_BLOCK_OF_A_REIFIED_FRAME,
        Factory::Plain,
    );
    if a_stress_mode_changes_the_switch() {
        return;
    }
    assert_eq!(refused, []);
    assert!(reified >= 1, "the reified frame enters the copy");
}

/// Whether a stress mode changes which copy a frame at a backward jump
/// finds, or whether it finds one: by freeing, retiring or compiling
/// copies at its own moments.
fn a_stress_mode_changes_the_switch() -> bool {
    [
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
        StressMode::LeaveCallers,
        StressMode::InterpretCallees,
        StressMode::PauseDebugger,
        StressMode::ReenterLoops,
    ]
    .into_iter()
    .any(StressMode::is_on_in_environment)
}

/// A loop sent once is compiled at a backward jump and its frame switched
/// into the machine code at the loop's head: both events name the same
/// head.
#[test]
fn a_loop_is_traced_entering_by_osr() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 100000] whileTrue: [
              sum:: sum + index.
              index:: index + 1.
            ].
            ^sum.
          )
        )
    "};
    let events = traced(
        source,
        &[TraceCategory::Compile, TraceCategory::Osr],
        TraceFilter::everything(),
        // The stress mode `SUSPEND_FRAMES` serves a safepoint at the loop's
        // backward jumps, rebuilding the stack, and no jump reaches the
        // count that compiles.
        |interpreter| {
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::SuspendFrames, false);
            #[cfg(not(debug_assertions))]
            let _ = interpreter;
        },
    );
    let run = about(&events, "Test>>run");
    let compiled = run.iter().find_map(|event| match event.kind {
        TraceEventKind::OsrCompiled { loop_head } => Some((event.category, loop_head)),
        _ => None,
    });
    let entered = run.iter().find_map(|event| match event.kind {
        TraceEventKind::OsrEntered { loop_head } => Some((event.category, loop_head)),
        _ => None,
    });
    let (Some((compiled_category, compiled_at)), Some((entered_category, entered_at))) =
        (compiled, entered)
    else {
        panic!("no on-stack replacement of `run` traced: {events:?}");
    };
    assert_eq!(compiled_category, TraceCategory::Osr);
    assert_eq!(entered_category, TraceCategory::Osr);
    assert_eq!(compiled_at, entered_at, "the loop's head");
    assert!(
        run.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Compiled {
                trigger: CompileTrigger::BackJump,
                ..
            }
        )),
        "the compile names its trigger: {events:?}"
    );
}

/// A body entered while the JIT is off is refused for good, and the event
/// says why.
#[test]
fn a_body_entered_while_the_jit_is_off_is_traced_refused() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            ^3 + 4.
          )
        )
    "};
    let events = traced(
        source,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |interpreter| interpreter.set_jit_enabled(false),
    );
    assert!(
        about(&events, "Test>>run").iter().any(|event| matches!(
            event.kind,
            TraceEventKind::CompileRefused {
                reason: CompileRefusal::JitOff,
                ..
            }
        )),
        "{events:?}"
    );
}

/// `step:` sends `one`, which its class answers by the setter of its slot
/// `doesNotUnderstand`: its machine code leaves at every call.
const ABANDONING: &str = indoc! {"
    class Test = Object new (
      | public doesNotUnderstand ::= nil. |
    ) (
      twice: value = (
        ^value + value
      )
      step: value = (
        |
          doubled = self twice: value.
        |
        self one.
        ^doubled + 1.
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

/// Off whatever the environment says: the stress mode `COMPACT_CODE` frees
/// `ABANDONING`'s `step:` and compiles it again, its exits counted from none,
/// and the stress modes `COLLECT_NURSERY` and `COLLECT_HEAP` halve its exits at
/// every collection they force: under them a thousand calls need not
/// spend its budget.
fn abandoning_stress_off(interpreter: &mut Interpreter) {
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::CompactCode, false);
        interpreter.set_stress(StressMode::CollectNursery, false);
        interpreter.set_stress(StressMode::CollectHeap, false);
    }
    #[cfg(not(debug_assertions))]
    let _ = interpreter;
}

/// A body whose send its class answers by the setter of its slot
/// `doesNotUnderstand` leaves its machine code at every call, and is abandoned once it has
/// spent its exit budget, as in `tests/jit.rs`'s
/// `a_body_that_keeps_leaving_is_abandoned`.
#[test]
fn an_exiting_body_is_traced_abandoned() {
    let events = traced(
        ABANDONING,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        abandoning_stress_off,
    );
    let abandoned = about(&events, "Test>>step:")
        .into_iter()
        .find_map(|event| match event.kind {
            TraceEventKind::Abandoned { exits } => Some((event.category, exits)),
            _ => None,
        });
    let Some((category, exits)) = abandoned else {
        panic!("no abandonment of `step:` traced: {events:?}");
    };
    assert_eq!(category, TraceCategory::Compile);
    assert!(exits > 0, "abandoned for its exits");
}

/// A filter of one method delivers that method's events only.
#[test]
fn the_filter_keeps_one_body() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 10] whileTrue: [
              sum:: sum + self a + self b.
              index:: index + 1.
            ].
            ^sum.
          )

          a = (
            | value ::= 1. |
            value:: value + 1.
            ^value.
          )

          b = (
            | value ::= 2. |
            value:: value + 1.
            ^value.
          )
        )
    "};
    let filter = TraceFilter::parse(&["Test>>a"]).expect("a valid filter");
    let events = traced(
        source,
        &[TraceCategory::Compile, TraceCategory::Osr],
        filter,
        |_| {},
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event.kind, TraceEventKind::Compiled { .. })),
        "`a` is compiled: {events:?}"
    );
    assert!(
        events
            .iter()
            .all(|event| event.body.as_ref().map(|body| body.name.as_str()) == Some("Test>>a")),
        "{events:?}"
    );
}

/// A callee reached only from machine code -- its sends start once the
/// loop runs in its compiled code -- is compiled at a compiled call's
/// miss: the event says so, recorded in the miss leaf and delivered after
/// it, at the next safepoint or the run's end.
#[test]
fn a_body_first_compiled_at_a_compiled_call_is_traced_call() {
    let source = indoc! {"
        class Test = Object new () (
          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 1000] whileTrue: [
              index > 500 ifTrue: [sum:: sum + self callee].
              index:: index + 1.
            ].
            ^sum.
          )

          callee = (
            | value ::= 1. |
            value:: value + 1.
            ^value.
          )
        )
    "};
    let events = traced(
        source,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        // The stress mode `SUSPEND_FRAMES` keeps the loop from being compiled,
        // and `PAUSE_DEBUGGER`'s stops send the loop's frame back to the
        // interpreter, so that under either the callee's second entry
        // may be an interpreted push.
        |interpreter| {
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::SuspendFrames, false);
                interpreter.set_stress(StressMode::PauseDebugger, false);
            }
            #[cfg(not(debug_assertions))]
            let _ = interpreter;
        },
    );
    let callee = about(&events, "Test>>callee");
    assert!(
        callee.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Compiled {
                trigger: CompileTrigger::Call,
                ..
            }
        )),
        "{events:?}"
    );
    assert!(
        !callee.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Compiled {
                trigger: CompileTrigger::Entry,
                ..
            }
        )),
        "never at an interpreted entry: {events:?}"
    );
}

/// A loop whose method is hot: `run` sends `step:` a million times, from
/// its compiled loop, and its optimized copy inlines `step:`. A statement
/// no turn reaches stands before the loop, for a breakpoint that patches
/// the body without stopping.
const HOT_LOOP: &str = indoc! {"
    class Test = Object new () (
      public run = (
        |
          sum ::= 0.
          index ::= 0.
        |
        sum < 0 ifTrue: [
          ^0].
        [index < 1000000] whileTrue: [
          sum:: sum + (self step: index).
          index:: index + 1.
        ].
        ^sum.
      )

      step: value = (
        ^value + 1.
      )
    )
"};

/// Off whatever the environment says: the stress mode `SUSPEND_FRAMES` serves a
/// safepoint at the loop's backward jumps, rebuilding the stack, so that the
/// loop is never compiled and its method spends no budget. The stress modes
/// `FORCE_DEOPTS` and `DISCARD_OPTIMIZED` went off with the stress mode
/// `OPTIMIZE_EARLY` (`traced_under`).
fn hot_loop_stress_off(interpreter: &mut Interpreter) {
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::SuspendFrames, false);
    #[cfg(not(debug_assertions))]
    let _ = interpreter;
}

/// A hot loop's method is requested once its budget runs out -- the walk
/// up the stack saying where it stopped -- and installed, and its plan
/// inlines the callee its loop sends.
#[test]
fn a_hot_loop_is_traced_requested_and_optimized() {
    let events = traced_spending(
        HOT_LOOP,
        &[TraceCategory::Optimize, TraceCategory::Inlining],
        hot_loop_stress_off,
    );
    let run = about(&events, "Test>>run");
    assert!(
        run.iter()
            .any(|event| event.category == TraceCategory::Optimize
                && matches!(event.kind, TraceEventKind::OptimizationRequested { .. })),
        "{events:?}"
    );
    assert!(
        run.iter()
            .any(|event| event.category == TraceCategory::Optimize
                && matches!(event.kind, TraceEventKind::Optimized { bytes, .. } if bytes > 0)),
        "{events:?}"
    );
    assert!(
        run.iter()
            .any(|event| event.category == TraceCategory::Inlining
                && matches!(
                    &event.kind,
                    TraceEventKind::Inlined { in_body, callee, .. }
                        if in_body.name == "Test>>run" && callee.name == "Test>>step:"
                )),
        "{events:?}"
    );
}

/// The requests `source`'s `run` makes of the optimizing tier, each the body
/// asked for, the one whose budget ran out and why the walk between them ended,
/// every body's budget five thousand instructions; none where the environment
/// turns a stress mode on, each of which changes which copy of a body runs when
/// or which frames stand: the run then holds only that the walk ends.
fn requests_of(source: &str) -> Option<Vec<(String, String, RecompileWalkEnd)>> {
    let events = traced_spending(source, &[TraceCategory::Optimize], |interpreter| {
        interpreter.set_optimization_budget(5_000);
    });
    let requests = events.iter().filter_map(|event| match &event.kind {
        TraceEventKind::OptimizationRequested {
            spent_by, walk_end, ..
        } => Some((
            event.body.as_ref()?.name.clone(),
            spent_by.name.clone(),
            *walk_end,
        )),
        _ => None,
    });
    #[cfg(debug_assertions)]
    if StressMode::any_is_on_in_environment() {
        return None;
    }
    Some(requests.collect())
}

/// Whether one of `requests` is for `body`, from the budget of one other than
/// it.
fn asked_from_above(requests: &[(String, String, RecompileWalkEnd)], body: &str) -> bool {
    (requests.iter()).any(|(asked, spent_by, _)| asked == body && spent_by != body)
}

/// A home is found under a loop method that stands in optimized code: `each:`
/// gets its copy for `first:`'s block, and `second:`'s block runs its budget
/// out in baseline code, called from that copy. The walk goes on past the copy
/// to `second:`, which is called often and whose plan inlines both.
// spec: vm.machine.standing-frames
#[test]
fn a_home_is_found_below_a_loop_method_in_optimized_code() {
    let Some(requests) = requests_of(indoc! {"
        class Test = Object new () (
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

          first: count = (
            ^self each: [:value | value + 1] upTo: count
          )

          second: count = (
            ^self each: [:value | (value * 3) + (value * 5) + (value * 7) - (value * 14)] upTo: count
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            sum:: (self first: 1) + (self second: 1).
            sum:: sum + (self first: 1) + (self second: 1).
            sum:: sum + (self first: 2000).
            [index < 40] whileTrue: [
              sum:: sum + (self second: 30).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "}) else {
        return;
    };
    assert!(
        (requests.iter()).any(|(asked, ..)| asked == "Test>>each:upTo:"),
        "the loop method has its copy first: {requests:?}"
    );
    assert!(asked_from_above(&requests, "Test>>second:"), "{requests:?}");
}

/// A home with a breakpoint in it is not asked for, since no copy of it would
/// stop there: the walk ends below it, and the block that ran its budget out
/// gets its copy at once. The breakpoint stands on a statement no call reaches.
// spec: vm.machine.standing-frames
#[test]
fn a_home_with_a_breakpoint_leaves_its_block_its_copy() {
    let source = indoc! {"
        class Test = Object new () (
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

          home: count = (
            count < 0 ifTrue: [^0].
            ^self each: [:value | (value * 3) + (value * 5) - (value * 7)] upTo: count
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 400] whileTrue: [
              sum:: sum + (self home: 30).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "};
    let mut remote: Option<DebugRemote> = None;
    let events = traced_spending(source, &[TraceCategory::Optimize], |interpreter| {
        interpreter.set_optimization_budget(5_000);
        let attached = attach_unattended(interpreter);
        let offset = source.find("^0].").expect("the statement no call reaches");
        attached.send(Command::SetBreakpoints {
            module: ModuleName::named("Test"),
            breakpoints: vec![LineBreakpoint::at_offset(
                u32::try_from(offset).expect("a small source"),
            )],
        });
        remote = Some(attached);
    });
    drop(remote);
    #[cfg(debug_assertions)]
    if StressMode::any_is_on_in_environment() {
        return;
    }
    let home = about(&events, "Test>>home:");
    assert!(
        !(home.iter()).any(|event| matches!(
            &event.kind,
            TraceEventKind::OptimizationRequested { spent_by, .. }
                if spent_by.name != "Test>>home:"
        )),
        "{events:?}"
    );
    let block = about(&events, "[] in Test>>home:");
    assert!(
        (block.iter()).any(|event| matches!(event.kind, TraceEventKind::Optimized { .. })),
        "{events:?}"
    );
}

/// The caller of two loops in one another is found: `table:` hands
/// `each:upTo:` a block that hands it another, whose run-out goes up past
/// `each:`, standing in its copy, to `table:`, and on to `run`, whose plan
/// inlines them all.
// spec: vm.machine.standing-frames
#[test]
fn the_caller_of_loops_in_one_another_is_found() {
    let Some(requests) = requests_of(indoc! {"
        class Test = Object new () (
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

          table: size = (
            ^self each: [:row | self each: [:column | (row * column) + (column * 3) - (row * 5) + column] upTo: size] upTo: size
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 400] whileTrue: [
              sum:: sum + (self table: 12).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "}) else {
        return;
    };
    assert!(asked_from_above(&requests, "Test>>run"), "{requests:?}");
}

/// The walk ends at a scope that a standing frame of optimized code inlined:
/// `weigh:`, which no copy inlines at a site of five receivers, runs its budget
/// out under `apply:`, which `run`'s copy inlined, and is asked for itself. A
/// copy of `apply:` would never be entered from there.
// spec: vm.machine.standing-frames
#[test]
fn the_walk_ends_at_a_scope_a_standing_frame_inlined() {
    let Some(requests) = requests_of(indoc! {"
        class Test = Object new (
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

          apply: value = (
            ^((receivers at: (value \\\\ 5) + 1) weigh: value) + value
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            receivers at: 1 put: S1 new.
            receivers at: 2 put: S2 new.
            receivers at: 3 put: S3 new.
            receivers at: 4 put: S4 new.
            receivers at: 5 put: S5 new.
            [index < 20000] whileTrue: [
              sum:: sum + (self apply: index).
              index:: index + 1.
            ].
            ^sum
          )
        )
    "}) else {
        return;
    };
    let weigh = "Test/Base>>weigh:";
    let ended =
        (requests.iter()).filter(|(asked, spent_by, _)| asked == weigh && spent_by == weigh);
    let ends: Vec<RecompileWalkEnd> = ended.map(|(.., walk_end)| *walk_end).collect();
    assert!(
        ends.contains(&RecompileWalkEnd::InlinedIntoACopyBelow),
        "{requests:?}"
    );
    assert!(!asked_from_above(&requests, "Test>>apply:"), "{requests:?}");
}

/// A scope inlined by a copy that was given up while its frame stands ends the
/// walk too: `turn:`'s next version inlines `apply:` again. The last receiver's
/// own `weigh:` hands `turn:` a `Float`, at which its copy traps twice at one
/// site above the frame that stands in it, and then runs its budget out in a
/// loop.
// spec: vm.machine.standing-frames
#[test]
fn the_walk_ends_at_a_scope_inlined_by_a_copy_given_up() {
    let source = indoc! {"
        class Test = Object new (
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
          class Last = Base new () (
            public weigh: value = (
              |
                sum ::= 0.
                index ::= 0.
              |
              wear.
              [index < 3000] whileTrue: [
                sum:: sum + index.
                index:: index + 1.
              ].
              ^sum
            )
          )

          apply: value = (
            ^((receivers at: (value \\\\ 5) + 1) weigh: value) + value
          )

          turn: count = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < count] whileTrue: [
              sum:: sum + (self apply: index).
              index:: index + 1.
            ].
            ^sum
          )

          wear = (
            1 to: 6 do: [:each | self turn: -0.5].
          )

          public run = (
            |
              sum ::= 0.
            |
            receivers at: 1 put: S1 new.
            receivers at: 2 put: S2 new.
            receivers at: 3 put: S3 new.
            receivers at: 4 put: S4 new.
            receivers at: 5 put: S5 new.
            sum:: (self turn: 4000) + (self turn: 4000).
            receivers at: 1 put: Last new.
            ^sum + (self turn: 1)
          )
        )
    "};
    let categories = [TraceCategory::Optimize, TraceCategory::Deoptimize];
    let events = traced_spending(source, &categories, |interpreter| {
        interpreter.set_optimization_budget(5_000);
    });
    #[cfg(debug_assertions)]
    if StressMode::any_is_on_in_environment() {
        return;
    }
    let of_turn = |event: &TraceEvent| {
        let body = event.body.as_ref();
        body.is_some_and(|body| body.name == "Test>>turn:")
    };
    let given_up = (events.iter())
        .position(|event| of_turn(event) && matches!(event.kind, TraceEventKind::Retired { .. }))
        .unwrap_or_else(|| panic!("the copy is given up: {events:?}"));
    let asked = (events.iter())
        .position(|event| {
            let body = event.body.as_ref();
            body.is_some_and(|body| body.name == "Test/Last>>weigh:")
                && matches!(
                    event.kind,
                    TraceEventKind::OptimizationRequested {
                        walk_end: RecompileWalkEnd::InlinedIntoACopyBelow,
                        ..
                    }
                )
        })
        .unwrap_or_else(|| panic!("the walk ends at `apply:`: {events:?}"));
    assert!(given_up < asked, "{events:?}");
    assert!(
        !(events[given_up..asked].iter())
            .any(|event| of_turn(event) && matches!(event.kind, TraceEventKind::Optimized { .. })),
        "no other copy came meanwhile: {events:?}"
    );
}

/// A hot loop that compares a string with `==`, which the plan inlines
/// as `Value>>==`, whose leaf the graph does not express for a string,
/// and sends `value:` to a block that weighs more than a block the plan
/// inlines may: thirty sends of `step:`. Before the loop, a nested
/// class's accessor and its factory run, neither of them snapshotted.
fn comparing_loop() -> String {
    let steps: String = (0..30)
        .map(|_| "        value:: self step: value.\n")
        .collect();
    formatdoc! {"
        class Test = Object new () (
          class Account = () ()

          public run = (
            |
              account = Account new.
              sum ::= 0.
              index ::= 0.
              heavy = [:number |
                | value ::= number. |
        {steps}        value
              ].
            |
            [index < 1000000] whileTrue: [
              ('a' == account) ifTrue: [
                sum:: sum + 1].
              sum:: sum + (heavy value: index).
              index:: index + 1.
            ].
            ^sum.
          )

          step: value = (
            ^value + 1.
          )
        )
    "}
}

/// The declines of callees that are no body are folded into one event
/// per copy, counting them by reason, while a callee that is a body --
/// the block that weighs too much -- keeps its own `declined` event.
#[test]
fn declines_of_no_body_are_folded_per_copy() {
    let events = traced_spending(
        &comparing_loop(),
        &[TraceCategory::Optimize, TraceCategory::Inlining],
        |interpreter| {
            hot_loop_stress_off(interpreter);
            // Off whatever the environment says: the stress mode `CLEAR_CACHES`
            // vacates every cache at each safepoint, leaving the plan no
            // receiver to inline `==` for, and the stress mode `COMPACT_CODE`
            // frees the code whose budget would request the copy.
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::ClearCaches, false);
                interpreter.set_stress(StressMode::CompactCode, false);
            }
        },
    );
    let run = about(&events, "Test>>run");
    assert!(
        run.iter()
            .any(|event| matches!(event.kind, TraceEventKind::Optimized { .. })),
        "{events:?}"
    );
    // Every compile that made a plan traces its decisions, installed or
    // not: an installed copy, a refusal after planning -- every refusal
    // but too many instructions, which comes before the plan -- and a
    // zone without room, which defers.
    let planned = run
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                TraceEventKind::Optimized { .. }
                    | TraceEventKind::OptimizationDeferred {
                        reason: Deferral::ZoneFull,
                        ..
                    }
            ) || matches!(
                event.kind,
                TraceEventKind::OptimizationRefused { reason, .. }
                    if reason != CompileRefusal::TooManyInstructions
            )
        })
        .count();
    let folded: Vec<&Vec<(InlineDecline, u32)>> = run
        .iter()
        .filter_map(|event| match &event.kind {
            TraceEventKind::InlineDeclinedNoBody { reasons, .. } => Some(reasons),
            _ => None,
        })
        .collect();
    assert_eq!(folded.len(), planned, "one per planned compile: {events:?}");
    for reasons in &folded {
        // `Account` and `new`, which ran once before the loop, and the
        // string's `==` leaf, in declaration order.
        assert_eq!(
            reasons.as_slice(),
            [
                (InlineDecline::NotSnapshotted, 2),
                (InlineDecline::NotExpressed, 1)
            ],
            "{events:?}"
        );
    }
    assert!(
        run.iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::InlineDeclined {
                callee,
                reason: InlineDecline::OverWeight,
                ..
            } if callee.name == "[] in Test>>run"
        )),
        "the heavy block declined on its own: {events:?}"
    );
}

/// A body a breakpoint patched stays in its baseline code: its request is
/// put off, and the event says why. The breakpoint stands on a statement
/// no turn reaches, so that the run never stops.
#[test]
fn a_patched_body_is_traced_deferred() {
    let mut remote: Option<DebugRemote> = None;
    let events = traced_spending(HOT_LOOP, &[TraceCategory::Optimize], |interpreter| {
        hot_loop_stress_off(interpreter);
        let attached = attach_unattended(interpreter);
        let offset = HOT_LOOP
            .find("^0].")
            .expect("the statement no turn reaches");
        attached.send(Command::SetBreakpoints {
            module: ModuleName::named("Test"),
            breakpoints: vec![LineBreakpoint::at_offset(
                u32::try_from(offset).expect("a small source"),
            )],
        });
        remote = Some(attached);
    });
    drop(remote);
    assert!(
        about(&events, "Test>>run").iter().any(|event| matches!(
            event.kind,
            TraceEventKind::OptimizationDeferred {
                reason: Deferral::Patched,
                ..
            }
        )),
        "{events:?}"
    );
}

/// Under the stress mode `OPTIMIZE_EARLY` a body's first spend requests its own
/// copy, with no walk up the stack: the request is traced as not walked,
/// so that every body optimized has its request.
#[test]
fn the_stress_mode_optimize_early_s_requests_are_traced_not_walked() {
    let events = traced_spending(HOT_LOOP, &[TraceCategory::Optimize], |interpreter| {
        hot_loop_stress_off(interpreter);
        interpreter.set_stress(StressMode::OptimizeEarly, true);
    });
    // Of the program's own bodies: one the boot asked for is compiled in this
    // run too, its request untraced.
    let optimized: Vec<&TraceEvent> = events
        .iter()
        .filter(|event| matches!(event.kind, TraceEventKind::Optimized { .. }))
        .filter(|event| {
            let body = event.body.as_ref();
            body.is_some_and(|body| body.name.starts_with("Test>>"))
        })
        .collect();
    assert!(!optimized.is_empty(), "{events:?}");
    for event in optimized {
        assert!(
            events.iter().any(|request| request.body == event.body
                && matches!(
                    request.kind,
                    TraceEventKind::OptimizationRequested {
                        walk_end: RecompileWalkEnd::NotWalked,
                        ..
                    }
                )),
            "{events:?}"
        );
    }
}

/// `sum:` loops over a sum of its argument, optimized while every
/// argument is a `SmallInteger`; then given a `Float`, its copy's sum
/// traps, and traps again at the same site at the next call, which makes
/// the copy not entrant.
const TRAPPING: &str = indoc! {"
    class Test = Object new () (
      public run = (
        |
          total ::= 0.
          index ::= 0.
        |
        [index < 2000] whileTrue: [
          total:: total + (self sum: 1).
          index:: index + 1.
        ].
        index:: 0.
        [index < 20] whileTrue: [
          total:: total + (self sum: 0.5) asInteger.
          index:: index + 1.
        ].
        ^total.
      )

      sum: value = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + value.
          index:: index + 1.
        ].
        ^sum.
      )
    )
"};

/// Off whatever the environment says, beside `hot_loop_stress_off`'s:
/// `COMPACT_CODE`'s compactions free `TRAPPING`'s copy between its
/// traps, so that no copy traps twice.
fn trapping_stress_off(interpreter: &mut Interpreter) {
    hot_loop_stress_off(interpreter);
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::CompactCode, false);
}

/// `TRAPPING`'s copy is retired for its traps.
#[test]
fn a_trapping_copy_is_traced_retired() {
    let events = traced_spending(TRAPPING, &[TraceCategory::Deoptimize], trapping_stress_off);
    assert!(
        events
            .iter()
            .any(|event| event.category == TraceCategory::Deoptimize
                && matches!(
                    event.kind,
                    TraceEventKind::Retired {
                        reason: RetireReason::Traps,
                        ..
                    }
                )),
        "{events:?}"
    );
}

/// `run`'s copy inlines `Counter>>step:`, its type-case guarded on
/// `Counter`'s application; the edit that replaces `step:` rebuilds that
/// application, and frees the copy for it.
#[test]
fn an_edit_is_traced_invalidating_the_copy() {
    let source = indoc! {"
        class Test usingPlatform: platform = Object new (
          |
            ClassMirror = platform mirrors ClassMirror.
          |
        ) (
          class Counter = Object new () (
            public step: value = (
              ^value + 1.
            )
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
              counter = Counter new.
            |
            [index < 1000000] whileTrue: [
              sum:: sum + (counter step: index).
              index:: index + 1.
            ].
            self edit.
            ^sum.
          )

          edit = (
            | builder |
            builder:: (ClassMirror reflecting: Counter) mixin declaration asBuilder.
            builder instanceSide methods addFromSource: 'public step: value = ( ^value + 2 )'.
            builder install.
          )
        )
    "};
    let events =
        traced_spending_using_platform(source, &[TraceCategory::Deoptimize], hot_loop_stress_off);
    assert!(
        about(&events, "Test>>run").iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Invalidated {
                cause: InvalidationCause::Edit,
                ..
            }
        )),
        "{events:?}"
    );
}

/// An install vacates only the entries naming what it re-applied, and is
/// traced doing so as one `vacated cause=edit` event about no body, its
/// migration's forward included: `Counter`'s header edit adds a slot, so
/// the install forwards the counter `run` holds.
// spec: vm.dispatch.invalidation-after-change
#[test]
fn an_install_is_traced_vacating_the_caches_once() {
    let source = indoc! {"
        class Test usingPlatform: platform = Object new (
          |
            ClassMirror = platform mirrors ClassMirror.
          |
        ) (
          class Counter = Object new () (
            public step: value = (
              ^value + 1.
            )
          )

          public run = (
            | counter = Counter new. |
            counter step: 1.
            self edit.
            ^counter step: 1.
          )

          edit = (
            | builder |
            builder:: (ClassMirror reflecting: Counter) mixin declaration asBuilder.
            builder header source: 'class Counter = Object new (| public added ::= 5. |)'.
            builder install.
          )
        )
    "};
    let events = traced_made_by(
        source,
        Factory::UsingPlatform,
        &[TraceCategory::Caches],
        TraceFilter::everything(),
        |_| {},
        |_| false,
    );
    let vacated: Vec<&TraceEvent> = events
        .iter()
        .filter(|event| {
            event.kind
                == TraceEventKind::CachesVacated {
                    cause: VacateCause::Edit,
                }
        })
        .collect();
    assert_eq!(vacated.len(), 1, "{events:?}");
    assert!(vacated[0].body.is_none());
    assert_eq!(vacated[0].category, TraceCategory::Caches);
}

/// The program of `tests/jit.rs`'s
/// `a_zone_with_room_for_a_few_bodies_leaves_the_output_right`: more
/// bodies than a zone with room for a few holds, each compiled at its
/// first entry, so that the zone is compacted, freeing bodies.
#[test]
fn a_compaction_is_traced() {
    let count: i64 = 300;
    let methods: String = (0..count)
        .map(|index| format!("  m{index} = (\n    ^{index}\n  )\n"))
        .collect();
    let sends: String = (0..count)
        .map(|index| format!("    sum:: sum + self m{index} + self m{index}.\n"))
        .collect();
    let source = formatdoc! {"
        class Test = Object new () (
        {methods}  public run = (
            | sum |
            sum:: 0.
        {sends}    ^sum
          )
        ) : ()
    "};
    let events = traced(
        &source,
        &[TraceCategory::CodeZone],
        TraceFilter::everything(),
        |interpreter| {
            // The room past the stubs, not the zone's size, is what the
            // test fixes, since the stubs' size is the architecture's: two
            // of the program's methods, 704 bytes each on x64 with debug
            // assertions, so that one can be freed while the other is kept.
            interpreter.set_jit_zone_bytes(1 << 20);
            let stubs = interpreter.table_sizes().zone_used_bytes;
            interpreter.set_jit_zone_bytes(stubs + 1_472);
            interpreter.set_stress(StressMode::CompileEarly, true);
        },
    );
    assert!(
        events.iter().any(|event| event.category == TraceCategory::CodeZone
            && event.body.is_none()
            && matches!(
                event.kind,
                TraceEventKind::Compacted {
                    freeing: CompactionFreeing::ToAQuarter | CompactionFreeing::EveryInactiveBody,
                    bodies_freed,
                } if bodies_freed > 0
            )),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| event.category == TraceCategory::CodeZone
                && event.body.is_some()
                && matches!(
                    event.kind,
                    TraceEventKind::Freed {
                        cause: FreeCause::Compaction,
                        ..
                    }
                )),
        "{events:?}"
    );
}

/// A retired copy's free is its `Retired` event alone: with both
/// categories on, no `Freed` event of optimized code stands beside it.
/// Nothing else frees a copy of `TRAPPING`'s, a collection neither.
#[test]
fn a_retired_copy_is_one_event() {
    let events = traced_spending(
        TRAPPING,
        &[TraceCategory::Deoptimize, TraceCategory::CodeZone],
        |interpreter| {
            trapping_stress_off(interpreter);
        },
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event.kind, TraceEventKind::Retired { .. })),
        "{events:?}"
    );
    assert!(
        !events.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Freed {
                tier: CodeTier::Optimized,
                ..
            }
        )),
        "{events:?}"
    );
}

/// `step:at:` sends `probe:` to a `Stranger`, which answers it by the setter
/// of its slot `doesNotUnderstand`, which machine code leaves to the
/// interpreter: its optimized code exits at every call, spends its exit
/// budget and is retired for its exits, as in `tests/jit.rs`'s
/// `a_copy_abandoned_past_its_last_version_stays_in_baseline_code`.
#[test]
fn an_exiting_copy_is_traced_retired_for_its_exits() {
    let source = indoc! {"
        class Test = Object new (
          | stranger = Stranger new. |
        ) (
          class Stranger = (
            | public doesNotUnderstand ::= nil. |
          ) ()

          step: target at: value = (
            target probe: value.
            ^1 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0 + 0
          )

          public run = (
            |
              sum ::= 0.
              index ::= 0.
            |
            [index < 40000] whileTrue: [
              sum:: sum + (self step: stranger at: index).
              index:: index + 1.
            ].
            ^sum
          )
        ) : ()
    "};
    let events = traced_spending(source, &[TraceCategory::Deoptimize], |interpreter| {
        hot_loop_stress_off(interpreter);
        interpreter.set_optimization_budget(100);
        interpreter.set_jit_revival_entries(64);
        // The stress mode `COMPACT_CODE` frees the copy and compiles it again,
        // its exits counted from none, and the stress modes `COLLECT_NURSERY`
        // and `COLLECT_HEAP` halve its exits at every collection they force:
        // under them the copy need not spend its budget; nor under the stress
        // mode `CLEAR_CACHES`, which holds the safepoint request and vacates
        // the caches at every poll, changing which copy runs when.
        #[cfg(debug_assertions)]
        {
            interpreter.set_stress(StressMode::CompactCode, false);
            interpreter.set_stress(StressMode::CollectNursery, false);
            interpreter.set_stress(StressMode::CollectHeap, false);
            interpreter.set_stress(StressMode::ClearCaches, false);
            interpreter.set_stress(StressMode::InterpretCallees, false);
        }
    });
    assert!(
        about(&events, "Test>>step:at:")
            .iter()
            .any(|event| matches!(
                event.kind,
                TraceEventKind::Retired {
                    reason: RetireReason::Exits,
                    ..
                }
            )),
        "{events:?}"
    );
}

/// A breakpoint set on a compiled body frees its machine code: `run`,
/// compiled in the first run, is patched between the runs, on a statement
/// no turn reaches, and its code is freed at the second run's first
/// safepoint.
#[test]
fn a_breakpoint_on_a_compiled_body_is_traced_freeing_it() {
    let mut remote: Option<DebugRemote> = None;
    let events = traced_made_by(
        HOT_LOOP,
        Factory::Plain,
        &[TraceCategory::CodeZone],
        TraceFilter::everything(),
        |interpreter| {
            hot_loop_stress_off(interpreter);
            interpreter.set_optimization_budget(i64::MAX);
        },
        |interpreter| {
            let attached = attach_unattended(interpreter);
            let offset = HOT_LOOP
                .find("^0].")
                .expect("the statement no turn reaches");
            attached.send(Command::SetBreakpoints {
                module: ModuleName::named("Test"),
                breakpoints: vec![LineBreakpoint::at_offset(
                    u32::try_from(offset).expect("a small source"),
                )],
            });
            remote = Some(attached);
            true
        },
    );
    drop(remote);
    assert!(
        about(&events, "Test>>run").iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Freed {
                key: None,
                tier: CodeTier::Baseline,
                cause: FreeCause::Breakpoint,
                ..
            }
        )),
        "{events:?}"
    );
}

/// `Counter>>step:`, compiled at its second entry, is replaced by an edit;
/// nothing runs its old body any more, and the full collection after the
/// edit frees its machine code.
#[test]
fn a_dead_body_is_traced_freed_by_a_full_collection() {
    let source = indoc! {"
        class Test usingPlatform: platform = Object new (
          |
            ClassMirror = platform mirrors ClassMirror.
            kernel = platform kernel.
          |
        ) (
          class Counter = Object new () (
            public step: value = (
              ^value + 1.
            )
          )

          public run = (
            |
              sum ::= 0.
              counter = Counter new.
            |
            sum:: sum + (counter step: 1).
            sum:: sum + (counter step: 2).
            sum:: sum + (counter step: 3).
            self edit.
            kernel garbageCollect.
            ^sum.
          )

          edit = (
            | builder |
            builder:: (ClassMirror reflecting: Counter) mixin declaration asBuilder.
            builder instanceSide methods addFromSource: 'public step: value = ( ^value + 2 )'.
            builder install.
          )
        )
    "};
    let events = traced_made_by(
        source,
        Factory::UsingPlatform,
        &[TraceCategory::CodeZone],
        TraceFilter::everything(),
        |interpreter| {
            interpreter.set_optimization_budget(i64::MAX);
            // `COMPACT_CODE`'s compactions free the old body before
            // the collection does.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
            #[cfg(not(debug_assertions))]
            let _ = interpreter;
        },
        |_| false,
    );
    assert!(
        events.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::Freed {
                cause: FreeCause::DeadBody,
                ..
            }
        )),
        "{events:?}"
    );
}

/// Setting the zone's size after a run replaces it, dropping every
/// body's machine code at once: one event, naming no body, counts them,
/// delivered before the setter returns, with no run after it.
#[test]
fn a_zone_replaced_is_traced() {
    let mut replaced = None;
    let events = traced_made_by(
        HOT,
        Factory::Plain,
        &[TraceCategory::CodeZone],
        TraceFilter::everything(),
        // `COMPACT_CODE`'s compactions free every body no activation runs, so
        // that none is left for the replacement.
        |interpreter| {
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
            #[cfg(not(debug_assertions))]
            let _ = interpreter;
        },
        |interpreter| {
            replaced = Some(interpreter.jit_statistics().compiled_bodies);
            interpreter.set_jit_zone_bytes(1 << 20);
            // Delivered before the hook returns, with no run after it.
            false
        },
    );
    assert!(
        replaced.is_some_and(|compiled| compiled > 0),
        "the run compiled"
    );
    assert!(
        events.iter().any(|event| event.body.is_none()
            && matches!(
                event.kind,
                TraceEventKind::ZoneReplaced { bodies_freed } if bodies_freed > 0
            )),
        "{events:?}"
    );
}

/// Six receivers of six classes sent `value` at one site, `send:`'s
/// only one.
const SIX_RECEIVERS: &str = indoc! {"
    class Test = Object new () (
      class First = Object new () (
        public value = (
          ^1.
        )
      )

      class Second = Object new () (
        public value = (
          ^2.
        )
      )

      class Third = Object new () (
        public value = (
          ^3.
        )
      )

      class Fourth = Object new () (
        public value = (
          ^4.
        )
      )

      class Fifth = Object new () (
        public value = (
          ^5.
        )
      )

      public run = (
        | sum ::= 0. |
        sum:: sum + (self send: [0]).
        sum:: sum + (self send: First new).
        sum:: sum + (self send: Second new).
        sum:: sum + (self send: Third new).
        sum:: sum + (self send: Fourth new).
        sum:: sum + (self send: Fifth new).
        ^sum.
      )

      send: object = (
        ^object value.
      )
    )
"};

/// The stress mode `CLEAR_CACHES` vacates every site at every safepoint, so
/// that a site starts afresh where these pin how it moves on.
fn clear_caches_off(interpreter: &mut Interpreter) {
    #[cfg(debug_assertions)]
    interpreter.set_stress(StressMode::ClearCaches, false);
    #[cfg(not(debug_assertions))]
    let _ = interpreter;
}

/// A site is traced through its states as its receivers' classes grow:
/// monomorphic at the first, polymorphic at the second, megamorphic at
/// the fifth, each transition naming the send's body, selector, site and
/// receiver, its class qualified as every class is.
#[test]
fn a_site_is_traced_through_its_states() {
    let events = traced(
        SIX_RECEIVERS,
        &[TraceCategory::Caches],
        TraceFilter::everything(),
        clear_caches_off,
    );
    let transitions: Vec<(SiteState, SiteState, String, String, u32)> =
        about(&events, "Test>>send:")
            .into_iter()
            .filter_map(|event| match &event.kind {
                TraceEventKind::CacheTransition {
                    before,
                    after,
                    selector,
                    site,
                    receiver,
                } => {
                    assert_eq!(event.category, TraceCategory::Caches);
                    Some((*before, *after, selector.clone(), receiver.clone(), *site))
                }
                _ => None,
            })
            .collect();
    let expected = [
        (
            SiteState::Vacant,
            SiteState::Monomorphic,
            "newspeak.core.Kernel/Closure",
        ),
        (SiteState::Monomorphic, SiteState::Polymorphic, "Test/First"),
        (
            SiteState::Polymorphic,
            SiteState::Megamorphic,
            "Test/Fourth",
        ),
    ];
    let mut remaining = transitions.iter();
    for (before, after, receiver) in expected {
        assert!(
            remaining.any(|transition| transition.0 == before
                && transition.1 == after
                && transition.2 == "value"
                && transition.3 == receiver
                && transition.4 == 0),
            "no {}->{} for {receiver} in order: {transitions:?}",
            before.name(),
            after.name()
        );
    }
    // A megamorphic site stays so: the sixth receiver records nothing.
    let at_the_site = |state: SiteState, position: fn(&(SiteState, SiteState)) -> SiteState| {
        transitions
            .iter()
            .filter(|transition| {
                transition.4 == 0 && position(&(transition.0, transition.1)) == state
            })
            .count()
    };
    assert_eq!(
        at_the_site(SiteState::Megamorphic, |states| states.1),
        1,
        "{transitions:?}"
    );
    assert_eq!(
        at_the_site(SiteState::Megamorphic, |states| states.0),
        0,
        "{transitions:?}"
    );
}

/// A site that misses only once its body runs machine code moves on in
/// the miss leaf, which records the transition and leaves it queued; it
/// is delivered at the next safepoint or the host's return, after the
/// body's compile.
#[test]
fn a_transition_the_miss_leaf_makes_is_traced() {
    let source = indoc! {"
        class Test = Object new () (
          class First = Object new () (
            public value = (
              ^1.
            )
          )

          class Second = Object new () (
            public value = (
              ^2.
            )
          )

          public run = (
            |
              sum ::= 0.
              first = First new.
            |
            1 to: 2000 do: [:index | sum:: sum + (self send: first)].
            ^sum + (self send: Second new).
          )

          send: object = (
            ^object value.
          )
        )
    "};
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Box::new(Collector(Rc::clone(&events)));
    let interpreter = run_source(source, |interpreter| {
        interpreter.set_stress(StressMode::CompileEarly, false);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_optimization_budget(i64::MAX);
        clear_caches_off(interpreter);
        interpreter.set_trace(
            tracing(
                TraceCategories::default()
                    .with(TraceCategory::Compile)
                    .with(TraceCategory::Caches),
                TraceFilter::everything(),
            ),
            sink,
        );
    });
    assert!(
        interpreter.jit_statistics().miss_leaf_calls > 0,
        "machine code's sends missed"
    );
    let events = events.take();
    let send = about(&events, "Test>>send:");
    let compiled = send
        .iter()
        .position(|event| matches!(event.kind, TraceEventKind::Compiled { .. }));
    let polymorphic = send.iter().position(|event| {
        matches!(
            &event.kind,
            TraceEventKind::CacheTransition {
                before: SiteState::Monomorphic,
                after: SiteState::Polymorphic,
                receiver,
                ..
            } if receiver == "Test/Second"
        )
    });
    assert!(
        matches!((compiled, polymorphic), (Some(compiled), Some(polymorphic)) if compiled < polymorphic),
        "the site moved on after its body's compile: {send:?}"
    );
}

/// Polymorphic sends record nothing once their site settled, and what
/// was recorded is delivered when the run returns: the queue is empty.
#[test]
fn the_queue_is_empty_after_a_run() {
    let source = indoc! {"
        class Test = Object new () (
          class Other = Object new () (
            public value = (
              ^2.
            )
          )

          public run = (
            |
              sum ::= 0.
              block = [1].
              other = Other new.
            |
            1 to: 50000 do: [:index |
              sum:: sum + (self send: block) + (self send: other).
            ].
            ^sum.
          )

          send: object = (
            ^object value.
          )
        )
    "};
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = Box::new(Collector(Rc::clone(&events)));
    let mut interpreter = run_source(source, |interpreter| {
        interpreter.set_stress(StressMode::CompileEarly, false);
        interpreter.set_stress(StressMode::OptimizeEarly, false);
        interpreter.set_optimization_budget(i64::MAX);
        clear_caches_off(interpreter);
        interpreter.set_trace(
            tracing(
                TraceCategories::default().with(TraceCategory::Caches),
                TraceFilter::everything(),
            ),
            sink,
        );
    });
    assert!(
        events.borrow().iter().any(|event| matches!(
            event.kind,
            TraceEventKind::CacheTransition {
                after: SiteState::Polymorphic,
                ..
            }
        )),
        "{:?}",
        events.borrow()
    );
    assert_eq!(interpreter.trace_queue_length(), 0);
}

/// `tests/jit.rs`'s program of the same name: `Cell`, applied once over
/// `Narrow` and once over `Wide`, its lazy getter `step` customized per
/// receiver application under the stress mode `OPTIMIZE_EARLY`, but for the
/// loop that sends it, which is a method of `Cell` here; and `collect`,
/// the program's own full collection, which a build without debug
/// assertions has no host's for.
const ONE_MIXIN_OVER_TWO_BASES: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
      |
    ) (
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
          lazy public step = 2.

          public steps = (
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

      public collect = (
        kernel garbageCollect.
      )
    ) : ()
"};

/// A full collection that reclaims `Cell` over `Narrow`'s application
/// frees the copies keyed on its dispatch id, and the invalidation names
/// the key's class as it was before the id was freed -- never `#<id>`,
/// which the flush after the collection would find for an id no
/// application holds. The loop that heats `Cell`'s methods is one of them, so
/// that every copy that relied on `Cell`'s application is keyed on it: a copy
/// keyed on a class that lives would keep the application, and its id, for as
/// long as the copy stands, and how long that is the stress modes decide.
#[test]
fn a_reclaimed_id_s_invalidation_names_its_class() {
    let module = ns_syntax::parse(ONE_MIXIN_OVER_TWO_BASES).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        ONE_MIXIN_OVER_TWO_BASES.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .expect("resolve");
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut interpreter = Interpreter::bootstrap();
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, true);
    interpreter.set_stress(StressMode::OptimizeEarly, true);
    // Each would free the copies, or reclaim the id, before the
    // collection this test makes; a build without debug assertions has
    // none of them.
    #[cfg(debug_assertions)]
    {
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
        interpreter.set_stress(StressMode::CompactCode, false);
        interpreter.set_stress(StressMode::CollectHeap, false);
        interpreter.set_stress(StressMode::SuspendFrames, false);
    }
    interpreter.set_trace(
        tracing(
            TraceCategories::default().with(TraceCategory::Deoptimize),
            TraceFilter::everything(),
        ),
        Box::new(Collector(Rc::clone(&events))),
    );
    let class = interpreter.load_module(&resolved);
    let platform = interpreter.platform();
    let subject = expect_ok(
        interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
        "usingPlatform:",
    );
    expect_ok(
        interpreter.send(&subject, Symbol::intern("bases"), &[]),
        "bases",
    );
    for _ in 0..3 {
        let cell = expect_ok(
            interpreter.send(&subject, Symbol::intern("narrow"), &[]),
            "narrow",
        );
        expect_ok(
            interpreter.send(&cell, Symbol::intern("steps"), &[]),
            "steps",
        );
    }
    // Served at the safepoint of `collect`'s return.
    expect_ok(
        interpreter.send(&subject, Symbol::intern("collect"), &[]),
        "collect",
    );
    // A run's return delivers what the collection recorded.
    expect_ok(
        interpreter.send(&subject, Symbol::intern("bases"), &[]),
        "bases",
    );
    let events = events.take();
    let reclaimed: Vec<&TraceEvent> = events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                TraceEventKind::Invalidated {
                    cause: InvalidationCause::ReclaimedId,
                    ..
                }
            )
        })
        .collect();
    assert!(
        reclaimed.iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::Invalidated { key: Some(key), .. } if key == "Subject/Box.Cell"
        )),
        "{events:?}"
    );
    for event in reclaimed {
        let TraceEventKind::Invalidated { key, entered, .. } = &event.kind else {
            unreachable!("filtered to invalidations");
        };
        for name in key.iter().chain(entered) {
            assert!(!name.starts_with('#'), "{events:?}");
        }
    }
}

/// The JIT switched off after `ABANDONING`'s `step:` was abandoned refuses
/// it for good, which its abandonment's revival would have compiled
/// again: traced as such. The switch, and the host's own request after
/// it, vacate every cache, each traced once, about no body.
#[test]
fn switching_the_jit_off_is_traced_refusing_the_abandoned_and_vacating_the_caches() {
    let events = traced_made_by(
        ABANDONING,
        Factory::Plain,
        &[TraceCategory::Compile, TraceCategory::Caches],
        TraceFilter::everything(),
        |interpreter| {
            abandoning_stress_off(interpreter);
            // No revival by entries before the switch.
            interpreter.set_jit_revival_entries(u32::MAX);
        },
        |interpreter| {
            // Each delivers its events before it returns, with no run
            // after them.
            interpreter.set_jit_enabled(false);
            interpreter.invalidate_caches();
            false
        },
    );
    let step = about(&events, "Test>>step:");
    assert!(
        step.iter()
            .any(|event| matches!(event.kind, TraceEventKind::Abandoned { .. })),
        "{events:?}"
    );
    assert!(
        step.iter()
            .any(|event| event.category == TraceCategory::Compile
                && matches!(
                    event.kind,
                    TraceEventKind::AbandonedRefused {
                        reason: CompileRefusal::JitOff
                    }
                )),
        "{events:?}"
    );
    for cause in [VacateCause::JitSwitched, VacateCause::Host] {
        assert_eq!(
            events
                .iter()
                .filter(|event| event.category == TraceCategory::Caches
                    && event.body.is_none()
                    && event.kind == TraceEventKind::CachesVacated { cause })
                .count(),
            1,
            "{}: {events:?}",
            cause.name()
        );
    }
}

/// A recursion through more bodies than a small zone holds, as in
/// `tests/jit.rs`'s `a_zone_full_of_active_code_does_not_compact_at_every_safepoint`,
/// fills the zone with active code: a body that comes due while the zone
/// stays exhausted is held rather than tried, traced once until it is
/// compiled -- not at every entry the exhausted zone holds it at.
#[test]
fn a_compile_the_exhausted_zone_holds_is_traced_once() {
    let count = 300;
    let methods: String = (0..count)
        .map(|index| {
            let next = if index + 1 == count {
                "0".to_string()
            } else {
                format!("(self m{}) + 1", index + 1)
            };
            formatdoc! {"
                  m{index} = (
                    ^{next}
                  )
            "}
        })
        .collect();
    let source = formatdoc! {"
        class Test = Object new () (
        {methods}  public run = (
            ^(self m0) + (self m0) + (self m0)
          )
        ) : ()
    "};
    let events = traced(
        &source,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |interpreter| {
            interpreter.set_jit_zone_bytes(1 << 20);
            let stubs = interpreter.table_sizes().zone_used_bytes;
            interpreter.set_jit_zone_bytes(stubs + 4_544);
            interpreter.set_stress(StressMode::CompileEarly, true);
            // `COMPACT_CODE`'s compactions make room at every safepoint, so
            // that nothing need be held.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
        },
    );
    assert!(
        events.iter().any(|event| matches!(
            event.kind,
            TraceEventKind::CompileHeld {
                reason: HoldReason::ZoneFull,
                ..
            }
        )),
        "{events:?}"
    );
    // Between two holds of one body, a compile of it.
    let mut held_since_compiled: HashSet<&str> = HashSet::new();
    for event in &events {
        let Some(body) = event.body.as_ref().map(|body| body.name.as_str()) else {
            continue;
        };
        match event.kind {
            TraceEventKind::CompileHeld { .. } => {
                assert!(
                    held_since_compiled.insert(body),
                    "{body} held twice without a compile between: {events:?}"
                );
            }
            TraceEventKind::Compiled { .. } => {
                held_since_compiled.remove(body);
            }
            _ => {}
        }
    }
}

/// A breakpoint set on a body with an optimized copy frees the copy with
/// its baseline code: the freed copy's line names its key, as the
/// optimizing tier's lines do.
#[test]
fn a_freed_copy_is_traced_with_its_key() {
    let remote: RefCell<Option<DebugRemote>> = RefCell::new(None);
    let events = traced_made_by(
        HOT_LOOP,
        Factory::Plain,
        &[TraceCategory::CodeZone, TraceCategory::Optimize],
        TraceFilter::everything(),
        |interpreter| {
            hot_loop_stress_off(interpreter);
            // `COMPACT_CODE`'s compactions free the copy before the breakpoint
            // does.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
            // Before the run: attaching frees every copy there is.
            remote.replace(Some(attach_unattended(interpreter)));
        },
        |_| {
            let offset = HOT_LOOP
                .find("^0].")
                .expect("the statement no turn reaches");
            let remote = remote.borrow();
            let attached = remote.as_ref().expect("attached before the run");
            attached.send(Command::SetBreakpoints {
                module: ModuleName::named("Test"),
                breakpoints: vec![LineBreakpoint::at_offset(
                    u32::try_from(offset).expect("a small source"),
                )],
            });
            true
        },
    );
    drop(remote);
    let run = about(&events, "Test>>run");
    assert!(
        run.iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::Optimized { key: Some(key), .. } if key == "Test"
        )),
        "{events:?}"
    );
    assert!(
        run.iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::Freed {
                key: Some(key),
                entered: None,
                tier: CodeTier::Optimized,
                cause: FreeCause::Breakpoint,
            } if key == "Test"
        )),
        "{events:?}"
    );
}

/// Attaching a debugger frees every optimized copy, whose frames would
/// not keep what a debugger shows, and says so.
// spec: runtime.memory.variable-lifetime
#[test]
fn a_copy_a_debugger_s_attachment_frees_is_traced_with_the_cause() {
    let mut remote: Option<DebugRemote> = None;
    let events = traced_made_by(
        HOT_LOOP,
        Factory::Plain,
        &[TraceCategory::Deoptimize],
        TraceFilter::everything(),
        |interpreter| {
            hot_loop_stress_off(interpreter);
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
        },
        |interpreter| {
            remote = Some(attach_unattended(interpreter));
            false
        },
    );
    drop(remote);
    assert!(
        about(&events, "Test>>run").iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::Invalidated {
                key: Some(key),
                cause: InvalidationCause::Debugger,
                ..
            } if key == "Test"
        )),
        "{events:?}"
    );
}

/// `maker:` makes four closures, each its frame's, once it is told to:
/// its twin, which reifies the frame at every one, is larger than its
/// lean body. Its first two entries, which compile it, make none, so
/// that nothing but `maker:` is compiled before its twin is needed.
const MAKING_CLOSURES: &str = indoc! {"
    class Test = Object new () (
      call: block = (
        ^block value
      )

      maker: making = (
        | sum ::= 0. |
        making ifFalse: [^0].
        sum:: sum + (self call: [1]).
        sum:: sum + (self call: [2]).
        sum:: sum + (self call: [3]).
        sum:: sum + (self call: [4]).
        ^sum.
      )

      public run = (
        ^(self maker: false) + (self maker: false) + (self maker: true) + (self maker: true)
      )
    )
"};

/// The bytes `body`, of `source`, and its twin take, measured in a zone
/// with room for both: the architecture's, and the build's.
fn body_and_twin_bytes(source: &str, body: &str) -> (usize, usize) {
    let events = traced(
        source,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |_| {},
    );
    let compiled = about(&events, body);
    let lean = compiled.iter().find_map(|event| match event.kind {
        TraceEventKind::Compiled { bytes, .. } => Some(bytes),
        _ => None,
    });
    let twin = compiled.iter().find_map(|event| match event.kind {
        TraceEventKind::CompiledTwin { bytes } => Some(bytes),
        _ => None,
    });
    let (Some(lean), Some(twin)) = (lean, twin) else {
        panic!("`{body}` and its twin are compiled: {events:?}");
    };
    (lean, twin)
}

/// A zone with room for `maker:`'s lean body but not for its twin even
/// empty: the compiler refuses the twin for good, and with it the body,
/// whose machine code is freed -- every frame that makes a closure would
/// exit -- traced as such in both categories.
#[test]
fn a_body_whose_twin_no_zone_holds_is_traced_refused_for_its_twin() {
    let (lean, twin) = body_and_twin_bytes(MAKING_CLOSURES, "Test>>maker:");
    assert!(twin > lean, "the twin reifies the frame inline");
    let events = traced(
        MAKING_CLOSURES,
        &[TraceCategory::Compile, TraceCategory::CodeZone],
        TraceFilter::everything(),
        |interpreter| {
            // A compaction of the stress mode `COMPACT_CODE` frees `maker:`'s
            // code between two of its entries, while no frame runs it, and
            // `call:` is compiled into its room: `maker:` is refused for want
            // of room at its next entry, and none of its code is left to be
            // refused for its twin.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::CompactCode, false);
            interpreter.set_jit_zone_bytes(1 << 20);
            let stubs = interpreter.table_sizes().zone_used_bytes;
            interpreter.set_jit_zone_bytes(stubs + (lean + twin) / 2);
        },
    );
    let maker = about(&events, "Test>>maker:");
    assert!(
        maker
            .iter()
            .any(|event| event.category == TraceCategory::Compile
                && event.kind == TraceEventKind::RefusedForItsTwin),
        "{events:?}"
    );
    assert!(
        maker
            .iter()
            .any(|event| event.category == TraceCategory::CodeZone
                && matches!(
                    event.kind,
                    TraceEventKind::Freed {
                        tier: CodeTier::Baseline,
                        cause: FreeCause::RefusedForItsTwin,
                        ..
                    }
                )),
        "{events:?}"
    );
    assert!(
        !maker
            .iter()
            .any(|event| matches!(event.kind, TraceEventKind::CompiledTwin { .. })),
        "{events:?}"
    );
}

/// `maker:` compiled first, and running while a recursion through more
/// bodies than the zone holds fills it with active code, as in
/// `a_compile_the_exhausted_zone_holds_is_traced_once`; at the
/// recursion's end `maker:` runs again, makes a closure, which needs its
/// twin, and loops.
fn exhausting_maker(count: usize) -> String {
    let methods: String = (0..count)
        .map(|index| {
            let next = if index + 1 == count {
                "self maker: true".to_string()
            } else {
                format!("(self m{}) + 1", index + 1)
            };
            formatdoc! {"
                  m{index} = (
                    ^{next}
                  )
            "}
        })
        .collect();
    formatdoc! {"
        class Test = Object new () (
        {methods}  call: block = (
            ^block value
          )

          maker: deep = (
            |
              sum ::= 0.
              index ::= 0.
            |
            deep ifFalse: [^self m0].
            sum:: self call: [1].
            [index < 1000] whileTrue: [
              sum:: sum + index.
              index:: index + 1.
            ].
            ^sum
          )

          public run = (
            ^self maker: false
          )
        ) : ()
    "}
}

/// The exhausted zone holds `maker:`'s twin at its closure, traced once,
/// and its frame, which the interpreter reified for the closure and runs
/// on interpreted, cannot switch into the lean body at its loop's head:
/// a reified frame enters the twin only, which the zone still holds.
#[test]
fn a_twin_the_exhausted_zone_holds_is_traced_held_and_refusing_osr() {
    let source = exhausting_maker(300);
    let (lean, twin) = body_and_twin_bytes(&source, "Test>>maker:");
    let events = traced(
        &source,
        &[TraceCategory::Compile, TraceCategory::Osr],
        TraceFilter::everything(),
        |interpreter| {
            interpreter.set_jit_zone_bytes(1 << 20);
            let stubs = interpreter.table_sizes().zone_used_bytes;
            // Room for `maker:`'s lean body, then for the bodies of the
            // recursion that leave none for the twin, which an empty
            // zone would hold.
            interpreter.set_jit_zone_bytes(stubs + lean + twin);
            interpreter.set_stress(StressMode::CompileEarly, true);
            // `COMPACT_CODE`'s compactions make room at every safepoint, so
            // that nothing need be held, and the stress mode `SUSPEND_FRAMES`
            // serves a safepoint at the loop's backward jumps, rebuilding the
            // stack, after which the jump tries no switch.
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::CompactCode, false);
                interpreter.set_stress(StressMode::SuspendFrames, false);
            }
        },
    );
    let maker = about(&events, "Test>>maker:");
    assert_eq!(
        maker
            .iter()
            .filter(|event| event.category == TraceCategory::Compile
                && event.kind
                    == TraceEventKind::TwinHeld {
                        reason: HoldReason::ZoneFull
                    })
            .count(),
        1,
        "{events:?}"
    );
    assert!(
        maker
            .iter()
            .any(|event| event.category == TraceCategory::Osr
                && matches!(
                    event.kind,
                    TraceEventKind::OsrRefused {
                        reason: OsrRefusal::TwinHeld,
                        ..
                    }
                )),
        "{events:?}"
    );
}

/// `count`'s one backward jump spends its budget, a frame of `Cell` over
/// `Narrow`'s application at a time: the run-out at that jump leaves the
/// frame to the interpreter at the loop's head, whence it returns with
/// no safepoint between, so that the run ends with the request for
/// that key's copy pending.
#[cfg(debug_assertions)]
const ONE_BACK_JUMP_A_RUN: &str = indoc! {"
    class Subject = Object new () (
      class Narrow = Object new () ()

      class Box on: base = Object new (
        |
          base = base.
        |
      ) (
        public class Cell = base new () (
          public count = (
            | index ::= 0. |
            [index < 1] whileTrue: [
              index:: index + 1.
            ].
            ^index.
          )
        )
      )

      public narrow = (
        ^(Box on: Narrow) Cell new.
      )
    ) : ()
"};

/// A collection between runs that reclaims `Cell` over `Narrow`'s
/// application drops the request a run left pending for that key's
/// copy, which the next safepoint would have compiled for the dead id:
/// traced as dropped, naming the key's class as it was. Only a host's
/// collection between runs falls in that window -- a program's runs at
/// a safepoint, after the requests are compiled -- and it exists in a
/// build with debug assertions only.
#[cfg(debug_assertions)]
#[test]
fn a_request_a_reclaimed_id_drops_is_traced_dropped() {
    let module = ns_syntax::parse(ONE_BACK_JUMP_A_RUN).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        ONE_BACK_JUMP_A_RUN.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .expect("resolve");
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut interpreter = Interpreter::bootstrap();
    interpreter.set_jit_enabled(true);
    interpreter.set_stress(StressMode::CompileEarly, false);
    // `OPTIMIZE_EARLY`'s leaf requests at a spend in machine code, whose poll
    // takes the safepoint at once.
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    interpreter.set_optimization_budget(1);
    // Each serves a safepoint, or frees the code or the key, before the
    // collection this test makes.
    interpreter.set_stress(StressMode::PatchStatements, false);
    interpreter.set_stress(StressMode::StepDebugger, false);
    interpreter.set_stress(StressMode::CompactCode, false);
    interpreter.set_stress(StressMode::CollectHeap, false);
    interpreter.set_stress(StressMode::SuspendFrames, false);
    interpreter.set_trace(
        tracing(
            TraceCategories::default().with(TraceCategory::Optimize),
            TraceFilter::everything(),
        ),
        Box::new(Collector(Rc::clone(&events))),
    );
    let class = interpreter.load_module(&resolved);
    let subject = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let cell = expect_ok(
        interpreter.send(&subject, Symbol::intern("narrow"), &[]),
        "narrow",
    );
    let requested = |events: &[TraceEvent]| {
        events.iter().any(|event| {
            event.body.as_ref().map(|body| body.name.as_str()) == Some("Subject/Box.Cell>>count")
                && matches!(event.kind, TraceEventKind::OptimizationRequested { .. })
        })
    };
    let mut runs = 0;
    while !requested(&events.borrow()) {
        assert!(runs < 100, "`count` is requested: {:?}", events.borrow());
        expect_ok(
            interpreter.send(&cell, Symbol::intern("count"), &[]),
            "count",
        );
        runs += 1;
    }
    drop(cell);
    interpreter.collect_now();
    // A run delivers what the collection recorded.
    expect_ok(
        interpreter.send(&subject, Symbol::intern("narrow"), &[]),
        "narrow",
    );
    let events = events.take();
    assert!(
        events.iter().any(|event| matches!(
            &event.kind,
            TraceEventKind::OptimizationDropped {
                key: Some(key),
                cause: InvalidationCause::ReclaimedId,
                ..
            } if key == "Subject/Box.Cell"
        )),
        "{events:?}"
    );
}

/// What a describing sink received, in order.
enum Received {
    Body(BodyDescription),
    Event(TraceEvent),
}

/// A sink that keeps every description and event it receives, in order.
struct Describing(Rc<RefCell<Vec<Received>>>);

impl TraceSink for Describing {
    fn event(&mut self, event: &TraceEvent) {
        self.0.borrow_mut().push(Received::Event(event.clone()));
    }

    fn body(&mut self, description: &BodyDescription) {
        self.0
            .borrow_mut()
            .push(Received::Body(description.clone()));
    }
}

/// What `source`'s `run` delivers to a describing sink, the events of
/// `categories`, the bodies described when `describe_bodies` says so, the
/// stress modes `COMPILE_EARLY` and `OPTIMIZE_EARLY` off as `traced` has them.
fn received(source: &str, categories: &[TraceCategory], describe_bodies: bool) -> Vec<Received> {
    received_made_by(source, Factory::Plain, categories, describe_bodies)
}

/// `received`, the instance made by `factory`.
fn received_made_by(
    source: &str,
    factory: Factory,
    categories: &[TraceCategory],
    describe_bodies: bool,
) -> Vec<Received> {
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = Box::new(Describing(Rc::clone(&received)));
    let categories = categories
        .iter()
        .fold(TraceCategories::default(), |set, category| {
            set.with(*category)
        });
    run_source_made_by(
        source,
        factory,
        |interpreter| {
            interpreter.set_stress(StressMode::CompileEarly, false);
            interpreter.set_stress(StressMode::OptimizeEarly, false);
            interpreter.set_optimization_budget(i64::MAX);
            interpreter.set_trace(
                TraceSettings {
                    describe_bodies,
                    ..tracing(categories, TraceFilter::everything())
                },
                sink,
            );
        },
        |_| false,
    );
    received.take()
}

/// The events of `received`, in order.
fn events_of(received: &[Received]) -> Vec<&TraceEvent> {
    received
        .iter()
        .filter_map(|item| match item {
            Received::Event(event) => Some(event),
            Received::Body(_) => None,
        })
        .collect()
}

/// `span`, which the test's body places: every statement and send of a
/// body whose source holds them has a place.
fn with_place(span: Option<ns_syntax::Span>) -> ns_syntax::Span {
    span.expect("the span has a place")
}

/// The description of the body named `name` in `received`.
fn description_of<'received>(
    received: &'received [Received],
    name: &str,
) -> &'received BodyDescription {
    received
        .iter()
        .find_map(|item| match item {
            Received::Body(description) if description.body.name == name => Some(description),
            _ => None,
        })
        .unwrap_or_else(|| panic!("`{name}` is described"))
}

/// A method with two blocks, each sent often enough to be compiled.
const TWO_BLOCKS: &str = indoc! {"
    class Demo = Object new () (
      public run = (
        | sum ::= 0. count ::= 0. |
        self each: [:each | sum:: sum + each].
        self each: [:each | count:: count + 1].
        ^sum + count.
      )

      each: block = (
        1 to: 1000 do: [:index | block value: index].
      )
    )
"};

/// Every body the trace names carries one number, which no other body
/// carries, and the first number is 1.
#[test]
fn bodies_are_numbered_once_per_run() {
    let events = traced(
        HOT,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |_| {},
    );
    let bodies: Vec<&BodyName> = events
        .iter()
        .filter_map(|event| event.body.as_ref())
        .collect();
    assert!(!bodies.is_empty(), "{events:?}");
    let mut by_name = std::collections::HashMap::new();
    let mut by_number = std::collections::HashMap::new();
    for body in &bodies {
        assert_eq!(
            *by_name.entry(body.name.as_str()).or_insert(body.number),
            body.number,
            "one name, one number: {events:?}"
        );
        assert_eq!(
            *by_number.entry(body.number).or_insert(body.name.as_str()),
            body.name,
            "one number, one name: {events:?}"
        );
    }
    assert_eq!(by_number.keys().min(), Some(&1), "{events:?}");
}

/// Two blocks of one method share a name, `[] in Demo>>run`, and each
/// has a number of its own.
#[test]
fn blocks_of_one_method_get_numbers_of_their_own() {
    let events = traced(
        TWO_BLOCKS,
        &[TraceCategory::Compile],
        TraceFilter::everything(),
        |_| {},
    );
    let numbers: HashSet<u32> = about(&events, "[] in Demo>>run")
        .into_iter()
        .filter(|event| matches!(event.kind, TraceEventKind::Compiled { .. }))
        .filter_map(|event| event.body.as_ref().map(|body| body.number))
        .collect();
    assert_eq!(numbers.len(), 2, "{events:?}");
}

/// A body is described before the first event that names it, and once.
#[test]
fn a_description_precedes_the_first_mention() {
    let received = received(
        TWO_BLOCKS,
        &[TraceCategory::Compile, TraceCategory::Osr],
        true,
    );
    let mut described = HashSet::new();
    let mut named = 0;
    for item in &received {
        match item {
            Received::Body(description) => {
                assert!(
                    described.insert(description.body.number),
                    "{} described twice",
                    description.body.number
                );
            }
            Received::Event(event) => {
                if let Some(body) = &event.body {
                    named += 1;
                    assert!(
                        described.contains(&body.number),
                        "{event:?} before its body's description"
                    );
                }
            }
        }
    }
    assert!(named > 0, "an event names a body");
}

/// A block's description names its family's root, which the cache
/// transitions of the block's sites name, and which is described before
/// it; a root's names none.
#[test]
fn a_block_is_described_with_its_family() {
    let received = received(
        TWO_BLOCKS,
        &[TraceCategory::Compile, TraceCategory::Caches],
        true,
    );
    let run = description_of(&received, "Demo>>run");
    assert_eq!(run.family, None);
    let blocks: Vec<&BodyDescription> = received
        .iter()
        .filter_map(|item| match item {
            Received::Body(description) if description.body.name == "[] in Demo>>run" => {
                Some(description)
            }
            _ => None,
        })
        .collect();
    assert_eq!(blocks.len(), 2, "both blocks described");
    for block in &blocks {
        assert_eq!(block.family.as_ref(), Some(&run.body), "{block:?}");
    }
    let position = |number: u32| {
        received.iter().position(
            |item| matches!(item, Received::Body(description) if description.body.number == number),
        )
    };
    assert!(position(run.body.number) < position(blocks[0].body.number));
}

/// A program's body is described with its module, its source, its
/// checksum, its statements and its sends, every span in bytes of the
/// module's text.
#[test]
fn a_description_carries_ranges_and_sends() {
    // `run`, entered once, is named by its sites' transitions.
    let received = received(
        TWO_BLOCKS,
        &[TraceCategory::Compile, TraceCategory::Caches],
        true,
    );
    let run = description_of(&received, "Demo>>run");
    assert_eq!(run.module.id, "Demo");
    assert_eq!(run.module.version, None);
    assert_eq!(run.shipped_path, None);
    let text = TWO_BLOCKS;
    let slice = |span: ns_syntax::Span| &text[span.start as usize..span.end as usize];
    let source = slice(run.source);
    assert!(
        source.contains("run = (") && source.ends_with(')'),
        "{source}"
    );
    assert_eq!(run.checksum, source_checksum(source.as_bytes()));
    assert!(!run.statements.is_empty(), "the statements described");
    let selectors = |description: &BodyDescription| -> Vec<Vec<&str>> {
        description
            .sends
            .iter()
            .map(|send| {
                send.selector
                    .iter()
                    .map(|span| slice(with_place(*span)))
                    .collect()
            })
            .collect()
    };
    assert!(
        run.sends.iter().any(
            |send| slice(with_place(send.call)).starts_with("self each:") && send.site.is_some()
        ),
        "the sends described: {:?}",
        selectors(run)
    );
    let each = description_of(&received, "Demo>>each:");
    assert!(
        selectors(each).contains(&vec!["to:", "do:"]),
        "the loop's send described: {:?}",
        selectors(each)
    );
    // Each send names its selector as the compiled instruction does,
    // whatever its tokens' places.
    let names = |description: &BodyDescription| -> Vec<Option<String>> {
        description
            .sends
            .iter()
            .map(|send| send.name.clone())
            .collect()
    };
    let each_call = run
        .sends
        .iter()
        .find(|send| slice(with_place(send.call)).starts_with("self each:"))
        .expect("the send of each:");
    assert_eq!(each_call.name.as_deref(), Some("each:"), "{:?}", names(run));
    let loop_send = each
        .sends
        .iter()
        .find(|send| {
            send.selector
                .iter()
                .map(|span| slice(with_place(*span)))
                .eq(["to:", "do:"])
        })
        .expect("the loop's send");
    assert_eq!(
        loop_send.name.as_deref(),
        Some("to:do:"),
        "{:?}",
        names(each)
    );
}

/// A method an edit replaces, and a closure its old version made that
/// runs on after the install, its sends filling caches before and after.
const AN_EDITED_MAKER: &str = indoc! {"
    class Demo usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class Subject = Object new () (
        public maker = (
          ^[:index | index max: 1].
        )
      )

      public run = (
        |
          subject = Subject new.
          closure = subject maker.
          builder = (ClassMirror reflecting: Subject) mixin declaration asBuilder.
          sum ::= 0.
        |
        builder instanceSide methods
            addFromSource: 'public helper = ( ^0 )';
            addFromSource: 'public maker = (
          ^[:index | index max: 2] )'.
        builder install.
        1 to: 1000 do: [:index |
          sum:: sum + (closure value: index) + (subject maker value: index)].
        ^sum + (self later: 1000).
      )

      later: count = (
        | total ::= 0. |
        1 to: count do: [:index | total:: total + (index max: 3)].
        ^total.
      )
    ) : ()
"};

/// The descriptions of the bodies named `name` in `received`, in order.
fn descriptions_of<'received>(
    received: &'received [Received],
    name: &str,
) -> Vec<&'received BodyDescription> {
    received
        .iter()
        .filter_map(|item| match item {
            Received::Body(description) if description.body.name == name => Some(description),
            _ => None,
        })
        .collect()
}

/// `span`, a span of `description`'s own text, in the module's current
/// text the description hands, where it holds the body's source.
fn in_current(description: &BodyDescription, span: ns_syntax::Span) -> &str {
    let current = description
        .current
        .as_ref()
        .expect("the current text handed");
    let start = span.start - description.source.start + current.source.start;
    let end = span.end - description.source.start + current.source.start;
    &current.text[start as usize..end as usize]
}

/// A body is described in the text it was compiled from, whatever edit
/// was installed before its description, with its statements and sends:
/// the body an edit compiled in the module's text as the edit left it,
/// which the description hands; a body the edit superseded, which that
/// text no longer holds, in the program's text, by its own spans,
/// compiled again from its own source; and a body below the edit, which
/// it moved, in the program's text too, the current text handed with
/// where it holds the body now.
#[test]
fn an_edited_module_describes_each_body_in_its_own_text() {
    let received = received_made_by(
        AN_EDITED_MAKER,
        Factory::UsingPlatform,
        &[TraceCategory::Compile, TraceCategory::Caches],
        true,
    );
    let makers = descriptions_of(&received, "Demo/Subject>>maker");
    let placed = makers
        .iter()
        .find(|maker| maker.current.is_some())
        .expect("the edit's maker described");
    let current = placed.current.as_ref().unwrap();
    assert_eq!(
        current.source, placed.source,
        "the edit's own text is current"
    );
    let source = in_current(placed, placed.source);
    assert!(source.contains("index max: 2"), "{source}");
    assert_eq!(placed.checksum, source_checksum(source.as_bytes()));
    assert!(current.text.contains("public helper = ( ^0 )"));
    assert!(!placed.statements.is_empty(), "the statements described");
    let slice = |span: ns_syntax::Span| &AN_EDITED_MAKER[span.start as usize..span.end as usize];
    let superseded = makers
        .iter()
        .find(|maker| maker.current.is_none())
        .expect("the superseded maker described");
    let own = slice(superseded.source);
    assert!(own.contains("index max: 1"), "{own}");
    assert_eq!(superseded.checksum, source_checksum(own.as_bytes()));
    assert!(
        superseded
            .statements
            .iter()
            .any(|statement| slice(with_place(statement.span))
                .starts_with("^[:index | index max: 1]")),
        "compiled again from its own source: {superseded:?}"
    );
    // First described after the install, which added lines above it.
    let later = description_of(&received, "Demo>>later:");
    let own = slice(later.source);
    assert!(own.starts_with("later: count = ("), "{own}");
    assert_eq!(later.checksum, source_checksum(own.as_bytes()));
    assert_ne!(
        later.current.as_ref().map(|current| current.source),
        Some(later.source),
        "the edit moved it"
    );
    assert_eq!(in_current(later, later.source), own);
    assert!(
        later.sends.iter().any(
            |send| slice(with_place(send.call)).starts_with("1 to: count do:")
                && send
                    .selector
                    .iter()
                    .map(|token| slice(with_place(*token)))
                    .eq(["to:", "do:"])
        ),
        "the loop's send in the program's text: {later:?}"
    );
    assert!(
        later
            .statements
            .iter()
            .any(|statement| slice(with_place(statement.span)) == "^total"),
        "{later:?}"
    );
}

/// A method an edit replaces with one that differs only in its comment,
/// while a closure the old version made runs on.
const A_RECOMMENTED_MAKER: &str = indoc! {"
    class Demo usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class Subject = Object new () (
        public maker = (
          (* the first *)
          ^[:index | index max: 1].
        )
      )

      public run = (
        |
          subject = Subject new.
          closure = subject maker.
          builder = (ClassMirror reflecting: Subject) mixin declaration asBuilder.
          sum ::= 0.
        |
        builder instanceSide methods addFromSource: 'public maker = (
          (* the second, which is longer *)
          ^[:index | index max: 1] )'.
        builder install.
        1 to: 1000 do: [:index |
          sum:: sum + (closure value: index) + (subject maker value: index)].
        ^sum.
      )
    ) : ()
"};

/// A body whose current counterpart compiles alike but is laid out
/// otherwise -- a comment edited inside it -- is described with its
/// statements and sends counted in its own source, compiled again from
/// it, never moved across the text laid out differently.
#[test]
fn a_body_whose_counterpart_differs_in_layout_keeps_its_metadata() {
    let received = received_made_by(
        A_RECOMMENTED_MAKER,
        Factory::UsingPlatform,
        &[TraceCategory::Compile, TraceCategory::Caches],
        true,
    );
    let slice =
        |span: ns_syntax::Span| &A_RECOMMENTED_MAKER[span.start as usize..span.end as usize];
    let old = descriptions_of(&received, "Demo/Subject>>maker")
        .into_iter()
        .find(|maker| maker.current.is_none())
        .expect("the superseded maker described");
    assert!(slice(old.source).contains("the first"), "{old:?}");
    assert!(
        old.statements
            .iter()
            .any(|statement| slice(with_place(statement.span)) == "^[:index | index max: 1]"),
        "{old:?}"
    );
    let old_block = descriptions_of(&received, "[] in Demo/Subject>>maker")
        .into_iter()
        .find(|block| block.current.is_none())
        .expect("the superseded maker's block described");
    assert!(
        old_block
            .sends
            .iter()
            .any(|send| slice(with_place(send.call)) == "index max: 1"
                && send
                    .selector
                    .iter()
                    .map(|token| slice(with_place(*token)))
                    .eq(["max:"])),
        "{old_block:?}"
    );
    let new = descriptions_of(&received, "Demo/Subject>>maker")
        .into_iter()
        .find(|maker| maker.current.is_some())
        .expect("the edit's maker described");
    assert!(in_current(new, new.source).contains("the second"));
    assert!(
        new.statements
            .iter()
            .any(|statement| in_current(new, with_place(statement.span))
                == "^[:index | index max: 1]"),
        "{new:?}"
    );
}

/// A method one edit compiles, which a later edit of a class above it
/// moves down in the module's text before it first runs.
const A_MOVED_MAKER: &str = indoc! {"
    class Demo usingPlatform: platform = Object new (
      |
        ClassMirror = platform mirrors ClassMirror.
      |
    ) (
      class Earlier = Object new () (
        public first = ( ^1 )
      )

      class Subject = Object new () (
        public maker = ( ^[:index | index max: 1] )
      )

      public run = (
        |
          subject = Subject new.
          sum ::= 0.
        |
        self install: Subject with: 'public maker = ( ^[:index | index max: 2] )'.
        self install: Earlier with: 'public second = (
          ^2 )'.
        1 to: 1000 do: [:index | sum:: sum + (subject maker value: index)].
        ^sum.
      )

      install: class with: source = (
        | builder = (ClassMirror reflecting: class) mixin declaration asBuilder. |
        builder instanceSide methods addFromSource: source.
        builder install.
      )
    ) : ()
"};

/// A body one edit compiled and a later edit moved -- its own text held
/// nowhere, its source the same -- is handed the module's current text
/// with where its member's declaration there holds its source, its
/// statements and sends with it.
#[test]
fn a_body_a_later_edit_moved_is_placed_where_its_source_stands() {
    let received = received_made_by(
        A_MOVED_MAKER,
        Factory::UsingPlatform,
        &[TraceCategory::Compile, TraceCategory::Caches],
        true,
    );
    let maker = descriptions_of(&received, "Demo/Subject>>maker")
        .into_iter()
        .find(|maker| maker.current.is_some())
        .expect("the first edit's maker described");
    let current = maker.current.as_ref().unwrap();
    assert_ne!(current.source, maker.source, "the second edit moved it");
    assert!(current.text.contains("public second = ("));
    let source = in_current(maker, maker.source);
    assert_eq!(source, "public maker = ( ^[:index | index max: 2] )");
    assert_eq!(maker.checksum, source_checksum(source.as_bytes()));
    assert!(
        maker
            .statements
            .iter()
            .any(|statement| in_current(maker, with_place(statement.span))
                == "^[:index | index max: 2]"),
        "{maker:?}"
    );
    let block = descriptions_of(&received, "[] in Demo/Subject>>maker")
        .into_iter()
        .find(|block| block.current.is_some())
        .expect("its block described");
    assert!(
        block
            .sends
            .iter()
            .any(|send| in_current(block, with_place(send.call)) == "index max: 2"),
        "{block:?}"
    );
}

/// A shipped body is described with its path among the library's files.
#[test]
fn a_shipped_body_names_its_library_path() {
    let source = indoc! {"
        class Demo = Object new () (
          public run = (
            | sum ::= 0. |
            1 to: 1000 do: [:index | sum:: sum + (index max: 3)].
            ^sum.
          )
        )
    "};
    let received = received(source, &[TraceCategory::Compile], true);
    let compiled = events_of(&received)
        .into_iter()
        .find_map(|event| match (&event.body, &event.kind) {
            (Some(body), TraceEventKind::Compiled { .. })
                if body.name.starts_with("newspeak.core.Kernel/") =>
            {
                Some(body.number)
            }
            _ => None,
        })
        .expect("a kernel body compiled");
    let description = received
        .iter()
        .find_map(|item| match item {
            Received::Body(description) if description.body.number == compiled => Some(description),
            _ => None,
        })
        .expect("the kernel body described");
    assert_eq!(description.shipped_path.as_deref(), Some("Kernel.ns"));
    assert_eq!(description.module.id, "newspeak.core.Kernel");
}

/// Without `describe_bodies`, no body is described, and the events still
/// number their bodies.
#[test]
fn nothing_is_described_unless_asked() {
    let received = received(HOT, &[TraceCategory::Compile], false);
    assert!(
        received
            .iter()
            .all(|item| matches!(item, Received::Event(_))),
        "a body described"
    );
    let events = events_of(&received);
    assert!(events.iter().any(|event| event.body.is_some()));
    assert!(
        events
            .iter()
            .filter_map(|event| event.body.as_ref())
            .all(|body| body.number >= 1)
    );
}

/// A class whose slots run sends as they are initialized, instantiated
/// often enough that its initializer is compiled.
const SLOT_INITIALIZERS: &str = indoc! {"
    class Demo = Object new () (
      class Ball new: seed = (
        |
          horizontal ::= seed + 500.
          vertical ::= seed max: 300.
        |
      ) (
        public sum = (
          ^horizontal + vertical
        )
      )

      public run = (
        | total ::= 0. |
        1 to: 1000 do: [:index | total:: total + (Ball new: index) sum].
        ^total
      )
    )
"};

/// Every initializer body is described with its statements and sends,
/// the full initializer that runs among them: the slots' clauses are its
/// statements, which a reader links its code to, whatever statement the
/// compiler adds before them.
#[test]
fn every_initializer_body_is_described_with_its_statements() {
    let received = received(SLOT_INITIALIZERS, &[TraceCategory::Compile], true);
    let initializers = descriptions_of(&received, "Demo/Ball initializer");
    assert!(!initializers.is_empty(), "the initializer is described");
    let text = SLOT_INITIALIZERS;
    let slice = |span: ns_syntax::Span| &text[span.start as usize..span.end as usize];
    for initializer in initializers {
        let statements: Vec<&str> = initializer
            .statements
            .iter()
            .filter_map(|statement| statement.span.map(slice))
            .collect();
        assert!(
            statements
                .iter()
                .any(|statement| statement.contains("seed + 500")),
            "{statements:?}"
        );
        let selectors: Vec<&str> = initializer
            .sends
            .iter()
            .flat_map(|send| send.selector.iter().filter_map(|span| span.map(slice)))
            .collect();
        assert!(
            selectors.contains(&"+") && selectors.contains(&"max:"),
            "{selectors:?}"
        );
    }
}

/// A class a superclass clause with an argument and a `<:` clause make,
/// instantiated often enough that its initializer bodies are compiled,
/// and the mixin it applies instantiated as a class of its own too.
const APPLIED_INITIALIZERS: &str = indoc! {"
    class Demo = Object new () (
      class Base new: seed = (
        |
          base ::= seed + 1.
        |
      ) ()

      class Mixed new: seed = (
        |
          mixed ::= seed max: 3.
        |
      ) ()

      class Applied new: seed = Base new: seed + 2 <: Mixed new: seed + 4 (
        |
          applied ::= seed min: 9.
        |
      ) (
        public sum = (
          ^base + mixed + applied
        )
      )

      public run = (
        | total ::= 0. |
        1 to: 1000 do: [:index |
          total:: total + (Applied new: index) sum.
          Mixed new: index].
        ^total
      )
    )
"};

/// Every initializer body of a class made by its superclass and `<:`
/// clauses -- the full initializer, the own part and the standalone body
/// of an applied level, and the superclass clause -- is described with its
/// statements and sends, each slot's clause among them.
#[test]
fn every_initializer_body_of_an_applied_class_is_described() {
    let received = received(APPLIED_INITIALIZERS, &[TraceCategory::Compile], true);
    let text = APPLIED_INITIALIZERS;
    let slice = |span: ns_syntax::Span| &text[span.start as usize..span.end as usize];
    let bodies: Vec<&BodyDescription> = received
        .iter()
        .filter_map(|item| match item {
            Received::Body(description)
                if description.body.name.contains(" initializer")
                    || description.body.name.contains("clause") =>
            {
                Some(description)
            }
            _ => None,
        })
        .collect();
    let names: Vec<&str> = bodies.iter().map(|body| body.body.name.as_str()).collect();
    assert!(
        names.iter().any(|name| name.starts_with("Demo/Applied")),
        "{names:?}"
    );
    // The level the `<:` clause adds runs `Mixed`'s own part, and
    // `Mixed new:` its full initializer: each named as its kind.
    for name in ["Demo/Mixed initializer, own part", "Demo/Mixed initializer"] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    for body in bodies {
        let source = slice(body.source);
        assert!(
            !body.statements.is_empty() && !body.sends.is_empty(),
            "{} at {source:?} is described with nothing",
            body.body.name
        );
        for slot in ["seed + 1", "seed max: 3", "seed min: 9"] {
            if source.contains(slot) {
                let statements: Vec<&str> = body
                    .statements
                    .iter()
                    .filter_map(|statement| statement.span.map(slice))
                    .collect();
                assert!(
                    statements.iter().any(|statement| statement.contains(slot)),
                    "{}: {statements:?}",
                    body.body.name
                );
            }
        }
    }
}

/// Factories of every kind, each sent often enough to be compiled: a
/// nested class's, one whose class has a `<:` clause, the module class's
/// own, whose header writes no pattern, a class-side method beside them,
/// and the initializer the compiler synthesizes for a class that writes
/// none.
const FACTORIES: &str = indoc! {"
    class Demo = Object new () (
      class Point x: ax = (
        |
          public x = ax.
        |
      ) ()

      class Mixed new: seed = (
        |
          public mixed = seed.
        |
      ) ()

      class Empty = () ()

      class Applied new: seed = Point x: seed <: Mixed new: seed + 1 (
      ) (
        public sum = (
          ^x + mixed
        )
      ) : (
        public twice: seed = (
          ^(self new: seed) sum * 2
        )
      )

      public run = (
        | total ::= 0. |
        1 to: 1000 do: [:index |
          total:: total + (Point x: index) x + (Applied twice: index).
          self class new.
          Empty new].
        ^total
      )
    )
"};

/// What `source`'s `run` delivers to a describing sink that also prints
/// every body's bytecode, which names every body of each mixin made: the
/// `compile` category's events and the bodies' descriptions.
fn received_listing_bytecode(source: &str) -> Vec<Received> {
    let received = Rc::new(RefCell::new(Vec::new()));
    let sink = Box::new(Describing(Rc::clone(&received)));
    run_source_made_by(
        source,
        Factory::Plain,
        |interpreter| {
            interpreter.set_stress(StressMode::CompileEarly, false);
            interpreter.set_stress(StressMode::OptimizeEarly, false);
            interpreter.set_trace(
                TraceSettings {
                    printing: Printing {
                        bytecode: true,
                        ..Printing::default()
                    },
                    describe_bodies: true,
                    ..tracing(
                        TraceCategories::default().with(TraceCategory::Compile),
                        TraceFilter::everything(),
                    )
                },
                sink,
            );
        },
        |_| false,
    );
    received.take()
}

/// Every body a trace numbers is described, a factory's and a synthesized
/// initializer's among them, with its source, its statements and its
/// sends.
#[test]
fn every_factory_body_is_described() {
    let received = received(FACTORIES, &[TraceCategory::Compile], true);
    let described: Vec<&BodyDescription> = received
        .iter()
        .filter_map(|item| match item {
            Received::Body(description) => Some(description),
            Received::Event(_) => None,
        })
        .collect();
    let named: Vec<&BodyName> = events_of(&received)
        .into_iter()
        .filter_map(|event| event.body.as_ref())
        .collect();
    for body in &named {
        assert!(
            described
                .iter()
                .any(|description| description.body.number == body.number),
            "{} is not described: {:?}",
            body.name,
            described
                .iter()
                .map(|description| description.body.name.as_str())
                .collect::<Vec<_>>()
        );
    }
    let text = FACTORIES;
    let slice = |span: ns_syntax::Span| &text[span.start as usize..span.end as usize];
    // A factory body stands at its header's factory pattern, in the
    // module's text, with no statement and no send: the compiler
    // synthesizes it from the header's arity, and the source writes none.
    // Each is named through its mixin's bytecode listing, which names it
    // whether or not the run compiles it: a stress mode that keeps its
    // senders interpreted leaves it uncompiled.
    let listed = received_listing_bytecode(FACTORIES);
    for (name, pattern) in [
        ("Demo/Point class>>x:", "x: ax"),
        ("Demo/Applied class>>new:", "new: seed"),
        ("Demo class>>new", "Demo"),
    ] {
        let description = description_of(&listed, name);
        assert_eq!(slice(description.source), pattern, "{name}");
        let current = description.current.as_ref().expect("the module's text");
        assert_eq!(current.source, description.source, "{name}");
        assert!(description.statements.is_empty() && description.sends.is_empty());
    }
    // So does an initializer the compiler synthesizes, at its header, which
    // the bytecode listing of its mixin names.
    for name in ["Demo/Empty initializer", "Demo/Empty initializer, own part"] {
        let empty = description_of(&listed, name);
        assert_eq!(slice(empty.source), "Empty", "{name}");
        assert!(empty.current.is_some(), "{name}");
    }
    let twice = description_of(&received, "Demo/Applied class>>twice:");
    assert!(!twice.statements.is_empty() && !twice.sends.is_empty());
}

mod support;
#[path = "support/unattended.rs"]
mod unattended;
