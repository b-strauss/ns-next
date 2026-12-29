//! The `profile` category's table (`TraceCategory::Profile`): how often a
//! run left machine code, and how -- each leaf call, each exit, each stub
//! that declined -- by kind, by call site and by receiver application,
//! counted where the decision is made and delivered as summaries rather
//! than as an event per occurrence, so that the trace's queue never grows
//! with the run.
//!
//! The table lives in the JIT's state (`JitState::profile`), `Some`
//! exactly while the category is on, and is written by Rust alone: an
//! entry into machine code hands it the counting leaves
//! (`jit::leaves::counting_table`) instead of the plain ones, which hold
//! nothing of the profile, and the exit handler counts behind one test of
//! it, so that machine code is the same byte for byte with and without
//! the category (`r[vm.machine.tracing-changes-nothing]`) and a run
//! without it pays nothing in its leaves. A key holds no handle and no
//! name (`r[vm.handle.trace-holds-no-handle]`): a site is its body, held
//! weakly -- so that the table keeps no body alive and the run's liveness
//! decisions are the same with and without it, while the allocation the
//! `Weak` keeps lets no other body take its address -- named and numbered
//! at the first flush after it is first counted at, where every category
//! names its bodies (`at_flush`), so that a leaf changes nothing another
//! category delivers and a body that dies before the delivery keeps its
//! counts, its name and its description; and an instruction index. A
//! receiver is its application's dispatch id, named before a full
//! collection reclaims the id (`name_receivers`). The table is taken,
//! emptied and delivered at the flush of a host run's end and of every
//! debugger stop (`deliver`), never at the other flushes.

use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::builtins::primitive::{MirrorPrimitive, mirror_entry};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::interpreter::Mutator;
use crate::mixin::DispatchId;

use super::names::BodyNames;
use super::{BodyName, OptimizedSwitchRefusal, Pending, PendingKind, TraceCategory};

/// What left machine code, as the profile counts it.
///
/// Its name (`ProfileKind::name`), a line's `way=`, is one word in kebab
/// case, the group,
/// followed for a kind that tells several apart by `:` and the detail:
/// `step`, `act`, `miss:refused-no-machine-entry`,
/// `mirror-method:<the row's selector>`, `exit:safepoint`,
/// `push-refused:row`. The group never holds a colon, so that the detail
/// is everything past the first one -- a mirror row's selector may hold
/// several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileKind {
    /// The generic leaf ran an instruction machine code has no template
    /// for (`step`).
    Step,
    /// The miss leaf decided a send its cell did not, with what it
    /// answered (`miss:<outcome>`).
    Miss(MissOutcome),
    /// The exit stub materialized a compiled frame by its return address
    /// (`materialize-frame`).
    MaterializeFrame,
    /// The exit stub materialized the frame it left
    /// (`materialize-innermost`).
    MaterializeInnermost,
    /// The exit stub had the compiled frames an exit leaves found, past
    /// their raw areas (`walk-exit`).
    WalkExit,
    /// The leaf stub ran a target that is no method with code (`act`).
    Act,
    /// A `SendMirror` of a leaf-safe row ran its row's leaf
    /// (`mirror:<the row's selector>`).
    Mirror(MirrorPrimitive),
    /// A method whose fast path is a leaf-safe row ran the row's leaf
    /// (`mirror-method:<the row's selector>`).
    MirrorMethod(MirrorPrimitive),
    /// The inline bump found no room and the leaf allocated (`allocate`).
    Allocate,
    /// The write barrier remembered an old object (`remember`).
    Remember,
    /// An own-slot instruction's guard was checked cold (`own-slots`).
    OwnSlots,
    /// An initializer invocation was decided (`initializer`).
    Initializer,
    /// A reified frame was divorced at its return (`divorce`).
    Divorce,
    /// A `MakeClosure`'s code ids were written afresh (`closure-site`).
    ClosureSite,
    /// An outer-local instruction's site was written afresh
    /// (`outer-local-site`).
    OuterLocalSite,
    /// A register of an activation that has its registers off the stack was
    /// read or stored by an outer-local instruction (`outer-local`).
    OuterLocal,
    /// An exit a collection may be behind asked whether its frames stand
    /// through it (`stands`).
    Stands,
    /// A future's forcing was decided (`forcing`).
    Forcing,
    /// A non-local return set out on its cut (`cut`).
    Cut,
    /// A cut walked one compiled frame further (`cut-frame`).
    CutFrame,
    /// The activation stack grew for a frame a prologue pushed
    /// (`grow-stack`).
    GrowStack,
    /// A lean body's twin was compiled (`twin`).
    Twin,
    /// A body's optimization budget ran out (`budget`).
    Budget,
    /// Machine code handed its frame to the interpreter
    /// (`exit:<exit>`), for any reason but a refused push.
    Exit(ProfileExit),
    /// A compiled call was refused before its callee was pushed, and the
    /// interpreter ran the send again (`push-refused:<stub>`), by what
    /// refused it.
    PushRefused(DeclinedStub),
    /// A compiled call of a callee without machine code, which the interpreter
    /// ran above its caller (`call-interpreted:<stub>`), by what the call
    /// reached.
    CallInterpreted(DeclinedStub),
    /// The interpreter made a send, counted at its site by how it was
    /// decided and run (`interpreted-send:<outcome>`).
    InterpretedSend(SendOutcome),
    /// The interpreter pushed a body a send decided, counted at the
    /// instruction it is entered at by the body's state in the JIT
    /// (`interpreted-entry:<state>`).
    InterpretedEntry(BodyState),
    /// A frame at a backward jump did not enter an optimized copy at the
    /// poll of its loop's head, counted at the head by why
    /// (`optimized-switch-refused:<reason>`; `jit::switch_into_optimized`).
    OptimizedSwitchRefused(OptimizedSwitchRefusal),
}

impl ProfileKind {
    /// The kind's group, as its name begins: kebab case, no colon.
    pub fn group(self) -> &'static str {
        match self {
            ProfileKind::Step => "step",
            ProfileKind::Miss(_) => "miss",
            ProfileKind::MaterializeFrame => "materialize-frame",
            ProfileKind::MaterializeInnermost => "materialize-innermost",
            ProfileKind::WalkExit => "walk-exit",
            ProfileKind::Act => "act",
            ProfileKind::Mirror(_) => "mirror",
            ProfileKind::MirrorMethod(_) => "mirror-method",
            ProfileKind::Allocate => "allocate",
            ProfileKind::Remember => "remember",
            ProfileKind::OwnSlots => "own-slots",
            ProfileKind::Initializer => "initializer",
            ProfileKind::Divorce => "divorce",
            ProfileKind::ClosureSite => "closure-site",
            ProfileKind::OuterLocalSite => "outer-local-site",
            ProfileKind::OuterLocal => "outer-local",
            ProfileKind::Stands => "stands",
            ProfileKind::Forcing => "forcing",
            ProfileKind::Cut => "cut",
            ProfileKind::CutFrame => "cut-frame",
            ProfileKind::GrowStack => "grow-stack",
            ProfileKind::Twin => "twin",
            ProfileKind::Budget => "budget",
            ProfileKind::Exit(_) => "exit",
            ProfileKind::PushRefused(_) => "push-refused",
            ProfileKind::CallInterpreted(_) => "call-interpreted",
            ProfileKind::InterpretedSend(_) => "interpreted-send",
            ProfileKind::InterpretedEntry(_) => "interpreted-entry",
            ProfileKind::OptimizedSwitchRefused(_) => "optimized-switch-refused",
        }
    }

    /// What tells apart the kinds of one group, `None` for a group of one
    /// kind: a miss's outcome, a mirror row's selector, an exit's kind, a
    /// refused push's stub, an interpreted send's outcome, an interpreted
    /// entry's state.
    pub fn detail(self) -> Option<&'static str> {
        match self {
            ProfileKind::Miss(outcome) => Some(outcome.name()),
            ProfileKind::Mirror(row) | ProfileKind::MirrorMethod(row) => {
                Some(mirror_entry(row).selector)
            }
            ProfileKind::Exit(exit) => Some(exit.name()),
            ProfileKind::PushRefused(stub) | ProfileKind::CallInterpreted(stub) => {
                Some(stub.name())
            }
            ProfileKind::InterpretedSend(outcome) => Some(outcome.name()),
            ProfileKind::InterpretedEntry(state) => Some(state.name()),
            ProfileKind::OptimizedSwitchRefused(reason) => Some(reason.name()),
            ProfileKind::Step
            | ProfileKind::MaterializeFrame
            | ProfileKind::MaterializeInnermost
            | ProfileKind::WalkExit
            | ProfileKind::Act
            | ProfileKind::Allocate
            | ProfileKind::Remember
            | ProfileKind::OwnSlots
            | ProfileKind::Initializer
            | ProfileKind::Divorce
            | ProfileKind::ClosureSite
            | ProfileKind::OuterLocalSite
            | ProfileKind::OuterLocal
            | ProfileKind::Stands
            | ProfileKind::Forcing
            | ProfileKind::Cut
            | ProfileKind::CutFrame
            | ProfileKind::GrowStack
            | ProfileKind::Twin
            | ProfileKind::Budget => None,
        }
    }

    /// The kind's name, as a line spells it: its group, and `:` and its
    /// detail where it has one.
    pub fn name(self) -> String {
        match self.detail() {
            Some(detail) => format!("{}:{detail}", self.group()),
            None => self.group().to_string(),
        }
    }
}

/// What the miss leaf answered for a send its cell did not decide
/// (`inline_cache::decide_at`): the callee entered, or the call refused
/// for one of the reasons the leaf has, which machine code does not tell
/// apart -- it refuses the call alike -- but a reader of the profile
/// does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MissOutcome {
    /// The callee's machine entry, a method's or a factory's body
    /// (`entered`).
    Entered,
    /// The stub that runs a target with no body of its own
    /// (`entered-stub`).
    EnteredStub,
    /// The site has no cache, or a `super` send has no current class or
    /// superclass: only the interpreter decides it
    /// (`refused-uncached-site`).
    RefusedUncachedSite,
    /// A factory whose body takes another count of arguments than the
    /// send places (`refused-factory-arguments`).
    RefusedFactoryArguments,
    /// The callee's body has no machine code: not yet compiled, refused,
    /// or exiting at once (`refused-no-machine-entry`).
    RefusedNoMachineEntry,
    /// The lookup found nothing, and the interpreter raises the error
    /// (`refused-unhandled`).
    RefusedUnhandled,
    /// The target has no stub machine code runs it through
    /// (`refused-no-stub-entry`).
    RefusedNoStubEntry,
}

impl MissOutcome {
    /// The outcome's name, as a kind's detail spells it: kebab case.
    pub fn name(self) -> &'static str {
        match self {
            MissOutcome::Entered => "entered",
            MissOutcome::EnteredStub => "entered-stub",
            MissOutcome::RefusedUncachedSite => "refused-uncached-site",
            MissOutcome::RefusedFactoryArguments => "refused-factory-arguments",
            MissOutcome::RefusedNoMachineEntry => "refused-no-machine-entry",
            MissOutcome::RefusedUnhandled => "refused-unhandled",
            MissOutcome::RefusedNoStubEntry => "refused-no-stub-entry",
        }
    }
}

/// Why machine code handed its frame to the interpreter, but for a
/// refused push: the JIT's exit kinds, which are the JIT's own and exist
/// only in a build with one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileExit {
    /// The interpreter re-executes the instruction: one without a
    /// template, or a template's decline (`reexecute`).
    Reexecute,
    /// A poll found a safepoint requested (`safepoint`).
    Safepoint,
    /// A debug build's read of a dead register (`dead-register`).
    DeadRegister,
    /// A speculation of optimized code failed (`trap`).
    Trap,
    /// A body's optimization budget ran out and an optimization is due
    /// (`budget-spent`).
    BudgetSpent,
    /// An allocation of optimized code found eden without room under its
    /// limit, no speculation failing (`eden-full`).
    EdenFull,
    /// A frame whose code was given up while it waited left it at its
    /// callee's return (`left-at-return`).
    LeftAtReturn,
}

impl ProfileExit {
    /// The exit's name, as a kind's detail spells it: kebab case, as a
    /// machine-code listing names the exit.
    pub fn name(self) -> &'static str {
        match self {
            ProfileExit::Reexecute => "reexecute",
            ProfileExit::Safepoint => "safepoint",
            ProfileExit::DeadRegister => "dead-register",
            ProfileExit::Trap => "trap",
            ProfileExit::BudgetSpent => "budget-spent",
            ProfileExit::EdenFull => "eden-full",
            ProfileExit::LeftAtReturn => "left-at-return",
        }
    }
}

/// What refused a compiled call, read at the exit from the cell the send
/// called through (`jit::declined_stub`): every stub's decline jumps to
/// one shared exit, which says only that the push was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeclinedStub {
    /// An accessor stub: a getter, a setter, a quick method answering a
    /// constant, the receiver or a parameter, a nested class's accessor
    /// (`accessor`).
    Accessor,
    /// The leaf stub or a mirror method stub, whose leaf declined
    /// (`leaf`).
    Leaf,
    /// A closure stub, which activates a block (`closure`).
    Closure,
    /// A row stub other than a `Float` row's -- an Array's or a
    /// ByteArray's element access, `value:sameAs:ifFail:`'s comparison of
    /// `nil`, `true` or `false`, `Object>>==`'s identity, a Symbol's `=`,
    /// an Array's or a String's size, a String's code point, a
    /// `SmallInteger`'s bit operation, `\\` or `abs` -- whose fallback, the
    /// row's leaf, declined (`row`).
    Row,
    /// A `Float` row's stub, whose fallback, the row's leaf, declined
    /// (`float`).
    Float,
    /// The refusing stub, named for a target machine code never runs
    /// (`refusing`).
    Refusing,
    /// A method body's dispatching entry, which found no copy for the
    /// receiver (`dispatching`).
    Dispatching,
    /// The miss stub, whose leaf refused the call (`miss`).
    Miss,
    /// The callee's prologue: at the depth limit, past the stack's room,
    /// with a safepoint requested, or past the depth limit within its
    /// inlined scopes (`prologue`).
    Prologue,
    /// Nothing the exit can tell: the send's site has no cell, or its cell
    /// names a polymorphic or megamorphic stub whose block or global row
    /// no longer holds the receiver's entry -- vacated or evicted since --
    /// or an address no stub and no body begins at (`unknown`).
    Unknown,
}

impl DeclinedStub {
    /// The stub's name, as a kind's detail spells it: kebab case.
    pub fn name(self) -> &'static str {
        match self {
            DeclinedStub::Accessor => "accessor",
            DeclinedStub::Leaf => "leaf",
            DeclinedStub::Closure => "closure",
            DeclinedStub::Row => "row",
            DeclinedStub::Float => "float",
            DeclinedStub::Refusing => "refusing",
            DeclinedStub::Dispatching => "dispatching",
            DeclinedStub::Miss => "miss",
            DeclinedStub::Prologue => "prologue",
            DeclinedStub::Unknown => "unknown",
        }
    }
}

/// How the interpreter decided and ran a send it made -- one of the four
/// send instructions', or a `SendMirror` -- (`ProfileKind::InterpretedSend`):
/// one outcome a send, the last of its
/// path that applies -- a call into machine code over a primitive's
/// answer, both over what the send's inline cache answered -- so that
/// the outcomes of a site sum to the sends it made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SendOutcome {
    /// The site's own entry held the receiver's (`hit`).
    Hit,
    /// Past the site's own entry, its polymorphic block held the
    /// receiver's (`polymorphic-hit`).
    PolymorphicHit,
    /// Neither the site's own entry nor its polymorphic block, but the
    /// global cache held the receiver's (`global-hit`): a site's first
    /// send of a pair another site already decided, or a megamorphic
    /// site's.
    GlobalHit,
    /// No cache held the receiver's, and the lookup decided the send
    /// (`miss`).
    Miss,
    /// The send has no cache: an inlinable send's fallback, a site of an
    /// activation with no caches yet or past its family's, the reference
    /// lowering's every send (`uncached`).
    Uncached,
    /// A primitive answered it in Rust: a primitive entry or a method
    /// whose fast path is a mirror row (`primitive`).
    Primitive,
    /// A `SendMirror` ran its row's leaf (`mirror-leaf`).
    MirrorLeaf,
    /// The callee's machine code was called (`machine-code`).
    MachineCode,
}

impl SendOutcome {
    /// The outcome's name, as a kind's detail spells it: kebab case.
    pub fn name(self) -> &'static str {
        match self {
            SendOutcome::Hit => "hit",
            SendOutcome::PolymorphicHit => "polymorphic-hit",
            SendOutcome::GlobalHit => "global-hit",
            SendOutcome::Miss => "miss",
            SendOutcome::Uncached => "uncached",
            SendOutcome::Primitive => "primitive",
            SendOutcome::MirrorLeaf => "mirror-leaf",
            SendOutcome::MachineCode => "machine-code",
        }
    }
}

/// A body's state in the JIT when the interpreter pushed it
/// (`ProfileKind::InterpretedEntry`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyState {
    /// Counting its entries towards a compile, with no machine code
    /// (`never-compiled`).
    NeverCompiled,
    /// Compiled: pushed rather than called, its machine code entered at
    /// the push where the push says so (`compiled`).
    Compiled,
    /// Abandoned for its exits, waiting for a revival (`abandoned`).
    Abandoned,
    /// Never to be compiled, or compiled into code that would leave at
    /// once and so is never entered (`refused`).
    Refused,
    /// Pushed while the JIT is off, whatever its slot says: the JIT
    /// refuses every body it is asked to count then, which would read as
    /// a refusal of the body's own (`jit-off`).
    JitOff,
}

impl BodyState {
    /// The state's name, as a kind's detail spells it: kebab case.
    pub fn name(self) -> &'static str {
        match self {
            BodyState::NeverCompiled => "never-compiled",
            BodyState::Compiled => "compiled",
            BodyState::Abandoned => "abandoned",
            BodyState::Refused => "refused",
            BodyState::JitOff => "jit-off",
        }
    }
}

/// A call site: a body and the index of the instruction in it.
pub(crate) type ProfileSite = (Rc<CompiledCode>, usize);

/// A receiver as a key holds it: its application's dispatch id, or the
/// class's name once a full collection reclaimed the id, which is minted
/// again for another application.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ProfileReceiver {
    Application(DispatchId),
    Named(String),
}

/// One count's key: its site's body by its address, which the table's
/// `bodies` keeps from being another's -- a `Weak` keeps its allocation --
/// and the instruction's index.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ProfileKey {
    kind: ProfileKind,
    site: Option<(usize, usize)>,
    receiver: Option<ProfileReceiver>,
}

/// The address a key names `code` by.
fn address(code: &Rc<CompiledCode>) -> usize {
    Rc::as_ptr(code) as usize
}

/// How far the trace has looked at a body a site of the table names.
enum Naming {
    /// Counted at since the last flush, not looked at yet.
    Unnamed,
    /// Admitted by the trace's filter, and named and numbered at a flush
    /// while it lived.
    Admitted(BodyName),
    /// Refused by the filter: counted nowhere.
    Refused,
}

/// A body a site of the table names: held weakly, so that the table keeps
/// no body alive, and named at the first flush after it was first counted
/// at, while it lives (`at_flush`), so that its counts are delivered by
/// its name and number when it died since.
struct SiteBody {
    code: Weak<CompiledCode>,
    naming: Naming,
    /// Its place in the order the table first counted at its bodies,
    /// which the flush names them in.
    first_counted: u64,
}

/// A counted site's body as `ProfileTable::take` answers it: the body
/// while it lives, its name and number once it died.
pub(crate) enum CountedBody {
    Alive(Rc<CompiledCode>),
    Dead(BodyName),
}

/// One count, as `ProfileTable::take` answers it.
pub(crate) struct ProfileEntry {
    pub(crate) kind: ProfileKind,
    pub(crate) site: Option<(CountedBody, usize)>,
    /// The place of the site's body in the order the table first counted
    /// at its bodies, which orders counts tied across bodies.
    pub(crate) first_counted: Option<u64>,
    /// The key's place in the order the table first counted the keys,
    /// which no two entries share.
    pub(crate) place: u64,
    pub(crate) receiver: Option<ProfileReceiver>,
    pub(crate) count: u64,
}

/// What a leaf last noted of a send at a site, which the exit of a
/// refused push there reads (`jit::declined_stub`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Noted {
    /// The miss leaf entered the call at this address: a body's entry or
    /// a stub's. It may outlive later calls the site made without a leaf,
    /// so it is read only where the site's cells say nothing.
    Entered(u64),
    /// A leaf declined or refused the call itself, which exits at once:
    /// the next exit's own.
    Declined(DeclinedStub),
}

/// What the send the interpreter is making has been decided so far: the
/// last outcome its path noted, `None` while nothing cached it, and its
/// receiver's application once the send acted on a resolution.
#[derive(Clone, Copy, Default)]
pub(crate) struct InterpretedSend {
    pub(crate) outcome: Option<SendOutcome>,
    pub(crate) receiver: Option<DispatchId>,
}

/// The profile's counts since its last delivery.
#[derive(Default)]
pub(crate) struct ProfileTable {
    /// Each key's count, and its place in the order the table first
    /// counted it: the last thing a delivery orders by, which no two keys
    /// share, so that the order is total whatever the keys name alike --
    /// two applications of one class share a name.
    counts: HashMap<ProfileKey, (u64, u64)>,
    /// How many keys the table has first counted: the next one's place.
    keys_counted: u64,
    /// Every body a key's site names, by its address.
    bodies: HashMap<usize, SiteBody>,
    /// How many of `bodies` are `Naming::Unnamed`: what makes the next
    /// safepoint flush.
    unnamed: usize,
    /// Whether a run's end or a stop asked for the counts, which the
    /// flush right after it delivers (`deliver`).
    delivery_requested: bool,
    /// What a leaf noted of the last send it decided, at which site --
    /// the body held weakly; taken by the next exit.
    noted: Option<((Weak<CompiledCode>, usize), Noted)>,
    /// How many bodies the table has first counted at: the next one's
    /// `first_counted`.
    bodies_counted: u64,
    /// What the send the interpreter is making has been decided so far
    /// (`interpreter::counting`): begun afresh at each send, noted along
    /// its path and taken where it is counted.
    send: InterpretedSend,
    /// The name of every body whose counts the last delivery made by its
    /// name, having died since the flush that named it: a test's view of
    /// the path (`Interpreter::profile_delivered_by_name`), one delivery's
    /// worth, cleared at the next.
    pub(crate) delivered_by_name: Vec<String>,
}

impl ProfileTable {
    /// Counts one occurrence of `kind`, at `site` where it has one, of a
    /// send to a receiver of the application `receiver` where it has one.
    /// A site whose body the filter refused is not counted; one counted at
    /// for the first time waits for the next flush to be named. Names
    /// nothing itself, so that a leaf changes nothing the trace's other
    /// categories deliver.
    pub(crate) fn count(
        &mut self,
        kind: ProfileKind,
        site: Option<(&Rc<CompiledCode>, usize)>,
        receiver: Option<DispatchId>,
    ) {
        let site = match site {
            Some((code, index)) => {
                let body = address(code);
                match self.bodies.get(&body) {
                    Some(SiteBody {
                        naming: Naming::Refused,
                        ..
                    }) => return,
                    Some(_) => {}
                    None => {
                        self.bodies.insert(
                            body,
                            SiteBody {
                                code: Rc::downgrade(code),
                                naming: Naming::Unnamed,
                                first_counted: self.bodies_counted,
                            },
                        );
                        self.bodies_counted += 1;
                        self.unnamed += 1;
                    }
                }
                Some((body, index))
            }
            None => None,
        };
        let key = ProfileKey {
            kind,
            site,
            receiver: receiver.map(ProfileReceiver::Application),
        };
        let keys_counted = &mut self.keys_counted;
        let counted = self.counts.entry(key).or_insert_with(|| {
            let place = *keys_counted;
            *keys_counted += 1;
            (0, place)
        });
        counted.0 += 1;
    }

    /// Whether the next flush has something of the profile's to do: name
    /// a body counted at since the last, or deliver the counts.
    pub(crate) fn flush_due(&self) -> bool {
        self.unnamed > 0 || self.delivery_requested
    }

    /// The bodies counted at since the last flush, each by its address,
    /// alive. A body that died unnamed is dropped with its counts, which
    /// no name could be delivered by: the safepoint's flush names every
    /// counted body before anything that could let one die
    /// (`at_flush`), so a debug build holds it to never happening.
    fn unnamed_bodies(&mut self) -> Vec<(usize, Rc<CompiledCode>)> {
        let mut alive = Vec::new();
        let mut dead = Vec::new();
        for (address, body) in &self.bodies {
            if matches!(body.naming, Naming::Unnamed) {
                match body.code.upgrade() {
                    Some(code) => alive.push((body.first_counted, *address, code)),
                    None => dead.push(*address),
                }
            }
        }
        debug_assert!(
            dead.is_empty(),
            "internal: a body the profile counted at died before a flush named it"
        );
        for address in dead {
            self.forget(address);
        }
        // In the order they were first counted at, as the trace numbers
        // bodies in the order it first names them, so that a run numbers
        // them alike every time.
        alive.sort_by_key(|(first_counted, _, _)| *first_counted);
        alive
            .into_iter()
            .map(|(_, address, code)| (address, code))
            .collect()
    }

    /// Records what the flush found of the body at `address`: its name,
    /// or `None` for a body the filter refuses, whose counts go.
    fn name(&mut self, address: usize, name: Option<BodyName>) {
        let Some(body) = self.bodies.get_mut(&address) else {
            return;
        };
        if matches!(body.naming, Naming::Unnamed) {
            self.unnamed -= 1;
        }
        match name {
            Some(name) => body.naming = Naming::Admitted(name),
            None => {
                body.naming = Naming::Refused;
                self.counts
                    .retain(|key, _| key.site.is_none_or(|(body, _)| body != address));
            }
        }
    }

    /// Forgets the body at `address` and its counts.
    fn forget(&mut self, address: usize) {
        if let Some(body) = self.bodies.remove(&address)
            && matches!(body.naming, Naming::Unnamed)
        {
            self.unnamed -= 1;
        }
        self.counts
            .retain(|key, _| key.site.is_none_or(|(body, _)| body != address));
    }

    /// Notes what the miss leaf answered at `site`, replacing any note.
    pub(crate) fn note(&mut self, site: &ProfileSite, noted: Noted) {
        self.noted = Some(((Rc::downgrade(&site.0), site.1), noted));
    }

    /// Notes that a leaf stub's or a mirror method stub's leaf declined
    /// the call at `site`.
    pub(crate) fn note_leaf_declined(&mut self, site: &ProfileSite) {
        self.note(site, Noted::Declined(DeclinedStub::Leaf));
    }

    /// The note of the send at `site`, taken; any other note is dropped
    /// too, since an exit ends what it was noted for.
    pub(crate) fn take_noted(&mut self, site: Option<&ProfileSite>) -> Option<Noted> {
        let ((code, index), noted) = self.noted.take()?;
        let (site_code, site_index) = site?;
        (Weak::as_ptr(&code) == Rc::as_ptr(site_code) && index == *site_index).then_some(noted)
    }

    /// Every count, the table emptied.
    ///
    /// # Panics
    ///
    /// On a body not named yet, which only a defect leaves: the flush
    /// that delivers the counts names every body first (`at_flush`).
    pub(crate) fn take(&mut self) -> Vec<ProfileEntry> {
        self.noted = None;
        self.delivery_requested = false;
        self.unnamed = 0;
        let bodies = std::mem::take(&mut self.bodies);
        self.counts
            .drain()
            .map(|(key, (count, place))| ProfileEntry {
                kind: key.kind,
                place,
                first_counted: key
                    .site
                    .and_then(|(body, _)| bodies.get(&body))
                    .map(|body| body.first_counted),
                site: key.site.map(|(body, index)| {
                    let Some(SiteBody {
                        code,
                        naming: Naming::Admitted(name),
                        ..
                    }) = bodies.get(&body)
                    else {
                        unreachable!("internal: a counted site's body is named before delivery");
                    };
                    let counted = match code.upgrade() {
                        Some(code) => CountedBody::Alive(code),
                        None => CountedBody::Dead(name.clone()),
                    };
                    (counted, index)
                }),
                receiver: key.receiver,
                count,
            })
            .collect()
    }

    /// Names every receiver whose dispatch id a full collection reclaims,
    /// `freed` naming each such id's class as it was before: once the id
    /// is minted again, it names another application. Two keys that come
    /// to name one class -- an obsolete one's and its successor's -- add up.
    pub(crate) fn name_receivers(&mut self, freed: &IdentityMap<DispatchId, String>) {
        let reclaimed = |key: &ProfileKey| matches!(&key.receiver, Some(ProfileReceiver::Application(id)) if freed.contains_key(id));
        if !self.counts.keys().any(reclaimed) {
            return;
        }
        let counts = std::mem::take(&mut self.counts);
        for (mut key, (count, place)) in counts {
            if let Some(ProfileReceiver::Application(id)) = key.receiver
                && let Some(name) = freed.get(&id)
            {
                key.receiver = Some(ProfileReceiver::Named(name.clone()));
            }
            // Keys that come to one keep the earlier place.
            let merged = self.counts.entry(key).or_insert((0, place));
            merged.0 += count;
            merged.1 = merged.1.min(place);
        }
    }

    /// The send the interpreter is making, begun afresh: nothing decided.
    pub(crate) fn begin_send(&mut self) {
        self.send = InterpretedSend::default();
    }

    /// The send the interpreter is making, its outcome so far `outcome`:
    /// a later part of its path overrides an earlier one's.
    pub(crate) fn note_send_outcome(&mut self, outcome: SendOutcome) {
        self.send.outcome = Some(outcome);
    }

    /// The send the interpreter is making acts on a receiver of the
    /// application `receiver`.
    pub(crate) fn note_send_receiver(&mut self, receiver: DispatchId) {
        self.send.receiver = Some(receiver);
    }

    /// What the send the interpreter is making has been decided so far.
    pub(crate) fn interpreted_send(&self) -> InterpretedSend {
        self.send
    }

    /// How many counts the table holds: a test's view.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.counts.len()
    }

    /// Records `code` as a flush would have named it: `name`, or refused
    /// for `None`. A test's way in.
    #[cfg(test)]
    pub(crate) fn know(&mut self, code: &Rc<CompiledCode>, name: Option<BodyName>) {
        self.bodies.insert(
            address(code),
            SiteBody {
                code: Rc::downgrade(code),
                naming: name.map_or(Naming::Refused, Naming::Admitted),
                first_counted: 0,
            },
        );
    }
}

/// Counts one occurrence of `kind` in the profile, at `site` where it has
/// one, of a send to a receiver of the application `receiver` where it
/// has one: the counting point of every leaf, of the exit handler and of
/// the interpreter's counting run loop, which names nothing
/// (`ProfileTable::count`). Nothing is counted while an expression the
/// debugger evaluates runs -- a hover's, a watch's, a breakpoint's
/// condition, checked or not -- since it is no part of the program's run,
/// and its body, compiled for the stop, is held by no text a reader of
/// the profile could open.
#[cold]
#[inline(never)]
pub(crate) fn count(
    mutator: &mut Mutator<'_>,
    kind: ProfileKind,
    site: Option<ProfileSite>,
    receiver: Option<DispatchId>,
) {
    if mutator.breakpoints.evaluating() {
        return;
    }
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.count(
            kind,
            site.as_ref().map(|(code, index)| (code, *index)),
            receiver,
        );
    }
}

/// Asks the next flush, which the caller makes at once, to deliver the
/// profile's counts since its last delivery (`at_flush`). Called where a
/// host's run ends and where the debugger stops, so that a stop's reader
/// sees what was counted up to it and the queue never holds more than one
/// batch. Answers whether there is anything to deliver.
pub(crate) fn deliver(mutator: &mut Mutator<'_>) -> bool {
    let Some(table) = mutator.jit.profile.as_mut() else {
        return false;
    };
    table.delivery_requested = !table.counts.is_empty();
    table.delivery_requested
}

/// The profile's part of a flush (`trace_events::flush`), after the
/// bytecode step and the events of the other categories, as theirs are
/// named: the bodies counted at since the last flush named -- the filter
/// deciding whether each is counted at all, so that every total sums the
/// events delivered -- and, where a delivery was asked for, the counts as
/// events, the table emptied: one `counted` per key, about the site's
/// body -- by its name where it died since -- then one `profile-total`
/// per kind, about no body, each run sorted by count, the largest first.
///
/// Every flush names the bodies counted at since the last, and the
/// safepoint flushes first whenever there is one (`flush_due`). That is
/// what keeps a counted body from dying unnamed: a body dies only when
/// its last `Rc` drops, and every body a frame ran is held by its row of
/// the heap's code table -- and a method's by its mixin, a superseded
/// version of which an install keeps among the tables' superseded ones
/// -- until a full collection reclaims it (`Mutator::reclaim_ids`), which
/// runs only at the run loop's safepoint, after its first flush, or
/// between runs, after the run's end delivered the table -- the
/// collections served before a checked evaluation at a stop among the
/// first: the stop is served at a safepoint, after its first flush, and a
/// stop an unchecked evaluation comes back to is entered again through a
/// safepoint whose first flush named what the evaluation counted at. A
/// code-zone
/// compaction, `unlink_dead_bodies` and a freed feedback range free machine
/// code, never a body; an install's commit supersedes a mixin without
/// dropping it.
pub(crate) fn at_flush(
    mutator: &Mutator<'_>,
    names: &mut BodyNames,
    table: &mut ProfileTable,
) -> Vec<Pending> {
    for (address, code) in table.unnamed_bodies() {
        let text = names.text(mutator, &code);
        let admitted = mutator
            .jit
            .tracer
            .filter
            .as_ref()
            .is_none_or(|filter| filter.matches(&text));
        table.name(address, admitted.then(|| names.name(mutator, &code)));
    }
    if !table.delivery_requested {
        return Vec::new();
    }
    table.delivered_by_name.clear();
    let entries = table.take();
    let mut totals: HashMap<ProfileKind, u64> = HashMap::new();
    let mut named: Vec<(ProfileEntry, Option<String>)> = entries
        .into_iter()
        .map(|entry| {
            *totals.entry(entry.kind).or_insert(0) += entry.count;
            let receiver = entry.receiver.as_ref().map(|receiver| match receiver {
                ProfileReceiver::Application(id) => super::class_name_of_id(mutator, *id),
                ProfileReceiver::Named(name) => name.clone(),
            });
            (entry, receiver)
        })
        .collect();
    // The largest count first; equal counts in an order of their kinds,
    // bodies -- as first counted at, never as a hash table drains them --
    // sites and receivers, and last of the order the keys were first
    // counted in, which no two share: total, so that a run delivers alike
    // every time.
    named.sort_by(|(first, first_receiver), (second, second_receiver)| {
        second
            .count
            .cmp(&first.count)
            .then_with(|| first.kind.name().cmp(&second.kind.name()))
            .then_with(|| first.first_counted.cmp(&second.first_counted))
            .then_with(|| {
                let index = |entry: &ProfileEntry| entry.site.as_ref().map(|(_, index)| *index);
                index(first).cmp(&index(second))
            })
            .then_with(|| first_receiver.cmp(second_receiver))
            .then_with(|| first.place.cmp(&second.place))
    });
    let mut totals: Vec<(ProfileKind, u64)> = totals.into_iter().collect();
    totals.sort_by(|(first, first_count), (second, second_count)| {
        second_count
            .cmp(first_count)
            .then_with(|| first.name().cmp(&second.name()))
    });
    let mut pending = Vec::with_capacity(named.len() + totals.len());
    for (entry, receiver) in named {
        let program_counter = entry.site.as_ref().map(|(_, index)| {
            u32::try_from(*index).expect("internal: an instruction index fits 32 bits")
        });
        let kind = PendingKind::Counted {
            kind: entry.kind,
            program_counter,
            receiver,
            count: entry.count,
        };
        pending.push(match entry.site {
            Some((CountedBody::Alive(code), _)) => {
                Pending::about_body(TraceCategory::Profile, Some(code), kind)
            }
            Some((CountedBody::Dead(name), _)) => {
                table.delivered_by_name.push(name.name.clone());
                Pending::about_named(TraceCategory::Profile, name, kind)
            }
            None => Pending::about_body(TraceCategory::Profile, None, kind),
        });
    }
    for (kind, count) in totals {
        pending.push(Pending::about_body(
            TraceCategory::Profile,
            None,
            PendingKind::ProfileTotal { kind, count },
        ));
    }
    pending
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Rc<CompiledCode> {
        Rc::new(crate::compiler::factory_body(3))
    }

    /// A body's name as the trace numbers it.
    fn named(number: u32) -> Option<BodyName> {
        Some(BodyName {
            number,
            name: format!("Demo>>body{number}"),
        })
    }

    /// A key's site is its body's identity and its index: two bodies alike
    /// count apart, and one body's counts add up.
    // spec: vm.handle.trace-holds-no-handle
    #[test]
    fn a_site_is_its_body_and_its_index() {
        let (first, second) = (body(), body());
        let mut table = ProfileTable::default();
        table.know(&first, named(1));
        table.know(&second, named(2));
        table.count(ProfileKind::Step, Some((&first, 4)), None);
        table.count(ProfileKind::Step, Some((&first, 4)), None);
        table.count(ProfileKind::Step, Some((&second, 4)), None);
        table.count(ProfileKind::Step, Some((&first, 5)), None);
        table.count(ProfileKind::Allocate, None, None);
        assert_eq!(table.len(), 4);
        let entries = table.take();
        let first_count: u64 = entries
            .iter()
            .filter(|entry| {
                matches!(&entry.site, Some((CountedBody::Alive(code), 4)) if Rc::ptr_eq(code, &first))
            })
            .map(|entry| entry.count)
            .sum();
        assert_eq!(first_count, 2);
        assert_eq!(table.len(), 0, "taken, the table is empty");
    }

    /// The table keeps no body alive: a body nothing else holds dies, as
    /// it would without the profile, its counts kept.
    // spec: vm.machine.tracing-changes-nothing
    #[test]
    fn the_table_keeps_no_body_alive() {
        let code = body();
        let mut table = ProfileTable::default();
        let name = BodyName {
            number: 3,
            name: "Demo>>gone".to_string(),
        };
        table.know(&code, Some(name.clone()));
        table.count(ProfileKind::Step, Some((&code, 1)), None);
        let weak = Rc::downgrade(&code);
        drop(code);
        assert!(weak.upgrade().is_none(), "the table holds the body alive");
        let entries = table.take();
        assert_eq!(entries.len(), 1, "its counts are kept");
        assert!(
            matches!(&entries[0].site, Some((CountedBody::Dead(dead), 1)) if *dead == name),
            "delivered by the name it had"
        );
    }

    /// A body the filter refuses is counted nowhere.
    #[test]
    fn a_refused_body_is_not_counted() {
        let code = body();
        let mut table = ProfileTable::default();
        table.know(&code, None);
        table.count(ProfileKind::Step, Some((&code, 1)), None);
        table.count(ProfileKind::Allocate, None, None);
        assert_eq!(table.len(), 1);
    }

    /// A reclaimed receiver is named, its counts kept, and two ids that
    /// come to one name add up.
    // spec: vm.handle.trace-holds-no-handle
    #[test]
    fn a_reclaimed_receiver_is_named_and_its_counts_kept() {
        let site = body();
        let (kept, reclaimed, other) = (
            DispatchId::from_bits(7),
            DispatchId::from_bits(8),
            DispatchId::from_bits(9),
        );
        let mut table = ProfileTable::default();
        table.know(&site, named(1));
        for receiver in [kept, reclaimed, reclaimed, other] {
            table.count(ProfileKind::Act, Some((&site, 2)), Some(receiver));
        }
        let mut freed = IdentityMap::default();
        freed.insert(reclaimed, "Demo/Gone".to_string());
        freed.insert(other, "Demo/Gone".to_string());
        table.name_receivers(&freed);
        let mut entries: Vec<(Option<ProfileReceiver>, u64)> = table
            .take()
            .into_iter()
            .map(|entry| (entry.receiver, entry.count))
            .collect();
        entries.sort_by_key(|(_, count)| *count);
        assert_eq!(
            entries,
            vec![
                (Some(ProfileReceiver::Application(kept)), 1),
                (Some(ProfileReceiver::Named("Demo/Gone".to_string())), 3),
            ]
        );
    }

    /// A note is read only at its own site, taken by the exit after it,
    /// and a leaf's decline replaces what the miss noted there.
    #[test]
    fn a_note_is_read_at_its_own_site() {
        let code = body();
        let site = (Rc::clone(&code), 3);
        let mut table = ProfileTable::default();
        table.note(&site, Noted::Entered(64));
        assert_eq!(table.take_noted(Some(&site)), Some(Noted::Entered(64)));
        assert_eq!(table.take_noted(Some(&site)), None, "taken once");
        table.note_leaf_declined(&site);
        assert_eq!(table.take_noted(Some(&(Rc::clone(&code), 4))), None);
        assert_eq!(table.take_noted(Some(&site)), None, "dropped by the exit");
        table.note(&site, Noted::Entered(64));
        table.note_leaf_declined(&site);
        assert_eq!(
            table.take_noted(Some(&site)),
            Some(Noted::Declined(DeclinedStub::Leaf)),
            "a decline is the call's own"
        );
    }

    /// A kind's name is its group, and its detail after the first colon.
    #[test]
    fn a_kind_is_named_by_its_group_and_detail() {
        assert_eq!(ProfileKind::Act.name(), "act");
        assert_eq!(
            ProfileKind::Miss(MissOutcome::RefusedNoMachineEntry).name(),
            "miss:refused-no-machine-entry"
        );
        assert_eq!(
            ProfileKind::PushRefused(DeclinedStub::Row).name(),
            "push-refused:row"
        );
        assert_eq!(
            ProfileKind::Exit(ProfileExit::Safepoint).name(),
            "exit:safepoint"
        );
        let row = MirrorPrimitive::from_index(0);
        let name = ProfileKind::MirrorMethod(row).name();
        assert_eq!(
            name.split_once(':'),
            Some(("mirror-method", mirror_entry(row).selector))
        );
    }
}
