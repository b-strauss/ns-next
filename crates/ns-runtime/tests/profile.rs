//! The `profile` trace category (`ns_runtime::trace_events::profile`):
//! what left machine code, counted by kind, site and receiver and
//! delivered as summaries. These pin what the leaves and the exit handler
//! count, so they run with the JIT on whatever the environment says, as
//! `tests/trace.rs` does.
#![cfg(ns_jit)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use indoc::{formatdoc, indoc};

use ns_runtime::debugger::{Evaluation, LineBreakpoint, LogPart, ModuleName};
use ns_runtime::trace_events::{
    BodyState, CodeTier, DeclinedStub, FreeCause, Listing, MissOutcome, ProfileKind, SendOutcome,
};
use ns_runtime::{
    Command, DebugRemote, Event, HostResult, HostSignal, Interpreter, JitStatistics, Printing,
    Root, SourceOrigin, StressMode, Symbol, TraceCategories, TraceCategory, TraceEvent,
    TraceEventKind, TraceFilter, TraceSettings, TraceSink,
};
use unattended::leave_unattended;

/// A sink that keeps every event and listing it receives where the test
/// reads them.
struct Collector {
    events: Rc<RefCell<Vec<TraceEvent>>>,
    listings: Rc<RefCell<Vec<Listing>>>,
}

impl TraceSink for Collector {
    fn event(&mut self, event: &TraceEvent) {
        self.events.borrow_mut().push(event.clone());
    }

    fn listing(&mut self, listing: &Listing) {
        self.listings.borrow_mut().push(listing.clone());
    }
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

/// What a run delivered, and the JIT's statistics' growth over it.
struct Profiled {
    events: Vec<TraceEvent>,
    listings: Vec<Listing>,
    statistics: JitStatistics,
    /// The bodies whose counts were delivered by their names, having died
    /// (`Interpreter::profile_delivered_by_name`).
    delivered_by_name: Vec<String>,
}

/// `source`'s class loaded, instantiated with `usingPlatform:` when
/// `platform` says so, and sent `run`, the trace of `categories` and the
/// listings of `printing` collected, after `prepare` was given the
/// interpreter.
fn profiled(
    source: &str,
    categories: &[TraceCategory],
    printing: Printing,
    platform: bool,
    prepare: impl FnOnce(&mut Interpreter),
) -> Profiled {
    profiled_through(
        source,
        (categories, TraceFilter::everything()),
        printing,
        platform,
        prepare,
    )
}

/// `profiled`, the events of the bodies `filter` selects alone.
fn profiled_through(
    source: &str,
    (categories, filter): (&[TraceCategory], TraceFilter),
    printing: Printing,
    platform: bool,
    prepare: impl FnOnce(&mut Interpreter),
) -> Profiled {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    deterministic(&mut interpreter);
    prepare(&mut interpreter);
    let events = Rc::new(RefCell::new(Vec::new()));
    let listings = Rc::new(RefCell::new(Vec::new()));
    let categories = categories
        .iter()
        .fold(TraceCategories::default(), |set, category| {
            set.with(*category)
        });
    let before = interpreter.jit_statistics();
    interpreter.set_trace(
        TraceSettings {
            categories,
            filter,
            printing,
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(Collector {
            events: Rc::clone(&events),
            listings: Rc::clone(&listings),
        }),
    );
    let class = interpreter.load_module(&resolved);
    let instance = if platform {
        let platform = interpreter.platform();
        expect_ok(
            interpreter.send(&class, Symbol::intern("usingPlatform:"), &[platform]),
            "usingPlatform:",
        )
    } else {
        expect_ok(interpreter.instantiate(&class, &[]), "instantiate")
    };
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let after = interpreter.jit_statistics();
    assert_eq!(
        interpreter.trace_queue_length(),
        0,
        "a run's end delivers the profile"
    );
    let statistics = JitStatistics {
        leaf_calls: after.leaf_calls - before.leaf_calls,
        miss_leaf_calls: after.miss_leaf_calls - before.miss_leaf_calls,
        act_leaf_calls: after.act_leaf_calls - before.act_leaf_calls,
        exits: after.exits - before.exits,
        pushes_refused: after.pushes_refused - before.pushes_refused,
        interpreted_calls: after.interpreted_calls - before.interpreted_calls,
        callees_from_cells: after.callees_from_cells - before.callees_from_cells,
        operations_called: after.operations_called - before.operations_called,
        operations_unwound: after.operations_unwound - before.operations_unwound,
        operations_pushed: after.operations_pushed - before.operations_pushed,
        operations_by_the_loop: after.operations_by_the_loop - before.operations_by_the_loop,
        ..JitStatistics::default()
    };
    Profiled {
        events: events.take(),
        listings: listings.take(),
        statistics,
        delivered_by_name: interpreter.profile_delivered_by_name(),
    }
}

/// `interpreter` with the JIT on and every stress mode off, whatever the
/// environment says, so that what the profile counts is the program's.
fn deterministic(interpreter: &mut Interpreter) {
    // On whatever the environment says: what is counted is machine code's,
    // and the stress gate runs the suite once with `NS_NEXT_NO_JIT=1`.
    interpreter.set_jit_enabled(true);
    // Off whatever the environment says: the stress mode `COMPILE_EARLY`
    // compiles at the first entry, and a body the stress mode
    // `PATCH_STATEMENTS`, `STEP_DEBUGGER` or `COMPACT_CODE` patches or frees
    // leaves its machine code where these tests count.
    interpreter.set_stress(StressMode::CompileEarly, false);
    // Off whatever the environment says: the stress mode `OPTIMIZE_EARLY`
    // inlines the sites these tests count at, so that their leaves are never
    // called, and the stress modes `FORCE_DEOPTS` and `DISCARD_OPTIMIZED` free
    // the copies over and over, each exit and miss of the baseline code they go
    // back to counted beside the ones a test pins.
    interpreter.set_stress(StressMode::OptimizeEarly, false);
    interpreter.set_stress(StressMode::ForceDeopts, false);
    interpreter.set_stress(StressMode::DiscardOptimized, false);
    #[cfg(debug_assertions)]
    {
        // The stress mode `CLEAR_CACHES` vacates every cache at each safepoint,
        // so that a site misses again where a test pins the stub its cell
        // names.
        interpreter.set_stress(StressMode::ClearCaches, false);
        interpreter.set_stress(StressMode::PatchStatements, false);
        interpreter.set_stress(StressMode::StepDebugger, false);
        interpreter.set_stress(StressMode::CompactCode, false);
        interpreter.set_stress(StressMode::InterpretCallees, false);
        interpreter.set_stress(StressMode::CollectNursery, false);
        interpreter.set_stress(StressMode::CollectHeap, false);
        // A stop of the stress mode `PAUSE_DEBUGGER` delivers the counts made
        // so far, and so a body's before an install lets it die: the dead-body
        // test would see it delivered alive.
        interpreter.set_stress(StressMode::PauseDebugger, false);
    }
}

/// `profiled` with the `profile` category alone and nothing printed.
fn profile_of(source: &str, prepare: impl FnOnce(&mut Interpreter)) -> Profiled {
    profiled(
        source,
        &[TraceCategory::Profile],
        Printing::default(),
        false,
        prepare,
    )
}

/// One `counted` event, taken apart.
#[derive(Debug)]
struct Counted<'event> {
    body: Option<&'event str>,
    program_counter: Option<u32>,
    kind: ProfileKind,
    receiver: Option<&'event str>,
    count: u64,
}

/// Every `counted` event of `events`.
fn counted(events: &[TraceEvent]) -> Vec<Counted<'_>> {
    events
        .iter()
        .filter_map(|event| match &event.kind {
            TraceEventKind::Counted {
                kind,
                program_counter,
                receiver,
                count,
            } => {
                assert_eq!(event.category, TraceCategory::Profile);
                Some(Counted {
                    body: event.body.as_ref().map(|body| body.name.as_str()),
                    program_counter: *program_counter,
                    kind: *kind,
                    receiver: receiver.as_deref(),
                    count: *count,
                })
            }
            _ => None,
        })
        .collect()
}

/// The sum of every `profile-total` of `events` for each kind.
fn totals(events: &[TraceEvent]) -> BTreeMap<String, u64> {
    let mut totals = BTreeMap::new();
    for event in events {
        if let TraceEventKind::ProfileTotal { kind, count } = &event.kind {
            assert_eq!(event.category, TraceCategory::Profile);
            assert!(event.body.is_none(), "a total is about no body");
            *totals.entry(kind.name()).or_insert(0) += count;
        }
    }
    totals
}

/// Every `counted` of `events` summed by kind: what the totals say.
fn summed(events: &[TraceEvent]) -> BTreeMap<String, u64> {
    let mut sums = BTreeMap::new();
    for counted in counted(events) {
        *sums.entry(counted.kind.name()).or_insert(0) += counted.count;
    }
    sums
}

/// A send its receiver's class answers in its own `doesNotUnderstand:`,
/// whose cell names the refusing stub: the interpreter runs the handler of
/// every compiled call of it above the body that makes it.
const DECLINING: &str = indoc! {"
    class Declining = Object new () (
      class Handler = () (
        protected doesNotUnderstand: message = (
          ^1.
        )
      )

      public run = (
        |
          handler = Handler new.
          sum ::= 0.
        |
        1 to: 2000 do: [:index | sum:: sum + handler frobnicate].
        ^sum.
      )
    )
"};

/// `DECLINING` with a handler that is a slot's setter, which pushes nothing:
/// every compiled call of the send is refused, until the body that makes it has
/// spent its exit budget and is abandoned.
const LEAVING: &str = indoc! {"
    class Leaving = Object new () (
      class Handler = (
        | protected doesNotUnderstand ::= nil. |
      ) ()

      public run = (
        |
          handler = Handler new.
          sum ::= 0.
        |
        1 to: 2000 do: [:index |
          handler frobnicate.
          sum:: sum + 1
        ].
        ^sum.
      )
    )
"};

/// A refused push, and a call whose callee the interpreter runs, are each
/// counted at the send that made them, by the stub it reached and the
/// receiver it was sent to, and summed by kind.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_declined_send_is_counted_at_its_site() {
    let interpreted = ProfileKind::CallInterpreted(DeclinedStub::Refusing);
    assert_counted_at_its_site(DECLINING, "Declining", interpreted);
    let refused = ProfileKind::PushRefused(DeclinedStub::Refusing);
    assert_counted_at_its_site(LEAVING, "Leaving", refused);
}

/// Holds the calls `source`'s `run` in `class` has refused to be counted as
/// `kind`, at the one site and for the one receiver.
fn assert_counted_at_its_site(source: &str, class: &str, kind: ProfileKind) {
    let profile = profile_of(source, |_| {});
    let counted = counted(&profile.events);
    let refused: Vec<&Counted<'_>> = counted
        .iter()
        .filter(|counted| counted.kind == kind)
        .collect();
    assert_eq!(refused.len(), 1, "one site, one receiver: {counted:?}");
    let refused = refused[0];
    let body = format!("[] in {class}>>run");
    assert_eq!(refused.body, Some(body.as_str()), "{refused:?}");
    assert!(refused.program_counter.is_some(), "{refused:?}");
    let receiver = format!("{class}/Handler");
    assert_eq!(refused.receiver, Some(receiver.as_str()), "{refused:?}");
    assert!(refused.count > 0, "{refused:?}");
    let totals = totals(&profile.events);
    assert_eq!(totals.get(kind.name().as_str()), Some(&refused.count));
    assert_eq!(totals, summed(&profile.events), "each total sums its kind");
}

/// Every leaf call, every exit and every refused push is counted once:
/// the profile's sums are the JIT's own statistics over the run.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn every_leaf_call_and_exit_is_counted() {
    for source in [DECLINING, LEAVING, MEGAMORPHIC, REFUSED_MISS] {
        let profile = profile_of(source, |_| {});
        let sums = summed(&profile.events);
        let sum_of = |filter: &dyn Fn(&str) -> bool| -> u64 {
            sums.iter()
                .filter(|(name, _)| filter(name))
                .map(|(_, count)| *count)
                .sum()
        };
        let group = |name: &str| name.split(':').next().unwrap_or(name).to_string();
        let statistics = profile.statistics;
        assert_eq!(
            sum_of(&|name| name.starts_with("push-refused")),
            statistics.pushes_refused,
            "{sums:?}"
        );
        assert_eq!(
            sum_of(&|name| { name.starts_with("push-refused") || name.starts_with("exit:") }),
            statistics.exits,
            "{sums:?}"
        );
        assert_eq!(
            sum_of(&|name| group(name) == "call-interpreted"),
            statistics.interpreted_calls,
            "{sums:?}"
        );
        assert_eq!(
            sum_of(&|name| group(name) == "miss"),
            statistics.miss_leaf_calls,
            "{sums:?}"
        );
        assert_eq!(
            sum_of(&|name| matches!(group(name).as_str(), "act" | "mirror-method")),
            statistics.act_leaf_calls,
            "{sums:?}"
        );
        assert_eq!(
            sum_of(&|name| {
                !name.starts_with("push-refused")
                    && !name.starts_with("exit:")
                    && !name.starts_with("call-interpreted")
                    && !name.starts_with("interpreted-")
            }),
            statistics.leaf_calls,
            "{sums:?}"
        );
        assert!(statistics.leaf_calls > 0, "the run called leaves");
    }
}

/// 2,000 signals, each searched for past one `on:do:` and returned from.
const SIGNALLING: &str = indoc! {"
    class Signalling usingPlatform: platform = Object new (
      |
        Exception = platform kernel Exception.
        Error = platform kernel Error.
      |
    ) (
      signals = (
        ^[[Exception new signal. 0] on: Error do: [:each | 0]]
          on: Exception
          do: [:each | each return: 1]
      )

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + signals].
        ^sum
      )
    ) : ()
"};

/// A mirror row machine code calls with its frames standing is counted each
/// time, at the send that makes it.
#[test]
fn a_row_called_with_the_frames_standing_is_counted_at_its_send() {
    let profile = profiled(
        SIGNALLING,
        &[TraceCategory::Profile],
        Printing::default(),
        true,
        |_| {},
    );
    let counted = counted(&profile.events);
    let of_row = |row: &str| -> u64 {
        let name = format!("mirror:{row}");
        let sites = counted.iter().filter(|counted| counted.kind.name() == name);
        sites
            .map(|counted| {
                assert!(counted.body.is_some() && counted.program_counter.is_some());
                counted.count
            })
            .sum()
    };
    let searches = of_row("activationNextHandler:ifFail:");
    let returns = of_row("activation:returnValue:ifFail:");
    let others = [
        "activationHandlerClass:ifFail:",
        "activation:handlerActive:ifFail:",
        "exceptionCaught:at:ifFail:",
    ];
    let statistics = profile.statistics;
    assert!(returns > 1_900, "{returns}");
    assert_eq!(returns, statistics.operations_unwound);
    // Two steps to the handler, and the same two again for those it passed.
    assert!((4 * 1_900..=4 * 2_000).contains(&searches), "{searches}");
    assert_eq!(
        searches + returns + others.map(of_row).iter().sum::<u64>(),
        statistics.operations_called
    );
}

/// 2,000 blocks run with a list and 2,000 messages sent, each by a method that
/// only makes the mirror send.
const RUNNING: &str = indoc! {"
    class Running usingPlatform: platform = Object new (
      | private Message = platform kernel Message. |
    ) (
      public triple: number = (
        ^number * 3
      )

      public run = (
        | sum ::= 0. block = [:one | one + 1]. |
        1 to: 2000 do: [:index |
          sum:: sum + (block valueWithArguments: {index}).
          sum:: sum + ((Message selector: #triple: arguments: {index}) sendTo: self)
        ].
        ^sum
      )
    ) : ()
"};

/// A send of a method that only sends to the mirror, whose row machine code
/// calls with its frames standing, is counted each time as that method's.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_rows_method_called_with_the_frames_standing_is_counted_at_its_send() {
    let profile = profiled(
        RUNNING,
        &[TraceCategory::Profile],
        Printing::default(),
        true,
        |_| {},
    );
    let counted = counted(&profile.events);
    let of_kind = |name: &str| -> u64 {
        let sites = counted.iter().filter(|counted| counted.kind.name() == name);
        sites
            .map(|counted| {
                assert!(counted.body.is_some() && counted.program_counter.is_some());
                counted.count
            })
            .sum()
    };
    let sent = of_kind("mirror-method:message:sendTo:ifFail:");
    assert!((1_900..=2_000).contains(&sent), "{sent}");
    // The refused call pushes the block itself, without the row's leaf.
    assert_eq!(of_kind("mirror-method:block:valueWithArguments:ifFail:"), 0);
    let pushed = profile.statistics.operations_pushed;
    assert!((1_900..=2_000).contains(&pushed), "{pushed}");
}

/// One `hash` send over five receivers' classes, each answered by a
/// mirror method stub's leaf: the site turns megamorphic.
const MEGAMORPHIC: &str = indoc! {"
    class Megamorphic = Object new () (
      public run = (
        |
          items = {'text'. #symbol. Array new: 3. 1.5. 12345678901234567890123}.
          sum ::= 0.
        |
        1 to: 2000 do: [:index | items do: [:each | sum:: sum + each hash]].
        ^sum.
      )
    )
"};

/// A megamorphic site's leaf calls are counted apart by the receiver's
/// class, each receiver's at the one site, every turn of each but the few
/// before the block was compiled.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_megamorphic_site_counts_its_act_calls_by_receiver() {
    let profile = profile_of(MEGAMORPHIC, |_| {});
    let counted = counted(&profile.events);
    let hashes: Vec<&Counted<'_>> = counted
        .iter()
        .filter(|counted| {
            matches!(counted.kind, ProfileKind::MirrorMethod(_))
                && counted.kind.name().ends_with("Hash:ifFail:")
        })
        .collect();
    let sites: std::collections::BTreeSet<(Option<&str>, Option<u32>)> = hashes
        .iter()
        .map(|counted| (counted.body, counted.program_counter))
        .collect();
    assert_eq!(sites.len(), 1, "one site: {hashes:?}");
    let receivers: BTreeMap<&str, u64> = hashes
        .iter()
        .map(|counted| (counted.receiver.expect("a send's receiver"), counted.count))
        .collect();
    assert_eq!(receivers.len(), 5, "{receivers:?}");
    for class in ["String", "Symbol", "Array", "Float", "LargeInteger"] {
        let count = receivers
            .get(format!("newspeak.core.Kernel/{class}").as_str())
            .unwrap_or_else(|| panic!("{class} in {receivers:?}"));
        assert!((1990..=2000).contains(count), "{class}: {count}");
    }
}

/// A send whose callee has no machine code when the compiled caller first
/// makes it: once, past the loop's compile, so that the callee is entered
/// first by the miss leaf, which counts its first entry and refuses it.
const REFUSED_MISS: &str = indoc! {"
    class RefusedMiss = Object new () (
      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index |
          index = 1000 ifTrue: [sum:: sum + self once].
          sum:: sum + index
        ].
        ^sum.
      )

      once = (
        ^1.
      )
    )
"};

/// The miss leaf's refusal is counted by its reason.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_refused_miss_names_its_reason() {
    let profile = profile_of(REFUSED_MISS, |_| {});
    let counted = counted(&profile.events);
    let refused = counted
        .iter()
        .find(|counted| counted.kind == ProfileKind::Miss(MissOutcome::RefusedNoMachineEntry))
        .unwrap_or_else(|| panic!("no refused miss: {counted:?}"));
    assert_eq!(refused.body, Some("[] in RefusedMiss>>run"), "{refused:?}");
    assert_eq!(refused.count, 1, "{refused:?}");
    assert_eq!(
        refused.receiver,
        Some("RefusedMiss"),
        "the receiver is the send's: {refused:?}"
    );
    assert_eq!(
        ProfileKind::Miss(MissOutcome::RefusedNoMachineEntry).name(),
        "miss:refused-no-machine-entry"
    );
}

/// A body whose machine code is freed -- abandoned for its exits --
/// before the profile is delivered keeps its counts and its name: the
/// count is delivered about the body the code-zone event names freed.
// spec: vm.handle.trace-holds-no-handle
#[test]
fn a_freed_bodys_counts_keep_its_name() {
    let profile = profiled(
        LEAVING,
        &[TraceCategory::Profile, TraceCategory::CodeZone],
        Printing::default(),
        false,
        |_| {},
    );
    let freed = profile
        .events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                TraceEventKind::Freed {
                    tier: CodeTier::Baseline,
                    cause: FreeCause::Abandoned,
                    ..
                }
            )
        })
        .unwrap_or_else(|| panic!("the block is abandoned: {:?}", profile.events));
    let freed_body = freed.body.clone().expect("a freed body is named");
    assert_eq!(freed_body.name, "[] in Leaving>>run");
    let refused = profile
        .events
        .iter()
        .find(|event| {
            matches!(
                event.kind,
                TraceEventKind::Counted {
                    kind: ProfileKind::PushRefused(DeclinedStub::Refusing),
                    ..
                }
            )
        })
        .unwrap_or_else(|| panic!("the refused pushes are counted: {:?}", profile.events));
    assert_eq!(
        refused.body.as_ref(),
        Some(&freed_body),
        "the same body, by name and number"
    );
}

/// A class whose application a full collection reclaims within the run
/// that counted sends to its instances: `Cell`, applied over `Narrow` in
/// each `Box`, unreachable once `run`'s loop is done.
const RECLAIMED: &str = indoc! {"
    class Subject usingPlatform: platform = Object new (
      |
        kernel = platform kernel.
      |
    ) (
      class Narrow = Object new () ()

      class Box on: base = Object new (
        |
          base = base.
        |
      ) (
        public class Cell = base new () (
          protected doesNotUnderstand: message = (
            ^2.
          )
        )
      )

      public run = (
        | sum ::= 0. |
        1 to: 3 do: [:round | sum:: sum + (self sumOf: (Box on: Narrow) Cell new)].
        kernel garbageCollect.
        ^sum.
      )

      sumOf: cell = (
        |
          sum ::= 0.
          index ::= 0.
        |
        [index < 1000] whileTrue: [
          sum:: sum + cell frobnicate.
          index:: index + 1.
        ].
        ^sum.
      )
    ) : ()
"};

/// A receiver whose dispatch id a full collection reclaims before the
/// profile is delivered is named as its class was, never `#<id>`.
// spec: vm.handle.trace-holds-no-handle
#[test]
fn a_reclaimed_receivers_count_keeps_its_name() {
    let profile = profiled(
        RECLAIMED,
        &[TraceCategory::Profile],
        Printing::default(),
        true,
        |_| {},
    );
    let counted = counted(&profile.events);
    assert!(
        counted
            .iter()
            .any(|counted| counted.receiver == Some("Subject/Box.Cell")),
        "{counted:?}"
    );
    for counted in &counted {
        if let Some(receiver) = counted.receiver {
            assert!(!receiver.starts_with('#'), "{counted:?}");
        }
    }
}

/// Without the category nothing is counted and no `counted` event is
/// delivered, whatever else is traced.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn the_profile_off_counts_nothing() {
    let profile = profiled(
        LEAVING,
        &[TraceCategory::Compile, TraceCategory::CodeZone],
        Printing::default(),
        false,
        |_| {},
    );
    assert!(
        !profile.events.is_empty(),
        "the other categories are traced"
    );
    assert!(
        profile
            .events
            .iter()
            .all(|event| event.category != TraceCategory::Profile),
        "{:?}",
        profile.events
    );
    assert!(profile.statistics.exits > 0, "machine code ran and exited");
}

/// The profile counts in Rust alone: every body's machine code is the
/// same bytes with the category and without it.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn machine_code_is_alike_with_the_profile() {
    let printing = Printing {
        code: true,
        ..Printing::default()
    };
    let code_of = |categories: &[TraceCategory]| {
        let profile = profiled(MEGAMORPHIC, categories, printing, false, |_| {});
        let listings: Vec<(String, Vec<u8>)> = profile
            .listings
            .into_iter()
            .filter_map(|listing| match listing {
                Listing::Code(code) => Some((
                    format!("{} {}", code.body.name, code.tier.name()),
                    code.bytes,
                )),
                _ => None,
            })
            .collect();
        (listings, profile.statistics)
    };
    let (plain, plain_statistics) = code_of(&[]);
    let (profiled, profiled_statistics) = code_of(&[TraceCategory::Profile]);
    assert!(!plain.is_empty(), "the run compiled bodies");
    assert_eq!(plain, profiled);
    assert_eq!(
        (plain_statistics.exits, plain_statistics.leaf_calls),
        (profiled_statistics.exits, profiled_statistics.leaf_calls),
        "and the run is the same"
    );
}

mod support;
#[path = "support/unattended.rs"]
mod unattended;

/// A polymorphic site whose miss entered a slot's getter for one receiver
/// and, at the next send, refuses another's push at the refusing stub its
/// cell names for it: what found the callee without machine code is the
/// refusing stub, never the getter the miss noted at the site before.
const STALE_NOTE: &str = indoc! {"
    class Stale = Object new () (
      class Refusing = () (
        protected doesNotUnderstand: message = (
          ^1.
        )
      )

      class Plain = () (
        public frobnicate = (
          ^2.
        )
      )

      class Slotted = Object new (
        |
          public frobnicate ::= 3.
        |
      ) ()

      public run = (
        |
          refusing = Refusing new.
          plain = Plain new.
          slotted = Slotted new.
          sum ::= 0.
        |
        1 to: 2000 do: [:index |
          | receiver |
          receiver:: plain.
          index = 1 ifTrue: [receiver:: refusing].
          index = 1000 ifTrue: [receiver:: slotted].
          index = 1001 ifTrue: [receiver:: refusing].
          sum:: sum + receiver frobnicate
        ].
        ^sum.
      )
    )
"};

/// A note the miss leaf left at a site for one receiver names no later
/// refusal of another receiver's push there: the cell the send called
/// through says which stub refused it.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_stale_note_names_no_later_refusal() {
    let profile = profile_of(STALE_NOTE, |_| {});
    let counted = counted(&profile.events);
    let refusing: Vec<&Counted<'_>> = counted
        .iter()
        .filter(|counted| {
            matches!(counted.kind, ProfileKind::CallInterpreted(_))
                && counted.receiver == Some("Stale/Refusing")
        })
        .collect();
    assert!(!refusing.is_empty(), "{counted:?}");
    for refused in refusing {
        assert_eq!(
            refused.kind,
            ProfileKind::CallInterpreted(DeclinedStub::Refusing),
            "{counted:?}"
        );
    }
}

/// With a filter, each total is the sum of the `counted` events the
/// filter let through: the bodies it refuses are counted in neither.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_filtered_total_sums_what_was_delivered() {
    let filter = TraceFilter::parse(&["Declining>>run"]).expect("a pattern");
    let profile = profiled_through(
        DECLINING,
        (&[TraceCategory::Profile], filter),
        Printing::default(),
        false,
        |_| {},
    );
    let counted = counted(&profile.events);
    assert!(
        counted
            .iter()
            .any(|counted| counted.body == Some("[] in Declining>>run")),
        "{counted:?}"
    );
    assert!(
        counted.iter().all(|counted| counted
            .body
            .is_none_or(|body| body.contains("Declining>>run"))),
        "{counted:?}"
    );
    assert_eq!(totals(&profile.events), summed(&profile.events));
}

/// A method whose body an install replaces mid-run, after the profile
/// counted at a site of its block, and which a full collection then lets
/// die before the run's end delivers the counts.
const DYING: &str = indoc! {"
    class Dying usingPlatform: platform = Object new (
      |
        platform = platform.
      |
    ) (
      class Subject = Object new () (
        class Refusing = () (
          protected doesNotUnderstand: message = (
            ^1.
          )
        )

        public hot = (
          |
            refusing = Refusing new.
            sum ::= 0.
          |
          1 to: 2000 do: [:index | sum:: sum + refusing frobnicate].
          ^sum.
        )
      )

      public run = (
        |
          ClassMirror = platform mirrors ClassMirror.
          instance = Subject new.
          builder = (ClassMirror reflecting: Subject) mixin declaration asBuilder.
        |
        instance hot.
        builder instanceSide methods addFromSource: 'public hot = (^0)'.
        builder install.
        platform kernel garbageCollect.
        ^instance hot.
      )
    ) : ()
"};

/// The counted block's body dies after the flush that named it and
/// before the run's end delivers its counts: they are delivered by the
/// name the flush gave it, the event about it as about the living one.
// spec: vm.handle.trace-holds-no-handle
#[test]
fn a_dead_body_s_counts_are_delivered_by_its_name() {
    let profile = profiled(
        DYING,
        &[TraceCategory::Profile],
        Printing::default(),
        true,
        |_| {},
    );
    let block = "[] in Dying/Subject>>hot";
    assert!(
        profile.delivered_by_name.iter().any(|name| name == block),
        "the block was delivered by name: {:?}",
        profile.delivered_by_name
    );
    let counted = counted(&profile.events);
    assert!(
        counted.iter().any(|counted| counted.body == Some(block)
            && counted.kind == ProfileKind::CallInterpreted(DeclinedStub::Refusing)
            && counted.count > 0),
        "{counted:?}"
    );
}

/// A loop whose turns each send `once` to the receiver, in a run without
/// machine code: every send the interpreter makes is counted.
const INTERPRETED: &str = indoc! {"
    class Interpreted = Object new () (
      public run = (
        | sum ::= 0. |
        1 to: 300 do: [:index | sum:: sum + self once].
        ^sum.
      )

      once = (
        ^1.
      )
    )
"};

/// The `counted` events of `counted` about `body` whose kind's group is
/// `group`.
fn of_group<'counted, 'event>(
    counted: &'counted [Counted<'event>],
    body: &str,
    group: &str,
) -> Vec<&'counted Counted<'event>> {
    counted
        .iter()
        .filter(|counted| counted.body == Some(body) && counted.kind.group() == group)
        .collect()
}

/// A run the interpreter makes alone counts each of its sends at its site
/// by what the inline cache answered -- the loop's send of `once` a miss
/// at its first turn and a hit at every other -- and each push of the
/// callee's body by its state, which with the JIT off is `jit-off`
/// whatever the JIT's slot says -- the JIT refuses every body it is asked
/// to count then, which would read as the body's own refusal.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn an_interpreted_body_s_sends_are_counted_with_its_state() {
    let profile = profile_of(INTERPRETED, |interpreter| {
        interpreter.set_jit_enabled(false);
    });
    let counted = counted(&profile.events);
    let sends = of_group(&counted, "[] in Interpreted>>run", "interpreted-send");
    let at_once: Vec<&&Counted<'_>> = sends
        .iter()
        .filter(|counted| counted.receiver == Some("Interpreted"))
        .collect();
    let sites: std::collections::BTreeSet<Option<u32>> = at_once
        .iter()
        .map(|counted| counted.program_counter)
        .collect();
    assert_eq!(sites.len(), 1, "one site: {at_once:?}");
    let by_outcome: BTreeMap<String, u64> = at_once
        .iter()
        .map(|counted| (counted.kind.name(), counted.count))
        .collect();
    assert_eq!(
        by_outcome,
        BTreeMap::from([
            (String::from("interpreted-send:hit"), 299),
            (String::from("interpreted-send:miss"), 1),
        ]),
        "{counted:?}"
    );
    let entries: BTreeMap<String, u64> =
        of_group(&counted, "Interpreted>>once", "interpreted-entry")
            .iter()
            .map(|counted| (counted.kind.name(), counted.count))
            .collect();
    assert_eq!(
        entries,
        BTreeMap::from([(ProfileKind::InterpretedEntry(BodyState::JitOff).name(), 300)]),
        "{counted:?}"
    );
    assert_eq!(
        ProfileKind::InterpretedEntry(BodyState::JitOff).name(),
        "interpreted-entry:jit-off"
    );
    assert!(
        counted.iter().all(|counted| matches!(
            counted.kind.group(),
            "interpreted-send" | "interpreted-entry"
        )),
        "nothing ran in machine code: {counted:?}"
    );
    assert_eq!(totals(&profile.events), summed(&profile.events));
}

/// `twice:` warmed into machine code by `warm`, then sent once from
/// `once`, which runs once and so stays interpreted.
const INTO_MACHINE_CODE: &str = indoc! {"
    class IntoMachineCode = Object new () (
      public run = (
        self warm.
        ^self once.
      )

      warm = (
        | sum ::= 0. |
        1 to: 1000 do: [:index | sum:: sum + (self twice: index)].
        ^sum.
      )

      once = (
        ^self twice: 21.
      )

      twice: number = (
        ^number + number
      )
    )
"};

/// An interpreted send whose callee has machine code is counted once, as
/// a call into machine code: neither by its cache's answer beside it nor
/// as an interpreted entry of the callee.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_send_into_machine_code_is_counted_once() {
    let profile = profile_of(INTO_MACHINE_CODE, |_| {});
    let counted = counted(&profile.events);
    let sends = of_group(&counted, "IntoMachineCode>>once", "interpreted-send");
    assert_eq!(sends.len(), 1, "{counted:?}");
    assert_eq!(
        sends[0].kind,
        ProfileKind::InterpretedSend(SendOutcome::MachineCode),
        "{counted:?}"
    );
    assert_eq!(sends[0].kind.name(), "interpreted-send:machine-code");
    assert_eq!(sends[0].count, 1, "{counted:?}");
    assert_eq!(sends[0].receiver, Some("IntoMachineCode"), "{counted:?}");
    let entries = of_group(&counted, "IntoMachineCode>>twice:", "interpreted-entry");
    assert!(
        !entries.is_empty()
            && entries
                .iter()
                .all(|entry| entry.kind == ProfileKind::InterpretedEntry(BodyState::NeverCompiled)),
        "`twice:` is pushed before it is compiled, a compiled one called: {counted:?}"
    );
    assert_eq!(entries[0].kind.name(), "interpreted-entry:never-compiled");
    assert_eq!(totals(&profile.events), summed(&profile.events));
}

/// `twice:` is sent by the evaluations at the breakpoint in `run`, and
/// once by `run` itself past the stop.
const HOVERED: &str = indoc! {"
    class Hovered = Object new () (
      public run = (
        ^self twice: 1
      )

      public twice: number = (
        ^number + number
      )
    )
"};

/// What evaluating `expression` in the stopped frame answers, `checked`
/// as asked, which must be a value: its label.
fn evaluated(remote: &DebugRemote, expression: &str, checked: bool) -> String {
    remote.send(Command::Evaluate {
        frame: 0,
        expression: String::from(expression),
        checked,
    });
    match remote.next_event(Duration::from_secs(10)) {
        Some(Event::Evaluated(Evaluation::Value(value))) => value.label,
        other => panic!("the value of {expression} was expected, not {other:?}"),
    }
}

/// An expression the debugger evaluates at a stop of a run the profile
/// counts is no part of the program's run: neither a checked one -- the
/// editor's hover, which runs in the checked run loop -- nor an unchecked
/// one counts a send or a push, and only the program's own send of
/// `twice:` past the stop is counted.
// spec: vm.machine.tracing-changes-nothing
// spec: vm.activation.evaluation-checked
#[test]
fn a_debugger_evaluation_counts_nothing() {
    let module = ns_syntax::parse(HOVERED).expect("parse");
    let resolved =
        ns_runtime::resolve(module, HOVERED.into(), SourceOrigin::File("test.ns".into()))
            .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    deterministic(&mut interpreter);
    let events = Rc::new(RefCell::new(Vec::new()));
    interpreter.set_trace(
        TraceSettings {
            categories: TraceCategories::default().with(TraceCategory::Profile),
            filter: TraceFilter::everything(),
            printing: Printing::default(),
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(Collector {
            events: Rc::clone(&events),
            listings: Rc::new(RefCell::new(Vec::new())),
        }),
    );
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let remote = interpreter.attach_debugger();
    let stop_at = HOVERED
        .find("^self twice: 1")
        .expect("the stop's statement");
    let line = HOVERED[..stop_at]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    remote.send(Command::SetBreakpoints {
        module: ModuleName::named("Hovered"),
        breakpoints: vec![LineBreakpoint::at_offset(
            u32::try_from(line).expect("a small source"),
        )],
    });
    let agent = std::thread::spawn(move || {
        let next = || {
            remote
                .next_event(Duration::from_secs(10))
                .expect("an event")
        };
        assert!(matches!(next(), Event::Breakpoints { .. }));
        assert!(matches!(next(), Event::Stopped { .. }));
        let checked = evaluated(&remote, "self twice: 21", true);
        let unchecked = evaluated(&remote, "self twice: 4", false);
        remote.send(Command::Continue);
        assert!(matches!(next(), Event::Continued));
        leave_unattended(|command| remote.send(command));
        // Held until the run ended, so that the run does not take the
        // remote's departure for a detach.
        (remote, checked, unchecked)
    });
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let (remote, checked, unchecked) = agent.join().expect("the agent's thread");
    drop(remote);
    assert_eq!((checked.as_str(), unchecked.as_str()), ("42", "8"));
    let events = events.take();
    let counted = counted(&events);
    let entries: u64 = of_group(&counted, "Hovered>>twice:", "interpreted-entry")
        .iter()
        .map(|entry| entry.count)
        .sum();
    assert_eq!(entries, 1, "the program's push alone: {counted:?}");
    let sends: Vec<&Counted<'_>> = counted
        .iter()
        .filter(|counted| {
            counted.kind.group() == "interpreted-send" && counted.receiver == Some("Hovered")
        })
        .collect();
    assert_eq!(sends.len(), 1, "the program's send alone: {counted:?}");
    assert_eq!(sends[0].body, Some("Hovered>>run"), "{counted:?}");
    assert_eq!(sends[0].count, 1, "{counted:?}");
    assert!(
        counted
            .iter()
            .all(|counted| counted.body != Some("(unnamed)")),
        "no evaluation's body: {counted:?}"
    );
}

/// Two sites sending `frobnicate` to the same receiver, the first turn of
/// each a miss of its own site: the global cache holds the pair the first
/// decided when the second first sends it.
const GLOBAL_HIT: &str = indoc! {"
    class GlobalHit = Object new () (
      class Plain = () (
        public frobnicate = (
          ^2.
        )
      )

      public run = (
        |
          plain = Plain new.
          sum ::= 0.
        |
        1 to: 3 do: [:index |
          sum:: sum + plain frobnicate.
          sum:: sum + plain frobnicate
        ].
        ^sum.
      )
    )
"};

/// A monomorphic site whose first send finds its pair in the global cache
/// counts a `global-hit`, never a `polymorphic-hit`: its own entry holds
/// the pair from then on.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn a_global_cache_answer_is_counted_as_its_own() {
    let profile = profile_of(GLOBAL_HIT, |interpreter| {
        interpreter.set_jit_enabled(false);
    });
    let counted = counted(&profile.events);
    let sends = of_group(&counted, "[] in GlobalHit>>run", "interpreted-send");
    let mut sites: BTreeMap<u32, BTreeMap<String, u64>> = BTreeMap::new();
    for send in sends
        .iter()
        .filter(|counted| counted.receiver == Some("GlobalHit/Plain"))
    {
        *sites
            .entry(send.program_counter.expect("a send's site"))
            .or_default()
            .entry(send.kind.name())
            .or_insert(0) += send.count;
    }
    let outcomes: Vec<&BTreeMap<String, u64>> = sites.values().collect();
    assert_eq!(
        outcomes,
        vec![
            &BTreeMap::from([
                (String::from("interpreted-send:hit"), 2),
                (String::from("interpreted-send:miss"), 1),
            ]),
            &BTreeMap::from([
                (String::from("interpreted-send:global-hit"), 1),
                (String::from("interpreted-send:hit"), 2),
            ]),
        ],
        "{counted:?}"
    );
    assert_eq!(
        ProfileKind::InterpretedSend(SendOutcome::GlobalHit).name(),
        "interpreted-send:global-hit"
    );
}

/// A loop whose first statement a conditioned breakpoint stands at,
/// sending `probe:` in its condition, and whose second a logpoint stands
/// at, sending `logged:` in its message: only the condition's and the
/// message's evaluations send those two.
const CONDITIONED: &str = indoc! {"
    class Conditioned = Object new () (
      public run = (
        | sum ::= 0. |
        1 to: 5 do: [:index |
          sum:: sum + (self step: index).
          sum:: sum + (self step: index)
        ].
        ^sum
      )

      public step: number = (
        ^number
      )

      public probe: number = (
        ^number
      )

      public logged: number = (
        ^number
      )
    )
"};

/// The offset of the start of the `occurrence`th line of `source` that
/// holds `text`, the first being 0.
fn line_of(source: &str, text: &str, occurrence: usize) -> u32 {
    let (found, _) = source
        .match_indices(text)
        .nth(occurrence)
        .unwrap_or_else(|| panic!("the source holds {text}"));
    let start = source[..found].rfind('\n').map_or(0, |newline| newline + 1);
    u32::try_from(start).expect("a small source")
}

/// A breakpoint's condition and a logpoint's message are evaluated as the
/// debugger evaluates any expression, and are no part of the program's
/// run: their sends of `probe:` and `logged:` and the pushes they make
/// are not counted, while the program's own sends of `step:` around them
/// are. The condition holds at the fifth turn, whose stop shows it ran.
/// With the JIT on, so that an evaluation's calls into machine code and
/// its leaves count nothing either.
// spec: vm.machine.tracing-changes-nothing
// spec: vm.activation.evaluation-checked
#[test]
fn a_breakpoint_s_condition_and_a_logpoint_s_message_count_nothing() {
    let module = ns_syntax::parse(CONDITIONED).expect("parse");
    let resolved = ns_runtime::resolve(
        module,
        CONDITIONED.into(),
        SourceOrigin::File("test.ns".into()),
    )
    .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    deterministic(&mut interpreter);
    let events = Rc::new(RefCell::new(Vec::new()));
    interpreter.set_trace(
        TraceSettings {
            categories: TraceCategories::default().with(TraceCategory::Profile),
            filter: TraceFilter::everything(),
            printing: Printing::default(),
            print_filter: TraceFilter::everything(),
            describe_bodies: false,
        },
        Box::new(Collector {
            events: Rc::clone(&events),
            listings: Rc::new(RefCell::new(Vec::new())),
        }),
    );
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let remote = interpreter.attach_debugger();
    let statement = "sum:: sum + (self step: index)";
    remote.send(Command::SetBreakpoints {
        module: ModuleName::named("Conditioned"),
        breakpoints: vec![
            LineBreakpoint {
                condition: Some(String::from("(self probe: index) = 5")),
                ..LineBreakpoint::at_offset(line_of(CONDITIONED, statement, 0))
            },
            LineBreakpoint {
                log: Some(vec![
                    LogPart::Text(String::from("turn ")),
                    LogPart::Expression(String::from("self logged: index")),
                ]),
                ..LineBreakpoint::at_offset(line_of(CONDITIONED, statement, 1))
            },
        ],
    });
    let agent = std::thread::spawn(move || {
        let mut logged = Vec::new();
        let mut stops = 0;
        while logged.len() < 5 {
            match remote.next_event(Duration::from_secs(10)) {
                Some(Event::Breakpoints { .. } | Event::Continued) => {}
                Some(Event::Logged { text, .. }) => logged.push(text),
                Some(Event::Stopped { .. }) => {
                    stops += 1;
                    remote.send(Command::Continue);
                }
                other => panic!("an event of the run was expected, not {other:?}"),
            }
        }
        leave_unattended(|command| remote.send(command));
        // Held until the run ended, so that the run does not take the
        // remote's departure for a detach.
        (remote, logged, stops)
    });
    expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    let (remote, logged, stops) = agent.join().expect("the agent's thread");
    drop(remote);
    assert_eq!(stops, 1, "the condition held at the fifth turn alone");
    assert_eq!(
        logged,
        ["turn 1", "turn 2", "turn 3", "turn 4", "turn 5"],
        "the message was evaluated at every turn"
    );
    let events = events.take();
    let counted = counted(&events);
    for evaluated in ["Conditioned>>probe:", "Conditioned>>logged:"] {
        assert!(
            counted
                .iter()
                .all(|counted| counted.body != Some(evaluated)),
            "{evaluated} is pushed by an evaluation alone: {counted:?}"
        );
    }
    assert!(
        counted
            .iter()
            .all(|counted| counted.body != Some("(unnamed)")),
        "no evaluation's body: {counted:?}"
    );
    // The loop's block runs interpreted throughout, its body patched by
    // the two breakpoints, so that each of its sends of `step:` is
    // counted, whether `step:` was pushed or called in machine code.
    let sends: u64 = of_group(&counted, "[] in Conditioned>>run", "interpreted-send")
        .iter()
        .filter(|counted| counted.receiver == Some("Conditioned"))
        .map(|counted| counted.count)
        .sum();
    assert_eq!(sends, 10, "the program's sends of `step:`: {counted:?}");
}

/// Two runs of one program deliver the same events in the same order:
/// counts tied across bodies come out in the order the bodies were first
/// counted at, never in a hash table's.
// spec: vm.machine.tracing-changes-nothing
#[test]
fn two_runs_deliver_alike() {
    // `TWO_APPLICATIONS` interpreted alone, so that both applications'
    // sends are counted alike at every site.
    for (source, jit) in [(MEGAMORPHIC, true), (TWO_APPLICATIONS, false)] {
        let delivered = || {
            profile_of(source, |interpreter| interpreter.set_jit_enabled(jit))
                .events
                .into_iter()
                .filter(|event| event.category == TraceCategory::Profile)
                .map(|event| format!("{event:?}"))
                .collect::<Vec<_>>()
        };
        let first = delivered();
        assert!(first.len() > 10, "{first:?}");
        for _ in 0..5 {
            assert_eq!(first, delivered());
        }
    }
}

/// `Cell`, applied over `Narrow` and over `Wide`: two applications of one
/// class, which a delivery names alike, sent to as often at each of six
/// sites of one block, so that their counts tie on everything a delivery
/// names.
const TWO_APPLICATIONS: &str = indoc! {"
    class TwoApplications = Object new () (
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
            ^1.
          )
        )
      )

      public run = (
        |
          cells = {(Box on: Narrow) Cell new. (Box on: Wide) Cell new}.
          sum ::= 0.
        |
        1 to: 3 do: [:round |
          cells do: [:cell |
            sum:: sum + cell step + cell step + cell step + cell step + cell step + cell step
          ]
        ].
        ^sum.
      )
    )
"};

/// A private nested class's accessor sent from a loop, at depth 0 by the
/// implicit receiver: §5.9's private send, whose cell compares N's
/// application, not the receiver's.
const PRIVATE_NESTED_CLASS: &str = indoc! {"
    class PrivateNested = Object new () (
      private class Point x: initialX y: initialY = Object new (
        |
          public x = initialX.
          public y = initialY.
        |
      ) ()

      public twice = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + (Point x: 1 y: 2) y].
        ^sum.
      )

      public run = (
        ^self twice + self twice.
      )
    )
"};

/// A nested class reached through `super` from a subclass's method,
/// sent from a loop.
const SUPER_NESTED_CLASS: &str = indoc! {"
    class SuperNested = Object new () (
      class Base = Object new () (
        class Inner = Object new () (
          public value = (
            ^2.
          )
        )
      )

      class Derived = Base new () (
        public twice = (
          | sum ::= 0. |
          1 to: 2000 do: [:index | sum:: sum + super Inner new value].
          ^sum.
        )
      )

      public run = (
        | derived = Derived new. |
        ^derived twice + derived twice.
      )
    )
"};

/// The bodies the compile trace of `profile` says were abandoned, by name.
fn abandoned(profile: &Profiled) -> Vec<String> {
    profile
        .events
        .iter()
        .filter(|event| matches!(event.kind, TraceEventKind::Abandoned { .. }))
        .map(|event| {
            event
                .body
                .as_ref()
                .map_or_else(String::new, |body| body.name.clone())
        })
        .collect()
}

/// What `source` refused through the refusing stub and abandoned, with
/// the profile and the compile trace on.
fn refused_and_abandoned(source: &str) -> (Vec<String>, Vec<String>) {
    refused_and_abandoned_in(&profiled_with_compiles(source))
}

/// `source` profiled with the compile trace beside the profile.
fn profiled_with_compiles(source: &str) -> Profiled {
    profiled(
        source,
        &[TraceCategory::Profile, TraceCategory::Compile],
        Printing::default(),
        false,
        |_| {},
    )
}

/// What `profile` refused through the refusing stub and abandoned.
fn refused_and_abandoned_in(profile: &Profiled) -> (Vec<String>, Vec<String>) {
    let refused = counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind == ProfileKind::PushRefused(DeclinedStub::Refusing))
        .map(|counted| format!("{counted:?}"))
        .collect();
    (refused, abandoned(profile))
}

/// A private nested class's accessor runs in machine code: its cell
/// names the guarded nested-class stub, which answers the class the
/// receiver's hidden slot holds, so that no call of it is refused and the
/// loop that sends it is never abandoned.
// spec: vm.machine.stub-acts-as-interpreter
#[test]
fn a_private_nested_class_s_accessor_runs_in_machine_code() {
    let (refused, abandoned) = refused_and_abandoned(PRIVATE_NESTED_CLASS);
    assert!(refused.is_empty(), "refused: {refused:?}");
    assert!(abandoned.is_empty(), "abandoned: {abandoned:?}");
}

/// A nested class reached through `super` runs in machine code as a
/// private one does: the stub compares the guard of the running class's
/// instances the entry recorded.
// spec: vm.machine.stub-acts-as-interpreter
#[test]
fn a_super_chain_nested_class_runs_in_machine_code() {
    let (refused, abandoned) = refused_and_abandoned(SUPER_NESTED_CLASS);
    assert!(refused.is_empty(), "refused: {refused:?}");
    assert!(abandoned.is_empty(), "abandoned: {abandoned:?}");
}

/// `source`'s `run` answered with the JIT on or off, every stress mode
/// off as `deterministic` leaves them, as a `SmallInteger`.
fn run_answer(source: &str, jit: bool) -> i64 {
    let module = ns_syntax::parse(source).expect("parse");
    let resolved = ns_runtime::resolve(module, source.into(), SourceOrigin::File("test.ns".into()))
        .expect("resolve");
    let mut interpreter = Interpreter::bootstrap();
    deterministic(&mut interpreter);
    interpreter.set_jit_enabled(jit);
    let class = interpreter.load_module(&resolved);
    let instance = expect_ok(interpreter.instantiate(&class, &[]), "instantiate");
    let answer = expect_ok(
        interpreter.send(&instance, Symbol::intern("run"), &[]),
        "run",
    );
    interpreter.enter(|mutator| match mutator.fetch(&answer).kind() {
        ns_runtime::ValueKind::SmallInteger(value) => value,
        _ => panic!("expected a SmallInteger from `run`"),
    })
}

/// The leaf stub's `act` calls of `profile`, summed.
fn act_calls(profile: &Profiled) -> u64 {
    counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind == ProfileKind::Act)
        .map(|counted| counted.count)
        .sum()
}

/// `Derived>>values:`'s `super Inner` warmed on a `Derived`, then run on a
/// `MoreDerived`, whose guard is not the running class's instances' the
/// entry recorded.
const SUPER_NESTED_CLASS_ON_A_SUBCLASS: &str = indoc! {"
    class SuperNestedOnASubclass = Object new () (
      class Base = Object new () (
        class Inner = Object new () (
          public value = (
            ^2.
          )
        )
      )

      class Derived = Base new () (
        public values: count = (
          | sum ::= 0. |
          1 to: count do: [:index | sum:: sum + super Inner new value].
          ^sum.
        )
      )

      class MoreDerived = Derived new () ()

      public run = (
        |
          derived = Derived new.
          moreDerived = MoreDerived new.
        |
        ^(derived values: 2000) + (moreDerived values: 2000) + (moreDerived values: 2000).
      )
    )
"};

/// A receiver the recorded guard does not admit -- a subclass's instance
/// at a `super` site whose entry recorded the running class's instances
/// -- is sent by the guarded stub through the leaf stub, whose `act`
/// answers the class the interpreter's lookup finds, never the cached
/// field: the run answers what it answers interpreted, nothing is
/// refused through the refusing stub, and `act` is called.
// spec: vm.machine.stub-acts-as-interpreter
// spec: vm.dispatch.slot-guard-checked
#[test]
fn a_receiver_the_recorded_guard_does_not_admit_goes_through_act() {
    let profile = profiled_with_compiles(SUPER_NESTED_CLASS_ON_A_SUBCLASS);
    let (refused, abandoned) = refused_and_abandoned_in(&profile);
    assert!(refused.is_empty(), "refused: {refused:?}");
    assert!(abandoned.is_empty(), "abandoned: {abandoned:?}");
    assert!(
        act_calls(&profile) > 1000,
        "the subclass's sends go through act: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(SUPER_NESTED_CLASS_ON_A_SUBCLASS, false);
    assert_eq!(interpreted, 12000);
    assert_eq!(
        run_answer(SUPER_NESTED_CLASS_ON_A_SUBCLASS, true),
        interpreted
    );
}

/// `Holder` with seventy slots before its public nested class, whose
/// hidden slot lies past the `NESTED_CLASS_STUBS` stubs.
fn many_slots_source() -> String {
    let slots: String = (0..70)
        .map(|index| format!("    public slot{index} ::= {index}.\n"))
        .collect();
    formatdoc! {"
        class ManySlots = Object new () (
          public class Holder = Object new (
            |
        {slots}    |
          ) (
            public class Inner = Object new () (
              public value = (
                ^3.
              )
            )
          )

          public run = (
            |
              holder = Holder new.
              sum ::= 0.
            |
            1 to: 2000 do: [:index | sum:: sum + holder Inner new value].
            ^sum.
          )
        )
    "}
}

/// A public nested class's accessor whose hidden slot lies past the
/// stubs' runs through the leaf stub, as a private one's does, rather
/// than refusing every call.
// spec: vm.machine.stub-acts-as-interpreter
#[test]
fn a_public_nested_class_past_the_stubs_runs_through_act() {
    let source = many_slots_source();
    let profile = profiled_with_compiles(&source);
    let (refused, abandoned) = refused_and_abandoned_in(&profile);
    assert!(refused.is_empty(), "refused: {refused:?}");
    assert!(abandoned.is_empty(), "abandoned: {abandoned:?}");
    assert!(
        act_calls(&profile) >= 1000,
        "the accessor's sends go through act: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(&source, false);
    assert_eq!(interpreted, 6000);
    assert_eq!(run_answer(&source, true), interpreted);
}

/// `nil == value` and `nil = value` over `nil`, a `SmallInteger` and an
/// object, two thousand turns: `Value>>==` sends `=`, and `Value>>=`'s
/// fast path is the row `value:sameAs:ifFail:`.
const NIL_COMPARED: &str = indoc! {"
    class NilCompared = Object new () (
      class Thing = Object new () ()

      same: value = (
        | count ::= 0. |
        (nil == value) ifTrue: [count:: count + 1].
        (nil = value) ifTrue: [count:: count + 2].
        ^count.
      )

      public run = (
        |
          thing = Thing new.
          sum ::= 0.
        |
        1 to: 2000 do: [:index | sum:: sum + (same: nil) + (same: 3) + (same: thing)].
        ^sum.
      )
    )
"};

/// Splay's `Leaf`, instantiated two thousand times: its factory's
/// initialization enters `Leaf`'s initializer, whose superclass
/// initialization passes `Object` and `Top` to the chain's top.
const LEAVES_MADE: &str = indoc! {"
    class LeavesMade = Object new () (
      class Leaf withTag: t = (| public tag = t. |) ()

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + (Leaf withTag: index) tag].
        ^sum
      )
    )
"};

/// The initializer leaf's calls `profile` counted.
fn initializer_calls(profile: &Profiled) -> u64 {
    counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind == ProfileKind::Initializer)
        .map(|counted| counted.count)
        .sum()
}

/// An instantiation in a loop runs in machine code: the factory's
/// initialization and the initializer's superclass initialization each
/// hit their cell, so that the initializer leaf is called only before
/// the cells are filled and the bodies compiled.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_in_a_loop_calls_no_initializer_leaf() {
    let profile = profile_of(LEAVES_MADE, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(LEAVES_MADE, false);
    assert_eq!(interpreted, 2000 * 2001 / 2);
    assert_eq!(run_answer(LEAVES_MADE, true), interpreted);
}

/// A class whose `<:` clause adds a level, instantiated two thousand
/// times: the added level shares its application with the class its
/// clause names, which is irregular, so that every cell of the chain
/// records the level and machine code reads it again at every hit.
const APPLIED_LEVELS_MADE: &str = indoc! {"
    class AppliedLevelsMade = Object new () (
      class Marker withTag: aTag = Object new (| public tag = aTag. |) ()

      class Tagged label: aLabel = Object new <: Marker withTag: aLabel () ()

      public run = (
        | sum ::= 0. |
        Marker withTag: 0.
        1 to: 2000 do: [:index | sum:: sum + (Tagged label: index) tag].
        ^sum
      )
    )
"};

/// A subclass of a class whose `<:` clause adds a level, instantiated two
/// thousand times: its superclass initialization's cell records the
/// added level below its start.
const SUBCLASSES_OF_APPLIED_LEVELS_MADE: &str = indoc! {"
    class SubclassesOfAppliedLevelsMade = Object new () (
      class Marker withTag: aTag = Object new (| public tag = aTag. |) ()

      class Tagged label: aLabel = Object new <: Marker withTag: aLabel () ()

      class Subtagged number: aNumber = Tagged label: aNumber (| public number = aNumber. |) ()

      public run = (
        | sum ::= 0. |
        Marker withTag: 0.
        1 to: 2000 do: [:index | sum:: sum + (Subtagged number: index) tag].
        ^sum
      )
    )
"};

/// A program's subclass of `Array`, instantiated two thousand times:
/// `Array`'s chain holds the level its `Collection <: IndexedCollection`
/// adds, whose application `IndexedCollection`'s class object shares.
const ARRAY_SUBCLASSES_MADE: &str = indoc! {"
    class ArraySubclassesMade = Object new () (
      class Row tagged: aTag = Array new (| public tag = aTag. |) ()

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + (Row tagged: index) tag].
        ^sum
      )
    )
"};

/// An instantiation of a class whose `<:` clause adds a level, in a loop,
/// runs in machine code: the cells of its factory, its superclass
/// initialization and its applied level record the level, which machine
/// code reads again inline, so that the initializer leaf is called only
/// before the cells are filled and the bodies compiled.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_over_an_applied_level_in_a_loop_calls_no_initializer_leaf() {
    let profile = profile_of(APPLIED_LEVELS_MADE, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(APPLIED_LEVELS_MADE, false);
    assert_eq!(interpreted, 2000 * 2001 / 2);
    assert_eq!(run_answer(APPLIED_LEVELS_MADE, true), interpreted);
}

/// The same for a subclass of such a class, whose superclass
/// initialization's start is the class over the applied level.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_of_a_subclass_over_an_applied_level_calls_no_initializer_leaf() {
    let profile = profile_of(SUBCLASSES_OF_APPLIED_LEVELS_MADE, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(SUBCLASSES_OF_APPLIED_LEVELS_MADE, false);
    assert_eq!(interpreted, 2000 * 2001 / 2);
    assert_eq!(
        run_answer(SUBCLASSES_OF_APPLIED_LEVELS_MADE, true),
        interpreted
    );
}

/// The same for a program's subclass of `Array`.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_of_an_array_subclass_in_a_loop_calls_no_initializer_leaf() {
    let profile = profile_of(ARRAY_SUBCLASSES_MADE, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(ARRAY_SUBCLASSES_MADE, false);
    assert_eq!(interpreted, 2000 * 2001 / 2);
    assert_eq!(run_answer(ARRAY_SUBCLASSES_MADE, true), interpreted);
}

/// Nine `<:` clauses over three declarations, each level adding a slot:
/// `Z new` enters `Z`'s own initializer, and each applied level's own
/// part is entered at the level its clause added, so that every record
/// holds the levels up to the one it enters and that level's own clause
/// levels, whose checks it verifies -- three, or the applied level alone
/// -- however many lie above.
const NINE_CLAUSES_MADE: &str = indoc! {"
    class NineClausesMade = Object new () (
      class A = Object new (| public a ::= 1. |) ()
      class M1 = Object new (| public m1 ::= 2. |) ()
      class M2 = Object new (| public m2 ::= 2. |) ()
      class M3 = Object new (| public m3 ::= 2. |) ()
      class M4 = Object new (| public m4 ::= 2. |) ()
      class M5 = Object new (| public m5 ::= 2. |) ()
      class M6 = Object new (| public m6 ::= 2. |) ()
      class M7 = Object new (| public m7 ::= 2. |) ()
      class M8 = Object new (| public m8 ::= 2. |) ()
      class M9 = Object new (| public m9 ::= 2. |) ()
      class X = A new <: M1 new <: M2 new <: M3 new (| public x ::= 3. |) ()
      class Y = X new <: M4 new <: M5 new <: M6 new (| public y ::= 3. |) ()
      class Z = Y new <: M7 new <: M8 new <: M9 new (| public z ::= 3. |) ()

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + Z new z].
        ^sum
      )
    )
"};

/// An instantiation of a class over nine `<:` clauses, in a loop, runs in
/// machine code: every initializer invocation of the chain hits its cell
/// inline, the start's application compared and the irregular levels up
/// to the entered one read again, so that the initializer leaf is called
/// only before the cells are filled and the bodies compiled.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_over_nine_clauses_in_a_loop_calls_no_initializer_leaf() {
    let profile = profile_of(NINE_CLAUSES_MADE, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 100,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(NINE_CLAUSES_MADE, false);
    assert_eq!(interpreted, 6000);
    assert_eq!(run_answer(NINE_CLAUSES_MADE, true), interpreted);
}

/// T8's shape: eight `<:` clauses over three declarations, each level
/// adding a slot.
const EIGHT_CLAUSES_MADE: &str = indoc! {"
    class EightClausesMade = Object new () (
      class A = Object new (| public a ::= 1. |) ()
      class M1 = Object new (| public m1 ::= 2. |) ()
      class M2 = Object new (| public m2 ::= 2. |) ()
      class M3 = Object new (| public m3 ::= 2. |) ()
      class M4 = Object new (| public m4 ::= 2. |) ()
      class M5 = Object new (| public m5 ::= 2. |) ()
      class M6 = Object new (| public m6 ::= 2. |) ()
      class M7 = Object new (| public m7 ::= 2. |) ()
      class M8 = Object new (| public m8 ::= 2. |) ()
      class X = A new <: M1 new <: M2 new <: M3 new (| public x ::= 3. |) ()
      class Y = X new <: M4 new <: M5 new <: M6 new (| public y ::= 3. |) ()
      class Z = Y new <: M7 new <: M8 new (| public z ::= 3. |) ()

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + Z new z].
        ^sum
      )
    )
"};

/// An instantiation over eight or nine `<:` clauses, in a loop, runs no
/// `CheckAppliedClause` in machine code: the record of each invocation
/// that enters a full initializer verified its checks, and the body's
/// prologue goes on past them, so that the step leaf, which runs each
/// check machine code runs, is called only
/// before the cells are filled and the bodies compiled, where it was
/// called once per clause per `new`.
// spec: vm.dispatch.clause-checks-skipped-only-when-verified
#[test]
fn an_instantiation_over_eight_or_nine_clauses_runs_no_clause_check_in_machine_code() {
    for (source, expected) in [(EIGHT_CLAUSES_MADE, 6000), (NINE_CLAUSES_MADE, 6000)] {
        let profile = profile_of(source, |_| {});
        let calls = step_calls(&profile);
        assert!(
            calls < 100,
            "the step leaf was called {calls} times: {:?}",
            counted(&profile.events)
        );
        assert_eq!(run_answer(source, false), expected);
        assert_eq!(run_answer(source, true), expected);
    }
}

/// A chain of `depth` subclasses, each adding a slot, the deepest made
/// `iterations` times.
fn subclass_chain(depth: usize, iterations: usize) -> String {
    let classes = (0..depth)
        .map(|level| match level.checked_sub(1) {
            None => "  class C0 = Object new (| public s0 ::= 0. |) ()".to_owned(),
            Some(previous) => {
                format!("  class C{level} = C{previous} new (| public s{level} ::= {level}. |) ()")
            }
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    let last = depth - 1;
    formatdoc! {"
        class Chain = Object new () (
        {classes}
          public run = (
            | sum ::= 0. |
            1 to: {iterations} do: [:index | sum:: sum + C{last} new s{last}].
            ^sum
          )
        )
    "}
}

/// The own-slots leaf's calls `profile` counted.
fn own_slots_calls(profile: &Profiled) -> u64 {
    counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind == ProfileKind::OwnSlots)
        .map(|counted| counted.count)
        .sum()
}

/// An instantiation of a class twenty or forty subclasses deep, over
/// eight `<:` clauses, or a thousand subclasses deep, calls no own-slots
/// leaf per `new` in machine code: each inherited level's initializer is
/// entered on a receiver whose own class is another, and its prologue
/// records the receiver's guard from the receiver's application's
/// display -- its primary display for the levels at the first
/// thirty-two depths, a walk of jump pointers for the deeper ones -- where it once
/// left the first own-slot access to the leaf, a call per inherited level
/// per `new`.
// spec: vm.dispatch.class-chain-is-application-chain
// spec: vm.machine.own-slot-access-guarded
#[test]
fn an_instantiation_of_a_deep_chain_calls_no_own_slots_leaf() {
    let twenty = subclass_chain(20, 2000);
    let forty = subclass_chain(40, 2000);
    let thousand = subclass_chain(1001, 40);
    for (source, expected, bound) in [
        (twenty.as_str(), 38_000, 100),
        (forty.as_str(), 78_000, 200),
        (EIGHT_CLAUSES_MADE, 6000, 100),
        (thousand.as_str(), 40_000, 5000),
    ] {
        let profile = profile_of(source, |_| {});
        let calls = own_slots_calls(&profile);
        assert!(
            calls < bound,
            "the own-slots leaf was called {calls} times: {:?}",
            counted(&profile.events)
        );
        assert_eq!(run_answer(source, false), expected);
        assert_eq!(run_answer(source, true), expected);
    }
}

/// A class over forty `<:` clauses, no level of which runs code: `X new`
/// passes the whole chain to its top, every clause's level read again.
fn forty_clauses_passed() -> String {
    let mixins: String = (1..=40)
        .map(|number| format!("  class M{number} = Object new () ()\n"))
        .collect();
    let clauses: String = (1..=40)
        .map(|number| format!(" <: M{number} new"))
        .collect();
    formatdoc! {"
        class FortyClausesPassed = Object new () (
        {mixins}  class X = Object new{clauses} () ()

          public run = (
            | count ::= 0. |
            1 to: 2000 do: [:index | X new == nil ifFalse: [count:: count + 1]].
            ^count
          )
        )
    "}
}

/// A pass over forty irregular levels runs in machine code: the cell's
/// walk holds all forty, which machine code reads again inline, so that
/// the initializer leaf is called only before the cell is filled.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn a_pass_over_forty_clauses_in_a_loop_calls_no_initializer_leaf() {
    let source = forty_clauses_passed();
    let profile = profile_of(&source, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(&source, false);
    assert_eq!(interpreted, 2000);
    assert_eq!(run_answer(&source, true), interpreted);
}

/// A nested class whose superclass is its enclosing object's slot, over
/// the first `width` of five bases, the enclosing objects taken in turn:
/// each of its initializer invocations starts at as many applications.
fn nested_over_bases(width: usize) -> String {
    formatdoc! {"
        class NestedOverBases = Object new () (
          class B1 = Object new (| public b ::= 1. |) ()
          class B2 = Object new (| public b ::= 2. |) ()
          class B3 = Object new (| public b ::= 3. |) ()
          class B4 = Object new (| public b ::= 4. |) ()
          class B5 = Object new (| public b ::= 5. |) ()
          class Outer withBase: aBase = Object new (| public base = aBase. |) (
            class N = base new (| public n ::= 1. |) ()

            public make = (
              ^N new b
            )
          )

          public run = (
            |
              bases = {{B1. B2. B3. B4. B5}}.
              outers = Array new: {width}.
              sum ::= 0.
            |
            1 to: {width} do: [:index | outers at: index put: (Outer withBase: (bases at: index))].
            1 to: 2000 do: [:index | sum:: sum + (outers at: (index rem: {width}) + 1) make].
            ^sum
          )
        )
    "}
}

/// The sum `nested_over_bases(width)`'s `run` answers: the `b` of the
/// base each turn takes, its number.
fn bases_sum(width: i64) -> i64 {
    (1..=2000).map(|index| index % width + 1).sum()
}

/// A nested class over two and over three bases taken in turn runs in
/// machine code: each initializer cell holds a record for each base's
/// application, compared in order, so that the initializer leaf is
/// called only before the cells are filled and the bodies compiled.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_over_alternating_bases_calls_no_initializer_leaf() {
    for width in [2u8, 3] {
        let source = nested_over_bases(usize::from(width));
        let profile = profile_of(&source, |_| {});
        let calls = initializer_calls(&profile);
        assert!(
            calls < 50,
            "over {width} bases the leaf was called {calls} times: {:?}",
            counted(&profile.events)
        );
        let interpreted = run_answer(&source, false);
        assert_eq!(interpreted, bases_sum(i64::from(width)));
        assert_eq!(run_answer(&source, true), interpreted);
    }
}

/// Over five bases, more than a cell holds records for, the cells turn
/// megamorphic, as a send's site does past its polymorphic block: every
/// invocation is decided by the initializer leaf, none overwrites a
/// record, and the answer is the interpreter's.
// spec: vm.dispatch.cache-records-lookup
#[test]
fn an_instantiation_over_more_bases_than_a_cell_holds_is_decided_every_time() {
    let source = nested_over_bases(5);
    let profile = profile_of(&source, |_| {});
    let calls = initializer_calls(&profile);
    assert!(
        calls >= 2 * 2000 - 100,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(&source, false);
    assert_eq!(interpreted, bases_sum(5));
    assert_eq!(run_answer(&source, true), interpreted);
}

/// The calls of the row `selector`'s mirror method leaf `profile` counted.
fn mirror_method_calls(profile: &Profiled, selector: &str) -> u64 {
    let name = format!("mirror-method:{selector}");
    counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind.name() == name)
        .map(|counted| counted.count)
        .sum()
}

/// `nil` compared in a loop runs in machine code: the row's stub answers
/// for a `nil` receiver and an argument that is no future and no instance
/// of `UndefinedObject` but `nil` itself, so that the mirror method leaf
/// is called only before the loop's bodies are compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn nil_compared_in_a_loop_calls_no_leaf() {
    let profile = profile_of(NIL_COMPARED, |_| {});
    let calls = mirror_method_calls(&profile, "value:sameAs:ifFail:");
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(NIL_COMPARED, false);
    assert_eq!(interpreted, 6000);
    assert_eq!(run_answer(NIL_COMPARED, true), interpreted);
}

/// Objects compared by `==` and symbols by `=`, two thousand turns:
/// `Object>>==`'s fast path is the row `object:identicalTo:ifFail:`, and
/// `Symbol>>=`'s the row `symbol:equals:ifFail:`.
const IDENTITY_AND_SYMBOLS_COMPARED: &str = indoc! {"
    class IdentityAndSymbolsCompared = Object new () (
      class Thing = Object new () ()

      identical: left to: right = (
        ^left == right.
      )

      symbol: left equals: right = (
        ^left = right.
      )

      compare: thing with: other = (
        | count ::= 0. |
        (identical: thing to: thing) ifTrue: [count:: count + 1].
        (identical: thing to: other) ifTrue: [count:: count + 2].
        (identical: thing to: 3) ifTrue: [count:: count + 4].
        (symbol: #forward equals: #forward) ifTrue: [count:: count + 8].
        (symbol: #forward equals: #backward) ifTrue: [count:: count + 16].
        (symbol: #forward equals: 'forward') ifTrue: [count:: count + 32].
        (symbol: #forward equals: nil) ifTrue: [count:: count + 64].
        ^count.
      )

      public run = (
        |
          thing = Thing new.
          other = Thing new.
          sum ::= 0.
        |
        1 to: 2000 do: [:index | sum:: sum + (compare: thing with: other)].
        ^sum.
      )
    )
"};

/// Objects compared by `==` and symbols by `=` in a loop run in machine
/// code: the rows' stubs answer for every argument that is no future, so
/// that neither mirror method leaf is called after the loop's bodies are
/// compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn identity_and_symbol_equality_call_no_leaf() {
    let profile = profile_of(IDENTITY_AND_SYMBOLS_COMPARED, |_| {});
    for selector in ["object:identicalTo:ifFail:", "symbol:equals:ifFail:"] {
        let calls = mirror_method_calls(&profile, selector);
        assert!(
            calls < 50,
            "the leaf of {selector} was called {calls} times: {:?}",
            counted(&profile.events)
        );
    }
    let interpreted = run_answer(IDENTITY_AND_SYMBOLS_COMPARED, false);
    assert_eq!(interpreted, 18000);
    assert_eq!(run_answer(IDENTITY_AND_SYMBOLS_COMPARED, true), interpreted);
}

/// An Array's, a String's and a Symbol's sizes and a String's elements,
/// a byte string's and one of code points above 255, two thousand turns:
/// `Array>>size`'s fast path is the row `collectionSize:ifFail:`,
/// `String>>size`'s `stringSize:ifFail:` and `String>>at:`'s
/// `string:at:ifFail:`.
const SIZES_AND_STRING_ELEMENTS: &str = indoc! {"
    class SizesAndStringElements = Object new () (
      sizeOf: collection = (
        ^collection size.
      )

      element: index of: text = (
        ^text at: index.
      )

      measure: array text: text wide: wide = (
        ^(sizeOf: array)
            + (sizeOf: text)
            + (sizeOf: wide)
            + (sizeOf: #forward)
            + (element: 1 of: text)
            + (element: 7 of: text)
            + (element: 1 of: wide)
            + (element: 3 of: wide)
            + (element: 2 of: #forward).
      )

      public run = (
        |
          array = Array new: 5.
          text = 'forward'.
          wide = 'ΩmΣ'.
          sum ::= 0.
        |
        1 to: 2000 do: [:index | sum:: sum + (measure: array text: text wide: wide)].
        ^sum.
      )
    )
"};

/// An Array's, a String's and a Symbol's sizes and a String's elements
/// read in a loop run in machine code: the rows' stubs answer for every
/// receiver of the row's format and every index in range, so that no
/// mirror method leaf is called after the loop's bodies are compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn sizes_and_string_elements_call_no_leaf() {
    let profile = profile_of(SIZES_AND_STRING_ELEMENTS, |_| {});
    for selector in [
        "collectionSize:ifFail:",
        "stringSize:ifFail:",
        "string:at:ifFail:",
    ] {
        let calls = mirror_method_calls(&profile, selector);
        assert!(
            calls < 50,
            "the leaf of {selector} was called {calls} times: {:?}",
            counted(&profile.events)
        );
    }
    let interpreted = run_answer(SIZES_AND_STRING_ELEMENTS, false);
    // 5 + 7 + 3 + 7 + $f + $d + Ω + Σ + $o, two thousand times.
    assert_eq!(
        interpreted,
        2000 * (5 + 7 + 3 + 7 + 102 + 100 + 937 + 931 + 111)
    );
    assert_eq!(run_answer(SIZES_AND_STRING_ELEMENTS, true), interpreted);
}

/// `Array new: 10` two thousand turns, each Array read back: the size
/// the row's stub allocates inline.
const ARRAY_NEW: &str = indoc! {"
    class ArrayNew = Object new () (
      public run = (
        |
          sum ::= 0.
          array ::= nil.
        |
        1 to: 2000 do: [:index |
          array:: Array new: 10.
          array at: 3 put: index.
          sum:: sum + (array at: 3) + array size.
        ].
        ^sum.
      )
    )
"};

/// `Array new:` sent in a loop run in machine code: the row's stub
/// allocates the Array inline, so that neither the mirror method leaf
/// nor the leaf stub's `act` is called after the loop's bodies are
/// compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn array_new_calls_no_leaf() {
    let profile = profile_of(ARRAY_NEW, |_| {});
    let calls = mirror_method_calls(&profile, "arrayClass:new:ifFail:");
    assert!(
        calls < 50,
        "the leaf of arrayClass:new:ifFail: was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let calls = act_calls(&profile);
    assert!(
        calls < 50,
        "the leaf stub's act was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(ARRAY_NEW, false);
    assert_eq!(interpreted, 2000 * 2001 / 2 + 2000 * 10);
    assert_eq!(run_answer(ARRAY_NEW, true), interpreted);
}

/// `,` of a byte String and a wide one two thousand turns, each result
/// read back: Strings the row's stub concatenates inline.
const STRING_CONCATENATION: &str = indoc! {"
    class StringConcatenation = Object new () (
      public run = (
        |
          sum ::= 0.
          text ::= nil.
        |
        1 to: 2000 do: [:index |
          text:: 'abc' , 'ΩΣ'.
          sum:: sum + text size + (text at: 4).
        ].
        ^sum.
      )
    )
"};

/// `,` sent in a loop run in machine code: the row's stub concatenates
/// the Strings inline, so that neither the mirror method leaf nor the
/// leaf stub's `act` is called after the loop's bodies are compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn string_concatenation_calls_no_leaf() {
    let profile = profile_of(STRING_CONCATENATION, |_| {});
    let calls = mirror_method_calls(&profile, "string:concatenate:ifFail:");
    assert!(
        calls < 50,
        "the leaf of string:concatenate:ifFail: was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let calls = act_calls(&profile);
    assert!(
        calls < 50,
        "the leaf stub's act was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(STRING_CONCATENATION, false);
    // 5 + Ω, two thousand times.
    assert_eq!(interpreted, 2000 * (5 + 937));
    assert_eq!(run_answer(STRING_CONCATENATION, true), interpreted);
}

/// `Array`, `String` and `Float` sent from a program class, two thousand
/// turns: each is `Object`'s accessor, whose fast path is the builtin
/// class (`MethodFastPath::BuiltinClass`).
const BUILTIN_CLASSES: &str = indoc! {"
    class BuiltinClasses = Object new () (
      same: left as: right = (
        ^left == right ifTrue: [1] ifFalse: [0].
      )

      public run = (
        |
          sum ::= 0.
        |
        1 to: 2000 do: [:index |
          sum:: sum + (Array new: 1) size + (same: String as: Float) + (same: Float as: Float)
              + (same: Array as: Array).
        ].
        ^sum.
      )
    )
"};

/// A builtin class's accessor sent in a loop run in machine code: its
/// stub loads the class from the machine words, so that the leaf stub's
/// `act` is called only before the loop's bodies are compiled.
// spec: vm.machine.stub-acts-as-interpreter
#[test]
fn builtin_class_accessors_call_no_leaf() {
    let profile = profile_of(BUILTIN_CLASSES, |_| {});
    let calls = act_calls(&profile);
    assert!(
        calls < 50,
        "the leaf stub's act was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(BUILTIN_CLASSES, false);
    assert_eq!(interpreted, 2000 * 3);
    assert_eq!(run_answer(BUILTIN_CLASSES, true), interpreted);
}

/// The `SmallInteger` bit operations, `\\` and `abs`, two thousand turns:
/// `Integer`'s `bitAnd:`, `bitOr:`, `bitXor:`, `<<`, `>>`, `\\` and
/// `abs` each have a mirror row for their fast path, and each call here
/// takes the case the row's stub answers -- two `SmallInteger`s, a shift
/// that stays in the range, a divisor that is not zero.
const INTEGER_ROWS: &str = indoc! {"
    class IntegerRows = Object new () (
      and: left with: right = (
        ^left bitAnd: right.
      )

      or: left with: right = (
        ^left bitOr: right.
      )

      xor: left with: right = (
        ^left bitXor: right.
      )

      shift: value left: count = (
        ^value << count.
      )

      shift: value right: count = (
        ^value >> count.
      )

      modulo: left by: right = (
        ^left \\\\ right.
      )

      absolute: value = (
        ^value abs.
      )

      combine: index = (
        ^(and: index with: 12)
            + (or: index with: 3)
            + (xor: index with: 5)
            + (shift: index left: 2)
            + (shift: index right: 1)
            + (modulo: index - 1000 by: 7)
            + (absolute: 1000 - index).
      )

      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index | sum:: sum + (combine: index)].
        ^sum.
      )
    )
"};

/// The `SmallInteger` bit operations, `\\` and `abs` in a loop run in
/// machine code: the rows' stubs answer for two `SmallInteger`s, so that
/// no mirror method leaf is called after the loop's bodies are compiled.
// spec: vm.machine.row-stub-as-leaf
#[test]
fn bit_operations_call_no_leaf() {
    let profile = profile_of(INTEGER_ROWS, |_| {});
    for selector in [
        "integer:bitAnd:ifFail:",
        "integer:bitOr:ifFail:",
        "integer:bitXor:ifFail:",
        "integer:shiftLeft:ifFail:",
        "integer:shiftRight:ifFail:",
        "integer:modulo:ifFail:",
        "integerAbsolute:ifFail:",
    ] {
        let calls = mirror_method_calls(&profile, selector);
        assert!(
            calls < 50,
            "the leaf of {selector} was called {calls} times: {:?}",
            counted(&profile.events)
        );
    }
    let expected: i64 = (1..=2000_i64)
        .map(|index| {
            (index & 12)
                + (index | 3)
                + (index ^ 5)
                + (index << 2)
                + (index >> 1)
                + (index - 1000).rem_euclid(7)
                + (1000 - index).abs()
        })
        .sum();
    let interpreted = run_answer(INTEGER_ROWS, false);
    assert_eq!(interpreted, expected);
    assert_eq!(run_answer(INTEGER_ROWS, true), interpreted);
}

/// A String, a Symbol, a `LargeInteger` and a boxed `Float` literal
/// loaded two thousand times at one site each.
const LITERALS_LOADED: &str = indoc! {"
    class LiteralsLoaded = Object new () (
      public run = (
        | sum ::= 0. |
        1 to: 2000 do: [:index |
          sum:: sum + 'abc' size + #forward size
            + (100000000000000000000 - 99999999999999999999).
          1.0e300 > 0.0 ifTrue: [sum:: sum + 1].
        ].
        ^sum
      )
    )
"};

/// The step leaf's calls `profile` counted.
fn step_calls(profile: &Profiled) -> u64 {
    counted(&profile.events)
        .iter()
        .filter(|counted| counted.kind == ProfileKind::Step)
        .map(|counted| counted.count)
        .sum()
}

/// A literal loaded in a loop runs in machine code: each `LoadLiteral`'s
/// template reads the literal's one object from its row, so that the step
/// leaf, the template's miss, is called only before the rows are filled.
// spec: bytecode.instruction.load-literal
#[test]
fn a_string_literal_in_a_loop_calls_no_step_leaf() {
    let profile = profile_of(LITERALS_LOADED, |_| {});
    let calls = step_calls(&profile);
    assert!(
        calls < 50,
        "the leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
    let interpreted = run_answer(LITERALS_LOADED, false);
    assert_eq!(interpreted, 2000 * (3 + 7 + 1 + 1));
    assert_eq!(run_answer(LITERALS_LOADED, true), interpreted);
}

/// An instantiation over a chain forty subclasses deep calls no own-slots
/// leaf in optimized code either: every initializer of the chain is
/// optimized, a copy per receiver application entered through the
/// prologue every compiled initializer shares, which records the guard
/// from the receiver's display, and the plan inlines no initializer
/// invocation, so no inlined scope resets a guard the leaf would then
/// record.
// spec: vm.dispatch.class-chain-is-application-chain
// spec: vm.machine.own-slot-access-guarded
#[test]
fn an_optimized_instantiation_of_a_deep_chain_calls_no_own_slots_leaf() {
    let forty = subclass_chain(40, 2000);
    let profile = profile_of(&forty, |interpreter| {
        interpreter.set_stress(StressMode::OptimizeEarly, true)
    });
    let calls = own_slots_calls(&profile);
    assert!(
        calls < 200,
        "the own-slots leaf was called {calls} times: {:?}",
        counted(&profile.events)
    );
}
