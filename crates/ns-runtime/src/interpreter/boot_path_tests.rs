//! The boot path is invisible to a run: a program run after a boot that
//! decoded the embedded shipped code and after one that compiled the
//! shipped source answers the same, draws the same identity hashes, leaves
//! the heap the same, and meets every stress mode at the same places of
//! its run -- whatever booted in the thread before it, which decides the
//! thread's symbol numbers (`docs/design/core-library.md`, "The embedded
//! shipped code"). Under a stress gate, the mode the environment asks for
//! acts in every boot here too, and its schedule starts afresh at each
//! boot's end.

use std::rc::Rc;

use crate::compiler::Lowering;
use crate::jit::JitStatistics;
use crate::shipped_code::ShippedCodePath;
use crate::types::SourceOrigin;
use crate::{HostResult, HostSignal, Interpreter, Root, Symbol};

/// A program that builds two of the lazily built shipped modules in its
/// run -- the collections and the mirrors -- allocates past a few
/// scavenges' worth under a small threshold, recurses through `ensure:`
/// blocks, makes a symbol, draws identity hashes and signals an error,
/// answering a line that names what it saw.
const PROGRAM: &str = indoc::indoc! {"
    class BootPath = Object new () (
      class Node value: aValue next: aNext = Object new (
        |
          public value = aValue.
          public next = aNext.
        |
      ) ()

      public run: platform = (
        |
          collections = platform collections.
          ObjectMirror = platform mirrors ObjectMirror.
          list = collections List new.
          map = collections Map new.
          chain
          total
          made
          hashes
        |
        1 to: 300 do: [:index |
          list add: (Array new: (index rem: 7) + 1).
          map at: index printString put: index.
        ].
        1 to: 200 do: [:index | chain:: Node value: index next: chain].
        total:: self depth: 60.
        made:: ('made' , total printString) asSymbol.
        hashes:: Object new identityHash printString , ' ' , chain identityHash printString.
        ^list size printString , ' ' , map size printString , ' ' , total printString , ' '
            , made , ' ' , hashes , ' '
            , ((ObjectMirror reflecting: chain) getSlot: #value) printString , ' '
            , ([self fail] on: Error do: [:error | error messageText]).
      )

      depth: count = (
        count = 0 ifTrue: [^0].
        ^[(self depth: count - 1) + 1] ensure: [].
      )

      fail = (
        ^Error new signal: 'failed'.
      )
    )
"};

/// The stress modes a test switches on for one interpreter after its boot,
/// each through its setter, beside whatever mode the environment asks for.
/// The stress modes `WIDEN_INSTRUCTIONS`, `EXIT_LOOPS` and `VERIFY_CACHES` have
/// no schedule and no setter a run could start differently from, and are left
/// to the environment.
#[derive(Clone, Copy, Debug)]
enum Mode {
    Plain,
    MoveObjects,
    ClearCaches,
    CollectHeap,
    CollectNursery,
    SuspendFrames,
    CompactCode,
    PauseDebugger,
    PatchStatements,
    StepDebugger,
    CompileEarly,
    OptimizeEarly,
    ForceDeopts,
    DiscardOptimized,
    ReenterLoops,
    LeaveCallers,
}

const MODES: [Mode; 16] = [
    Mode::Plain,
    Mode::MoveObjects,
    Mode::ClearCaches,
    Mode::CollectHeap,
    Mode::CollectNursery,
    Mode::SuspendFrames,
    Mode::CompactCode,
    Mode::PauseDebugger,
    Mode::PatchStatements,
    Mode::StepDebugger,
    Mode::CompileEarly,
    Mode::OptimizeEarly,
    Mode::ForceDeopts,
    Mode::DiscardOptimized,
    Mode::ReenterLoops,
    Mode::LeaveCallers,
];

impl Mode {
    fn switch_on(self, interpreter: &mut Interpreter) {
        match self {
            Mode::Plain => {}
            Mode::MoveObjects => interpreter.set_stress_move_objects(true),
            Mode::ClearCaches => interpreter.set_stress_clear_caches(true),
            Mode::CollectHeap => interpreter.set_stress_collect_heap(true),
            Mode::CollectNursery => interpreter.set_stress_collect_nursery(true),
            Mode::SuspendFrames => interpreter.set_stress_suspend_frames(true),
            Mode::CompactCode => interpreter.set_stress_compact_code(true),
            Mode::PauseDebugger => interpreter.set_stress_pause_debugger(true),
            Mode::PatchStatements => interpreter.set_stress_patch_statements(true),
            Mode::StepDebugger => interpreter.set_stress_step_debugger(true),
            Mode::CompileEarly => interpreter.set_stress_compile_early(true),
            Mode::OptimizeEarly => interpreter.set_stress_optimize_early(true),
            Mode::ForceDeopts => interpreter.set_stress_force_deopts(true),
            Mode::DiscardOptimized => interpreter.set_stress_discard_optimized(true),
            Mode::ReenterLoops => interpreter.set_stress_reenter_loops(true),
            Mode::LeaveCallers => interpreter.set_stress_leave_callers(true),
        }
    }
}

/// What a run lets a program or a test see: the boot's world before the
/// program is loaded, the program's answer, and after its run the heap,
/// every stress mode's count and the JIT's statistics but its timings.
#[derive(Debug, PartialEq)]
struct Observation {
    booted: Vec<(&'static str, usize)>,
    answer: String,
    heap: Vec<(&'static str, usize)>,
    stress: Vec<(&'static str, usize)>,
    jit: JitStatistics,
}

fn expect_ok(result: HostResult, step: &str) -> Root {
    match result {
        Ok(answer) => answer,
        Err(HostSignal::Return) => panic!("{step}: a non-local return escaped"),
        Err(HostSignal::Error(error)) => {
            panic!("{step}: unexpected Newspeak error: {}", error.message)
        }
    }
}

/// What each stress mode counts: `MOVE_OBJECTS`'s safepoints, the
/// moves and collections' compactions made, which a boot's own advance,
/// and each schedule's firings.
fn stress_counts(interpreter: &mut Interpreter) -> Vec<(&'static str, usize)> {
    vec![
        ("move safepoints", interpreter.stress_safepoints()),
        ("moves", interpreter.moves() as usize),
        ("collections", interpreter.stress_collections()),
        ("scavenges", interpreter.stress_scavenges()),
        ("suspensions", interpreter.stress_suspensions()),
        ("zone compactions", interpreter.stress_zone_compactions()),
        ("leaves", interpreter.stress_leaves()),
        ("pauses", interpreter.stress_pauses()),
        ("steps", interpreter.stress_steps()),
        ("steps ended", interpreter.stress_steps_ended()),
        ("breakpoint hits", interpreter.stress_breakpoint_hits()),
        ("cache invalidations", interpreter.cache_invalidations()),
    ]
}

/// Boots by `path`, runs `PROGRAM` under `mode` and observes it.
fn observe(path: ShippedCodePath, mode: Mode) -> Observation {
    let mut interpreter = Interpreter::bootstrap_on(Lowering::Optimized, path);
    let booted = interpreter.enter(|mutator| mutator.heap.history_independent_state());
    // A mode the environment asks for acted in the boot; its schedule
    // counts from here.
    assert_eq!(
        stress_counts(&mut interpreter)
            .iter()
            .filter(|(name, _)| *name != "moves")
            .map(|(_, count)| count)
            .sum::<usize>(),
        0,
        "{path:?}: every stress schedule starts afresh at the boot's end"
    );
    // A small eden, so that the run scavenges.
    interpreter.set_scavenge_threshold(64 * 1024);
    mode.switch_on(&mut interpreter);
    let module = ns_syntax::parse(PROGRAM).expect("the program parses");
    let origin = SourceOrigin::File(std::path::PathBuf::from("boot_path.ns"));
    let Ok(resolved) = crate::resolve(module, Rc::from(PROGRAM), origin) else {
        panic!("the program resolves");
    };
    let class = interpreter.load_module(&resolved);
    let program = expect_ok(interpreter.instantiate(&class, &[]), "BootPath new");
    let platform = interpreter.platform();
    let answer = expect_ok(
        interpreter.send(
            &program,
            Symbol::intern("run:"),
            std::slice::from_ref(&platform),
        ),
        "BootPath run:",
    );
    let answer = interpreter.enter(|mutator| mutator.heap().describe(mutator.fetch(&answer)));
    let heap = interpreter.enter(|mutator| mutator.heap.history_independent_state());
    let stress = stress_counts(&mut interpreter);
    let mut jit = interpreter.jit_statistics();
    jit.compile_nanoseconds = 0;
    jit.optimize_nanoseconds = 0;
    Observation {
        booted,
        answer,
        heap,
        stress,
        jit,
    }
}

/// Observes a boot by each path in `paths`, one after another on a thread
/// of their own, whose symbol numbers start afresh.
fn observe_on_a_new_thread(paths: [ShippedCodePath; 2], mode: Mode) -> Vec<Observation> {
    std::thread::spawn(move || paths.map(|path| observe(path, mode)).into())
        .join()
        .unwrap_or_else(|_| panic!("{mode:?}: a run panicked"))
}

/// Under every stress mode a test can switch on, the program runs alike
/// after either boot, each first on its thread and each after the other
/// boot's run on the same thread: the second boot's symbols are numbered
/// after everything the first interned, the compiling boot interning
/// far more than the decoding one. The program is not megamorphic, so the
/// global cache's group placement, the rule's one exception, is compared
/// only as far as the JIT's statistics show it. It needs a current
/// artifact, which every `cargo xtask gates` call, and so every stress
/// gate, regenerates first; with a stale one it says so and compares
/// nothing.
// spec: vm.compiler.boot-path-invisible
#[test]
fn a_run_is_the_same_after_either_boot_path() {
    if !crate::shipped_code::usable(crate::shipped_code::embedded()) {
        eprintln!(
            "a_run_is_the_same_after_either_boot_path compared nothing: the embedded \
             shipped code is missing or stale, so no boot can decode it; run \
             `cargo xtask shipped-code`"
        );
        return;
    }
    if crate::compiler::primitive_method::disabled() {
        eprintln!(
            "skipped: NS_NEXT_NO_PRIMITIVE_METHODS=1 is set, under which no boot decodes the \
             embedded shipped code"
        );
        return;
    }
    let (embedded, source) = (ShippedCodePath::Embedded, ShippedCodePath::Source);
    for mode in MODES {
        let mut observations = observe_on_a_new_thread([embedded, source], mode);
        observations.extend(observe_on_a_new_thread([source, embedded], mode));
        let first = &observations[0];
        assert!(
            first.answer.contains("300 300 60 made60"),
            "{mode:?}: the program answered {}",
            first.answer
        );
        for (index, observation) in observations.iter().enumerate().skip(1) {
            assert!(
                observation == first,
                "{mode:?}: run {index} differs from the first:\n{observation:#?}\nagainst\n{first:#?}"
            );
        }
    }
}
