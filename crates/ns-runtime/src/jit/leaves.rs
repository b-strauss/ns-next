//! The Rust functions machine code calls through the leaf shim, none of
//! which runs Newspeak code, collects, reads another activation or
//! pushes one (`docs/design/execution.md`, "The foundation and the one
//! extension point", the leaf call): an instruction's own interpreter
//! step, the miss of a send's cell, the decision of an initializer
//! invocation and that of a future's forcing -- the three leaves that may
//! compile and install a body, each at the moment a compiled call is
//! about to be made, before anything of the call is written, so that
//! none holds an address an install moves -- the twin leaf, the fourth,
//! which compiles and installs a running lean body's twin at its
//! transfer before the transfer writes anything, the leaf stub's run of a
//! target that is no method with code, a
//! leaf-safe mirror send, an allocation past the inline bump's limit, the
//! write barrier's remembering of an old object, the cold check of an
//! own-slot instruction, the divorce of a reified frame that retains its
//! registers at its return, the refill of a `MakeClosure`'s code ids, the
//! activation stack's growth for a frame a prologue pushes past the
//! ordinary end, the record of a body whose optimization budget ran out,
//! the decision whether an exit's frames stand through its safepoint, and
//! the exit's materialization of the frames machine code pushed.
//! Beside
//! them the table holds the cut's two steps (`jit::cut`), which are no
//! leaves by that rule: they read and pop the compiled frames of the
//! current stretch, as no leaf may; and the run of a mirror row that reads
//! activations (`jit::operations`), which reads those frames where they
//! stand. A
//! template or a stub names one by its index in `table` (`Leaf::index`),
//! and every call through the table is counted once
//! (`JitStatistics::leaf_calls`).

use std::mem::ManuallyDrop;

use crate::builtins::collections;
use crate::builtins::primitive::{CollectionPrimitive, MirrorPrimitive, Primitive, mirror_entry};
use crate::bytecode::{CachedSendKind, CompactInstruction, CompiledCode, Instruction};
use crate::heap::{Heap, Word, register_number};
use crate::interpreter::inline_cache::{self, MissAnswer, SendFacts};
use crate::interpreter::instantiate::{FeedbackSlot, initialize_checked_slot};
use crate::interpreter::literals::loaded_literal_object;
use crate::interpreter::locals::guard_at_entered_level;
use crate::interpreter::mirror::{self, MachineMirrorAnswer};
use crate::interpreter::sends::declaration_enclosing_object;
use crate::interpreter::{Arguments, Mutator, Signal, Step, StepArguments};
use crate::jit;
use crate::mixin::DispatchId;
use crate::trace_events::ProfileKind;
use crate::trace_events::profile::Noted;
use crate::types::Value;
use crate::vm::future_of;

use super::cut::cut;
use super::macro_assembler::{LeafIndex, Spend};
use super::materialize;
use super::operations::operation;
use super::stubs::{BlockWord, ExitKind, REFUSED_WITHOUT_MACHINE_CODE};
use super::{Installed, RunningCode};

/// The leaves, each by its index in `table`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Leaf {
    /// Runs one straight-line instruction through the interpreter's own
    /// effect function (`step`).
    Step = 0,
    /// Decides a send machine code's cell did not (`miss`).
    Miss = 1,
    /// Materializes the frame a return address lies in
    /// (`materialize::materialize_frame`).
    MaterializeFrame = 2,
    /// Materializes the frame an exit left, and makes the walk's frames
    /// the stack's (`materialize::materialize_innermost`).
    MaterializeInnermost = 3,
    /// Runs the target a send's cell named the leaf stub for, as `act`
    /// runs it (`act`).
    Act = 4,
    /// Runs a `SendMirror` of a leaf-safe row (`mirror`).
    Mirror = 5,
    /// Runs a method whose fast path is a leaf-safe mirror row
    /// (`mirror_method`).
    MirrorMethod = 6,
    /// Allocates an object the inline bump found no room for, as the
    /// interpreter's cold path does (`allocate`).
    Allocate = 7,
    /// Remembers an old object machine code stored a young one into, as
    /// the interpreter's write barrier does (`remember`).
    Remember = 8,
    /// The cold check of an own-slot instruction whose receiver's guard
    /// is not the one its frame recorded (`own_slots`).
    OwnSlots = 9,
    /// Decides the body an initializer invocation runs (`initializer`).
    Initializer = 10,
    /// Divorces a reified frame that retains its registers at its return
    /// (`divorce`).
    Divorce = 11,
    /// Records a `MakeClosure`'s code ids in its closure site afresh
    /// (`closure_site`).
    ClosureSite = 12,
    /// Records the argument count of the body a divorced frame object an
    /// outer-local instruction reaches runs in its site afresh
    /// (`outer_local_site`).
    OuterLocalSite = 13,
    /// Decides the `resolve` a future `ResolveFuture` met calls
    /// (`forcing`).
    Forcing = 14,
    /// Sets out on the cut of a non-local return (`cut::cut`).
    Cut = 15,
    /// Takes the cut's walk one compiled frame further down
    /// (`cut::cut_frame`).
    CutFrame = 16,
    /// Makes room on the activation stack for a frame a prologue pushes
    /// past the ordinary end (`grow_stack`).
    GrowStack = 17,
    /// Compiles a lean body's twin for its transfers (`twin`).
    Twin = 18,
    /// Records the optimization request of a body whose budget ran out,
    /// or points its spend at its row (`budget`).
    Budget = 19,
    /// The budget leaf for the spend at a body's entry, where the frame
    /// stands at no loop's backward jump (`entry_budget`).
    EntryBudget = 20,
    /// Finds the compiled frames an exit leaves, innermost first, with
    /// their return addresses (`materialize::walk_exit`).
    WalkExit = 21,
    /// Reads or stores a register of an activation that has registers off
    /// the stack and has not returned (`outer_local`).
    OuterLocal = 22,
    /// Decides whether the frames of an exit stand through the safepoint it
    /// asks for (`standing::stands`).
    Stands = 23,
    /// Runs a mirror row that reads frames, the compiled ones standing
    /// (`operations::operation`).
    Operation = 24,
}

impl Leaf {
    /// The leaf's index in `table`, which a leaf call names.
    pub(crate) fn index(self) -> LeafIndex {
        LeafIndex(self as u32)
    }

    /// Every leaf, in index order.
    const ALL: [Leaf; 25] = [
        Leaf::Step,
        Leaf::Miss,
        Leaf::MaterializeFrame,
        Leaf::MaterializeInnermost,
        Leaf::Act,
        Leaf::Mirror,
        Leaf::MirrorMethod,
        Leaf::Allocate,
        Leaf::Remember,
        Leaf::OwnSlots,
        Leaf::Initializer,
        Leaf::Divorce,
        Leaf::ClosureSite,
        Leaf::OuterLocalSite,
        Leaf::Forcing,
        Leaf::Cut,
        Leaf::CutFrame,
        Leaf::GrowStack,
        Leaf::Twin,
        Leaf::Budget,
        Leaf::EntryBudget,
        Leaf::WalkExit,
        Leaf::OuterLocal,
        Leaf::Stands,
        Leaf::Operation,
    ];

    /// The leaf's name, as a machine-code listing names a call of it:
    /// kebab case.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Leaf::Step => "step",
            Leaf::Miss => "miss",
            Leaf::MaterializeFrame => "materialize-frame",
            Leaf::MaterializeInnermost => "materialize-innermost",
            Leaf::Act => "act",
            Leaf::Mirror => "mirror",
            Leaf::MirrorMethod => "mirror-method",
            Leaf::Allocate => "allocate",
            Leaf::Remember => "remember",
            Leaf::OwnSlots => "own-slots",
            Leaf::Initializer => "initializer",
            Leaf::Divorce => "divorce",
            Leaf::ClosureSite => "closure-site",
            Leaf::OuterLocalSite => "outer-local-site",
            Leaf::Forcing => "forcing",
            Leaf::Cut => "cut",
            Leaf::CutFrame => "cut-frame",
            Leaf::GrowStack => "grow-stack",
            Leaf::Twin => "twin",
            Leaf::Budget => "budget",
            Leaf::EntryBudget => "entry-budget",
            Leaf::WalkExit => "walk-exit",
            Leaf::OuterLocal => "outer-local",
            Leaf::Stands => "stands",
            Leaf::Operation => "operation",
        }
    }

    /// The name of the leaf at `index`, which a leaf call names; a test's
    /// leaf outside the table is `unknown`.
    pub(crate) fn name_of(index: LeafIndex) -> &'static str {
        usize::try_from(index.0)
            .ok()
            .and_then(|index| Leaf::ALL.get(index))
            .map_or("unknown", |leaf| leaf.name())
    }
}

// `Leaf::ALL` lists every leaf at its index.
const _: () = {
    let mut index = 0;
    while index < Leaf::ALL.len() {
        assert!(Leaf::ALL[index] as usize == index);
        index += 1;
    }
    assert!(Leaf::Operation as usize + 1 == Leaf::ALL.len());
};

/// `leaf`, behind the count every call through the table takes
/// (`JitStatistics::leaf_calls`): a function of its own per leaf, so that
/// the count is made in one place and a new leaf cannot miss it, and a
/// constant cast, so that the table is still promoted to a static.
macro_rules! counted {
    ($leaf:ident) => {{
        fn counted(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
            mutator.jit.statistics.leaf_calls += 1;
            let answer = $leaf(mutator, arguments);
            #[cfg(debug_assertions)]
            overwrite_below_stack_pointer(mutator);
            answer
        }
        counted as ns_memory::Leaf<Mutator<'gc>>
    }};
}

/// Writes over what lies below the stack pointer the code goes on with
/// (`Heap::overwrite_below_stack_pointer`).
#[cfg(debug_assertions)]
fn overwrite_below_stack_pointer(mutator: &mut Mutator<'_>) {
    if super::macro_assembler::Abi::host().calls_push() {
        let stack_pointer = mutator.jit.block.get(BlockWord::LeafStackPointer.index());
        mutator.heap.overwrite_below_stack_pointer(stack_pointer);
    }
}

/// The leaves, in `Leaf` order, each counted and handed the mutator the
/// code was entered with: one table for the process, a constant the
/// compiler promotes to a static, so that no entry builds it.
pub(crate) fn table<'gc>() -> &'gc [ns_memory::Leaf<Mutator<'gc>>; 25] {
    // Each cast on its own: an array's elements meet at one type only by
    // the first element's, and a fn item generic over the mutator's brand
    // does not meet the pointer of one brand that way.
    &[
        counted!(step),
        counted!(miss),
        counted!(materialize_frame),
        counted!(materialize_innermost),
        counted!(act),
        counted!(mirror),
        counted!(mirror_method),
        counted!(allocate),
        counted!(remember),
        counted!(own_slots),
        counted!(initializer),
        counted!(divorce),
        counted!(closure_site),
        counted!(outer_local_site),
        counted!(forcing),
        counted!(cut),
        counted!(cut_frame),
        counted!(grow_stack),
        counted!(twin),
        counted!(budget),
        counted!(entry_budget),
        counted!(walk_exit),
        counted!(outer_local),
        counted!(stands),
        counted!(operation),
    ]
}

/// The leaves machine code calls while the profile counts
/// (`trace_events::profile`), in `Leaf` order: handed to an entry in
/// `table`'s place (`jit::enter_block`), so that the same machine code
/// calls the one or the other and no byte of it changes with the
/// category (`r[vm.machine.tracing-changes-nothing]`). Each counts what
/// its leaf decides around a call of `table`'s own entry, so that the
/// leaves a run without the profile calls hold nothing of it -- no test,
/// and no inner function called from a second place, which the compiler
/// would no longer inline into them. The miss leaf, whose count needs
/// what its decision found, is a copy of its own instead.
pub(crate) fn counting_table<'gc>() -> &'gc [ns_memory::Leaf<Mutator<'gc>>; 25] {
    &[
        counting::<{ Leaf::Step as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counted!(counting_miss),
        counting::<{ Leaf::MaterializeFrame as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::MaterializeInnermost as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Act as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Mirror as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::MirrorMethod as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Allocate as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Remember as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::OwnSlots as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Initializer as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Divorce as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::ClosureSite as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::OuterLocalSite as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Forcing as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Cut as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::CutFrame as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::GrowStack as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Twin as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Budget as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::EntryBudget as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::WalkExit as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::OuterLocal as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Stands as usize }> as ns_memory::Leaf<Mutator<'gc>>,
        counting::<{ Leaf::Operation as usize }> as ns_memory::Leaf<Mutator<'gc>>,
    ]
}

/// The counting leaf of `table`'s entry `LEAF`: counts it in the profile
/// -- before the call what its arguments name, after it what it answered
/// -- and calls the entry, which also counts the call
/// (`JitStatistics::leaf_calls`). The entry is called through a pointer
/// the compiler cannot see through, so that it is not inlined here and
/// stays the one caller of everything inside it.
fn counting<const LEAF: usize>(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let leaf = Leaf::ALL[LEAF];
    let receiver = count_before(mutator, leaf, arguments);
    let plain = std::hint::black_box(table()[LEAF]);
    let answer = plain(mutator, arguments);
    count_after(mutator, leaf, arguments, receiver, answer);
    answer
}

/// What `counting` counts before the leaf runs: a leaf by the site its
/// arguments name or by its kind alone; for a leaf a send's stub calls,
/// the receiver it was handed, read before the target runs, which may
/// hand over another, answered for `count_after`.
fn count_before(mutator: &mut Mutator<'_>, leaf: Leaf, arguments: [u64; 3]) -> Option<DispatchId> {
    // The body and program counter of the instruction a leaf is called for,
    // handed over after the frame's register 0 or an operand as the program
    // counter and an address in the body: inside optimized code the
    // innermost inlined scope's.
    let [_, program_counter, code_address] = arguments;
    let site = || {
        mutator
            .jit
            .code_at_address(code_address)
            .zip(usize::try_from(program_counter).ok())
    };
    let (kind, site) = match leaf {
        Leaf::Step => (ProfileKind::Step, site()),
        Leaf::OwnSlots => (ProfileKind::OwnSlots, site()),
        Leaf::Initializer => (ProfileKind::Initializer, site()),
        Leaf::Forcing => (ProfileKind::Forcing, site()),
        Leaf::Divorce => (ProfileKind::Divorce, site()),
        Leaf::ClosureSite => (ProfileKind::ClosureSite, site()),
        Leaf::Mirror => {
            // A leaf is called from an installed body, so this always
            // finds one.
            let (code, program_counter) = site()?;
            let (primitive, _) = mirror_send(&code, program_counter);
            (
                ProfileKind::Mirror(primitive),
                Some((code, program_counter)),
            )
        }
        Leaf::Operation => {
            let [_, return_address, row_and_one] = arguments;
            if super::operations::row_of_a_method(row_and_one).is_some() {
                return Some(handed_receiver(mutator));
            }
            let (code, program_counter) = super::operations::asked_at(mutator, return_address);
            let (primitive, _) = mirror_send(&code, program_counter);
            (
                ProfileKind::Mirror(primitive),
                Some((code, program_counter)),
            )
        }
        Leaf::Act | Leaf::MirrorMethod => return Some(handed_receiver(mutator)),
        // Handed no program counter: counted by kind alone.
        Leaf::MaterializeFrame => (ProfileKind::MaterializeFrame, None),
        Leaf::MaterializeInnermost => (ProfileKind::MaterializeInnermost, None),
        Leaf::WalkExit => (ProfileKind::WalkExit, None),
        Leaf::OuterLocalSite => (ProfileKind::OuterLocalSite, None),
        Leaf::OuterLocal => (ProfileKind::OuterLocal, None),
        Leaf::Stands => (ProfileKind::Stands, None),
        Leaf::Cut => (ProfileKind::Cut, None),
        Leaf::CutFrame => (ProfileKind::CutFrame, None),
        Leaf::GrowStack => (ProfileKind::GrowStack, None),
        Leaf::Twin => (ProfileKind::Twin, None),
        Leaf::Budget | Leaf::EntryBudget => (ProfileKind::Budget, None),
        // Counted after the leaf, by what it answered.
        Leaf::Allocate | Leaf::Remember => return None,

        Leaf::Miss => unreachable!("internal: the miss leaf counts in its own copy"),
    };
    crate::trace_events::profile::count(mutator, kind, site, None);
    None
}

/// What `counting` counts after the leaf ran: a leaf a send's stub
/// calls at its send, by the receiver `count_before` read, noting a
/// decline for the exit that follows (`jit::declined_stub`); an
/// allocation and a remembered holder by the class of the object it
/// answered, since neither is handed a site.
fn count_after(
    mutator: &mut Mutator<'_>,
    leaf: Leaf,
    arguments: [u64; 3],
    receiver: Option<DispatchId>,
    answer: u64,
) {
    match leaf {
        Leaf::Act => {
            let [_, return_address, _] = arguments;
            note_stub_leaf(mutator, ProfileKind::Act, return_address, receiver, answer);
        }
        Leaf::MirrorMethod => {
            let [_, row, return_address] = arguments;
            let Ok(row) = u16::try_from(row) else {
                unreachable!("internal: a mirror row is numbered in 16 bits");
            };
            let kind = ProfileKind::MirrorMethod(MirrorPrimitive::from_index(row));
            note_stub_leaf(mutator, kind, return_address, receiver, answer);
        }
        Leaf::Operation => {
            let [_, return_address, row_and_one] = arguments;
            // A mirror send's was counted before.
            let Some(row) = super::operations::row_of_a_method(row_and_one) else {
                return;
            };
            let kind = ProfileKind::MirrorMethod(row);
            if super::operations::has_left(mutator) {
                let site = mutator.jit.sending_site(return_address);
                crate::trace_events::profile::count(mutator, kind, site, receiver);
            } else {
                let declined = answer == Word::ROW_DECLINED_BITS;
                let answer = if declined {
                    Word::NO_VALUE_BITS
                } else {
                    answer
                };
                note_stub_leaf(mutator, kind, return_address, receiver, answer);
            }
        }
        Leaf::Allocate | Leaf::Remember => {
            let kind = if leaf == Leaf::Allocate {
                ProfileKind::Allocate
            } else {
                ProfileKind::Remember
            };
            let value = mutator.heap.machine_value(answer);
            let class = Some(mutator.heap.dispatch_id(value));
            crate::trace_events::profile::count(mutator, kind, None, class);
        }
        _ => {}
    }
}

/// The row of the `SendMirror` at `program_counter` of `code`, which the
/// mirror leaf runs, and how many arguments the send gives it.
#[inline(always)]
pub(super) fn mirror_send(code: &CompiledCode, program_counter: usize) -> (MirrorPrimitive, u16) {
    let body = code.body();
    let (primitive, count) = match code.slot(program_counter) {
        CompactInstruction::SendMirror {
            primitive, site, ..
        } => {
            let site = body.mirror_site(usize::from(site));
            (primitive, site.arguments().len())
        }
        CompactInstruction::Wide { index } => match body.wide(index as usize) {
            Instruction::SendMirror {
                primitive,
                argument_sources,
                ..
            } => (*primitive, argument_sources.len()),
            other => unreachable!("internal: the mirror leaf is handed {other:?}"),
        },
        other => unreachable!("internal: the mirror leaf is handed {other:?}"),
    };
    (primitive, register_number(count))
}

/// The dispatch id of the receiver a send's stub handed over in the
/// machine words.
fn handed_receiver(mutator: &Mutator<'_>) -> DispatchId {
    mutator
        .heap
        .dispatch_id(mutator.heap.machine_callee_receiver())
}

/// The miss leaf's counting copy: `miss`, counting its answer at its
/// send by the receiver's application, and noting it there for the exit
/// of a push its callee or its stub refuses (`jit::declined_stub`).
fn counting_miss(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let (answer, receiver) = decide_miss::<true>(mutator, arguments);
    let [_, return_address, _] = arguments;
    let answer = refused_for_stress(mutator, return_address, answer);
    let site = mutator.jit.sending_site(return_address);
    if let Some(site) = &site
        && let Some(profile) = mutator.jit.profile.as_mut()
    {
        let noted = match answer {
            MissAnswer::Enter(address) | MissAnswer::EnterStub(address) => Noted::Entered(address),
            MissAnswer::Refuse(_) => Noted::Declined(crate::trace_events::DeclinedStub::Miss),
        };
        profile.note(site, noted);
    }
    crate::trace_events::profile::count(
        mutator,
        ProfileKind::Miss(answer.outcome()),
        site,
        receiver,
    );
    answer.address()
}

/// Counts a leaf stub's or a mirror method stub's call of its leaf at its
/// send, and notes a decline there (`answer`, `Word::NO_VALUE_BITS`) for
/// the exit that follows it (`jit::declined_stub`).
fn note_stub_leaf(
    mutator: &mut Mutator<'_>,
    kind: ProfileKind,
    return_address: u64,
    receiver: Option<DispatchId>,
    answer: u64,
) {
    let site = mutator.jit.sending_site(return_address);
    if answer == Word::NO_VALUE_BITS
        && let Some(site) = &site
        && let Some(profile) = mutator.jit.profile.as_mut()
    {
        profile.note_leaf_declined(site);
    }
    crate::trace_events::profile::count(mutator, kind, site, receiver);
}

/// What a leaf answers when it did what it was called for and has no word
/// to answer.
const DONE: u64 = 0;
/// What such a leaf answers when it refused the instruction before changing
/// anything, so that the interpreter runs it again and raises the error
/// itself. One that answers a word refuses with `Word::NO_VALUE_BITS`,
/// which is no value's.
const REFUSED: u64 = 1;
/// The generic leaf: does the work of the straight-line instruction at
/// `arguments[1]`, a program counter, of the body `arguments[2]`, an
/// address inside it, names, on the operands its template hands over, and
/// answers its result, through the function the interpreter's own effect of
/// the instruction runs, so the two cannot drift. The first operand is
/// `arguments[0]`, any further one a machine word
/// (`MachineWord::LeafOperand`): the leaf reads and writes no word of a
/// frame, and the template stores what it answers. By instruction:
///
/// - a `LoadLiteral` whose literal is made once: no operand, the literal's
///   object, never refused;
/// - an `InitializeSlot` whose value §3.1.1's check of a value's slot must
///   look at (`jit::baseline`'s own-slot templates): the value, then the
///   receiver and the level the frame was entered at; the slot written and
///   `DONE`, or `REFUSED` for a value the slot does not take, or for the
///   future the interpreter forces there (`vm`'s
///   `initialize_slot_refused`), as no leaf can;
/// - an `AllocateInstance` the inline bump does not make: the receiver; the
///   instance, or `Word::NO_VALUE_BITS`;
/// - a `CheckAppliedClause`: the current class; `DONE` or `REFUSED`;
/// - a body-less declaration's own `LoadEnclosingObject`: the receiver, then
///   the current class; the object, never refused.
///
/// A refusal changed nothing, so that the exit after it re-executes the
/// instruction and the interpreter raises the error.
///
/// A `MakeFuture` the inline bump does not make -- the heap's first future,
/// which sets the flag every check for a future reads, one past eden's
/// limit, and one of an operand that is no closure -- answers its future's
/// word, or refuses as the rest do (`make_future`).
///
/// # Panics
///
/// On an instruction no lowering hands this leaf, which only a defect of
/// the JIT does; it aborts the process, as every panic in a leaf does.
fn step(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [operand, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let Some(code) = mutator.jit.code_at_address(code_address) else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    let index = program_counter as usize;
    match code.slot(index) {
        CompactInstruction::LoadLiteral { .. } => loaded_literal(mutator, &code, index),
        CompactInstruction::InitializeSlot { own_index, .. } => {
            initialize_slot(mutator, operand, own_index)
        }
        CompactInstruction::AllocateInstance { .. } => allocate_instance(mutator, operand),
        CompactInstruction::CheckAppliedClause { steps, selector } => {
            check_applied_clause(mutator, operand, steps, selector)
        }
        CompactInstruction::LoadEnclosingObject { depth, .. } => {
            load_enclosing_object(mutator, operand, depth)
        }
        CompactInstruction::MakeFuture { .. } => make_future(mutator, operand),
        CompactInstruction::Wide { index: wide } => match code.body().wide(wide as usize) {
            Instruction::LoadLiteral { .. } => loaded_literal(mutator, &code, index),
            Instruction::InitializeSlot { own_index, .. } => {
                initialize_slot(mutator, operand, *own_index)
            }
            Instruction::AllocateInstance { .. } => allocate_instance(mutator, operand),
            Instruction::CheckAppliedClause { steps, selector } => {
                check_applied_clause(mutator, operand, *steps, *selector)
            }
            Instruction::LoadEnclosingObject { depth, .. } => {
                load_enclosing_object(mutator, operand, *depth)
            }
            Instruction::MakeFuture { .. } => make_future(mutator, operand),
            other => unreachable!("internal: the generic leaf is handed {other:?}"),
        },
        other => unreachable!("internal: the generic leaf is handed {other:?}"),
    }
}

/// `step`'s `LoadLiteral` at `program_counter` of `code`.
fn loaded_literal(
    mutator: &mut Mutator<'_>,
    code: &std::rc::Rc<CompiledCode>,
    program_counter: usize,
) -> u64 {
    let object = loaded_literal_object(mutator, code, program_counter);
    mutator.heap.machine_word_of(object)
}

/// `step`'s `InitializeSlot` of the word `value` into the own slot
/// `own_index`.
fn initialize_slot(mutator: &mut Mutator<'_>, value: u64, own_index: u32) -> u64 {
    let value = mutator.heap.machine_value(value);
    let receiver = mutator.heap.machine_leaf_operand(0);
    let entered_level = mutator.heap.machine_leaf_level(1);
    let field = mutator.heap.level_slot_base(entered_level) + own_index as usize;
    match initialize_checked_slot(mutator, receiver, field, value) {
        Ok(()) => DONE,
        Err(_) => REFUSED,
    }
}

/// `step`'s `AllocateInstance` of the class object whose word is
/// `receiver`.
fn allocate_instance(mutator: &mut Mutator<'_>, receiver: u64) -> u64 {
    let receiver = mutator.heap.machine_value(receiver);
    mutator
        .allocate_instance(receiver)
        .map_or(Word::NO_VALUE_BITS, |instance| {
            mutator.heap.machine_word_of(instance)
        })
}

/// `step`'s `CheckAppliedClause` in code whose current class is the word
/// `current_class`, `nil` where it has none.
fn check_applied_clause(
    mutator: &mut Mutator<'_>,
    current_class: u64,
    steps: u16,
    selector: crate::Symbol,
) -> u64 {
    let verified = mutator
        .heap
        .machine_value(current_class)
        .as_object()
        .is_some_and(|class| mutator.clause_verified(class, steps, selector));
    if verified { DONE } else { REFUSED }
}

/// `step`'s `LoadEnclosingObject` of a body-less declaration's own code,
/// `depth` levels out from the receiver whose word is `receiver`.
fn load_enclosing_object(mutator: &mut Mutator<'_>, receiver: u64, depth: u16) -> u64 {
    let receiver = mutator.heap.machine_value(receiver);
    let current_class = mutator.heap.machine_leaf_operand(0).as_object();
    let enclosing = declaration_enclosing_object(&mutator.heap, receiver, current_class, depth);
    mutator.heap.machine_word_of(enclosing)
}

/// `step`'s `MakeFuture` of the operand whose word is `operand`.
#[inline(always)]
fn make_future(mutator: &mut Mutator<'_>, operand: u64) -> u64 {
    let operand = mutator.heap.machine_value(operand);
    future_of(mutator, operand).map_or(Word::NO_VALUE_BITS, |future| {
        mutator.heap.machine_word_of(future)
    })
}

/// `Leaf::OwnSlots`: the cold half of `check_own_slots`
/// (`interpreter::locals`) for an own-slot instruction whose receiver is
/// `arguments[0]` and whose frame was entered at the level handed over in
/// the machine words, the instruction and its body named as for `step`:
/// answers the word of the receiver's guard where the receiver, an object,
/// still has the slots of that level, for the template to record in the
/// frame, so that the accesses after it take the hot path. A receiver
/// without the level, an immediate -- whose own-slot access the interpreter
/// answers without a field -- and an object whose guard is `NONE`, which
/// the hot path never matches, answer `Word::NO_VALUE_BITS`, so that the
/// exit after the call re-executes the instruction and the interpreter
/// raises the error or answers as it does. Changes nothing.
fn own_slots(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [receiver, ..] = arguments;
    let receiver = mutator.heap.machine_value(receiver);
    let entered_level = mutator.heap.machine_leaf_level(0);
    // A receiver whose guard is `NONE` would take the cold check again at
    // the template's second compare, which never holds for it, and again.
    guard_at_entered_level(&mutator.heap, receiver, entered_level)
        .filter(|guard| *guard != DispatchId::NONE)
        .map_or(Word::NO_VALUE_BITS, Heap::machine_guard_word)
}

/// The initializer leaf, which an initializer invocation's template calls
/// (`jit::sends::initialize`): decides the instruction at `arguments[1]`,
/// the program counter, of the body `arguments[2]`, an address inside it,
/// names, as for `step` -- `InitializeInstance`, `InitializeSuperclass` or
/// `InitializeAppliedLevel` -- through the interpreter's own decision, the
/// one `vm.rs`'s arm hands `send`, and acts on nothing. `arguments[0]` is
/// none (`LeafArgument::Unread`). The instance and
/// the class object the decision starts from -- the factory's receiver, or
/// the current class, `nil` where there is none -- are handed over in the
/// machine words (`MachineWord::LeafOperand`); of the
/// arguments, which the template placed in the callee's slots, a decision
/// asks the count alone, and the leaf reads no word of a frame. For a body to
/// run, it counts the callee's entry as the miss leaf does, compiling and
/// installing it at its second (`jit::note_entry_by_call`), and answers its
/// machine entry, the receiver, the level and the body's kind handed over in
/// the machine words (`Heap::hand_machine_initializer`); for a decision that
/// runs no code, the stub answering its receiver, the instance handed over as
/// the receiver; for a body without machine code the stub that refuses the
/// call, so that the interpreter runs it above the caller; and 0, having
/// handed nothing over, for an error and a body taking other arguments than
/// the template placed, so that the exit after the call re-executes the
/// instruction and the interpreter raises the error or pushes the body.
fn initializer(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [_, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let address = materialize::return_address_of(code_address);
    let Some(installed) = mutator.jit.body_at_code_address(address) else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    let running = mutator.jit.running_at(&installed, address);
    let InitializerDecision {
        decided,
        placed,
        slot,
    } = decide_initializer(mutator, &running, program_counter);
    match decided {
        Ok(Step::Value(instance)) => {
            mutator.heap.hand_machine_receiver(instance);
            mutator.jit.receiver_stub_address()
        }
        Ok(Step::Initializer {
            receiver,
            level,
            arguments,
            body,
            code,
        }) => {
            // A passed level's initializer takes no arguments, whatever the
            // invocation placed: its frame lies on the slots all the same,
            // where the interpreter's push lays it above the sender's
            // window, as it lays every activation that does not take the
            // send's own arguments (`Mutator::push_step_placed`). The two
            // places cannot be told apart: an invocation's slots and the
            // registers above them are scratch of its one statement,
            // allocated afresh for the slots and then the destination
            // (`compiler::lower`'s clauses of a full initializer), so the
            // sender reads none of them after the invocation but the
            // destination, which it writes first; and the leftover analysis
            // taints every register from the slots' first on after an
            // invocation (`leftovers::taint_start`), so that the decoder
            // refuses a body that reads one and the collector's pre-pass
            // drops what the header leaves there -- the instance, its
            // level, a frame object the initializer reified -- as it drops
            // the arguments the interpreter's push leaves there.
            let taken = match &arguments {
                StepArguments::Send => placed,
                StepArguments::Owned(values) if values.is_empty() => 0,
                StepArguments::Owned(_) | StepArguments::ControlFlow => return 0,
            };
            if taken != code.argument_count {
                return 0;
            }
            let base = mutator.feedback_base_for(&code);
            let literal_base = mutator.heap.literal_base(&code);
            jit::note_entry_by_call(&mut mutator.jit, &code, base, literal_base, None);
            jit::after_compile_trigger_in_leaf(mutator);
            let address = jit::machine_entry_address(&mutator.jit, &code, base, None);
            let entered = |entry: &u64| !mutator.jit.refuses_for_stress(code_address, *entry);
            let Some(address) = address.filter(entered) else {
                return called_interpreted(mutator, receiver);
            };
            // The body may have been compiled since its cell was written:
            // the next invocation then calls it from the cell.
            if let Some(index) = slot.index() {
                mutator.caches.refresh_initializer_cell(index, &mutator.jit);
            }
            // The verification of the body's run of `CheckAppliedClause`,
            // decided afresh at every leaf invocation, a record's hit
            // included: `Step` does not carry the record's bit, and the
            // leaf's path is the cold one (`dispatch.md`, "The initializer
            // cell").
            let clauses_verified =
                matches!(body, crate::interpreter::instantiate::InitializerBody::Full)
                    && mutator.clauses_verified(level, &code);
            mutator
                .heap
                .hand_machine_initializer(receiver, level, body, clauses_verified);
            address
        }
        _ => 0,
    }
}

/// The answer of a leaf that decided a call of a body without machine code on
/// `receiver`: the stub that refuses the call, so that the interpreter runs the
/// body above the caller (`interpreted_calls`).
#[cold]
#[inline(never)]
fn called_interpreted<'gc>(mutator: &mut Mutator<'gc>, receiver: Value<'gc>) -> u64 {
    mutator.heap.hand_machine_receiver(receiver);
    mutator.jit.refusing_stub_address()
}

/// What an initializer invocation comes to (`decide_initializer`).
pub(super) struct InitializerDecision<'gc> {
    pub(super) decided: Result<Step<'gc>, Signal<'gc>>,
    /// How many arguments the template placed for it.
    placed: u16,
    slot: FeedbackSlot,
}

/// Decides the initializer invocation at `program_counter` of the code
/// `running`, through the interpreter's own decision, on the instance and the
/// class object handed over in the machine words. Acts on nothing.
#[inline(always)]
pub(super) fn decide_initializer<'gc>(
    mutator: &mut Mutator<'gc>,
    running: &RunningCode,
    program_counter: u32,
) -> InitializerDecision<'gc> {
    let instruction = running.code.instruction(program_counter as usize);
    let (Some(call_site), Some(placement)) = (
        instruction.feedback_site(),
        jit::sends::call_slots(&running.code, program_counter),
    ) else {
        unreachable!("internal: the initializer leaf is handed {instruction:?}");
    };
    let placed = placement.argument_count;
    let argument_count = usize::from(placed);
    let instance = mutator.heap.machine_leaf_operand(0);
    let class = mutator.heap.machine_leaf_operand(1);
    // The cell machine code read before it called the leaf, which the
    // decision fills or reads as the interpreter's does.
    let slot = FeedbackSlot {
        feedback_base: running.feedback_base,
        family_size: running.code.family_size,
        call_site,
    };
    let decided = match instruction {
        Instruction::InitializeInstance { .. } => {
            mutator.initialize_instance(class, instance, argument_count, slot)
        }
        Instruction::InitializeSuperclass {
            steps, selector, ..
        } => mutator.decide_superclass_initializer_cached(
            (instance, class.as_object()),
            steps,
            selector,
            argument_count,
            slot,
        ),
        Instruction::InitializeAppliedLevel { steps, .. } => mutator
            .decide_applied_level_initializer_cached(
                (instance, class.as_object()),
                steps,
                argument_count,
                slot,
            ),
        other => unreachable!("internal: the initializer leaf is handed {other:?}"),
    };
    InitializerDecision {
        decided,
        placed,
        slot,
    }
}

/// The forcing leaf, which `ResolveFuture`'s template calls for a future
/// it does not see through inline (`jit::closures::resolve_future`):
/// decides the instruction whose operand is `arguments[0]` as the
/// interpreter's `vm::resolve_future` does (`Mutator::forcing`), and acts
/// on nothing; the program counter and the address in the code after it
/// name the instruction to the profile alone (`counting`). For the
/// future's `resolve`, it counts the callee's entry as
/// the miss leaf does, compiling and installing it at its second
/// (`jit::note_entry_by_call`), and answers its machine entry, the future
/// and its class handed over in the machine words as the callee's
/// receiver and current class (`Heap::hand_machine_callee`); for a value
/// the decision answers, the stub answering its receiver, the value
/// handed over as the receiver; and for a `resolve` without machine code the
/// stub that refuses the call, so that the interpreter runs it above the
/// caller.
fn forcing(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [operand, _, code_address] = arguments;
    let value = mutator.heap.machine_value(operand);
    let decided = match mutator.as_future(value) {
        Some(future) => mutator.forcing(future),
        None => Step::Value(value),
    };
    match decided {
        Step::Value(value) => {
            mutator.heap.hand_machine_receiver(value);
            mutator.jit.receiver_stub_address()
        }
        Step::Method {
            receiver,
            method,
            defining_class,
            ..
        } => {
            let base = mutator.feedback_base_for(&method.code);
            let literal_base = mutator.heap.literal_base(&method.code);
            jit::note_entry_by_call(
                &mut mutator.jit,
                &method.code,
                base,
                literal_base,
                Some(&method),
            );
            jit::after_compile_trigger_in_leaf(mutator);
            let key = jit::entry_key(&mutator.heap, &method.code, receiver, Some(defining_class));
            let address = jit::machine_entry_address(&mutator.jit, &method.code, base, key);
            let entered = |entry: &u64| !mutator.jit.refuses_for_stress(code_address, *entry);
            let Some(address) = address.filter(entered) else {
                return called_interpreted(mutator, receiver);
            };
            mutator.heap.hand_machine_callee(receiver, defining_class);
            address
        }
        _ => unreachable!("internal: a forcing answers a value or its resolve"),
    }
}

/// The miss leaf, which the miss stub calls for a send whose call reached
/// it: the callee's register 0 at `arguments[0]`, where the send's frame
/// register points, the send's return address `arguments[1]`, which
/// names the send, and its receiver handed over in the machine words
/// (`sending`). Decides the send as the interpreter's miss does, filling
/// its cache, without acting on it
/// (`inline_cache::decide_at`), and answers the callee's machine entry to
/// jump to -- compiling the callee first if it is due -- or 0, at which the
/// stub refuses the call so that the interpreter runs the send.
fn miss(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let (answer, _) = decide_miss::<false>(mutator, arguments);
    refused_for_stress(mutator, arguments[1], answer).address()
}

/// `answer`, or the refusal of a call the stress mode `INTERPRET_CALLEES` has
/// the interpreter run (`JitState::refuses_for_stress`).
#[inline(always)]
fn refused_for_stress(
    mutator: &Mutator<'_>,
    return_address: u64,
    answer: MissAnswer,
) -> MissAnswer {
    if cfg!(debug_assertions)
        && let MissAnswer::Enter(entry) | MissAnswer::EnterStub(entry) = answer
        && mutator.jit.refuses_for_stress(return_address, entry)
    {
        return MissAnswer::Refuse(crate::trace_events::MissOutcome::RefusedNoMachineEntry);
    }
    answer
}

/// The miss leaf's decision, and the receiver's dispatch id in the
/// counting copy (`counting_miss`). Inline into both, so that the plain
/// leaf keeps the decision inline as its only copy would.
#[inline(always)]
fn decide_miss<const COUNTING: bool>(
    mutator: &mut Mutator<'_>,
    arguments: [u64; 3],
) -> (MissAnswer, Option<DispatchId>) {
    let [callee_address, return_address, _] = arguments;
    mutator.jit.statistics.miss_leaf_calls += 1;
    // Where the call is refused, by this answer, no cell named its callee.
    mutator.jit.block.set(BlockWord::RefusedCell.index(), 0);
    let facts = sending(mutator, callee_address, return_address);
    inline_cache::decide_at::<COUNTING>(mutator, &facts)
}

/// The leaf stub's leaf (`targets::assemble_accessor_stubs`), which a send
/// whose cell names the leaf stub calls: the callee's register 0 at
/// `arguments[0]`, the send's slots, the send's return address
/// `arguments[1]`, which names the send (`sending`), as the miss leaf's
/// do, and `arguments[2]`, the address of the send's site's
/// own cell when the send hit it directly, a block's cell or a global
/// row when a stub found the entry, 0 after the miss leaf
/// (`Roles::send_cells`), its receiver handed over in the machine words.
/// Runs the target the send's cell recorded as the interpreter's `act` runs it
/// and answers its value, or `Word::NO_VALUE_BITS`, at which the stub refuses
/// the call with nothing changed, so that the interpreter runs the send: a
/// slot accessor its site's own cell records straight from the entry
/// (`InlineCaches::site_slot_hit`), every other target as the send's decision
/// finds it (`inline_cache::act_at`).
fn act(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [callee_address, return_address, cell_address] = arguments;
    mutator.jit.statistics.act_leaf_calls += 1;
    if let Some(answer) = act_on_a_site_slot(mutator, callee_address, cell_address) {
        return answer;
    }
    let facts = sending(mutator, callee_address, return_address);
    let count = register_number(facts.send.argument_count);
    let mut room = PlacedArguments::room();
    let Some(values) = room.read(&mutator.heap, callee_address, count) else {
        return Word::NO_VALUE_BITS;
    };
    let answer = inline_cache::act_at(mutator, &facts, Arguments::Values(&values));
    room.release();
    answer.map_or(Word::NO_VALUE_BITS, |value| {
        mutator.heap.machine_word_of(value)
    })
}

/// `act` for a slot accessor the send's site's own cell recorded: the
/// accessor run on the receiver handed over in the machine words and, for
/// a setter, the value in the send's one slot, at `callee_address`, as
/// `act` runs it -- its guard's check for a private or `super` one
/// included (`Mutator::slot_for_machine_code`) -- without a frame for the
/// sender, a look at the send or a decision of it. `None` for any other
/// hit.
fn act_on_a_site_slot(
    mutator: &mut Mutator<'_>,
    callee_address: u64,
    cell_address: u64,
) -> Option<u64> {
    let resolved = mutator.caches.site_slot_hit(cell_address)?;
    let receiver = mutator.heap.machine_callee_receiver();
    let setter = matches!(
        resolved,
        crate::interpreter::resolve::Resolved::Slot {
            kind: crate::mixin::AccessorKind::Setter,
            ..
        }
    );
    // A getter's call places no argument, so its slot is read only for a
    // setter's.
    let slot;
    let given: &[Value<'_>] = if setter {
        let Some(value) = mutator.heap.machine_frame_value(callee_address, 0) else {
            return Some(Word::NO_VALUE_BITS);
        };
        slot = [value];
        &slot
    } else {
        &[]
    };
    let answer = match mutator.slot_for_machine_code(&resolved, receiver, Arguments::Values(&given))
    {
        Some(value) => {
            mutator.jit.statistics.site_slot_hits += 1;
            mutator.heap.machine_word_of(value)
        }
        None => Word::NO_VALUE_BITS,
    };
    Some(answer)
}

/// The mirror method stub's leaf (`targets::assemble_accessor_stubs`),
/// which a send whose cell names the stub of mirror row `arguments[1]`
/// calls: the callee's register 0 at `arguments[0]`, the send's slots,
/// and the send's return address `arguments[2]`, which names the send, its
/// receiver handed over in the machine words. Runs the row's leaf as
/// `Mutator::act_for_machine_code` runs a method whose fast path it is
/// (`mirror::execute_method_for_machine_code`) and answers its value, or
/// `Word::NO_VALUE_BITS` for a decline, an error or anything else, having
/// changed nothing, so that the stub refuses the call and the interpreter
/// runs the send -- but for `Array new:` of a case its inlined allocation
/// does not take, which sets the site's declined bit. Its own leaf rather than
/// the leaf stub's, since the cell already decided the target: nothing of the
/// send's lookup is made again.
fn mirror_method(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [callee_address, row, return_address] = arguments;
    mutator.jit.statistics.act_leaf_calls += 1;
    let Some(site) = mutator.jit.call_site(return_address) else {
        unreachable!("internal: a send's call returns into an installed body");
    };
    let Ok(row) = u16::try_from(row) else {
        unreachable!("internal: a mirror row is numbered in 16 bits");
    };
    let row = MirrorPrimitive::from_index(row);
    let receiver = mutator.heap.machine_callee_receiver();
    let mut room = PlacedArguments::room();
    let Some(values) = room.read(&mutator.heap, callee_address, site.argument_count) else {
        return Word::NO_VALUE_BITS;
    };
    let given = Arguments::Values(&values);
    let answer = if mirror_entry(row).primitive
        == Primitive::Collection(CollectionPrimitive::Allocate)
    {
        // The row stub's fallback is a cold path that decides an `Array
        // new:`: a case the inlined allocation does not take is recorded
        // at the send, in the code of the scope that makes it. Its own
        // allocation, which records nothing again: the interpreter's leaf
        // records at the top activation's send.
        if collections::allocation_declines_inline(&mutator.heap, receiver, values.first().copied())
        {
            note_declined_at_return(mutator, return_address, site.program_counter as usize);
        }
        match collections::allocate_for_machine_code(mutator, receiver, site.selector, given) {
            Some(Ok(value)) => Some(value),
            _ => None,
        }
    } else {
        mirror::execute_method_for_machine_code(mutator, row, receiver, site.selector, given)
    };
    room.release();
    answer.map_or(Word::NO_VALUE_BITS, |value| {
        mutator.heap.machine_word_of(value)
    })
}

/// How many arguments a leaf that runs a call's target holds beside its
/// own frame's words; more are collected in a vector.
const FEW_ARGUMENTS: usize = 4;

/// The arguments of a call machine code makes, read off the words they lie
/// in -- its callee's slots, where the call placed them, or, for a mirror
/// send, wherever its template says: what a leaf runs a target on, without
/// a frame of the sender. No leaf collects, so that they stay what the words
/// hold. The leaf keeps the room for them and they are read into it
/// (`read`), never answered by value: moved, each word just stored would be
/// loaded back in pairs, which no store forwards.
pub(super) struct PlacedArguments<'gc> {
    few: [Value<'gc>; FEW_ARGUMENTS],
    /// All of them, where they are more than `few` holds. Released by
    /// `release`, not by a drop: one would give every leaf a frame that
    /// releases the vector if the target panics, whose words the leaf then
    /// keeps in memory at every call, for a vector hardly any call has. A
    /// panic leaks it, and ends the process.
    many: ManuallyDrop<Vec<Value<'gc>>>,
}

impl<'gc> PlacedArguments<'gc> {
    pub(super) fn room() -> PlacedArguments<'gc> {
        PlacedArguments {
            few: [Value::nil(); FEW_ARGUMENTS],
            many: ManuallyDrop::new(Vec::new()),
        }
    }

    /// The `count` arguments from the word at `address` on, each next one
    /// the word below, or `None` where
    /// they do not lie in the activation stack.
    #[inline(always)]
    pub(super) fn read(
        &mut self,
        heap: &Heap<'gc>,
        address: u64,
        count: u16,
    ) -> Option<&[Value<'gc>]> {
        let Some(few) = self.few.get_mut(..usize::from(count)) else {
            read_many(&mut self.many, heap, address, count)?;
            return Some(&self.many);
        };
        for (position, value) in (0..count).zip(&mut *few) {
            *value = heap.machine_frame_value(address, position)?;
        }
        Some(few)
    }

    /// Releases what `read` collected, once the target has run.
    #[inline(always)]
    pub(super) fn release(self) {
        if self.many.capacity() > 0 {
            release_many(self.many);
        }
    }
}

/// `PlacedArguments::release` of a vector.
#[cold]
#[inline(never)]
fn release_many(many: ManuallyDrop<Vec<Value<'_>>>) {
    drop(ManuallyDrop::into_inner(many));
}

/// `PlacedArguments::read` of more arguments than a leaf holds itself, into
/// `many`, where the leaf keeps them: answered by value, the vector would be
/// loaded back wide from words of the leaf's frame that other paths of it store
/// narrow (`cargo xtask gates codegen`).
#[cold]
#[inline(never)]
fn read_many<'gc>(
    many: &mut Vec<Value<'gc>>,
    heap: &Heap<'gc>,
    address: u64,
    count: u16,
) -> Option<()> {
    many.reserve_exact(usize::from(count));
    for position in 0..count {
        many.push(heap.machine_frame_value(address, position)?);
    }
    Some(())
}

/// Records that the inlined allocation declined at the send at
/// `program_counter` of the code the call that returns to `return_address`
/// is in. Out of line, so that the leaf that found it so pays nothing for
/// finding that code on every other call.
#[cold]
#[inline(never)]
fn note_declined_at_return(mutator: &mut Mutator<'_>, return_address: u64, program_counter: usize) {
    let address = materialize::return_address_of(return_address);
    let installed = installed_at_return(mutator, address);
    let running = mutator.jit.running_at(&installed, address);
    inline_cache::note_declined_send(
        mutator,
        &running.code,
        running.feedback_base,
        program_counter,
    );
}

/// The body the call that returns to `address` is in. The code the call
/// stands in (`JitState::running_at`) is not answered beside it: the pair
/// was put together on the stack out of narrower words and read back in
/// wider ones, which stalls: 5 of the 120 ns a send decided by a leaf takes.
#[inline(always)]
fn installed_at_return(mutator: &Mutator<'_>, address: usize) -> Installed {
    let Some(installed) = mutator.jit.body_of(address) else {
        unreachable!("internal: a send's call returns into an installed body");
    };
    installed
}

/// What the send whose call returns to `return_address`, its callee's
/// register 0 at `callee_address`, is decided by: the code it is in, an
/// inlined scope's own among them, found by the address; its receiver,
/// which the stub handed over in the machine words; and for a lexical or a
/// `super` send the current class of that code
/// (`materialize::current_class_at`), which only a send no cell or stub
/// decided needs in Rust. Reads no operand of the send and writes nothing.
#[inline(always)]
fn sending<'gc>(
    mutator: &mut Mutator<'gc>,
    callee_address: u64,
    return_address: u64,
) -> SendFacts<'gc> {
    let facts = unrecorded_send(mutator, callee_address, return_address);
    #[cfg(test)]
    super::inlining_tests::record_leaf_send(mutator, return_address, facts.send.selector);
    facts
}

/// `sending` for a send a leaf was called for before.
#[inline(always)]
pub(super) fn unrecorded_send<'gc>(
    mutator: &mut Mutator<'gc>,
    callee_address: u64,
    return_address: u64,
) -> SendFacts<'gc> {
    let address = materialize::return_address_of(return_address);
    let Some(call) = mutator.jit.return_call(address) else {
        unreachable!("internal: a send's call returns into an installed body");
    };
    let Some(installed) = mutator.jit.returned_into(&call) else {
        unreachable!("internal: a send's call returns into a body that lives");
    };
    let program_counter = call.program_counter;
    let running = mutator.jit.running_at(&installed, address);
    let Some(send) = running.code.cached_send(program_counter as usize) else {
        unreachable!("internal: only a cached send calls through its cell");
    };
    let current_class = match send.kind {
        CachedSendKind::Public { .. } => None,
        CachedSendKind::Lexical { .. } | CachedSendKind::Super => {
            let Some(callee) = mutator.heap.position_of_machine_address(callee_address) else {
                unreachable!("internal: a send's slots lie in the activation stack");
            };
            // Nothing entered a callee yet, so none is shifted past them.
            let sender = materialize::caller_of(callee, false, &call);
            materialize::current_class_at(mutator, (&installed, &running), address, sender)
        }
    };
    SendFacts {
        code: running.code,
        feedback_base: running.feedback_base,
        send,
        receiver: mutator.heap.machine_callee_receiver(),
        current_class,
    }
}

/// The leaf of a `SendMirror` of a leaf-safe row: the instruction at
/// `arguments[1]`, the program counter, of the body `arguments[2]`, an
/// address inside it, names, as for `step`, run as the interpreter's
/// `vm::send_mirror` runs it (`mirror::send_inlined_for_machine_code`): on
/// the mirror and the subject, handed over in the machine words, and the
/// arguments, which lie one after another from the address `arguments[0]`
/// on. Answers the leaf's value, `Word::ROW_DECLINED_BITS` when the leaf
/// declined, so that the code goes on at the failure block, and
/// `Word::NO_VALUE_BITS` for anything else, so that the exit after the call
/// re-executes the instruction and the interpreter runs it. Writes no word
/// of a frame.
fn mirror(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [arguments_address, program_counter, code_address] = arguments;
    let Ok(program_counter) = usize::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let Some(code) = mutator.jit.code_at_address(code_address) else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    let (primitive, count) = mirror_send(&code, program_counter);
    let mirror = mutator.heap.machine_leaf_operand(0);
    let subject = mutator.heap.machine_leaf_operand(1);
    let mut room = PlacedArguments::room();
    let Some(values) = room.read(&mutator.heap, arguments_address, count) else {
        return Word::NO_VALUE_BITS;
    };
    let given = Arguments::Values(&values);
    let answer = mirror::send_inlined_for_machine_code(mutator, primitive, mirror, subject, given);
    room.release();
    match answer {
        MachineMirrorAnswer::Value(value) => mutator.heap.machine_word_of(value),
        MachineMirrorAnswer::Failed => Word::ROW_DECLINED_BITS,
        MachineMirrorAnswer::Exit => Word::NO_VALUE_BITS,
    }
}

/// The allocation leaf, which a template's slow path calls when the
/// inline bump found eden's cursor at its limit
/// (`MacroAssembler::bump_allocate`): places an object of `arguments[0]`
/// words after its header, its header word `arguments[1]` and its class
/// word `arguments[2]`, as the interpreter's cold path places one
/// (`Heap::allocate_for_machine_code`) -- in eden up to its end, asking
/// for the scavenge, or old and remembered once eden is spent -- and
/// answers its word, for the template to fill its fields. It never
/// collects: a scavenge it asks for runs at the next poll's exit, as the
/// interpreter's runs at its next safepoint.
fn allocate(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [word_count, header, class_word] = arguments;
    mutator
        .heap
        .allocate_for_machine_code(word_count, header, class_word)
}

/// The write barrier's leaf (`MacroAssembler::store_with_barrier`),
/// which a store calls only once it has found that the old object whose
/// word is `arguments[0]` came to name a young one and is not remembered
/// yet: adds it to the remembered set as the interpreter's barrier does
/// (`Heap::remember`), asking for the scavenge that tenures everything
/// once the set is past its limit, which runs at the next poll's exit.
/// Answers the holder's word again, so that the store finds its holder
/// where it left it on either path: a setter answers it.
fn remember(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [holder_word, _, _] = arguments;
    mutator.heap.remember_for_machine_code(holder_word);
    holder_word
}

/// The growth leaf, which a prologue (`jit::sends::prologue`) and an
/// `InitializeInstance`'s placement call when the frame they push ends
/// past the ordinary end, `arguments[0]` the address of the first word
/// past it: makes the room the interpreter's push would make
/// (`Heap::grow_stack_for_machine_push`) -- the pages committed, or an
/// ordinary end below the committed one, which a collection's band set
/// (`FrameStack::shrink`), raised -- and answers `DONE`, so that the push
/// goes on in machine code; `REFUSED` where the ordinary room cannot hold
/// the frame, having changed nothing, so that the call is refused as
/// before and the interpreter raises the overflow. It runs no Newspeak
/// code, cannot collect, reads no activation and pushes none: only the
/// stack's committed pages and its ordinary end -- with the machine word
/// machine code compares a push with -- change.
fn grow_stack(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [end, _, _] = arguments;
    if mutator.heap.grow_stack_for_machine_push(end) {
        mutator.jit.statistics.stack_growths += 1;
        DONE
    } else {
        mutator.jit.statistics.stack_growth_refusals += 1;
        REFUSED
    }
}

/// The twin leaf, which a lean body's transfer calls while the data word
/// naming the twin's code is 0 (`jit::closures::transfer_to_twin`): compiles the
/// twin of the body `arguments[0]`, an address inside it, names -- the
/// same instructions compiled to reify their frame -- installs it and
/// writes every transfer word of the lean body (`jit::compile_twin_at`).
/// Answers `DONE`, and `REFUSED` for a zone too full for it, which asks
/// for a compaction as any compile that finds no room does, so that the
/// exit after the call hands the `MakeClosure` to the interpreter. It runs
/// no Newspeak code, cannot collect and reads no frame: only the zone, the
/// installed bodies and the lean body's data words change, and no address
/// a frame or a holder keeps, since an install only appends.
fn twin(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [code_address, _, _] = arguments;
    let Ok(code_address) = usize::try_from(code_address) else {
        unreachable!("internal: an address fits the pointer width");
    };
    let compiled = jit::compile_twin_at(&mut mutator.jit, code_address);
    jit::after_compile_trigger_in_leaf(mutator);
    if compiled { DONE } else { REFUSED }
}

/// The budget leaf, which a spend of a body's optimization budget calls
/// (`MacroAssembler::spend_budget`) with the address it spent from,
/// `arguments[0]` -- the unpointed budget for a data word not pointed at
/// a row yet -- the address of the spending frame's register 0,
/// `arguments[1]`, and an address inside the body, `arguments[2]`: once
/// the row the address names ran out, parks the row and decides whether
/// an optimization is due -- none for a pair refused or a key that has
/// its copy, whose budget it arms afresh, and under the stress mode
/// `OPTIMIZE_EARLY` it records the spending frame's own request; otherwise
/// points the data word at the body's row, armed (`jit::budget_spent`). It runs
/// no Newspeak code, cannot collect, reads of a frame only its own
/// header's receiver and current class, which its call wrote, and
/// compiles nothing: only the request list, the body's rows of copies,
/// the budget table, a code id's registration and the body's data word
/// change, none of which the code that called it
/// reads before the next spend. Answers 0, and `REFUSED` when the run-out
/// asks for an optimization: the request is the run loop's to make, after
/// the exit that follows (`stubs::ExitKind::BudgetSpent`), whose walk up
/// the stack (`jit::find_recompilee`) reads activations a leaf may not.
fn budget(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    spent(mutator, arguments, Spend::BackJump)
}

/// The budget leaf for the spend at a body's entry
/// (`Spend::Entry`): `budget`'s, but that the frame stands at no loop's
/// backward jump, so that a run-out that finds the frame's copy
/// installed asks for no switch into it, which only a backward jump
/// makes (`jit::budget_spent`).
fn entry_budget(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    spent(mutator, arguments, Spend::Entry)
}

/// The budget leaves' one body, for a spend that stands where `spend`
/// says.
fn spent(mutator: &mut Mutator<'_>, arguments: [u64; 3], spend: Spend) -> u64 {
    let [spent_from, frame_address, code_address] = arguments;
    let Ok(code_address) = usize::try_from(code_address) else {
        unreachable!("internal: an address fits the pointer width");
    };
    if jit::budget_spent(mutator, spent_from, frame_address, code_address, spend) {
        REFUSED
    } else {
        DONE
    }
}

/// The divorce leaf, which the return of code that reifies its frame calls
/// (`jit::sends::return_from`) for a reified frame whose flags say it retains
/// its registers: the frame whose register 0 machine code holds at
/// `arguments[0]`, returning from the body `arguments[2]`, an address inside
/// it, names, divorced as its pop divorces it -- its registers kept in its
/// frame object's own fields or in an `Array` made here, the object remembered
/// when it is old and now names a young one (`Heap::divorce_compiled`). Beside
/// the cut the one leaf that takes a frame rather than operands: every register
/// is one. It cannot fail: answers 0.
fn divorce(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, _, code_address] = arguments;
    let Some(installed) = mutator
        .jit
        .body_at_code_address(materialize::return_address_of(code_address))
    else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    let heap = &mut mutator.heap;
    let Some(register_base) = heap.position_of_machine_address(frame_address) else {
        unreachable!("internal: a frame's registers lie in the stack");
    };
    let header = register_base.header(installed.code.argument_count);
    materialize::divorce_machine_frame(heap, header, &installed, None);
    DONE
}

/// The closure site leaf, which a `MakeClosure`'s template calls when its
/// site records another epoch of the code table than the heap's
/// (`jit::closures`): the site at address `arguments[0]`, among the data
/// words of the body `arguments[2]` names, of the `MakeClosure` at
/// `arguments[1]`, the program counter, written afresh through the zone's
/// writer with the code ids of the body and of the block in the heap's
/// current epoch, which registers each body that has none. It reads and
/// writes no frame, and cannot fail: answers 0.
fn closure_site(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [site_address, program_counter, code_address] = arguments;
    jit::closures::refill_site(mutator, site_address, program_counter, code_address);
    DONE
}

/// The outer-local site leaf, which a `LoadOuterLocal`'s or a
/// `StoreOuterLocal`'s template calls when the divorced frame object it
/// reached, `arguments[1]`, names another code id than its site records,
/// or the site another epoch of the code table than the heap's
/// (`jit::closures`): the site at address `arguments[0]`, among the data
/// words of the body `arguments[2]` names, written afresh through the
/// zone's writer with the heap's epoch, the frame's code id word and the
/// argument count of the body it names. It reads a frame object, no
/// activation, writes no frame, and cannot fail: answers 0.
fn outer_local_site(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [site_address, frame_word, code_address] = arguments;
    jit::closures::refill_outer_site(mutator, site_address, frame_word, code_address);
    DONE
}

/// The outer-local leaf, which a `LoadOuterLocal`'s or a
/// `StoreOuterLocal`'s template calls when the married field of the frame
/// object it reached, `arguments[0]`, names a row of the heap's side table:
/// the activation has not returned, and its registers are off the stack. It
/// reads the register `arguments[1]` names or stores the word `arguments[2]`
/// in it, through the write barrier, and answers the word
/// (`jit::closures::access_outer_local`). It cannot fail.
fn outer_local(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_word, accessed, value] = arguments;
    jit::closures::access_outer_local(mutator, frame_word, accessed, value)
}

/// The exit stub's call for each compiled frame its walk found, outermost
/// first (`materialize::materialize_frame`).
fn materialize_frame(mutator: &mut Mutator<'_>, _arguments: [u64; 3]) -> u64 {
    materialize::materialize_frame(mutator);
    0
}

/// The cut stub's call for each further step of the cut's walk
/// (`cut::cut_frame`).
fn cut_frame(mutator: &mut Mutator<'_>, _arguments: [u64; 3]) -> u64 {
    super::cut::cut_frame(mutator)
}

/// The exit stub's walk from the frame register, `arguments[0]`
/// (`materialize::walk_exit`).
fn walk_exit(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, _, _] = arguments;
    materialize::walk_exit(mutator, frame_address)
}

/// The exit stub's question whether the frames stand: below the unwind a row
/// they called ended in (`operations::leaves_for_the_unwind`), below the
/// activation one pushed (`interpreted_calls::leaves_for_the_pushed`), below a
/// callee without machine code that they called, pushed here for the
/// interpreter (`interpreted_calls::call`), or through the safepoint the exit
/// asks for (`standing::stands`).
fn stands(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, kind, code_address] = arguments;
    if super::operations::leaves_for_the_unwind(mutator)
        || super::interpreted_calls::leaves_for_the_pushed(mutator)
    {
        return 1;
    }
    let refused = kind == ExitKind::PushRefused as u64
        && mutator.jit.block.get(BlockWord::ExitProgramCounter.index())
            == u64::from(REFUSED_WITHOUT_MACHINE_CODE);
    if refused && super::interpreted_calls::call(mutator, frame_address) {
        return 1;
    }
    u64::from(super::standing::stands(
        mutator,
        frame_address,
        kind,
        code_address,
    ))
}

/// The exit stub's last call of its walk: the exit's code address, kind
/// and program counter (`materialize::materialize_innermost`).
fn materialize_innermost(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [code_address, kind, program_counter] = arguments;
    materialize::materialize_innermost(mutator, code_address, kind, program_counter);
    0
}
