//! What a callee may leave in its sender's scratch registers: one forward
//! pass over a body's instructions, over bitsets (`docs/design/compiler.md`,
//! "What a callee leaves").
//!
//! A send's callee is laid on its argument slots, so its header and window
//! go over every register of the sender above the slots, and after the
//! send returns those registers hold whatever the callee left there. Every
//! send therefore *taints* the registers at and above its slot end, but a
//! `SendMirror` of a row that is not called with its frames standing
//! (`MachineCall::lies_on_the_slots`), whose leaf lays nothing there. A
//! send writes none of its slots for certain -- the run loop reads one
//! argument, or consecutive ones, where they stand, and a primitive or an
//! accessor answers without a push -- so a slot keeps whatever status it
//! had. `InitializeSuperclass` and `InitializeAppliedLevel` taint their
//! slots too: the initializer they reach past levels that run nothing takes
//! none of the arguments, and machine code lays its header where the slots
//! begin (`r[vm.activation.only-senders-callee-on-slots]`). A write of a
//! register cleans it. Every scratch register is tainted
//! at entry, since a push fills none of them. Registers below
//! `local_count` -- the arguments, the header's numbers and the named
//! locals -- are never tainted: no callee is laid below the scratch, and
//! a push fills them.
//!
//! The pass keeps one current bitset of the tainted registers. A forward
//! jump ORs it into its target's pending bitset; reaching that target ORs
//! the pending bitset in, or takes it over where control does not fall
//! into the target. A loop head, when reached, is tainted at and above the
//! least register any send in the loop taints, which is what every later
//! iteration can bring there; the loop's own code cannot taint below it,
//! so the back edge needs no second pass.
//!
//! An image is untrusted input, and the decoder runs this on every body it
//! reads, so the pass is bounded before it allocates: it refuses a body of
//! more than `INSTRUCTION_LIMIT` instructions, more than `PENDING_LIMIT`
//! targets pending at once, more than `LOOP_LIMIT` loops open at once,
//! loops that cross, and a jump into a loop past its head. None of them
//! refuses a body either lowering emits (the proof is
//! `docs/design/compiler.md`, "What a callee leaves").
//!
//! `check` also holds a body to its inlined lifetimes (`InlinedLifetime`):
//! wherever the pass stands in no stretch of an inlined block's, the
//! block's registers are tainted, as the collector's pre-pass drops them
//! there, and a write there cleans none of them, since the pre-pass may
//! drop them before the next instruction as well; inside a stretch a write
//! cleans one. A loop head is tainted, besides, with the registers of every
//! block that stands in a stretch there that ends inside the loop, which
//! the back edge can bring around. So a body that reads such a register
//! where the pre-pass may have dropped it is refused as one that reads a
//! leftover is.
//!
//! The decoder's refusal (`image::decode`'s `verify_body`) and a debug
//! build's check of every compiled body call `check`; the collector's
//! pre-pass (`Heap::trace_stack`) asks `tainted_at` through each body's
//! `RegisterSets`, which keeps what it answered with the temporaries of the
//! inlined blocks whose evaluation the frame does not stand in added
//! (`with_ended_temporaries`).
//!
//! The other question about a body's registers is answered here as well:
//! which of them it still needs (`answer_all`), by a pass over the same
//! instructions from the last to the first (`needs`), within the same
//! limits. The pre-pass asks it of every frame unless a debugger keeps
//! every variable (`Heap::keeps_every_variable`), and so do a suspension,
//! a divorce and the optimizing tier's snapshots.

use std::borrow::Cow;
use std::cell::{Cell, Ref, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::builtins::primitive::mirror_entry;
use crate::hash::IdentityMap;
use crate::jit::optimizing::snapshot::DeadSets;

use super::{
    CodeKind, CompiledCode, HEADER_REGISTERS, INSTRUCTION_LIMIT, InlinedLifetime, Instruction,
    UnwindMarker, falls_through, jump_target, register_written, registers_read,
};

/// The parser's nesting limit (`ns_syntax`'s `MAX_DEPTH`): how many guarded
/// productions -- a primary, a block literal among them -- may be open at
/// once. Pinned by `the_parser_accepts_no_deeper_nesting`.
pub(crate) const PARSER_NESTING_LIMIT: usize = 128;

/// How many forward jump targets a compiled body keeps pending at once, at
/// most.
///
/// Every forward jump the optimized lowering emits belongs to an inlined
/// form (`emit_guarded_branch`, `lower_while`, `lower_mirror_send`,
/// `lower_integer_binary`), and every one the reference lowering emits to
/// its loop (`Body::while_loop`), which keeps two open over its body's
/// `value` send and has no block literal of its code inline. Over the
/// code inside one of its block literals a form keeps at most two of its
/// own jumps open, and over its own instructions at most three: a guarded
/// branch's guard, its false branch and its true arm's exit, just as the
/// exit opens. Every form's own instructions lie inside at most
/// `PARSER_NESTING_LIMIT - 1` block literals, since its operands or its
/// blocks take one guarded production more. So at most `2 × 127 + 3` jumps
/// are open, the most of a guarded branch at the deepest point a form can
/// stand at, and no more targets than jumps are pending
/// (`docs/design/compiler.md`, "What a callee leaves").
pub(crate) const PENDING_LIMIT: usize = 2 * (PARSER_NESTING_LIMIT - 1) + 3;

/// How many loops a compiled body has open at once -- nested, each inside
/// the one around it -- at most.
///
/// Every loop either lowering emits is a `whileTrue:` or one of its
/// relatives over block literals, with one back edge each (`lower_while`,
/// and the reference lowering's `Body::while_loop`, whose blocks are real
/// closures, so that one of its bodies never holds two of its loops). A
/// loop's code is its condition's and its body's block literals, so a loop
/// nested in another lies inside one of the outer one's block literals, and the innermost of `depth` nested loops
/// lies inside `depth - 1` of them. Its own instructions lie inside at most
/// `PARSER_NESTING_LIMIT - 1` block literals (`PENDING_LIMIT`), so at most
/// `PARSER_NESTING_LIMIT` loops are open (`docs/design/compiler.md`, "What
/// a callee leaves").
pub(crate) const LOOP_LIMIT: usize = PARSER_NESTING_LIMIT;

/// A loop's floor that stands for none: a loop without a send. No floor
/// the pass keeps reaches it, since each is below `register_count`.
const NO_FLOOR: u16 = u16::MAX;

/// Why a body is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeftoverRefusal {
    /// `instruction` reads `register`, which may hold a callee's leftover
    /// or a word the push left there.
    Read { instruction: u32, register: u16 },
    /// `instruction` reads `register`, an inlined block's temporary, where
    /// the collector's pre-pass may have dropped it: past every stretch of
    /// the block's, or in one the evaluation entered without writing it.
    EndedRead { instruction: u32, register: u16 },
    /// At `instruction` the body passes what no compiled body reaches:
    /// more instructions than `INSTRUCTION_LIMIT`, more than
    /// `PENDING_LIMIT` targets pending, more than `LOOP_LIMIT` loops open,
    /// loops that cross, or a jump into a loop past its head.
    PastTheBound { instruction: u32 },
}

/// Checks `instructions`, the body of a code whose first scratch register
/// is `local_count`, whose register file is `register_count` long and
/// whose inlined lifetimes are `lifetimes`, and keeps nothing: what the
/// image decoder runs. `lifetimes` is in canonical order, one block's
/// stretches apart, every register below `local_count` and every stretch
/// within the body (`r[bytecode.verify.inlined-lifetimes]`), which the
/// decoder checks first.
pub(crate) fn check(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    lifetimes: &[InlinedLifetime],
) -> Result<(), LeftoverRefusal> {
    analyze(instructions, local_count, register_count, &[], lifetimes).map(|_| ())
}

/// What `tainted_at` answers.
type Tainted = (Vec<Vec<Range<u16>>>, bool);

/// The registers that may hold a callee's leftover, or a word the push
/// left there, just before each instruction of `program_counters`, which
/// is ascending: sorted disjoint ranges, none for an instruction no path
/// reaches, from one pass. What the collector's pre-pass asks of a body,
/// through its `RegisterSets`, the first time it meets a frame running the
/// body at a program counter.
///
/// A frame is asked at the program counter its header stores. Every
/// instruction that hands control to a frame above its own stores its
/// own index first -- a send (`vm::send`, `vm::send_mirror`), and so a
/// `ResolveFuture` that calls a future's `resolve`, an `InitializeSlot`
/// that forces a future (`vm::force_and_reexecute`), and an
/// instruction that raises an error (`vm::raise`), below whose `signal`
/// the frame stays while the handler runs -- so a frame below the top is
/// asked before the instruction it stopped at, and the registers at and
/// above a send's slot end are its callee's window meanwhile. It resumes
/// after a send once the send's destination is written
/// (`vm::resume_caller`), runs the instruction again once the future is
/// resolved (`vm::reexecute`), and never runs again after a raise, since
/// an `Error` is not resumable; a restarted target starts
/// at 0 (`interpreter::unwind`'s `arrive`). The frame on top stores the
/// instruction it runs next when it leaves for a safepoint (`vm::run_stretch`'s
/// write-back). Either way the answer is what the frame does not read
/// before it writes it.
///
/// It is asked only of a body `check` accepted, at program counters within
/// it: the pre-pass drops what it answers, so an answer past the truth
/// would drop a live register, and `RegisterSets` checks a body before it
/// asks. Of any other body, and at a program counter past the body, which
/// a debug build refuses, it answers every scratch register, what the
/// decoder may assume.
///
/// `lifetimes` are the body's inlined lifetimes where the answers are to hold
/// besides, precisely as control flows, the registers of each inlined block
/// the frame stands outside of or whose evaluation has not written them yet,
/// and none where the stretches alone are to say it
/// (`with_ended_temporaries`).
///
/// Beside the answers, whether the pass accepted the body.
///
/// `None` where the answers come to more than `most_ranges` ranges, which
/// the pass counts as it reads them off, so that none past them is ever
/// held. The body's sets cannot be cut short instead: a tainted register
/// left out of one is a stale handle traced.
pub(crate) fn tainted_at(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    program_counters: &[u32],
    lifetimes: &[InlinedLifetime],
    most_ranges: u64,
) -> Option<Tainted> {
    debug_assert!(
        program_counters
            .iter()
            .all(|program_counter| (*program_counter as usize) < instructions.len()),
        "internal: a program counter past a body of {} instructions",
        instructions.len()
    );
    let scratch = local_count.min(register_count)..register_count;
    let every: Vec<Range<u16>> = if scratch.is_empty() {
        Vec::new()
    } else {
        vec![scratch]
    };
    match analyze_within(
        instructions,
        local_count,
        register_count,
        program_counters,
        lifetimes,
        most_ranges,
    ) {
        Ok(analysis) => {
            let mut answers = analysis.answers?;
            for (answer, program_counter) in answers.iter_mut().zip(program_counters) {
                if *program_counter as usize >= instructions.len() {
                    answer.clone_from(&every);
                }
            }
            Some((answers, true))
        }
        Err(_) => Some((vec![every; program_counters.len()], false)),
    }
}

/// `tainted`, the sorted disjoint ranges `tainted_at` answers before
/// `program_counter`, with the registers of every inlined block whose
/// temporaries live in no stretch of `lifetimes` there added: a frame
/// standing there reads none of them before its block's next evaluation
/// writes them afresh, so they are as dead as a callee's leftovers, and
/// whatever an ended evaluation left in them is dropped with those
/// (`InlinedLifetime`; `r[vm.compiler.inlined-temporaries-fresh]`). The
/// answer is sorted and disjoint again, adjacent ranges joined.
/// `lifetimes` is in canonical order, so that one block's stretches stand
/// together.
pub(crate) fn with_ended_temporaries(
    mut tainted: Vec<Range<u16>>,
    lifetimes: &[InlinedLifetime],
    program_counter: u32,
) -> Vec<Range<u16>> {
    let mut added = false;
    for block in lifetimes.chunk_by(|first, second| first.registers == second.registers) {
        let live = block
            .iter()
            .any(|lifetime| lifetime.instructions.contains(&program_counter));
        if !live && !block[0].registers.is_empty() {
            tainted.push(block[0].registers.clone());
            added = true;
        }
    }
    if !added {
        return tainted;
    }
    joined(tainted)
}

/// `tainted`, what `Asked::Tainted` answers at `instruction` of a body of
/// `register_count` registers, `local_count` of them locals, once its callee
/// has the arguments; `None` for an instruction whose callee lies on none of
/// them, a mirror send whose row lays nothing there among them. Any
/// other callee's header and registers lie on what the instruction taints
/// (`taint_start`), so that what an earlier one left there is gone: whoever
/// writes a frame from the registers the answer leaves out would write over
/// the callee's header (`r[vm.machine.optimized-frame-is-interpreters]`). A
/// send's argument slots stay in the frame's use, since the body may read
/// one again once the callee, which never writes them, has returned.
pub(crate) fn tainted_in_send(
    tainted: &[Range<u16>],
    instruction: &Instruction,
    local_count: u16,
    register_count: u16,
) -> Option<Vec<Range<u16>>> {
    let callee = taint_start(instruction, local_count, register_count)?;
    let mut ranges = tainted.to_vec();
    ranges.push(callee..register_count);
    Some(joined(ranges))
}

/// `ranges` sorted and disjoint, overlapping and adjacent ones joined, with
/// no room left for more: an answer is kept, and a crafted body's hold
/// little of what they are joined from.
fn joined(ranges: Vec<Range<u16>>) -> Vec<Range<u16>> {
    let SortedRanges(mut joined) = SortedRanges::from_ranges(ranges);
    joined.shrink_to_fit();
    joined
}

/// Leaves in `into` the registers of `first` and of `second`, each sorted and
/// disjoint, sorted and disjoint again, overlapping and adjacent ranges
/// joined: `joined` of both, without the sort, since an answer is made for
/// every instruction of a body.
fn join_into(
    into: &mut Vec<Range<u16>>,
    first: &[Range<u16>],
    second: impl Iterator<Item = Range<u16>>,
) {
    into.clear();
    let mut first = first.iter().cloned().peekable();
    let mut second = second.peekable();
    loop {
        let range = match (first.peek(), second.peek()) {
            (Some(one), Some(other)) if other.start < one.start => second.next(),
            (Some(_), _) => first.next(),
            (None, _) => second.next(),
        };
        let Some(range) = range else {
            return;
        };
        match into.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => into.push(range),
        }
    }
}

/// Registers as ranges, ascending and apart, which is what finds one of them
/// by a binary search: a compile asks after every register at every point,
/// and a crafted body has thousands of ranges at each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SortedRanges(Vec<Range<u16>>);

impl SortedRanges {
    /// No register.
    pub(crate) const fn none() -> SortedRanges {
        SortedRanges(Vec::new())
    }

    /// The registers of `ranges`, which may lie in any order and overlap.
    pub(crate) fn from_ranges(mut ranges: Vec<Range<u16>>) -> SortedRanges {
        ranges.retain(|range| !range.is_empty());
        ranges.sort_unstable_by_key(|range| range.start);
        ranges.dedup_by(|next, last| {
            let touches = next.start <= last.end;
            if touches {
                last.end = last.end.max(next.end);
            }
            touches
        });
        SortedRanges(ranges)
    }

    pub(crate) fn contains(&self, register: u16) -> bool {
        holds(&self.0, register)
    }

    /// The registers both hold, in one walk over the two.
    pub(crate) fn within(&self, other: &SortedRanges) -> SortedRanges {
        let (mut own, mut others) = (self.0.iter().peekable(), other.0.iter().peekable());
        let mut both = Vec::new();
        while let (Some(first), Some(second)) = (own.peek(), others.peek()) {
            let shared = first.start.max(second.start)..first.end.min(second.end);
            if !shared.is_empty() {
                both.push(shared);
            }
            if first.end <= second.end {
                own.next();
            } else {
                others.next();
            }
        }
        SortedRanges(both)
    }

    /// The registers of `within` in none of the ranges, ascending.
    pub(crate) fn outside(&self, within: Range<u16>) -> impl Iterator<Item = u16> + '_ {
        let first = self.0.partition_point(|range| range.end <= within.start);
        let ranges = self.0[first..].iter().cloned();
        let ends = std::iter::once(u16::MAX..u16::MAX);
        let mut next = within.start;
        ranges
            .chain(ends)
            .map_while(move |range| {
                let gap = next..range.start.min(within.end);
                let more = next < within.end;
                next = next.max(range.end);
                more.then_some(gap)
            })
            .flatten()
    }
}

impl std::ops::Deref for SortedRanges {
    type Target = [Range<u16>];

    fn deref(&self) -> &[Range<u16>] {
        &self.0
    }
}

/// Whether one of `ranges`, ascending and disjoint, holds `register`.
pub(crate) fn holds(ranges: &[Range<u16>], register: u16) -> bool {
    let position = ranges.partition_point(|range| {
        #[cfg(test)]
        tests::COMPARED.set(tests::COMPARED.get() + 1);
        range.end <= register
    });
    ranges
        .get(position)
        .is_some_and(|range| range.start <= register)
}

/// Which of a frame's registers one asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Asked {
    /// Those no instruction reads before it writes them because a callee, a
    /// popped frame or an ended evaluation left something there, or because
    /// the evaluation of an inlined block has not written them yet, and no
    /// more: every variable is kept to its method's end, for a debugger
    /// (`Heap::keeps_every_variable`).
    Tainted,
    /// Those the frame needs no more as it runs the instruction, or runs it
    /// again: the frame on top, and one below a future's `resolve`.
    Before { retaining: bool },
    /// Those the frame needs no more once the instruction's callee has the
    /// arguments and will deliver: what is needed before the next
    /// instruction, without the destination, which the callee's answer
    /// overwrites. Never less than `Before` answers.
    InSend { retaining: bool },
    /// Those nothing reaches once the frame returned: all but what its
    /// blocks name by reference. The same at every program counter.
    Returned,
}

/// Whether an answer adds the registers of the inlined blocks whose
/// evaluation has ended at its program counter (`with_ended_temporaries`),
/// though the body names them: a stretch ends where its evaluation's value
/// was read, not where control flow stops reading the registers, so that
/// only without them is a register dead before an instruction dead after
/// it too, unless the instruction writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    Added,
    LeftOut,
}

/// What has been asked of one body's registers, each set under the program
/// counter and the question it was asked with, filled the first time and
/// kept for every collection after: a frame's cost is then a lookup and the
/// writes of its dead registers. Only the sets are kept, never a pass's bitsets.
///
/// What it can reach, per body: one entry per program counter and question
/// a frame was met with, each 40 bytes and 4 per range of its sets, at most
/// five questions an instruction (`Asked`). The ranges are bounded over all
/// the bodies of a heap (`KeptSets`), which alone fills them. The entries
/// live as long as the body, which a full collection gives back once nothing
/// names it (`heap/tables.rs`).
#[derive(Default)]
pub(crate) struct RegisterSets {
    /// Whether `check` accepted the body, asked at the first fill: the
    /// shipped code is decoded from the embedded artifact unverified, and
    /// a set of a body `check` refuses would drop live registers.
    checked: Cell<bool>,
    /// Whether the body is past what the backward pass may cost, so that
    /// no later fill weighs it again.
    past_the_bound: Cell<bool>,
    /// Whether the sets share the room of `KeptSets` rather than stay for
    /// good.
    shares: Cell<bool>,
    /// Each question asked, ascending, and its answer.
    sets: RefCell<Vec<RegisterSet>>,
    /// What the blocks the body makes name of its frame, once a marking
    /// asked (`KeptSets::names_of`): no question about the body changes it.
    names: RefCell<Option<Rc<NamesOfBlocks>>>,
}

/// One question and its answer.
pub(crate) struct RegisterSet {
    asked: (u32, Asked),
    /// `Answer::dead`.
    pub(crate) dead: Box<[Range<u16>]>,
    /// `Answer::shared`.
    pub(crate) shared: Box<[Range<u16>]>,
}

/// What `RegisterSets` says an entry costs.
const _: () = assert!(size_of::<RegisterSet>() == 40);

impl RegisterSets {
    /// How many sets are kept.
    fn len(&self) -> usize {
        self.sets.borrow().len()
    }

    /// Forgets every set kept.
    fn clear(&self) {
        *self.sets.borrow_mut() = Vec::new();
    }

    /// What `asked` answers at `program_counter`, if a fill has kept it.
    pub(crate) fn kept(&self, program_counter: u32, asked: Asked) -> Option<Ref<'_, RegisterSet>> {
        let asked = (program_counter, asked);
        Ref::filter_map(self.sets.borrow(), |sets| {
            sets.binary_search_by_key(&asked, |set| set.asked)
                .ok()
                .map(|position| &sets[position])
        })
        .ok()
    }

    /// How many ranges the sets kept hold.
    fn ranges(&self) -> u64 {
        self.sets
            .borrow()
            .iter()
            .map(|set| (set.dead.len() + set.shared.len()) as u64)
            .sum()
    }

    /// Keeps the answers to `asks`, which are ascending, from one pass over
    /// the body each way, checking the body first if no fill has: what the
    /// collector's pre-pass asks for every frame of the body its walk met
    /// and found no set for, so that a collection decodes and analyses a
    /// body once however many frames run it. A set kept already stays as it
    /// is. `KeptSets` has made room for the answers, and a pass holds no more
    /// than that room again: what the forward pass says, what the backward
    /// pass says and the answers joined from both are there at once, so a
    /// fill takes up to three times the room.
    #[cold]
    #[inline(never)]
    fn fill_all(&self, code: &CompiledCode, asks: &[(u32, Asked)]) {
        if asks.is_empty() {
            return;
        }
        #[cfg(test)]
        tests::FILLS.set(tests::FILLS.get() + 1);
        let instructions = code.instructions();
        if !self.checked.get() {
            if let Err(refusal) = check(
                &instructions,
                code.local_count,
                code.register_count,
                &code.inlined_lifetimes,
            ) {
                panic!(
                    "internal: the leftover analysis refuses a running body ({refusal:?}), \
                     which every compiled, decoded and shipped body passes"
                );
            }
            self.checked.set(true);
        }
        let Some((answers, _)) = answer_all(
            code,
            &instructions,
            asks,
            Ended::Added,
            &self.past_the_bound,
            MostRanges::ANY,
        ) else {
            unreachable!("internal: no limit was given")
        };
        let mut sets = self.sets.borrow_mut();
        for (asked, answer) in asks.iter().zip(answers) {
            if let Err(position) = sets.binary_search_by_key(asked, |set| set.asked) {
                sets.insert(
                    position,
                    RegisterSet {
                        asked: *asked,
                        dead: answer.dead.into_boxed_slice(),
                        shared: answer.shared.into_boxed_slice(),
                    },
                );
            }
        }
    }

    /// The answers to `asks`, ascending, about `code`, whose instructions
    /// are `instructions`, but for the ended temporaries
    /// (`Ended::LeftOut`), keeping none of them here: what a snapshot asks at
    /// every instruction, whose own form of them the body keeps apart
    /// (`KeptSets::keep_dead_sets`). `None` for a body whose tainted
    /// registers alone come to more than `ANSWER_LIMIT` ranges there, or
    /// whose answers hold more than `left`, what the compile may still take:
    /// no program's bodies come near either together.
    pub(crate) fn answer(
        &self,
        code: &CompiledCode,
        instructions: &[Instruction],
        asks: &[(u32, Asked)],
        left: u64,
    ) -> Option<Vec<Vec<Range<u16>>>> {
        let tainted = ANSWER_LIMIT;
        #[cfg(test)]
        let tainted = tests::MOST_ANSWERED.get().unwrap_or(tainted);
        let most = MostRanges {
            tainted,
            held: left,
        };
        answer_all(
            code,
            instructions,
            asks,
            Ended::LeftOut,
            &self.past_the_bound,
            most,
        )
        .map(|(answers, _)| answers.into_iter().map(|answer| answer.dead).collect())
    }
}

/// What the bodies of one heap keep of answers for the collector
/// (`RegisterSets`), bounded over all of them however many bodies a crafted
/// image has a trace meet:
///
/// - A body whose every question has room in `ANSWER_LIMIT`, which every
///   compiled one has, keeps its answers for good, as long as such bodies
///   hold no more than `ANSWER_LIMIT` together. No program comes near that:
///   every body there is, asked at every instruction as a snapshot asks,
///   holds less than half of it, and all of them find room for what they
///   keep for the compiles (`every_body_there_is_fits_one_compile`).
/// - Every other body shares one `ANSWER_LIMIT` with its like. Where an
///   answer finds no room, all of theirs go, so that asking again costs a
///   pass, never memory; a walk of the stack fills as many of the questions
///   it comes to next as there is room for at once
///   (`heap::fill_missing_sets`), and so passes all of them before it fills
///   again.
///
/// What a body keeps for the optimizing compiles that look at it is held for
/// good beside the first ones' answers and counted with them
/// (`keep_dead_sets`), so that a heap's bodies keep two `ANSWER_LIMIT`s and
/// no more, whoever asked.
///
/// All are counted as they are filled, and not given back when a body goes:
/// that only makes a body share room, or the sharing ones lose their answers,
/// or a compile find a body's afresh, sooner than it must, and costs a pass.
#[derive(Default)]
pub(crate) struct KeptSets {
    /// How many ranges are held for good, for the collector and for the
    /// optimizing compiles.
    for_good: Cell<u64>,
    /// How much of the shared room is taken.
    taken: Cell<u64>,
    /// The bodies that share it and took any, by their addresses.
    sharing: RefCell<IdentityMap<usize, Weak<CompiledCode>>>,
}

/// One body's questions, ascending.
pub(crate) type BodyAsks<'code> = (&'code Rc<CompiledCode>, Vec<(u32, Asked)>);

impl KeptSets {
    /// Counts as much as may be held for good as held, as the bodies of a
    /// crafted image come to.
    #[cfg(test)]
    pub(crate) fn exhaust_what_is_held_for_good(&self) {
        self.hold_for_good(ANSWER_LIMIT);
    }

    /// Counts `ranges` as held for good.
    #[cfg(test)]
    pub(crate) fn hold_for_good(&self, ranges: u64) {
        self.for_good.set(ranges);
    }

    /// How many ranges are held for good.
    #[cfg(test)]
    pub(crate) fn held_for_good(&self) -> u64 {
        self.for_good.get()
    }

    /// How much room the bodies that share it have.
    pub(crate) fn shared_room() -> u64 {
        #[cfg(test)]
        if let Some(most) = tests::MOST_SETS_KEPT.get() {
            return most as u64;
        }
        ANSWER_LIMIT
    }

    /// How much of the room one answer of `code` takes, however its
    /// registers lie: the ranges of its two lists are disjoint, and so no
    /// more than the registers.
    pub(crate) fn room_of_a_set(code: &CompiledCode) -> u64 {
        #[cfg(test)]
        if tests::MOST_SETS_KEPT.get().is_some() {
            return 1;
        }
        u64::from(code.register_count) + 1
    }

    fn room_of(code: &CompiledCode, sets: usize) -> u64 {
        (sets as u64).saturating_mul(KeptSets::room_of_a_set(code))
    }

    /// Whether `code` shares room rather than keep its answers for good.
    pub(crate) fn shares_room(code: &CompiledCode) -> bool {
        code.register_sets.shares.get()
            || KeptSets::room_of(
                code,
                code.instruction_count()
                    .saturating_mul(QUESTIONS_AN_INSTRUCTION),
            ) > KeptSets::shared_room()
    }

    /// The registers of `code` that `asked` says nothing needs at
    /// `program_counter`, kept from the first time on.
    pub(crate) fn registers_at<'code>(
        &self,
        code: &'code Rc<CompiledCode>,
        program_counter: u32,
        asked: Asked,
    ) -> Ref<'code, [Range<u16>]> {
        Ref::map(self.set_at(code, program_counter, asked), |set| &*set.dead)
    }

    /// What `asked` answers of `code` at `program_counter`, kept from the
    /// first time on.
    pub(crate) fn set_at<'code>(
        &self,
        code: &'code Rc<CompiledCode>,
        program_counter: u32,
        asked: Asked,
    ) -> Ref<'code, RegisterSet> {
        if let Some(kept) = code.kept_registers_at(program_counter, asked) {
            return kept;
        }
        let asks = vec![(program_counter, asked)];
        if !self.keep_for_good(code, &asks) {
            self.keep_sharing(&[(code, asks)]);
        }
        let Some(kept) = code.kept_registers_at(program_counter, asked) else {
            unreachable!("internal: a fill keeps what it was asked")
        };
        kept
    }

    /// Keeps the answers to `asks` for good; false, and nothing kept, for a
    /// body that shares room, as `code` does from here on if what is held
    /// for good leaves too little for the answers.
    pub(crate) fn keep_for_good(&self, code: &Rc<CompiledCode>, asks: &[(u32, Asked)]) -> bool {
        if KeptSets::shares_room(code) {
            return false;
        }
        let for_good = self.for_good.get();
        if for_good.saturating_add(KeptSets::room_of(code, asks.len())) > ANSWER_LIMIT {
            // What it holds stays counted: it only makes others share sooner.
            code.register_sets.shares.set(true);
            self.lists(code);
            return false;
        }
        let before = code.register_sets.ranges();
        code.register_sets.fill_all(code, asks);
        let more = code.register_sets.ranges() - before;
        self.for_good.set(for_good + more);
        true
    }

    /// Keeps the answers to `asks`, each of a body of its own that shares
    /// room and together no more than there is room for: beside those kept
    /// where they fit, in their place otherwise.
    pub(crate) fn keep_sharing(&self, asks: &[BodyAsks<'_>]) {
        let more: u64 = asks
            .iter()
            .map(|(code, asks)| KeptSets::room_of(code, asks.len()))
            .sum();
        debug_assert!(
            more <= KeptSets::shared_room(),
            "internal: a fill asks no more than there is room for"
        );
        if self.taken.get().saturating_add(more) > KeptSets::shared_room() {
            let sharing = std::mem::take(&mut *self.sharing.borrow_mut());
            for body in sharing.into_values().filter_map(|body| body.upgrade()) {
                body.register_sets.clear();
            }
            self.taken.set(0);
        }
        for (code, asks) in asks {
            let before = code.register_sets.len();
            code.register_sets.fill_all(code, asks);
            let more = KeptSets::room_of(code, code.register_sets.len() - before);
            self.taken.set(self.taken.get() + more);
            self.lists(code);
        }
    }

    /// What the blocks `code` makes name of its frame by reference: kept by
    /// the body where what is held for good leaves room for it, found afresh
    /// by each marking otherwise, once (`heap::shared_registers`).
    pub(crate) fn names_of(&self, code: &Rc<CompiledCode>) -> Rc<NamesOfBlocks> {
        if let Some(names) = &*code.register_sets.names.borrow() {
            return Rc::clone(names);
        }
        #[cfg(test)]
        tests::NAMES_FOUND.set(tests::NAMES_FOUND.get() + 1);
        let names = Rc::new(names_of_blocks(code));
        let held = self.for_good.get().saturating_add(names.room());
        if held <= ANSWER_LIMIT {
            self.for_good.set(held);
            *code.register_sets.names.borrow_mut() = Some(Rc::clone(&names));
        }
        names
    }

    /// Has `code` keep `sets`, found under `keeps_every_variable`, for the
    /// next optimizing compile that looks at it, in place of those it kept,
    /// where what is held for good leaves room for them. A body that finds
    /// none keeps none, and each compile finds them afresh, which costs a
    /// pass and changes no answer.
    pub(crate) fn keep_dead_sets(
        &self,
        code: &CompiledCode,
        keeps_every_variable: bool,
        sets: &Arc<DeadSets>,
    ) {
        self.forget_dead_sets(code);
        let held = self.for_good.get().saturating_add(sets.room());
        if held <= ANSWER_LIMIT {
            self.for_good.set(held);
            code.jit.keep_dead_sets(keeps_every_variable, sets);
        }
    }

    /// Forgets the dead sets `code` keeps, and gives their room back.
    fn forget_dead_sets(&self, code: &CompiledCode) {
        if let Some(sets) = code.jit.forget_dead_sets() {
            let left = self.for_good.get().saturating_sub(sets.room());
            self.for_good.set(left);
        }
    }

    /// Lists `code` among the bodies that share room. Those gone meanwhile
    /// are dropped before the list grows, since each keeps its memory while
    /// it is listed.
    fn lists(&self, code: &Rc<CompiledCode>) {
        let mut sharing = self.sharing.borrow_mut();
        if sharing.len() == sharing.capacity() {
            sharing.retain(|_, body| body.strong_count() > 0);
        }
        sharing.insert(Rc::as_ptr(code).addr(), Rc::downgrade(code));
    }

    /// Forgets the answers `code` keeps: a debugger was attached, or the run
    /// it was attached in is over, and other questions are asked from now
    /// on.
    pub(crate) fn forget(&self, code: &CompiledCode) {
        if !KeptSets::shares_room(code) {
            let held = code.register_sets.ranges();
            self.for_good.set(self.for_good.get().saturating_sub(held));
        }
        code.register_sets.clear();
        self.forget_dead_sets(code);
    }
}

/// A copy of a body is asked afresh.
impl Clone for RegisterSets {
    fn clone(&self) -> RegisterSets {
        RegisterSets::default()
    }
}

impl std::fmt::Debug for RegisterSets {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RegisterSets")
    }
}

/// One question's registers, each list ascending and disjoint, and none in
/// both.
#[derive(Clone, Default)]
pub(crate) struct Answer {
    /// Those nothing needs.
    pub(crate) dead: Vec<Range<u16>>,
    /// Of a frame that made a block naming its registers by reference
    /// (`retaining`), those it needs no more itself, a block of its body
    /// names, and no leftover lies in: they live as long as a block that names
    /// them (`heap/shared_registers.rs`). None for any other question.
    pub(crate) shared: Vec<Range<u16>>,
}

/// What `answer_all` answers: each question's registers, and what the
/// backward pass spent, `None` where it did not run.
type Answers = (Vec<Answer>, Option<Spent>);

/// How many ranges a call of `answer_all` may read off the forward pass and
/// how many its answers may hold.
#[derive(Clone, Copy)]
pub(crate) struct MostRanges {
    pub(crate) tainted: u64,
    pub(crate) held: u64,
}

impl MostRanges {
    /// For a caller that bounds how much it asks instead.
    pub(crate) const ANY: MostRanges = MostRanges {
        tainted: u64::MAX,
        held: u64::MAX,
    };
}

/// The registers of `code`, whose instructions are `instructions`, that
/// hold nothing its body still needs, for each of `asks`, which are
/// ascending, as sorted disjoint ranges, from one pass each way.
///
/// A register is *dead* where no path reads it before writing it, where it
/// is tainted (`tainted_at`), or where it is an inlined block's and the
/// frame stands in none of the block's stretches
/// (`with_ended_temporaries`).
///
/// `retaining` (`Asked`) is the form for an activation whose
/// `retains_registers` flag is set: it made a block that names registers of
/// its frame by reference, and the block may read them at any later time,
/// so no register such a block of the body names is dead for good. Those the
/// frame itself needs no more are told apart (`Answer::shared`), since they
/// live no longer than such a block does.
///
/// Kept in both forms, stated here once, because something other than the
/// body's instructions reads them:
///
/// - every register of a body with an `unwind_marker` that the unwinder and
///   the handler search read: its arguments, `handlerActive`, `complete`;
/// - the arguments of a factory body until its `InitializeInstance`, which
///   hands them to the initializer without naming them;
/// - argument 0 of the kernel's `Object>>doesNotUnderstand:`, the message
///   an overrun of the depth limit's reserve reports;
/// - what a block names by reference, until the `MakeClosure` that makes
///   it: only from there on is the frame's flag set and the other form
///   asked.
///
/// The header's numbers, which no instruction names, are never dead.
///
/// Past the backward pass's bound (`past_the_bound`), for a body `check`
/// refuses and at an instruction no path reaches, nothing is dead but what
/// the forward pass says: a variable then lives to its method's end.
/// Whether a body is past it is decided by the body alone, never by what is
/// asked, so that every reader of one body follows one rule.
///
/// `None` where what the forward pass says comes to more ranges than
/// `most.tainted` (`tainted_at`), or the answers to more than `most.held`.
pub(crate) fn answer_all(
    code: &CompiledCode,
    instructions: &[Instruction],
    asks: &[(u32, Asked)],
    ended: Ended,
    past_the_bound: &Cell<bool>,
    most: MostRanges,
) -> Option<Answers> {
    debug_assert!(asks.windows(2).all(|pair| pair[0] <= pair[1]));
    let mut program_counters: Vec<u32> = asks
        .iter()
        .filter(|(_, asked)| *asked != Asked::Returned)
        .map(|(program_counter, _)| *program_counter)
        .collect();
    program_counters.dedup();
    let wants_needs = asks.iter().any(|(_, asked)| *asked != Asked::Tainted);
    // What nothing needs covers a block's temporary its evaluation has not
    // written yet. Where every variable is kept, the forward pass alone can
    // say that it holds none of the evaluation's values.
    let followed: &[InlinedLifetime] = if wants_needs {
        &[]
    } else {
        &code.inlined_lifetimes
    };
    let (forward, accepted) = tainted_at(
        instructions,
        code.local_count,
        code.register_count,
        &program_counters,
        followed,
        most.tainted,
    )?;
    let needs = if !wants_needs || past_the_bound.get() {
        None
    } else {
        let needs = needs(code, instructions, asks, accepted);
        past_the_bound.set(needs.is_none());
        needs
    };
    let (unneeded, spent) = match needs {
        Some(needs) => (needs.unneeded, Some(needs.spent)),
        None => (vec![None; asks.len()], None),
    };
    // Asking which evaluations have ended goes over every stretch.
    let lifetimes: &[InlinedLifetime] = if ended == Ended::LeftOut
        || code.inlined_lifetimes.len() as u64 * instructions.len() as u64 > ENDED_LIMIT
    {
        &[]
    } else {
        &code.inlined_lifetimes
    };
    let first_named = first_named(code);
    let mut held: u64 = 0;
    // Each answer is joined here and copied out at its size.
    let mut answer: Vec<Range<u16>> = Vec::new();
    let answers = asks
        .iter()
        .zip(unneeded)
        .map(|((program_counter, asked), unneeded)| {
            let Answer { dead, shared } = unneeded.unwrap_or_default();
            // A kept register among them too: one that holds a leftover
            // holds nothing it could be kept for. An argument never holds
            // one, but a crafted body may count one as scratch.
            let left: Cow<'_, [Range<u16>]> = if *asked == Asked::Returned {
                let scratch = std::iter::once(code.local_count..code.register_count);
                let inlined = code
                    .inlined_lifetimes
                    .iter()
                    .map(|lifetime| lifetime.registers.clone());
                Cow::Owned(joined(scratch.chain(inlined).collect()))
            } else {
                let tainted = program_counters
                    .binary_search(program_counter)
                    .map_or(&[][..], |position| &forward[position]);
                if lifetimes.is_empty() {
                    Cow::Borrowed(tainted)
                } else {
                    let tainted = tainted.to_vec();
                    Cow::Owned(with_ended_temporaries(tainted, lifetimes, *program_counter))
                }
            };
            let left = left
                .iter()
                .map(|range| range.start.max(first_named)..range.end.min(code.register_count))
                .filter(|range| range.start < range.end);
            let shared = ranges_beside(&shared, left.clone());
            join_into(&mut answer, &dead, left);
            held += (answer.len() + shared.len()) as u64;
            (held <= most.held).then(|| Answer {
                dead: answer.clone(),
                shared,
            })
        })
        .collect::<Option<_>>()?;
    Some((answers, spent))
}

/// The most ranges of registers answers may come to, 32 MiB of them, in
/// five places, each of which counts its own:
///
/// - the answers to one question of every instruction, for the body's
///   variables to die at their last read: each has at most one range more
///   than the body reads registers (`answers_past_the_limit`);
/// - what the forward pass says at every instruction, for the body to be
///   optimized or inlined (`RegisterSets::answer`);
/// - what one optimizing compile holds, the snapshots of every body,
///   question and form and the graph's copies (`snapshot::RangesLeft`);
/// - the sets a heap's bodies keep for good, for the collector and for the
///   optimizing compiles, together, and
/// - those the other bodies share the room of (`KeptSets`).
///
/// The largest compiled body the tests know, of 619 instructions and 633
/// registers, stays below a twentieth of it in each.
pub(crate) const ANSWER_LIMIT: u64 = 1 << 23;

/// How many questions one instruction can be asked (`Asked`).
const QUESTIONS_AN_INSTRUCTION: usize = 5;

/// The most stretches of inlined blocks times instructions for which an
/// answer looks which evaluations have ended: each answer goes over every
/// stretch. Past it, which no compiled body comes near, an ended
/// evaluation's temporaries are kept like any variable nothing reads.
const ENDED_LIMIT: u64 = 1 << 26;

/// Whether the answers of a body that takes its registers in bitsets of
/// `words` words are past `ANSWER_LIMIT`: what lies between two registers
/// it reads, or two stretches of them its blocks name, is one range at
/// most, however many of its blocks name the same.
fn answers_past_the_limit(
    instructions: &[Instruction],
    named: &NamedByBlocks,
    words: usize,
) -> bool {
    let mut read = vec![0u64; words];
    for register in instructions.iter().flat_map(registers_read) {
        insert(&mut read, register);
    }
    for range in named.all() {
        insert(&mut read, range.start);
    }
    let separators = read
        .iter()
        .map(|word| u64::from(word.count_ones()))
        .sum::<u64>();
    (separators + 1).saturating_mul(instructions.len() as u64) > ANSWER_LIMIT
}

/// What the backward pass found: for each question, the registers nothing
/// needs, `None` where no path leads, and what it spent.
struct Needs {
    unneeded: Vec<Option<Answer>>,
    spent: Spent,
}

/// The most the backward pass may cost per ask -- one fill, whatever number
/// of program counters it asks -- in words and registers touched
/// (`needs_work`): a sixteenth of what the forward pass costs at most,
/// since one ask is one pass and a body can be asked again and again. Every
/// compiled body the tests know stays below a hundredth of it.
const NEEDS_WORK_LIMIT: u64 = 1 << 26;

/// How many questions of an instruction the backward pass answers at most:
/// before it and in its send, each in both forms, the second of which is
/// two sets (`Answer`).
const ANSWERS_AN_INSTRUCTION: u64 = 6;

/// The registers a body may do without where nothing reads them, as one
/// bitset, so that an answer takes one operation over it however many
/// blocks name registers: every register but the header's numbers and
/// those needed at every instruction, as `answer_all` lists them.
fn droppable(code: &CompiledCode, named: &NamedByBlocks, retaining: bool) -> Box<[u64]> {
    let register_count = usize::from(code.register_count);
    let mut droppable = vec![0u64; register_count.div_ceil(64)].into_boxed_slice();
    set_range(
        &mut droppable,
        0,
        usize::from(code.argument_count).min(register_count),
    );
    set_range(
        &mut droppable,
        usize::from(first_named(code)),
        register_count,
    );
    if let Some(marker) = code.unwind_marker {
        let local = match marker {
            UnwindMarker::Handler {
                active_register, ..
            } => active_register,
            UnwindMarker::Ensure {
                complete_register, ..
            }
            | UnwindMarker::IfCurtailed {
                complete_register, ..
            } => complete_register,
        };
        clear_range(&mut droppable, 0, usize::from(code.argument_count));
        remove(&mut droppable, local);
    }
    if code.is_kernel_does_not_understand {
        remove(&mut droppable, 0);
    }
    if retaining {
        for range in named.all() {
            clear_range(
                &mut droppable,
                usize::from(range.start),
                usize::from(range.end),
            );
        }
    }
    droppable
}

/// The backward pass: the registers some path reads before it writes them,
/// for each of `asks`, which are ascending, and so those it can do without
/// there. `None` for a body `check` refuses, whose loops may have more than
/// one entry, and past `NEEDS_WORK_LIMIT` or `ANSWER_LIMIT`, decided before
/// the pass starts and as though every question of every instruction were
/// asked, so that the body alone decides it.
///
/// It walks the body from its end with one current bitset. A write takes
/// its register out on the path that falls through alone: an instruction
/// that jumps wrote nothing. A forward jump's target has been walked by
/// then and its set is kept until the target's first source is.
///
/// A back edge's target has not, so a loop is walked twice: at its last
/// instruction once down to its head, its own back edges and those of the
/// loops inside it carrying nothing, and then for good, each of its back
/// edges carrying the set the first walk found at the head. That set is
/// exact: a path from the head that comes round to a head it passed before
/// can leave the round out, and writes no more by it. Two walks a nest
/// would not do: what an inner loop's back edge carries can come from the
/// outer loop's, so every loop has its own first walk, and an instruction
/// is walked once and once more for each loop around it.
///
/// `accepted` says that the forward pass accepted the body without its
/// inlined lifetimes, which is all there is to check of one without any.
fn needs(
    code: &CompiledCode,
    instructions: &[Instruction],
    asks: &[(u32, Asked)],
    accepted: bool,
) -> Option<Needs> {
    let named = &named_by_blocks(code, instructions);
    if !code.inlined_lifetimes.is_empty() {
        check(
            instructions,
            code.local_count,
            code.register_count,
            &code.inlined_lifetimes,
        )
        .ok()?;
    } else if !accepted {
        return None;
    }
    let regions = loops(instructions, code.local_count, code.register_count).ok()?;
    let mut pass = Pass::new(code.register_count);
    if answers_past_the_limit(instructions, named, pass.words) {
        return None;
    }
    let work = needs_work(instructions, named, &regions, pass.words);
    if work > NEEDS_WORK_LIMIT {
        return None;
    }
    pass.spent.work = work;
    // What a frame can do without where nothing reads it, without blocks
    // that read it by reference and with them, each found once.
    let droppable = [false, true].map(|retaining| droppable(code, named, retaining));
    // And of a frame with one, what its blocks name.
    let mut named_ones = droppable[0].clone();
    for (word, unnamed) in named_ones.iter_mut().zip(&droppable[1]) {
        *word &= !unnamed;
    }
    let mut unneeded_here = droppable[0].clone();
    let count = instructions.len();
    let mut walk = NeedsWalk {
        code,
        instructions,
        named,
        first_sources: first_sources(instructions),
        pass,
        current: Box::default(),
        in_send: None,
        open_loops: Vec::new(),
    };
    walk.current = walk.pass.allocate();
    walk.current.fill(0);
    let mut in_send = asks
        .iter()
        .any(|(_, asked)| matches!(asked, Asked::InSend { .. }))
        .then(|| walk.pass.allocate());
    let mut by_end: Vec<Region> = regions;
    by_end.sort_unstable_by_key(|region| region.end);
    let mut unneeded: Vec<Option<Answer>> = asks
        .iter()
        .map(|(_, asked)| {
            (*asked == Asked::Returned).then(|| Answer {
                dead: ranges(&droppable[1]),
                shared: Vec::new(),
            })
        })
        .collect();
    let mut unanswered = asks.partition_point(|(asked, _)| (*asked as usize) < count);
    for index in (0..count).rev() {
        let here = u32::try_from(index)
            .expect("internal: analyze refuses a body past INSTRUCTION_LIMIT before it is walked");
        // One instruction is the last back edge of one loop.
        if let Some(region) = by_end.pop_if(|region| region.end == here) {
            walk.open_loop(region);
        }
        if unanswered > 0 && asks[unanswered - 1].0 == here {
            walk.in_send = in_send.take();
        }
        let reached = walk.step(here, None);
        while unanswered > 0 && asks[unanswered - 1].0 == here {
            unanswered -= 1;
            let (needed, retaining) = match asks[unanswered].1 {
                Asked::Tainted | Asked::Returned => continue,
                Asked::Before { retaining } => (&walk.current, retaining),
                Asked::InSend { retaining } => {
                    (walk.in_send.as_ref().unwrap_or(&walk.current), retaining)
                }
            };
            if reached {
                let mut without_needed = |among: &[u64]| {
                    // Reading the ranges off goes over the words once more.
                    let operations =
                        without(&mut unneeded_here, among, needed) + unneeded_here.len() as u64;
                    let spent = &mut walk.pass.spent;
                    spent.most_answer_operations = spent.most_answer_operations.max(operations);
                    ranges(&unneeded_here)
                };
                unneeded[unanswered] = Some(Answer {
                    dead: without_needed(&droppable[usize::from(retaining)]),
                    shared: if retaining {
                        without_needed(&named_ones)
                    } else {
                        Vec::new()
                    },
                });
            }
        }
        if let Some(bits) = walk.in_send.take() {
            in_send = Some(bits);
        }
        if let Some((_, exact)) = walk.open_loops.pop_if(|(head, _)| *head == here) {
            debug_assert!(
                !reached || exact == walk.current,
                "internal: a loop's first walk found {:?} needed at its head {here}, its second {:?}",
                ranges(&exact),
                ranges(&walk.current)
            );
            walk.pass.free.push(exact);
        }
    }
    Some(Needs {
        unneeded,
        spent: walk.pass.spent,
    })
}

/// `ranges`, sorted and disjoint, without the registers of `kept`,
/// ascending.
pub(crate) fn ranges_without(ranges: &[Range<u16>], kept: &[u16]) -> Vec<Range<u16>> {
    let mut left = Vec::with_capacity(ranges.len());
    for range in ranges {
        let mut start = range.start;
        // The kept registers inside the range alone: a crafted body has
        // thousands of both.
        let from = kept.partition_point(|register| *register < range.start);
        for register in kept[from..]
            .iter()
            .copied()
            .take_while(|register| *register < range.end)
        {
            #[cfg(test)]
            tests::COMPARED.set(tests::COMPARED.get() + 1);
            if start < register {
                left.push(start..register);
            }
            start = register + 1;
        }
        if start < range.end {
            left.push(start..range.end);
        }
    }
    left
}

/// The registers of `ranges` in none of `others`, both ascending and
/// disjoint.
pub(crate) fn ranges_beside(
    ranges: &[Range<u16>],
    others: impl IntoIterator<Item = Range<u16>>,
) -> Vec<Range<u16>> {
    let mut left = Vec::with_capacity(ranges.len());
    let mut others = others.into_iter().peekable();
    for range in ranges {
        let mut start = range.start;
        while let Some(other) = others.peek()
            && other.start < range.end
        {
            if start < other.start {
                left.push(start..other.start);
            }
            start = start.max(other.end);
            // One that reaches past the range may meet the next.
            if other.end > range.end {
                break;
            }
            others.next();
        }
        if start < range.end {
            left.push(start..range.end);
        }
    }
    left
}

/// The first register past the header's numbers.
fn first_named(code: &CompiledCode) -> u16 {
    code.argument_count.saturating_add(HEADER_REGISTERS)
}

/// For each `MakeClosure` of a body whose block names registers of the
/// body's frame by reference, itself or through a block it makes: the
/// instruction and those registers, sorted disjoint ranges, which every
/// maker of a block shares.
#[derive(Default)]
struct NamedByBlocks(BTreeMap<u32, Arc<SortedRanges>>);

impl NamedByBlocks {
    /// What the block the instruction at `here` makes names.
    fn made_at(&self, here: u32) -> &[Range<u16>] {
        let named = self.0.get(&here).map_or(&[][..], |named| named);
        #[cfg(test)]
        tests::NAMES_WALKED.set(tests::NAMES_WALKED.get() + named.len() as u64);
        named
    }

    /// What each `MakeClosure`'s block names, one after another.
    fn all(&self) -> impl Iterator<Item = &Range<u16>> {
        self.0.values().flat_map(|named| {
            #[cfg(test)]
            tests::NAMES_WALKED.set(tests::NAMES_WALKED.get() + named.len() as u64);
            named.iter()
        })
    }
}

/// What each block a body makes names of the body's frame by reference,
/// itself or through a block inside it, by the block's address, which the
/// body keeps: what a closure of the block keeps of the frame it was made in
/// (`heap/shared_registers.rs`).
pub(crate) struct NamesOfBlocks {
    named: HashMap<usize, Arc<SortedRanges>>,
    /// What a block is taken to name that the body does not make: every
    /// register, so that none is dropped a closure may read.
    unknown: Arc<SortedRanges>,
}

impl NamesOfBlocks {
    /// What `block` names, sorted disjoint ranges.
    pub(crate) fn named_by(&self, block: &Rc<CompiledCode>) -> &Arc<SortedRanges> {
        self.named
            .get(&Rc::as_ptr(block).addr())
            .unwrap_or(&self.unknown)
    }

    /// How much of `KeptSets`' room they take, in ranges.
    fn room(&self) -> u64 {
        self.named
            .values()
            .map(|named| named.len() as u64 + 1)
            .sum()
    }
}

pub(crate) fn names_of_blocks(code: &CompiledCode) -> NamesOfBlocks {
    let mut names = NamesOfBlocks {
        named: HashMap::new(),
        unknown: kept(std::iter::once(0..code.register_count)),
    };
    let mut blocks = BlockNames::of_frame(code);
    for made in code.body().created_blocks() {
        if made.code.outer_reach > 0 {
            // The block of a fallback closure's body reads no register of its
            // frame, but of the frame it stands in for.
            let named = if code.stands_in() {
                Arc::default()
            } else {
                blocks.made(made.code)
            };
            names.named.insert(Rc::as_ptr(made.code).addr(), named);
        }
    }
    names
}

/// `registers`, ascending, as ranges.
fn ranges_of(registers: &[u16]) -> Vec<Range<u16>> {
    let mut joined: Vec<Range<u16>> = Vec::new();
    for register in registers.iter().copied() {
        match joined.last_mut() {
            Some(last) if last.end == register => last.end = register + 1,
            _ => joined.push(register..register + 1),
        }
    }
    joined
}

/// Finds them. None names a register of a fallback closure's body, whose
/// frame no step outward counts (`CompiledCode::stands_in`).
fn named_by_blocks(code: &CompiledCode, instructions: &[Instruction]) -> NamedByBlocks {
    let mut found = NamedByBlocks::default();
    if code.stands_in() {
        return found;
    }
    let mut blocks = BlockNames::of_frame(code);
    for (index, instruction) in (0u32..).zip(instructions) {
        let Instruction::MakeClosure { code: block, .. } = instruction else {
            continue;
        };
        if block.outer_reach == 0 {
            continue;
        }
        let named = blocks.made(block);
        if !named.is_empty() {
            found.0.insert(index, named);
        }
    }
    found
}

/// The registers of a frame running `code` that any block it makes names by
/// reference, itself or through a block inside it: in code that goes on past
/// the block's creation, memory the block may read and write at any
/// activation. The ranges of every `MakeClosure` are counted at their two
/// ends, so that finding them costs what `named_by_blocks` does and one walk
/// over the registers, however many blocks name one.
#[cfg(ns_jit)]
pub(crate) fn named_by_any_block(code: &CompiledCode) -> SortedRanges {
    let named = named_by_blocks(code, &code.instructions());
    let end = named.all().map(|range| range.end).max().unwrap_or(0);
    let mut opened_or_closed = vec![0_i64; usize::from(end) + 1];
    for range in named.all() {
        opened_or_closed[usize::from(range.start)] += 1;
        opened_or_closed[usize::from(range.end)] -= 1;
    }
    let mut ranges = Vec::new();
    let (mut open, mut start) = (0_i64, None);
    for register in 0..=end {
        open += opened_or_closed[usize::from(register)];
        match start {
            None if open > 0 => start = Some(register),
            Some(first) if open == 0 => {
                ranges.push(first..register);
                start = None;
            }
            _ => {}
        }
    }
    SortedRanges::from_ranges(ranges)
}

/// `ranges`, written out once for all that share them.
fn kept(ranges: impl IntoIterator<Item = Range<u16>>) -> Arc<SortedRanges> {
    let ranges = ranges.into_iter().filter(|range| !range.is_empty());
    let ranges = Arc::new(SortedRanges(ranges.collect()));
    #[cfg(test)]
    tests::NAMES_KEPT.set(tests::NAMES_KEPT.get() + ranges.len());
    ranges
}

/// The most registers `BlockNames` joins from the blocks inside a block
/// into its own, in all: four times what 128 levels of conditionals, as
/// deep as the parser lets them nest, join when each level names a
/// variable of its own.
const JOINED_LIMIT: usize = 4 * INSTRUCTION_LIMIT as usize;

/// The most ranges the `MakeClosure`s of the analysed body hand to the walks
/// over them, each counted with all its block names, however many share the
/// block. No body loses an exact answer to it: the ranges of one block start
/// at different registers, so their sum is at most the registers any block's
/// range starts at times the body's instructions, and past `ANSWER_LIMIT`
/// of those `answers_past_the_limit` refuses the body whatever is counted
/// here. That check goes over them too, which this bounds.
const MADE_LIMIT: u64 = ANSWER_LIMIT;

/// A block, by its address, and how many frames in from the analysed
/// body's it runs, no fallback closure's counted.
type BlockAtLevel = (usize, u32);

/// What the blocks a body makes name of its frame by reference, each block
/// read once a level, however many of the blocks around it make it: what
/// one names, the blocks inside it included, is kept and joined into every
/// maker's. Within `INSTRUCTION_LIMIT` instructions read, `JOINED_LIMIT`
/// registers joined and `MADE_LIMIT` ranges named by the analysed body's
/// makers: a block past them is taken to name every argument and named local.
struct BlockNames<'code> {
    frame: &'code CompiledCode,
    /// The registers each block read names, ascending.
    found: HashMap<BlockAtLevel, Rc<[u16]>>,
    /// What each block the analysed body makes names, as ranges, by the
    /// block's address.
    made: HashMap<usize, Arc<SortedRanges>>,
    /// Every argument and named local, for a block past a limit.
    every_named: Arc<SortedRanges>,
    instructions_left: usize,
    registers_left: usize,
    made_left: u64,
}

/// A block being read: what it names so far, and the blocks inside it
/// still to be joined.
struct OpenBlock {
    key: BlockAtLevel,
    registers: Vec<u16>,
    inside: Vec<(Rc<CompiledCode>, u32)>,
}

impl<'code> BlockNames<'code> {
    fn of_frame(code: &'code CompiledCode) -> BlockNames<'code> {
        BlockNames {
            frame: code,
            found: HashMap::new(),
            made: HashMap::new(),
            every_named: kept(std::iter::once(
                0..code.local_count.min(code.register_count),
            )),
            instructions_left: INSTRUCTION_LIMIT as usize,
            registers_left: JOINED_LIMIT,
            made_left: MADE_LIMIT,
        }
    }

    /// What `block` names for one `MakeClosure` of the analysed body, which
    /// pays for all of it however often the block was made before: whatever
    /// goes over the makers goes over these ranges once for each.
    fn made(&mut self, block: &Rc<CompiledCode>) -> Arc<SortedRanges> {
        let address = Rc::as_ptr(block).addr();
        if !self.made.contains_key(&address) {
            let Some(registers) = self.named_by(block) else {
                return Arc::clone(&self.every_named);
            };
            self.made.insert(address, kept(ranges_of(&registers)));
        }
        let ranges = &self.made[&address];
        match self.made_left.checked_sub(ranges.len() as u64) {
            Some(left) => {
                self.made_left = left;
                Arc::clone(ranges)
            }
            None => Arc::clone(&self.every_named),
        }
    }

    /// The registers `block`, which the analysed body makes, names, itself
    /// or through a block it makes; `None` past a limit. By a stack of its
    /// own, since an image decides how deep blocks nest.
    fn named_by(&mut self, block: &Rc<CompiledCode>) -> Option<Rc<[u16]>> {
        let key = (Rc::as_ptr(block).addr(), 1);
        if let Some(found) = self.found.get(&key) {
            return Some(Rc::clone(found));
        }
        let mut open = vec![self.read(block, 1)?];
        while let Some(top) = open.last_mut() {
            if let Some((inner, level)) = top.inside.last() {
                match self.found.get(&(Rc::as_ptr(inner).addr(), *level)) {
                    Some(named) => {
                        self.registers_left = self.registers_left.checked_sub(named.len())?;
                        top.registers.extend(named.iter());
                        top.inside.pop();
                    }
                    None => {
                        let inner = self.read(inner, *level)?;
                        open.push(inner);
                    }
                }
                continue;
            }
            let mut registers = std::mem::take(&mut top.registers);
            registers.sort_unstable();
            registers.dedup();
            self.found.insert(top.key, registers.into());
            open.pop();
        }
        self.found.get(&key).map(Rc::clone)
    }

    /// Reads `block`, which runs `level` frames in; `None` past the limit.
    fn read(&mut self, block: &Rc<CompiledCode>, level: u32) -> Option<OpenBlock> {
        let count = block.instruction_count();
        self.instructions_left = self.instructions_left.checked_sub(count)?;
        #[cfg(test)]
        tests::BLOCKS_READ.set(tests::BLOCKS_READ.get() + count);
        let within = level + u32::from(!block.stands_in());
        let mut registers = Vec::new();
        let mut inside = Vec::new();
        let mut listed = HashSet::new();
        for position in 0..count {
            match block.instruction(position) {
                // An index past the file, which only a crafted body holds,
                // names nothing.
                Instruction::LoadOuterLocal { depth, index, .. }
                | Instruction::StoreOuterLocal { depth, index, .. }
                    if index < self.frame.register_count
                        && (u32::from(depth) == level
                            || (u32::from(depth) > level && ends_the_walk_out(self.frame))) =>
                {
                    registers.push(index);
                }
                Instruction::MakeClosure { code: inner, .. }
                    if u32::from(inner.outer_reach) >= within
                        && listed.insert(Rc::as_ptr(&inner).addr()) =>
                {
                    inside.push((inner, within));
                }
                _ => {}
            }
        }
        Some(OpenBlock {
            key: (Rc::as_ptr(block).addr(), level),
            registers,
            inside,
        })
    }
}

/// Whether an access by reference that walks out past `code`'s frame stops
/// at it (`interpreter`'s `frame_at_depth`): no frame lies outside one that
/// runs no block. No lowering emits such an access; an image could.
fn ends_the_walk_out(code: &CompiledCode) -> bool {
    code.kind != CodeKind::Block
}

/// The bitset operations an answer at one program counter takes: finding
/// the registers nothing needs, and reading them off as ranges.
const ANSWER_OPERATIONS: u64 = 2;

/// What the backward pass costs: for each time it walks an instruction, a
/// bitset's words, the registers the instruction reads and the words its
/// block's names span; the words all blocks' names span once more, for the
/// form that keeps them throughout; and each answer's operations, every
/// question of every instruction counted.
fn needs_work(
    instructions: &[Instruction],
    named: &NamedByBlocks,
    regions: &[Region],
    words: usize,
) -> u64 {
    let mut work = (instructions.len() as u64)
        .saturating_mul(ANSWERS_AN_INSTRUCTION * ANSWER_OPERATIONS)
        .saturating_mul(words as u64);
    let mut open: Vec<u32> = Vec::new();
    let mut regions = regions.iter().peekable();
    for (here, instruction) in (0u32..).zip(instructions) {
        while open.pop_if(|end| *end < here).is_some() {}
        while let Some(region) = regions.next_if(|region| region.head == here) {
            open.push(region.end);
        }
        let spanned = named.made_at(here).iter().map(words_spanned).sum::<u64>();
        let walks = open.len() as u64 + 1;
        let step = (words + registers_read(instruction).count()) as u64 + spanned;
        work = work.saturating_add(walks * step + spanned);
    }
    work
}

/// The words of a bitset the registers of `range` lie in.
fn words_spanned(range: &Range<u16>) -> u64 {
    if range.is_empty() {
        return 0;
    }
    u64::from((range.end - 1) / 64 - range.start / 64 + 1)
}

/// What no path from the entry reaches, or no forward jump, in
/// `first_sources`.
const NO_SOURCE: u32 = u32::MAX;

/// For each instruction, whether a path reaches it and the first
/// instruction a path reaches that jumps forward to it, `NO_SOURCE` for
/// none. One scan forward finds both: a loop is reached through its head
/// alone.
fn first_sources(instructions: &[Instruction]) -> Vec<(bool, u32)> {
    let mut found = vec![(false, NO_SOURCE); instructions.len()];
    if let Some(entry) = found.first_mut() {
        entry.0 = true;
    }
    for (index, instruction) in instructions.iter().enumerate() {
        if !found[index].0 {
            continue;
        }
        if falls_through(instruction)
            && let Some(next) = found.get_mut(index + 1)
        {
            next.0 = true;
        }
        if let Some(target) = jump_target(instruction).map(|target| target as usize)
            && target > index
            && let Some(target) = found.get_mut(target)
        {
            target.0 = true;
            target.1 = target.1.min(
                u32::try_from(index).expect("internal: a body is within INSTRUCTION_LIMIT here"),
            );
        }
    }
    found
}

/// The backward pass as it stands.
struct NeedsWalk<'body> {
    code: &'body CompiledCode,
    instructions: &'body [Instruction],
    named: &'body NamedByBlocks,
    /// `first_sources`.
    first_sources: Vec<(bool, u32)>,
    /// The bitsets, those of the targets walked and still jumped to among
    /// them. At most `PENDING_LIMIT` are open, since each is from its
    /// target down to its first source, as the forward pass's is from there
    /// up to the target.
    pass: Pass,
    /// The registers needed before the instruction walked last.
    current: Box<[u64]>,
    /// Where an instruction asked about leaves the registers needed once its
    /// callee has the arguments: those needed after it but its destination.
    in_send: Option<Box<[u64]>>,
    /// The loops the walk is inside, innermost last, each its head and the
    /// registers needed there.
    open_loops: Vec<(u32, Box<[u64]>)>,
}

impl NeedsWalk<'_> {
    /// Takes the first walk through `region`, from its last back edge, and
    /// opens the loop with what it found; the walk stands where it stood.
    fn open_loop(&mut self, region: Region) {
        let mut after = self.pass.allocate();
        after.copy_from_slice(&self.current);
        for here in (region.head..=region.end).rev() {
            self.step(here, Some(region));
        }
        let exact = std::mem::replace(&mut self.current, after);
        self.open_loops.push((region.head, exact));
        self.pass.spent.peak_open_loops =
            self.pass.spent.peak_open_loops.max(self.open_loops.len());
    }

    /// Walks the instruction `here`: from the registers needed after it to
    /// those needed before it. `first_walk` is the loop whose first walk
    /// this is. Answers whether a path reaches the instruction; the current
    /// set means nothing where none does, and nothing falls into it.
    fn step(&mut self, here: u32, first_walk: Option<Region>) -> bool {
        self.pass.spent.walked += 1;
        let index = here as usize;
        let (reached, first_source) = self.first_sources[index];
        if !reached {
            return false;
        }
        let instruction = &self.instructions[index];
        let mut operations = 0;
        if !falls_through(instruction) {
            self.current.fill(0);
            operations += self.pass.words as u64;
        } else if let Some(destination) = register_written(instruction) {
            remove(&mut self.current, destination);
        }
        if let Some(target) = jump_target(instruction) {
            if target <= here {
                // In a first walk the loop's own back edges and those of the
                // loops inside it find no open loop, and carry nothing.
                if let Ok(position) = self
                    .open_loops
                    .binary_search_by_key(&target, |(head, _)| *head)
                {
                    operations += union_into(&mut self.current, &self.open_loops[position].1);
                }
            } else if let Ok(position) = self
                .pass
                .pending
                .binary_search_by(|entry| target.cmp(&entry.target))
            {
                operations += union_into(&mut self.current, &self.pass.pending[position].bits);
                // A target past the loop is asked again by the second walk.
                if self.pass.pending[position].earliest_source == here
                    && first_walk.is_none_or(|region| target <= region.end)
                {
                    let closed = self.pass.pending.remove(position);
                    self.pass.free.push(closed.bits);
                }
            }
        }
        // What neither goes on nor jumps raises or returns: nothing is
        // delivered to its frame, which keeps what the instruction reads.
        let delivered_to = falls_through(instruction) || jump_target(instruction).is_some();
        if delivered_to
            && first_walk.is_none()
            && let Some(in_send) = &mut self.in_send
        {
            in_send.copy_from_slice(&self.current);
            operations += self.pass.words as u64;
        }
        for register in registers_read(instruction) {
            insert(&mut self.current, register);
        }
        match instruction {
            // Hands the arguments on without naming them.
            Instruction::InitializeInstance { .. } => {
                operations += set_range(
                    &mut self.current,
                    0,
                    usize::from(self.code.argument_count.min(self.code.register_count)),
                );
            }
            // Reads the frame it runs in, where no other lies that far out.
            Instruction::LoadOuterLocal { depth, index, .. }
                if *depth == 0 || ends_the_walk_out(self.code) =>
            {
                insert(&mut self.current, *index);
            }
            Instruction::MakeClosure { .. } => {
                for range in self.named.made_at(here) {
                    operations += set_range(
                        &mut self.current,
                        usize::from(range.start),
                        usize::from(range.end),
                    );
                }
            }
            _ => {}
        }
        if !delivered_to
            && first_walk.is_none()
            && let Some(in_send) = &mut self.in_send
        {
            in_send.copy_from_slice(&self.current);
            operations += self.pass.words as u64;
        }
        // A loop's head is jumped to forward from outside the loop alone,
        // which only the second walk goes on to.
        if first_source != NO_SOURCE && first_walk.is_none_or(|region| region.head != here) {
            let mut bits = self.pass.allocate();
            bits.copy_from_slice(&self.current);
            operations += self.pass.words as u64;
            self.pass.pending.push(Pending {
                target: here,
                earliest_source: first_source,
                bits,
            });
            self.pass.spent.peak_pending =
                self.pass.spent.peak_pending.max(self.pass.pending.len());
        }
        self.pass.spent.most_word_operations = self.pass.spent.most_word_operations.max(operations);
        true
    }
}

/// What the pass spent on one body.
#[derive(Debug, Clone, Copy, Default)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read by the tests that bound what the pass spends"
    )
)]
pub(crate) struct Spent {
    /// The words of one bitset: `register_count` rounded up to 64 bits.
    pub(crate) words: usize,
    /// The most bitsets held at once, the current one included.
    pub(crate) peak_bitsets: usize,
    /// The most targets pending at once.
    pub(crate) peak_pending: usize,
    /// The most loops open at once.
    pub(crate) peak_open_loops: usize,
    /// The most bytes of bitsets held at once.
    pub(crate) peak_bytes: u64,
    /// The most word operations on bitsets one instruction took.
    pub(crate) most_word_operations: u64,
    /// How many times the backward pass walked an instruction, in all.
    pub(crate) walked: u64,
    /// The backward pass's work, as `NEEDS_WORK_LIMIT` counts it.
    pub(crate) work: u64,
    /// The most word operations the answer at one program counter took.
    pub(crate) most_answer_operations: u64,
}

/// What one pass found: the answers to `tainted_at`'s program counters,
/// and what it spent.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "read by the tests that bound what the pass spends"
    )
)]
pub(crate) struct Analysis {
    /// `None` where they came to more ranges than were asked for.
    pub(crate) answers: Option<Vec<Vec<Range<u16>>>>,
    pub(crate) spent: Spent,
}

/// `analyze_within` for no program counter, or for a few.
pub(crate) fn analyze(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    program_counters: &[u32],
    lifetimes: &[InlinedLifetime],
) -> Result<Analysis, LeftoverRefusal> {
    analyze_within(
        instructions,
        local_count,
        register_count,
        program_counters,
        lifetimes,
        u64::MAX,
    )
}

/// The pass. Answers the tainted registers before each program counter of
/// `program_counters`, which is ascending, holding the body to
/// `lifetimes` as `check` says, and gives the answers up once they come to
/// more than `most_ranges` ranges.
fn analyze_within(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
    program_counters: &[u32],
    lifetimes: &[InlinedLifetime],
    most_ranges: u64,
) -> Result<Analysis, LeftoverRefusal> {
    if instructions.len() > INSTRUCTION_LIMIT as usize {
        return Err(LeftoverRefusal::PastTheBound {
            instruction: INSTRUCTION_LIMIT,
        });
    }
    debug_assert!(program_counters.windows(2).all(|pair| pair[0] <= pair[1]));
    let local_count = local_count.min(register_count);
    let regions = loops(instructions, local_count, register_count)?;
    let count = instructions.len();
    let mut pass = Pass::new(register_count);
    let mut current = pass.allocate();
    current.fill(0);
    set_range(
        &mut current,
        usize::from(local_count),
        usize::from(register_count),
    );
    let mut stretches = Stretches::new(&mut pass, lifetimes);
    // Every block stands in no stretch before its first.
    union_into(&mut current, &stretches.outside);
    let mut reachable = count > 0;
    // The loops the pass is inside, innermost last, at most `LOOP_LIMIT`.
    let mut open_loops: Vec<usize> = Vec::new();
    // In a debug build, the state each open loop took at its head, indexed
    // by its loop, which every back edge's state is within.
    let mut head_states: Vec<Option<Box<[u64]>>> = if cfg!(debug_assertions) {
        std::iter::repeat_with(|| None)
            .take(regions.len())
            .collect()
    } else {
        Vec::new()
    };
    let mut next_region = 0;
    let mut next_answer = 0;
    let mut answers = Some(Vec::with_capacity(program_counters.len()));
    let mut answered: u64 = 0;
    for (index, instruction) in instructions.iter().enumerate() {
        let here = u32::try_from(index)
            .expect("internal: analyze refuses a body past INSTRUCTION_LIMIT before it walks one");
        let mut operations = stretches.cross(here, reachable.then_some(&mut current));
        // Whether a jump or a back edge reaches here, which may carry an
        // inlined block's registers clean from inside a stretch of its.
        let mut merged = false;
        while open_loops
            .last()
            .is_some_and(|&innermost| regions[innermost].end < here)
        {
            if let Some(closed) = open_loops.pop()
                && let Some(head_state) = head_states.get_mut(closed)
            {
                *head_state = None;
            }
        }
        if pass
            .pending
            .last()
            .is_some_and(|entry| entry.target == here)
            && let Some(entry) = pass.pending.pop()
        {
            // Every path into a loop passes its head: a jump to a point
            // inside it comes from inside it.
            if let Some(&innermost) = open_loops.last()
                && regions[innermost].head > entry.earliest_source
            {
                return Err(LeftoverRefusal::PastTheBound {
                    instruction: entry.earliest_source,
                });
            }
            if reachable {
                operations += union_into(&mut current, &entry.bits);
                pass.free.push(entry.bits);
            } else {
                let unreachable = std::mem::replace(&mut current, entry.bits);
                pass.free.push(unreachable);
                reachable = true;
            }
            merged = true;
        }
        if let Some(region) = regions
            .get(next_region)
            .filter(|region| region.head == here)
        {
            if reachable && region.floor != NO_FLOOR {
                operations += set_range(
                    &mut current,
                    usize::from(region.floor),
                    usize::from(register_count),
                );
            }
            // A back edge can bring a block's registers tainted from
            // outside its stretches, so the head takes them before the
            // state its back edges are held to.
            if reachable {
                operations += stretches.taint_loop_head(region.end, &mut current);
                operations += stretches.taint_outside(&mut current);
            }
            merged = false;
            if reachable && let Some(head_state) = head_states.get_mut(next_region) {
                *head_state = Some(current.clone());
            }
            open_loops.push(next_region);
            pass.spent.peak_open_loops = pass.spent.peak_open_loops.max(open_loops.len());
            next_region += 1;
        }
        // A jump from inside a block's stretch carries its registers clean
        // to a target outside every stretch of the block's.
        if reachable && merged {
            operations += stretches.taint_outside(&mut current);
        }
        while program_counters.get(next_answer) == Some(&here)
            && let Some(found) = &mut answers
        {
            let answer = if reachable {
                ranges(&current)
            } else {
                Vec::new()
            };
            answered += answer.len() as u64;
            if answered > most_ranges {
                answers = None;
                break;
            }
            found.push(answer);
            next_answer += 1;
        }
        if !reachable {
            continue;
        }
        for register in registers_read(instruction) {
            if contains(&current, register) {
                // Below the scratch only an inlined block's registers are
                // ever tainted.
                return Err(if register < local_count {
                    LeftoverRefusal::EndedRead {
                        instruction: here,
                        register,
                    }
                } else {
                    LeftoverRefusal::Read {
                        instruction: here,
                        register,
                    }
                });
            }
        }
        if let Some(start) = taint_start(instruction, local_count, register_count) {
            operations += set_range(
                &mut current,
                usize::from(start),
                usize::from(register_count),
            );
        }
        if let Some(target) = jump_target(instruction) {
            if target > here && (target as usize) < count {
                operations += pass.open(target, here, &current)?;
            } else if cfg!(debug_assertions) && target <= here {
                check_back_edge(&head_states, &regions, target, &current);
            }
        }
        if !falls_through(instruction) {
            reachable = false;
        } else if let Some(destination) = register_written(instruction)
            && !contains(&stretches.outside, destination)
        {
            remove(&mut current, destination);
        }
        pass.spent.most_word_operations = pass.spent.most_word_operations.max(operations);
    }
    // Past the body, or never reached.
    if let Some(answers) = &mut answers {
        answers.resize(program_counters.len(), Vec::new());
    }
    Ok(Analysis {
        answers,
        spent: pass.spent,
    })
}

/// The first of the registers `instruction` taints, every one from there
/// up: where its slots end, or where they begin for the invocation of an
/// initializer, whose callee may take none of them and lie on them; never
/// below the scratch. `None` for an instruction that is no send, a mirror
/// send whose row lays nothing on the slots, and one that would taint none
/// of the register file. The optimizing tier's `plan::callee_covers_from`
/// answers the same of a snapshot's instruction.
pub(crate) fn taint_start(
    instruction: &Instruction,
    local_count: u16,
    register_count: u16,
) -> Option<u16> {
    let start = match instruction {
        Instruction::SendMirror { primitive, .. }
            if !mirror_entry(*primitive).machine_call.lies_on_the_slots() =>
        {
            None
        }
        Instruction::InitializeSuperclass { argument_base, .. }
        | Instruction::InitializeAppliedLevel { argument_base, .. } => {
            Some(usize::from(*argument_base))
        }
        other => other
            .argument_slots()
            .map(|(base, sources)| usize::from(base) + sources.len()),
    };
    start
        .map(|start| start.max(usize::from(local_count)))
        .filter(|start| *start < usize::from(register_count))
        .map(crate::heap::register_number)
}

/// The inlined lifetimes as the pass meets them, in the order of their
/// instructions.
struct Stretches<'lifetimes> {
    /// Every stretch, by its first instruction.
    by_start: Vec<&'lifetimes InlinedLifetime>,
    /// The first of `by_start` the pass has not entered.
    next: usize,
    /// The stretches the pass stands in, by their end and then their
    /// registers' start: at most one a block, since one block's stretches
    /// lie apart.
    inside: BTreeMap<(u32, u16), Range<u16>>,
    /// The registers of every block the pass stands in no stretch of.
    outside: Box<[u64]>,
}

impl<'lifetimes> Stretches<'lifetimes> {
    fn new(pass: &mut Pass, lifetimes: &'lifetimes [InlinedLifetime]) -> Stretches<'lifetimes> {
        // A body without lifetimes takes no bitset for them: an empty one
        // taints nothing and holds no register.
        let mut outside = if lifetimes.is_empty() {
            Box::default()
        } else {
            let mut bits = pass.allocate();
            bits.fill(0);
            bits
        };
        for lifetime in lifetimes {
            set_range(
                &mut outside,
                usize::from(lifetime.registers.start),
                usize::from(lifetime.registers.end),
            );
        }
        let mut by_start: Vec<&InlinedLifetime> = lifetimes.iter().collect();
        by_start.sort_unstable_by_key(|lifetime| lifetime.instructions.start);
        Stretches {
            by_start,
            next: 0,
            inside: BTreeMap::new(),
            outside,
        }
    }

    /// Steps to the instruction `here`: leaves every stretch ending there,
    /// tainting its registers in `current` when the pass reaches `here`,
    /// then enters every stretch starting there. Answers the word
    /// operations.
    fn cross(&mut self, here: u32, current: Option<&mut Box<[u64]>>) -> u64 {
        let mut operations = 0;
        let mut current = current;
        while let Some((&(end, start), _)) = self.inside.first_key_value()
            && end <= here
        {
            let Some(registers) = self.inside.remove(&(end, start)) else {
                break;
            };
            let (low, high) = (usize::from(registers.start), usize::from(registers.end));
            operations += set_range(&mut self.outside, low, high);
            if let Some(current) = current.as_deref_mut() {
                operations += set_range(current, low, high);
            }
        }
        while let Some(lifetime) = self.by_start.get(self.next)
            && lifetime.instructions.start == here
        {
            let registers = lifetime.registers.clone();
            operations += clear_range(
                &mut self.outside,
                usize::from(registers.start),
                usize::from(registers.end),
            );
            self.inside
                .insert((lifetime.instructions.end, registers.start), registers);
            self.next += 1;
        }
        operations
    }

    /// Taints in `current` the registers of every block the pass stands
    /// in no stretch of; answers the word operations, none for a body
    /// without lifetimes.
    fn taint_outside(&self, current: &mut [u64]) -> u64 {
        if self.outside.is_empty() {
            return 0;
        }
        union_into(current, &self.outside)
    }

    /// Taints in `current`, at the head of a loop whose last back edge is
    /// `loop_end`, the registers of every block whose stretch here ends
    /// inside the loop, so that the loop stands outside it somewhere and
    /// its back edge can bring them there tainted; the head takes those of
    /// the blocks the pass stands in no stretch of besides
    /// (`taint_outside`). Answers the word operations.
    fn taint_loop_head(&self, loop_end: u32, current: &mut [u64]) -> u64 {
        let mut operations = 0;
        for registers in self
            .inside
            .range(..=(loop_end, u16::MAX))
            .map(|(_, registers)| registers)
        {
            operations += set_range(
                current,
                usize::from(registers.start),
                usize::from(registers.end),
            );
        }
        operations
    }
}

/// A loop: its head, its last back edge, and the least register any send
/// between them taints, `NO_FLOOR` for none.
#[derive(Clone, Copy)]
struct Region {
    head: u32,
    end: u32,
    floor: u16,
}

/// The loops of a body, ordered by head, each with its floor. Refuses
/// loops that cross: a loop's floor stands for every iteration only when
/// the loops inside it lie wholly inside it. Refuses more than
/// `LOOP_LIMIT` open at once, which bounds what a debug build keeps of
/// them.
fn loops(
    instructions: &[Instruction],
    local_count: u16,
    register_count: u16,
) -> Result<Vec<Region>, LeftoverRefusal> {
    let mut regions: Vec<Region> = instructions
        .iter()
        .enumerate()
        .filter_map(|(index, instruction)| {
            jump_target(instruction)
                .filter(|target| *target as usize <= index)
                .map(|head| Region {
                    head,
                    end: u32::try_from(index).expect(
                        "internal: analyze refuses a body past INSTRUCTION_LIMIT before it walks one",
                    ),
                    floor: NO_FLOOR,
                })
        })
        .collect();
    regions.sort_unstable_by_key(|region| (region.head, std::cmp::Reverse(region.end)));
    regions.dedup_by_key(|region| region.head);
    let mut open: Vec<usize> = Vec::new();
    let mut next = 0;
    // An inner loop's sends are its parent's too.
    fn close(open: &mut Vec<usize>, regions: &mut [Region]) {
        if let Some(innermost) = open.pop()
            && let Some(&parent) = open.last()
        {
            regions[parent].floor = regions[parent].floor.min(regions[innermost].floor);
        }
    }
    for (index, instruction) in instructions.iter().enumerate() {
        while open
            .last()
            .is_some_and(|&innermost| (regions[innermost].end as usize) < index)
        {
            close(&mut open, &mut regions);
        }
        while next < regions.len() && regions[next].head as usize == index {
            if let Some(&parent) = open.last()
                && regions[next].end > regions[parent].end
            {
                return Err(LeftoverRefusal::PastTheBound {
                    instruction: regions[next].end,
                });
            }
            if open.len() >= LOOP_LIMIT {
                return Err(LeftoverRefusal::PastTheBound {
                    instruction: regions[next].head,
                });
            }
            open.push(next);
            next += 1;
        }
        if let Some(&innermost) = open.last()
            && let Some(start) = taint_start(instruction, local_count, register_count)
        {
            regions[innermost].floor = regions[innermost].floor.min(start);
        }
    }
    while !open.is_empty() {
        close(&mut open, &mut regions);
    }
    Ok(regions)
}

/// A forward jump target not yet reached: the union of the states the
/// jumps to it carried, and the first of them.
struct Pending {
    target: u32,
    earliest_source: u32,
    bits: Box<[u64]>,
}

struct Pass {
    words: usize,
    /// Ordered by target, the nearest last.
    pending: Vec<Pending>,
    /// Bitsets a reached target gave back, for the next target to take:
    /// the pass never holds more than its peak.
    free: Vec<Box<[u64]>>,
    spent: Spent,
}

impl Pass {
    fn new(register_count: u16) -> Pass {
        let words = usize::from(register_count).div_ceil(64);
        Pass {
            words,
            pending: Vec::new(),
            free: Vec::new(),
            spent: Spent {
                words,
                ..Spent::default()
            },
        }
    }

    /// A bitset, a freed one where there is one, its content undefined.
    fn allocate(&mut self) -> Box<[u64]> {
        self.free.pop().unwrap_or_else(|| {
            self.spent.peak_bitsets += 1;
            self.spent.peak_bytes = (self.spent.peak_bitsets * self.words * 8) as u64;
            vec![0; self.words].into_boxed_slice()
        })
    }

    /// Carries `current` to `target` from `source`; answers its word
    /// operations.
    fn open(&mut self, target: u32, source: u32, current: &[u64]) -> Result<u64, LeftoverRefusal> {
        match self
            .pending
            .binary_search_by(|entry| target.cmp(&entry.target))
        {
            Ok(position) => Ok(union_into(&mut self.pending[position].bits, current)),
            Err(position) => {
                if self.pending.len() >= PENDING_LIMIT {
                    return Err(LeftoverRefusal::PastTheBound {
                        instruction: source,
                    });
                }
                let mut bits = self.allocate();
                bits.copy_from_slice(current);
                self.pending.insert(
                    position,
                    Pending {
                        target,
                        earliest_source: source,
                        bits,
                    },
                );
                self.spent.peak_pending = self.spent.peak_pending.max(self.pending.len());
                Ok(self.words as u64)
            }
        }
    }
}

/// A back edge's state is within its head's: what the head's floor stands
/// for. Its loop is found by its head, among the loops ordered by head.
fn check_back_edge(
    head_states: &[Option<Box<[u64]>>],
    regions: &[Region],
    head: u32,
    current: &[u64],
) {
    let Some(head_state) = regions
        .binary_search_by_key(&head, |region| region.head)
        .ok()
        .and_then(|region| head_states.get(region))
        .and_then(Option::as_ref)
    else {
        return;
    };
    for (word, assumed) in current.iter().zip(head_state.iter()) {
        assert!(
            word & !assumed == 0,
            "internal: {:?} is tainted at the back edge to {head} but not at the head",
            ranges(current)
        );
    }
}

/// Sets the registers `start..end` of `bits`; answers the words it touched.
fn set_range(bits: &mut [u64], start: usize, end: usize) -> u64 {
    if start >= end {
        return 0;
    }
    let first = start / 64;
    let last = (end - 1) / 64;
    for (index, word) in bits.iter_mut().enumerate().take(last + 1).skip(first) {
        let low = if index == first { start % 64 } else { 0 };
        let high = if index == last {
            (end - 1) % 64 + 1
        } else {
            64
        };
        let width = high - low;
        let mask = if width == 64 {
            u64::MAX
        } else {
            ((1u64 << width) - 1) << low
        };
        *word |= mask;
    }
    (last - first + 1) as u64
}

/// Clears the registers `start..end` of `bits`; answers the words it
/// touched.
fn clear_range(bits: &mut [u64], start: usize, end: usize) -> u64 {
    if start >= end {
        return 0;
    }
    let first = start / 64;
    let last = (end - 1) / 64;
    for (index, word) in bits.iter_mut().enumerate().take(last + 1).skip(first) {
        let low = if index == first { start % 64 } else { 0 };
        let high = if index == last {
            (end - 1) % 64 + 1
        } else {
            64
        };
        let width = high - low;
        let mask = if width == 64 {
            u64::MAX
        } else {
            ((1u64 << width) - 1) << low
        };
        *word &= !mask;
    }
    (last - first + 1) as u64
}

/// ORs `source` into `target`; answers the words it touched.
fn union_into(target: &mut [u64], source: &[u64]) -> u64 {
    for (word, other) in target.iter_mut().zip(source.iter()) {
        *word |= other;
    }
    target.len() as u64
}

/// Makes `target` what `source` holds and `taken` does not; answers the
/// words it touched.
fn without(target: &mut [u64], source: &[u64], taken: &[u64]) -> u64 {
    for ((word, source), taken) in target.iter_mut().zip(source).zip(taken) {
        *word = source & !taken;
    }
    target.len() as u64
}

fn contains(bits: &[u64], register: u16) -> bool {
    let register = usize::from(register);
    bits.get(register / 64)
        .is_some_and(|word| (word >> (register % 64)) & 1 == 1)
}

fn insert(bits: &mut [u64], register: u16) {
    let register = usize::from(register);
    if let Some(word) = bits.get_mut(register / 64) {
        *word |= 1u64 << (register % 64);
    }
}

fn remove(bits: &mut [u64], register: u16) {
    let register = usize::from(register);
    if let Some(word) = bits.get_mut(register / 64) {
        *word &= !(1u64 << (register % 64));
    }
}

/// The first register at or after `from` whose bit is `value`, if any.
fn next_with(bits: &[u64], from: usize, value: bool) -> Option<usize> {
    let mut index = from / 64;
    let mut mask = u64::MAX << (from % 64);
    while let Some(&word) = bits.get(index) {
        let candidates = if value { word } else { !word } & mask;
        if candidates != 0 {
            return Some(index * 64 + candidates.trailing_zeros() as usize);
        }
        index += 1;
        mask = u64::MAX;
    }
    None
}

/// The registers of `bits` as sorted disjoint ranges. No bit at or past
/// `register_count` is ever set, so every range ends within it.
fn ranges(bits: &[u64]) -> Vec<Range<u16>> {
    let total = bits.len() * 64;
    let mut found = Vec::new();
    let mut position = 0;
    while let Some(start) = next_with(bits, position, true) {
        let end = next_with(bits, start, false).unwrap_or(total);
        found.push(crate::heap::register_number(start)..crate::heap::register_number(end));
        position = end;
    }
    found
}

#[cfg(test)]
pub(crate) mod tests;
