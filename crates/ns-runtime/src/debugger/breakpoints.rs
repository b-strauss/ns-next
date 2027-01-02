//! The breakpoint table (`docs/design/debugger.md`, decision 2, "Stopping
//! at and going past a breakpoint", "Breakpoints by body, and reclaimed
//! code ids", "A breakpoint names a source position", "Method
//! breakpoints"): each line breakpoint by its module and offset, each
//! method breakpoint by its method, the run to cursor, the slots they
//! patched, keyed by their body and index, the token that lets a resumed
//! stop go past its breakpoint once, the stop a `Breakpoint` arm asked
//! for, and, in a debug build, `PATCH_STATEMENTS`'s patches ("The stress mode
//! `PATCH_STATEMENTS`"). On the `Mutator`, since the run loop's arm,
//! a module's build and an install, which run inside an entry, reach
//! nothing else.

use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use ns_syntax::Span;

use super::Attachments;
use super::evaluation::Compiled;
use super::exceptions::{ExceptionBreakpoints, PendingException};
use super::metadata::Cache;
use super::metadata::again::PairedBodies;
use super::remote::{
    BreakpointId, BreakpointState, Event, HitCondition, LineBreakpoint, LogPart, MethodBreakpoint,
    MethodBreakpointState, ModuleName, StopReason,
};
#[cfg(debug_assertions)]
use super::stack::StackFrame;
use super::stepping::{FilterDecisions, Holder, StepFilters, inlined_blocks};
use crate::Root;
use crate::bytecode::{CompiledCode, Instruction};
use crate::hash::{IdentityBuildHasher, IdentityMap};
#[cfg(debug_assertions)]
use crate::heap::walk::ScopeCursor;
use crate::heap::{ActivationReference, CodeId, FrameReference, Heap, MixinId};
use crate::interpreter::Mutator;
use crate::interpreter::core_library::{shipped_module_named_by_id, shipped_module_text};
#[cfg(debug_assertions)]
use crate::jit::held;
use crate::mixin::{Mixin, MixinMethod};

/// The size of `PATCH_STATEMENTS`'s table of resolved bodies from
/// which each doubling forgets the dead ones.
#[cfg(debug_assertions)]
const STRESSED_FLOOR: usize = 1024;

/// Why a run to cursor is refused at a module not built.
const NOT_BUILT: &str = "no module of that name is built";

/// Why a run to cursor is refused at a position no statement follows.
const NO_STATEMENT: &str = "no statement starts at or after that position";

/// Every breakpoint the attached debugger set, and what the run loop
/// needs of them.
#[derive(Default)]
pub(crate) struct Breakpoints {
    /// The number the next breakpoint takes.
    next_id: u32,
    /// The depth count of the depth limit below the base of the run the loop
    /// runs now (`replace_depth_below_run`).
    depth_below_run: usize,
    /// The count of installs, raised after each (`text_revision`).
    text_revision: u64,
    /// Each module's line breakpoints, by the module's name.
    modules: Vec<ModuleBreakpoints>,
    /// Each patched slot, by its body's address and its index. The body
    /// is held, never named by its code id, which a full collection
    /// reclaims and mints again for another body.
    patches: IdentityMap<(usize, usize), Patch>,
    /// The slot a resumed stop goes past once (`PastOnce`).
    past_once: Option<PastOnce>,
    /// The reach of a slot whose stop was not made, which the frame's
    /// fetch of the slot again counts no more (`CountedReach`).
    counted_reach: Option<CountedReach>,
    /// The stop the last `Breakpoint` arm decided, which the safepoint it
    /// left for takes.
    pending_stop: Option<PendingStop>,
    /// What the handler search's rows recorded for the next poll's
    /// safepoint (`debugger::exceptions`), the request bit
    /// (`DEBUGGER_STOP`) leading it there: each runs in the middle of a
    /// stretch -- the leaf in machine code's, which no leaf leaves -- where
    /// nothing is flooded and nothing stops.
    pending_exception: Option<PendingException>,
    /// Whether the debugger terminated the run, whose unwind runs the
    /// pending `ensure:` blocks: an exception one of them raises stops
    /// nothing, as the termination ends a step.
    terminating: bool,
    /// The expression the debugger evaluates at a stop, from its push
    /// until its base is popped (`super::evaluation`): while it runs every
    /// breakpoint is gone past uncounted and nothing stops. On the
    /// `Mutator`, as the stop's tokens are, since the arms, the leaves and
    /// the unwinder that read it run inside an entry. Set through
    /// `set_evaluation`, which keeps `follows_unwinds` with it.
    evaluation: Option<super::evaluation::RunningEvaluation>,
    /// Whether the unwinder tells the debugger of the frames it pops: a
    /// method breakpoint is set or an evaluation runs. One word, updated
    /// wherever either changes, so that an unwind's start in a program
    /// run without either reads one word.
    follows_unwinds: bool,
    /// What the evaluation answered, from its end until the stop it was
    /// asked at takes it.
    pub(super) evaluated: Option<super::evaluation::Outcome>,
    /// The decision of a method's exit by an unwind, kept while an
    /// evaluation of its runs (`conditions::decide_unwound_exits`).
    pub(super) unwound_exit: Option<super::conditions::UnwoundExit>,
    /// The breakpoints whose condition or log failed at a method's exit
    /// by an unwind since the last stop, and the first failure's
    /// description, which the next stop names (`conditions::failure_named`).
    pub(super) exit_failure: Option<(Vec<BreakpointId>, String)>,
    /// The method exits of the step a host run's end left in progress,
    /// which goes on in the program's next run (`stepping::run_ended`);
    /// `None` while no step is carried.
    carried_step: Option<Vec<BreakpointId>>,
    /// The exception breakpoints the attached debugger set; the default
    /// until it sets them.
    exceptions: ExceptionBreakpoints,
    /// Where the unasked reports go: the attached debugger's event
    /// channel, cloned, so that a module built or an install inside a
    /// leaf reports what it resolved at once.
    events: Option<Sender<Event>>,
    /// Every body a slot of which was patched or restored since the table
    /// last settled its changes (`settle`): machine code compiled before
    /// runs the slot as it was.
    changed: Vec<Rc<CompiledCode>>,
    /// Whether a method's fast path was switched off or on since the
    /// table last settled its changes: the caches and the optimized
    /// copies recorded what it decided.
    fast_paths_switched: bool,
    /// Each method whose fast path a patch of its body switched off, by
    /// its body's address: the removal of the body's last patch, of
    /// whichever kind but `PATCH_STATEMENTS`'s, switches it back on
    /// (`switch_fast_paths_back`).
    switched_off: IdentityMap<usize, Rc<MixinMethod>>,
    /// The attached debugger's arming lock, under which a step holds and
    /// drops its request bit (`debugger::stepping`), as the agent arms
    /// the poll under it; `None` while none is attached.
    arming: Option<Arc<Mutex<Attachments>>>,
    /// The frames no step stops in (`stepping::is_filtered`), which the
    /// attached debugger set; the default until it sets them.
    step_filters: StepFilters,
    /// What the step filters decided for each body they were asked of,
    /// forgotten whenever they change and at every install.
    filter_decisions: FilterDecisions,
    /// Every method breakpoint, in the order the debugger set them.
    methods: Vec<MethodBreakpointEntry>,
    /// The objects the attached debugger marked, held across stops until
    /// unmarked or detached (`docs/design/debugger.md`, "Marking
    /// objects"): on the `Mutator`, as the compiled conditions that name
    /// them are, so that a condition decided while the program runs takes
    /// them as its arguments. Set through `set_marks`, which forgets the
    /// compiled conditions.
    marks: Vec<super::values::Mark>,
    /// The frame object of the home whose method's exit a stop at a
    /// non-local return already reported, so that the unwind's arrival
    /// there does not report it again (`returned_home_reported`).
    reported_home: Option<Root>,
    /// Every frame a stop restarted, held weakly
    /// (`super::unwinding::RestartedFrames`): on the `Mutator`, as the
    /// variables a stop shows are read there.
    pub(super) restarted: super::unwinding::RestartedFrames,
    /// Every body the stress mode `PATCH_STATEMENTS` patched, or found nothing
    /// to patch in, by its address: each is resolved once. Held weakly, as
    /// the metadata cache holds a body: the allocation stays, so that no
    /// other body takes its address, but a body nothing patched is not
    /// kept alive.
    #[cfg(debug_assertions)]
    stressed: IdentityMap<usize, std::rc::Weak<CompiledCode>>,
    /// How many times a step went on from a suspended frame, the first
    /// unfiltered one below the frame the program goes on in
    /// (`stepping::continue_as_step_into`). For tests, which a suspension
    /// alone does not tell that the step took that path.
    #[cfg(debug_assertions)]
    steps_from_suspended: usize,
    /// How many times a walk over the frames asked one for its sender
    /// (`held::sender`). For tests, which hold what a stop and a step do to
    /// how deep they stand.
    #[cfg(debug_assertions)]
    senders_asked: u64,
}

/// A breakpoint's record as the reach's decision reads it.
struct RecordMut<'table> {
    hit_condition: Option<HitCondition>,
    condition: Option<&'table str>,
    log: Option<&'table [LogPart]>,
    hits: &'table mut u32,
    compiled: &'table mut CompiledConditions,
}

/// One method breakpoint.
struct MethodBreakpointEntry {
    id: BreakpointId,
    method: MethodBreakpoint,
    /// Every body of the method it patched: the current one, and those an
    /// install replaced, whose frames may still run them.
    bodies: Vec<Rc<CompiledCode>>,
    /// Whether the method is declared now.
    verified: bool,
    /// How many of its entries and exits were reached since it was set.
    hits: u32,
    /// Its condition and log expressions compiled.
    compiled: CompiledConditions,
}

/// The line breakpoints of one module.
struct ModuleBreakpoints {
    /// The module, a program's or a shipped one.
    name: ModuleName,
    lines: Vec<LineBreakpointRecord>,
}

/// One line breakpoint.
struct LineBreakpointRecord {
    id: BreakpointId,
    offset: u32,
    /// The statement it resolved to; `None` while pending.
    statement: Option<Span>,
    hit_condition: Option<HitCondition>,
    condition: Option<String>,
    log: Option<Vec<LogPart>>,
    /// How many times an activation reached its statement since it was
    /// set.
    hits: u32,
    /// Its condition and log expressions compiled.
    compiled: CompiledConditions,
}

/// A breakpoint's condition and log expressions, each compiled for a slot
/// it stands at, by the slot's body's address, its index and the
/// expression's number -- 0 the condition, `n` the log's `n`th part --
/// and dropped with the breakpoint: compiling one at every hit of a hot
/// loop would cost more than its evaluation (`docs/design/debugger.md`,
/// "Evaluation", "Hot conditions"). An expression is compiled for its
/// slot, since what it may assign is decided at the slot's program
/// counter. The body is held weakly, as the metadata cache holds it: its
/// allocation stays, so that no other body takes its address while the
/// entry is kept.
#[derive(Default)]
pub(crate) struct CompiledConditions {
    compiled: HashMap<(usize, usize, usize), CompiledExpression>,
}

/// One expression of a breakpoint's, compiled for a slot of `body`.
struct CompiledExpression {
    /// Held weakly, so that the body's address names no other body while
    /// the entry is kept, and checked at each lookup.
    body: Weak<CompiledCode>,
    /// The code and the marked objects it is given, current until the
    /// marks change, which forgets it (`Breakpoints::set_marks`).
    compiled: Compiled,
}

/// A breakpoint standing at a slot a frame reached whose condition or log
/// the safepoint evaluates before the reach is counted or stops for it
/// (`debugger::conditions`).
#[derive(Clone, Copy)]
pub(crate) struct Conditional {
    pub(crate) id: BreakpointId,
    pub(crate) kind: ReachKind,
}

/// What a breakpoint's reach is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReachKind {
    /// A line breakpoint's statement.
    Line,
    /// A method breakpoint's method entered.
    Entry,
    /// A method breakpoint's method left.
    Exit,
}

/// A patched slot: its body, its index, and every breakpoint standing
/// there. The slot gets its original back when the last goes.
struct Patch {
    code: Rc<CompiledCode>,
    index: usize,
    kinds: Vec<PatchKind>,
}

/// Why a slot is patched.
#[derive(Clone, Copy)]
enum PatchKind {
    /// A line breakpoint the debugger set.
    Line(BreakpointId),
    /// The first statement start of the method of a method breakpoint.
    Entry(BreakpointId),
    /// A return of the method of a method breakpoint: one of its body's,
    /// or a non-local return of a block the compiler lowered inline in it.
    Exit(BreakpointId),
    /// A step's one-shot breakpoint (`debugger::stepping`).
    OneShot(OneShot),
    /// The run to cursor's target, taken in any activation.
    RunTo,
    /// `PATCH_STATEMENTS`'s, which never stops (`patch_running_for_stress`).
    #[cfg(debug_assertions)]
    Stress,
}

impl PatchKind {
    /// Whether this stands for the breakpoint `id` the debugger set.
    fn is_breakpoint(self, id: BreakpointId) -> bool {
        matches!(
            self,
            PatchKind::Line(held) | PatchKind::Entry(held) | PatchKind::Exit(held) if held == id
        )
    }

    /// Whether this is the same breakpoint as `other`: a slot holds each
    /// once, and a step's one-shots as many as the step sets.
    fn is_same(self, other: PatchKind) -> bool {
        match (self, other) {
            (PatchKind::Line(held), PatchKind::Line(id))
            | (PatchKind::Entry(held), PatchKind::Entry(id))
            | (PatchKind::Exit(held), PatchKind::Exit(id)) => held == id,
            (PatchKind::RunTo, PatchKind::RunTo) => true,
            #[cfg(debug_assertions)]
            (PatchKind::Stress, PatchKind::Stress) => true,
            _ => false,
        }
    }

    /// Whether this belongs to a step or a run to cursor, which the next
    /// stop ends.
    fn ends_at_next_stop(self) -> bool {
        matches!(self, PatchKind::OneShot(_) | PatchKind::RunTo)
    }

    /// Whether this is `PATCH_STATEMENTS`'s, which outlives every
    /// debugger.
    fn is_stress(self) -> bool {
        #[cfg(debug_assertions)]
        {
            matches!(self, PatchKind::Stress)
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = self;
            false
        }
    }
}

/// A step's one-shot breakpoint: taken only in the frame it is for, or
/// in a block's whose creator that frame is (`stepping::takes`), and
/// ignored in any other activation of its body -- a recursive call
/// deeper on the stack, a block of the same home running in a callee.
#[derive(Clone, Copy)]
pub(crate) struct OneShot {
    pub(crate) holder: Holder,
    /// Whether taking it stops the program.
    pub(crate) stops: bool,
    /// Whether taking it records the value the instruction before its
    /// slot answered, the value of the last call a step reports
    /// (`stepping::record`).
    pub(crate) records: bool,
    /// Whether taking it says the activation the step was taken in has
    /// returned: it stands where that activation's caller goes on
    /// (`stepping::origin_returned`).
    pub(crate) leaves: bool,
}

/// The slot a stop that resumes goes past once: the activation standing
/// at it, its body's address and its index, and what going past it still
/// owes. The next `Breakpoint` arm the loop executes consumes it when it
/// names that arm's slot and drops it otherwise -- the activation's offset
/// is reused after its pop, so it is never kept past that arm.
#[derive(Clone, Copy)]
pub(crate) struct PastOnce {
    pub(crate) activation: ActivationReference,
    pub(crate) body: usize,
    pub(crate) index: usize,
    pub(crate) after: AfterPast,
}

/// What going past a slot once still owes the stop made there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterPast {
    /// Nothing.
    Nothing,
    /// The stop was a method's entry at a slot that is also one of its
    /// returns -- a body of one instruction, a lazy slot's getter -- whose
    /// exit is reported by a stop of its own before the slot runs.
    ExitDue,
    /// The stop reported a method's exit at a non-local return, so that
    /// the unwind's arrival at the method does not report it again.
    ExitReported,
}

/// A stop a `Breakpoint` arm decided: where, which breakpoints the
/// debugger set stand there, and whether a step's one-shot stops there.
pub(crate) struct PendingStop {
    pub(crate) slot: PastOnce,
    pub(crate) hits: Hits,
    pub(crate) step_stops: bool,
    /// The breakpoints the reach counted that the stop is not for: those
    /// whose hit condition did not hold, and, at a method's exit owed
    /// past its entry, the entries the stop before was for -- and those
    /// whose condition did not answer `true` there, and the logpoints that
    /// logged.
    pub(crate) passed: Vec<BreakpointId>,
    /// The breakpoints standing there whose condition or log the safepoint
    /// evaluates before it counts them (`debugger::conditions`), neither
    /// counted nor decided yet.
    pub(crate) conditions: Vec<Conditional>,
}

/// A reach of a slot whose stop was not made -- a command served at its
/// safepoint removed every breakpoint it was for, or an exception's stop
/// came first -- by the activation standing at it, its body's address
/// and its index: the frame fetches the slot again as it goes on, and
/// that fetch counts no breakpoint the reach counted, so that each reach
/// counts each breakpoint once. `passed` it neither counts nor stops for;
/// `held`, whose stop was not made, it stops for uncounted. Consumed or
/// dropped by the next `Breakpoint` arm, as the token is; dropped before,
/// as the token is too, where the slot gets its original back
/// (`Breakpoints::sweep`) and where the debugger has the frame popped or
/// begun again (`Breakpoints::forget_the_stopped_fetch`).
pub(crate) struct CountedReach {
    pub(crate) activation: ActivationReference,
    pub(crate) body: usize,
    pub(crate) index: usize,
    pub(crate) passed: Vec<BreakpointId>,
    pub(crate) held: Vec<BreakpointId>,
}

impl CountedReach {
    /// Whether this is the reach of slot `index` of the body at `body` by
    /// `activation`.
    pub(crate) fn is_at(&self, activation: ActivationReference, body: usize, index: usize) -> bool {
        // The body and the index first: an activation is compared only
        // with one that may be the same.
        self.body == body && self.index == index && self.activation.same(activation)
    }
}

impl PendingStop {
    /// The stop as the table stands now, after the commands the safepoint
    /// served before it: only the breakpoints still standing at its slot,
    /// or no stop where none is left and no step's one-shot stops there
    /// -- the frame fetches the slot again as it goes on, and what stands
    /// there then decides afresh, counting no breakpoint this reach
    /// counted (`CountedReach`). A breakpoint set there meanwhile is not
    /// added: the frame goes past the slot once after the stop, as after
    /// any other.
    pub(crate) fn still_standing(mut self, table: &mut Breakpoints) -> Option<PendingStop> {
        let standing = table.kinds_at(self.slot.body, self.slot.index);
        self.keep_standing(&standing);
        if self.hits.only_a_step() && !self.step_stops && self.conditions.is_empty() {
            self.not_made(table);
            return None;
        }
        Some(self)
    }

    /// The stop the safepoint decided once every condition at its slot was
    /// evaluated, as the table stands now, and of `failed`, whose
    /// condition or log failed, those still standing there: the commands
    /// served while the conditions ran may have removed some. No stop when
    /// none is left, no step's one-shot stops there and `forced` -- the
    /// evaluation was aborted by a pause, which the stop serves -- does
    /// not hold, the reach remembered as `still_standing` remembers it.
    pub(crate) fn decided_standing(
        mut self,
        table: &mut Breakpoints,
        failed: Vec<BreakpointId>,
        forced: bool,
    ) -> Option<(PendingStop, Vec<BreakpointId>)> {
        let standing = table.kinds_at(self.slot.body, self.slot.index);
        self.keep_standing(&standing);
        let failed: Vec<BreakpointId> = failed
            .into_iter()
            .filter(|id| standing.holds(*id))
            .collect();
        if self.hits.only_a_step() && !self.step_stops && failed.is_empty() && !forced {
            self.not_made(table);
            return None;
        }
        Some((self, failed))
    }

    /// Keeps only the breakpoints `standing` at the slot.
    fn keep_standing(&mut self, standing: &Standing) {
        let still = |ids: &mut Vec<BreakpointId>, standing: &[BreakpointId]| {
            ids.retain(|id| standing.contains(id));
        };
        still(&mut self.hits.lines, &standing.lines);
        still(&mut self.hits.entries, &standing.entries);
        still(&mut self.hits.exits, &standing.exits);
        self.hits.run_to &= standing.run_to;
        self.conditions
            .retain(|conditional| standing.holds(conditional.id));
    }

    /// The stop is not made: the reach it was decided at is remembered,
    /// so that the frame's fetch of the slot again counts none of its
    /// breakpoints once more, nor evaluates a condition decided there. A
    /// condition not evaluated yet is evaluated by that fetch, once. Nothing
    /// is remembered where nothing patches the slot any more, as a token is
    /// not (`Breakpoints::go_past_once`): that fetch reaches no arm, and the
    /// reach would outlive its activation.
    pub(crate) fn not_made(self, table: &mut Breakpoints) {
        let PendingStop {
            slot, hits, passed, ..
        } = self;
        if !table.patches.contains_key(&(slot.body, slot.index)) {
            return;
        }
        let held = hits
            .lines
            .into_iter()
            .chain(hits.entries)
            .chain(hits.exits)
            .collect();
        table.counted_reach = Some(CountedReach {
            activation: slot.activation,
            body: slot.body,
            index: slot.index,
            passed,
            held,
        });
    }
}

/// The breakpoints the debugger set that a stop is for.
#[derive(Default)]
pub(crate) struct Hits {
    pub(crate) lines: Vec<BreakpointId>,
    /// The method breakpoints whose method the frame enters.
    pub(crate) entries: Vec<BreakpointId>,
    /// The method breakpoints whose method the frame leaves here.
    pub(crate) exits: Vec<BreakpointId>,
    /// Whether the run to cursor's target stands there.
    pub(crate) run_to: bool,
}

impl Hits {
    /// Whether no breakpoint the debugger set and no run to cursor made
    /// the stop: only a step's one-shot did, or nothing.
    pub(crate) fn only_a_step(&self) -> bool {
        self.lines.is_empty() && self.entries.is_empty() && self.exits.is_empty() && !self.run_to
    }

    /// The reason of the stop, with `unwound` the method breakpoints whose
    /// method an unwind left since the last stop (`stepping::method_left`);
    /// `None` for a step's or a run to cursor's own. A method's entry is
    /// reported first, then its exit, then a line breakpoint, and the
    /// others the stop is for go with it: one stop is reported once, for
    /// every breakpoint it is for.
    pub(crate) fn reason(self, unwound: Vec<BreakpointId>) -> Option<StopReason> {
        let Hits {
            lines,
            entries,
            exits,
            ..
        } = self;
        let entered = !entries.is_empty();
        let mut all: Vec<BreakpointId> = entries.into_iter().chain(exits).chain(unwound).collect();
        if all.is_empty() {
            return (!lines.is_empty()).then_some(StopReason::Breakpoint { ids: lines });
        }
        all.extend(lines);
        let id = all.remove(0);
        Some(if entered {
            StopReason::MethodEntry { id, others: all }
        } else {
            StopReason::MethodExit { id, others: all }
        })
    }
}

/// What stands at a patched slot.
#[derive(Default)]
pub(crate) struct Standing {
    pub(crate) lines: Vec<BreakpointId>,
    pub(crate) entries: Vec<BreakpointId>,
    pub(crate) exits: Vec<BreakpointId>,
    pub(crate) one_shots: Vec<OneShot>,
    pub(crate) run_to: bool,
    /// Whether the stress mode `PATCH_STATEMENTS` patched the slot.
    pub(crate) stress: bool,
}

impl Standing {
    /// Whether the breakpoint `id` the debugger set stands there.
    fn holds(&self, id: BreakpointId) -> bool {
        self.lines.contains(&id) || self.entries.contains(&id) || self.exits.contains(&id)
    }
}

/// What resolving a module's breakpoints against its bodies found.
struct Resolution {
    /// Each breakpoint's statement, in the order of the module's lines.
    statements: Vec<Option<Span>>,
    /// Each breakpoint's slots: its body and the index of its statement's
    /// first instruction.
    slots: Vec<Vec<(Rc<CompiledCode>, usize)>>,
    /// The address of every body walked, whether or not it has metadata:
    /// a body walked is one of the module's current bodies.
    walked: HashSet<usize, IdentityBuildHasher>,
    /// Every method of the module with a fast path, by its body's
    /// address.
    fast_path_methods: IdentityMap<usize, Rc<MixinMethod>>,
}

impl Breakpoints {
    /// Where unasked reports go from here on: the attached debugger's
    /// channel, or `None` once none is attached.
    pub(crate) fn report_to(&mut self, events: Option<Sender<Event>>) {
        self.events = events;
    }

    /// The arming lock of the debugger attached from here on, or `None`
    /// once none is.
    pub(crate) fn arm_under(&mut self, arming: Option<Arc<Mutex<Attachments>>>) {
        self.arming = arming;
    }

    /// The attached debugger's arming lock, if one is attached.
    pub(crate) fn arming(&self) -> Option<Arc<Mutex<Attachments>>> {
        self.arming.clone()
    }

    /// The marks as they stand.
    pub(crate) fn marks(&self) -> &[super::values::Mark] {
        &self.marks
    }

    /// Replaces the marks: every compiled condition and log expression is
    /// forgotten, since a label marked, unmarked or moved changes which of
    /// its names are its block's parameters and what they are given.
    pub(crate) fn set_marks(&mut self, marks: Vec<super::values::Mark>) {
        self.marks = marks;
        self.forget_compiled_conditions();
    }

    /// Replaces the step filters.
    pub(crate) fn set_step_filters(&mut self, filters: StepFilters) {
        self.step_filters = filters;
        self.filter_decisions.forget();
    }

    /// The step filters in effect.
    pub(crate) fn step_filters(&self) -> &StepFilters {
        &self.step_filters
    }

    /// What the step filters decided for each body so far.
    pub(crate) fn filter_decisions(&self) -> &FilterDecisions {
        &self.filter_decisions
    }

    /// Forgets what the step filters decided: an install may move a body
    /// to another declaration's version.
    pub(crate) fn forget_filter_decisions(&mut self) {
        self.filter_decisions.forget();
    }

    /// The depth count below the base of the run the loop runs now, by which a
    /// stop knows how many frames the run has without reading them.
    pub(crate) fn depth_below_run(&self) -> usize {
        self.depth_below_run
    }

    /// Sets `depth_below_run` for the run the loop runs now, answering the one
    /// it replaces, which the run's end sets again.
    pub(crate) fn replace_depth_below_run(&mut self, below: usize) -> usize {
        std::mem::replace(&mut self.depth_below_run, below)
    }

    /// How many installs have replaced a module's text: what a reader of
    /// the text compares to know that the one it holds is current.
    pub(crate) fn text_revision(&self) -> u64 {
        self.text_revision
    }

    /// A module was built: raises the revision if a debugger is attached,
    /// since one that is not has seen no text to hold.
    pub(crate) fn raise_text_revision_if_attached(&mut self) {
        if self.events.is_some() {
            self.raise_text_revision();
        }
    }

    /// An install changed a module's text: a condition compiled against
    /// the text before is compiled again.
    pub(crate) fn raise_text_revision(&mut self) {
        self.text_revision += 1;
        self.forget_compiled_conditions();
    }

    /// The stop the last `Breakpoint` arm decided, taken.
    pub(crate) fn take_pending_stop(&mut self) -> Option<PendingStop> {
        self.pending_stop.take()
    }

    /// Whether a debugger is attached, for which the exception breakpoints
    /// stop.
    pub(crate) fn attached(&self) -> bool {
        self.arming.is_some()
    }

    /// Replaces the exception breakpoints.
    pub(crate) fn set_exception_breakpoints(&mut self, exceptions: ExceptionBreakpoints) {
        self.exceptions = exceptions;
    }

    /// The exception breakpoints in effect.
    pub(crate) fn exception_breakpoints(&self) -> &ExceptionBreakpoints {
        &self.exceptions
    }

    /// Records what the handler search's rows decided, which the next
    /// poll's safepoint takes.
    pub(crate) fn request_exception_stop(&mut self, pending: PendingException) {
        self.pending_exception = Some(pending);
    }

    /// What the handler search's rows decided, taken.
    pub(crate) fn take_pending_exception(&mut self) -> Option<PendingException> {
        self.pending_exception.take()
    }

    /// Whether the debugger terminated the run in progress.
    pub(crate) fn terminating(&self) -> bool {
        self.terminating
    }

    /// Whether a method's exit by an unwind is being decided, an
    /// evaluation of its condition or log having begun
    /// (`conditions::decide_unwound_exits`): the unwind's return to the
    /// frame goes on with it.
    pub(crate) fn deciding_unwound_exit(&self) -> bool {
        self.unwound_exit.is_some()
    }

    /// Whether an expression the debugger evaluates is running.
    #[inline(always)]
    pub(crate) fn evaluating(&self) -> bool {
        self.evaluation.is_some()
    }

    /// The allocation marks of the checked evaluation that runs; `None`
    /// while none runs or the one that runs is unchecked. The run loop
    /// asks at each safepoint, where an evaluation begins and ends, which
    /// of its instantiations runs (`vm::run`).
    pub(crate) fn checked_marks(&self) -> Option<crate::heap::AllocationMarks> {
        self.evaluation
            .as_ref()
            .and_then(super::evaluation::RunningEvaluation::marks)
    }

    /// Whether a token or a reach whose stop was not made waits for its
    /// frame's fetch of the slot again. The stress mode `PAUSE_DEBUGGER`
    /// evaluates nothing then: the stress mode `SUSPEND_FRAMES` follows the
    /// token only to the top frame it resumes (`move_past_once`), and under an
    /// evaluation the token's frame lies below it, so a suspension there would
    /// leave the token naming an offset another activation takes.
    #[cfg(debug_assertions)]
    pub(crate) fn waits_for_a_fetch(&self) -> bool {
        self.past_once.is_some() || self.counted_reach.is_some()
    }

    /// Whether the unwinder tells the debugger of the frames it pops,
    /// beside a step in progress (`interpreter::breakpoint::follows_unwinds`):
    /// while a method breakpoint is set, and while an evaluation runs,
    /// whose base ends every unwind.
    #[inline(always)]
    pub(crate) fn follows_unwinds(&self) -> bool {
        self.follows_unwinds
    }

    /// Recomputes `follows_unwinds` after the method breakpoints or the
    /// evaluation changed.
    fn refresh_follows_unwinds(&mut self) {
        self.follows_unwinds = !self.methods.is_empty() || self.evaluation.is_some();
    }

    /// Begins (`Some`) or ends (`None`) the expression the debugger
    /// evaluates.
    pub(super) fn set_evaluation(
        &mut self,
        evaluation: Option<super::evaluation::RunningEvaluation>,
    ) {
        self.evaluation = evaluation;
        self.refresh_follows_unwinds();
    }

    /// The expression the debugger evaluates, while it runs, read only.
    pub(super) fn evaluation(&self) -> Option<&super::evaluation::RunningEvaluation> {
        self.evaluation.as_ref()
    }

    /// The expression the debugger evaluates, while it runs.
    pub(super) fn evaluation_mut(&mut self) -> Option<&mut super::evaluation::RunningEvaluation> {
        self.evaluation.as_mut()
    }

    /// The debugger terminated the run (`true`), or the run ended
    /// (`false`).
    pub(crate) fn set_terminating(&mut self, terminating: bool) {
        self.terminating = terminating;
    }

    /// Carries the step a host run's end left in progress, which reports
    /// `exits`, to the program's next run.
    pub(crate) fn carry_step(&mut self, exits: Vec<BreakpointId>) {
        self.carried_step = Some(exits);
    }

    /// Whether the last host run's end left a step in progress for the
    /// next (`carry_step`).
    pub(crate) fn carries_a_step(&self) -> bool {
        self.carried_step.is_some()
    }

    /// The step the last host run's end left in progress, taken.
    pub(crate) fn take_carried_step(&mut self) -> Option<Vec<BreakpointId>> {
        self.carried_step.take()
    }

    /// Records the stop a `Breakpoint` arm decided.
    pub(crate) fn request_stop(&mut self, stop: PendingStop) {
        self.pending_stop = Some(stop);
    }

    /// Lets the next `Breakpoint` arm at `past` go past it once, if a
    /// breakpoint still patches its slot: one removed at the stop left the
    /// original there, and a token no arm consumes would outlive the
    /// activation it names.
    pub(crate) fn go_past_once(&mut self, past: PastOnce) {
        if self.patches.contains_key(&(past.body, past.index)) {
            self.past_once = Some(past);
        }
    }

    /// The token, taken: the arm that reads it consumes or drops it.
    pub(crate) fn take_past_once(&mut self) -> Option<PastOnce> {
        self.past_once.take()
    }

    /// The reach whose stop was not made, taken: the arm that reads it
    /// consumes or drops it, as it does the token.
    pub(crate) fn take_counted_reach(&mut self) -> Option<CountedReach> {
        self.counted_reach.take()
    }

    /// Drops the token and the reach whose stop was not made: the debugger
    /// ends the run, restarts a frame or has one return, so the frame both
    /// name, the one the stop stands in, does not fetch its slot again as it
    /// goes on. It is popped, and the blocks the unwind runs reuse its
    /// offset, or begun again, which reaches the slot anew.
    pub(crate) fn forget_the_stopped_fetch(&mut self) {
        self.past_once = None;
        self.counted_reach = None;
    }

    /// The token and the reach whose stop was not made name `top`, the
    /// frame the stop stands in, on top again after an evaluation: the
    /// stress mode `SUSPEND_FRAMES` may have resumed it elsewhere under it,
    /// where `move_past_once` does not follow.
    pub(crate) fn stopped_frame_is(&mut self, top: ActivationReference) {
        if let Some(past) = &mut self.past_once {
            past.activation = top;
        }
        if let Some(reach) = &mut self.counted_reach {
            reach.activation = top;
        }
    }

    /// Drops the token, the reach whose stop was not made and the reported
    /// home: a run ended, which may leave the token's slot unexecuted and
    /// the home's unwind not arrived.
    pub(crate) fn drop_past_once(&mut self) {
        self.past_once = None;
        self.counted_reach = None;
        self.reported_home = None;
    }

    /// The activation of the token and of the reach whose stop was not
    /// made moved from `from` to `onto`: the stress mode `SUSPEND_FRAMES`
    /// suspended the stack and resumed its top elsewhere. Both follow the
    /// frame, or its fetch of the slot again would go past no token, or count
    /// the reach's breakpoints twice. Not while an evaluation runs, whose
    /// frames are the ones moved: the first suspension under it takes the
    /// frame both name off the stack, whose handle no later one may be compared
    /// with, and `stopped_frame_is` has them name it again once it is on top.
    #[cfg(debug_assertions)]
    pub(crate) fn move_past_once(&mut self, from: ActivationReference, onto: ActivationReference) {
        if self.evaluation.is_some() {
            return;
        }
        if let Some(past) = &mut self.past_once
            && past.activation.same(from)
        {
            past.activation = onto;
        }
        if let Some(reach) = &mut self.counted_reach
            && reach.activation.same(from)
        {
            reach.activation = onto;
        }
    }

    /// Everything standing at slot `index` of the body at `body`; nothing
    /// for a slot nothing patched.
    pub(crate) fn kinds_at(&self, body: usize, index: usize) -> Standing {
        let mut standing = Standing::default();
        if let Some(patch) = self.patches.get(&(body, index)) {
            for kind in &patch.kinds {
                match kind {
                    PatchKind::Line(id) => standing.lines.push(*id),
                    PatchKind::Entry(id) => standing.entries.push(*id),
                    PatchKind::Exit(id) => standing.exits.push(*id),
                    PatchKind::OneShot(one_shot) => standing.one_shots.push(*one_shot),
                    PatchKind::RunTo => standing.run_to = true,
                    #[cfg(debug_assertions)]
                    PatchKind::Stress => standing.stress = true,
                }
            }
        }
        standing
    }

    /// Counts a hit of the breakpoint `id`, a breakpoint the debugger set
    /// that a frame reached, and answers whether its hit condition holds
    /// at it, whether it stops. Counted only in the run loop's cold
    /// decisions and at the safepoint, so that a hit that does not stop
    /// costs no stop and no round trip to the agent
    /// (`docs/design/debugger.md`, "Hit counts and temporary
    /// breakpoints").
    pub(crate) fn count_hit(&mut self, id: BreakpointId) -> bool {
        let counted = self.record_mut(id);
        // Every id a patch holds is one of the table's, which removes a
        // breakpoint's patches with it.
        debug_assert!(counted.is_some(), "internal: a patch names no breakpoint");
        // In a release build such a hit stops, as a breakpoint without a
        // condition does, rather than being lost.
        let Some(record) = counted else {
            return true;
        };
        *record.hits = record.hits.saturating_add(1);
        record
            .hit_condition
            .is_none_or(|condition| condition.holds(*record.hits))
    }

    /// The breakpoint `id`'s record, line or method breakpoint; `None`
    /// once it is removed.
    fn record_mut(&mut self, id: BreakpointId) -> Option<RecordMut<'_>> {
        let line = self
            .modules
            .iter_mut()
            .flat_map(|module| module.lines.iter_mut())
            .find(|line| line.id == id)
            .map(|line| RecordMut {
                hit_condition: line.hit_condition,
                condition: line.condition.as_deref(),
                log: line.log.as_deref(),
                hits: &mut line.hits,
                compiled: &mut line.compiled,
            });
        match line {
            Some(found) => Some(found),
            None => self
                .methods
                .iter_mut()
                .find(|entry| entry.id == id)
                .map(|entry| RecordMut {
                    hit_condition: entry.method.hit_condition,
                    condition: entry.method.condition.as_deref(),
                    log: entry.method.log.as_deref(),
                    hits: &mut entry.hits,
                    compiled: &mut entry.compiled,
                }),
        }
    }

    /// Whether the breakpoint `id` has a condition or a log, which the
    /// safepoint evaluates before a reach of it is counted.
    pub(crate) fn is_conditional(&mut self, id: BreakpointId) -> bool {
        self.record_mut(id)
            .is_some_and(|record| record.condition.is_some() || record.log.is_some())
    }

    /// The breakpoint `id`'s condition and log; `None` once it is removed.
    pub(crate) fn conditions_of(
        &mut self,
        id: BreakpointId,
    ) -> Option<(Option<String>, Option<Vec<LogPart>>)> {
        self.record_mut(id).map(|record| {
            (
                record.condition.map(str::to_owned),
                record.log.map(<[LogPart]>::to_vec),
            )
        })
    }

    /// The breakpoint `id`'s expression numbered `number` -- 0 its
    /// condition, `n` its log's `n`th part -- compiled for slot `index` of
    /// `body`, if it was.
    pub(crate) fn compiled_condition(
        &mut self,
        id: BreakpointId,
        body: &Rc<CompiledCode>,
        index: usize,
        number: usize,
    ) -> Option<Compiled> {
        let record = self.record_mut(id)?;
        record
            .compiled
            .compiled
            .get(&(address(body), index, number))
            .filter(|compiled| std::ptr::eq(compiled.body.as_ptr(), Rc::as_ptr(body)))
            .map(|compiled| compiled.compiled.clone())
    }

    /// Keeps `code`, the breakpoint `id`'s expression numbered `number`
    /// compiled for slot `index` of `body`, until the breakpoint goes.
    pub(crate) fn keep_compiled_condition(
        &mut self,
        id: BreakpointId,
        body: &Rc<CompiledCode>,
        index: usize,
        number: usize,
        compiled: Compiled,
    ) {
        if let Some(record) = self.record_mut(id) {
            record.compiled.compiled.insert(
                (address(body), index, number),
                CompiledExpression {
                    body: Rc::downgrade(body),
                    compiled,
                },
            );
        }
    }

    /// Forgets every compiled condition: an install changed a module's
    /// text, against which each was resolved, or the marks changed, which
    /// each names.
    fn forget_compiled_conditions(&mut self) {
        for line in self
            .modules
            .iter_mut()
            .flat_map(|module| module.lines.iter_mut())
        {
            line.compiled = CompiledConditions::default();
        }
        for entry in &mut self.methods {
            entry.compiled = CompiledConditions::default();
        }
    }

    /// Whether any method breakpoint is set: the unwinder reports a
    /// method's exit only then.
    pub(crate) fn has_method_breakpoints(&self) -> bool {
        !self.methods.is_empty()
    }

    /// Whether the method breakpoint `id` is still set: a `SetMethodBreakpoints`
    /// may have removed it since a step recorded its method's exit.
    pub(crate) fn has_method_breakpoint(&self, id: BreakpointId) -> bool {
        self.methods.iter().any(|entry| entry.id == id)
    }

    /// The method breakpoints whose method `code` is a body of.
    pub(crate) fn exits_of(&self, code: &Rc<CompiledCode>) -> Vec<BreakpointId> {
        self.methods
            .iter()
            .filter(|entry| entry.bodies.iter().any(|body| Rc::ptr_eq(body, code)))
            .map(|entry| entry.id)
            .collect()
    }

    /// Records `home`, a frame object, as the home whose method's exit a
    /// stop at a non-local return reported.
    pub(crate) fn report_home(&mut self, home: Root) {
        self.reported_home = Some(home);
    }

    /// Whether the home `frame` is the one whose method's exit a stop at
    /// a non-local return reported, forgetting it if so: the unwind's
    /// arrival there reports nothing again.
    pub(crate) fn returned_home_reported<'gc>(
        &mut self,
        heap: &Heap<'gc>,
        frame: FrameReference<'gc>,
    ) -> bool {
        let reported = self.reported_home.as_ref().is_some_and(|root| {
            heap.fetch(root)
                .as_object()
                .is_some_and(|object| object.same(heap.frame_object(frame)))
        });
        if reported {
            self.reported_home = None;
        }
        reported
    }

    /// Patches slot `index` of `code` with `one_shot`; the table's
    /// `settle` frees the body's machine code.
    pub(crate) fn add_one_shot(
        &mut self,
        code: &Rc<CompiledCode>,
        index: usize,
        one_shot: OneShot,
    ) {
        self.add(code, index, PatchKind::OneShot(one_shot), None);
    }

    /// Patches each slot of `code` `one_shots` names with its one-shot,
    /// in their order, as `add_one_shot` one by one would, the body's
    /// slots patched at once (`add_all`).
    pub(crate) fn add_one_shots(
        &mut self,
        code: &Rc<CompiledCode>,
        one_shots: &[(usize, OneShot)],
    ) {
        let slots: Vec<(usize, PatchKind)> = one_shots
            .iter()
            .map(|(index, one_shot)| (*index, PatchKind::OneShot(*one_shot)))
            .collect();
        self.add_all(code, &slots, None);
    }

    /// The one-shots for `from` are for `onto` from here on: the frame
    /// was suspended into its frame object, or resumed from it
    /// (`stepping::suspending`, `stepping::resumed`).
    pub(crate) fn rename_one_shots(&mut self, from: Holder, onto: Holder) {
        for patch in self.patches.values_mut() {
            for kind in &mut patch.kinds {
                if let PatchKind::OneShot(one_shot) = kind
                    && one_shot.holder.same_frame(from)
                {
                    one_shot.holder = onto;
                }
            }
        }
    }

    /// Every one-shot for a frame `gone` says was popped is for
    /// `Holder::Left` from here on, which no activation is, so that an
    /// activation pushed at the popped one's offset does not take it.
    pub(crate) fn forget_one_shot_holders(&mut self, gone: impl Fn(Holder) -> bool) {
        for patch in self.patches.values_mut() {
            for kind in &mut patch.kinds {
                if let PatchKind::OneShot(one_shot) = kind
                    && gone(one_shot.holder)
                {
                    one_shot.holder = Holder::Left;
                }
            }
        }
    }

    /// The one-shot that notes the return of the activation a step was taken in
    /// (`OneShot::leaves`) is for `Holder::Left` from here on: that activation
    /// left, and its caller is waited for no more.
    pub(crate) fn forget_the_origin_s_caller(&mut self) {
        for patch in self.patches.values_mut() {
            for kind in &mut patch.kinds {
                if let PatchKind::OneShot(one_shot) = kind
                    && one_shot.leaves
                {
                    one_shot.holder = Holder::Left;
                }
            }
        }
    }

    /// Every frame a one-shot is for.
    #[cfg(debug_assertions)]
    pub(crate) fn one_shot_holders(&self) -> Vec<Holder> {
        self.patches
            .values()
            .flat_map(|patch| patch.kinds.iter())
            .filter_map(|kind| match kind {
                PatchKind::OneShot(one_shot) => Some(one_shot.holder),
                PatchKind::Line(_)
                | PatchKind::Entry(_)
                | PatchKind::Exit(_)
                | PatchKind::RunTo
                | PatchKind::Stress => None,
            })
            .collect()
    }

    /// Removes every one-shot and the run to cursor, each slot no
    /// breakpoint the debugger set holds given its original back: the
    /// step or the run to cursor ended.
    pub(crate) fn remove_one_shots(&mut self) {
        self.remove_kinds(PatchKind::ends_at_next_stop, |_| false);
    }

    /// Whether no line breakpoint, resolved or pending, and no method
    /// breakpoint is set.
    fn is_empty(&self) -> bool {
        self.modules.is_empty() && self.methods.is_empty()
    }

    /// Patches slot `index` of `code` for `kind`, which a slot holds once;
    /// `method`, when given, is the method whose body `code` is, whose
    /// fast path, if it has one, the first patch that names the method
    /// switches off -- whatever patched the body before, since a step's
    /// one-shot names none.
    fn add(
        &mut self,
        code: &Rc<CompiledCode>,
        index: usize,
        kind: PatchKind,
        method: Option<&Rc<MixinMethod>>,
    ) {
        self.add_all(code, &[(index, kind)], method);
    }

    /// Adds each `(index, kind)` of `slots` to the table, in their order,
    /// as `add` one by one would, and patches every slot of them not yet
    /// patched at once, so that a step's flood rebuilds the body's
    /// originals once, not once per statement start.
    fn add_all(
        &mut self,
        code: &Rc<CompiledCode>,
        slots: &[(usize, PatchKind)],
        method: Option<&Rc<MixinMethod>>,
    ) {
        let unpatched: Vec<usize> = slots
            .iter()
            .filter(|(index, kind)| self.hold(code, *index, *kind, method))
            .map(|(index, _)| *index)
            .collect();
        if unpatched.is_empty() {
            return;
        }
        code.patch_all(&unpatched);
        self.changed.push(Rc::clone(code));
    }

    /// Records `kind` at slot `index` of `code` and switches `method`'s
    /// fast path off, as `add` does, and answers whether the slot still
    /// needs its patch.
    fn hold(
        &mut self,
        code: &Rc<CompiledCode>,
        index: usize,
        kind: PatchKind,
        method: Option<&Rc<MixinMethod>>,
    ) -> bool {
        let patch = self
            .patches
            .entry((address(code), index))
            .or_insert_with(|| Patch {
                code: Rc::clone(code),
                index,
                kinds: Vec::new(),
            });
        let held = patch.kinds.iter().any(|held| held.is_same(kind));
        if !held {
            patch.kinds.push(kind);
        }
        if let Some(method) = method.filter(|method| method.fast_path().is_some())
            && !self.switched_off.contains_key(&address(code))
        {
            method.switch_fast_path(false);
            self.fast_paths_switched = true;
            self.switched_off.insert(address(code), Rc::clone(method));
        }
        !code.is_patched(index)
    }

    /// Gives each slot of `patches` its original back, every slot of one
    /// body at once, so that a step's end rebuilds each body's originals
    /// once, not once per slot.
    fn restore_all(&mut self, mut patches: Vec<Patch>) {
        patches.sort_by_key(|patch| (address(&patch.code), patch.index));
        for body in patches.chunk_by(|first, second| Rc::ptr_eq(&first.code, &second.code)) {
            let indices: Vec<usize> = body.iter().map(|patch| patch.index).collect();
            body[0].code.restore_all(&indices);
            self.changed.push(Rc::clone(&body[0].code));
        }
    }

    /// Switches the fast path of each method a patch switched off back on
    /// once no breakpoint but `PATCH_STATEMENTS`'s stands in its body: the
    /// mode's patches never stop, so they keep no send from the fast path, and
    /// they stay for as long as the mode is on.
    fn switch_fast_paths_back(&mut self) {
        if self.switched_off.is_empty() {
            return;
        }
        let patches = &self.patches;
        let freed: Vec<usize> = self
            .switched_off
            .keys()
            .copied()
            .filter(|body| {
                !patches.values().any(|patch| {
                    address(&patch.code) == *body
                        && patch.kinds.iter().any(|kind| !kind.is_stress())
                })
            })
            .collect();
        for body in freed {
            if let Some(method) = self.switched_off.remove(&body) {
                method.switch_fast_path(true);
                self.fast_paths_switched = true;
            }
        }
    }

    /// Removes every kind `removed` picks from every slot `keep` refuses;
    /// a slot whose last kind goes gets its original back, and a token
    /// naming it goes with it, so that a breakpoint set there again later
    /// stops.
    fn remove_kinds(
        &mut self,
        removed: impl Fn(PatchKind) -> bool,
        keep: impl FnMut(&Patch) -> bool,
    ) {
        self.strip(removed, keep);
        self.sweep();
    }

    /// Takes every kind `removed` picks off every slot `keep` refuses, but
    /// leaves a slot whose last kind went patched until the next `sweep`:
    /// a breakpoint set again at the same slot in between keeps the slot
    /// as it is, and its body its machine code and its fast path's state.
    fn strip(&mut self, removed: impl Fn(PatchKind) -> bool, mut keep: impl FnMut(&Patch) -> bool) {
        for patch in self.patches.values_mut() {
            if patch.kinds.iter().any(|kind| removed(*kind)) && !keep(patch) {
                patch.kinds.retain(|kind| !removed(*kind));
            }
        }
    }

    /// Gives every slot no kind holds any more its original back, and every
    /// method no breakpoint stands in any more its fast path.
    fn sweep(&mut self) {
        let emptied: Vec<(usize, usize)> = self
            .patches
            .iter()
            .filter(|(_, patch)| patch.kinds.is_empty())
            .map(|(key, _)| *key)
            .collect();
        let mut restored = Vec::with_capacity(emptied.len());
        for key in emptied {
            if let Some(patch) = self.patches.remove(&key) {
                restored.push(patch);
                if self
                    .past_once
                    .is_some_and(|past| (past.body, past.index) == key)
                {
                    self.past_once = None;
                }
                if self
                    .counted_reach
                    .as_ref()
                    .is_some_and(|reach| (reach.body, reach.index) == key)
                {
                    self.counted_reach = None;
                }
            }
        }
        self.restore_all(restored);
        self.switch_fast_paths_back();
    }

    /// Every patched body's code id: a full collection keeps them, as it
    /// keeps a running body's, so that the id a patched body was given
    /// never names another body.
    pub(crate) fn patched_code_ids(&self, mutator: &Mutator<'_>) -> Vec<CodeId> {
        self.patches
            .values()
            .filter_map(|patch| mutator.heap.minted_code_id(&patch.code))
            .collect()
    }

    /// Sends `event` to the debugger, if one is attached; one that is gone
    /// is noticed where the interpreter next talks to it.
    pub(super) fn report(&self, event: Event) {
        if let Some(events) = &self.events {
            let _ = events.send(event);
        }
    }

    /// The states of the method breakpoints, in the order they were set.
    fn method_states(&self) -> Vec<MethodBreakpointState> {
        self.methods
            .iter()
            .map(|entry| MethodBreakpointState {
                id: entry.id,
                verified: entry.verified,
            })
            .collect()
    }

    /// The number the next breakpoint takes, taken.
    fn take_id(&mut self) -> BreakpointId {
        let id = BreakpointId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// The states of the breakpoints of the module at `position`.
    fn states(&self, position: usize) -> Vec<BreakpointState> {
        self.modules[position]
            .lines
            .iter()
            .map(|line| BreakpointState {
                id: line.id,
                offset: line.offset,
                statement: line.statement,
            })
            .collect()
    }
}

/// Replaces every line breakpoint of `module` by `requested`, each
/// resolved against the module's bodies if it is built, under a new id
/// and with no hit counted, and answers their states
/// (`Command::SetBreakpoints`). Only the slots the two sets do not share
/// change: a slot the old set and the new both patch stays patched, so
/// that sending the same set again frees no machine code and switches no
/// fast path.
pub(crate) fn set_line_breakpoints(
    mutator: &mut Mutator<'_>,
    module: ModuleName,
    requested: Vec<LineBreakpoint>,
) -> Event {
    let table = &mut mutator.breakpoints;
    let position = match table.modules.iter().position(|held| held.name == module) {
        Some(position) => {
            let old: Vec<BreakpointId> = table.modules[position]
                .lines
                .iter()
                .map(|line| line.id)
                .collect();
            for id in old {
                table.strip(|kind| kind.is_breakpoint(id), |_| false);
            }
            position
        }
        None => {
            table.modules.push(ModuleBreakpoints {
                name: module.clone(),
                lines: Vec::new(),
            });
            table.modules.len() - 1
        }
    };
    let mut lines = Vec::with_capacity(requested.len());
    for breakpoint in requested {
        lines.push(LineBreakpointRecord {
            id: table.take_id(),
            offset: breakpoint.offset,
            statement: None,
            hit_condition: breakpoint.hit_condition,
            condition: breakpoint.condition,
            log: breakpoint.log,
            hits: 0,
            compiled: CompiledConditions::default(),
        });
    }
    let empty = lines.is_empty();
    table.modules[position].lines = lines;
    resolve_module(mutator, position);
    mutator.breakpoints.sweep();
    let breakpoints = mutator.breakpoints.states(position);
    if empty {
        // A module without breakpoints holds no entry.
        mutator.breakpoints.modules.remove(position);
    }
    settle(mutator);
    Event::Breakpoints {
        module,
        breakpoints,
    }
}

/// The module `name` names was built, or its bodies
/// replaced by an install: its line and method breakpoints are resolved
/// against its current bodies, and a change reported unasked. A slot of a
/// body no longer current keeps its patch, so that a frame still running
/// it stops there. `name` is the built module's own; a module's line
/// breakpoints are set under its exact name, as a frame's location names
/// it, while a method breakpoint's name may cover every version.
pub(crate) fn module_built(mutator: &mut Mutator<'_>, name: &ModuleName) {
    if let Some(position) = mutator
        .breakpoints
        .modules
        .iter()
        .position(|held| held.name == *name)
    {
        resolve_and_report(mutator, position);
    }
    if mutator
        .breakpoints
        .methods
        .iter()
        .any(|entry| entry.method.class.module.covers(name))
    {
        let before: Vec<bool> = mutator
            .breakpoints
            .methods
            .iter()
            .map(|entry| entry.verified)
            .collect();
        resolve_methods(mutator, Some(name));
        let table = &mutator.breakpoints;
        if table
            .methods
            .iter()
            .zip(&before)
            .any(|(entry, verified)| entry.verified != *verified)
        {
            table.report(Event::MethodBreakpoints(table.method_states()));
        }
    }
    settle(mutator);
}

/// Replaces every method breakpoint by one for each of `requested`, each
/// set on its method if its module declares it, and answers their states
/// (`Command::SetMethodBreakpoints`). As for line breakpoints, only the
/// slots the two sets do not share change.
pub(crate) fn set_method_breakpoints(
    mutator: &mut Mutator<'_>,
    requested: Vec<MethodBreakpoint>,
) -> Event {
    let table = &mut mutator.breakpoints;
    let old: Vec<BreakpointId> = table.methods.iter().map(|entry| entry.id).collect();
    for id in old {
        table.strip(|kind| kind.is_breakpoint(id), |_| false);
    }
    let methods = requested
        .into_iter()
        .map(|method| MethodBreakpointEntry {
            id: table.take_id(),
            method,
            bodies: Vec::new(),
            verified: false,
            hits: 0,
            compiled: CompiledConditions::default(),
        })
        .collect();
    table.methods = methods;
    table.refresh_follows_unwinds();
    resolve_methods(mutator, None);
    mutator.breakpoints.sweep();
    settle(mutator);
    Event::MethodBreakpoints(mutator.breakpoints.method_states())
}

/// Sets the run to cursor's target: the statement `offset` names in the
/// module `module` names, resolved as a line breakpoint is, every slot of
/// it patched for any activation; the top frame goes past the slot it
/// stands at once, as a step's does, so that a target where it stands
/// stops at the next pass. The reason it is refused, its module not built
/// or no statement at or after the offset, otherwise.
pub(crate) fn run_to(
    mutator: &mut Mutator<'_>,
    module: &ModuleName,
    offset: u32,
) -> Result<(), &'static str> {
    let Some(resolution) = resolve(mutator, module, &[offset]) else {
        return Err(NOT_BUILT);
    };
    let slots = match (resolution.statements.first(), resolution.slots.first()) {
        (Some(Some(_)), Some(slots)) if !slots.is_empty() => slots,
        _ => return Err(NO_STATEMENT),
    };
    for (code, index) in slots {
        let method = resolution.fast_path_methods.get(&address(code));
        mutator
            .breakpoints
            .add(code, *index, PatchKind::RunTo, method);
        mutator.heap.code_id(code);
    }
    settle(mutator);
    if let Some(top) = mutator.heap.top_activation() {
        let code = mutator.heap.activation_code(top);
        let standing = PastOnce {
            activation: top,
            body: address(&code),
            index: mutator.heap.activation_program_counter(top),
            after: AfterPast::Nothing,
        };
        mutator.breakpoints.go_past_once(standing);
    }
    Ok(())
}

/// Sets every method breakpoint -- of the module named `module`, or every
/// one for `None` -- on its method's current body in every built module of
/// that name that declares the method, as a line breakpoint resolves in
/// each (`module_bodies`): its entry, its returns and the non-local
/// returns of the blocks the compiler lowered inline in it. One whose
/// method is gone keeps its patches on the bodies it patched, which
/// frames may still run, and is no longer verified.
fn resolve_methods(mutator: &mut Mutator<'_>, module: Option<&ModuleName>) {
    for position in 0..mutator.breakpoints.methods.len() {
        let entry = &mutator.breakpoints.methods[position];
        if module.is_some_and(|module| !entry.method.class.module.covers(module)) {
            continue;
        }
        let request = entry.method.clone();
        let id = entry.id;
        let found = find_methods(mutator, &request);
        mutator.breakpoints.methods[position].verified = !found.is_empty();
        for (mixin, method) in found {
            patch_method(mutator, id, &mixin, &method);
            let bodies = &mut mutator.breakpoints.methods[position].bodies;
            if !bodies.iter().any(|body| Rc::ptr_eq(body, &method.code)) {
                bodies.push(Rc::clone(&method.code));
            }
        }
    }
}

/// The method `request` names in every built module of its module's name
/// that declares it, each with the instance side of the level that
/// declares it.
fn find_methods(
    mutator: &Mutator<'_>,
    request: &MethodBreakpoint,
) -> Vec<(Rc<Mixin>, Rc<MixinMethod>)> {
    let mut found = Vec::new();
    for id in mutator.heap.mixin_ids() {
        let Some(mixin) = mutator.heap.mixin(id) else {
            continue;
        };
        if mixin.is_class_side() {
            continue;
        }
        let (root, path) = mutator.path_from_module_root(id);
        let named = mutator
            .heap
            .mixin(root)
            .is_some_and(|root| request.class.module.names(&root))
            && path.len() == request.class.path.len()
            && path
                .iter()
                .zip(&request.class.path)
                .all(|(declared, named)| declared.as_str() == named);
        if !named {
            continue;
        }
        let side = if request.class_side {
            mixin.class_side.clone()
        } else {
            Some(Rc::clone(&mixin))
        };
        let method = side.and_then(|side| {
            side.compiled_methods()
                .find(|method| method.selector.as_str() == request.selector)
                .cloned()
        });
        if let Some(method) = method {
            found.push((mixin, method));
        }
    }
    found
}

/// Patches `method`'s body, a member of the level of `mixin`, for the
/// method breakpoint `id`: its first statement start -- index 1 when its
/// first instruction makes its indirection vector, which runs before
/// every statement -- and each of its returns, the body's own and the
/// non-local returns of every block the compiler lowered inline in it, a
/// fallback closure or a block the reference lowering sends, so that both
/// lowerings stop at the same returns.
fn patch_method(
    mutator: &mut Mutator<'_>,
    id: BreakpointId,
    mixin: &Rc<Mixin>,
    method: &Rc<MixinMethod>,
) {
    let code = &method.code;
    let entry = super::stepping::first_statement(code);
    let table = &mut mutator.breakpoints;
    table.add(code, entry, PatchKind::Entry(id), Some(method));
    for (index, instruction) in code.instructions().iter().enumerate() {
        if matches!(
            instruction,
            Instruction::Return { .. }
                | Instruction::ImplicitReturn { .. }
                | Instruction::ReturnSlotIfFilled { .. }
        ) {
            table.add(code, index, PatchKind::Exit(id), Some(method));
        }
    }
    mutator.heap.code_id(code);
    let described: HashSet<usize, IdentityBuildHasher> = Cache::level(mutator, mixin)
        .iter()
        .filter(|(_, metadata)| metadata.is_some())
        .map(|(body, _)| address(body))
        .collect();
    // Each block once, however many bodies make it.
    let mut pending: Vec<Rc<CompiledCode>> = vec![Rc::clone(code)];
    let mut walked: HashSet<usize, IdentityBuildHasher> = HashSet::default();
    while let Some(body) = pending.pop() {
        if !walked.insert(address(&body)) {
            continue;
        }
        if !Rc::ptr_eq(&body, code) {
            for (index, instruction) in body.instructions().iter().enumerate() {
                if matches!(instruction, Instruction::NonLocalReturn { .. }) {
                    mutator
                        .breakpoints
                        .add(&body, index, PatchKind::Exit(id), None);
                    mutator.heap.code_id(&body);
                }
            }
        }
        if described.contains(&address(&body)) {
            pending.extend(inlined_blocks(&body));
        }
    }
}

/// Removes every breakpoint, each slot no patch of `PATCH_STATEMENTS` holds
/// given its original back, ends any step, drops a stop not served yet
/// and puts the step filters and the exception breakpoints back to their
/// default: the debugger that set them is gone or replaced.
pub(crate) fn clear(mutator: &mut Mutator<'_>) {
    super::stepping::end(mutator);
    let table = &mut mutator.breakpoints;
    // `PATCH_STATEMENTS`'s patches stay: they are the mode's, not
    // the debugger's, and the mode resolves each body once.
    table.remove_kinds(|kind| !kind.is_stress(), |_| false);
    table.modules.clear();
    table.methods.clear();
    // The marks are the attachment's, and go with it.
    table.marks.clear();
    table.refresh_follows_unwinds();
    table.reported_home = None;
    table.past_once = None;
    table.counted_reach = None;
    table.pending_stop = None;
    table.pending_exception = None;
    table.unwound_exit = None;
    table.exit_failure = None;
    table.terminating = false;
    table.step_filters = StepFilters::default();
    table.filter_decisions.forget();
    table.exceptions = ExceptionBreakpoints::default();
    settle(mutator);
}

/// Every body a slot of which the table patched or restored since it was last
/// asked, once each, by the code ids, which a run numbers alike every time. In
/// the order of the bodies' addresses, which the host's allocator decides, a
/// copy that inlined one of two bodies changed together, and whose own body is
/// the other, would be freed for the one in one run and with the other in the
/// next: the trace's events and `JitStatistics::invalidated_copies` tell the
/// two apart.
fn take_changed(mutator: &mut Mutator<'_>) -> Vec<Rc<CompiledCode>> {
    let mut changed = std::mem::take(&mut mutator.breakpoints.changed);
    let mut seen: HashSet<usize, IdentityBuildHasher> = HashSet::default();
    changed.retain(|code| seen.insert(address(code)));
    // Those without an id come first: no copy names one, so their order frees
    // the same.
    changed.sort_by_cached_key(|code| mutator.heap.minted_code_id(code).map(CodeId::index));
    changed
}

/// Settles what the table changed since it last did: the machine code of
/// every body a slot of which it patched or restored is freed, with every
/// optimized copy that inlined the body (`jit::free_for_patch`), so that
/// the body is compiled again with its patches lowered as exits, and a frame
/// that stands in code freed so leaves it as its callee returns
/// (`jit::give_up_for_patches`); and once
/// a method's fast path was switched, every cache is vacated and every
/// optimized copy freed, since each recorded what the fast path decided,
/// a copy that inlined a quick method without naming its body among them
/// (`docs/design/debugger.md`, "A breakpoint in a method with a fast
/// path"). Setting a breakpoint is rare, so neither costs a send a check.
pub(crate) fn settle(mutator: &mut Mutator<'_>) {
    let changed = take_changed(mutator);
    for code in &changed {
        crate::jit::free_for_patch(mutator, code);
    }
    crate::jit::give_up_for_patches(mutator, &changed);
    mutator.reclaim_unlinked();
    if std::mem::take(&mut mutator.breakpoints.fast_paths_switched) {
        crate::interpreter::inline_cache::vacate_every_cache(
            mutator,
            crate::trace_events::VacateCause::Breakpoint,
        );
        crate::jit::invalidate_all_optimized(
            mutator,
            crate::trace_events::InvalidationCause::Breakpoint,
        );
    }
}

/// `resolve_module`, reporting the module's breakpoints when a statement
/// changed.
fn resolve_and_report(mutator: &mut Mutator<'_>, position: usize) {
    let before: Vec<Option<Span>> = mutator.breakpoints.modules[position]
        .lines
        .iter()
        .map(|line| line.statement)
        .collect();
    resolve_module(mutator, position);
    let table = &mutator.breakpoints;
    let changed = table.modules[position]
        .lines
        .iter()
        .zip(&before)
        .any(|(line, before)| line.statement != *before);
    if changed {
        table.report(Event::Breakpoints {
            module: table.modules[position].name.clone(),
            breakpoints: table.states(position),
        });
    }
}

/// Resolves the breakpoints of the module at `position` against its
/// current bodies: each is patched at its statement's slots, and its
/// patch on a current body it no longer stands at removed. A module not
/// built leaves them as they are.
fn resolve_module(mutator: &mut Mutator<'_>, position: usize) {
    let table = &mutator.breakpoints;
    let name = table.modules[position].name.clone();
    let offsets: Vec<u32> = table.modules[position]
        .lines
        .iter()
        .map(|line| line.offset)
        .collect();
    if offsets.is_empty() {
        return;
    }
    let Some(resolution) = resolve(mutator, &name, &offsets) else {
        return;
    };
    let table = &mut mutator.breakpoints;
    let ids: Vec<BreakpointId> = table.modules[position]
        .lines
        .iter()
        .map(|line| line.id)
        .collect();
    for (line, statement) in table.modules[position]
        .lines
        .iter_mut()
        .zip(&resolution.statements)
    {
        line.statement = *statement;
    }
    for (id, slots) in ids.into_iter().zip(&resolution.slots) {
        table.strip(
            |kind| kind.is_breakpoint(id),
            |patch| {
                !resolution.walked.contains(&address(&patch.code))
                    || slots
                        .iter()
                        .any(|(code, index)| Rc::ptr_eq(code, &patch.code) && *index == patch.index)
            },
        );
        for (code, index) in slots {
            let method = resolution.fast_path_methods.get(&address(code));
            table.add(code, *index, PatchKind::Line(id), method);
            // A full collection keeps a patched body's id
            // (`Breakpoints::patched_code_ids`); one without an id yet is
            // given one, as a running body is.
            mutator.heap.code_id(code);
        }
    }
    table.sweep();
}

/// The ids of the root mixins, instance sides, of the modules `name`
/// names, as `FrameLocation::module` names a module: by their id, and by
/// their version where `name` gives one.
fn module_roots(mutator: &Mutator<'_>, name: &ModuleName) -> Vec<MixinId> {
    mutator
        .heap
        .mixin_ids()
        .into_iter()
        .filter(|id| {
            mutator.heap.enclosing_mixin_id(*id).is_none()
                && mutator
                    .heap
                    .mixin(*id)
                    .is_some_and(|mixin| !mixin.is_class_side() && name.names(&mixin))
        })
        .collect()
}

/// The current text of the module `name` names: a built program
/// module's, as the last install left it; a shipped module's shipped
/// text, which needs no build, taken from the binary's tables and never
/// from the heap. `None` for a module neither has, and for a program
/// module without text (an image built with its source stripped). A
/// built module is shipped as its root says (`Mixin::shipped`); one not
/// built yet is a shipped one only by a shipped module's id, which no
/// program's module may declare (`docs/design/modules.md`, decision 9).
/// A text is one module's: a name without a version that covers built
/// modules of several versions names none of them, and answers `None`
/// rather than one picked by the order the heap registered them in.
pub(crate) fn module_text(mutator: &Mutator<'_>, name: &ModuleName) -> Option<String> {
    let roots: Vec<(MixinId, Rc<Mixin>)> = module_roots(mutator, name)
        .into_iter()
        .filter_map(|id| Some((id, mutator.heap.mixin(id)?)))
        .collect();
    let mut modules = roots.iter().map(|(_, root)| ModuleName::of_root(root));
    if let Some(first) = modules.next()
        && modules.any(|other| other != first)
    {
        return None;
    }
    match roots.into_iter().next() {
        Some((_, root)) if root.shipped => {
            Some(String::from(&*shipped_module_text(root.name.as_str())))
        }
        Some((id, _)) => mutator.heap.module_source(id),
        None => {
            let shipped = name
                .version
                .is_none()
                .then(|| shipped_module_named_by_id(&name.id))
                .flatten()?;
            Some(String::from(&*shipped_module_text(shipped)))
        }
    }
}

/// Resolves `offsets` against every current body of the module whose
/// root class is named `name`: for each, the first statement starting at
/// or after it, and the slot of every body with a statement of that span.
/// `None` while no module of that name is built.
fn resolve(mutator: &mut Mutator<'_>, name: &ModuleName, offsets: &[u32]) -> Option<Resolution> {
    let (bodies, fast_path_methods) = module_bodies(mutator, name)?;
    let walked = bodies.iter().map(|(code, _)| address(code)).collect();
    let statements: Vec<Option<Span>> = offsets
        .iter()
        .map(|offset| first_statement_from(&bodies, *offset))
        .collect();
    let slots = statements
        .iter()
        .map(|statement| statement.map_or_else(Vec::new, |statement| slots_of(&bodies, statement)))
        .collect();
    Some(Resolution {
        statements,
        slots,
        walked,
        fast_path_methods,
    })
}

/// Every current body of the module whose root class is named `name` --
/// every level's members, both sides, and every block they create -- with
/// its metadata, compiled again, and every method of the module with a
/// fast path, by its body's address; `None` while no such module is
/// built.
fn module_bodies(
    mutator: &mut Mutator<'_>,
    name: &ModuleName,
) -> Option<(PairedBodies, IdentityMap<usize, Rc<MixinMethod>>)> {
    let ids = mutator.heap.mixin_ids();
    let roots = module_roots(mutator, name);
    if roots.is_empty() {
        return None;
    }
    let mut bodies = Vec::new();
    let mut fast_path_methods = IdentityMap::default();
    for id in ids {
        let Some(mixin) = mutator.heap.mixin(id) else {
            continue;
        };
        // A class side is compiled again with its instance side.
        if mixin.is_class_side() {
            continue;
        }
        let (module_root, _) = mutator.path_from_module_root(id);
        if roots.contains(&module_root) {
            let sides = std::iter::once(&mixin).chain(mixin.class_side.as_ref());
            for method in sides.flat_map(|side| side.compiled_methods()) {
                if method.recognized_fast_path().is_some() {
                    fast_path_methods.insert(address(&method.code), Rc::clone(method));
                }
            }
            bodies.extend(Cache::level(mutator, &mixin));
        }
    }
    Some((bodies, fast_path_methods))
}

/// The span of the first statement with instructions that starts at or
/// after `offset` in any of `bodies`; of two starting together, the
/// outer.
fn first_statement_from(bodies: &PairedBodies, offset: u32) -> Option<Span> {
    breakable(bodies)
        .map(|(_, entry_span, _)| entry_span)
        .filter(|span| span.start >= offset)
        .min_by_key(|span| (span.start, std::cmp::Reverse(span.end)))
}

/// The slot of every statement of `bodies` whose span is `statement`:
/// its body and its first instruction.
fn slots_of(bodies: &PairedBodies, statement: Span) -> Vec<(Rc<CompiledCode>, usize)> {
    let mut slots: Vec<(Rc<CompiledCode>, usize)> = Vec::new();
    for (code, span, index) in breakable(bodies) {
        if span == statement
            && !slots
                .iter()
                .any(|(held, held_index)| Rc::ptr_eq(held, code) && *held_index == index)
        {
            slots.push((Rc::clone(code), index));
        }
    }
    slots
}

/// Every statement of `bodies` a breakpoint can stand at -- one that
/// compiled to an instruction of its body -- with its body, its span and
/// its first instruction's index. A body without metadata has none.
pub(crate) fn breakable(
    bodies: &PairedBodies,
) -> impl Iterator<Item = (&Rc<CompiledCode>, Span, usize)> {
    bodies.iter().flat_map(|(code, metadata)| {
        metadata
            .iter()
            .flat_map(|metadata| metadata.statements.iter())
            .filter_map(move |entry| {
                let index = usize::try_from(entry.instructions.start).ok()?;
                (!entry.instructions.is_empty() && index < code.instruction_count())
                    .then_some((code, entry.span, index))
            })
    })
}

/// A body's address, which names it while it lives: what a patch and the
/// token key it by.
pub(crate) fn address(code: &Rc<CompiledCode>) -> usize {
    Rc::as_ptr(code).addr()
}

impl Mutator<'_> {
    /// Whether no breakpoint is set: the hooks of a module's build skip
    /// their walk then.
    pub(crate) fn has_no_breakpoints(&self) -> bool {
        self.breakpoints.is_empty()
    }

    /// A module's root class was built: what an agent knows of module
    /// texts is stale (`Command::ModuleText`). A build before any agent
    /// attached is no change an agent could have seen, so that the
    /// revision is 0 at the first stop of a program loaded before it.
    pub(crate) fn note_module_built(&mut self) {
        self.breakpoints.raise_text_revision_if_attached();
    }
}

/// `PATCH_STATEMENTS`'s side of the safepoint (`Interpreter::set_stress`):
/// every running activation's body the mode has not resolved yet, from the top
/// down to the first whose body it has, gets every statement start its metadata
/// names patched with a breakpoint that never stops, and the machine code of
/// every body patched is freed (`settle`), so that every statement start of
/// such a body is a `Breakpoint` slot, interpreted or lowered as an exit. The
/// walk stops at the first body resolved before, which keeps a deep recursion's
/// safepoints from walking its whole stack. A body is found at its first entry:
/// the mode's hold brings an interpreted push here with its frame on top, and a
/// body is compiled only at its second entry. A push in machine code never
/// takes the hold, which lowers no depth limit, so a body first entered there
/// -- under the stress mode `COMPILE_EARLY`, or called by the machine code of a
/// body without metadata -- is missed unless a later safepoint finds it above
/// every resolved frame (`docs/design/debugger.md`, "The stress mode
/// `PATCH_STATEMENTS`"). A body without metadata -- an image's without source
/// -- is resolved to no slot.
#[cfg(debug_assertions)]
pub(crate) fn patch_running_for_stress(mutator: &mut Mutator<'_>) {
    let mut next = ScopeCursor::innermost(&mutator.heap);
    while let Some(scope) = next
        && scope.name().is_some()
    {
        let code = scope.code(&mutator.heap);
        if mutator.breakpoints.stressed.contains_key(&address(&code)) {
            break;
        }
        let frame = StackFrame::of_scope(&mutator.heap, scope);
        let (code, _, metadata) = super::stack::body(mutator, &frame);
        let starts: Vec<usize> = metadata
            .iter()
            .flat_map(|metadata| metadata.statements.iter())
            .filter_map(|entry| {
                let index = usize::try_from(entry.instructions.start).ok()?;
                (!entry.instructions.is_empty() && index < code.instruction_count())
                    .then_some(index)
            })
            .collect();
        let slots: Vec<(usize, PatchKind)> = starts
            .iter()
            .map(|index| (*index, PatchKind::Stress))
            .collect();
        mutator.breakpoints.add_all(&code, &slots, None);
        if !starts.is_empty() {
            mutator.heap.code_id(&code);
        }
        let stressed = &mut mutator.breakpoints.stressed;
        // A dead body's entry only reserves its allocation: the dead are
        // forgotten whenever the table reaches a power of two past the
        // floor, so that it grows with the bodies alive, not with every
        // body that ever ran.
        if stressed.len() >= STRESSED_FLOOR && stressed.len().is_power_of_two() {
            stressed.retain(|_, body| body.strong_count() > 0);
        }
        stressed.insert(address(&code), Rc::downgrade(&code));
        // A sender suspended into its frame object is resolved once it is
        // resumed, at the safepoint its frame next reaches on top.
        next = held::sender(mutator, scope);
    }
    settle(mutator);
}

/// The stress mode `PATCH_STATEMENTS` is switched off: every slot only its
/// patches held gets its original back, the bodies it resolved are
/// forgotten.
#[cfg(debug_assertions)]
pub(crate) fn end_stress(mutator: &mut Mutator<'_>) {
    let table = &mut mutator.breakpoints;
    table.remove_kinds(PatchKind::is_stress, |_| false);
    table.stressed.clear();
    settle(mutator);
}

#[cfg(debug_assertions)]
impl Breakpoints {
    /// A step went on from a suspended frame.
    pub(crate) fn count_step_from_suspended(&mut self) {
        self.steps_from_suspended += 1;
    }

    /// How many times a step went on from a suspended frame.
    pub(crate) fn steps_from_suspended(&self) -> usize {
        self.steps_from_suspended
    }

    /// A walk asked a frame for its sender.
    pub(crate) fn count_sender_asked(&mut self) {
        self.senders_asked += 1;
    }

    /// How many times a walk asked a frame for its sender.
    pub(crate) fn senders_asked(&self) -> u64 {
        self.senders_asked
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{Breakpoints, OneShot, PatchKind, address};
    use crate::bytecode::{CompactInstruction, CompiledCode};
    use crate::debugger::remote::BreakpointId;
    use crate::debugger::stepping::Holder;

    /// A method of several statements, compiled: a body with slots enough
    /// for overlapping sets of patches.
    fn method_of_several_statements() -> Rc<CompiledCode> {
        let source = indoc::indoc! {"
            class Patched = (
            ) (
              run: other = (
                other print: 1.
                other print: 2.
                other print: 3.
                other print: 4.
                ^other
              )
            )
        "};
        let module = ns_syntax::parse(source).expect("parse");
        let resolved = match crate::resolve(
            module,
            Rc::from(source),
            crate::SourceOrigin::File(std::path::PathBuf::from("patched.ns")),
        ) {
            Ok(resolved) => resolved,
            Err(_) => panic!("does not resolve"),
        };
        let method = resolved
            .module
            .root_class
            .instance_side
            .methods()
            .next()
            .expect("a method");
        Rc::new(crate::compiler::compile_method(
            method,
            &resolved.bindings,
            crate::compiler::Lowering::Optimized,
            None,
        ))
    }

    /// The bodies a step's end restores are freed in the order of their ids,
    /// whatever order the allocator placed them in.
    // spec: vm.compiler.boot-path-invisible
    #[test]
    fn the_bodies_changed_are_freed_by_their_ids() {
        let mut interpreter = crate::Interpreter::bootstrap();
        let mut bodies: Vec<Rc<CompiledCode>> =
            (0..8).map(|_| method_of_several_statements()).collect();
        // Numbered against the order of their addresses.
        bodies.sort_by_key(|code| std::cmp::Reverse(address(code)));
        interpreter.enter(|mutator| {
            for body in &bodies {
                mutator.heap.code_id(body);
            }
            for body in &bodies {
                let slots = [0, 1].map(|index| (index, PatchKind::OneShot(one_shot())));
                mutator.breakpoints.add_all(body, &slots, None);
            }
            mutator.breakpoints.remove_one_shots();
            let changed = super::take_changed(mutator);
            assert_eq!(changed.len(), bodies.len(), "each once");
            for (changed, body) in changed.iter().zip(&bodies) {
                assert!(Rc::ptr_eq(changed, body));
            }
        });
    }

    fn one_shot() -> OneShot {
        OneShot {
            holder: Holder::Left,
            stops: true,
            records: false,
            leaves: false,
        }
    }

    /// Whether the table's changes since it last settled name `code`.
    fn takes_changed(table: &mut Breakpoints, code: &Rc<CompiledCode>) -> bool {
        let changed = std::mem::take(&mut table.changed);
        changed.iter().any(|held| Rc::ptr_eq(held, code))
    }

    /// A user's line breakpoint and a step's one-shots patch overlapping
    /// sets of one body, a one-shot twice at one slot: every slot keeps
    /// the instruction it held first, the slot the line breakpoint
    /// shares with a one-shot stays patched once the step ends, and only
    /// a change of a slot names the body changed, for its machine code to
    /// be freed.
    // spec: bytecode.compact.breakpoint
    // spec: vm.compiler.patch-kept-with-its-body
    #[test]
    fn overlapping_breakpoints_and_one_shots_keep_every_original() {
        let code = method_of_several_statements();
        let count = code.instruction_count();
        assert!(count >= 6, "the body has slots enough");
        let slots: Vec<CompactInstruction> = (0..count).map(|index| code.slot(index)).collect();
        let line = BreakpointId(1);
        let mut table = Breakpoints::default();

        for index in [1, 3] {
            table.add(&code, index, PatchKind::Line(line), None);
        }
        assert!(takes_changed(&mut table, &code));

        // A one-shot at a slot only the line breakpoint patched changes
        // no slot.
        table.add_one_shot(&code, 3, one_shot());
        assert!(!takes_changed(&mut table, &code));

        for index in [5, 3, 2, 5, 4] {
            table.add_one_shot(&code, index, one_shot());
        }
        assert!(takes_changed(&mut table, &code));
        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(
                code.is_patched(index),
                (1..=5).contains(&index),
                "slot {index}"
            );
            assert_eq!(code.original(index), *slot, "slot {index}");
        }
        let kinds = |table: &Breakpoints, index: usize| {
            table
                .patches
                .get(&(address(&code), index))
                .map_or(0, |patch| patch.kinds.len())
        };
        assert_eq!(kinds(&table, 3), 3, "the line breakpoint and two one-shots");
        assert_eq!(kinds(&table, 5), 2, "a one-shot each time a step sets one");

        table.remove_one_shots();
        assert!(takes_changed(&mut table, &code));
        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(
                code.is_patched(index),
                [1, 3].contains(&index),
                "slot {index}"
            );
            assert_eq!(code.original(index), *slot, "slot {index}");
        }
        assert_eq!(kinds(&table, 3), 1);
        assert_eq!(kinds(&table, 2), 0);

        // A step's end with no one-shot left changes nothing.
        table.remove_one_shots();
        assert!(!takes_changed(&mut table, &code));

        table.remove_kinds(|kind| kind.is_breakpoint(line), |_| false);
        assert!(takes_changed(&mut table, &code));
        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(code.slot(index), *slot, "slot {index}");
        }
        assert!(!code.has_patches() && table.patches.is_empty());
    }

    /// A flood's one-shots added at once leave the table and the body as
    /// adding them one by one does, over a line breakpoint that shares a
    /// slot with them, and so does the end of the step: the slots the
    /// table holds patched, every original the instruction emitted there.
    // spec: bytecode.compact.breakpoint
    // spec: vm.compiler.patch-kept-with-its-body
    #[test]
    fn one_shots_added_at_once_are_as_one_by_one() {
        let batched = method_of_several_statements();
        let single = method_of_several_statements();
        let count = batched.instruction_count();
        let emitted: Vec<CompactInstruction> =
            (0..count).map(|index| batched.slot(index)).collect();
        let line = BreakpointId(1);
        let mut batched_table = Breakpoints::default();
        let mut single_table = Breakpoints::default();
        batched_table.add(&batched, 3, PatchKind::Line(line), None);
        single_table.add(&single, 3, PatchKind::Line(line), None);
        let one_shots: Vec<(usize, OneShot)> = [5, 3, 2, 5, 4]
            .into_iter()
            .map(|index| (index, one_shot()))
            .collect();
        batched_table.add_one_shots(&batched, &one_shots);
        for (index, one_shot) in &one_shots {
            single_table.add_one_shot(&single, *index, *one_shot);
        }
        let alike = |batched_table: &Breakpoints,
                     single_table: &Breakpoints,
                     patched: &[usize],
                     step: &str| {
            for (index, original) in emitted.iter().enumerate() {
                for code in [&batched, &single] {
                    assert_eq!(
                        code.is_patched(index),
                        patched.contains(&index),
                        "{step}: patched {index}"
                    );
                    assert_eq!(code.original(index), *original, "{step}: original {index}");
                }
                assert_eq!(
                    batched.slot(index),
                    single.slot(index),
                    "{step}: slot {index}"
                );
                assert_eq!(
                    batched.original(index),
                    single.original(index),
                    "{step}: original {index}"
                );
                let kinds = |table: &Breakpoints, code: &Rc<CompiledCode>| {
                    table
                        .patches
                        .get(&(address(code), index))
                        .map(|patch| patch.kinds.len())
                };
                assert_eq!(
                    kinds(batched_table, &batched),
                    kinds(single_table, &single),
                    "{step}: kinds {index}"
                );
            }
        };
        alike(
            &batched_table,
            &single_table,
            &[2, 3, 4, 5],
            "the one-shots added",
        );
        assert!(takes_changed(&mut batched_table, &batched));
        assert!(takes_changed(&mut single_table, &single));

        batched_table.remove_one_shots();
        single_table.remove_one_shots();
        alike(&batched_table, &single_table, &[3], "the step ended");
        assert!(takes_changed(&mut batched_table, &batched));
        assert!(takes_changed(&mut single_table, &single));
        assert!(batched.is_patched(3) && batched.has_patches());
    }
}
