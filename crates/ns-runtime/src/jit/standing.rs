//! The compiled frames that stand through a safepoint
//! (`docs/design/execution.md`, "Standing optimized frames"): where a poll,
//! an allocation or a push finds that the run loop's safepoint is asked for,
//! and nothing it will do reads or changes a frame as the interpreter's -- it
//! collects or moves objects, compiles, moves or gives up code, or serves what
//! a debugger asked for that stops nothing --, every frame of the stretch stays
//! as machine code left it. The collector
//! finds their tagged words by their return addresses and maps (`describe`),
//! the registers in the entry block, where the exit stub saved them, and the
//! frames go on in the same code (`resumed`), wherever a compaction put it
//! (`code_moved`). A frame whose code was given up meanwhile goes on nowhere:
//! it leaves once its callee returns (`leave`, `jit::leaving`), and at once
//! where it is the innermost.
//!
//! `stands` is the one place that decides it, asked by the exit stub before
//! anything is walked or written (`Leaf::Stands`). Every safepoint it
//! refuses takes the full exit, after which each frame is the interpreter's.
//! What is asked for only while the safepoint runs, and needs those frames,
//! takes the full exit from there: the registers are loaded again and the
//! exit stub goes on past where it asked. What the exit is stays in the entry
//! block all the while, and in no register, so that one word is all a
//! compaction has to rewrite of where it was made.

use std::ops::Range;
use std::rc::Rc;

use crate::bytecode::leftovers::Asked;
use crate::bytecode::{CompiledCode, HEADER_REGISTERS};
use crate::hash::IdentityMap;
use crate::heap::reclaim::StackRoots;
use crate::heap::standing::{FrameAbove, StandingEntry, StandingFrames};
use crate::heap::walk::StackPosition;
use crate::heap::{ActivationReference, CodeId, DEBUGGER_COMMANDS, Heap, Word};
use crate::interpreter::Mutator;

use super::leaving::{LeavingFrame, LeavingRecords};
use super::macro_assembler::{Abi, Roles};
use super::materialize::{WalkCompiled, WalkedFrame, return_address_of};
use super::optimizing::description::NotedWord;
#[cfg(debug_assertions)]
use super::optimizing::description::{DescribedPlace, Point, VirtualObject};
use super::optimizing::emit::StandingExit;
use super::stubs::{BlockWord, ExitKind, REFUSED_AT_THE_BOUND, SavedRegisters};
use super::{BodyIndex, Called, OptimizedMetadata, Resumption, ReturnCall};
use ns_memory::CodeOffset;

/// How the run loop entered the stretch, which says what its end leaves to
/// do.
#[derive(Clone, Copy)]
pub(crate) enum EnteredBy {
    /// Through the entry stub at this frame, the run loop's.
    APush(ActivationReference),
    /// By a call this interpreted frame's send made: of a block whose
    /// activation counts against the depth limit, or of anything else, or
    /// of one that does not.
    ACall {
        sender: ActivationReference,
        counted: bool,
    },
}

/// What asked for the safepoint the frames stand through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AskedBy {
    /// A loop's poll, which the code goes on past.
    Poll,
    /// An allocation that found eden full, which it makes again.
    FullEden,
    /// A callee's prologue, which refused the call before it pushed the
    /// frame, and runs again.
    Push,
}

/// A stretch of compiled frames that stands while the safepoint runs.
pub(crate) struct Standing {
    asked_by: AskedBy,
    /// Where the frame register stood: at the innermost frame's register 0,
    /// or at that of the callee whose push was refused.
    innermost: StackPosition,
    /// The body the exit lies in: the innermost frame's, or that callee's.
    body: BodyIndex,
    /// Where the code goes on, from the body's start.
    resume: u32,
    /// Set once the entry it left is back in Rust; none before.
    entered: Option<EnteredBy>,
    /// Whether what the safepoint served has the frames leave their code
    /// before they go on (`have_them_leave`).
    leaves: bool,
    /// What the frames name by number, which a full collection keeps:
    /// gathered with their words (`describe`).
    names: NamedByFrames,
}

/// What the frames of a stretch name beside objects.
#[derive(Default)]
pub(crate) struct NamedByFrames {
    /// The bodies they stand in, and that of the callee whose push was
    /// refused, ascending, each once.
    bodies: Vec<BodyIndex>,
    codes: Vec<CodeId>,
    guards: Vec<crate::mixin::DispatchId>,
    levels: Vec<crate::heap::ApplicationIndex>,
}

/// Whether what is asked of the safepoint, or a mode the run is in, needs
/// every frame to be the interpreter's. These do:
///
/// - a debugger's stop, which reads and writes the variables of every frame,
///   runs evaluations above them and restarts them -- a pause, a step's held
///   request, an exception's stop --, and whatever it asks for while an
///   expression is evaluated, which that may abort;
/// - a stress mode that suspends, which takes every frame apart into its
///   object, or patches there, and the stress mode `FORCE_DEOPTS` where it
///   forced this exit, whose purpose that is.
///
/// These do not, whether a debugger is attached or not: a scavenge and a full
/// collection, with the slide of the feedback sites; an optimizing compile,
/// which reads the bodies, their caches and their feedback and adds code; a
/// compaction of the code zone; the freeing of copies; the stress modes that
/// make one of those or move every object; and a debugger's commands that stop
/// nothing, breakpoints and step filters among them, which change what later
/// passes meet.
fn needs_the_interpreters_frames(mutator: &Mutator<'_>) -> bool {
    let jit = &mutator.jit;
    jit.every_safepoint_exits
        || debugger_needs_the_interpreters_frames(mutator)
        || mutator.stress.force_deopts.is_on() && countdown_is_spent(jit)
}

/// Whether what a debugger asked for needs every frame to be the
/// interpreter's: any of its request bits but the commands' -- a pause, a
/// step's held request, an exception's or a breakpoint's stop --, and the
/// commands' too while an expression is evaluated. Asked at a safepoint, and
/// where the interpreter returns into frames that stand
/// (`held::returned_into`), so that a stop is made at the same place there.
pub(super) fn debugger_needs_the_interpreters_frames(mutator: &Mutator<'_>) -> bool {
    let debugger = mutator.heap.debugger_bits();
    debugger & !DEBUGGER_COMMANDS != 0 || debugger != 0 && mutator.breakpoints.evaluating()
}

/// Has the frames that stand leave their code before they go on, as what the
/// safepoint served asks: a method breakpoint, which from now on follows each
/// frame as it is popped, or a run that ends.
pub(crate) fn have_them_leave(mutator: &mut Mutator<'_>) {
    if let Some(standing) = &mut mutator.jit.standing {
        standing.leaves = true;
    }
}

/// Whether the point just left brought the countdown of the stress mode
/// `FORCE_DEOPTS` or `DISCARD_OPTIMIZED` to zero
/// (`Stress::take_forced_exit`).
fn countdown_is_spent(jit: &super::JitState) -> bool {
    let countdown = crate::heap::machine_words::MachineWord::DeoptCountdown;
    jit.machine_words.get(countdown) == 0
}

/// `Leaf::Stands`: whether the frames of the exit `kind` at `code_address`,
/// which left the frame register at `frame_address`, stand through the
/// safepoint it asks for. Reads one body and walks nothing.
pub(crate) fn stands(
    mutator: &mut Mutator<'_>,
    frame_address: u64,
    kind: u64,
    code_address: u64,
) -> bool {
    debug_assert!(
        mutator.jit.standing.is_none(),
        "internal: a stretch asks once whether it stands"
    );
    let asked_by = if kind == ExitKind::Safepoint as u64 {
        AskedBy::Poll
    } else if kind == ExitKind::EdenFull as u64 {
        AskedBy::FullEden
    } else {
        AskedBy::Push
    };
    let collects = mutator.heap.collection_requested() || mutator.heap.scavenge_requested();
    let asks = match asked_by {
        // `DISCARD_OPTIMIZED`'s own exit asks for its round.
        AskedBy::Poll => {
            mutator.heap.safepoint_requested()
                || (mutator.stress.discard_optimized.is_on() && countdown_is_spent(&mutator.jit))
        }
        // An empty eden that is full holds nothing of this size, and would
        // be asked for again without end.
        AskedBy::FullEden => mutator.heap.eden_holds_objects(),
        // Another is refused for the depth limit or the stack's end, which no
        // safepoint raises.
        AskedBy::Push => {
            mutator.heap.real_safepoint_requested() || mutator.heap.debugger_bits() != 0
        }
    };
    if !asks || needs_the_interpreters_frames(mutator) {
        return false;
    }
    let Some(innermost) = mutator.heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the activation stack");
    };
    let Some((body, resume)) = goes_on_at(mutator, asked_by, code_address, innermost) else {
        return false;
    };
    if asked_by == AskedBy::FullEden && !collects {
        mutator.heap.request_scavenge(false);
    }
    mutator.jit.statistics.stands += 1;
    mutator.jit.standing = Some(Standing {
        asked_by,
        innermost,
        body,
        resume,
        entered: None,
        leaves: false,
        names: NamedByFrames::default(),
    });
    // The register the exit handed its address in, which the code going on
    // reads nothing from: the block's own word is the one to keep.
    let handed = Roles::of_abi(Abi::host()).exit_code_address();
    let word = SavedRegisters::word_of(handed.0);
    mutator
        .jit
        .block
        .set(word, crate::heap::Immediate::NIL.bits());
    true
}

/// The body the exit at `code_address` lies in, and where in it the code
/// goes on; `None` for an exit whose frames cannot stand: a push refused for
/// another reason than the request, by a stub, which has no body to run
/// again, or by the prologue of the very body the run loop called, below
/// which no compiled frame stands.
fn goes_on_at(
    mutator: &Mutator<'_>,
    asked_by: AskedBy,
    code_address: u64,
    innermost: StackPosition,
) -> Option<(BodyIndex, u32)> {
    let jit = &mutator.jit;
    let index = jit.installed_index_at(return_address_of(code_address))?;
    let body = &jit.bodies[index as usize];
    let word = jit.block.get(BlockWord::ExitProgramCounter.index());
    if asked_by == AskedBy::Push {
        let refused_for_it = word == u64::from(REFUSED_AT_THE_BOUND)
            && innermost != super::materialize::entry_registers(mutator);
        return refused_for_it.then_some((index, 0));
    }
    if body.tier == super::Tier::Baseline {
        let program_counter = u32::try_from(word).ok()?;
        return Some((index, body.map.machine_offset(program_counter)?));
    }
    let offset = jit.offset_in(body, return_address_of(code_address))?;
    let stands = &body.stands;
    let place = stands
        .binary_search_by_key(&offset, |stand| stand.exit)
        .ok()?;
    Some((index, stands[place].resume))
}

/// Where the registers begin of the innermost frame that stands, for a test
/// that looks at its words.
#[cfg(all(test, debug_assertions))]
pub(super) fn innermost_registers(jit: &super::JitState) -> Option<StackPosition> {
    (jit.standing.as_ref()).map(|standing| standing.innermost)
}

/// Notes how the stretch that stands was entered, and answers where the run
/// loop takes its safepoint: at the frame below it that the interpreter
/// knows, where that frame stands.
pub(super) fn left_standing(mutator: &mut Mutator<'_>, entered: EnteredBy) -> Resumption {
    let activation = match entered {
        EnteredBy::APush(activation)
        | EnteredBy::ACall {
            sender: activation, ..
        } => activation,
    };
    let Some(standing) = &mut mutator.jit.standing else {
        unreachable!("internal: only a stretch that stands is left standing");
    };
    standing.entered = Some(entered);
    let program_counter = u32::try_from(mutator.heap.activation_program_counter(activation))
        .expect("internal: a program counter fits 32 bits");
    Resumption::Safepoint {
        activation,
        program_counter,
    }
}

/// What a frame waits for.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Awaits {
    /// Its callee's value.
    #[default]
    Value,
    /// Its callee's value, whose push was refused, so that it may run
    /// its send again.
    RefusedCallee,
    /// It is the innermost, at an instruction.
    Nothing,
}

/// No site, no map: the end of a list of either.
const NONE: u32 = u32::MAX;

/// An address of the code at which frames of the stretch stand.
struct Site {
    address: usize,
    /// The call that returns there.
    call: ReturnCall,
    /// Whether a frame of its body notes in its header whether it keeps its
    /// registers for a block.
    reifies: bool,
    /// The site of the frame below the last one met here: the first the walk
    /// tries next, since callers mostly follow one another alike.
    followed_by: u32,
    /// The maps of the frames that stand here (`FrameMap::next`).
    first_map: u32,
}

/// What every frame of the stretch says alike that stands at one address,
/// with its callee as far up, and keeps its registers for a block or does
/// not: which of its words are tagged, by their registers' numbers. Worked
/// out once, so that a frame costs what its words do.
struct FrameMap {
    body: BodyIndex,
    /// The address of its code the frame stands at: a call's return address,
    /// or the exit's.
    address: usize,
    /// Where a frame of baseline code stands in its bytecode.
    program_counter: u32,
    /// The number, among the frame's registers, from which on its words are
    /// its callee's: the callee's header, since its arguments are the
    /// frame's slots, or for a refused push the callee's register 0, on
    /// which a stub may have laid a block's arguments over the frame's
    /// registers; none for the innermost, which has no callee.
    callee_from: Option<u32>,
    waits: Awaits,
    /// Whether the header of a frame of baseline code says that it keeps its
    /// registers for a block.
    retaining: bool,
    /// The next map of the same site.
    next: u32,
    argument_count: u16,
    /// Whether the header records a guard and an entered level.
    addresses_own_slots: bool,
    /// The words the frame needs, and those it has no use for, though another
    /// may have: maps in `Description::words`.
    needed: Range<usize>,
    unneeded: Range<usize>,
    /// The words it needs where it says so itself: a range of
    /// `Description::noted`.
    noted: Range<usize>,
    /// The words that stand for a block the code did not make, but for those
    /// the exit left unwritten.
    #[cfg(debug_assertions)]
    unmade: Vec<u32>,
}

/// A frame of the stretch.
#[derive(Clone, Copy)]
struct Frame {
    /// Where its register 0 lies.
    registers: StackPosition,
    /// What it says, by its index in `Description::maps`.
    map: u32,
}

/// The stretch as the walk reads it. The room of the last one's lists is kept
/// for the next (`JitState::last_stretch`), which a collection would else
/// grow anew.
#[derive(Default)]
pub(crate) struct Description {
    sites: Vec<Site>,
    by_address: IdentityMap<u64, u32>,
    maps: Vec<FrameMap>,
    /// Innermost first; the callee of a refused push is not among them, since
    /// it was never pushed.
    frames: Vec<Frame>,
    words: Vec<u64>,
    noted: Vec<(NotedWord, Range<usize>)>,
    /// The site of the frame the walk stands at.
    site: u32,
    /// Where the words begin of its callee (`FrameMap::callee_from`).
    callee: StackPosition,
    /// What the next frame waits for.
    waits: Awaits,
    /// The frame the interpreter pushed, if it entered the stretch by one:
    /// its header says whether it keeps its registers for a block whatever
    /// its body, since the interpreter may have made the block before, in a
    /// copy that noted it.
    pushed: Option<StackPosition>,
}

impl WalkCompiled for Description {
    #[inline(always)]
    fn call_returning_to(&mut self, jit: &super::JitState, return_address: usize) -> ReturnCall {
        let last = self.sites.get(self.site as usize);
        if let Some(site) = last.and_then(|last| self.sites.get(last.followed_by as usize))
            && site.address == return_address
        {
            let call = site.call;
            self.site = self.sites[self.site as usize].followed_by;
            return call;
        }
        self.site_at(jit, return_address)
    }

    #[inline(always)]
    fn meet(&mut self, mutator: &Mutator<'_>, frame: WalkedFrame) {
        let site = &self.sites[self.site as usize];
        let arguments = frame.call.frame_arguments;
        let retaining = (site.reifies || self.pushed == Some(frame.registers))
            && mutator
                .heap
                .walked_retains(frame.registers.header(arguments));
        let callee_from = frame.registers.register_at(self.callee);
        let mut map = site.first_map;
        while let Some(found) = self.maps.get(map as usize)
            && (found.callee_from, found.waits, found.retaining)
                != (callee_from, self.waits, retaining)
        {
            map = found.next;
        }
        if map == NONE {
            map = self.add_map(FrameMap::unread(
                frame.call.body,
                site.address,
                frame.call.program_counter,
                (callee_from, self.waits, retaining),
            ));
            let site = &mut self.sites[self.site as usize];
            self.maps[map as usize].next = site.first_map;
            site.first_map = map;
        }
        self.frames.push(Frame {
            registers: frame.registers,
            map,
        });
        self.callee = frame.registers.register(u32::from(arguments));
        self.waits = Awaits::Value;
    }
}

impl FrameMap {
    /// The map of the frames that stand so, before anything is read of what
    /// they hold.
    fn unread(
        body: BodyIndex,
        address: usize,
        program_counter: u32,
        (callee_from, waits, retaining): (Option<u32>, Awaits, bool),
    ) -> FrameMap {
        FrameMap {
            body,
            address,
            program_counter,
            callee_from,
            waits,
            retaining,
            next: NONE,
            argument_count: 0,
            addresses_own_slots: false,
            needed: 0..0,
            unneeded: 0..0,
            noted: 0..0,
            #[cfg(debug_assertions)]
            unmade: Vec::new(),
        }
    }

    /// Whether the register `number` lies before the callee's words.
    fn owns(&self, number: u32) -> bool {
        self.callee_from.is_none_or(|callee| number < callee)
    }
}

impl Description {
    /// Reads the stretch, whose exit left the frame register at `innermost`
    /// in `body`. The walk is the exit's (`materialize::walk_frames`), and
    /// ends where that one does, at the frame the run loop entered or called:
    /// below it lies the interpreter's.
    fn read(
        mutator: &mut Mutator<'_>,
        asked_by: AskedBy,
        innermost: StackPosition,
        body: BodyIndex,
        pushed: Option<StackPosition>,
    ) -> Description {
        let mut description = std::mem::take(&mut mutator.jit.last_stretch);
        description.forget();
        description.callee = innermost;
        description.waits = Awaits::RefusedCallee;
        description.pushed = pushed;
        if asked_by != AskedBy::Push {
            let block = &mutator.jit.block;
            let installed = &mutator.jit.bodies[body as usize];
            let header = innermost.header(installed.argument_count);
            let retaining = (installed.reifies || pushed == Some(innermost))
                && mutator.heap.walked_retains(header);
            let map = description.add_map(FrameMap::unread(
                body,
                return_address_of(block.get(BlockWord::ExitCodeAddress.index())),
                u32::try_from(block.get(BlockWord::ExitProgramCounter.index()))
                    .expect("internal: an exit's program counter fits 32 bits"),
                (None, Awaits::Nothing, retaining),
            ));
            description.frames.push(Frame {
                registers: innermost,
                map,
            });
            description.callee = innermost.register(u32::from(installed.argument_count));
            description.waits = Awaits::Value;
        }
        super::materialize::walk_frames(mutator, innermost, &mut description);
        description
    }

    /// Forgets what was read, but the room of its lists.
    fn forget(&mut self) {
        self.sites.clear();
        self.by_address.clear();
        self.maps.clear();
        self.frames.clear();
        self.words.clear();
        self.noted.clear();
        self.site = NONE;
    }

    /// Finds or makes the site of `return_address`, which did not follow the
    /// last one before.
    #[inline(never)]
    fn site_at(&mut self, jit: &super::JitState, return_address: usize) -> ReturnCall {
        let next = u32::try_from(self.sites.len()).expect("internal: the code zone is small");
        let site = *self.by_address.entry(return_address as u64).or_insert(next);
        if site == next {
            let Some(call) = jit.return_call(return_address) else {
                unreachable!("internal: a frame's return address lies in an installed body");
            };
            self.sites.push(Site {
                address: return_address,
                call,
                reifies: jit.bodies[call.body as usize].reifies,
                followed_by: NONE,
                first_map: NONE,
            });
        }
        if let Some(last) = self.sites.get_mut(self.site as usize) {
            last.followed_by = site;
        }
        self.site = site;
        self.sites[site as usize].call
    }

    fn add_map(&mut self, map: FrameMap) -> u32 {
        self.maps.push(map);
        u32::try_from(self.maps.len() - 1).expect("internal: a frame has one map")
    }

    /// Works out every map, those of optimized code by its descriptions,
    /// those of baseline code by the analysis of its bodies.
    fn fill_maps(&mut self, mutator: &Mutator<'_>) {
        let mut asking = Vec::new();
        for index in 0..self.maps.len() {
            let map = &mut self.maps[index];
            let body = &mutator.jit.bodies[map.body as usize];
            let Some(code) = body.code.upgrade() else {
                unreachable!("internal: the body of a frame that stands lives");
            };
            map.argument_count = body.argument_count;
            map.addresses_own_slots = code.addresses_own_slots;
            if body.tier == super::Tier::Optimized {
                self.fill_optimized(mutator, index);
            } else {
                let retaining = map.retaining;
                // A frame whose callee's push was refused asks what it needs
                // to run its send again, which is no less than what it needs
                // past it.
                let asked = match map.waits {
                    // As the interpreter's frames are asked for a debugger.
                    _ if mutator.heap.keeps_every_variable() => Asked::Tainted,
                    Awaits::Value => Asked::InSend { retaining },
                    Awaits::Nothing | Awaits::RefusedCallee => Asked::Before { retaining },
                };
                if let Some(dead) = code.kept_registers_at(map.program_counter, asked) {
                    fill_registers(&mut self.words, map, body, &code, &dead);
                } else {
                    asking.push((map.body, map.program_counter, asked, index));
                }
            }
        }
        asking.sort_unstable();
        self.fill_baseline(mutator, &asking);
    }

    /// The words the maps of optimized code list, and the frame's own
    /// arguments, which are its sender's slots, as those it has no use for:
    /// what neither lists goes. No other word of it does, since whoever
    /// writes the interpreter's frame from it writes every register
    /// (`materialize::rebuild`); a debug build drops those too
    /// (`undescribed`).
    fn fill_optimized(&mut self, mutator: &Mutator<'_>, index: usize) {
        let map = &mut self.maps[index];
        let (copy, offset) = copy_and_offset(mutator, map);
        let Some(tagged) = copy.descriptions.tagged_slots(offset) else {
            unreachable!("internal: every address optimized code is left at is described");
        };
        map.needed = add_map_words(&mut self.words, tagged.always.words(), map.callee_from);
        let first = self.noted.len();
        for (noted, slots) in tagged.retained() {
            let words = add_map_words(&mut self.words, slots.words(), map.callee_from);
            self.noted.push((noted, words));
        }
        map.noted = first..self.noted.len();
        let arguments = 0..u32::from(map.argument_count);
        #[cfg(not(debug_assertions))]
        let unneeded = arguments;
        #[cfg(debug_assertions)]
        let unneeded = {
            let (undescribed, unmade) = undescribed(mutator, map);
            map.unmade = unmade;
            arguments.chain(undescribed)
        };
        map.unneeded = add_map_of(&mut self.words, unneeded);
    }

    /// Fills the maps of baseline code whose bodies keep no answer yet:
    /// `asking` holds what each asks of its body -- what the interpreter's
    /// frame would (`ActivationStack::asks`) --, ascending. The questions of
    /// one body are answered together, as many at a time as there is room
    /// for, and used before the next are.
    fn fill_baseline(&mut self, mutator: &Mutator<'_>, asking: &[(BodyIndex, u32, Asked, usize)]) {
        for of_one_body in asking.chunk_by(|first, second| first.0 == second.0) {
            let body = &mutator.jit.bodies[of_one_body[0].0 as usize];
            let Some(code) = body.code.upgrade() else {
                unreachable!("internal: the body of a frame that stands lives");
            };
            let questions: Vec<_> = of_one_body
                .chunk_by(|first, second| (first.1, first.2) == (second.1, second.2))
                .collect();
            for at_once in questions.chunks(mutator.heap.answers_at_once(&code)) {
                let asks: Vec<(u32, Asked)> = at_once
                    .iter()
                    .map(|alike| (alike[0].1, alike[0].2))
                    .collect();
                mutator.heap.keep_registers_asked(&code, &asks);
                for (alike, (program_counter, asked)) in at_once.iter().zip(asks) {
                    let dead = mutator
                        .heap
                        .unneeded_registers(&code, program_counter, asked);
                    for (_, _, _, index) in *alike {
                        fill_registers(&mut self.words, &mut self.maps[*index], body, &code, &dead);
                    }
                }
            }
        }
    }

    /// Marks the words of each of `frames` by its map, and adds the ids its
    /// header records to `names`.
    fn apply(
        &self,
        mutator: &Mutator<'_>,
        frames: &[Frame],
        standing: &mut StandingFrames,
        names: &mut NamedByFrames,
    ) {
        for Frame { registers, map } in frames {
            let map = &self.maps[*map as usize];
            standing.mark_words(*registers, &self.words[map.needed.clone()]);
            standing.add_unneeded(*registers, &self.words[map.unneeded.clone()]);
            for (noted, words) in &self.noted[map.noted.clone()] {
                if holds(mutator, *registers, map, *noted) {
                    standing.mark_words(*registers, &self.words[words.clone()]);
                }
            }
            if map.addresses_own_slots {
                let header = registers.header(map.argument_count);
                let (guard, level) = mutator.heap.walked_own_slot_ids(header);
                // A recursion's frames mostly name the same.
                if names.guards.last() != Some(&guard) {
                    names.guards.push(guard);
                }
                if names.levels.last() != Some(&level) {
                    names.levels.push(level);
                }
            }
            #[cfg(debug_assertions)]
            for number in &map.unmade {
                assert_eq!(
                    mutator.heap.walked_word(registers.register(*number)),
                    crate::heap::Immediate::NIL.bits(),
                    "internal: the word of a block that was not made holds nil"
                );
            }
        }
    }
}

/// Adds the map `map` to `words`, but for the words from `callee_from` on,
/// and answers where it lies there: a copy compiled while every variable is
/// kept names a register a send of it may have left something in, though the
/// frame's callee lies on it now.
fn add_map_words(words: &mut Vec<u64>, map: &[u64], callee_from: Option<u32>) -> Range<usize> {
    let start = words.len();
    words.extend_from_slice(map);
    if let Some(callee) = callee_from {
        for (word, first) in words[start..].iter_mut().zip((0..).step_by(64)) {
            let owned = callee.saturating_sub(first).min(u64::BITS);
            *word &= u64::MAX
                .checked_shl(owned)
                .map_or(u64::MAX, |callees| !callees);
        }
    }
    start..words.len()
}

/// `add_map_words` of the map of the registers `numbers`, in any order.
fn add_map_of(words: &mut Vec<u64>, numbers: impl Iterator<Item = u32>) -> Range<usize> {
    let start = words.len();
    for number in numbers {
        let index = start + (number / u64::BITS) as usize;
        if index >= words.len() {
            words.resize(index + 1, 0);
        }
        words[index] |= 1 << (number % u64::BITS);
    }
    start..words.len()
}

/// Whether the frame whose register 0 lies at `registers` says in `noted`
/// that a scope of it made a block.
fn holds(
    mutator: &Mutator<'_>,
    registers: StackPosition,
    map: &FrameMap,
    noted: NotedWord,
) -> bool {
    let count = map.argument_count;
    let slot = noted.slot.position(registers.header(count), count);
    mutator.heap.walked_word(slot) >> noted.bit & 1 == 1
}

/// Fills `map`, of frames of `body`'s baseline code, which was compiled from
/// `code`: with the words of its header that a frame goes on reading -- the
/// receiver, the current class, the closure a block runs for, and the object
/// of a frame that may have one -- and each register before its callee's
/// words, needed but for the `dead` ones.
fn fill_registers(
    words: &mut Vec<u64>,
    map: &mut FrameMap,
    body: &super::InstalledBody,
    code: &CompiledCode,
    dead: &[Range<u16>],
) {
    let count = body.argument_count;
    let arguments = u32::from(count);
    let first_above = arguments + u32::from(HEADER_REGISTERS);
    let above = u32::try_from(code.registers_above_header())
        .expect("internal: a body's registers are numbered in 16 bits");
    let end = map.callee_from.map_or(first_above + above, |callee| {
        callee.min(first_above + above)
    });
    let start = words.len();
    let length = (end.max(first_above) / u64::BITS) as usize + 1;
    words.resize(start + 2 * length, 0);
    let (needed, unneeded) = words[start..].split_at_mut(length);
    let set = |into: &mut [u64], number: u32| {
        into[(number / u64::BITS) as usize] |= 1 << (number % u64::BITS);
    };
    set(needed, u32::from(Heap::receiver_register(count)));
    set(needed, u32::from(Heap::current_class_register(count)));
    if body.is_block {
        set(needed, u32::from(Heap::operand_register(count)));
    }
    if body.reifies {
        set(needed, u32::from(Heap::reified_register(count)));
    }
    let mut dead = dead.iter().peekable();
    for number in (0..arguments.min(end)).chain(first_above..end) {
        while dead
            .next_if(|range| u32::from(range.end) <= number)
            .is_some()
        {}
        let is_dead = dead
            .peek()
            .is_some_and(|range| u32::from(range.start) <= number);
        set(
            if is_dead {
                &mut *unneeded
            } else {
                &mut *needed
            },
            number,
        );
    }
    map.needed = start..start + length;
    map.unneeded = start + length..start + 2 * length;
}

/// Hands the heap the tagged words of the stretch that stands, and keeps
/// what its frames name by number: one walk, before the safepoint does
/// anything, whatever it then does. A register no frame needs is dropped
/// (`r[vm.activation.dead-registers-nilled]`). What a return address says of
/// its frame is worked out once for all that stand there (`FrameMap`); a
/// frame's own cost is a step of the walk and its map laid over the
/// stretch's, and the frames of a recursion, through however many bodies,
/// look nothing up.
pub(crate) fn describe(mutator: &mut Mutator<'_>) {
    let Some(standing) = &mutator.jit.standing else {
        unreachable!("internal: a stretch is described while it stands");
    };
    let (asked_by, innermost, body) = (standing.asked_by, standing.innermost, standing.body);
    let Some(entered) = standing.entered else {
        unreachable!("internal: a stretch is described once the run loop has it");
    };
    let entry_registers = super::materialize::entry_registers(mutator);
    let pushed = matches!(entered, EnteredBy::APush(_)).then_some(entry_registers);
    #[cfg(all(test, debug_assertions))]
    let lookups_before = mutator.jit.return_lookups.get();
    let mut description = Description::read(mutator, asked_by, innermost, body, pushed);
    #[cfg(all(test, debug_assertions))]
    READ.with_borrow_mut(|all| {
        let lookups = mutator.jit.return_lookups.get() - lookups_before;
        all.push((description.frames.len(), lookups, description.maps.len()));
    });
    description.fill_maps(mutator);
    #[cfg(all(test, debug_assertions))]
    record_stood(mutator, &description, asked_by);
    let (Some(first), Some(outermost)) = (description.frames.first(), description.frames.last())
    else {
        unreachable!("internal: a stretch has a frame");
    };
    let entry_body = description.maps[outermost.map as usize].body;
    let mut standing_frames = entered_frames(mutator, (entered, entry_registers), entry_body, None);
    let first_map = &description.maps[first.map as usize];
    if asked_by == AskedBy::Push {
        mark_refused_callee(mutator, &mut standing_frames, body, innermost);
        mark_refused_send(mutator, &mut standing_frames, first.registers, first_map);
    } else {
        mark_beyond_the_map(mutator, &mut standing_frames, first.registers, first_map);
    }
    #[cfg(debug_assertions)]
    spoil_unread_registers(mutator, &standing_frames, asked_by, body);
    let mut names = NamedByFrames::default();
    description.apply(
        mutator,
        &description.frames,
        &mut standing_frames,
        &mut names,
    );
    mark_objects(&mut standing_frames, &mutator.jit.leaving);
    names.bodies = description.maps.iter().map(|map| map.body).collect();
    names.bodies.push(body);
    names.name_codes(mutator);
    mutator.jit.last_stretch = description;
    if let Some(standing) = &mut mutator.jit.standing {
        standing.names = names;
    }
    mutator.heap.stand(standing_frames);
}

impl NamedByFrames {
    /// Sorts the bodies the frames stand in, each once, and names the code of
    /// each.
    fn name_codes(&mut self, mutator: &mut Mutator<'_>) {
        self.bodies.sort_unstable();
        self.bodies.dedup();
        for index in &self.bodies {
            let body = &mutator.jit.bodies[*index as usize];
            let Some(code) = body.code.upgrade() else {
                unreachable!("internal: the body of a frame that stands lives");
            };
            let method = body.method.as_ref().and_then(std::rc::Weak::upgrade);
            let code_id = super::materialize::code_id(&mut mutator.heap, &code, method.as_ref());
            self.codes.push(code_id);
        }
    }
}

/// The words of a stretch entered so at the frame whose register 0 lies at
/// `registers`, which runs `body`, nothing said yet but of the header the
/// interpreter's push wrote; `above` is the interpreter's frame it stands
/// below, if it stands below one.
fn entered_frames(
    mutator: &mut Mutator<'_>,
    (entered, registers): (EnteredBy, StackPosition),
    body: BodyIndex,
    above: Option<FrameAbove>,
) -> StandingFrames {
    let body = &mutator.jit.bodies[body as usize];
    let argument_count = body.argument_count;
    let (below, called) = match entered {
        EnteredBy::APush(activation) => (activation, None),
        EnteredBy::ACall { sender, .. } => {
            let code = body.code.upgrade();
            let code = code.expect("internal: a frame's body lives");
            (sender, Some(code.kind))
        }
    };
    let entry = StandingEntry {
        below,
        registers,
        argument_count,
        called,
    };
    let mut frames = StandingFrames::new(entry, above);
    if let EnteredBy::APush(activation) = entered {
        // The interpreter's push wrote this header, and optimized code keeps
        // the current class alone of a word that repeats it.
        mutator.heap.restore_class_operand(activation);
        for word in 1..u32::from(HEADER_REGISTERS) {
            frames.mark(registers.register(u32::from(argument_count) + word));
        }
    }
    frames
}

/// Hands the heap the tagged words of the stretches that stand below frames
/// of the interpreter (`jit::held`), for the collection or the move about to
/// run, and keeps what they name by number: `describe` for frames that all
/// wait for a callee. One walk over them all, whose sites and maps the
/// stretches share, so that many short ones cost what one long one does.
/// `forget_held` ends it.
pub(crate) fn describe_held(mutator: &mut Mutator<'_>) {
    if mutator.jit.held.is_empty() {
        return;
    }
    // The headers written where the frames stand name objects no map lists.
    super::held::forget_what_was_read(mutator);
    let held = std::mem::take(&mut mutator.jit.held);
    let mut description = std::mem::take(&mut mutator.jit.last_held);
    description.forget();
    let mut ends = Vec::with_capacity(held.len());
    for stretch in &held {
        let (callee, entry) = (stretch.callee(), stretch.entry());
        description.site = NONE;
        description.callee = callee.header.header();
        description.waits = Awaits::Value;
        description.pushed = matches!(stretch.entered(), EnteredBy::APush(_)).then_some(entry);
        super::materialize::walk_down(
            mutator,
            (callee.registers, callee.past_slots, callee.return_address),
            entry,
            &mut mutator.jit.leaving_frames_of(stretch.leaving(), None),
            &mut description,
        );
        ends.push(description.frames.len());
    }
    description.fill_maps(mutator);
    let mut names = NamedByFrames::default();
    let mut stretches = Vec::with_capacity(held.len());
    let mut start = 0;
    for (stretch, end) in held.iter().zip(ends) {
        let frames = &description.frames[start..end];
        start = end;
        let Some(outermost) = frames.last() else {
            unreachable!("internal: a stretch has a frame");
        };
        let callee = stretch.callee();
        let above = FrameAbove {
            registers: callee.registers,
            header: callee.header.header(),
        };
        let mut standing = entered_frames(
            mutator,
            (stretch.entered(), stretch.entry()),
            description.maps[outermost.map as usize].body,
            Some(above),
        );
        description.apply(mutator, frames, &mut standing, &mut names);
        mark_objects(&mut standing, stretch.leaving());
        stretches.push(standing);
    }
    names.bodies = description.maps.iter().map(|map| map.body).collect();
    names.name_codes(mutator);
    mutator.jit.last_held = description;
    mutator.jit.held = held;
    mutator.jit.held_names = names;
    mutator.heap.stand_below(stretches);
}

/// Marks the words that name the objects `records` say were made of scopes of
/// their frames, and the classes kept for them, which no map of the code lists.
fn mark_objects(standing: &mut StandingFrames, records: &LeavingRecords) {
    for word in records.iter().flat_map(|record| record.object_words()) {
        standing.mark(word);
    }
    for word in records.iter().flat_map(|record| record.class_words()) {
        standing.mark(word);
    }
}

/// Forgets what `describe_held` read, the collection over.
pub(crate) fn forget_held(mutator: &mut Mutator<'_>) {
    if !mutator.jit.held.is_empty() {
        mutator.jit.held_names = NamedByFrames::default();
        mutator.heap.forget_standing_below();
    }
}

/// Marks what a refused call handed its callee, whose prologue runs again:
/// the arguments, and the registers the convention hands the receiver, the
/// current class and, for a block, the closure and the argument the call
/// places itself, `cull:`'s receiver, over.
fn mark_refused_callee(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    body: BodyIndex,
    registers: StackPosition,
) {
    let (argument_count, is_block) = {
        let body = &mutator.jit.bodies[body as usize];
        (body.argument_count, body.is_block)
    };
    let roles = Roles::of_abi(Abi::host());
    let block = &mutator.jit.block;
    let mut add = |register: ns_assembler::Register| -> u64 {
        let word = SavedRegisters::word_of(register.0);
        let bits = block.get(word);
        standing.add_register(word, bits);
        bits
    };
    add(roles.callee_receiver());
    add(roles.callee_class());
    if is_block {
        add(roles.callee_closure());
        // The one argument lies in its slot only where the register says
        // that it holds no value.
        if argument_count == 1 && add(roles.callee_argument()) != Word::NO_VALUE_BITS {
            return;
        }
    }
    for number in 0..u32::from(argument_count) {
        standing.mark(registers.register(number));
    }
}

/// Marks what the frame needs beside its map whose send's callee was refused,
/// if it runs the send again: the slots it placed its arguments on, which the
/// send takes them from (`materialize::give_back_the_sources`), since a
/// block's callee lies past them; and in optimized code what the description
/// of the refused call lists.
fn mark_refused_send(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    registers: StackPosition,
    map: &FrameMap,
) {
    let slots = super::materialize::argument_slots_of(mutator, map.body, map.address);
    for number in slots.into_iter().flatten() {
        standing.mark(registers.register(number));
    }
    if mutator.jit.bodies[map.body as usize].tier != super::Tier::Optimized {
        return;
    }
    let (copy, offset) = copy_and_offset(mutator, map);
    let Some(point) = copy.descriptions.refused(offset) else {
        unreachable!("internal: a call that can be refused is described for it");
    };
    let holds = |noted: NotedWord| holds(mutator, registers, map, noted);
    // One the call wrote over, the send takes back from a slot.
    point.each_tagged_word(holds, |slot| {
        let number = u32::from(slot.0);
        if map.owns(number) {
            standing.mark(registers.register(number));
        }
    });
}

/// What a debug build leaves in a saved register no one is to read again: no
/// address of code or data on any processor the JIT runs on -- its bits past
/// the forty-eighth are neither all clear nor all set, also where the topmost
/// byte is ignored --, and no word a tagged one is known by.
#[cfg(debug_assertions)]
pub(super) const UNREAD_REGISTER: u64 = 0x7E57_7E57_7E57_7E57;

/// Writes `UNREAD_REGISTER` over every machine register the exit saved that
/// holds, by all that is said of the frames, nothing the code goes on with:
/// none that plays a pinned role, that `standing` has the collections trace,
/// or that hands a refused block's prologue whether its activation counts. A
/// register the code reads all the same, and one that names a place in the
/// code zone or an object, which the safepoint may move, then goes wrong where
/// it is read, and at once, instead of only after a safepoint that moved what
/// it named. A `Float64` in a register is described by no one here, so the
/// float registers are left be where optimized code, the one tier that keeps
/// any, stopped in its middle.
#[cfg(debug_assertions)]
fn spoil_unread_registers(
    mutator: &Mutator<'_>,
    standing: &StandingFrames,
    asked_by: AskedBy,
    body: BodyIndex,
) {
    let abi = Abi::host();
    let roles = Roles::of_abi(abi);
    let body = &mutator.jit.bodies[body as usize];
    let refused = asked_by == AskedBy::Push;
    let mut kept: Vec<usize> = [roles.frame, roles.context, roles.object_space]
        .into_iter()
        .chain((refused && body.is_block).then(|| roles.callee_counted()))
        .map(|register| SavedRegisters::word_of(register.0))
        .collect();
    kept.extend(standing.registers().iter().map(|(word, _)| *word));
    let (registers, floats) = abi.registers_of_values();
    let block = &mutator.jit.block;
    for word in registers.into_iter().map(SavedRegisters::word_of) {
        if !kept.contains(&word) {
            #[cfg(test)]
            SPOILED.with_borrow_mut(|all| all.push(block.get(word)));
            block.set(word, UNREAD_REGISTER);
        }
    }
    if refused || body.tier == super::Tier::Baseline {
        for word in floats.map(SavedRegisters::word_of_float) {
            block.set(word, UNREAD_REGISTER);
        }
    }
}

/// The exit the innermost frame, one of optimized code, stands at.
fn exit_stood_at<'mutator>(
    mutator: &'mutator Mutator<'_>,
    map: &FrameMap,
) -> &'mutator StandingExit {
    let body = &mutator.jit.bodies[map.body as usize];
    let stand = mutator.jit.offset_in(body, map.address).and_then(|offset| {
        let place = body
            .stands
            .binary_search_by_key(&offset, |stand| stand.exit)
            .ok()?;
        Some(&body.stands[place])
    });
    let Some(stand) = stand else {
        unreachable!("internal: a frame of optimized code stands at an exit that says how");
    };
    stand
}

/// Marks what the code of the innermost frame goes on reading that no
/// description lists: words of its frame, and machine registers.
fn mark_beyond_the_map(
    mutator: &Mutator<'_>,
    standing: &mut StandingFrames,
    registers: StackPosition,
    map: &FrameMap,
) {
    if mutator.jit.bodies[map.body as usize].tier == super::Tier::Baseline {
        return;
    }
    let stand = exit_stood_at(mutator, map);
    for number in &stand.words {
        standing.mark(registers.register(*number));
    }
    let mut left = stand.registers;
    while left != 0 {
        let number = u8::try_from(left.trailing_zeros())
            .expect("internal: a register's number is a bit of 32");
        left &= left - 1;
        let word = SavedRegisters::word_of(number);
        standing.add_register(word, mutator.jit.block.get(word));
    }
}

/// A frame of a stretch that stood, for a test to read.
#[cfg(all(test, debug_assertions))]
#[derive(Debug, Clone)]
pub(super) struct Stood {
    /// The body's, and those of the scopes it stood in that its copy
    /// inlined.
    pub(super) codes: Vec<CodeId>,
    pub(super) tier: super::Tier,
    pub(super) asked_by: AskedBy,
    /// What a frame of optimized code held there.
    pub(super) point: Option<super::optimizing::description::Point>,
}

#[cfg(all(test, debug_assertions))]
thread_local! {
    /// The frames of each stretch described since a test took them,
    /// innermost first.
    pub(super) static STOOD: std::cell::RefCell<Vec<Vec<Stood>>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// What each register held that was written over since a test took them.
    pub(super) static SPOILED: std::cell::RefCell<Vec<u64>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Of each stretch described since a test took them: how many frames it
    /// had, how many calls its walk looked up by their return addresses, and
    /// how many maps it worked out.
    pub(super) static READ: std::cell::RefCell<Vec<(usize, u64, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(all(test, debug_assertions))]
fn record_stood(mutator: &mut Mutator<'_>, description: &Description, asked_by: AskedBy) {
    let stood = description
        .frames
        .iter()
        .map(|frame| {
            let map = &description.maps[frame.map as usize];
            let body = &mutator.jit.bodies[map.body as usize];
            let (tier, code) = (body.tier, body.code.upgrade().expect("it lives"));
            let method = body.method.as_ref().and_then(std::rc::Weak::upgrade);
            let mut bodies = vec![(code, method)];
            let mut point = None;
            if tier == super::Tier::Optimized {
                let (copy, offset) = copy_and_offset(mutator, map);
                point = copy.descriptions.point(offset);
                bodies.extend(
                    point
                        .iter()
                        .flat_map(|point| &point.scopes)
                        .filter_map(|scope| copy.inlined_scope(scope.scope))
                        .map(|scope| (Rc::clone(&scope.code), scope.method.clone())),
                );
            }
            let codes = bodies
                .iter()
                .map(|(code, method)| {
                    super::materialize::code_id(&mut mutator.heap, code, method.as_ref())
                })
                .collect();
            Stood {
                codes,
                tier,
                asked_by,
                point,
            }
        })
        .collect();
    STOOD.with_borrow_mut(|all| all.push(stood));
}

/// The metadata of the copy a frame runs that stands as `map` says, and
/// where in its code it stands.
fn copy_and_offset(mutator: &Mutator<'_>, map: &FrameMap) -> (Rc<OptimizedMetadata>, u32) {
    let Some(found) = mutator.jit.copy_and_offset(map.body, map.address) else {
        unreachable!("internal: optimized code keeps its metadata while a frame stands in it");
    };
    found
}

/// The words of a frame of optimized code past its arguments that hold a
/// tagged word at times, for the check that code reads none that no map
/// lists here -- everything before the raw area but the words of a header
/// that are none, the words of the callee, and those of a block the code did
/// not make --, and those last. Such a word is described as the block and not
/// as tagged, and the code may go on reading it, to hand the block on to a
/// scope it inlined. Where the code wrote it before it stopped, it holds
/// `nil` (`Node::EliminatedBlock`), which names no object, so that no
/// collection has to know it, and `Description::apply` checks that it does.
/// An allocation that finds eden full writes nothing: a word it left
/// unwritten (`StandingExit::unwritten`) holds what lay there before, while a
/// machine register holds the `nil`. Nothing reads such a word before the
/// code or the exit writes it, and neither answer names it.
#[cfg(debug_assertions)]
fn undescribed(mutator: &Mutator<'_>, map: &FrameMap) -> (Vec<u32>, Vec<u32>) {
    let body = &mutator.jit.bodies[map.body as usize];
    let (raw_start, argument_count) = (body.layout.raw_start, u32::from(map.argument_count));
    let (copy, offset) = copy_and_offset(mutator, map);
    let Some(point) = copy.descriptions.point(offset) else {
        unreachable!("internal: every address optimized code is left at is described");
    };
    let mut unmade = unmade_words(&copy, &point);
    let mut kept = unmade.clone();
    if map.waits == Awaits::Nothing {
        let unwritten = &exit_stood_at(mutator, map).unwritten;
        unmade.retain(|number| {
            !u16::try_from(*number).is_ok_and(|number| unwritten.binary_search(&number).is_ok())
        });
    }
    for scope in &point.scopes {
        let Some(inlined) = copy.inlined_scope(scope.scope) else {
            kept.extend(argument_count..argument_count + u32::from(HEADER_REGISTERS));
            continue;
        };
        let arguments = inlined.code.argument_count;
        let header = inlined.offset + arguments;
        let tagged = [
            Heap::receiver_register(arguments),
            Heap::current_class_register(arguments),
            Heap::operand_register(arguments),
        ]
        .map(|register| inlined.offset + register);
        kept.extend(
            (header..header + HEADER_REGISTERS)
                .filter(|word| !tagged.contains(word))
                .map(u32::from),
        );
    }
    kept.sort_unstable();
    let undescribed = (argument_count..raw_start)
        .take_while(|number| map.owns(*number))
        .filter(|number| kept.binary_search(number).is_err())
        .collect();
    (undescribed, unmade)
}

/// The registers of the frame that stand at `point` for a block the code has
/// not made, those among them a block of its scope would copy.
#[cfg(debug_assertions)]
fn unmade_words(copy: &OptimizedMetadata, point: &Point) -> Vec<u32> {
    let mut words = Vec::new();
    let mut add = |scope: u16, places: &[(u16, DescribedPlace)]| {
        let offset = copy.inlined_scope(scope).map_or(0, |scope| scope.offset);
        let unmade = places
            .iter()
            .filter(|(_, place)| matches!(place, DescribedPlace::Virtual(_)));
        words.extend(unmade.map(|(register, _)| u32::from(offset + register)));
    };
    for scope in &point.scopes {
        add(scope.scope, &scope.registers);
        if let Some(retained) = &scope.retained {
            add(scope.scope, &retained.registers);
        }
    }
    for VirtualObject::Block { home, copied, .. } in &point.objects {
        add(*home, copied);
    }
    words
}

/// How many words of the activation stack the stretch that stands lies on,
/// past those of the frames below it: a collection reads it as it reads
/// them, though the stack's top lies below it.
#[cfg(debug_assertions)]
pub(crate) fn words(mutator: &Mutator<'_>) -> usize {
    let below = mutator.heap.activation_stack_top();
    let innermost = mutator
        .jit
        .standing
        .as_ref()
        .and_then(|standing| below.register_at(standing.innermost));
    innermost.map_or(0, |words| words as usize)
}

/// Adds what the frames that stand name by number to the roots a full
/// collection reads off the stack (`Mutator::reclaim_ids`). The feedback
/// bases, those of the bodies and of the scopes they inlined, are read off
/// the bodies at each collection, since one that slides the ranges rewrites
/// them there, and a debug build may make another at the same safepoint.
///
/// An exit asks a body's code id afresh (`materialize::code_id`), so that a
/// frame would go on under an id minted anew. The codes are named all the
/// same: which bodies run is asked by these ids (`Heap::running_bodies`), and
/// a body whose id goes loses its rows -- its machine entry, its budget, its
/// copies' -- though a frame runs it. The bases, the guards and the levels
/// the frame's code goes on with as they are: a range another family took, or
/// an application minted again, it would take for its own.
pub(crate) fn roots_into(mutator: &Mutator<'_>, roots: &mut StackRoots) {
    if let Some(standing) = &mutator.jit.standing {
        names_into(mutator, &standing.names, roots);
    }
    names_into(mutator, &mutator.jit.held_names, roots);
}

fn names_into(mutator: &Mutator<'_>, names: &NamedByFrames, roots: &mut StackRoots) {
    roots.codes.extend_from_slice(&names.codes);
    for index in &names.bodies {
        let body = &mutator.jit.bodies[*index as usize];
        roots.feedback_bases.push(body.feedback_base);
        if let Some(metadata) = &body.metadata {
            let scopes = metadata.scopes.iter().flatten();
            roots
                .feedback_bases
                .extend(scopes.map(|scope| scope.feedback_base.get()));
        }
    }
    roots.recorded_guards.extend_from_slice(&names.guards);
    roots.entered_levels.extend_from_slice(&names.levels);
}

/// A debug build's check, after a full collection freed the ids nothing
/// named, that every number the frames that stand name still names what it
/// did when they were described (`roots_into`): each body's code its id, the
/// feedback bases of the body and of the scopes it inlined none of
/// `freed_ranges`, which ascend, each guard and each level an application.
#[cfg(debug_assertions)]
pub(crate) fn verify_named_ids(
    mutator: &Mutator<'_>,
    freed_ranges: &[crate::interpreter::FeedbackBase],
) {
    let standing = mutator.jit.standing.as_ref();
    let names = standing.map(|standing| &standing.names);
    for names in names.into_iter().chain([&mutator.jit.held_names]) {
        for (index, code_id) in names.bodies.iter().zip(&names.codes) {
            let body = &mutator.jit.bodies[*index as usize];
            assert!(
                body.code
                    .upgrade()
                    .is_some_and(|code| mutator.heap.minted_code_id(&code) == Some(*code_id)),
                "internal: the code id of a standing frame's body was reclaimed"
            );
        }
        let mut roots = StackRoots::default();
        names_into(mutator, names, &mut roots);
        assert!(
            roots.feedback_bases.iter().all(|base| freed_ranges
                .binary_search_by_key(&base.raw(), |freed| freed.raw())
                .is_err()),
            "internal: a feedback base a standing frame names was reclaimed"
        );
        assert!(
            roots.recorded_guards.iter().all(|guard| {
                *guard == crate::mixin::DispatchId::NONE
                    || mutator.heap.application_of_dispatch_id(*guard).is_some()
            }) && roots.entered_levels.iter().all(|level| {
                *level == crate::heap::ApplicationIndex::UNREGISTERED
                    || mutator.heap.application_ref(*level).is_some()
            }),
            "internal: an application a standing frame names was reclaimed"
        );
    }
}

/// The bodies the frames that stand stand in, ascending; none where none
/// stand.
pub(crate) fn bodies(jit: &super::JitState) -> &[BodyIndex] {
    jit.standing
        .as_ref()
        .map_or(&[], |standing| &standing.names.bodies)
}

/// The place of the word the frame at `index` of `description` is returned
/// into by: its callee's, or for the caller of a refused push, which keeps
/// none, `None`; and `None` for the innermost, which waits for no callee.
fn named_at(description: &Description, index: usize) -> Option<StackPosition> {
    let callee = description.frames[index.checked_sub(1)?];
    let arguments = description.maps[callee.map as usize].argument_count;
    Some(super::materialize::return_address_place(
        callee.registers,
        arguments,
    ))
}

/// The address the frame at `index` of `description` is returned into at, as
/// its callee, or the block for a refused push, has it: the return stub's for
/// one that is to leave its code. `None` for the innermost of a stretch no
/// push asked for.
fn returned_into_at(
    mutator: &Mutator<'_>,
    description: &Description,
    asked_by: AskedBy,
    index: usize,
) -> Option<u64> {
    match named_at(description, index) {
        Some(place) => Some(mutator.heap.walked_word(place)),
        None => (asked_by == AskedBy::Push).then(|| {
            let block = &mutator.jit.block;
            block.get(BlockWord::RefusedReturnAddress.index())
        }),
    }
}

/// Writes `address` where `returned_into_at` reads it.
fn return_into_at(
    mutator: &mut Mutator<'_>,
    description: &Description,
    index: usize,
    address: u64,
) {
    match named_at(description, index) {
        Some(place) => mutator.heap.set_walked_word(place, address),
        None => {
            let word = BlockWord::RefusedReturnAddress.index();
            mutator.jit.block.set(word, address);
        }
    }
}

/// Has every frame that stands in code given up since it was compiled leave
/// it once its callee returns -- under the stress mode `LEAVE_CALLERS`, where
/// `all` is set, every frame of optimized code --, but for those that are to
/// leave already: the last thing the safepoint does, so that whatever gave a
/// copy up there is met. One pass over the frames as they were read, outermost
/// first, a look at the records for each, and none where no such copy is among
/// the bodies. The innermost, which waits for no
/// callee, leaves as it is to go on (`resumed`).
pub(crate) fn leave(mutator: &mut Mutator<'_>, all: bool) {
    let given_up = |body: &BodyIndex| mutator.jit.bodies[*body as usize].given_up;
    let Some(standing) = &mutator.jit.standing else {
        return;
    };
    if !all && !standing.names.bodies.iter().any(given_up) {
        return;
    }
    let asked_by = standing.asked_by;
    let description = std::mem::take(&mut mutator.jit.last_stretch);
    let return_stub = mutator.jit.leaving_frames().return_stub();
    let zone = mutator.jit.zone_address();
    for (index, frame) in description.frames.iter().enumerate().rev() {
        if mutator.jit.leaving.get(frame.registers).is_some() {
            continue;
        }
        let body = &mutator.jit.bodies[description.maps[frame.map as usize].body as usize];
        if !(body.given_up || all && body.tier == super::Tier::Optimized) {
            continue;
        }
        let Some(address) = returned_into_at(mutator, &description, asked_by, index) else {
            continue;
        };
        let Ok(original) = u32::try_from(address - zone) else {
            unreachable!("internal: a frame returns into the code zone");
        };
        let record = LeavingFrame::new(frame.registers, CodeOffset(original));
        mutator.jit.leaving.insert(record);
        return_into_at(mutator, &description, index, return_stub);
        mutator.jit.statistics.leaving_frames += 1;
    }
    mutator.jit.last_stretch = description;
}

/// Moves with their code the addresses the frames that stand hold of it, a
/// compaction having slid the bodies: `moved` answers each old index's new one
/// and how far down its bytes went. The words their callees return by, or
/// their records' for those that are to leave, a refused push's return
/// address, the address the exit was made at, and what was read of the frames
/// by the bodies' indexes. One pass over the frames.
pub(super) fn code_moved(mutator: &mut Mutator<'_>, moved: &[Option<(BodyIndex, u32)>]) {
    let Some(mut standing) = mutator.jit.standing.take() else {
        return;
    };
    let new_place = |body: BodyIndex| -> (BodyIndex, u32) {
        let Some(place) = moved[body as usize] else {
            unreachable!("internal: a body a frame stands in is not reclaimed");
        };
        place
    };
    let mut description = std::mem::take(&mut mutator.jit.last_stretch);
    let return_stub = mutator.jit.leaving_frames().return_stub();
    for (index, frame) in description.frames.iter().enumerate() {
        let (_, delta) = new_place(description.maps[frame.map as usize].body);
        let address = returned_into_at(mutator, &description, standing.asked_by, index);
        match address {
            None => {}
            Some(address) if address == return_stub => {
                let Some(record) = mutator.jit.leaving.get_mut(frame.registers) else {
                    unreachable!("internal: a frame that returns into the stub has a record");
                };
                record.original.0 -= delta;
            }
            Some(address) => {
                return_into_at(mutator, &description, index, address - u64::from(delta));
            }
        }
    }
    for map in &mut description.maps {
        let (body, delta) = new_place(map.body);
        map.body = body;
        map.address -= delta as usize;
    }
    // By the old addresses; the next stretch is read afresh.
    description.sites.clear();
    description.by_address.clear();
    mutator.jit.last_stretch = description;
    let (body, delta) = new_place(standing.body);
    standing.body = body;
    let exit = BlockWord::ExitCodeAddress.index();
    let block = &mutator.jit.block;
    block.set(exit, block.get(exit) - u64::from(delta));
    // The survivors keep their order.
    for body in &mut standing.names.bodies {
        *body = new_place(*body).0;
    }
    mutator.jit.standing = Some(standing);
}

/// A debug build's check that every address of code the frames that stand hold
/// names what it named when they were read: each return address, a leaving
/// frame's as its record has it, a call of the frame's body, and the exit's,
/// which one word alone holds, a place of the body the exit lies in.
#[cfg(debug_assertions)]
pub(super) fn verify_addresses(mutator: &Mutator<'_>) {
    let Some(standing) = &mutator.jit.standing else {
        return;
    };
    // Frames nothing has read hold what they held.
    if standing.names.bodies.is_empty() {
        return;
    }
    let description = &mutator.jit.last_stretch;
    let mut leaving = mutator.jit.leaving_frames();
    for (index, frame) in description.frames.iter().enumerate() {
        let Some(mut address) = returned_into_at(mutator, description, standing.asked_by, index)
        else {
            continue;
        };
        if let Some((original, registers)) = leaving.named_by(address) {
            assert!(
                registers == frame.registers,
                "internal: the records are in the order of their frames"
            );
            address = original;
        }
        let map = &description.maps[frame.map as usize];
        let call = mutator.jit.return_call(return_address_of(address));
        assert!(
            call.is_some_and(|call| call.body == map.body)
                && return_address_of(address) == map.address,
            "internal: a standing frame's return address names no call of its body"
        );
    }
    assert_eq!(
        leaving.len(),
        0,
        "internal: a record names a frame that stands"
    );
    let exit = return_address_of(mutator.jit.block.get(BlockWord::ExitCodeAddress.index()));
    assert_eq!(
        mutator.jit.installed_index_at(exit),
        Some(standing.body),
        "internal: the exit the frames stand at lies in its body"
    );
    let handed = Roles::of_abi(Abi::host()).exit_code_address();
    // Cleared as they stopped, and written over as they were described, but
    // where the callee of a refused push is handed something in it.
    assert_ne!(
        mutator.jit.block.get(SavedRegisters::word_of(handed.0)),
        exit as u64,
        "internal: only the block's own word names the exit the frames stand at"
    );
}

/// Lets the frames that stood go on in their code, the safepoint served --
/// every register loaded with what it held, a tagged one with what the
/// collector left of it --, or, where something the safepoint left asked for
/// needs the interpreter's frames, or a stack has no room for the entry, has
/// them take the full exit. Answers as the entry they left does, that has
/// not come back until now.
#[cold]
#[inline(never)]
pub(crate) fn resumed(mutator: &mut Mutator<'_>) -> Resumption {
    let Some(standing) = mutator.jit.standing.take() else {
        unreachable!("internal: frames go on that stood");
    };
    let Some(entered) = standing.entered else {
        unreachable!("internal: a stretch goes on once the run loop had it");
    };
    let block = mutator.jit.block.clone();
    if let Some(frames) = mutator.heap.take_standing() {
        for (word, bits) in frames.registers() {
            block.set(*word, *bits);
        }
    }
    super::refresh_lasting_words(mutator, &block);
    super::reset_counting_words(mutator, &block);
    let abi = Abi::host();
    // No frame goes on in code that was given up; those further down wait
    // for their callees (`leave`).
    let leaves = standing.leaves
        || needs_the_interpreters_frames(mutator)
        || mutator.jit.bodies[standing.body as usize].given_up
        || !super::has_room_to_enter(mutator, |counts| &mut counts.after_standing);
    if !leaves && standing.asked_by == AskedBy::Push && abi.calls_push() {
        // The refused call's return address lies in the word the stack
        // pointer names, which is no frame's yet and was dropped.
        let stack_pointer = SavedRegisters::word_of(Roles::of_abi(abi).stack_pointer.0);
        let Some(place) = mutator
            .heap
            .position_of_machine_address(block.get(stack_pointer))
        else {
            unreachable!("internal: machine code stands on the activation stack");
        };
        let return_address = block.get(BlockWord::RefusedReturnAddress.index());
        mutator.heap.set_walked_word(place, return_address);
    }
    if let EnteredBy::APush(activation) = entered {
        mutator.heap.renote_entered_object(activation);
    }
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: machine code stands in a zone");
    };
    let code = Rc::clone(zone.writer.zone());
    let resume_stub = zone.resume_stub;
    let goes_on = if leaves {
        zone.exit_past_standing
    } else {
        CodeOffset(mutator.jit.bodies[standing.body as usize].start + standing.resume)
    };
    block.set(
        BlockWord::MachineEntry.index(),
        code.executable_address(goes_on) as u64,
    );
    super::forget_last_exit(mutator);
    let kind = super::enter_block(mutator, &code, resume_stub, &block);
    let resumption = left_again(mutator, entered, &block, kind);
    if standing.leaves {
        // Those that stood below the interpreter's before as well.
        super::held::settle(mutator);
    }
    resumption
}

/// What the run loop goes on with once a stretch it came back into, first
/// `entered` so, left with `kind`: what the entry would have answered that has
/// not come back until now.
pub(super) fn left_again(
    mutator: &mut Mutator<'_>,
    entered: EnteredBy,
    block: &ns_memory::EntryBlock,
    kind: u64,
) -> Resumption {
    match entered {
        EnteredBy::APush(activation) => super::left_a_push(mutator, activation, block, kind),
        EnteredBy::ACall { sender, counted } => {
            match super::left_a_call(mutator, sender, block, kind, counted) {
                Called::Returned { value } => {
                    if !counted {
                        mutator.heap.adjust_counted_depth(1);
                    }
                    mutator
                        .jit
                        .count_returned(|counts| &mut counts.after_standing);
                    Resumption::ReturnedToSend { sender, value }
                }
                Called::Stopped(resumption) => resumption,
                Called::Refused => {
                    unreachable!("internal: a callee that stood was not refused")
                }
            }
        }
    }
}
