//! The `profile` category's table (`TraceCategory::Profile`): how often a
//! run left machine code, and how -- each leaf call, each exit, each stub
//! that declined -- by kind, by call site and by receiver application,
//! counted where the decision is made and delivered as summaries rather
//! than as an event per occurrence, so that the trace's queue never grows
//! with the run.
//!
//! The table lives in the JIT's state (`JitState::profile`), `Some`
//! exactly while the category is on, and is written by Rust alone: a leaf
//! and the exit handler count behind one test of it, so that machine code
//! is the same byte for byte with and without the category
//! (`r[vm.machine.tracing-changes-nothing]`). A key holds no handle and no
//! name (`r[vm.handle.trace-holds-no-handle]`): a site is its body, held
//! weakly -- so that the table keeps no body alive and the run's liveness
//! decisions are the same with and without it, while the allocation the
//! `Weak` keeps lets no other body take its address -- named and numbered
//! the first time it is counted (`count`), so that a body that dies
//! before the delivery keeps its counts, its name and its description;
//! and an instruction index. A receiver is its application's dispatch
//! id, named before a full collection reclaims the id (`name_receivers`).
//! The
//! table is taken, emptied and delivered at a host run's end and at every
//! debugger stop (`deliver`), never at the other flushes.

use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::builtins::primitive::{MirrorPrimitive, mirror_entry};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::interpreter::Mutator;
use crate::mixin::DispatchId;

use super::{BodyName, Pending, PendingKind, TraceCategory};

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
}

impl ProfileKind {
    /// The kind's group, as its name begins: kebab case, no colon.
    pub fn group(self) -> &'static str {
        match self {
            ProfileKind::Step => "step",
            ProfileKind::Miss(_) => "miss",
            ProfileKind::MaterializeFrame => "materialize-frame",
            ProfileKind::MaterializeInnermost => "materialize-innermost",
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
            ProfileKind::Forcing => "forcing",
            ProfileKind::Cut => "cut",
            ProfileKind::CutFrame => "cut-frame",
            ProfileKind::GrowStack => "grow-stack",
            ProfileKind::Twin => "twin",
            ProfileKind::Budget => "budget",
            ProfileKind::Exit(_) => "exit",
            ProfileKind::PushRefused(_) => "push-refused",
        }
    }

    /// What tells apart the kinds of one group, `None` for a group of one
    /// kind: a miss's outcome, a mirror row's selector, an exit's kind, a
    /// refused push's stub.
    pub fn detail(self) -> Option<&'static str> {
        match self {
            ProfileKind::Miss(outcome) => Some(outcome.name()),
            ProfileKind::Mirror(row) | ProfileKind::MirrorMethod(row) => {
                Some(mirror_entry(row).selector)
            }
            ProfileKind::Exit(exit) => Some(exit.name()),
            ProfileKind::PushRefused(stub) => Some(stub.name()),
            ProfileKind::Step
            | ProfileKind::MaterializeFrame
            | ProfileKind::MaterializeInnermost
            | ProfileKind::Act
            | ProfileKind::Allocate
            | ProfileKind::Remember
            | ProfileKind::OwnSlots
            | ProfileKind::Initializer
            | ProfileKind::Divorce
            | ProfileKind::ClosureSite
            | ProfileKind::OuterLocalSite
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
    /// A row stub of an Array's or a ByteArray's element access, whose
    /// fallback, the row's leaf, declined (`row`).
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

/// A body a site of the table names: held weakly, so that the table keeps
/// no body alive, and named the first time it was counted, while it
/// lived, so that its counts are delivered by its name and number when it
/// died since.
struct SiteBody {
    code: Weak<CompiledCode>,
    /// Its name and number when the trace's filter lets its events
    /// through; `None` for a body the filter refuses, which is counted
    /// nowhere.
    name: Option<BodyName>,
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

/// The profile's counts since its last delivery.
#[derive(Default)]
pub(crate) struct ProfileTable {
    counts: HashMap<ProfileKey, u64>,
    /// Every body a key's site names, by its address.
    bodies: HashMap<usize, SiteBody>,
    /// What a leaf noted of the last send it decided, at which site --
    /// the body held weakly; taken by the next exit.
    noted: Option<((Weak<CompiledCode>, usize), Noted)>,
}

impl ProfileTable {
    /// Whether `code` was counted at before, and if so, whether the filter
    /// admits it.
    pub(crate) fn admits(&self, code: &Rc<CompiledCode>) -> Option<bool> {
        self.bodies
            .get(&address(code))
            .map(|body| body.name.is_some())
    }

    /// Records `code`, named `name` where the filter admits it, `None`
    /// where it refuses it.
    pub(crate) fn know(&mut self, code: &Rc<CompiledCode>, name: Option<BodyName>) {
        self.bodies.insert(
            address(code),
            SiteBody {
                code: Rc::downgrade(code),
                name,
            },
        );
    }

    /// Counts one occurrence of `kind`, at `site` where it has one, of a
    /// send to a receiver of the application `receiver` where it has one.
    /// A site whose body the filter refuses is not counted.
    ///
    /// # Panics
    ///
    /// On a site whose body was not looked at first (`profile::count`
    /// looks at every one), which only a defect does: a body counted
    /// unnamed would have no name to be delivered by once it died.
    pub(crate) fn count(
        &mut self,
        kind: ProfileKind,
        site: Option<(&Rc<CompiledCode>, usize)>,
        receiver: Option<DispatchId>,
    ) {
        let site = match site {
            Some((code, index)) => {
                match self.admits(code) {
                    Some(false) => return,
                    Some(true) => {}
                    None => {
                        unreachable!("internal: a site's body is looked at before it is counted")
                    }
                }
                Some((address(code), index))
            }
            None => None,
        };
        let key = ProfileKey {
            kind,
            site,
            receiver: receiver.map(ProfileReceiver::Application),
        };
        *self.counts.entry(key).or_insert(0) += 1;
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
    pub(crate) fn take(&mut self) -> Vec<ProfileEntry> {
        self.noted = None;
        let bodies = std::mem::take(&mut self.bodies);
        self.counts
            .drain()
            .map(|(key, count)| ProfileEntry {
                kind: key.kind,
                site: key.site.map(|(body, index)| {
                    let Some(body) = bodies.get(&body) else {
                        unreachable!("internal: a counted site's body is known");
                    };
                    let counted = match body.code.upgrade() {
                        Some(code) => CountedBody::Alive(code),
                        None => {
                            let Some(name) = body.name.clone() else {
                                unreachable!(
                                    "internal: a body the filter refuses is never counted"
                                );
                            };
                            CountedBody::Dead(name)
                        }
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
        for (mut key, count) in counts {
            if let Some(ProfileReceiver::Application(id)) = key.receiver
                && let Some(name) = freed.get(&id)
            {
                key.receiver = Some(ProfileReceiver::Named(name.clone()));
            }
            *self.counts.entry(key).or_insert(0) += count;
        }
    }

    /// How many counts the table holds: a test's view.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.counts.len()
    }
}

/// Counts one occurrence of `kind` in the profile, at `site` where it has
/// one, of a send to a receiver of the application `receiver` where it
/// has one: the counting point of every leaf and of the exit handler. A
/// body counted at for the first time since the last delivery is looked
/// at first: the trace's filter decides whether it is counted at all, so
/// that every total sums the events delivered, and an admitted one is
/// named and numbered now, while it lives (`BodyNames::name`), so that
/// its counts reach the sink by its name and its description even when
/// it dies before the delivery. Naming reads the heap's mixins and writes
/// only the trace's own index: it runs no Newspeak code and collects
/// nothing.
#[cold]
#[inline(never)]
pub(crate) fn count(
    mutator: &mut Mutator<'_>,
    kind: ProfileKind,
    site: Option<ProfileSite>,
    receiver: Option<DispatchId>,
) {
    if let Some((code, _)) = &site
        && !admits(mutator, code)
    {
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

/// Whether the filter admits `code`'s counts, looked at and, if admitted,
/// numbered the first time.
fn admits(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) -> bool {
    let Some(table) = mutator.jit.profile.as_ref() else {
        return false;
    };
    if let Some(admitted) = table.admits(code) {
        return admitted;
    }
    let mut names = std::mem::take(&mut mutator.jit.tracer.names);
    let text = names.text(mutator, code);
    let admitted = mutator
        .jit
        .tracer
        .filter
        .as_ref()
        .is_none_or(|filter| filter.matches(&text));
    let name = admitted.then(|| names.name(mutator, code));
    mutator.jit.tracer.names = names;
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.know(code, name);
    }
    admitted
}

/// Queues the profile's counts since its last delivery as events, the
/// table emptied: one `counted` per key, about the site's body where it
/// has one, then one `profile-total` per kind, about no body, each run of
/// them sorted by count, the largest first. Called where a host's run
/// ends and where the debugger stops, before the flush there, so that a
/// stop's reader sees what was counted up to it and the queue never holds
/// more than one batch. Receivers are named here, from the heap, as the
/// flush names bodies. Answers whether it queued anything.
#[cold]
#[inline(never)]
pub(crate) fn deliver(mutator: &mut Mutator<'_>) -> bool {
    let Some(table) = mutator.jit.profile.as_mut() else {
        return false;
    };
    let entries = table.take();
    if entries.is_empty() {
        return false;
    }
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
    // sites and receivers, so that a run delivers alike every time.
    named.sort_by(|(first, first_receiver), (second, second_receiver)| {
        second
            .count
            .cmp(&first.count)
            .then_with(|| first.kind.name().cmp(&second.kind.name()))
            .then_with(|| {
                let index = |entry: &ProfileEntry| entry.site.as_ref().map(|(_, index)| *index);
                index(first).cmp(&index(second))
            })
            .then_with(|| first_receiver.cmp(second_receiver))
    });
    let mut totals: Vec<(ProfileKind, u64)> = totals.into_iter().collect();
    totals.sort_by(|(first, first_count), (second, second_count)| {
        second_count
            .cmp(first_count)
            .then_with(|| first.name().cmp(&second.name()))
    });
    let tracer = &mut mutator.jit.tracer;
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
        tracer.record(match entry.site {
            Some((CountedBody::Alive(code), _)) => {
                Pending::about_body(TraceCategory::Profile, Some(code), kind)
            }
            Some((CountedBody::Dead(name), _)) => {
                Pending::about_named(TraceCategory::Profile, name, kind)
            }
            None => Pending::about_body(TraceCategory::Profile, None, kind),
        });
    }
    for (kind, count) in totals {
        tracer.record(Pending::about_body(
            TraceCategory::Profile,
            None,
            PendingKind::ProfileTotal { kind, count },
        ));
    }
    true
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
