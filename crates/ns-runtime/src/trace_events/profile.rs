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
//! as `Rc<CompiledCode>` -- so that a body freed or compiled again keeps
//! its counts and no count lands on another body that took its address --
//! and an instruction index; a receiver is its application's dispatch id,
//! named before a full collection reclaims the id (`name_receivers`). The
//! table is taken, emptied and delivered at a host run's end and at every
//! debugger stop (`deliver`), never at the other flushes.

use std::collections::HashMap;
use std::rc::Rc;

use crate::builtins::primitive::{MirrorPrimitive, mirror_entry};
use crate::bytecode::CompiledCode;
use crate::hash::IdentityMap;
use crate::interpreter::Mutator;
use crate::mixin::DispatchId;

use super::{Pending, PendingKind, TraceCategory};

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

/// A key's site's body: held, by its address, which the table's
/// `bodies` keeps from being another's while the key lives; or released
/// at a full collection that would otherwise have found it dead, by its
/// name's place in `released`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SiteBody {
    Held(usize),
    Released(usize),
}

/// One count's key: its site's body and the instruction's index.
#[derive(Clone, PartialEq, Eq, Hash)]
struct ProfileKey {
    kind: ProfileKind,
    site: Option<(SiteBody, usize)>,
    receiver: Option<ProfileReceiver>,
}

/// The address a key names `code` by.
fn address(code: &Rc<CompiledCode>) -> usize {
    Rc::as_ptr(code) as usize
}

/// A counted site's body as `ProfileTable::take` answers it: the body,
/// or the name of one released at a full collection.
pub(crate) enum CountedBody {
    Held(Rc<CompiledCode>),
    Released(String),
}

/// One count, as `ProfileTable::take` answers it.
pub(crate) struct ProfileEntry {
    pub(crate) kind: ProfileKind,
    pub(crate) site: Option<(CountedBody, usize)>,
    pub(crate) receiver: Option<ProfileReceiver>,
    pub(crate) count: u64,
}

/// What a leaf last noted of a send at a site, which the exit of a
/// refused push there reads to tell which stub refused it when the site's
/// cell does not say (`jit::declined_stub`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Noted {
    /// The miss leaf entered the call at this address: a body's entry or
    /// a stub's.
    Entered(u64),
    /// A leaf declined or refused the call itself.
    Declined(DeclinedStub),
}

/// The profile's counts since its last delivery.
#[derive(Default)]
pub(crate) struct ProfileTable {
    counts: HashMap<ProfileKey, u64>,
    /// Every body a key's site names, by its address: held, so that a body
    /// whose machine code is freed or compiled again keeps its counts and
    /// its address is never another body's while the table counts -- but
    /// never past a full collection that finds only the table holding it
    /// (`release_dead_bodies`), so that no machine code outlives its body
    /// for the profile's sake.
    bodies: HashMap<usize, Rc<CompiledCode>>,
    /// The names of the bodies released, by `SiteBody::Released`.
    released: Vec<String>,
    /// What a leaf noted of the last send it decided, and at which site;
    /// taken by the next exit.
    noted: Option<(ProfileSite, Noted)>,
}

impl ProfileTable {
    /// Counts one occurrence of `kind`, at `site` where it has one, of a
    /// send to a receiver of the application `receiver` where it has one.
    pub(crate) fn count(
        &mut self,
        kind: ProfileKind,
        site: Option<ProfileSite>,
        receiver: Option<DispatchId>,
    ) {
        let site = site.map(|(code, index)| {
            let body = address(&code);
            self.bodies.entry(body).or_insert(code);
            (SiteBody::Held(body), index)
        });
        let key = ProfileKey {
            kind,
            site,
            receiver: receiver.map(ProfileReceiver::Application),
        };
        *self.counts.entry(key).or_insert(0) += 1;
    }

    /// Notes what the miss leaf answered at `site`, replacing any note.
    pub(crate) fn note(&mut self, site: ProfileSite, noted: Noted) {
        self.noted = Some((site, noted));
    }

    /// Notes that a leaf stub's or a mirror method stub's leaf declined
    /// the call at `site` -- but for a call the miss leaf entered there,
    /// whose stub's fallback the leaf is: the stub the miss entered says
    /// more.
    pub(crate) fn note_leaf_declined(&mut self, site: ProfileSite) {
        if let Some(((code, index), Noted::Entered(_))) = &self.noted
            && Rc::ptr_eq(code, &site.0)
            && *index == site.1
        {
            return;
        }
        self.noted = Some((site, Noted::Declined(DeclinedStub::Leaf)));
    }

    /// The note of the send at `site`, taken; any other note is dropped
    /// too, since an exit ends what it was noted for.
    pub(crate) fn take_noted(&mut self, site: Option<&ProfileSite>) -> Option<Noted> {
        let ((code, index), noted) = self.noted.take()?;
        let (site_code, site_index) = site?;
        (Rc::ptr_eq(&code, site_code) && index == *site_index).then_some(noted)
    }

    /// Every count, the table emptied.
    pub(crate) fn take(&mut self) -> Vec<ProfileEntry> {
        self.noted = None;
        let bodies = std::mem::take(&mut self.bodies);
        let released = std::mem::take(&mut self.released);
        self.counts
            .drain()
            .map(|(key, count)| ProfileEntry {
                kind: key.kind,
                site: key.site.map(|(body, index)| {
                    let counted = match body {
                        SiteBody::Held(address) => {
                            let Some(code) = bodies.get(&address) else {
                                unreachable!("internal: a counted site's body is held");
                            };
                            CountedBody::Held(Rc::clone(code))
                        }
                        SiteBody::Released(place) => CountedBody::Released(released[place].clone()),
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

    /// Every body only the table holds, no longer held: what a full
    /// collection would have found dead but for the table.
    fn dead_bodies(&mut self) -> Vec<(usize, Rc<CompiledCode>)> {
        self.bodies
            .extract_if(|_, code| Rc::strong_count(code) == 1)
            .collect()
    }

    /// Keys every site of the bodies of `named`, each by its address, by
    /// its name instead.
    fn release(&mut self, named: Vec<(usize, String)>) {
        let mut places = HashMap::new();
        for (address, name) in named {
            places.insert(address, self.released.len());
            self.released.push(name);
        }
        let counts = std::mem::take(&mut self.counts);
        for (mut key, count) in counts {
            if let Some((SiteBody::Held(address), index)) = key.site
                && let Some(place) = places.get(&address)
            {
                key.site = Some((SiteBody::Released(*place), index));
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

/// Releases every body only the profile's table holds, each keyed by its
/// name from here on: run by a full collection once the code rows it
/// reclaims let their bodies go, before it frees the machine code of the
/// dead ones (`JitState::free_dead_bodies`), so that the table keeps no
/// machine code installed that the collection would have freed
/// (`r[vm.machine.tracing-changes-nothing]`). Named now, while the body
/// lives, as the flush names a body.
#[cold]
#[inline(never)]
pub(crate) fn release_dead_bodies(mutator: &mut Mutator<'_>) {
    let Some(table) = mutator.jit.profile.as_mut() else {
        return;
    };
    let dead = table.dead_bodies();
    if dead.is_empty() {
        return;
    }
    let mut names = std::mem::take(&mut mutator.jit.tracer.names);
    let named: Vec<(usize, String)> = dead
        .iter()
        .map(|(address, code)| (*address, names.text(mutator, code)))
        .collect();
    mutator.jit.tracer.names = names;
    drop(dead);
    if let Some(table) = mutator.jit.profile.as_mut() {
        table.release(named);
    }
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
            Some((CountedBody::Held(code), _)) => {
                Pending::about_body(TraceCategory::Profile, Some(code), kind)
            }
            Some((CountedBody::Released(name), _)) => {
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

    /// A key's site is its body's identity and its index: two bodies alike
    /// count apart, and one body's counts add up.
    // spec: vm.handle.trace-holds-no-handle
    #[test]
    fn a_site_is_its_body_and_its_index() {
        let (first, second) = (body(), body());
        let mut table = ProfileTable::default();
        table.count(ProfileKind::Step, Some((Rc::clone(&first), 4)), None);
        table.count(ProfileKind::Step, Some((Rc::clone(&first), 4)), None);
        table.count(ProfileKind::Step, Some((Rc::clone(&second), 4)), None);
        table.count(ProfileKind::Step, Some((Rc::clone(&first), 5)), None);
        table.count(ProfileKind::Allocate, None, None);
        assert_eq!(table.len(), 4);
        let entries = table.take();
        let first_count: u64 = entries
            .iter()
            .filter(|entry| {
                matches!(&entry.site, Some((CountedBody::Held(code), 4)) if Rc::ptr_eq(code, &first))
            })
            .map(|entry| entry.count)
            .sum();
        assert_eq!(first_count, 2);
        assert_eq!(table.len(), 0, "taken, the table is empty");
    }

    /// A body only the table holds is let go and its sites keyed by its
    /// name, its counts kept; a body something else holds stays held.
    // spec: vm.machine.tracing-changes-nothing
    #[test]
    fn a_body_only_the_table_holds_is_released_by_its_name() {
        let (dead, live) = (body(), body());
        let mut table = ProfileTable::default();
        table.count(ProfileKind::Step, Some((Rc::clone(&dead), 1)), None);
        table.count(ProfileKind::Step, Some((Rc::clone(&live), 1)), None);
        let weak = Rc::downgrade(&dead);
        drop(dead);
        let released = table.dead_bodies();
        assert_eq!(released.len(), 1, "only the body nothing else holds");
        let named = released
            .iter()
            .map(|(address, _)| (*address, "Demo>>gone".to_string()))
            .collect();
        drop(released);
        table.release(named);
        assert!(weak.upgrade().is_none(), "the table holds it no longer");
        table.count(ProfileKind::Step, Some((Rc::clone(&live), 1)), None);
        let mut sites: Vec<(String, u64)> = table
            .take()
            .into_iter()
            .map(|entry| match entry.site {
                Some((CountedBody::Held(code), _)) => {
                    assert!(Rc::ptr_eq(&code, &live));
                    ("live".to_string(), entry.count)
                }
                Some((CountedBody::Released(name), _)) => (name, entry.count),
                None => unreachable!("every count has a site"),
            })
            .collect();
        sites.sort();
        assert_eq!(
            sites,
            vec![("Demo>>gone".to_string(), 1), ("live".to_string(), 2)]
        );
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
        for receiver in [kept, reclaimed, reclaimed, other] {
            table.count(
                ProfileKind::Act,
                Some((Rc::clone(&site), 2)),
                Some(receiver),
            );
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

    /// A note is read only at its own site, and the leaf's decline does
    /// not hide the stub the miss entered there.
    #[test]
    fn a_note_is_read_at_its_own_site() {
        let code = body();
        let site = (Rc::clone(&code), 3);
        let mut table = ProfileTable::default();
        table.note(site.clone(), Noted::Entered(64));
        table.note_leaf_declined(site.clone());
        assert_eq!(table.take_noted(Some(&site)), Some(Noted::Entered(64)));
        assert_eq!(table.take_noted(Some(&site)), None, "taken once");
        table.note_leaf_declined(site.clone());
        assert_eq!(table.take_noted(Some(&(Rc::clone(&code), 4))), None);
        assert_eq!(table.take_noted(Some(&site)), None, "dropped by the exit");
        table.note_leaf_declined(site.clone());
        assert_eq!(
            table.take_noted(Some(&site)),
            Some(Noted::Declined(DeclinedStub::Leaf))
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
