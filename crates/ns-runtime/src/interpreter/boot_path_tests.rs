//! The boot path is invisible to a run: a program run after a boot that
//! decoded the embedded shipped code and after one that compiled the
//! shipped source answers the same, draws the same identity hashes, leaves
//! the heap the same, and meets every stress mode at the same places of
//! its run -- whatever booted in the thread before it, which decides the
//! thread's symbol numbers (`docs/design/core-library.md`, "The embedded
//! shipped code"). Under a stress gate, the mode the environment asks for
//! acts in every boot here too, and its schedule starts afresh at each
//! boot's end.

use std::cell::RefCell;
use std::rc::Rc;

use crate::compiler::Lowering;
use crate::jit::JitStatistics;
use crate::shipped_code::ShippedCodePath;
use crate::trace_events::{BytecodeListing, Listing, Printing, TraceSettings};
use crate::types::SourceOrigin;
use crate::{
    HostResult, HostSignal, Interpreter, Root, StressMode, Symbol, TraceCategories, TraceEvent,
    TraceFilter, TraceSink,
};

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

/// The stress modes the test switches on for one interpreter after its boot,
/// none first, beside whatever mode the environment asks for. The two decided
/// per process are left to the environment.
fn modes() -> impl Iterator<Item = Option<StressMode>> {
    std::iter::once(None).chain(
        StressMode::ALL
            .into_iter()
            .filter(|mode| !matches!(mode, StressMode::ExitLoops | StressMode::WidenInstructions))
            .map(Some),
    )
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

/// What each stress mode counts, and what else a test asks of the modes:
/// `MOVE_OBJECTS`'s safepoints, the steps ended, and the moves and collections'
/// compactions made, which a boot's own advance. `WIDEN_INSTRUCTIONS`'s count
/// is the thread's, each of whose interpreters here runs alone, and holds the
/// shipped code's decoder to building the bodies the compiler builds, none
/// twice.
fn stress_counts(interpreter: &mut Interpreter) -> Vec<(&'static str, usize)> {
    let mut counts = vec![
        ("move safepoints", interpreter.stress_safepoints()),
        ("moves", interpreter.moves() as usize),
        ("steps ended", interpreter.stress_steps_ended()),
    ];
    counts.extend(
        StressMode::ALL
            .into_iter()
            .map(|mode| (mode.name(), interpreter.stress_count(mode))),
    );
    counts
}

/// Loads `PROGRAM`, runs it and answers what it answered.
fn run_program(interpreter: &mut Interpreter) -> String {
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
    interpreter.enter(|mutator| mutator.heap().describe(mutator.fetch(&answer)))
}

/// Boots by `path`, runs `PROGRAM` under `mode` and observes it.
fn observe(path: ShippedCodePath, mode: Option<StressMode>) -> Observation {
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
    if let Some(mode) = mode {
        interpreter.set_stress(mode, true);
    }
    let answer = run_program(&mut interpreter);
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
fn observe_on_a_new_thread(
    paths: [ShippedCodePath; 2],
    mode: Option<StressMode>,
) -> Vec<Observation> {
    std::thread::spawn(move || paths.map(|path| observe(path, mode)).into())
        .join()
        .unwrap_or_else(|_| panic!("{mode:?}: a run panicked"))
}

/// Keeps every bytecode listing it receives.
struct Listings(Rc<RefCell<Vec<BytecodeListing>>>);

impl TraceSink for Listings {
    fn event(&mut self, _event: &TraceEvent) {}

    fn listing(&mut self, listing: &Listing) {
        if let Listing::Bytecode(listing) = listing {
            self.0.borrow_mut().push(listing.clone());
        }
    }
}

/// Every bytecode listing of a boot by `path` and a run of `PROGRAM`, the
/// shipped modules' among them.
fn listed_after(path: ShippedCodePath) -> Vec<BytecodeListing> {
    let mut interpreter = Interpreter::bootstrap_on(Lowering::Optimized, path);
    let listings = Rc::new(RefCell::new(Vec::new()));
    interpreter.set_trace(
        TraceSettings {
            categories: TraceCategories::default(),
            filter: TraceFilter::everything(),
            printing: Printing {
                bytecode: true,
                ..Printing::default()
            },
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(Listings(Rc::clone(&listings))),
    );
    run_program(&mut interpreter);
    drop(interpreter);
    Rc::try_unwrap(listings)
        .expect("the interpreter held the sink")
        .into_inner()
}

/// `--print-bytecode` lists the same bodies in the same order, numbered
/// alike, after either boot, whichever ran first on the thread.
// spec: vm.compiler.boot-path-invisible
#[test]
fn the_bytecode_is_listed_alike_after_either_boot_path() {
    if !both_boots_are_possible("the_bytecode_is_listed_alike_after_either_boot_path") {
        return;
    }
    let listed = |paths: [ShippedCodePath; 2]| {
        std::thread::spawn(move || paths.map(listed_after))
            .join()
            .expect("both runs end")
    };
    let (embedded, source) = (ShippedCodePath::Embedded, ShippedCodePath::Source);
    let [first, second] = listed([embedded, source]);
    let [third, fourth] = listed([source, embedded]);
    assert!(first.len() > 500, "{} bodies", first.len());
    for other in [second, third, fourth] {
        for (position, (one, another)) in first.iter().zip(&other).enumerate() {
            assert_eq!(one, another, "listing {position}");
        }
        assert_eq!(first.len(), other.len());
    }
}

/// Whether a boot can take either path here; says why not where `test`
/// compares nothing.
fn both_boots_are_possible(test: &str) -> bool {
    if !crate::shipped_code::usable(crate::shipped_code::embedded()) {
        eprintln!(
            "{test} compared nothing: the embedded shipped code is missing or stale, so no boot \
             can decode it; run `cargo xtask shipped-code`"
        );
        return false;
    }
    if crate::compiler::primitive_method::disabled() {
        eprintln!(
            "skipped: NS_NEXT_NO_PRIMITIVE_METHODS=1 is set, under which no boot decodes the \
             embedded shipped code"
        );
        return false;
    }
    true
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
    if !both_boots_are_possible("a_run_is_the_same_after_either_boot_path") {
        return;
    }
    let (embedded, source) = (ShippedCodePath::Embedded, ShippedCodePath::Source);
    for mode in modes() {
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
