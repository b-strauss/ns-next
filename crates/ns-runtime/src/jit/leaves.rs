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
//! and the exit's materialization of the frames machine code pushed.
//! Beside
//! them the table holds the cut's two steps (`jit::cut`), which are no
//! leaves by that rule: they read and pop the compiled frames of the
//! current stretch, as no leaf may. A
//! template or a stub names one by its index in `table` (`Leaf::index`),
//! and every call through the table is counted once
//! (`JitStatistics::leaf_calls`).

use crate::builtins::collections;
use crate::builtins::primitive::{CollectionPrimitive, MirrorPrimitive, Primitive, mirror_entry};
use crate::bytecode::{CachedSendKind, CompactInstruction, CompiledCode, Instruction};
use crate::heap::{ActivationReference, ArgumentSlots, Heap, Word, register_number};
use crate::interpreter::inline_cache::{self, MissAnswer, SendFacts};
use crate::interpreter::instantiate::{FeedbackSlot, initialize_checked_slot};
use crate::interpreter::literals::loaded_literal_object;
use crate::interpreter::locals::guard_at_entered_level;
use crate::interpreter::mirror::{self, MachineMirrorAnswer};
use crate::interpreter::sends::declaration_enclosing_object;
use crate::interpreter::{Arguments, Mutator, Step, StepArguments};
use crate::jit;
use crate::mixin::DispatchId;
use crate::trace_events::ProfileKind;
use crate::trace_events::profile::Noted;
use crate::types::Value;
use crate::vm::{argument_window, make_future_into};

use super::cut::{cut, cut_frame};
use super::macro_assembler::{LeafIndex, Spend};
use super::materialize;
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
    /// Finds the return addresses of the compiled frames an exit leaves,
    /// stepping over their raw areas (`materialize::walk_exit`).
    WalkExit = 21,
}

impl Leaf {
    /// The leaf's index in `table`, which a leaf call names.
    pub(crate) fn index(self) -> LeafIndex {
        LeafIndex(self as u32)
    }

    /// Every leaf, in index order.
    const ALL: [Leaf; 22] = [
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
    assert!(Leaf::WalkExit as usize + 1 == Leaf::ALL.len());
};

/// `leaf`, behind the count every call through the table takes
/// (`JitStatistics::leaf_calls`): a function of its own per leaf, so that
/// the count is made in one place and a new leaf cannot miss it, and a
/// constant cast, so that the table is still promoted to a static.
macro_rules! counted {
    ($leaf:ident) => {{
        fn counted(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
            mutator.jit.statistics.leaf_calls += 1;
            $leaf(mutator, arguments)
        }
        counted as ns_memory::Leaf<Mutator<'gc>>
    }};
}

/// The leaves, in `Leaf` order, each counted and handed the mutator the
/// code was entered with: one table for the process, a constant the
/// compiler promotes to a static, so that no entry builds it.
pub(crate) fn table<'gc>() -> &'gc [ns_memory::Leaf<Mutator<'gc>>; 22] {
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
pub(crate) fn counting_table<'gc>() -> &'gc [ns_memory::Leaf<Mutator<'gc>>; 22] {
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
            let primitive = send_mirror_primitive(&code, program_counter);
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
/// mirror leaf runs.
fn send_mirror_primitive(code: &CompiledCode, program_counter: usize) -> MirrorPrimitive {
    match code.slot(program_counter) {
        CompactInstruction::SendMirror { primitive, .. } => primitive,
        CompactInstruction::Wide { index } => match code.body().wide(index as usize) {
            Instruction::SendMirror { primitive, .. } => *primitive,
            other => unreachable!("internal: the mirror leaf is handed {other:?}"),
        },
        other => unreachable!("internal: the mirror leaf is handed {other:?}"),
    }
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
/// What `mirror` answers when the row's leaf declined, so that the send
/// goes on at its failure block.
pub(super) const FAILED: u64 = 2;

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
/// limit, and one of an operand that is no closure -- runs in its frame
/// instead, whose register 0 is at `arguments[0]` (`future_in_its_frame`).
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
        CompactInstruction::MakeFuture {
            destination,
            closure,
        } => future_in_its_frame(
            mutator,
            (operand, program_counter, code_address),
            u16::from(destination),
            u16::from(closure),
        ),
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
            Instruction::MakeFuture {
                destination,
                closure,
            } => future_in_its_frame(
                mutator,
                (operand, program_counter, code_address),
                *destination,
                *closure,
            ),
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

/// `step`'s `MakeFuture`, run by the interpreter's own effect function in
/// the frame whose register 0, program counter and code address `frame`
/// is (`materialize::leaf_frame`), whose registers it reads and writes.
/// Answers `DONE`, or `REFUSED` where the interpreter raises an error.
fn future_in_its_frame(
    mutator: &mut Mutator<'_>,
    (frame_address, program_counter, code_address): (u64, u32, u64),
    destination: u16,
    closure: u16,
) -> u64 {
    let frame = materialize::leaf_frame(mutator, frame_address, code_address, program_counter);
    let made = make_future_into(mutator, frame.activation, destination, closure);
    let answer = if made.is_ok() { DONE } else { REFUSED };
    materialize::release_leaf_frame(mutator, frame);
    answer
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
/// one `vm.rs`'s arm hands `send`, and acts on nothing. The instance and
/// the class object the decision starts from -- the factory's receiver, or
/// the current class, `nil` where there is none -- are handed over in the
/// machine words (`MachineWord::LeafOperand`); the arguments lie where the
/// template placed them, in the callee's slots above the register 0 at
/// `arguments[0]`, the only words of a frame the leaf reads. For a body to
/// run, it counts the callee's entry as the miss leaf does, compiling and
/// installing it at its second (`jit::note_entry_by_call`), and answers its
/// machine entry, the receiver, the level and the body's kind handed over in
/// the machine words (`Heap::hand_machine_initializer`); for a decision that
/// runs no code, the stub answering its receiver, the instance handed over as
/// the receiver; and 0, having handed nothing over, for an error, a body
/// without machine code and a body taking other arguments than the template
/// placed, so that the exit after the call re-executes the instruction and the
/// interpreter raises the error or pushes the body.
fn initializer(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let address = materialize::return_address_of(code_address);
    let Some(installed) = mutator.jit.body_at_code_address(address) else {
        unreachable!("internal: a leaf is called from an installed body");
    };
    let RunningCode {
        code,
        feedback_base,
        ..
    } = mutator.jit.running_at(&installed, address);
    let instruction = code.instruction(program_counter as usize);
    let (Some(call_site), Some(placement)) = (
        instruction.feedback_site(),
        jit::sends::call_slots(&code, program_counter),
    ) else {
        unreachable!("internal: the initializer leaf is handed {instruction:?}");
    };
    let placed = placement.argument_count;
    let callee_address = frame_address + u64::from(placement.argument_base) * 8;
    let Some(values) = PlacedArguments::read(&mutator.heap, callee_address, placed) else {
        return 0;
    };
    let values = values.as_slice();
    let arguments = Arguments::Values(&values);
    let instance = mutator.heap.machine_leaf_operand(0);
    let class = mutator.heap.machine_leaf_operand(1);
    // The cell machine code read before it called the leaf, which the
    // decision fills or reads as the interpreter's does.
    let slot = FeedbackSlot {
        feedback_base,
        family_size: code.family_size,
        call_site,
    };
    let decided = match instruction {
        Instruction::InitializeInstance { .. } => {
            mutator.initialize_instance(class, instance, arguments, slot)
        }
        Instruction::InitializeSuperclass {
            steps, selector, ..
        } => mutator.decide_superclass_initializer_cached(
            (instance, class.as_object()),
            steps,
            selector,
            arguments,
            slot,
        ),
        Instruction::InitializeAppliedLevel { steps, .. } => mutator
            .decide_applied_level_initializer_cached(
                (instance, class.as_object()),
                steps,
                arguments,
                slot,
            ),
        other => unreachable!("internal: the initializer leaf is handed {other:?}"),
    };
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
            // destination, which it writes first; the leftover analysis
            // taints every register past the slots after any send, and the
            // slots, which this callee's header covers too, are read by
            // nothing again. What the header leaves there -- the instance,
            // its level, a frame object the initializer reified -- the
            // pre-pass may trace until a later statement writes them, as it
            // traces the arguments the interpreter's push leaves there.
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
            let Some(address) = jit::machine_entry_address(&mutator.jit, &code, base, None) else {
                return 0;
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

/// The forcing leaf, which `ResolveFuture`'s template calls for a future
/// it does not see through inline (`jit::closures::resolve_future`):
/// decides the instruction at `arguments[1]`, the program counter, of the
/// frame `arguments[0]` and `arguments[2]` name, as for `step`, as the
/// interpreter's `vm::resolve_future` does (`Mutator::forcing`), and acts
/// on nothing. For the future's `resolve`, it counts the callee's entry as
/// the miss leaf does, compiling and installing it at its second
/// (`jit::note_entry_by_call`), and answers its machine entry, the future
/// and its class handed over in the machine words as the callee's
/// receiver and current class (`Heap::hand_machine_callee`); for a value
/// the decision answers, the stub answering its receiver, the value
/// handed over as the receiver; and 0, having handed nothing over, for a
/// `resolve` without machine code, so that the exit after the call
/// re-executes the instruction and the interpreter pushes it.
fn forcing(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let frame = materialize::leaf_frame(mutator, frame_address, code_address, program_counter);
    let answer = forcing_in(mutator, frame.activation, program_counter as usize);
    materialize::release_leaf_frame(mutator, frame);
    answer
}

/// `forcing`, in `activation`.
fn forcing_in(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    program_counter: usize,
) -> u64 {
    let register_base = mutator.heap.activation_register_base(activation);
    let code = mutator.heap.activation_code(activation);
    let Instruction::ResolveFuture { source, .. } = code.instruction(program_counter) else {
        unreachable!("internal: the forcing leaf is handed a ResolveFuture");
    };
    let value = mutator.heap.register(register_base, source);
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
            let Some(address) = jit::machine_entry_address(&mutator.jit, &method.code, base, key)
            else {
                return 0;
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
    decide_miss::<false>(mutator, arguments).0.address()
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
    let Some(values) = PlacedArguments::read(&mutator.heap, callee_address, count) else {
        return Word::NO_VALUE_BITS;
    };
    let values = values.as_slice();
    inline_cache::act_at(mutator, &facts, Arguments::Values(&values))
        .map_or(Word::NO_VALUE_BITS, |value| {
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
        let Some(value) = mutator.heap.machine_frame_value(callee_address) else {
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
    let Some(values) = PlacedArguments::read(&mutator.heap, callee_address, site.argument_count)
    else {
        return Word::NO_VALUE_BITS;
    };
    let values = values.as_slice();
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
            let (_, running) = running_at_return(mutator, return_address);
            inline_cache::note_declined_send(
                mutator,
                &running.code,
                running.feedback_base,
                site.program_counter as usize,
            );
        }
        collections::allocate_for_machine_code(mutator, receiver, site.selector, given)
    } else {
        mirror::execute_method_for_machine_code(mutator, row, receiver, site.selector, given)
    };
    answer.map_or(Word::NO_VALUE_BITS, |value| {
        mutator.heap.machine_word_of(value)
    })
}

/// How many arguments a leaf that runs or decides a call holds beside its
/// own frame's words; more are collected in a vector.
const FEW_ARGUMENTS: usize = 4;

/// The arguments of a call machine code makes, read off its callee's slots,
/// where the call placed them: what a leaf runs a target on or decides an
/// initializer by, without a frame of the sender. No leaf collects, so
/// that they stay what the slots hold.
struct PlacedArguments<'gc> {
    few: [Value<'gc>; FEW_ARGUMENTS],
    count: usize,
    /// All of them, where they are more than `few` holds.
    many: Vec<Value<'gc>>,
}

impl<'gc> PlacedArguments<'gc> {
    /// The `count` arguments from the callee's register 0 at
    /// `callee_address` on, or `None` where they do not lie in the
    /// activation stack.
    fn read(heap: &Heap<'gc>, callee_address: u64, count: u16) -> Option<PlacedArguments<'gc>> {
        let argument =
            |position: u16| heap.machine_frame_value(callee_address + u64::from(position) * 8);
        let mut placed = PlacedArguments {
            few: [Value::nil(); FEW_ARGUMENTS],
            count: usize::from(count),
            many: Vec::new(),
        };
        if placed.count > FEW_ARGUMENTS {
            placed.many = (0..count).map(argument).collect::<Option<_>>()?;
        } else {
            for (position, value) in (0..count).zip(&mut placed.few) {
                *value = argument(position)?;
            }
        }
        Some(placed)
    }

    fn as_slice(&self) -> &[Value<'gc>] {
        if self.count > FEW_ARGUMENTS {
            &self.many
        } else {
            &self.few[..self.count]
        }
    }
}

/// The code the call that returns to `return_address` is in, and the body
/// it is installed with.
fn running_at_return(mutator: &Mutator<'_>, return_address: u64) -> (Installed, RunningCode) {
    let address = materialize::return_address_of(return_address);
    let Some(installed) = mutator.jit.body_of(address) else {
        unreachable!("internal: a send's call returns into an installed body");
    };
    let running = mutator.jit.running_at(&installed, address);
    (installed, running)
}

/// What the send whose call returns to `return_address`, its callee's
/// register 0 at `callee_address`, is decided by: the code it is in, an
/// inlined scope's own among them, found by the address; its receiver,
/// which the stub handed over in the machine words; and for a lexical or a
/// `super` send the current class of that code
/// (`materialize::current_class_at`), which only a send no cell or stub
/// decided needs in Rust. Reads no operand of the send and writes nothing.
fn sending<'gc>(
    mutator: &mut Mutator<'gc>,
    callee_address: u64,
    return_address: u64,
) -> SendFacts<'gc> {
    let Some((sender_address, program_counter)) =
        mutator.jit.sender_of(callee_address, return_address)
    else {
        unreachable!("internal: a send's call returns into an installed body");
    };
    let (installed, running) = running_at_return(mutator, return_address);
    let Some(send) = running.code.cached_send(program_counter as usize) else {
        unreachable!("internal: only a cached send calls through its cell");
    };
    #[cfg(test)]
    super::inlining_tests::record_leaf_send(mutator, &running, program_counter, send.selector);
    let current_class = match send.kind {
        CachedSendKind::Public { .. } => None,
        CachedSendKind::Lexical { .. } | CachedSendKind::Super => materialize::current_class_at(
            mutator,
            (&installed, &running),
            return_address,
            sender_address,
        ),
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
/// `arguments[1]`, the program counter, of the frame `arguments[0]` and
/// `arguments[2]` name, as for `step`, run as the interpreter's
/// `vm::send_mirror` runs it -- its arguments placed by `argument_window`,
/// the leaf run by `mirror::send_inlined_for_machine_code` -- answering
/// `DONE` with the leaf's value in the instruction's destination,
/// `FAILED` with nothing written when the leaf declined, so that the code
/// goes on at the failure block, and `REFUSED` for anything else, the
/// destination unwritten, so that the exit after the call re-executes the
/// instruction and the interpreter runs it. Arguments that are not
/// consecutive registers are placed into the send's argument slots
/// before the row's leaf runs, as the interpreter places them, so a
/// decline or a refusal may leave those slots written: nothing reads a
/// send's slots after it but the send itself, which the interpreter
/// re-executes, so the refusal still changed nothing the program sees.
fn mirror(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let frame = materialize::leaf_frame(mutator, frame_address, code_address, program_counter);
    let answer = mirror_in(mutator, frame.activation, program_counter as usize);
    materialize::release_leaf_frame(mutator, frame);
    answer
}

/// `mirror`, in `activation`.
fn mirror_in(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    program_counter: usize,
) -> u64 {
    let register_base = mutator.heap.activation_register_base(activation);
    let code = mutator.heap.activation_code(activation);
    let body = code.body();
    let (primitive, mirror, subject, argument_base, sources, destination) =
        match code.slot(program_counter) {
            CompactInstruction::SendMirror {
                destination,
                mirror,
                subject,
                primitive,
                site,
            } => {
                let site = body.mirror_site(usize::from(site));
                (
                    primitive,
                    u16::from(mirror),
                    u16::from(subject),
                    site.argument_base(),
                    site.arguments(),
                    u16::from(destination),
                )
            }
            CompactInstruction::Wide { index } => match body.wide(index as usize) {
                Instruction::SendMirror {
                    primitive,
                    mirror_register,
                    subject_register,
                    argument_base,
                    argument_sources,
                    destination,
                    ..
                } => (
                    *primitive,
                    *mirror_register,
                    *subject_register,
                    *argument_base,
                    argument_sources.as_slice(),
                    *destination,
                ),
                other => unreachable!("internal: the mirror leaf is handed {other:?}"),
            },
            other => unreachable!("internal: the mirror leaf is handed {other:?}"),
        };
    let mirror = mutator.heap.register(register_base, mirror);
    let subject = mutator.heap.register(register_base, subject);
    let window = argument_window(mutator, register_base, argument_base, sources);
    let arguments = Arguments::Slots(ArgumentSlots::new(
        register_base,
        window,
        register_number(sources.len()),
    ));
    match mirror::send_inlined_for_machine_code(mutator, primitive, mirror, subject, arguments) {
        MachineMirrorAnswer::Value(value) => {
            mutator.heap.set_register(register_base, destination, value);
            DONE
        }
        MachineMirrorAnswer::Failed => FAILED,
        MachineMirrorAnswer::Exit => REFUSED,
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
/// past the ordinary end, `arguments[0]` bytes from the activation
/// stack's base: makes the room the interpreter's push would make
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
    let [end_bytes, _, _] = arguments;
    if mutator.heap.grow_stack_for_machine_push(end_bytes) {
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
/// its copy, whose budget it arms afresh, and under the optimize stress
/// mode it records the spending frame's own request; otherwise points
/// the data word at the body's row, armed (`jit::budget_spent`). It runs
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

/// The divorce leaf, which the return of code that reifies its frame
/// calls (`jit::sends::return_from`) for a reified frame whose flags say
/// it retains its registers: the frame whose register 0 machine code
/// holds at `arguments[0]`, returning at `arguments[1]`, the program
/// counter, of the body `arguments[2]` names, as for `step`, divorced as
/// its pop divorces it -- its registers copied into its frame object,
/// which is remembered when it is old and now holds a young value
/// (`Heap::divorce_at_machine_return`). It cannot fail: answers 0.
fn divorce(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [frame_address, program_counter, code_address] = arguments;
    let Ok(program_counter) = u32::try_from(program_counter) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let frame = materialize::leaf_frame(mutator, frame_address, code_address, program_counter);
    mutator.heap.divorce_at_machine_return(frame.activation);
    materialize::release_leaf_frame(mutator, frame);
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

/// The exit stub's call for each compiled frame its walk found, outermost
/// first (`materialize::materialize_frame`).
fn materialize_frame(mutator: &mut Mutator<'_>, _arguments: [u64; 3]) -> u64 {
    materialize::materialize_frame(mutator);
    0
}

/// The exit stub's walk from the stack pointer it left at,
/// `arguments[0]`, the exit's kind word, `arguments[1]`, with the raw
/// area's words above the kind (`materialize::walk_exit`).
fn walk_exit(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [stack_pointer, kind_word, _] = arguments;
    materialize::walk_exit(mutator, stack_pointer, kind_word)
}

/// The exit stub's last call of its walk: the exit's code address, kind
/// and program counter (`materialize::materialize_innermost`).
fn materialize_innermost(mutator: &mut Mutator<'_>, arguments: [u64; 3]) -> u64 {
    let [code_address, kind, program_counter] = arguments;
    materialize::materialize_innermost(mutator, code_address, kind, program_counter);
    0
}
