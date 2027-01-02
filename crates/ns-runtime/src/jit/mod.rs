//! The baseline JIT: machine code for a body, written against the macro
//! assembler's idioms (`macro_assembler`) and entered and left through the
//! entry and exit stubs (`stubs`), its sends finding what their cells do
//! not hold through the polymorphic and megamorphic stubs (`targets`)
//! (`docs/design/execution.md`, "The baseline JIT"). This module holds what lies around the code: the
//! slot on each body that counts its entries and names its machine code
//! (`JitSlot`), the per-interpreter state with the code zone (`JitState`),
//! the compile trigger (`note_entry`), and the run loop's one way into
//! machine code and back (`entered`).
//!
//! Everything that emits or runs machine code is compiled only where the
//! build script sets `cfg(ns_jit)` -- x64 but for macOS, and AArch64 on
//! Linux and Apple's platforms (`build.rs`); elsewhere, and in a process
//! under a strict shadow stack (`refusal`), `available` answers `false`
//! and every body stays interpreted.
#![cfg_attr(
    not(ns_jit),
    expect(
        dead_code,
        reason = "without a JIT no body is compiled, so nothing installs code or maps it"
    )
)]

pub(crate) mod arrivals;
#[cfg(ns_jit)]
pub(crate) mod baseline;
#[cfg(ns_jit)]
pub(crate) mod budgets;
#[cfg(all(test, ns_jit, debug_assertions))]
mod capturing_tests;
#[cfg(ns_jit)]
pub(crate) mod closures;
#[cfg(ns_jit)]
pub(crate) mod cut;
pub(crate) mod float_operations;
#[cfg(ns_jit)]
pub(crate) mod floats;
#[cfg(ns_jit)]
pub(crate) mod held;
#[cfg(all(test, ns_jit))]
pub(crate) mod inlining_tests;
/// Without a JIT every frame is the interpreter's.
#[cfg(not(ns_jit))]
pub(crate) mod held {
    use super::{ArrivedAbove, Passes};
    use crate::heap::walk::{MadeIn, PhysicalFrame, RunningScope, ScopeCursor, StackPosition};
    use crate::heap::{FrameReference, ObjectReference, Value};
    use crate::interpreter::Mutator;

    #[cfg_attr(
        not(debug_assertions),
        expect(
            dead_code,
            reason = "only the stress mode SUSPEND_FRAMES suspends a run"
        )
    )]
    pub(crate) fn suspend<'gc>(
        mutator: &mut Mutator<'gc>,
        floor: StackPosition,
    ) -> Option<FrameReference<'gc>> {
        #[cfg(debug_assertions)]
        crate::debugger::stepping::suspending(mutator, floor);
        mutator.heap.suspend_activations(floor)
    }

    pub(crate) fn keep_classes(_mutator: &mut Mutator<'_>) {}

    pub(crate) fn make_readable(_mutator: &mut Mutator<'_>, _frame: PhysicalFrame, _sender: bool) {}

    pub(crate) fn make_sender_readable<'gc>(_mutator: &mut Mutator<'gc>, _scope: ScopeCursor<'gc>) {
    }

    pub(crate) fn sender<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
    ) -> Option<ScopeCursor<'gc>> {
        #[cfg(debug_assertions)]
        mutator.breakpoints.count_sender_asked();
        scope.sender(&mutator.heap)
    }

    pub(crate) fn running<'gc>(
        mutator: &mut Mutator<'gc>,
        running: RunningScope,
    ) -> ScopeCursor<'gc> {
        ScopeCursor::running(&mutator.heap, running)
    }

    pub(crate) fn innermost_held(_mutator: &Mutator<'_>) -> Option<(usize, PhysicalFrame)> {
        None
    }

    pub(crate) fn read_all<'gc>(mutator: &mut Mutator<'gc>) -> Option<ScopeCursor<'gc>> {
        ScopeCursor::innermost(&mutator.heap)
    }

    pub(crate) fn uncover(_mutator: &mut Mutator<'_>, _passes: Passes) -> Option<ArrivedAbove> {
        None
    }

    pub(crate) fn with_those_on_top<'gc, Answer>(
        _mutator: &mut Mutator<'gc>,
        _asks: impl FnOnce(&mut Mutator<'gc>) -> Answer,
    ) -> Answer {
        unreachable!("internal: no compiled frame stands without a JIT")
    }

    pub(crate) fn scope_above<'gc>(
        mutator: &mut Mutator<'gc>,
        frame: FrameReference<'gc>,
    ) -> Option<ScopeCursor<'gc>> {
        let below = mutator.heap.physical_frame_of_frame(frame)?;
        let above = mutator.heap.frame_above(below)?;
        Some(ScopeCursor::running(
            &mutator.heap,
            RunningScope::own_of(above),
        ))
    }

    pub(crate) fn reified<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
    ) -> FrameReference<'gc> {
        scope.reified(&mut mutator.heap)
    }

    pub(crate) fn opened<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
    ) -> FrameReference<'gc> {
        if let Some(activation) = scope.activation() {
            mutator.heap.nil_tainted_registers(activation);
            mutator.heap.clear_compiled(activation);
        }
        scope.reified(&mut mutator.heap)
    }

    pub(crate) fn makers<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
    ) -> Vec<MadeIn<'gc>> {
        let mut inner = MadeIn::Running(scope);
        std::iter::from_fn(|| {
            inner = maker(mutator, inner)?;
            Some(inner)
        })
        .collect()
    }

    pub(crate) fn maker_of_unmade<'gc>(
        _mutator: &Mutator<'gc>,
        _scope: ScopeCursor<'gc>,
    ) -> Option<ScopeCursor<'gc>> {
        None
    }

    pub(crate) fn maker<'gc>(
        mutator: &mut Mutator<'gc>,
        inner: MadeIn<'gc>,
    ) -> Option<MadeIn<'gc>> {
        let heap = &mutator.heap;
        let captured = match inner {
            MadeIn::Running(scope) => scope.captured(heap),
            MadeIn::Returned(frame) => heap.frame_captured(frame),
        };
        captured.map(|frame| MadeIn::of_frame(heap, frame))
    }

    pub(crate) fn keep_makers_found<'gc>(_mutator: &mut Mutator<'gc>, _scope: ScopeCursor<'gc>) {}

    pub(crate) fn keep_found<'gc>(_mutator: &mut Mutator<'gc>, _scope: ScopeCursor<'gc>) {}

    pub(crate) fn called_by<'gc>(
        mutator: &mut Mutator<'gc>,
        waiting: ScopeCursor<'gc>,
        inner: ScopeCursor<'gc>,
    ) -> Option<ScopeCursor<'gc>> {
        let scopes = std::iter::successors(Some(inner), |scope| scope.sender(&mutator.heap));
        scopes
            .take_while(|scope| !scope.is_at(waiting))
            .find(|scope| (scope.sender(&mutator.heap)).is_some_and(|sender| sender.is_at(waiting)))
    }

    pub(crate) fn shown<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
        register: u16,
    ) -> Option<Value<'gc>> {
        scope.shown(&mutator.heap, register)
    }

    pub(crate) fn closure<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
    ) -> Option<ObjectReference<'gc>> {
        scope.closure(&mutator.heap)
    }

    pub(crate) fn make_reachable<'gc>(_mutator: &mut Mutator<'gc>, _frame: FrameReference<'gc>) {}

    pub(crate) fn retain_registers<'gc>(mutator: &mut Mutator<'gc>, frame: FrameReference<'gc>) {
        mutator.heap.frame_retain_registers(frame);
    }

    pub(crate) fn receiver<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) -> Value<'gc> {
        scope.receiver(&mutator.heap)
    }

    pub(crate) fn register<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
        register: u16,
    ) -> Value<'gc> {
        scope.register(&mutator.heap, register)
    }

    pub(crate) fn set_register<'gc>(
        mutator: &mut Mutator<'gc>,
        scope: ScopeCursor<'gc>,
        register: u16,
        value: Value<'gc>,
    ) {
        scope.set_register(&mut mutator.heap, register, value);
    }
}
pub(crate) mod integer_operations;
#[cfg(all(test, ns_jit, debug_assertions))]
mod interpreted_call_tests;
#[cfg(ns_jit)]
mod interpreted_calls;
#[cfg(ns_jit)]
pub(crate) mod leaves;
#[cfg(ns_jit)]
pub(crate) mod leaving;
#[cfg(all(test, ns_jit, debug_assertions))]
mod leaving_tests;
#[cfg(ns_jit)]
pub(crate) mod macro_assembler;
#[cfg(ns_jit)]
pub(crate) mod materialize;
#[cfg(all(test, ns_jit, debug_assertions))]
mod opening_tests;
#[cfg(all(test, ns_jit))]
mod operand_tests;
#[cfg(all(test, ns_jit, debug_assertions))]
mod operation_tests;
#[cfg(ns_jit)]
pub(crate) mod operations;
pub(crate) mod optimizing;
#[cfg(all(test, ns_jit, debug_assertions))]
mod request_tests;
#[cfg(ns_jit)]
pub(crate) mod sends;
#[cfg(all(test, ns_jit, debug_assertions))]
mod sharing_tests;
#[cfg(ns_jit)]
pub(crate) mod site_places;
#[cfg(ns_jit)]
pub(crate) mod standing;
#[cfg(all(test, ns_jit, debug_assertions))]
mod standing_tests;
#[cfg(ns_jit)]
pub(crate) mod stubs;
#[cfg(ns_jit)]
pub(crate) mod targets;
#[cfg(all(test, ns_jit, debug_assertions))]
#[path = "../../tests/support/unattended.rs"]
mod unattended;
#[cfg(all(test, ns_jit, debug_assertions))]
mod unwinding_tests;
pub(crate) mod zone;

use std::cell::{Cell, RefCell};
#[cfg(ns_jit)]
use std::collections::{BTreeMap, HashSet};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use ns_memory::{CodeOffset, CodeWriter, EntryBlock};

use crate::bytecode::CompiledCode;
#[cfg(ns_jit)]
use crate::hash::IdentityBuildHasher;
use crate::hash::IdentityMap;
#[cfg(ns_jit)]
use crate::heap::FrameReference;
use crate::heap::header_words::HeaderWords;
use crate::heap::walk::StackPosition;
#[cfg(ns_jit)]
use crate::heap::walk::{RunningScope, ScopeCursor};
use crate::heap::{ActivationReference, ClassReference, CodeId, Heap, RegisterBase, Value};
use crate::interpreter::{FeedbackBase, Mutator};
use crate::mixin::{DispatchId, MixinApplication, MixinMethod};
use crate::stress::{ImplyingMode, Stress};
use crate::trace_events::{
    CodeListing, CompileRefusal, CompileTrigger, HeldCode, HoldReason, OsrRefusal, Pending,
    PendingKind, PendingListing, Revival, TraceCategory,
};
#[cfg(ns_jit)]
use crate::trace_events::{
    CodeTier, DataWord, Deferral, FreeCause, InlineDecline, InliningOutcome, InvalidationCause,
    OptimizedSwitchRefusal, PendingArm, PendingCode, PendingDecline, PendingInlining, PendingScope,
    RecompileWalkEnd, RetireReason,
};
#[cfg(ns_jit)]
use arrivals::{Arrived, Asks, RefusedAt};
#[cfg(ns_jit)]
use budgets::{SwitchArming, budget_left};
#[cfg(ns_jit)]
use macro_assembler::Spend;
#[cfg(ns_jit)]
use optimizing::graph::SharingState;

/// The code zone's size unless a test asks for another. A first guess
/// within the 128 MiB bound: the size is chosen by measurement once
/// bodies run as machine code
/// (`docs/issues/0011-the-code-zones-default-size-of-16-mib.md`).
pub(crate) const DEFAULT_ZONE_BYTES: usize = 16 << 20;

/// The entry at which a body is compiled: its second, as Cog compiles a
/// method found in its method cache, so that code run once -- most of a
/// program's initialization -- is never compiled
/// (`docs/design/execution.md`, "When a body is compiled").
const COMPILE_AT_ENTRY: u32 = 2;

/// The interpreted backward jump at which a body without machine code is
/// compiled, and its frame switched into the code at the loop's head: its
/// 40th, Cog's `MinBackwardJumpCountForCompile`
/// (`prior-art/opensmalltalk-vm/src/spur64.sista/cointerp.c:223`, `:2803`,
/// counted at `:8772-8802`), so that a loop in a body entered once -- a
/// benchmark's main loop -- runs compiled (`docs/design/execution.md`,
/// "When a body is compiled").
const COMPILE_AT_BACK_JUMP: u32 = 40;

/// Every body starts at a multiple of this many bytes of the zone, the
/// processor's instruction fetch block.
const BODY_ALIGNMENT: u32 = 16;

/// The instructions a body runs in baseline machine code -- its length at
/// each entry, a loop's at each back jump -- before its optimization is
/// requested (`heap/optimization_budgets.rs`). Chosen from a sweep over
/// 30,000, 60,000, 120,000 and 240,000 (`docs/design/execution.md`, "What
/// the optimizing tier's foundation moved"): no budget moved a program
/// beyond the spread of one build, and the largest left DeltaBlueTon80,
/// whose optimized code runs level with its baseline code, the closest
/// to `master` and compiles the fewest bodies; a reduced sweep at the
/// final code kept it so.
pub(crate) const OPTIMIZATION_BUDGET: i64 = 240_000;

/// The least budget a body is left with when a send of it filled its
/// site's cache after a miss, so that its optimization waits for its
/// feedback to settle: a sixth of `OPTIMIZATION_BUDGET`, the ratio of the
/// first guesses, kept as the budget doubled. The wait decides when a body
/// is compiled, and so which fallback sites have filled when the compile
/// reads them (`optimizing::snapshot::Snapshot::fallback_taken`): the
/// code's layout, never its semantics. Swept over 0, 10,000, 40,000,
/// 120,000 and 240,000 (`docs/design/execution.md`, "What the optimizing
/// tier's foundation moved"): Mandelbrot, NBody and Json retired the same
/// instructions to 0.05% at every value -- each compiled the same code --
/// and no value separated from another.
pub(crate) const BUDGET_AFTER_CACHE_CHANGE: i64 = OPTIMIZATION_BUDGET / 6;

/// The native stack an entry into machine code needs left: the entry
/// stub's own frame, and 64 KiB for the deepest leaf call, however deep the
/// compiled frames nest, since they and their return addresses lie on the
/// activation stack (`docs/design/execution.md`, "The return addresses lie
/// in the frames"). A thread with less runs interpreted.
pub(crate) const NATIVE_STACK_NEED: usize = ENTRY_STUB_BYTES + 64 * 1024;

#[cfg(test)]
thread_local! {
    /// Whether this thread's stack is to count as too full for an entry: a
    /// test's, for a frame that stands in the middle of a run, whose stack
    /// was deep enough at the entry it left.
    static NATIVE_STACK_WITHHELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the running thread's native stack has `NATIVE_STACK_NEED` left
/// below the caller; `false` where the platform does not say.
fn native_stack_has_room() -> bool {
    #[cfg(all(test, ns_jit))]
    leaf_stack::note_check();
    #[cfg(test)]
    if NATIVE_STACK_WITHHELD.get() {
        return false;
    }
    ns_memory::native_stack::remaining_bytes()
        .is_some_and(|remaining| remaining >= NATIVE_STACK_NEED)
}

/// Whether machine code may run on the stack's innermost frame, or call a
/// callee laid on its slots: the leaves' room is left on the thread's
/// stack, and past the frame the room the operating system may write in
/// (`Heap::has_fault_room`, `r[vm.machine.native-stack-room]`).
fn stacks_have_room(heap: &Heap<'_>) -> bool {
    native_stack_has_room() && heap.has_fault_room()
}

/// `stacks_have_room` for an entry, counted in `EntryCounts`' `count` where it
/// is refused.
fn has_room_to_enter(
    mutator: &mut Mutator<'_>,
    count: impl FnOnce(&mut EntryCounts) -> &mut u64,
) -> bool {
    let room = stacks_have_room(&mutator.heap);
    if !room {
        *count(&mut mutator.jit.statistics.entries_without_room) += 1;
    }
    room
}

/// The native stack an entry stub's own frame takes at most, under the
/// widest convention in each part: its return address into Rust and the
/// registers the host convention has it preserve (`Abi::callee_saved`,
/// AAPCS64's eleven the most), each in a stack slot
/// (`Abi::stack_slot_bytes`, AAPCS64's 16 bytes the widest); the room it
/// saves the preserved float registers in (`Roles::host_preserved_floats`,
/// Win64's ten `xmm` registers of 16 bytes the most); the padding that
/// aligns what follows to 16 bytes; and the leaf frame, a leaf call's
/// arguments on the stack (`MacroAssembler::fix_leaf_frame`, Win64's 48
/// bytes the most). The return address of its call into the body lies in
/// that body's frame.
/// `MacroAssembler`'s tests hold every convention's frame to it.
pub(crate) const ENTRY_STUB_BYTES: usize = {
    const WIDEST_SLOT: usize = 16;
    const MOST_CALLEE_SAVED: usize = 11;
    const WIDEST_FLOAT: usize = 16;
    const MOST_PRESERVED_FLOATS: usize = 10;
    const ALIGNMENT: usize = 16;
    const WIDEST_LEAF_FRAME: usize = 48;
    WIDEST_SLOT * (1 + MOST_CALLEE_SAVED)
        + WIDEST_FLOAT * MOST_PRESERVED_FLOATS
        + ALIGNMENT
        + WIDEST_LEAF_FRAME
};

/// Whether this build has a JIT: its target is one `build.rs` sets
/// `cfg(ns_jit)` for, the one list of them, which a crate above asks here.
/// Whether a process runs machine code is `available`'s to say, and a
/// host's to ask of its interpreter (`Interpreter::jit_unavailable`).
pub const HAS_A_JIT: bool = cfg!(ns_jit);

/// Why no machine code runs in this process though the build has a JIT;
/// `None` where it does, and in a build without one. Machine code leaves
/// frames otherwise than by their returns, which a strict shadow stack
/// ends the process for (`r[vm.machine.no-strict-shadow-stack]`).
fn refusal() -> Option<&'static str> {
    (HAS_A_JIT && ns_memory::shadow_stack::refuses_rewritten_returns()).then_some(
        "a strict shadow stack is in force in this process, and machine code does not run \
         under one",
    )
}

/// Whether bodies can be compiled to machine code and run in this
/// process: the one place that decides it. Asked when an interpreter is
/// made and when its zone is replaced, never by code that runs.
pub(crate) fn available() -> bool {
    crate::reach::record(crate::reach::Reach::Platform);
    HAS_A_JIT && refusal().is_none()
}

/// The zone of `bytes` of an interpreter that wants the JIT, or why it has
/// none (`Interpreter::jit_unavailable`) -- no reason in a build without a
/// JIT, where none is missed.
fn wanted_zone(
    layout: &crate::heap::layout::Layout,
    bytes: usize,
) -> (Option<Zone>, Option<String>) {
    if !available() {
        return (None, refusal().map(str::to_owned));
    }
    match reserve_zone(layout, bytes) {
        Ok(zone) => (Some(zone), None),
        Err(reason) => (None, Some(reason)),
    }
}

/// The word a literal is when `make_value` makes it without allocating:
/// `nil`, a Boolean, a `SmallInteger` and an immediate float. `None` for
/// every other literal. The baseline's load and the optimizing compiler's
/// constants both ask it, so the two tiers agree on which literal is a
/// word known at compile time.
pub(crate) fn immediate_literal(
    literal: &crate::bytecode::Literal,
) -> Option<crate::heap::Immediate> {
    use crate::bytecode::Literal;
    use crate::heap::Immediate;
    match literal {
        Literal::Nil => Some(Immediate::NIL),
        Literal::Boolean(boolean) => Some(Immediate::boolean(*boolean)),
        Literal::SmallInteger(integer) => Immediate::small_integer(*integer),
        Literal::Float(float) => Immediate::small_float(*float),
        Literal::String(_)
        | Literal::Symbol(_)
        | Literal::LargeInteger(_)
        | Literal::UnresolvedIdentifier(_)
        | Literal::BodyTooLarge(_)
        | Literal::Unbuilt(_) => None,
    }
}

/// What the JIT has done in one interpreter, counted in every build
/// (`Interpreter::jit_statistics`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JitStatistics {
    /// Bodies compiled to machine code.
    pub compiled_bodies: u64,
    /// Twins compiled: the reifying compile of a body, made when a
    /// transfer of its lean code or a resumption of a reified frame
    /// first needs it (`docs/design/execution.md`, "A frame reifies only
    /// in its body's twin"). Not counted in `compiled_bodies`.
    pub compiled_twins: u64,
    /// Bodies refused -- entered while the JIT was off, or refused by the
    /// compiler: too many instructions, or code the assembler could not
    /// lay out -- which stay interpreted for good. A body that found no
    /// room in the zone is not refused: it counts its entries again, and
    /// the zone is compacted (`jit::zone`).
    pub refused_bodies: u64,
    /// Bodies whose machine code would exit before it reaches a return, a
    /// compiled send or a backward jump, so that it would run at most a few straight-line
    /// instructions for the price of an entry and an exit: neither
    /// installed nor entered, and interpreted for good.
    pub bodies_exiting_at_once: u64,
    /// Backward jumps machine code took, counted only by the code compiled
    /// while `Interpreter::set_jit_counting` is on, and only while it is
    /// on, so that a loop in machine code compiled otherwise pays nothing
    /// for the count.
    pub machine_back_edges: u64,
    /// Exits of machine code at a poll that found a safepoint requested.
    pub safepoint_exits: u64,
    /// Entries into machine code, counted on the cold path of a push that
    /// found compiled code, whatever the code did next.
    pub machine_entries: u64,
    /// Sends machine code made through a cell whose guard matched, counted,
    /// as `machine_back_edges` is, only by the code compiled while
    /// `Interpreter::set_jit_counting` is on: calls of a callee's machine
    /// entry, or of the stub the cell names until it has one -- whether or
    /// not the callee's checks then let the call through.
    pub compiled_calls: u64,
    /// Calls of the miss leaf (`jit::leaves`), which decides a send machine
    /// code's cell did not.
    pub miss_leaf_calls: u64,
    /// Entries into machine code at a frame returned to, which an exit
    /// above it had materialized (`vm::resume_caller`).
    pub resumed_entries: u64,
    /// Frames machine code pushed that an exit materialized
    /// (`jit::materialize`).
    pub materialized_frames: u64,
    /// Exits of machine code that handed a send to the interpreter: a
    /// compiled call refused -- by a callee's checks, a stub, or a leaf
    /// stub's decline -- and an exit at a send instruction, which runs it
    /// again.
    pub send_exits: u64,
    /// Exits of machine code at an instruction a breakpoint patched,
    /// which the baseline lowers as an exit so that the interpreter's
    /// `Breakpoint` arm stops there (`docs/design/debugger.md`, "Where
    /// the original lives"): of `exits`.
    pub breakpoint_exits: u64,
    /// Bodies the JIT abandoned once their machine code had handed their
    /// frames to the interpreter too often (`EXIT_BUDGET`): neither entered
    /// nor called by any cell until their exits decay
    /// (`revived_bodies`). A body abandoned again after a revival counts
    /// again.
    pub abandoned_bodies: u64,
    /// Calls of the leaf stub's leaf (`jit::leaves`'s `act`), which runs a
    /// target that is no method with code -- a setter, a leaf-safe
    /// primitive -- as the interpreter's `act` does.
    pub act_leaf_calls: u64,
    /// Calls of the leaf stub's leaf that ran a slot accessor straight
    /// from the entry of the send's own site, whose cell the send hit, and
    /// answered its value; a decline, which refuses the call, is not
    /// counted.
    pub site_slot_hits: u64,
    /// Entries into machine code at an interpreter's send, which called a
    /// compiled callee's machine entry through the call stub (`called`),
    /// whatever the callee's checks then did.
    pub called_entries: u64,
    /// Exits of machine code for any reason but a return -- an
    /// instruction re-executed, a safepoint, a refused push, a dead
    /// register's read -- each handing a frame to the interpreter.
    pub exits: u64,
    /// Compiled calls refused before the callee was pushed
    /// (`ExitKind::PushRefused`): by the callee's prologue, at the depth
    /// limit, at a safepoint requested, or where the activation stack's
    /// ordinary room cannot hold the frame -- never for a frame past the
    /// ordinary end alone, which the growth leaf makes room for
    /// (`jit::leaves::grow_stack`) -- and by the miss stub and the
    /// refusing stub, for a target machine code does not run.
    pub pushes_refused: u64,
    /// Pushes of machine code past the activation stack's ordinary end
    /// the growth leaf made room for, and those it refused, the ordinary
    /// room unable to hold the frame (`jit::leaves::grow_stack`).
    pub stack_growths: u64,
    pub stack_growth_refusals: u64,
    /// Calls machine code made of a leaf (`jit::leaves`), of every kind:
    /// a template's, a stub's and the exit's walk's.
    pub leaf_calls: u64,
    /// Non-local returns machine code carried out itself, popping its
    /// compiled frames down to the home and returning from it there
    /// (`jit::cut`), rather than exiting so that the interpreter's
    /// unwinder carries them.
    pub cuts: u64,
    /// Compactions of the code zone (`jit::zone`): at a safepoint after a
    /// compile found no room, an exhausted zone held enough compiles, or a
    /// full collection freed a quarter of the zone; or `COMPACT_CODE`'s.
    pub zone_compactions: u64,
    /// Bodies whose machine code was freed: dead or no longer named by
    /// their slots, at a full collection or a compaction; abandoned; or
    /// freed by their usage. Counted when freed, before a compaction
    /// reclaims their bytes. A twin freed with its body is counted in
    /// `freed_twins` instead.
    pub freed_bodies: u64,
    /// Twins whose machine code was freed, each with its lean body
    /// (`jit::zone`).
    pub freed_twins: u64,
    /// Bytes of machine code and data words the compactions slid down.
    pub moved_bytes: u64,
    /// Abandoned bodies revived, which count their entries again: their
    /// exit count halved below `REVIVAL_EXITS` by the scavenges and full
    /// collections (`JitState::decay_exits`), or their interpreted entries
    /// since their abandonment reaching `revival_entries`
    /// (`JitState::note_abandoned_entry`).
    pub revived_bodies: u64,
    /// Pushes of an abandoned body the run loop handed to `entered`, out
    /// of line: only the push that revives it, since every other push of
    /// it counts its entry inline (`JitSlot::push_is_armed`).
    pub abandoned_entries_out_of_line: u64,
    /// Entries into machine code at an interpreted backward jump, the
    /// frame switched in place at the loop's head (`at_back_edge`).
    pub back_edge_switches: u64,
    /// Interpreted backward jumps that ended the run loop's stretch to
    /// come into machine code there (`vm::Leave::BackEdge`): only those
    /// `back_edge_ready` found ready to switch, so that a body that cannot
    /// switch never leaves its stretch at every turn.
    pub back_edge_stretch_exits: u64,
    /// Bodies compiled at their `COMPILE_AT_BACK_JUMP`th interpreted
    /// backward jump rather than at an entry (`back_edge_ready`).
    pub back_edge_compiles: u64,
    /// Entries into machine code at a loop's head right after the
    /// safepoint a backward jump stopped at -- a machine-code poll's exit
    /// or an interpreted jump's test -- so that a loop that allocates goes
    /// on in machine code after each scavenge (`vm::run`). Each is one of
    /// `back_edge_switches`, and none of `back_edge_stretch_exits`.
    pub safepoint_resumptions: u64,
    /// Wall time of every compile of a body or a twin, assembly and
    /// installation included, refused ones too, in nanoseconds: what a
    /// compiler thread of its own would take off the mutator.
    pub compile_nanoseconds: u64,
    /// Bodies whose optimization budget ran out in baseline machine code,
    /// each requested once per key while its request is pending
    /// (`JitState::optimization_requests`).
    pub optimization_requests: u64,
    /// Bodies compiled to optimized machine code, each customized copy
    /// of a method's body among them.
    pub optimized_bodies: u64,
    /// The customized copies of method bodies compiled
    /// (`CustomizedCopy`): of `optimized_bodies`.
    pub customized_copies: u64,
    /// Calls through a method body's dispatching entry -- a `super` or
    /// private lexical send's, and an interpreted send's (`jit::called`),
    /// once the body has a customized copy
    /// (`targets::emit_dispatching_entry`) -- that entered the copy whose
    /// row matched: counted by the bodies compiled while the JIT counts, as
    /// `compiled_calls` is.
    pub dispatched_calls: u64,
    /// Exits of optimized machine code.
    pub optimized_exits: u64,
    /// Bodies whose optimized machine code was abandoned for its exits.
    pub abandoned_optimized_bodies: u64,
    /// Optimizing compiles a build without debug assertions refused for
    /// a check of their own that failed (`Refusal::Internal`), each of
    /// which a debug build would have stopped at.
    pub internal_refusals: u64,
    /// Wall time of every optimizing compile, in nanoseconds, as
    /// `compile_nanoseconds` counts the baseline's.
    pub optimize_nanoseconds: u64,
    /// Frames the exit's walk materialized that stood in optimized code:
    /// a frame whose call returns into optimized code, or the innermost
    /// one, which left it.
    pub optimized_frames_materialized: u64,
    /// Frames of inlined scopes of optimized code the exit's walk wrote in
    /// place: each scope an exit or a call inside it left standing.
    pub inlined_frames_materialized: u64,
    /// Sites the optimized copies installed lay out as their arms rather
    /// than send: a type-case, an unguarded inlined scope, or an accessor,
    /// quick method or indexed access always inlined, guarded or not.
    pub inlined_sites: u64,
    /// Scopes the optimized copies installed inlined: each method body a
    /// site's arm or an unguarded send inlined, and each block a `value`
    /// send inlined, that the copy lays out code for -- so a site inlined
    /// as a type-case of two arms counts two.
    pub inlined_scopes: u64,
    /// Arms of the type-cases the optimized copies installed test, one
    /// per receiver type a site's callee was inlined for.
    pub type_case_arms: u64,
    /// Blocks the optimized copies installed never create, each made
    /// only by an exit that finds it live (`materialized_blocks`).
    pub eliminated_blocks: u64,
    /// Closures an exit made of blocks optimized code eliminated, which it
    /// found live (`materialize::make_blocks`): one per block per
    /// exit, however many registers held it.
    pub materialized_blocks: u64,
    /// Frames returned to (`resumed`) of a body with optimized code, which
    /// go on in its baseline code: one of `resumed_entries`.
    pub optimized_bodies_resumed: u64,
    /// Exits of optimized code the stress mode `FORCE_DEOPTS` forced at an
    /// interrupt point, and the stress mode `DISCARD_OPTIMIZED` at the last
    /// point of its countdown: of `optimized_exits`.
    pub forced_exits: u64,
    /// The largest countdown a forced exit came at: how many interrupt
    /// points optimized code had passed since the safepoint that set it,
    /// the exiting one included.
    pub deepest_forced_exit: u64,
    /// Exits of optimized code at a failed speculation
    /// (`stubs::ExitKind::Trap`): of `optimized_exits`, counted against no
    /// exit budget.
    pub traps: u64,
    /// Exits of optimized code at an allocation that found eden without
    /// room under its limit (`stubs::ExitKind::EdenFull`): of
    /// `optimized_exits`, no trap, counted against no exit budget.
    pub eden_full_exits: u64,
    /// Optimized copies made not entrant for their traps (`count_trap`):
    /// a copy's second trap at one site, or `TRAP_LIMIT` traps of one copy.
    pub made_not_entrant: u64,
    /// Keys -- or a body's one uncustomized copy -- left in baseline code
    /// for good, their copy past `LAST_VERSION` made not entrant or
    /// abandoned all the same (`retire_optimized`).
    pub refused_for_good: u64,
    /// Optimized copies freed because what they were compiled against
    /// changed: the copies keyed on an application an install rebuilt
    /// (`invalidate_applications`) or whose id a full collection reclaimed
    /// (`forget_freed_copies`), every copy whose recorded dependencies an
    /// install or a reclaim changed (`CopyDependencies`), every
    /// copy at a bulk forward
    /// (`invalidate_all_optimized`), and those `DISCARD_OPTIMIZED`'s
    /// rounds free (`invalidate_optimized_for_stress`). Neither a trap nor
    /// an exit: no version is raised for them.
    pub invalidated_copies: u64,
    /// Exits at a budget's run-out (`stubs::ExitKind::BudgetSpent`), for
    /// the walk that finds the recompilee (`find_recompilee`): of `exits`,
    /// counted against no exit budget.
    pub budget_exits: u64,
    /// Run-outs whose walk requested a frame above the one that ran its
    /// budget out: its sender, or a block's home.
    pub recompilees_above: u64,
    /// Safepoints the compiled frames of a stretch stood through, spending
    /// no exit (`standing`).
    pub stands: u64,
    /// Exits that made their topmost frame alone the interpreter's, the
    /// frames that called it standing (`held`).
    pub stretches_held: u64,
    /// Calls machine code made of a callee the interpreter ran above it, the
    /// caller standing (`interpreted_calls`): none of `exits`.
    pub interpreted_calls: u64,
    /// Those of them whose callee the cell named that the call went through,
    /// so that the send was not decided again.
    pub callees_from_cells: u64,
    /// Entries into such a frame again, its callee having returned from the
    /// interpreter.
    pub returns_into_standing: u64,
    /// Such frames made the interpreter's after all, one physical frame at a
    /// time.
    pub frames_peeled: u64,
    /// The frames of optimized code that were set apart where they stand
    /// (`held::set_apart`).
    pub frames_set_apart: u64,
    /// Compiled frames below an interpreter's that were read where they
    /// stood, for whoever walks the frames (`held::make_readable`), each as
    /// often as it was read again after what was read was forgotten.
    pub frames_read: u64,
    /// Those an unwind took off the stack unread, the one it ended in included
    /// (`held::uncover`).
    pub frames_passed: u64,
    /// Mirror rows run with the compiled frames standing (`jit::operations`).
    pub operations_called: u64,
    /// Of those, the ones that ended in an unwind.
    pub operations_unwound: u64,
    /// Of those, the ones that pushed an activation
    /// (`interpreted_calls::RowCall`).
    pub operations_pushed: u64,
    /// Mirror rows machine code left for the run loop to run
    /// (`Resumption::AtARow`).
    pub operations_by_the_loop: u64,
    /// Compactions of the code zone made while frames stood in it.
    pub compactions_under_frames: u64,
    /// Copies retired, invalidated or replaced while a compiled frame stood in
    /// them.
    pub copies_freed_under_frames: u64,
    /// Frames of those that are to leave their code once their callee
    /// returns (`leaving`): each return address swapped for the return
    /// stub's.
    pub leaving_frames: u64,
    /// Exits of such a frame, its callee having returned
    /// (`stubs::ExitKind::LeftAtReturn`): of `exits`, counted against no exit
    /// budget.
    pub exits_at_a_return: u64,
    /// Frames at a backward jump -- interpreted, their body's baseline
    /// code having left them at its loop's head -- that entered an
    /// optimized copy at that head, their frames checked against its
    /// facts (`switch_into_optimized`): on-stack
    /// replacement into optimized code.
    pub optimized_switches: u64,
    /// Of `optimized_switches`, those that entered a caller's copy,
    /// folding the activations of the bodies it inlined into its frame.
    pub optimized_switches_folding: u64,
    /// Of `optimized_switches`, those of a frame that had its object
    /// already, into a copy that tests for one
    /// (`optimizing::graph::Graph::reifying`).
    pub optimized_switches_reified: u64,
    /// Frames at a backward jump that did not enter an optimized copy
    /// they had, for a fact the frames did not hold: each goes on in
    /// baseline code, and tries again once its body's budget has run out.
    pub optimized_switch_refusals: u64,
    /// Copies compiled in the place of one that refused a frame at a loop's
    /// head, from what such frames brought there (`arrivals`): of
    /// `optimized_bodies`. The copies they replaced are none of
    /// `invalidated_copies`.
    pub replaced_copies: u64,
    /// Scopes of frames of optimized code that left it for no fault of their
    /// copy and went on interpreted, since the copy holds a loop of theirs, at
    /// whose next backward jump each tries the switch back
    /// (`materialize::go_on_interpreted_where_the_copy_loops`).
    pub scopes_left_interpreted: u64,
    /// Frames of optimized code with a raw area an exit materialized as the
    /// maker of a call (`r[vm.machine.raw-area]`), its doubles read from
    /// there, and of those the ones whose call was refused.
    pub raw_area_frames_materialized: u64,
    pub raw_area_frames_refused: u64,
    /// Entries refused because either stack lacked the room machine code
    /// needs of it (`r[vm.machine.native-stack-room]`), so that the frame went
    /// on interpreted.
    pub entries_without_room: EntryCounts,
    /// Entries whose frame machine code returned from, rather than leave it
    /// by an exit.
    pub entries_returned: EntryCounts,
    /// Of `entries_returned` at a loop's head, those that returned from a
    /// caller's frame, whose copy had folded the frame at the jump into it.
    pub folding_entries_returned: u64,
}

/// A count for each way into machine code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntryCounts {
    /// At a push the run loop made.
    pub at_a_push: u64,
    /// After a send, at a frame returned to that stopped in machine code.
    pub after_a_send: u64,
    /// At a loop's head, from an interpreted backward jump.
    pub at_a_loop_head: u64,
    /// Through the resume stub, of frames that stood through a safepoint
    /// (`standing`): no entry of its own, but where its stretch returned.
    pub after_standing: u64,
    /// By an interpreter's send of a method, a factory or an initializer.
    pub by_a_call: u64,
    /// By an interpreter's send of a block.
    pub by_a_closure_call: u64,
}

impl JitStatistics {
    /// Adds the time since `started` to `compile_nanoseconds`.
    fn count_compile_time(&mut self, started: std::time::Instant) {
        let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.compile_nanoseconds = self.compile_nanoseconds.saturating_add(elapsed);
    }

    /// Counts a freed installed body: in `freed_twins` for a twin, in
    /// `freed_bodies` for any other.
    fn count_freed(&mut self, twin: bool) {
        if twin {
            self.freed_twins += 1;
        } else {
            self.freed_bodies += 1;
        }
    }
}

/// What a body's `JitSlot` says once it is compiled, and so entered at a
/// send, a push and a frame returned to. Below every abandoned state, so
/// that `push_is_armed`'s first compare tells the bodies a push hands to
/// `entered` from the others.
const COMPILED: u32 = FIRST_ABANDONED - 1;
/// The lowest of the states of a body the JIT abandoned for its exits
/// (`abandon`): neither compiled nor entered in machine code until it is
/// revived -- by the scavenges and full collections halving its exit count
/// below `REVIVAL_EXITS` (`JitState::decay_exits`), or by its interpreted
/// entries adding up to the wait its abandonment set
/// (`revival_entries`). An abandoned body's state counts those entries:
/// `abandon` settles it `EXITS_AT_ONCE` less its wait, and each
/// interpreted push adds one inline (`JitSlot::push_is_armed`) until it
/// stands at `LAST_ABANDONED`, whose push is the one that revives it, the
/// only one handed to `entered` -- an out-of-line call on every push of an
/// abandoned body cost a program that keeps one abandoned about 20 ns a
/// push (`docs/design/execution.md`, "The baseline JIT's foundation").
const FIRST_ABANDONED: u32 = EXITS_AT_ONCE - MAXIMUM_REVIVAL_WAIT;
/// The state of an abandoned body whose next interpreted entry revives it
/// (`FIRST_ABANDONED`).
const LAST_ABANDONED: u32 = EXITS_AT_ONCE - 1;
/// What a body's `JitSlot` says once its machine code is known to leave
/// before it reaches a return, a compiled send or a backward jump, so that
/// it is never entered.
const EXITS_AT_ONCE: u32 = u32::MAX - 1;
/// What a body's `JitSlot` says once it will never be compiled.
const REFUSED: u32 = u32::MAX;

/// How many times a body's machine code may hand its frame to the
/// interpreter -- an exit at an instruction or a refused call, not a
/// poll -- before the JIT abandons it (`abandon`): it is neither compiled
/// nor entered, so that neither a push nor a frame returned to enters it,
/// and every cell that called it refuses the call instead, so that its
/// callers, refused in turn, spend their own budgets. An exit and the
/// entry that resumes the frame cost about as much as a hundred
/// interpreted instructions, so a loop that leaves on every turn -- one
/// that sends `ifTrue:` a block in a variable, which machine code leaves
/// to the interpreter, or calls a body that does -- ran more slowly in
/// machine code than interpreted; a region of bodies that keep leaving
/// ends up interpreted, and one that does not stays in machine code.
///
/// Abandonment is not for good. Every scavenge and full collection halves
/// the count (`JitState::decay_exits`), so that in a run that allocates the
/// budget bounds the exits of a stretch of the run rather than of its
/// lifetime; and an abandoned body is revived once it has been entered
/// interpreted `revival_entries` times, so that a run that allocates
/// nothing is not left interpreted either. Either way a rare exit does not
/// end a long run interpreted.
const EXIT_BUDGET: u32 = 64;

/// The exit count below which an abandoned body is revived: it counts its
/// entries again, and is compiled at its `COMPILE_AT_ENTRY`th. Half the
/// budget, so that a body abandoned at `EXIT_BUDGET` needs two halvings --
/// two scavenges or full collections -- and a body that always exits is
/// compiled at most once per two of them.
const REVIVAL_EXITS: u32 = EXIT_BUDGET / 2;

/// The interpreted entries after which a body abandoned for the first time
/// is revived whatever the collector did (`revival_entries`). An exit and
/// the entry that resumes its frame cost about a hundred interpreted
/// instructions (`EXIT_BUDGET`), so a body that always exits wastes at most
/// `EXIT_BUDGET` of them -- about 6,400 instructions' worth -- and one
/// compile per revival; against 64 times the budget, 4,096 interpreted
/// entries of at least a few instructions each, that is under two
/// instructions' worth per entry at the first revival, and it halves at
/// each later one while the entries double, up to the cap.
const REVIVAL_ENTRIES: u32 = 64 * EXIT_BUDGET;

/// The most doublings of `REVIVAL_ENTRIES`: a wait of at most 65,536
/// interpreted entries. Without the cap a body that exits once in N calls,
/// in a run that allocates nothing, ran 64·N calls in machine code between
/// waits that kept doubling, so that a long run ended mostly interpreted;
/// capped, its interpreted share stays below 65,536 / (65,536 + 64·N) --
/// about half for an exit in a thousand calls, a tenth for one in ten
/// thousand -- while a body that always exits still compiles at most once
/// per 65,536 entries once the cap is reached.
const MAXIMUM_REVIVAL_DOUBLINGS: u32 = 4;

/// The longest wait for a revival by entries, 65,536: the most abandoned
/// states a slot has (`FIRST_ABANDONED`).
const MAXIMUM_REVIVAL_WAIT: u32 = REVIVAL_ENTRIES << MAXIMUM_REVIVAL_DOUBLINGS;

/// The traps an optimized copy may take before it is made not entrant
/// (`count_trap`), though no site of it trapped twice: Strongtalk's
/// `UncommonRecompileLimit`, measured and kept: 3 and 10 changed nothing
/// (`docs/design/execution.md`, "What speculation moved"). A copy whose
/// traps are all at sites never seen to trap is still recompiled, so
/// that one trap at each of many sites does not run on in code whose
/// feedback is stale everywhere.
pub(crate) const TRAP_LIMIT: u8 = 5;

/// The last version of a copy compiled with traps
/// (`optimizing::Speculation::at_version`): its recompile after one more
/// failure compiles none, and so can never be made not entrant again,
/// and an abandonment of that one leaves the key in baseline code for
/// good (`retire_optimized`). Strongtalk's `MaxVersions`, as
/// `TRAP_LIMIT` is its limit, and measured and kept as it is. Public,
/// since it bounds what `JitStatistics::made_not_entrant` counts of one
/// copy.
pub const LAST_VERSION: u8 = 3;

/// The interpreted entries a body abandoned for the `abandonments`th time
/// waits before it is revived: `base` -- `REVIVAL_ENTRIES` but in a test
/// (`JitState::set_revival_entries`) -- doubled at each abandonment after
/// the first, at most `MAXIMUM_REVIVAL_DOUBLINGS` times, as an exhausted
/// zone's retries back off (`zone::compiles_held_before_retry`), and never
/// past `MAXIMUM_REVIVAL_WAIT`. The scavenges and full collections halve
/// the abandonments (`JitState::decay_exits`), so that the wait shrinks
/// again in a run that allocates.
fn revival_entries(base: u32, abandonments: u32) -> u32 {
    let doublings = abandonments
        .saturating_sub(1)
        .min(MAXIMUM_REVIVAL_DOUBLINGS);
    base.saturating_mul(1 << doublings)
        .clamp(1, MAXIMUM_REVIVAL_WAIT)
}

/// A body's state in the JIT: *counting* its entries (`state` below
/// `COMPILED`), *compiled* (`COMPILED`; `zone` names the zone its machine
/// code lies in, `offset` where, `map` its program-counter map), *exiting
/// at once* (`EXITS_AT_ONCE`: its code would exit before it reaches a
/// return, a compiled send or a backward jump, so entering it would cost
/// every push more than the few instructions it runs), *abandoned*
/// (`FIRST_ABANDONED` to `LAST_ABANDONED`, until it is revived, the state
/// counting its interpreted entries) or *refused* (`REFUSED`). A push
/// hands only a body counting or compiled to `entered`, so the other
/// three are the top values, which one compare tells from the others
/// (`push_is_armed`).
/// Interior-mutable, since a body is shared by every activation of it.
///
/// A copy starts counting afresh: it is another body to the JIT, compiled
/// on its own if it is entered often enough.
pub(crate) struct JitSlot {
    state: Cell<u32>,
    /// The identity of the zone the body was compiled into, 0 for none
    /// (`CodeZone::identity`): machine code is entered only from the zone
    /// of the interpreter running the body.
    zone: Cell<u64>,
    offset: Cell<u32>,
    /// Where the code of the body's instruction at program counter 0
    /// starts, an offset into the zone: where an entry at a push goes in,
    /// recorded so that no entry searches the program-counter map for it.
    first_instruction: Cell<u32>,
    map: Cell<u32>,
    /// How many times the body's machine code handed its frame to the
    /// interpreter (`EXIT_BUDGET`).
    exits: Cell<u32>,
    /// The bytes the body's machine code needed, its alignment's slack
    /// included, when a compile last found no room for it; 0 if none
    /// did. While the zone is exhausted, a body that came due compiles
    /// only if the room left holds this much (`JitState::may_compile_now`).
    needed: Cell<u32>,
    /// How many times the JIT abandoned the body (`abandon`), which
    /// doubles the interpreted entries its next revival waits for
    /// (`revival_entries`).
    abandonments: Cell<u32>,
    /// Whether the compiler refused the body's twin for a reason no
    /// compaction removes -- too large for the zone, or unassembled -- so
    /// that it is never assembled again: the body is refused for good at
    /// the next exit or resumption that needed it (`refuse_for_its_twin`),
    /// as a reifying body so refused was before twins.
    twin_refused: Cell<bool>,
    /// The body's interpreted backward jumps while it has no machine code
    /// in this zone, which compile it at `JitState::compile_at_back_jump`
    /// (`back_edge_ready`): the body's, not a frame's, as its entries are.
    /// Once it has machine code, the back jumps since a frame of it could
    /// not switch into it, 0 while none failed.
    back_jumps: Cell<u32>,
    /// The body's optimized code, by its index in `bodies`, `NO_BODY` for
    /// none: set only while the slot's baseline code is `COMPILED` in
    /// this zone, beside which it lives (`optimize_requested`), so that
    /// every change of the baseline code's state forgets it.
    optimized: Cell<u32>,
    /// The version of the body's one uncustomized copy, as a copy's row
    /// holds its key's (`CustomizedCopy::version`).
    optimized_version: Cell<u8>,
    /// What is known of the body's budget row beside what it holds, which
    /// only `budgets` writes, with the row.
    #[cfg(ns_jit)]
    pub(crate) budget: budgets::BudgetSlot,
    /// The traps the body's one uncustomized copy took, as a copy's row
    /// counts its key's (`CustomizedCopy::traps`).
    optimized_traps: Cell<u8>,
    /// The program counters of the body's loop heads whose entry check
    /// (`Node::TaggedToFloat`) trapped in some copy, which rests on no
    /// site (`NO_SITE`) and so sets no cache's trapped bit: every later
    /// compile reads them (`Snapshot::entries_trapped`) and leaves those
    /// loops' phis tagged, as a trapped site's bit makes it speculate
    /// less there.
    entries_trapped: RefCell<Vec<u32>>,
    /// What the frames the body's own copies refused at its loops' heads
    /// brought there, by the key of the copy: read by that key's compiles
    /// alone, and by none of a caller that inlines the body.
    #[cfg(ns_jit)]
    arrivals: RefCell<arrivals::ArrivalRecords>,
    /// Whether the optimizing compiler refused the body for a reason no
    /// compaction removes -- too large for the zone, or unassembled -- or
    /// its uncustomized copy failed past `LAST_VERSION`
    /// (`JitSlot::raise_version`), so that it is never requested nor
    /// compiled again: a recompile of its
    /// baseline code, after an abandonment or a compaction that freed it,
    /// arms a full budget, which would otherwise ask for the same refusal
    /// once per budget for the rest of the run. Kept, as `twin_refused`
    /// is, across every change of the baseline code's state.
    optimized_refused: Cell<bool>,
    /// A method's body's optimized copies, one row per key it was
    /// requested for (`CustomizationKey`), each beside the slot's baseline
    /// code as `optimized` is: a row's `body` is set only while the
    /// baseline code is `COMPILED` in this zone, so that every change of
    /// its state forgets it, while the row itself stays, so that what it
    /// says of its key -- its version, its traps, its refusal -- outlives
    /// its code. Empty for every other body, whose one copy is
    /// `optimized` (`docs/design/execution.md`, "Speculation", "The key and
    /// the copies").
    copies: RefCell<Vec<CustomizedCopy>>,
    /// The body's dead registers at each instruction, which every optimizing
    /// compile that looks at the body reads, and whether they were found
    /// while every variable is kept (`optimizing::snapshot::dead_sets_of`):
    /// a function of the body's instructions and of that alone.
    dead_sets: RefCell<Option<(bool, Arc<optimizing::snapshot::DeadSets>)>>,
}

/// What `JitSlot::optimized` and a copy's row hold for a body without
/// optimized code.
const NO_BODY: u32 = u32::MAX;

/// What a method body's optimized copy is compiled for and entered
/// where: the receiver's application, by its instances id, and the
/// application the body is entered at -- the current class's, which the
/// call writes into the frame -- by its instances id too. One body runs
/// at two levels of one receiver's chain when a mixin is applied twice in
/// it, so the receiver alone does not tell its copies apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CustomizationKey {
    pub(crate) receiver: DispatchId,
    pub(crate) entered: DispatchId,
}

impl CustomizationKey {
    /// The key of an activation on `receiver` at `current_class`; `None`
    /// where either has no application with a minted id -- a class object
    /// only a crafted image makes -- which no copy is made for.
    fn of_activation<'gc>(
        heap: &Heap<'gc>,
        receiver: Value<'gc>,
        current_class: Option<ClassReference<'gc>>,
    ) -> Option<CustomizationKey> {
        CustomizationKey::of_guard(heap, heap.dispatch_id(receiver), current_class)
    }

    /// `of_activation` for `scope`, wherever it stands.
    #[cfg(ns_jit)]
    fn of_scope<'gc>(heap: &Heap<'gc>, scope: ScopeCursor<'gc>) -> Option<CustomizationKey> {
        let receiver = scope.receiver_dispatch_id(heap);
        CustomizationKey::of_guard(heap, receiver, scope.current_class(heap))
    }

    fn of_guard<'gc>(
        heap: &Heap<'gc>,
        receiver: DispatchId,
        current_class: Option<ClassReference<'gc>>,
    ) -> Option<CustomizationKey> {
        let entered = heap.class_dispatch_ids(current_class?).instances;
        let minted = |id: DispatchId| id.bits() >= DispatchId::FIRST_MINTED;
        (minted(receiver) && minted(entered)).then_some(CustomizationKey { receiver, entered })
    }
}

/// A method body's row for one key (`JitSlot::copies`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CustomizedCopy {
    pub(crate) key: CustomizationKey,
    /// The copy's optimized code, by its index in `bodies`; `NO_BODY` while
    /// it has none -- requested and not yet installed, freed, or refused.
    pub(crate) body: u32,
    /// How many times the key's copy was made not entrant for its traps
    /// or abandoned for its exits (`retire_optimized`): what its next
    /// compile waits for (`optimization_budget_after`) and whether it
    /// speculates (`optimizing::Speculation::at_version`). Never decays,
    /// so that a copy that keeps failing reaches its last version.
    pub(crate) version: u8,
    /// The traps the key's current copy took, from none at each install,
    /// halved at every decay (`JitSlot::decay_exits`): at `TRAP_LIMIT` the
    /// copy is made not entrant.
    pub(crate) traps: u8,
    /// Whether the optimizing compiler refused the key's copy for a reason
    /// no compaction removes, so that the key is never requested again.
    pub(crate) refused: bool,
    /// The superclass steps from the receiver's class to the class the
    /// key's body is entered at, `None` where the walk did not find it: a
    /// cell guarded by the receiver's id names the copy whose key its
    /// target's level reaches (`entry_of_target`), since a cell knows the
    /// receiver's application by its id alone, and the entered
    /// application only as a level above it.
    pub(crate) level: Option<u16>,
    /// The application word of the class the key's body is entered at
    /// (`Heap::class_application_word`), read off the frame whose spend
    /// made the row: what the dispatching stub compares a `super` or
    /// private lexical send's current class with (`heap/optimized_copies.rs`).
    pub(crate) entered_word: u64,
}

/// A body whose optimization budget ran out, for the optimizing compile
/// at the next safepoint (`optimize_requested`): held weakly, as the
/// installed bodies are, with the key of the frame whose spend ran it out,
/// `None` for a body that is not customized, and the application the
/// frame was entered at; and the copy to be replaced, by its installation,
/// where one that stands refused the frame (`request_replacement`).
pub(crate) struct OptimizationRequest {
    pub(crate) code: Weak<CompiledCode>,
    pub(crate) key: Option<CustomizationKey>,
    pub(crate) entered: Weak<MixinApplication>,
    pub(crate) replaces: Option<u64>,
}

impl OptimizationRequest {
    /// The request of `code`'s one copy, which is not customized.
    pub(crate) fn uncustomized(code: &Rc<CompiledCode>) -> OptimizationRequest {
        OptimizationRequest {
            code: Rc::downgrade(code),
            key: None,
            entered: Weak::new(),
            replaces: None,
        }
    }
}

impl JitSlot {
    /// Records that the entry check of the loop whose head is at
    /// `program_counter` trapped (`entries_trapped`).
    pub(crate) fn note_entry_trap(&self, program_counter: u32) {
        let mut trapped = self.entries_trapped.borrow_mut();
        if !trapped.contains(&program_counter) {
            trapped.push(program_counter);
        }
    }

    /// The program counters of the loop heads whose entry check trapped.
    pub(crate) fn entries_trapped(&self) -> Vec<u32> {
        self.entries_trapped.borrow().clone()
    }
}

impl Default for JitSlot {
    fn default() -> JitSlot {
        JitSlot {
            state: Cell::new(0),
            zone: Cell::new(0),
            offset: Cell::new(0),
            first_instruction: Cell::new(0),
            map: Cell::new(0),
            exits: Cell::new(0),
            needed: Cell::new(0),
            abandonments: Cell::new(0),
            twin_refused: Cell::new(false),
            back_jumps: Cell::new(0),
            optimized: Cell::new(NO_BODY),
            optimized_version: Cell::new(0),
            #[cfg(ns_jit)]
            budget: budgets::BudgetSlot::default(),
            optimized_traps: Cell::new(0),
            entries_trapped: RefCell::new(Vec::new()),
            #[cfg(ns_jit)]
            arrivals: RefCell::default(),
            optimized_refused: Cell::new(false),
            copies: RefCell::new(Vec::new()),
            dead_sets: RefCell::new(None),
        }
    }
}

impl JitSlot {
    /// The dead registers the body keeps for the optimizing compiles, if
    /// they were found under `keeps_every_variable`.
    pub(crate) fn kept_dead_sets(
        &self,
        keeps_every_variable: bool,
    ) -> Option<Arc<optimizing::snapshot::DeadSets>> {
        let kept = self.dead_sets.borrow();
        kept.as_ref()
            .filter(|(found_under, _)| *found_under == keeps_every_variable)
            .map(|(_, sets)| Arc::clone(sets))
    }

    /// Keeps `sets`, found under `keeps_every_variable`. Called by
    /// `leftovers::KeptSets::keep_dead_sets` alone, which has counted them.
    pub(crate) fn keep_dead_sets(
        &self,
        keeps_every_variable: bool,
        sets: &Arc<optimizing::snapshot::DeadSets>,
    ) {
        *self.dead_sets.borrow_mut() = Some((keeps_every_variable, Arc::clone(sets)));
    }

    /// Forgets what `keep_dead_sets` kept, and answers it, for its count to
    /// be given back.
    pub(crate) fn forget_dead_sets(&self) -> Option<Arc<optimizing::snapshot::DeadSets>> {
        self.dead_sets.take().map(|(_, sets)| sets)
    }
}

impl Clone for JitSlot {
    fn clone(&self) -> JitSlot {
        JitSlot::default()
    }
}

impl std::fmt::Debug for JitSlot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.state.get() {
            REFUSED => formatter.write_str("JitSlot::Refused"),
            FIRST_ABANDONED..=LAST_ABANDONED => {
                write!(formatter, "JitSlot::Abandoned({})", self.exits.get())
            }
            EXITS_AT_ONCE => formatter.write_str("JitSlot::ExitsAtOnce"),
            COMPILED => formatter
                .debug_struct("JitSlot::Compiled")
                .field("zone", &self.zone.get())
                .field("offset", &self.offset.get())
                .field("first_instruction", &self.first_instruction.get())
                .field("map", &self.map.get())
                .finish(),
            entries => write!(formatter, "JitSlot::Counting({entries})"),
        }
    }
}

impl JitSlot {
    /// Whether the run loop's push of the body has anything to do with the
    /// JIT out of line (`entered`): true while the body counts its entries
    /// or is compiled, and for the interpreted entry that revives an
    /// abandoned body; false once it is refused or exits at once. A push of
    /// a counting or compiled body pays one load and one compare
    /// (`vm::run_stretch`); a push of an abandoned body counts its entry
    /// here, inline, adding one to its state, so that only the push that
    /// revives it pays the call (`FIRST_ABANDONED`).
    #[inline(always)]
    pub(crate) fn push_is_armed(&self) -> bool {
        let state = self.state.get();
        if state <= COMPILED {
            return true;
        }
        if state < LAST_ABANDONED {
            self.state.set(state + 1);
            return false;
        }
        state == LAST_ABANDONED
    }

    /// Whether an interpreted backward jump in the body has anything to do
    /// with the JIT out of line (`back_edge_ready`): true while the body
    /// counts its entries or is compiled, so that its loop counts its back
    /// jumps or switches into its machine code; false once it is
    /// abandoned, refused or exits at once, which no back jump changes. The
    /// one load and compare the interpreter's backward jump pays inline for
    /// the JIT.
    #[inline(always)]
    pub(crate) fn back_edge_is_armed(&self) -> bool {
        self.state.get() <= COMPILED
    }

    /// Counts an interpreted backward jump towards `threshold`, answering
    /// whether this one reaches it, which starts the count afresh: after
    /// every try, so that a compile the exhausted zone holds, or a switch
    /// the frame could not make, is tried again only as many back jumps
    /// later, each held compile counting towards the next compaction
    /// (`JitState::hold_compile`).
    fn count_back_jump(&self, threshold: u32) -> bool {
        let back_jumps = self.back_jumps.get() + 1;
        if back_jumps < threshold {
            self.back_jumps.set(back_jumps);
            return false;
        }
        self.back_jumps.set(0);
        true
    }

    /// The body's state as the profile counts an interpreted push of it
    /// (`interpreter::counting`): read, never changed, so that counting
    /// decides nothing the JIT does.
    pub(crate) fn profiled_state(&self) -> crate::trace_events::BodyState {
        use crate::trace_events::BodyState;
        match self.state.get() {
            COMPILED => BodyState::Compiled,
            FIRST_ABANDONED..=LAST_ABANDONED => BodyState::Abandoned,
            EXITS_AT_ONCE | REFUSED => BodyState::Refused,
            _ => BodyState::NeverCompiled,
        }
    }

    /// Whether the JIT abandoned the body and has not revived it yet.
    fn is_abandoned(&self) -> bool {
        (FIRST_ABANDONED..=LAST_ABANDONED).contains(&self.state.get())
    }

    /// The interpreted entries left before the abandoned body is revived,
    /// the one that revives it included.
    #[cfg(test)]
    fn entries_before_revival(&self) -> u32 {
        debug_assert!(self.is_abandoned());
        EXITS_AT_ONCE - self.state.get()
    }

    /// Whether the body is compiled, whether or not into this
    /// interpreter's zone: the compare an interpreter's send of a method
    /// makes, after the loads that reach the slot from the method, before
    /// it calls the body's machine code (`Mutator::enter_sent`);
    /// everything else is `called`'s, out of line.
    #[inline(always)]
    pub(crate) fn is_compiled(&self) -> bool {
        self.state.get() == COMPILED
    }

    fn refuse(&self) {
        self.settle(REFUSED);
    }

    /// Counts an exit of the body's machine code that handed its frame to
    /// the interpreter, answering whether the body has just spent its
    /// `EXIT_BUDGET`.
    fn note_exit(&self) -> bool {
        let exits = self.exits.get().saturating_add(1);
        self.exits.set(exits);
        exits >= EXIT_BUDGET && self.state.get() == COMPILED
    }

    /// Halves the count of the body's exits and of its abandonments
    /// (`JitState::decay_exits`), answering the exits: in a run that
    /// allocates, the wait of its next revival by entries shrinks again as
    /// its exits decay (`revival_entries`). Halves each copy's traps too,
    /// so that traps far apart in a long run do not add up to
    /// `TRAP_LIMIT`, as Strongtalk's sweeper decays its uncommon-trap
    /// counters; a copy's version never decays, or a copy that keeps
    /// failing would never reach its last.
    fn decay_exits(&self) -> u32 {
        let exits = self.exits.get() / 2;
        self.exits.set(exits);
        self.abandonments.update(|abandonments| abandonments / 2);
        self.optimized_traps.update(|traps| traps / 2);
        for copy in self.copies.borrow_mut().iter_mut() {
            copy.traps /= 2;
        }
        exits
    }

    /// The version of the copy for `key` -- the row's for a key, the
    /// slot's own for the uncustomized copy, `None` -- 0 for a key with
    /// no row yet.
    fn optimized_version(&self, key: Option<CustomizationKey>) -> u8 {
        match key {
            Some(key) => self.copy_row(key).map_or(0, |row| row.version),
            None => self.optimized_version.get(),
        }
    }

    /// Counts a trap of the copy for `key`, answering its traps now.
    fn count_trap(&self, key: Option<CustomizationKey>) -> u8 {
        let raise = |traps: u8| traps.saturating_add(1);
        match key {
            Some(key) => self.with_copy_row(key, |copy| {
                copy.traps = raise(copy.traps);
                copy.traps
            }),
            None => {
                let traps = raise(self.optimized_traps.get());
                self.optimized_traps.set(traps);
                traps
            }
        }
    }

    /// Raises the version of the copy for `key`, its traps counted from
    /// none at the new one, answering the version raised to; or, for a
    /// copy already past `LAST_VERSION`, which compiled without a trap and
    /// failed all the same, refuses the key for good and answers `None`.
    fn raise_version(&self, key: Option<CustomizationKey>) -> Option<u8> {
        let raise = |version: u8, traps: &mut u8, refused: &mut bool| {
            *traps = 0;
            if version > LAST_VERSION {
                *refused = true;
                return None;
            }
            Some(version + 1)
        };
        match key {
            Some(key) => self.with_copy_row(key, |copy| {
                let raised = raise(copy.version, &mut copy.traps, &mut copy.refused);
                copy.version = raised.unwrap_or(copy.version);
                raised
            }),
            None => {
                let (mut traps, mut refused) = (0, self.optimized_refused.get());
                let raised = raise(self.optimized_version.get(), &mut traps, &mut refused);
                self.optimized_traps.set(traps);
                self.optimized_refused.set(refused);
                if let Some(version) = raised {
                    self.optimized_version.set(version);
                }
                raised
            }
        }
    }

    /// Runs `change` on the row for `key`, which exists.
    fn with_copy_row<T>(
        &self,
        key: CustomizationKey,
        change: impl FnOnce(&mut CustomizedCopy) -> T,
    ) -> T {
        let mut copies = self.copies.borrow_mut();
        let Some(copy) = copies.iter_mut().find(|copy| copy.key == key) else {
            unreachable!("internal: a copy's row is made with its request");
        };
        change(copy)
    }

    fn settle(&self, state: u32) {
        self.state.set(state);
        self.zone.set(0);
        self.forget_optimized();
    }

    /// Forgets the body's optimized code, its one copy and every
    /// customized one, keeping each copy's row (`JitSlot::copies`).
    fn forget_optimized(&self) {
        self.optimized.set(NO_BODY);
        for copy in self.copies.borrow_mut().iter_mut() {
            copy.body = NO_BODY;
        }
    }

    /// Whether the body has a row for some key: only then is a key worth
    /// computing for an entry into it.
    pub(crate) fn has_copies(&self) -> bool {
        !self.copies.borrow().is_empty()
    }

    /// Whether some key's row names an installed copy: only then can the
    /// key of an entry change which code it enters, so that an entry into
    /// a body whose copies are all requested, freed or refused pays for
    /// no key, and an interpreted send into it enters its baseline code
    /// directly (`jit::called`).
    #[inline]
    fn has_installed_copy(&self) -> bool {
        self.copies.borrow().iter().any(|copy| copy.body != NO_BODY)
    }

    /// How many keys' rows name an installed copy, a freed one whose row
    /// still names it included: at most `DISPATCHING_ROWS` of them stand
    /// in the body's dispatching rows.
    #[inline]
    fn installed_copies(&self) -> usize {
        self.copies
            .borrow()
            .iter()
            .filter(|copy| copy.body != NO_BODY)
            .count()
    }

    /// The row for `key`, copied out.
    fn copy_row(&self, key: CustomizationKey) -> Option<CustomizedCopy> {
        self.copies
            .borrow()
            .iter()
            .find(|copy| copy.key == key)
            .copied()
    }

    /// Records the refusal of the copy for `key`, whose row exists.
    fn refuse_copy(&self, key: CustomizationKey) {
        self.with_copy_row(key, |copy| copy.refused = true);
    }

    /// Sets the body of the row for `key`, which exists; an installed
    /// one counts its traps from none, however its predecessor was freed.
    fn set_copy_body(&self, key: CustomizationKey, body: u32) {
        self.with_copy_row(key, |copy| {
            copy.body = body;
            if body != NO_BODY {
                copy.traps = 0;
            }
        });
    }

    /// Puts the body back to counting its entries, from none, its exits
    /// forgotten with its code: a compile that found the zone full, and a
    /// compaction that freed its machine code by its usage (`jit::zone`),
    /// and the revival of an abandoned body (`JitState::decay_exits`,
    /// `JitState::note_abandoned_entry`), leave it to be compiled again at
    /// its next `COMPILE_AT_ENTRY`th entry, as Cog forgets the machine code
    /// of a method it freed. Its abandonments are kept, so that the next
    /// revival waits the longer.
    fn forget(&self) {
        self.settle(0);
        self.exits.set(0);
        self.back_jumps.set(0);
    }

    /// Settles the body abandoned, counting the abandonment, its state
    /// the interpreted entries its revival waits for short of
    /// `EXITS_AT_ONCE` (`FIRST_ABANDONED`).
    fn abandon(&self, revival_base: u32) {
        let abandonments = self.abandonments.get().saturating_add(1);
        self.abandonments.set(abandonments);
        self.settle(EXITS_AT_ONCE - revival_entries(revival_base, abandonments));
    }

    /// Records the body compiled into `zone` at `offset`, its instruction
    /// at program counter 0 at `first_instruction`, the installed body
    /// `map`. Its exits count from none: the budget is that of this
    /// machine code, and a body compiled again into a replaced zone, whose
    /// old code `decay_exits` no longer reaches, does not carry the count
    /// the old code's exits left.
    fn compiled(&self, zone: u64, offsets: [CodeOffset; 2], map: u32) {
        let [offset, first_instruction] = offsets;
        self.exits.set(0);
        self.back_jumps.set(0);
        self.state.set(COMPILED);
        self.zone.set(zone);
        self.offset.set(offset.0);
        self.first_instruction.set(first_instruction.0);
        self.map.set(map);
        self.needed.set(0);
        self.forget_optimized();
    }

    /// Records the body's machine code moved by a compaction's slide
    /// (`jit::zone`) to `offset`, its instruction at program counter 0 to
    /// `first_instruction`, its installed body renumbered `map`, within
    /// the zone it was compiled into. Only where the code lies changes:
    /// the machine code is the same, so its exits keep counting towards
    /// the budget -- which only their decay halves -- and the body stays
    /// compiled, as a compaction may move it however often the zone fills.
    fn relocated(&self, offsets: [CodeOffset; 2], map: u32) {
        debug_assert_eq!(
            self.state.get(),
            COMPILED,
            "internal: a compaction moves only a body its slot names"
        );
        let [offset, first_instruction] = offsets;
        self.offset.set(offset.0);
        self.first_instruction.set(first_instruction.0);
        self.map.set(map);
    }
}

/// The machine offset, from the body's start, at which each instruction's
/// code starts, indexed by program counter: where an exit's program
/// counter resumes in machine code, and, backwards, which instruction a
/// return address lies in; and the offset of every call's return address
/// with the program counter of the send that calls, which the exit's walk
/// over the return addresses in the compiled frames reads.
#[derive(Debug)]
pub(crate) struct ProgramCounterMap {
    /// Ascending: instructions are laid out in program-counter order.
    starts: Vec<u32>,
    /// Each call's return address as an offset from the body's start, and
    /// the program counter of the send that calls; strictly ascending by
    /// offset, as the calls are laid out.
    returns: Vec<CallReturn>,
}

/// Where a call in a body returns to, and the send it is the call of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CallReturn {
    /// The return address, as an offset from the body's start.
    pub(crate) machine_offset: u32,
    /// The program counter of the send whose call returns there.
    pub(crate) program_counter: u32,
}

impl ProgramCounterMap {
    pub(crate) fn new(starts: Vec<u32>, returns: Vec<CallReturn>) -> ProgramCounterMap {
        debug_assert!(
            starts.is_sorted(),
            "internal: instructions are laid out in order"
        );
        debug_assert!(
            returns
                .windows(2)
                .all(|pair| pair[0].machine_offset < pair[1].machine_offset),
            "internal: calls are laid out in order, each returning past the last"
        );
        ProgramCounterMap { starts, returns }
    }

    /// The program counter of the send whose call returns to
    /// `machine_offset`, an offset from the body's start; `None` when no
    /// call of the body returns there. The tests' reading of the map: the
    /// leaves find a return address in `JitState::returns`, filled from it.
    #[cfg(test)]
    pub(crate) fn program_counter_of_return(&self, machine_offset: u32) -> Option<u32> {
        let index = self
            .returns
            .binary_search_by_key(&machine_offset, |call| call.machine_offset)
            .ok()?;
        Some(self.returns[index].program_counter)
    }

    /// Where the instruction at `program_counter` starts: where the run
    /// loop enters the body's machine code at a push (program counter 0)
    /// and at a frame returned to (the instruction after its send). The
    /// body's machine entry, where a compiled call enters it, is its
    /// first byte instead, the callee's prologue (`sends::prologue`).
    pub(crate) fn machine_offset(&self, program_counter: u32) -> Option<u32> {
        self.starts.get(program_counter as usize).copied()
    }

    /// Where each instruction's code starts, by program counter: what a
    /// listing of the code names its positions by.
    pub(crate) fn starts(&self) -> &[u32] {
        &self.starts
    }

    /// The instruction whose code starts at `machine_offset`, if one does.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the exit that materializes frames maps return addresses back"
        )
    )]
    pub(crate) fn program_counter_at(&self, machine_offset: u32) -> Option<u32> {
        // Several instructions start at one offset when all but the last
        // emit nothing; the last of them is the one the code there runs.
        let after = self
            .starts
            .partition_point(|start| *start <= machine_offset);
        let index = after.checked_sub(1)?;
        if self.starts[index] != machine_offset {
            return None;
        }
        u32::try_from(index).ok()
    }
}

/// The code zone of one interpreter and what is installed in it.
struct Zone {
    /// The zone's one writer, which owns it: an install writes through
    /// it, from the run loop or from a leaf while machine code runs, and
    /// an entry runs the code from the zone it shares (`CodeWriter::zone`).
    writer: CodeWriter,
    /// The bytes of the zone code may be installed in: its size, or less
    /// when a test asks for a smaller zone than the reservation's
    /// granularity gives.
    limit: u32,
    /// Where the next body goes.
    next_offset: u32,
    /// Where the first body goes, past the stubs, which never move: where
    /// a compaction slides the survivors down to (`jit::zone`).
    bodies_start: u32,
    entry_stub: CodeOffset,
    /// The stub through which an interpreter's send calls a compiled
    /// callee (`stubs::assemble_call_stub`).
    call_stub: CodeOffset,
    /// The stub through which an interpreter's send calls a block's
    /// compiled body (`stubs::assemble_closure_call_stub`).
    closure_call_stub: CodeOffset,
    exit_stub: CodeOffset,
    /// Where in the exit stub frames that stood go on that are to leave.
    exit_past_standing: CodeOffset,
    /// The stub through which frames that stood through a collection go on
    /// (`stubs::assemble_resume_stub`).
    resume_stub: CodeOffset,
    /// The stub a frame that is to leave its code returns into
    /// (`stubs::assemble_return_stub`).
    return_stub: CodeOffset,
    /// The stub a cell names for a method whose body has no machine code
    /// yet (`stubs::assemble_miss_stub`).
    miss_stub: CodeOffset,
    /// The stub a cell names for a target machine code does not run
    /// (`stubs::assemble_refusing_stub`).
    refusing_stub: CodeOffset,
    /// The stub a `NonLocalReturn`'s template calls to cut the return
    /// (`stubs::assemble_cut_stub`).
    cut_stub: CodeOffset,
    /// The stub a `SendMirror` calls whose row reads frames
    /// (`stubs::assemble_operation_stub`).
    operation_stub: CodeOffset,
    /// The stub a send whose guard is not its cell's calls, and which a
    /// polymorphic site's cell names (`targets::assemble_polymorphic_stub`).
    polymorphic_stub: CodeOffset,
    /// The stub a megamorphic site's cell names
    /// (`targets::assemble_megamorphic_stub`).
    megamorphic_stub: CodeOffset,
    /// The shared tail of every method body's dispatching entry
    /// (`targets::assemble_dispatching_stub`), and the tail that counts
    /// the calls it enters a copy by, which a body compiled while the JIT
    /// counts jumps to.
    dispatching_stub: CodeOffset,
    counting_dispatching_stub: CodeOffset,
    /// The stubs a cell names for a target that is no method with code
    /// (`targets::assemble_accessor_stubs`).
    accessors: AccessorStubs,
}

impl Zone {
    /// The bytes bodies may take: the zone's past its stubs.
    fn room(&self) -> u32 {
        self.limit.saturating_sub(self.bodies_start)
    }

    /// Whether the zone could hold `code` with every other body freed.
    fn holds_when_empty(&self, code: &ns_assembler::Assembled) -> bool {
        (self.bodies_start)
            .checked_next_multiple_of(code.alignment.max(BODY_ALIGNMENT))
            .zip(u32::try_from(code.bytes.len()).ok())
            .and_then(|(start, length)| start.checked_add(length))
            .is_some_and(|end| end <= self.limit)
    }
}

/// Where each accessor stub lies in the zone
/// (`targets::assemble_accessor_stubs`).
struct AccessorStubs {
    /// The getter of each field that has one, by field.
    getters: Vec<CodeOffset>,
    /// The setter of each field that has one, by field.
    setters: Vec<CodeOffset>,
    /// The quick method answering each parameter position that has one,
    /// by position.
    parameters: Vec<CodeOffset>,
    /// The method whose fast path is each mirror row, by row.
    mirror_methods: Vec<CodeOffset>,
    /// The method whose fast path is a row with a stub of its own, by
    /// the stub's index (`builtins::primitive::row_stub_index`).
    row_stubs: Vec<CodeOffset>,
    nil: CodeOffset,
    true_constant: CodeOffset,
    false_constant: CodeOffset,
    receiver: CodeOffset,
    /// The leaf stub, which runs `act`'s arm through the leaf shim.
    act: CodeOffset,
    /// The getter of a private or `super` chain of each field that has
    /// one, by field.
    guarded_getters: Vec<CodeOffset>,
    /// The setter of a private or `super` chain of each field that has
    /// one, by field.
    guarded_setters: Vec<CodeOffset>,
    /// The nested class accessor of each hidden slot that has one, by
    /// slot.
    nested_classes: Vec<CodeOffset>,
    /// The nested class accessor of a private or `super` chain of each
    /// hidden slot that has one, by slot.
    guarded_nested_classes: Vec<CodeOffset>,
    /// The closure stub of a block row of each arity, by arity
    /// (`targets::ClosureStub::ClosureValue`).
    closure_values: Vec<CodeOffset>,
    /// The closure stub of `^<parameter> value`, by
    /// `targets::parameter_stub_index` (`targets::ClosureStub::ValueOfParameter`).
    values_of_parameters: Vec<CodeOffset>,
    /// The closure stub of `^<parameter> cull: self`, by
    /// `targets::parameter_stub_index` (`targets::ClosureStub::CullParameter`).
    culls: Vec<CodeOffset>,
    /// The accessor of each builtin class, by `BuiltinClass as usize`.
    builtin_classes: Vec<CodeOffset>,
}

/// Why a body was not compiled. It stays interpreted for good, but for a
/// full zone's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// More instructions than a program counter of the map holds.
    TooManyInstructions,
    /// The assembler could not lay the body out, for the reason it
    /// names; `None` in a build without a JIT (`cfg(ns_jit)` unset),
    /// where nothing is assembled.
    Unassembled(Option<ns_assembler::AssemblyError>),
    /// No room left in the zone, or its memory could not be committed:
    /// the body counts its entries again, and the zone is compacted at
    /// the next safepoint (`jit::zone`).
    ZoneFull,
    /// More bytes than the zone holds past its stubs, so that no
    /// compaction could make room for the body.
    TooLarge,
    /// The code exits before it reaches a return, a compiled send or a
    /// backward jump (`JitStatistics::bodies_exiting_at_once`).
    ExitsAtOnce,
    /// The registers dead at each of the body's instructions, which an
    /// optimizing compile takes at once, or at each step of the graph with
    /// what it inlines, come to more ranges than it may hold
    /// (`leftovers::RegisterSets::answer`, `snapshot::RangesLeft`), and for
    /// good: only a body of tens of thousands of registers comes to that.
    TooManyDeadRegisters,
    /// The registers of an optimizing compile's graph times its steps are
    /// more than it may hold something of
    /// (`optimizing::build::REGISTER_STEPS_LIMIT`), or the values it keeps in
    /// slots reach past the last word of a frame a description names
    /// (`optimizing::allocate::Allocation::too_wide`); and for good.
    TooManyRegisters,
    /// The body asks for its own activation (`MachineCall::OwnActivation`),
    /// which gives its frame an object inline: only the baseline's twin does
    /// that for a frame no block names; and for good.
    MakesItsActivation,
    /// An optimizing compile failed a check of its own, which a build
    /// without debug assertions answers with a refusal rather than a
    /// panic: the check's source file and line
    /// (`optimizing::internal_failures`).
    Internal(&'static str),
}

#[cfg(ns_jit)]
impl Refusal {
    /// Whether the code or its frame came out larger than something holds, so
    /// that a smaller copy of the same body may be taken.
    fn is_for_size(self) -> bool {
        use ns_assembler::AssemblyError;
        matches!(
            self,
            Refusal::TooManyRegisters
                | Refusal::TooLarge
                | Refusal::Unassembled(Some(
                    AssemblyError::BranchOutOfReach(_) | AssemblyError::CodeTooLarge
                ))
        )
    }
}

/// A call a compiled frame's return address names, as one lookup finds it
/// (`JitState::return_call`): where it stands, and what a walk of the
/// compiled frames takes its step to the calling frame by, so that a step
/// looks nothing up again and upgrades no body for it.
#[derive(Clone, Copy)]
pub(crate) struct ReturnCall {
    /// The installed body the call lies in, by its index in `bodies`.
    body: u32,
    /// The send's program counter, in the body of the inlined scope the
    /// call stands in, if it stands in one.
    pub(crate) program_counter: u32,
    /// The call's placement (`materialize::caller_of`): the register of the
    /// calling frame it lays its callee's register 0 on -- the first of its
    /// slots, or that many words before the frame's end
    /// (`FrameLayout::callee_register`) --, and how many arguments it places
    /// there.
    pub(crate) callee_register: u32,
    pub(crate) argument_count: u16,
    /// How many arguments the calling frame's own body takes, past which
    /// the frame keeps its own return address
    /// (`materialize::return_address_place`).
    pub(crate) frame_arguments: u16,
    /// Whether the calling frame is itself a block's, which a call from
    /// machine code laid past its send's slots (`InstalledBody::is_block`).
    pub(crate) from_a_block: bool,
    /// How many inlined scopes the calling frame stands for, beside its own
    /// body's activation, and where that body stands (`ReturnSite`): what the
    /// pop of such a frame needs (`jit::cut`), read with the call, so that no
    /// description is decoded for it.
    pub(crate) inlined_depth: u16,
    pub(crate) own_program_counter: u32,
    /// The send's selector.
    pub(crate) selector: crate::Symbol,
}

/// What an unwind that popped a frame above compiled ones that stand does with
/// those (`held::uncover`).
#[derive(Clone, Copy)]
#[cfg_attr(
    not(ns_jit),
    expect(dead_code, reason = "no compiled frame stands without a JIT")
)]
pub(crate) enum Passes {
    /// It goes on in the topmost, which is made the interpreter's.
    None,
    /// It pops them down to this one, or to the end of the run.
    DownTo(Option<crate::heap::walk::PhysicalFrame>),
    /// It pops them down to this one, whose own body it ends in with a value,
    /// and this one as well: the value goes where the frame's return would
    /// take it.
    Through(crate::heap::walk::PhysicalFrame),
}

/// What takes the value of an unwind that popped the frame it ends in where
/// that one stood (`Passes::Through`).
#[derive(Clone, Copy)]
#[cfg_attr(
    not(ns_jit),
    expect(dead_code, reason = "no compiled frame stands without a JIT")
)]
pub(crate) enum ArrivedAbove {
    /// The compiled frame that called it, which stands on top of the stack.
    Standing,
    /// The interpreter's frame on top of the stack, which called it.
    Interpreted,
}

/// What a call's return address says of its send (`JitState::returns`).
#[derive(Clone, Copy)]
struct ReturnSite {
    /// The installed body the call lies in, by its index in `bodies`.
    body: u32,
    /// The send's program counter.
    program_counter: u32,
    /// The send's first argument slot, on which its callee's frame lies.
    argument_base: u16,
    /// How many arguments the send has.
    argument_count: u16,
    /// Register 0's number in the calling frame of the inlined scope the
    /// call stands in, 0 for the frame's own scope.
    scope_offset: u16,
    /// How many inlined scopes the calling frame stands for there, each an
    /// activation the call added to the depth count (`BodyAssembler::call_send`).
    inlined_depth: u16,
    /// Where the calling frame's own body stands: the call's program counter,
    /// or that of the send inlined at which the call lies.
    own_program_counter: u32,
    /// The send's selector.
    selector: crate::Symbol,
}

/// What a call's return address says of its send, for the leaves a callee
/// calls (`JitState::call_site`).
#[derive(Clone, Copy)]
pub(crate) struct CallSiteOperands {
    pub(crate) program_counter: u32,
    pub(crate) argument_count: u16,
    pub(crate) selector: crate::Symbol,
}

/// The index of an installed body in `JitState::bodies`, which a compaction
/// changes.
pub(crate) type BodyIndex = u32;

/// What may still use an installed body's machine code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BodyState {
    /// Whatever holds its address may enter it: a push, a cell, a row, a
    /// switch, a transfer.
    Entrant,
    /// Nothing enters it any more (`JitState::unlink`), but a frame may
    /// still stand in it, whose return address leads there: its return
    /// sites, its descriptions, and the code ids, the applications and the
    /// literal rows it names stay, so that whoever looks at such a frame
    /// reads what it was compiled with.
    NotEntrant,
    /// No frame stands in it either (`JitState::reclaim`): nothing of it is
    /// left but its bytes, all stops, whose room the next compaction gives
    /// to other bodies.
    Reclaimed,
}

/// A body installed in the zone: which body, where its code lies, and its
/// program-counter map.
struct InstalledBody {
    /// The body itself, held weakly so that its code still dies with its
    /// mixin's row: the zone keeps no body alive but one a frame may still
    /// stand in after it was unlinked (`kept`). Not its code id, which a
    /// full collection may free and mint again for another body; the id is
    /// asked of the heap whenever it is wanted (`JitState::body_at`). An
    /// allocation a `Weak` points to is never reused while the `Weak`
    /// lives, so a body that died answers nothing rather than another.
    code: Weak<CompiledCode>,
    /// The method the body is the body of, when it is one's, held weakly
    /// as the body is: a frame materialized for it names it through its
    /// code's row (`materialize`). Neither upgrade fails while a frame runs
    /// the body -- and so while a return address into it lies in a frame:
    /// the frame names the body's row of the heap's code
    /// table (`heap/tables.rs`'s `CodeEntry`), which holds the code and its
    /// method, and a full collection reclaims no row a frame names. The
    /// exit's walk therefore treats a failed upgrade as unreachable; a
    /// change that frees or replaces a row a frame still names must keep
    /// both alive instead.
    method: Option<Weak<MixinMethod>>,
    /// The body and its method, held from its unlinking to its reclaiming:
    /// the program may have dropped both, by an edit or with its module,
    /// while a frame that stands in the code still reads them, and the
    /// body's literal rows, which live as long as it does
    /// (`heap/literal_rows.rs`). `None` for a body whose code died before
    /// it was unlinked, in which nothing can stand.
    kept: Option<(Rc<CompiledCode>, Option<Rc<MixinMethod>>)>,
    /// The feedback base the body's sends' cells lie from: its machine code
    /// is entered only by an activation with that base. A slide of the site
    /// ranges moves it, and the code with it
    /// (`JitState::rewrite_moved_bases`).
    feedback_base: FeedbackBase,
    /// The feedback base the code was assembled against: what a listing
    /// assembles it again against (`frame_code_listing`), since a place's
    /// length is its first value's.
    #[cfg(ns_jit)]
    assembled_base: FeedbackBase,
    /// The places of the code that name its feedback sites, ascending,
    /// eight bytes each: one a send or initializer invocation through a cell
    /// and one a closure made.
    #[cfg(ns_jit)]
    site_places: Vec<site_places::SitePlace>,
    /// Where each operation of the code starts, from the body's start
    /// (`Assembled::operation_starts`): what the check of `site_places`
    /// searches (`site_places::check`), which so takes no operand for an
    /// instruction and nothing from the list it checks.
    #[cfg(all(ns_jit, debug_assertions))]
    operation_starts: Vec<u32>,
    /// Whether the code may reify its frame and keeps the words its
    /// prologue, its transfer and its templates wrote
    /// (`MachineFrame::reifies`): a body's twin (`baseline::BodyCopy::Twin`),
    /// and optimized code that makes a block over its frame
    /// (`optimizing::graph::Graph::reifying`). Whether a frame reifies is
    /// decided by the code it runs.
    reifies: bool,
    /// Whether optimized code takes in a frame that keeps its registers
    /// for a block made outside it
    /// (`optimizing::graph::Graph::takes_kept_blocks`).
    #[cfg(ns_jit)]
    takes_kept_blocks: bool,
    /// A lean body's twin, by its index in `bodies`, once a transfer or a
    /// resumption compiled it (`compile_twin`); `None` for a twin.
    twin: Option<u32>,
    /// A twin's lean body, by its index in `bodies`; `None` for a lean
    /// body. A twin is freed with its lean body, moves on its own and
    /// is named by no cell and no machine entry row.
    lean: Option<u32>,
    /// A lean body's transfers (`closures::transfer_to_twin`), each the program
    /// counter of a `MakeClosure` and the offset from the body's start of
    /// the data word holding the twin's address of it: 0 while the body
    /// has no twin.
    twin_transfers: Vec<TwinTransferWord>,
    /// The bytes a compile of a lean body's twin needed, its alignment's slack
    /// included, when it last found no room; 0 if none did, as
    /// `JitSlot::needed` is the lean body's.
    twin_needed: u32,
    /// The settings the body was compiled under.
    settings: CompileSettings,
    /// The offsets of its first byte and of the byte past its last.
    start: u32,
    end: u32,
    /// The offsets of its first data word (`MacroAssembler::take_body_words`),
    /// past its last instruction, and of the byte past its last word, short
    /// of the padding after them; both `end` for a body that has none.
    words: u32,
    words_end: u32,
    /// The bytes from the body's start to the end of its last instruction, what
    /// aligns its data words not counted: where a listing of it stops
    /// (`standing_code_listing`).
    #[cfg(ns_jit)]
    instructions_end: u32,
    map: ProgramCounterMap,
    /// The multiple of bytes the body starts at, its assembler's alignment
    /// or `BODY_ALIGNMENT`, whichever is the greater: a compaction keeps it
    /// there, so that its data words stay on cache lines of their own.
    alignment: u32,
    /// Cog's `cmUsageCount` (`jit::zone`): born at `zone::INITIAL_USAGE`,
    /// raised by a cell or a machine entry row written to name the body,
    /// set to `zone::MAXIMUM_USAGE` while an activation runs it, halved by
    /// every compaction; a compaction short of room frees the least used
    /// first.
    usage: Cell<u8>,
    /// Whether anything may enter the body, or a frame still stand in it.
    state: BodyState,
    /// The offset from the body's start of the data word its spends of
    /// the optimization budget read the row's address from
    /// (`MacroAssembler::spend_budget`), which a compaction keeps; `None`
    /// for code that spends none.
    budget_word: Option<u32>,
    /// Whether the code is a body's baseline code -- a lean body or its
    /// twin -- or its optimized code.
    tier: Tier,
    /// Optimized code's baseline body, the lean one, by its index in
    /// `bodies`; `None` for baseline code. Optimized code has no twin of
    /// its own: its transfers go into its baseline body's twin. It is
    /// freed whenever its baseline body is, and alone only when its own
    /// exits abandon it (`abandon_optimized`), the baseline body staying;
    /// a compaction's freeing by usage judges the pair as one.
    baseline: Option<u32>,
    /// The offset from the body's start where the run loop's push enters
    /// it, past the prologue a compiled call enters at.
    push_entry: u32,
    /// How many times optimized code handed its frame to the interpreter
    /// (`EXIT_BUDGET`): its own count, so that its exits abandon it alone
    /// and never its baseline code, whose slot counts the baseline's
    /// (`count_exit`). Unused for baseline code.
    exits: Cell<u32>,
    /// Whether what this code says no longer holds: optimized code that was
    /// retired or invalidated, and any body a slot of which a breakpoint
    /// patched or restored. No frame that stands in it is to go on in it
    /// (`leaving`), as one may in any other body unlinked, whose code is as
    /// good as it was.
    #[cfg(ns_jit)]
    given_up: bool,
    /// The sites optimized code trapped at, each by its family's feedback
    /// base, which a slide moves with the code
    /// (`JitState::rewrite_moved_bases`), and its index: a second trap at
    /// one is a check the copy expressed failing again, which retires it
    /// (`count_trap`). The site's trapped bit cannot say so, since every
    /// copy of the body or inlining it shares it, and a copy compiled while it
    /// was clear expressed the check all the same. Empty for baseline
    /// code.
    trapped_sites: RefCell<Vec<(FeedbackBase, u32)>>,
    /// The bytes a compile of the body's optimized code needed, its
    /// alignment's slack included, when it last found no room; 0 if none
    /// did, as `JitSlot::needed` is the lean body's own and `twin_needed`
    /// its twin's. Unused but for a lean body.
    optimized_needed: u32,
    /// The key a customized copy was compiled for, whose row in its
    /// slot's `copies` names it while it is current; `None` for baseline
    /// code and for a body's one uncustomized copy.
    key: Option<CustomizationKey>,
    /// A method's lean body's dispatching entry and its data words
    /// (`targets::emit_dispatching_entry`); `None` for every other code.
    dispatching: Option<InstalledDispatching>,
    /// What optimized code keeps of its interrupt points; `None` for
    /// baseline code.
    metadata: Option<Rc<OptimizedMetadata>>,
    /// `Installed::described`, beside the row's other words, since a leaf
    /// asks it of every body.
    described: bool,
    /// Optimized code's deepest chain of inlined scopes, which a push into
    /// it holds the depth limit to (`entered`); 0 for code that inlines
    /// nothing.
    deepest_chain: u16,
    /// How far the code's frame reaches on the activation stack, which every
    /// entry into it holds the stack's room to, and where its raw area lies
    /// (`r[vm.machine.raw-area]`).
    layout: FrameLayout,
    /// How many arguments the body takes.
    argument_count: u16,
    /// Whether the body is a block's, whose frame a closure stub lays past
    /// its send's slots (`materialize::caller_of`).
    is_block: bool,
    /// What optimized code relied on beyond its own body and its key,
    /// whose change frees it at once; nothing for baseline code.
    dependencies: CopyDependencies,
    /// Optimized code's polls whose loop's head a frame may enter, by offsets
    /// from the body's start, which a compaction keeps; none for baseline
    /// code.
    #[cfg(ns_jit)]
    polls: Vec<optimizing::emit::PollEntry>,
    /// Optimized code's exits a frame of it may stand at while a collection
    /// runs, ascending (`standing`), by offsets as `polls`; none for
    /// baseline code, whose polls hold every value in its frame.
    #[cfg(ns_jit)]
    stands: Vec<optimizing::emit::StandingExit>,
    /// Which of its state's installs this was, counted from the first:
    /// what tells a copy a trap threw a frame out of from one installed for
    /// the same body and key since (`held_out_of`).
    #[cfg(ns_jit)]
    installation: u64,
}

/// A method's lean body's dispatching entry as installed: the offsets
/// from the body's start of the entry and of its two data words, which a
/// compaction keeps, and the address of the dispatching rows the rows'
/// word names (`heap/optimized_copies.rs`): the vacant block's until the
/// JIT points it at the block of the body's code id.
#[derive(Clone, Copy, Debug)]
struct InstalledDispatching {
    entry: u32,
    rows_word: u32,
    tail_word: u32,
    rows: u64,
}

/// Which of the JIT's two compilers made a body's machine code
/// (`docs/design/execution.md`, "The optimizing JIT"). Optimized
/// code lives beside its body's baseline code, never in its place: a push,
/// a compiled call and a machine entry row enter it, while a frame that
/// goes on mid-body -- returned to, switched at a back edge, resumed after
/// a safepoint -- enters the baseline code, the only code with an entry at
/// every instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    Baseline,
    Optimized,
}

/// The settings of the JIT's state a body was compiled under, which its
/// twin is compiled under too, so that both copies are the same lowering
/// however a test changed the state between them
/// (`JitState::set_counting`, `JitState::set_futures_exit`).
#[derive(Clone, Copy, Debug)]
struct CompileSettings {
    counting: bool,
    futures_exit: bool,
    /// Whether the code records its annotations for a listing
    /// (`MacroAssembler::set_annotating`), which changes no byte of it: a
    /// twin takes the state's at its own compile, not its lean body's.
    annotate: bool,
    /// The body's first row in the literal table (`Heap::literal_base`),
    /// which its `LoadLiteral` templates read their literals' objects
    /// from; `None` for a body the table has no range for, whose literals
    /// the step leaf makes. The body's range lasts as long as the body, so
    /// the twin and a listing assembled again take it from here.
    literal_base: Option<u32>,
}

/// A lean body's `MakeClosure` and its transfer word: the instruction's
/// program counter, and the word's offset from the body's start, which a
/// compaction keeps.
#[derive(Clone, Copy, Debug)]
struct TwinTransferWord {
    program_counter: u32,
    offset: u32,
}

impl InstalledBody {
    /// Whether anything may still enter the body.
    fn is_entrant(&self) -> bool {
        self.state == BodyState::Entrant
    }

    /// Counts an exit of the body, optimized code, against its own budget,
    /// answering whether it has just spent its `EXIT_BUDGET`.
    #[cfg(ns_jit)]
    fn note_exit(&self) -> bool {
        let exits = self.exits.get().saturating_add(1);
        self.exits.set(exits);
        exits >= EXIT_BUDGET
    }

    /// Whether the body is gone: nothing enters it and no frame stands in
    /// it.
    fn is_reclaimed(&self) -> bool {
        self.state == BodyState::Reclaimed
    }

    /// Raises the usage of a body a cell or a machine entry row is written
    /// to name, while it is below `zone::LINKED_USAGE_CEILING`, as Cog
    /// raises a linked send's target below `CMMaxUsageCount / 2`
    /// (`incrementUsageOfTargetIfLinkedSend`, `cogitX64SysV.c:9207-9208`):
    /// only the active bodies reach the maximum.
    fn note_linked(&self) {
        let usage = self.usage.get();
        if usage < zone::LINKED_USAGE_CEILING {
            self.usage.set(usage + 1);
        }
    }

    /// The body's bytes in the zone: its code, its data words and the
    /// padding after them.
    fn size(&self) -> u32 {
        self.end - self.start
    }

    /// Whether the optimized code may go on in a frame that has its object
    /// already, one that keeps its registers for a block if `marked`: any
    /// copy takes one that keeps none, whose object the run loop ends where
    /// the code's returns do not (`Heap::end_taken_over`); one that
    /// keeps them, only a copy that shares them with the block and whose
    /// returns, which alone can still read them, divorce it.
    #[cfg(ns_jit)]
    fn takes_reified(&self, marked: bool) -> bool {
        !marked || self.reifies && self.takes_kept_blocks
    }

    /// The instances guards of the applications an optimized copy depends
    /// on, each once: its recorded dependencies' and its key's two, under
    /// which the dependency index lists it (`JitState::dependents`);
    /// nothing for baseline code, which relies on no application.
    #[cfg(ns_jit)]
    fn depended_on_guards(&self) -> Vec<DispatchId> {
        let key_guards = self
            .key
            .into_iter()
            .flat_map(|key| [key.receiver, key.entered]);
        let mut guards: Vec<DispatchId> = Vec::new();
        for guard in self
            .dependencies
            .applications
            .iter()
            .copied()
            .chain(key_guards)
        {
            if guard != DispatchId::NONE && !guards.contains(&guard) {
                guards.push(guard);
            }
        }
        guards
    }
}

/// An installed copy of optimized code as the dependency index lists it
/// (`JitState::dependents`): its body and key, which an invalidation frees it
/// by. Listed by which of the state's installs it was, which tells it from a
/// copy installed for the same body and key after it was freed, and by which it
/// leaves the lists without a walk of them, however many copies an application
/// has.
#[cfg(ns_jit)]
#[derive(Clone)]
struct CopyHandle {
    code: Weak<CompiledCode>,
    key: Option<CustomizationKey>,
}

/// What an invalidation frees of what relied on a change: the body and
/// key of every copy.
#[cfg(ns_jit)]
pub(crate) type Dependents = Vec<(Rc<CompiledCode>, Option<CustomizationKey>)>;

/// The JIT's state in one interpreter, held by its `Mutator` beside the
/// inline caches, since the run loop reaches only the mutator: the code
/// zone and its stubs, the bodies installed in it, whether the JIT is on,
/// and its statistics.
pub(crate) struct JitState {
    /// `None` when this build has no JIT (`cfg(ns_jit)` unset), the process
    /// refuses one (`refusal`), the JIT is turned off by
    /// `NS_NEXT_NO_JIT=1`, or the zone could not be reserved.
    zone: Option<Zone>,
    /// The interpreter's cage, in whose code regions every zone is
    /// reserved while they are free (`heap::layout`).
    layout: crate::heap::layout::Layout,
    /// Why the JIT is off though it was wanted: the process refuses
    /// machine code (`refusal`), or the zone could not be reserved, as the
    /// error says (`Interpreter::jit_unavailable`).
    /// `None` while it runs, and while it is off because it was not
    /// wanted.
    unavailable: Option<String>,
    /// Every body compiled into the zone, indexed by the slot's `map`, in
    /// the order they were installed, which is ascending by offset: an
    /// install appends.
    bodies: Vec<InstalledBody>,
    /// Every call's return address in the zone, as an offset from its
    /// base, with what the leaves a callee calls read of the send:
    /// looked up by the return address the callee finds on the native
    /// stack, as a binary search over `bodies` and then over the body's
    /// returns, which the leaf stub's leaf made on every call, was not.
    returns: IdentityMap<u32, ReturnSite>,
    /// How many times `returns` was asked, which a test holds a walk's
    /// growth to.
    #[cfg(test)]
    return_lookups: Cell<u64>,
    /// The bodies the last lookups by an address inside the code found
    /// (`installed_index_at`), so that a leaf handed the code's own
    /// address rather than a call's return address finds its body
    /// without the search over `bodies` (`BodyLookup`).
    body_lookup: BodyLookup,
    /// Whether bodies are compiled and entered: never without a zone.
    enabled: bool,
    /// Whether machine code counts its backward jumps
    /// (`JitStatistics::machine_back_edges`).
    counting: bool,
    statistics: JitStatistics,
    /// Whether a body exiting at once is installed all the same, so
    /// that a test fills a zone, or compiles a body anew, and the stress mode
    /// `COMPILE_EARLY` runs the entry stub and the exit on every push, whatever
    /// the body's code.
    install_bodies_exiting_at_once: bool,
    /// Whether `MakeFuture` lowers to an exit in the bodies compiled from
    /// now on (`set_futures_exit`).
    futures_exit: bool,
    /// The entry that compiles a body: its first under the stress mode
    /// `COMPILE_EARLY`.
    compile_at_entry: u32,
    /// The interpreted backward jump that compiles a body
    /// (`COMPILE_AT_BACK_JUMP`, but in a test that sets another).
    compile_at_back_jump: u32,
    /// The exit's walk over the compiled frames' return addresses, while
    /// the exit stub makes it (`materialize`).
    #[cfg(ns_jit)]
    pub(crate) walk: materialize::Walk,
    /// What the exit's walk found on the activation stack, while the exit
    /// stub makes it: where each compiled frame lies and the call it made
    /// (`materialize::walk_exit`).
    #[cfg(ns_jit)]
    pub(crate) raw_walk: materialize::RawWalk,
    /// The last stretch of frames that stood, as `standing::describe` read
    /// it: read by nothing, kept for its lists' room.
    #[cfg(ns_jit)]
    pub(crate) last_stretch: standing::Description,
    /// The held stretches as the last collection read them, their room kept
    /// alike (`standing::describe_held`).
    #[cfg(ns_jit)]
    pub(crate) last_held: standing::Description,
    /// What their frames name by number, while a collection runs.
    #[cfg(ns_jit)]
    pub(crate) held_names: standing::NamedByFrames,
    /// The compiled frames that stand while the run loop's safepoint
    /// collects or moves objects; `None` at every other time.
    #[cfg(ns_jit)]
    pub(crate) standing: Option<standing::Standing>,
    /// The frames that leave their code once their callee returns, the
    /// innermost last (`leaving`).
    #[cfg(ns_jit)]
    pub(crate) leaving: leaving::LeavingRecords,
    /// The stretches of compiled frames that stand below frames the
    /// interpreter runs, the innermost last (`held`).
    #[cfg(ns_jit)]
    pub(crate) held: Vec<held::HeldStretch>,
    /// Which of them was found last (`held::first_from`).
    #[cfg(ns_jit)]
    held_found: Cell<usize>,
    /// What the code says of the frames that wait for a call to return to an
    /// address or left the code there, by it: of each met since the last
    /// collection, so that a walk, an unwind, an exit, a rebuilding and whoever
    /// comes there again read a description once. At most one for each place in
    /// the code the zone holds that a call returns to or that hands its own
    /// address over, as an exit does: how often code runs adds none, and a body
    /// reclaimed takes them all.
    #[cfg(ns_jit)]
    described: IdentityMap<u64, Rc<materialize::Described>>,
    /// Which handler each search for one found that machine code asked for
    /// since it was entered (`operations::found_before`).
    #[cfg(ns_jit)]
    handlers_found: operations::HandlersFound,
    /// How many descriptions were read for it, which a test holds a walk's
    /// growth to.
    #[cfg(all(test, ns_jit))]
    descriptions_read: Cell<u64>,
    /// How many points of optimized code were decoded, for that or for anything
    /// else.
    #[cfg(all(test, ns_jit))]
    points_decoded: Cell<u64>,
    /// The bodies those frames stand in.
    #[cfg(ns_jit)]
    pub(crate) stood_in: held::StoodIn,
    /// The mark in the stretch of frames that runs, or that stopped, if it has
    /// one: the held ones have their own.
    #[cfg(ns_jit)]
    pub(crate) mark: Option<Box<held::Mark>>,
    /// What the exit being taken leaves standing, from its walk until the run
    /// loop's side has it (`held::hold`).
    #[cfg(ns_jit)]
    pub(crate) to_hold: Option<held::ToHold>,
    /// Whether every safepoint is to find the interpreter's frames, for a
    /// stress mode that does there what no frame stands through, or for a
    /// test (`standing::stands`).
    #[cfg(ns_jit)]
    pub(crate) every_safepoint_exits: bool,
    /// Whether a test has every safepoint of the run loop free every
    /// optimized copy before it collects, as `DISCARD_OPTIMIZED`'s
    /// rounds do.
    #[cfg(all(test, ns_jit))]
    pub(crate) copies_freed_at_safepoints: bool,
    /// What a test has the next safepoints do that frames stand through, one
    /// after another.
    #[cfg(all(test, ns_jit, debug_assertions))]
    pub(crate) at_standing_safepoints: std::collections::VecDeque<leaving::AtSafepoint>,
    /// The stretch's entry frame, where it withheld an arming until the
    /// stretch ends (`budget_spent`), which the exit that ends it makes again
    /// (`settle_after_exit`). `None` between two stretches.
    #[cfg(ns_jit)]
    pub(crate) withheld_by: Option<crate::heap::walk::PhysicalFrame>,
    /// The frames of optimized code a trap's exit left, outermost first,
    /// while the exit is taken: noted by its walk (`mark_trapped_frames`).
    #[cfg(ns_jit)]
    pub(crate) trapped_out: Vec<materialize::TrappedOut>,
    /// The cut's walk over the compiled frames' return addresses, while
    /// the cut stub makes it (`cut`).
    #[cfg(ns_jit)]
    pub(crate) cut: cut::CutWalk,
    /// The innermost frame the last walk materialized, for the run loop to
    /// go on with (`take_walked`).
    pub(crate) walked: Option<ActivationReference>,
    /// The body the innermost frame the last walk materialized stood in,
    /// which its exit counts against (`count_exit`): that of the exit's
    /// instruction, or, for a refused push, the one the caller's call
    /// returns into. Cleared with `walked` before every entry.
    pub(crate) walked_in: Option<BodyIndex>,
    /// The frame of the optimized copy the last exit left, when the exit
    /// left it inside an inlined scope, which the walk materialized as the
    /// innermost frame above it: the frame whose copy the exit counts
    /// against (`resumption_after_exit`). Cleared with `walked`.
    pub(crate) exited_physical: Option<ActivationReference>,
    /// How many bodies this state installed (`InstalledBody::installation`).
    #[cfg(ns_jit)]
    installations: u64,
    /// What a test runs wherever a frame returned to is about to go back into
    /// its machine code, before its room is asked for (`resumed`).
    #[cfg(all(test, ns_jit))]
    before_resumption: Option<fn(&mut Mutator<'_>)>,
    /// What a test runs wherever control comes back to a frame that stands in
    /// machine code, which is made the interpreter's there if it says so:
    /// before that and after it (`held::returned_into`).
    #[cfg(all(test, ns_jit))]
    rebuild_at_return: Option<held::RebuildAtReturn>,
    /// What a test runs on a frame an exit at a poll made the interpreter's,
    /// once the safepoint is served and before the frame may switch
    /// (`vm::after_safepoint`), and that frame until then.
    #[cfg(all(test, ns_jit))]
    pub(crate) after_poll_exit: Option<inlining_tests::PollHook>,
    #[cfg(all(test, ns_jit))]
    pub(crate) left_at_poll: Option<inlining_tests::LeftAtPoll>,
    /// What a test runs before a search for a handler
    /// (`builtins::activation`).
    #[cfg(all(test, ns_jit))]
    pub(crate) before_search: Option<fn(&mut Mutator<'_>)>,
    /// Whether the row that begins that search runs as it does without a hook,
    /// called with the frames standing (`jit::operations`), where the hook does
    /// not look from the interpreter's innermost frame down.
    #[cfg(all(test, ns_jit))]
    pub(crate) searches_stand: bool,
    /// Whether optimized code compiled from now on gives no poll an entry,
    /// so that a test reaches the exit of a poll without one
    /// (`MacroAssembler::set_refuse_poll_entries`).
    #[cfg(all(test, ns_jit))]
    pub(crate) refuse_poll_entries: bool,
    /// Whether optimized code compiled from now on fills the header words
    /// no description lists after every call
    /// (`MacroAssembler::set_unlisted_words`).
    #[cfg(all(test, ns_jit))]
    pub(crate) fill_unlisted_words: bool,
    /// Whether every optimizing compile of a copy from now on fails a
    /// check of its own, guarded as a build without debug assertions
    /// guards it, so that a test of any build reaches the refusal an
    /// internal failure makes (`optimizing::internal_failures`).
    #[cfg(all(test, ns_jit))]
    pub(crate) fail_optimizing_compiles: bool,
    /// What a test records of every exit's stack and every send a leaf
    /// decides, once it asks (`inlining_tests`).
    #[cfg(all(test, ns_jit))]
    pub(crate) recorder: Option<inlining_tests::Recorder>,
    /// Whether the last call was refused for a callee without machine code
    /// that the interpreter could not run above its caller either: a refusal
    /// that says nothing of the caller's code (`resumption_after_exit`).
    /// Cleared with `walked` before every entry.
    pub(crate) refused_for_an_uncompiled_callee: bool,
    /// The callee the exit under way pushed for the interpreter above the
    /// frames that called it (`interpreted_calls`).
    #[cfg(ns_jit)]
    interpreted_callee: Option<interpreted_calls::InterpretedCallee>,
    /// The unwind a row ended in that the code just left called
    /// (`operations`), until the run loop takes it up.
    #[cfg(ns_jit)]
    unwind: Option<operations::UnwindOfARow>,
    /// Whether the stress mode `INTERPRET_CALLEES` is on: then no cell names a
    /// body or a closure stub, but the refusing stub or the miss stub
    /// (`hands_over_for_stress`), whose leaf sends the calls of optimized code to
    /// the interpreter (`refuses_for_stress`).
    #[cfg(debug_assertions)]
    interprets_callees: bool,
    /// Whether the cut declined the last non-local return because a debugger
    /// follows the frames it would pop (`cut::cut`): the debugger's exit, not
    /// the code's, which counts against no budget (`resumption_after_exit`).
    /// Cleared with `walked` before every entry.
    pub(crate) cut_declined_for_the_debugger: bool,
    /// The block every entry hands machine code (`stubs::BlockWord`), kept
    /// from one entry to the next: an entry writes only the words that
    /// name its frame and its code, the others when `block_stale` says
    /// what they name has changed. Shared by an `Rc`, which an entry clones
    /// without the locked count the words' own owner keeps.
    block: Rc<EntryBlock>,
    /// Whether a word of `block` that an entry does not write may no
    /// longer name what it named when it was written: the zone made or
    /// replaced, the global cache resized (`mark_block_stale`).
    block_stale: bool,
    /// Whether a compile found no room in the zone since its last
    /// compaction: the run loop's next safepoint compacts it
    /// (`Mutator::compact_code_zone`), as Cog only sets a flag when a
    /// compile finds no room (`callForCogCompiledCodeCompaction`,
    /// `cointerp.c:15039-15045`) and compacts at its next event check.
    compaction_requested: bool,
    /// Whether a compile found no room and no compaction has freed a
    /// quarter of the zone since, nor a full collection run: a body that
    /// found no room goes on counting but compiles nothing until the room
    /// left holds it (`may_compile_now`), and a compile that finds no room
    /// asks for no compaction, so that a zone full of active code neither
    /// assembles a hot body again at every second entry nor compacts at
    /// every safepoint. A compaction is asked for again once enough
    /// compiles were held (`held_compiles`), so that the exhaustion ends
    /// without a collection.
    zone_exhausted: bool,
    /// The most bytes a compile that found no room needed since the zone
    /// last had room -- a compaction that freed that much, or a full
    /// collection -- its alignment's slack included: a compaction frees
    /// at least as much, beside its quarter of the zone, so that a zone of
    /// a few bodies' room makes room for the body that asked, and a retry
    /// of an exhausted zone ends the exhaustion only once it has.
    wanted_bytes: u32,
    /// The compiles held since the last compaction because the zone was
    /// exhausted: entries of bodies that came due, each counted once per
    /// entry. At `zone::compiles_held_before_retry` of them a compaction
    /// is asked for again.
    held_compiles: u32,
    /// The compactions in a row that left the zone exhausted, which
    /// double the compiles held before the next is asked for; a compaction
    /// that ends the exhaustion resets it.
    fruitless_compactions: u32,
    /// The bytes of the bodies reclaimed since the last compaction: Cog's
    /// `methodBytesFreedSinceLastCompaction` (`cogitX64SysV.c:13500`). A
    /// full collection that finds a quarter of the bodies' room so freed
    /// asks for a compaction (`JitState::note_full_collection`).
    bytes_freed_since_compaction: u32,
    /// Every body that is `BodyState::NotEntrant`, in the order they were
    /// unlinked: what `Mutator::reclaim_unlinked` goes through, so that no
    /// free walks the installed bodies for them. An entry reclaimed since
    /// is passed over.
    unlinked: Vec<BodyIndex>,
    /// How many of `unlinked`, from its start, the frames were asked about
    /// (`Mutator::reclaim_unlinked`): all of them, wherever no operation is
    /// freeing code (`verify_unlinked_asked`). Debug builds only, whose
    /// assertion reads it.
    #[cfg(debug_assertions)]
    unlinked_asked: usize,
    /// The installs whose bodies pass for ones a frame stands in, by
    /// `InstalledBody::installation`, which a compaction leaves alone.
    #[cfg(all(test, ns_jit))]
    stand_in: Vec<u64>,
    /// How far the zone's next shrink goes (`shrink_zone`). It advances at
    /// every shrink the band allows, after a compaction and at the end of a
    /// full collection alike, so its ramp counts shrinks, not collections:
    /// a safepoint that serves both a compaction and a collection advances
    /// it twice, the second time with the growth flag the first took
    /// (`docs/design/memory.md`, "Giving committed memory back").
    zone_damping: crate::heap::limits::ShrinkDamping,
    /// How many entries into machine code are in progress, raised around
    /// `CodeZone::enter`: a compaction, which moves the code, asserts there
    /// are none. Rust's alone; machine code never reads it. Debug builds
    /// only: only their assertions read it.
    #[cfg(debug_assertions)]
    entries_in_progress: u32,
    /// The bodies abandoned and not yet revived, held weakly as the
    /// installed bodies are, so that a body dies with its mixin's row:
    /// what `decay_exits` halves the exits of beside the installed bodies,
    /// whose slots no longer name machine code.
    abandoned: Vec<Weak<CompiledCode>>,
    /// Whether a body was revived by its interpreted entries
    /// (`note_abandoned_entry`) and the cells that refuse its calls are
    /// still to be written afresh (`take_revival`).
    revived_by_entries: bool,
    /// The interpreted entries a first abandonment waits before its
    /// revival: `REVIVAL_ENTRIES`, but in a test that lowers it
    /// (`set_revival_entries`).
    revival_base: u32,
    /// The bodies whose optimization budget ran out, each once per key,
    /// held weakly as the installed bodies are: what the optimizing
    /// compile at the next safepoint takes up.
    pub(crate) optimization_requests: Vec<OptimizationRequest>,
    /// The bodies whose run-out the walk answered with another frame's
    /// request (`request_recompilee`), each with the version of the copy
    /// its frame's key had: their budgets stay parked until the next
    /// safepoint has compiled what was requested, which reads them as
    /// spent, as they were when the walk asked the recompilee's plan --
    /// and so that no further run-out walks again meanwhile -- and are
    /// armed afresh there, at that version's wait (`optimize_requested`).
    pub(crate) parked_for_recompilees: Vec<(Weak<CompiledCode>, u8)>,
    /// The installed bodies, by index in `bodies`, whose budget word is
    /// still to be pointed at their row, which only a caller holding the
    /// heap can do (`after_compile_trigger`). Emptied by a compaction,
    /// which renumbers the bodies: a word left naming the unpointed
    /// budget (`MachineWord::UnpointedBudget`) is pointed at its first
    /// spend.
    budget_words_to_point: Vec<u32>,
    /// The budget a body's row is armed with: `OPTIMIZATION_BUDGET`, but
    /// in a test that sets another (`set_optimization_budget`), and 0
    /// under the stress mode `OPTIMIZE_EARLY`, whatever was set.
    optimization_budget: i64,
    /// The budget set for a body's row, which `optimization_budget` arms
    /// with but under the stress mode `OPTIMIZE_EARLY`.
    budget_set: i64,
    /// Whether the budget leaf's last run-out asked for a switch into an
    /// optimized copy (`budget_spent`): read and cleared by the exit it
    /// takes (`resumption_after_exit`).
    switch_exit: bool,
    /// What the budget leaf's last run-out left of the wait an arming made
    /// again had replaced (`SwitchArming::MadeAgain`), below zero where
    /// it ran out too: read and cleared as `switch_exit` is.
    replaced_wait: Option<i64>,
    /// Whether a frame may switch into an optimized copy at a loop's head
    /// at all (`set_optimized_switch`): off, a frame of a pair with its
    /// copy installed goes on in its baseline code, as a frame of a
    /// caller that never enters its copy mid-body. A test hook, on by
    /// default.
    switch_enabled: bool,
    /// The activation stack position of the current run's base (`vm::run`),
    /// below which no switch looks for a copy: the frames there are a
    /// run's further out, which this run never returns into.
    run_floor: StackPosition,
    /// The method bodies that have a key's row (`JitSlot::copies`), held
    /// weakly as the installed bodies are: what an invalidation by
    /// application (`invalidate_applications`, `forget_freed_copies`)
    /// walks, since a row outlives its copy's code and its baseline code
    /// alike, and a row keyed on a reclaimed id must be dropped wherever
    /// it lies.
    #[cfg(ns_jit)]
    customized: Vec<Weak<CompiledCode>>,
    /// Every installed copy of optimized code under the instances guard
    /// of each application it depends on -- its recorded dependencies'
    /// (`CopyDependencies::applications`) and its key's two -- so that an
    /// install and a reclaim find the copies an application makes stale
    /// without walking every body (`copies_depending_on`). A list holds
    /// only installed copies: written at a copy's install
    /// (`install_optimized`), pruned at its unlinking (`unlink_one`), and no
    /// list is left empty.
    #[cfg(ns_jit)]
    dependents: IdentityMap<DispatchId, BTreeMap<u64, CopyHandle>>,
    /// The machine words the unpointed budget lies in
    /// (`MachineWord::UnpointedBudget`), which every budget word names
    /// until it is pointed at its row: the heap's, shared when the world
    /// is made (`share_machine_words`), or a state's own in a test that
    /// has no heap.
    machine_words: crate::heap::machine_words::MachineWords,
    /// The developer tool's trace: the categories a host asked for, the
    /// events recorded and not yet delivered, and the sink
    /// (`docs/design/developer-tool.md`, "Stage 1: tracing"). Here since
    /// nearly every site that records an event holds the JIT's state
    /// alone.
    pub(crate) tracer: crate::trace_events::EventTracer,
    /// The `profile` category's counts of what left machine code
    /// (`trace_events::profile`): `Some` exactly while the category is on,
    /// which an entry into machine code tests to hand the code the
    /// counting leaves (`leaves::counting_table`) and the exit handler
    /// before it counts. Written by Rust alone, never by machine code.
    /// Boxed, so that the JIT's state, which every leaf reaches, keeps
    /// its layout but for one word: inline, the table's maps moved every
    /// field after it, and in one comparison Json measured slower with
    /// the category off.
    pub(crate) profile: Option<Box<crate::trace_events::profile::ProfileTable>>,
    /// The dispatching rows of the method bodies' optimized copies, by
    /// code id (`heap/optimized_copies.rs`), reserved at the first install
    /// of a method body: what the bodies' dispatching entries compare a
    /// `super` or private lexical send's receiver and current class with.
    #[cfg(ns_jit)]
    optimized_copies: Option<crate::heap::optimized_copies::OptimizedCopies>,
}

impl JitState {
    /// `new_in` apart from any cage. For tests.
    #[cfg(test)]
    pub(crate) fn new() -> JitState {
        JitState::new_in(
            &crate::heap::layout::Layout::apart(),
            &Stress::from_environment(),
        )
    }

    /// The state of a new interpreter: a zone of `DEFAULT_ZONE_BYTES` in
    /// `layout`, unless `NS_NEXT_NO_JIT=1` turns the JIT off and none of
    /// `stress`'s modes wants it, its settings as those modes have them.
    pub(crate) fn new_in(layout: &crate::heap::layout::Layout, stress: &Stress) -> JitState {
        crate::reach::record(crate::reach::Reach::Runtime);
        let wanted = stress.wants_the_jit()
            || std::env::var_os("NS_NEXT_NO_JIT").is_none_or(|value| value != "1");
        let (zone, unavailable) = if wanted {
            wanted_zone(layout, DEFAULT_ZONE_BYTES)
        } else {
            (None, None)
        };
        JitState {
            enabled: zone.is_some(),
            zone,
            layout: layout.clone(),
            unavailable,
            bodies: Vec::new(),
            returns: IdentityMap::default(),
            #[cfg(test)]
            return_lookups: Cell::new(0),
            body_lookup: BodyLookup::default(),
            counting: false,
            statistics: JitStatistics::default(),
            install_bodies_exiting_at_once: stress.compile_early.is_on(),
            futures_exit: false,
            compile_at_entry: if stress.compile_early.is_on() || stress.optimize_early.is_on() {
                1
            } else {
                COMPILE_AT_ENTRY
            },
            compile_at_back_jump: if stress.optimize_early.is_on() {
                1
            } else {
                COMPILE_AT_BACK_JUMP
            },
            #[cfg(ns_jit)]
            walk: materialize::Walk::default(),
            #[cfg(ns_jit)]
            raw_walk: materialize::RawWalk::default(),
            #[cfg(ns_jit)]
            last_stretch: standing::Description::default(),
            #[cfg(ns_jit)]
            last_held: standing::Description::default(),
            #[cfg(ns_jit)]
            held_names: standing::NamedByFrames::default(),
            #[cfg(ns_jit)]
            standing: None,
            #[cfg(ns_jit)]
            leaving: leaving::LeavingRecords::default(),
            #[cfg(ns_jit)]
            held: Vec::new(),
            #[cfg(ns_jit)]
            held_found: Cell::new(0),
            #[cfg(ns_jit)]
            described: IdentityMap::default(),
            #[cfg(ns_jit)]
            handlers_found: operations::HandlersFound::default(),
            #[cfg(all(test, ns_jit))]
            descriptions_read: Cell::new(0),
            #[cfg(all(test, ns_jit))]
            points_decoded: Cell::new(0),
            #[cfg(ns_jit)]
            stood_in: held::StoodIn::default(),
            #[cfg(ns_jit)]
            mark: None,
            #[cfg(ns_jit)]
            to_hold: None,
            #[cfg(ns_jit)]
            every_safepoint_exits: false,
            #[cfg(all(test, ns_jit))]
            copies_freed_at_safepoints: false,
            #[cfg(all(test, ns_jit, debug_assertions))]
            at_standing_safepoints: std::collections::VecDeque::new(),
            #[cfg(ns_jit)]
            withheld_by: None,
            #[cfg(ns_jit)]
            trapped_out: Vec::new(),
            #[cfg(ns_jit)]
            cut: cut::CutWalk::default(),
            walked: None,
            walked_in: None,
            exited_physical: None,
            #[cfg(ns_jit)]
            installations: 0,
            #[cfg(all(test, ns_jit))]
            before_resumption: None,
            #[cfg(all(test, ns_jit))]
            rebuild_at_return: None,
            #[cfg(all(test, ns_jit))]
            after_poll_exit: None,
            #[cfg(all(test, ns_jit))]
            left_at_poll: None,
            #[cfg(all(test, ns_jit))]
            before_search: None,
            #[cfg(all(test, ns_jit))]
            searches_stand: operations::SEARCHES_STAND.get(),
            #[cfg(all(test, ns_jit))]
            refuse_poll_entries: false,
            #[cfg(all(test, ns_jit))]
            fill_unlisted_words: false,
            #[cfg(all(test, ns_jit))]
            fail_optimizing_compiles: false,
            #[cfg(all(test, ns_jit))]
            recorder: None,
            refused_for_an_uncompiled_callee: false,
            #[cfg(ns_jit)]
            interpreted_callee: None,
            #[cfg(ns_jit)]
            unwind: None,
            #[cfg(debug_assertions)]
            interprets_callees: stress.interpret_callees.is_on(),
            cut_declined_for_the_debugger: false,
            block: Rc::new(layout.entry_block()),
            block_stale: true,
            compaction_requested: false,
            zone_exhausted: false,
            wanted_bytes: 0,
            held_compiles: 0,
            fruitless_compactions: 0,
            bytes_freed_since_compaction: 0,
            unlinked: Vec::new(),
            #[cfg(debug_assertions)]
            unlinked_asked: 0,
            #[cfg(all(test, ns_jit))]
            stand_in: Vec::new(),
            zone_damping: crate::heap::limits::ShrinkDamping::default(),
            #[cfg(debug_assertions)]
            entries_in_progress: 0,
            abandoned: Vec::new(),
            revived_by_entries: false,
            revival_base: REVIVAL_ENTRIES,
            optimization_requests: Vec::new(),
            parked_for_recompilees: Vec::new(),
            budget_words_to_point: Vec::new(),
            optimization_budget: if stress.optimize_early.is_on() {
                0
            } else {
                OPTIMIZATION_BUDGET
            },
            budget_set: OPTIMIZATION_BUDGET,
            switch_exit: false,
            replaced_wait: None,
            switch_enabled: true,
            run_floor: StackPosition::OUTERMOST,
            #[cfg(ns_jit)]
            customized: Vec::new(),
            #[cfg(ns_jit)]
            dependents: IdentityMap::default(),
            machine_words: crate::heap::machine_words::MachineWords::new(),
            tracer: crate::trace_events::EventTracer::default(),
            profile: None,
            #[cfg(ns_jit)]
            optimized_copies: None,
        }
    }

    /// Reserves a zone of `bytes`, recording why the JIT is off when none
    /// can be reserved.
    fn reserve(&mut self, bytes: usize) {
        (self.zone, self.unavailable) = wanted_zone(&self.layout, bytes);
    }

    /// Why the JIT is off though it was wanted (`Interpreter::jit_unavailable`).
    pub(crate) fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }

    /// Makes the next entry write every word of the entry block afresh:
    /// called wherever what one of them names changes -- the zone made or
    /// replaced, the global cache resized. A new lasting word of the block
    /// (`lasting_block_words`), or a new way to replace what one names,
    /// must call it too: only a debug build's check at every entry
    /// catches a miss, which a release build runs on with the stale word.
    pub(crate) fn mark_block_stale(&mut self) {
        self.block_stale = true;
    }

    /// Counts an entry whose frame machine code returned from, in the one of
    /// `JitStatistics::entries_returned` that `count` names.
    pub(crate) fn count_returned(&mut self, count: impl FnOnce(&mut EntryCounts) -> &mut u64) {
        *count(&mut self.statistics.entries_returned) += 1;
    }

    pub(crate) fn statistics(&self) -> JitStatistics {
        self.statistics
    }

    /// The bytes of the zone installed code takes, the bodies installed
    /// and the call returns recorded (`Interpreter::table_sizes`); zeros
    /// without a zone.
    pub(crate) fn zone_sizes(&self) -> (usize, usize, usize) {
        let used_bytes = self
            .zone
            .as_ref()
            .map_or(0, |zone| zone.next_offset as usize);
        (used_bytes, self.bodies.len(), self.returns.len())
    }

    /// The bytes of the code zone committed (`Interpreter::table_sizes`).
    pub(crate) fn zone_committed_bytes(&self) -> usize {
        self.zone.as_ref().map_or(0, |zone| zone.writer.committed())
    }

    /// Whether bodies are compiled and entered: the one load an
    /// interpreter's send of a block makes before it looks for the
    /// block's machine code (`Mutator::enter_sent`).
    #[inline(always)]
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Turns compiling and entering bodies on or off; on only where a
    /// zone can be reserved. While it is off, a body is refused at its
    /// first entry, so that every later push of it pays only the run
    /// loop's one compare, as an interpreter without a JIT would; turning
    /// the JIT on again does not revive a body entered meanwhile, so a
    /// caller decides before it runs code.
    ///
    /// Answers whether a zone was reserved, which no cell filled before
    /// names: the caller vacates the caches, whose cells answered 0 while
    /// there was none.
    pub(crate) fn set_enabled(&mut self, enabled: bool) -> bool {
        let missing = enabled && self.zone.is_none();
        if missing {
            self.reserve(DEFAULT_ZONE_BYTES);
            self.mark_block_stale();
        }
        let reserved = missing && self.zone.is_some();
        self.enabled = enabled && self.zone.is_some();
        // A JIT switched off is not wanted: no reason is reported for it.
        if !enabled {
            self.unavailable = None;
            self.refuse_abandoned();
        }
        reserved
    }

    /// Refuses every body still abandoned, as the JIT switched off refuses
    /// a body at its first entry: an abandoned body's push counts its
    /// entries inline and reaches `entered` only at the one that would
    /// revive it (`JitSlot::push_is_armed`), so without this its pushes
    /// would go on paying the count while the JIT is off, and it would be
    /// revived once the JIT is on again. Its machine code was freed and its
    /// cells name the refusing stub since its abandonment, so nothing else
    /// names it.
    fn refuse_abandoned(&mut self) {
        for body in std::mem::take(&mut self.abandoned) {
            let Some(code) = body.upgrade() else {
                continue;
            };
            if code.jit.is_abandoned() {
                code.jit.refuse();
                self.statistics.refused_bodies += 1;
                // Its abandonment said it would be revived, which it now
                // never is.
                if self.tracer.traces(TraceCategory::Compile) {
                    self.tracer.record(Pending::about(
                        TraceCategory::Compile,
                        &code,
                        PendingKind::AbandonedRefused {
                            reason: CompileRefusal::JitOff,
                        },
                    ));
                }
            }
        }
    }

    /// Replaces the zone with one that installs code in at most `bytes`.
    /// Every body compiled into the old zone is compiled again into the
    /// new one at its next entry, since its slot names the old zone. A
    /// cell that names an address in the old zone must be vacated with it
    /// (`Interpreter::set_jit_zone_bytes` invalidates the caches).
    ///
    /// The abandoned bodies stay abandoned: none has machine code in
    /// either zone, and the revival compiles it into the new one, so the
    /// replacement leaves their waits as they are. Only a replacement that
    /// leaves the JIT off -- the new zone could not be reserved -- refuses
    /// them, as switching the JIT off does (`refuse_abandoned`), so that a
    /// JIT off never revives one.
    pub(crate) fn replace_zone(&mut self, bytes: usize) {
        // One event for the lot: no body's code is freed one by one here.
        if self.tracer.traces(TraceCategory::CodeZone) {
            let bodies_freed = self.bodies.iter().filter(|body| body.is_entrant()).count();
            self.tracer.record(Pending::about_body(
                TraceCategory::CodeZone,
                None,
                PendingKind::ZoneReplaced { bodies_freed },
            ));
        }
        self.bodies.clear();
        self.unlinked.clear();
        #[cfg(debug_assertions)]
        {
            self.unlinked_asked = 0;
        }
        #[cfg(ns_jit)]
        self.dependents.clear();
        // Every row's entry lies in the old zone.
        #[cfg(ns_jit)]
        if let Some(table) = self.optimized_copies.as_mut() {
            table.clear_all();
        }
        self.returns.clear();
        #[cfg(ns_jit)]
        self.described.clear();
        self.budget_words_to_point.clear();
        self.compaction_requested = false;
        self.zone_exhausted = false;
        self.wanted_bytes = 0;
        self.held_compiles = 0;
        self.fruitless_compactions = 0;
        self.bytes_freed_since_compaction = 0;
        self.zone = None;
        self.reserve(bytes);
        self.enabled = self.enabled && self.zone.is_some();
        if !self.enabled {
            self.refuse_abandoned();
        }
        self.mark_block_stale();
    }

    /// Makes the unpointed budget the one among `words`, the heap's, so
    /// that the JIT's every word machine code spends from lies in the
    /// heap's machine words or its budget table. Before any body is
    /// compiled.
    pub(crate) fn share_machine_words(&mut self, words: crate::heap::machine_words::MachineWords) {
        debug_assert!(
            self.bodies.is_empty(),
            "internal: the machine words are shared before any compile"
        );
        self.machine_words = words;
    }

    /// The machine words, the heap's once they are shared
    /// (`share_machine_words`).
    pub(crate) fn machine_words(&self) -> &crate::heap::machine_words::MachineWords {
        &self.machine_words
    }

    /// The unpointed budget's address (`MachineWord::UnpointedBudget`).
    #[cfg(ns_jit)]
    fn unpointed_budget_address(&self) -> u64 {
        use crate::heap::machine_words::{MachineWord, MachineWords};
        let offset = MachineWords::offset(MachineWord::UnpointedBudget).unsigned_abs();
        self.machine_words.address() as u64 + u64::from(offset)
    }

    /// Sets the budget every body's row is armed with from now on
    /// (`OPTIMIZATION_BUDGET` otherwise) -- but 0 while the stress mode
    /// `OPTIMIZE_EARLY` is on -- and answers the budget armed.
    pub(crate) fn set_optimization_budget(&mut self, budget: i64, stress: &Stress) -> i64 {
        self.budget_set = budget;
        self.optimization_budget = if stress.optimize_early.is_on() {
            0
        } else {
            budget
        };
        self.optimization_budget
    }

    /// Compiles and arms from now on as `stress`'s `OPTIMIZE_EARLY`, just
    /// switched, says, answering the budget every row is armed with: every body
    /// compiled at its first entry or backward jump and every budget 0, or
    /// what a state is made with and the budget last set.
    fn follow_optimize_early(&mut self, stress: &Stress) -> i64 {
        let early = stress.optimize_early.is_on();
        self.compile_at_entry = if early || self.install_bodies_exiting_at_once {
            1
        } else {
            COMPILE_AT_ENTRY
        };
        self.compile_at_back_jump = if early { 1 } else { COMPILE_AT_BACK_JUMP };
        self.set_optimization_budget(self.budget_set, stress)
    }

    /// Compiles from now on as `stress`'s `COMPILE_EARLY`, just switched, says:
    /// every body at its first entry, and one whose machine code exits at once
    /// installed and entered all the same.
    fn follow_compile_early(&mut self, stress: &Stress) {
        self.install_bodies_exiting_at_once = stress.compile_early.is_on();
        self.compile_at_entry = if stress.compile_early.is_on() || stress.optimize_early.is_on() {
            1
        } else {
            COMPILE_AT_ENTRY
        };
    }

    /// Lets a frame switch into an optimized copy at a loop's head, or not
    /// (`switch_enabled`).
    pub(crate) fn set_optimized_switch(&mut self, enabled: bool) {
        self.switch_enabled = enabled;
    }

    /// Sets the base of the run the loop runs now (`run_floor`),
    /// answering the one it replaces, which the run's end sets again.
    pub(crate) fn replace_run_floor(&mut self, floor: StackPosition) -> StackPosition {
        std::mem::replace(&mut self.run_floor, floor)
    }

    /// Whether the safepoint compiled frames stand through is to give copies
    /// up of its own accord: a compile asked for in a copy's place
    /// (`OptimizationRequest::replaces`), whose freed copy a frame may stand
    /// in, `DISCARD_OPTIMIZED`'s round, and what a test asked for.
    #[cfg(ns_jit)]
    pub(crate) fn gives_copies_up_at_this_safepoint(&self, stress: &Stress) -> bool {
        #[cfg(all(test, debug_assertions))]
        if !self.at_standing_safepoints.is_empty() {
            return true;
        }
        #[cfg(test)]
        if self.copies_freed_at_safepoints {
            return true;
        }
        self.optimization_requests
            .iter()
            .any(|request| request.replaces.is_some())
            || stress.invalidation_due(&self.machine_words)
    }

    /// The live method bodies that have a key's row, the dead ones
    /// forgotten (`JitState::customized`).
    #[cfg(ns_jit)]
    fn customized_codes(&mut self) -> Vec<Rc<CompiledCode>> {
        self.customized.retain(|code| code.strong_count() > 0);
        self.customized.iter().filter_map(Weak::upgrade).collect()
    }

    /// Makes `MakeFuture` lower to an exit in the bodies compiled from now
    /// on (`true`), as no body's does otherwise, so that a body making a
    /// future at once exits at once: what a test of a body never compiled
    /// needs, since every other instruction such a body could start with
    /// runs in machine code (`Interpreter::set_jit_futures_exit`).
    pub(crate) fn set_futures_exit(&mut self, futures_exit: bool) {
        self.futures_exit = futures_exit;
    }

    /// Sets the interpreted backward jump that compiles a body
    /// (`COMPILE_AT_BACK_JUMP` otherwise), at least the first.
    pub(crate) fn set_compile_at_back_jump(&mut self, jumps: u32) {
        self.compile_at_back_jump = jumps.max(1);
    }

    /// Counts a stretch of the run loop that ended at a backward jump to
    /// switch into machine code (`JitStatistics::back_edge_stretch_exits`).
    pub(crate) fn note_back_edge_stretch_exit(&mut self) {
        self.statistics.back_edge_stretch_exits += 1;
    }

    /// Counts a frame that goes back into machine code at its loop's head
    /// once the safepoint its backward jump stopped at is served
    /// (`JitStatistics::safepoint_resumptions`).
    pub(crate) fn note_safepoint_resumption(&mut self) {
        self.statistics.safepoint_resumptions += 1;
    }

    /// Makes the bodies compiled from now on count their back edges, and
    /// the counts reach the statistics while it is on.
    pub(crate) fn set_counting(&mut self, counting: bool) {
        self.counting = counting;
    }

    /// Sets the interpreted entries a first abandonment waits before its
    /// revival (`revival_entries`), `REVIVAL_ENTRIES` otherwise, so that a
    /// test reaches a revival by entries without thousands of them; at
    /// least one, and never more than `REVIVAL_ENTRIES`.
    pub(crate) fn set_revival_entries(&mut self, entries: u32) {
        self.revival_base = entries.clamp(1, REVIVAL_ENTRIES);
    }

    /// The identity of the zone bodies are compiled into, 0 for none.
    fn zone_identity(&self) -> u64 {
        self.zone
            .as_ref()
            .map_or(0, |zone| zone.writer.zone().identity())
    }

    /// The body a call returns into at `return_address`, an address in the
    /// zone's executable view that the exit's walk finds on the native
    /// stack, with the body's code id in `heap` and its program-counter
    /// map, whose offsets count from the body's start (`body_start`).
    /// `None` for an address in no installed body -- the stubs' among them
    /// -- and for a body that has died since it was installed. The id is
    /// asked of the heap afresh, which mints one for a body a full
    /// collection freed the id of, so it never names another body; a
    /// return address is looked up by the byte before it, the call's last,
    /// so that a call ending its body still finds its body rather than the
    /// next one installed right after it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the exit that materializes frames maps return addresses back"
        )
    )]
    pub(crate) fn body_at(
        &self,
        return_address: usize,
        heap: &mut Heap<'_>,
    ) -> Option<(CodeId, &ProgramCounterMap)> {
        let body = self.installed_body_at(return_address)?;
        let code = body.code.upgrade()?;
        Some((heap.code_id(&code), &body.map))
    }

    /// Where the code of the body a call returns into at `return_address`
    /// starts, as an address in the zone's executable view: what a return
    /// address less gives the offset its body's program-counter map is read
    /// at. Looked up as `body_at` looks it up.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the exit that materializes frames maps return addresses back"
        )
    )]
    pub(crate) fn body_start(&self, return_address: usize) -> Option<usize> {
        let body = self.installed_body_at(return_address)?;
        let zone = self.zone.as_ref()?;
        Some(
            zone.writer
                .zone()
                .executable_address(CodeOffset(body.start)),
        )
    }

    /// For each installed body, a return address into it -- the address
    /// one past its start -- and the body, while it lives.
    #[cfg(all(test, debug_assertions))]
    pub(crate) fn installed_bodies_for_test(&self) -> Vec<(usize, Option<Rc<CompiledCode>>)> {
        let Some(zone) = self.zone.as_ref() else {
            return Vec::new();
        };
        self.bodies
            .iter()
            .map(|body| {
                let start = zone
                    .writer
                    .zone()
                    .executable_address(CodeOffset(body.start));
                (start + 1, body.code.upgrade())
            })
            .collect()
    }

    /// The call that returns to `return_address`: what a compiled frame's
    /// return address says of its caller, found by the one lookup a step of
    /// a walk makes, and without an upgrade of the body, which
    /// `returned_into` makes. `None` for an address no call of an installed
    /// body returns to.
    #[inline(always)]
    pub(crate) fn return_call(&self, return_address: usize) -> Option<ReturnCall> {
        let site = self.call_return(return_address)?;
        let body = self.kept_body(site.body)?;
        Some(ReturnCall {
            body: site.body,
            program_counter: site.program_counter,
            callee_register: body
                .layout
                .callee_register(site.argument_count)
                .unwrap_or(u32::from(site.scope_offset) + u32::from(site.argument_base)),
            argument_count: site.argument_count,
            frame_arguments: body.argument_count,
            from_a_block: body.is_block,
            inlined_depth: site.inlined_depth,
            own_program_counter: site.own_program_counter,
            selector: site.selector,
        })
    }

    /// The body `call` returns into, while it lives. Inline, as `body_of`
    /// is.
    #[inline(always)]
    pub(crate) fn returned_into(&self, call: &ReturnCall) -> Option<Installed> {
        upgraded(self.kept_body(call.body)?, call.body)
    }

    /// Records that the calls of the body at `index` of `bodies` stand in
    /// an inlined scope whose register 0 lies `scope_offset` words up, as
    /// an install reads it off optimized code's metadata: for a body the
    /// tests make of one instruction, which has none.
    #[cfg(all(test, ns_jit))]
    pub(crate) fn stand_calls_in_scope(&mut self, index: u32, scope_offset: u16) {
        for site in self.returns.values_mut().filter(|site| site.body == index) {
            site.scope_offset = scope_offset;
        }
    }

    /// How many arguments the body an address machine code handed over --
    /// never a call's return address -- lies in takes, and whether it is a
    /// block's. `None` for an address in a stub.
    #[cfg(ns_jit)]
    pub(crate) fn frame_of_the_body_at(&self, address: usize) -> Option<(u16, bool)> {
        let body = self.installed_body_at(address)?;
        Some((body.argument_count, body.is_block))
    }

    /// The scope an address inside optimized code belongs to -- an address
    /// `body_of` takes, or a call's return address --, where the frame there
    /// stands for more than its body's activation
    /// (`OptimizedMetadata::by_address`): what the cut asks of a caller it
    /// would pop. Out of line, and asked only of optimized code.
    #[cfg(ns_jit)]
    #[inline(never)]
    pub(crate) fn inlined_at(&self, address: usize) -> Option<InlinedAt> {
        let body = match self.call_return(address) {
            Some(site) => self.kept_body(site.body)?,
            None => self.installed_body_at(address)?,
        };
        let metadata = body.metadata.as_ref()?;
        let scope = metadata.by_address.get(&self.offset_in(body, address)?)?;
        Some(InlinedAt {
            metadata: Rc::clone(metadata),
            scope: *scope,
        })
    }

    /// The metadata of the copy of optimized code installed at `index` of
    /// `bodies` (`Installed::index`), and the offset of `address` in its
    /// code, by which its descriptions name it.
    #[cfg(ns_jit)]
    pub(crate) fn copy_and_offset(
        &self,
        index: u32,
        address: usize,
    ) -> Option<(Rc<OptimizedMetadata>, u32)> {
        let body = self.kept_body(index)?;
        let metadata = body.metadata.as_ref()?;
        Some((Rc::clone(metadata), self.offset_in(body, address)?))
    }

    /// `inlined_at` for `address` in the code of the installed body at
    /// `index` of `bodies` (`Installed::index`), found without a
    /// second search. Inline wherever it is called: a leaf called in an
    /// inlined scope finds the scope's code through it on every call
    /// (`running_at`), and the profile's counting leaves calling it too
    /// must not make it a call there.
    #[cfg(ns_jit)]
    #[inline(always)]
    pub(crate) fn inlined_in(&self, index: u32, address: usize) -> Option<InlinedAt> {
        let body = self.kept_body(index)?;
        let metadata = body.metadata.as_ref()?;
        let scope = metadata.by_address.get(&self.offset_in(body, address)?)?;
        Some(InlinedAt {
            metadata: Rc::clone(metadata),
            scope: *scope,
        })
    }

    /// The offset of `address` from the start of `body`.
    fn offset_in(&self, body: &InstalledBody, address: usize) -> Option<u32> {
        let zone = self.zone.as_ref()?;
        let start = zone
            .writer
            .zone()
            .executable_address(CodeOffset(body.start));
        u32::try_from(address.checked_sub(start)?).ok()
    }

    /// The site of the send whose call returns to `return_address`, as the
    /// profile keys it (`trace_events::profile`): the body of the frame the
    /// send stands in -- inside optimized code, the innermost inlined
    /// scope's own -- and the send's program counter.
    #[cfg(ns_jit)]
    pub(crate) fn sending_site(
        &self,
        return_address: u64,
    ) -> Option<crate::trace_events::profile::ProfileSite> {
        let address = usize::try_from(return_address).ok()?;
        let site = self.call_return(address)?;
        let code = self.running_at(&self.body_of(address)?, address).code;
        Some((code, site.program_counter as usize))
    }

    /// The body machine code at `code_address`, an address inside it a
    /// leaf call handed over, runs, as `sending_site` finds it.
    #[cfg(ns_jit)]
    pub(crate) fn code_at_address(&self, code_address: u64) -> Option<Rc<CompiledCode>> {
        let address = usize::try_from(code_address).ok()?;
        let installed = self.body_at_code_address(address)?;
        Some(self.running_at(&installed, address).code)
    }

    /// The code machine code runs at `address` of the body `installed`: its
    /// own, or the innermost inlined scope's `address` lies in.
    #[cfg(ns_jit)]
    pub(crate) fn running_at(&self, installed: &Installed, address: usize) -> RunningCode {
        match installed
            .described
            .then(|| self.inlined_in(installed.index, address))
            .flatten()
            .filter(InlinedAt::inlines)
        {
            Some(inlined) => {
                let scope = inlined.scope();
                RunningCode {
                    code: Rc::clone(&scope.code),
                    feedback_base: scope.feedback_base.get(),
                    inlined: Some(inlined),
                }
            }
            None => RunningCode {
                code: Rc::clone(&installed.code),
                feedback_base: installed.feedback_base,
                inlined: None,
            },
        }
    }

    /// What begins at `address`, which a cell names, as the profile tells
    /// a refused push's refuser (`declined_stub`): a stub, or a body's
    /// entry -- its dispatching entry, or the prologue a compiled call
    /// enters at. `None` for the polymorphic and the megamorphic stub,
    /// which only pass the call on, and for an address no stub and no
    /// body begins at.
    #[cfg(ns_jit)]
    fn stub_at(&self, address: u64) -> Option<crate::trace_events::DeclinedStub> {
        use crate::builtins::primitive::{MIRROR, MachineCall, RowStub, row_stub_index};
        use crate::trace_events::DeclinedStub;
        let zone = self.zone.as_ref()?;
        let base = zone.writer.zone().executable_address(CodeOffset(0)) as u64;
        let offset = CodeOffset(u32::try_from(address.checked_sub(base)?).ok()?);
        if offset.0 >= zone.bodies_start {
            // The byte past the entry lies in its body.
            let index = self.installed_index_at(usize::try_from(address).ok()? + 1)?;
            let body = &self.bodies[index as usize];
            let dispatching = body
                .dispatching
                .as_ref()
                .is_some_and(|dispatching| body.start + dispatching.entry == offset.0);
            return Some(if dispatching {
                DeclinedStub::Dispatching
            } else {
                DeclinedStub::Prologue
            });
        }
        let accessors = &zone.accessors;
        let among = |offsets: &[CodeOffset]| offsets.contains(&offset);
        if offset == zone.polymorphic_stub || offset == zone.megamorphic_stub {
            return None;
        }
        let stub = if offset == zone.miss_stub {
            DeclinedStub::Miss
        } else if offset == zone.refusing_stub {
            DeclinedStub::Refusing
        } else if offset == accessors.act || among(&accessors.mirror_methods) {
            DeclinedStub::Leaf
        } else if among(&[
            accessors.nil,
            accessors.true_constant,
            accessors.false_constant,
            accessors.receiver,
        ]) || among(&accessors.getters)
            || among(&accessors.setters)
            || among(&accessors.guarded_getters)
            || among(&accessors.guarded_setters)
            || among(&accessors.parameters)
            || among(&accessors.nested_classes)
            || among(&accessors.guarded_nested_classes)
            || among(&accessors.builtin_classes)
        {
            DeclinedStub::Accessor
        } else if among(&accessors.closure_values)
            || among(&accessors.values_of_parameters)
            || among(&accessors.culls)
        {
            DeclinedStub::Closure
        } else {
            // A row's stub, or nothing a cell names.
            let position = accessors
                .row_stubs
                .iter()
                .position(|stub| *stub == offset)?;
            let float = (0..MIRROR.len()).any(|row| {
                row_stub_index(row) == Some(position)
                    && matches!(MIRROR[row].machine_call, MachineCall::Stub(RowStub::Float))
            });
            if float {
                DeclinedStub::Float
            } else {
                DeclinedStub::Row
            }
        };
        Some(stub)
    }

    /// The send whose call returns to `return_address`, as `returns`
    /// records it.
    pub(crate) fn call_site(&self, return_address: u64) -> Option<CallSiteOperands> {
        let site = self.call_return(usize::try_from(return_address).ok()?)?;
        Some(CallSiteOperands {
            program_counter: site.program_counter,
            argument_count: site.argument_count,
            selector: site.selector,
        })
    }

    /// How often a return address was looked up, and how many steps down held
    /// stretches were taken, for `count_lookups` to put back after a check that
    /// only a debug build makes.
    #[cfg(all(test, ns_jit))]
    fn counted_lookups(&self) -> (u64, u64) {
        (self.return_lookups.get(), self.stood_in.steps.get())
    }

    #[cfg(all(test, ns_jit))]
    fn count_lookups(&self, (lookups, steps): (u64, u64)) {
        self.return_lookups.set(lookups);
        self.stood_in.steps.set(steps);
    }

    /// What `returns` records of the call that returns to
    /// `return_address`.
    fn call_return(&self, return_address: usize) -> Option<ReturnSite> {
        let zone = self.zone.as_ref()?;
        let base = zone.writer.zone().executable_address(CodeOffset(0));
        let offset = u32::try_from(return_address.checked_sub(base)?).ok()?;
        #[cfg(test)]
        self.return_lookups.update(|lookups| lookups + 1);
        self.returns.get(&offset).copied()
    }

    /// Whether some call returns to `address`.
    #[cfg(all(ns_jit, debug_assertions))]
    pub(crate) fn a_call_returns_to(&self, address: u64) -> bool {
        let offset = address - self.zone_address();
        u32::try_from(offset).is_ok_and(|offset| self.returns.contains_key(&offset))
    }

    /// The body an address inside the code lies in, by the byte before it
    /// as `body_at` looks it up -- an address `MacroAssembler::exit` or a
    /// leaf call's `LeafArgument::CodeAddress` handed over -- its method and its
    /// feedback base.
    ///
    /// Inline into every caller, `upgraded` with it: answered through
    /// memory, the answer's narrow fields -- the feedback base, `reifies`,
    /// `optimized` -- are stored one by one and read back as one word, a
    /// load no store forwards, which would stall every leaf on its way to
    /// the body it is called for.
    #[inline(always)]
    pub(crate) fn body_of(&self, address: usize) -> Option<Installed> {
        // A call's return address, which every leaf a callee calls hands
        // over, is found without a search.
        if let Some(site) = self.call_return(address) {
            let body = self.kept_body(site.body)?;
            return upgraded(body, site.body);
        }
        self.body_at_code_address(address)
    }

    /// `body_of` for an address a leaf call's `LeafArgument::CodeAddress`
    /// handed over: the address after the instruction that loaded it,
    /// never a call's return address, so `returns`, which could never
    /// answer it, is not probed on the way of every step and initializer
    /// leaf. Inline, as `body_of` is.
    #[inline(always)]
    pub(crate) fn body_at_code_address(&self, address: usize) -> Option<Installed> {
        let index = self.installed_index_at(address)?;
        upgraded(&self.bodies[index as usize], index)
    }

    /// Writes `words` at `address`, data words of the installed body the
    /// address inside the code `code_address` lies in, through the zone's
    /// one writer (`MacroAssembler::take_body_words`): machine code reads
    /// them through the executable view, and the writer is the one way
    /// anything is stored into the zone.
    #[cfg(ns_jit)]
    pub(crate) fn write_body_words(&mut self, code_address: usize, address: usize, words: &[u64]) {
        let Some(body) = self.installed_body_at(code_address) else {
            unreachable!("internal: body words are written for an installed body");
        };
        let (start, end) = (body.words, body.words_end);
        let Some(zone) = self.zone.as_mut() else {
            unreachable!("internal: an installed body lies in a zone");
        };
        let base = zone.writer.zone().executable_address(CodeOffset(0));
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let offset = address
            .checked_sub(base)
            .and_then(|offset| u32::try_from(offset).ok())
            .filter(|offset| {
                // Only data words, never an instruction, are written.
                *offset >= start
                    && u32::try_from(bytes.len())
                        .ok()
                        .and_then(|length| offset.checked_add(length))
                        .is_some_and(|written_end| written_end <= end)
            });
        let Some(offset) = offset else {
            unreachable!("internal: a body's words lie inside the body");
        };
        if zone.writer.write(CodeOffset(offset), &bytes).is_err() {
            unreachable!("internal: an installed body's words lie in the committed zone");
        }
    }

    /// Writes `address` into the budget word of the body at `index` in
    /// `bodies`, through the zone's one writer, as every data word is
    /// written.
    #[cfg(ns_jit)]
    fn write_budget_word(&mut self, index: u32, address: u64) {
        let Some(body) = self.kept_body(index) else {
            return;
        };
        let Some(word) = body.budget_word else {
            return;
        };
        let offset = body.start + word;
        let Some(zone) = self.zone.as_mut() else {
            unreachable!("internal: an installed body lies in a zone");
        };
        if zone
            .writer
            .write(CodeOffset(offset), &address.to_le_bytes())
            .is_err()
        {
            unreachable!("internal: an installed body's words lie in the committed zone");
        }
    }

    /// Writes the transfer words of the lean body at `index` in `bodies`
    /// through the zone's one writer: each the address of
    /// its `MakeClosure`'s code in the twin, or 0 while the body has none,
    /// so that the next transfer compiles it (`closures::transfer_to_twin`).
    /// Written when the twin is compiled and after a compaction moved either
    /// copy, between entries or from the twin leaf, before the transfer
    /// that called it reads its word again. An unlinked lean body keeps its
    /// twin, which goes with it.
    pub(super) fn write_transfer_words(&mut self, index: u32) {
        let Some(zone) = self.zone.as_mut() else {
            return;
        };
        let body = &self.bodies[index as usize];
        let twin = body.twin.map(|twin| &self.bodies[twin as usize]);
        for transfer in &body.twin_transfers {
            let address = twin.map_or(0, |twin| {
                let Some(offset) = twin.map.machine_offset(transfer.program_counter) else {
                    unreachable!("internal: a twin has code for every instruction");
                };
                zone.writer
                    .zone()
                    .executable_address(CodeOffset(twin.start + offset)) as u64
            });
            if zone
                .writer
                .write(
                    CodeOffset(body.start + transfer.offset),
                    &address.to_le_bytes(),
                )
                .is_err()
            {
                unreachable!("internal: an installed body's words lie in the committed zone");
            }
        }
    }

    /// The indices in `bodies` of the optimized code beside the lean body
    /// at `lean` -- its one copy, or a method's customized copies -- while
    /// its slot names them and it.
    pub(super) fn optimized_copies_of(&self, lean: u32) -> Vec<u32> {
        let Some(code) = self
            .bodies
            .get(lean as usize)
            .and_then(|body| body.code.upgrade())
        else {
            return Vec::new();
        };
        if self.named_body(&code) != Some(lean as usize) {
            return Vec::new();
        }
        let live = |index: &u32| *index != NO_BODY && self.entrant_body(*index).is_some();
        let copies = code.jit.copies.borrow();
        std::iter::once(code.jit.optimized.get())
            .chain(copies.iter().map(|copy| copy.body))
            .filter(live)
            .collect()
    }

    /// The table of dispatching rows, reserved at its first use.
    #[cfg(ns_jit)]
    fn copies_table(&mut self) -> &mut crate::heap::optimized_copies::OptimizedCopies {
        self.optimized_copies.get_or_insert_with(|| {
            crate::heap::optimized_copies::OptimizedCopies::new(&self.layout)
        })
    }

    /// The bytes of the dispatching rows' reservation committed, 0 before
    /// its first use (`Interpreter::table_sizes`).
    pub(crate) fn optimized_copies_committed_bytes(&self) -> usize {
        #[cfg(ns_jit)]
        {
            self.optimized_copies.as_ref().map_or(
                0,
                crate::heap::optimized_copies::OptimizedCopies::committed_bytes,
            )
        }
        #[cfg(not(ns_jit))]
        0
    }

    /// Gives back the dispatching rows' committed pages above the blocks
    /// of `code_ids` ids, the code table's length after a full collection,
    /// as `shrink` and `damped` say (`OptimizedCopies::shrink`), answering
    /// the bytes given back. Called at the end of the collection, after
    /// every body's word was pointed afresh
    /// (`point_budget_words_after_collection`), so that none names a
    /// block given back, which a debug build checks.
    pub(crate) fn shrink_optimized_copies(
        &mut self,
        code_ids: usize,
        shrink: crate::heap::limits::Shrink,
        damped: bool,
    ) -> usize {
        #[cfg(ns_jit)]
        {
            let Some(table) = self.optimized_copies.as_mut() else {
                return 0;
            };
            let bytes = table.shrink(code_ids, shrink, damped);
            #[cfg(debug_assertions)]
            for body in self.bodies.iter().filter(|body| body.is_entrant()) {
                if let Some(dispatching) = body.dispatching {
                    assert!(
                        table.is_committed(dispatching.rows),
                        "internal: a dispatching word names a block given back"
                    );
                }
            }
            bytes
        }
        #[cfg(not(ns_jit))]
        {
            let _ = (code_ids, shrink, damped);
            0
        }
    }

    /// Writes the dispatching entry's data words of the lean body at
    /// `index` that are given -- the address of its rows, the tail's --
    /// through the zone's one writer, as every data word is written.
    #[cfg(ns_jit)]
    fn write_dispatching_words(&mut self, index: u32, rows: Option<u64>, tail: Option<u64>) {
        let Some(dispatching) = self.entrant_body(index).and_then(|body| body.dispatching) else {
            return;
        };
        let start = self.bodies[index as usize].start;
        if let Some(rows) = rows {
            self.bodies[index as usize].dispatching = Some(InstalledDispatching {
                rows,
                ..dispatching
            });
        }
        let Some(zone) = self.zone.as_mut() else {
            unreachable!("internal: an installed body lies in a zone");
        };
        for (offset, word) in [(dispatching.rows_word, rows), (dispatching.tail_word, tail)] {
            let Some(word) = word else {
                continue;
            };
            if zone
                .writer
                .write(CodeOffset(start + offset), &word.to_le_bytes())
                .is_err()
            {
                unreachable!("internal: an installed body's words lie in the committed zone");
            }
        }
    }

    /// Points the dispatching rows' word of the body at `index`, if it is
    /// a method's lean body, at the block of `id`, the code id its body
    /// has now -- or, given none, at the vacant block -- and writes the
    /// block from the body's copies (`write_dispatching_rows`): with its
    /// budget word, at install and afresh after every full collection,
    /// which may have freed the id the block was the block of and minted
    /// it for another body. Only the lean body its slot names takes the
    /// block, so that no other body's word writes a block the named one
    /// owns.
    #[cfg(ns_jit)]
    fn point_dispatching_rows(&mut self, index: u32, id: Option<usize>) {
        let Some(body) = self.entrant_body(index) else {
            return;
        };
        if body.dispatching.is_none() {
            return;
        }
        let named = body
            .code
            .upgrade()
            .is_some_and(|code| self.named_body(&code) == Some(index as usize));
        let rows = match id.filter(|_| named) {
            Some(id) => self.copies_table().block_address(id),
            None => self.copies_table().vacant_address(),
        };
        self.write_dispatching_words(index, Some(rows), None);
        self.write_dispatching_rows(index);
    }

    /// Writes the dispatching rows of the lean body at `lean` from the
    /// optimized copies its slot names beside it, at most
    /// `DISPATCHING_ROWS` of them, in the block its word names: the one
    /// way a block's rows are filled, called wherever a copy is installed
    /// or freed and after a compaction moved the copies; a block is
    /// emptied only when its body's code is freed
    /// (`JitState::vacate_dispatching_block`) or a collection frees its code
    /// id (`vacate_released_dispatching_blocks`). Nothing is
    /// written for a body its slot does not name, nor into the vacant
    /// block.
    #[cfg(ns_jit)]
    fn write_dispatching_rows(&mut self, lean: u32) {
        let Some(body) = self.entrant_body(lean) else {
            return;
        };
        let Some(address) = body.dispatching.map(|dispatching| dispatching.rows) else {
            return;
        };
        // A body its slot no longer names may still name the block of the
        // body that took its place, whose rows are that body's to write.
        let named = body
            .code
            .upgrade()
            .is_some_and(|code| self.named_body(&code) == Some(lean as usize));
        if !named {
            return;
        }
        let rows = self.dispatching_rows_of(lean);
        self.copies_table().write(address, &rows);
    }

    /// What the dispatching rows of the lean body at `lean` should hold:
    /// for each customized copy its slot names beside it, in order, the
    /// receiver's dispatch id and entered application word of its key and
    /// its machine entry.
    #[cfg(ns_jit)]
    fn dispatching_rows_of(&self, lean: u32) -> Vec<crate::heap::optimized_copies::Row> {
        let Some(zone) = self.zone.as_ref() else {
            return Vec::new();
        };
        let Some(code) = self
            .bodies
            .get(lean as usize)
            .and_then(|body| body.code.upgrade())
        else {
            return Vec::new();
        };
        self.optimized_copies_of(lean)
            .into_iter()
            .filter_map(|index| {
                let body = &self.bodies[index as usize];
                let row = code.jit.copy_row(body.key?)?;
                Some([
                    u64::from(row.key.receiver.bits()),
                    row.entered_word,
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start)) as u64,
                ])
            })
            .take(crate::heap::optimized_copies::DISPATCHING_ROWS)
            .collect()
    }

    /// The address of the dispatching entry of `code`'s lean body, when
    /// it has machine code here and is a method's.
    #[cfg(ns_jit)]
    fn dispatching_entry_address(&self, code: &CompiledCode) -> Option<u64> {
        let index = self.named_body(code)?;
        let body = &self.bodies[index];
        let entry = body.dispatching?.entry;
        let zone = self.zone.as_ref()?;
        Some(
            zone.writer
                .zone()
                .executable_address(CodeOffset(body.start + entry)) as u64,
        )
    }

    /// The innermost frame the last exit's walk materialized, taken, and the
    /// body it stood in.
    pub(crate) fn take_walked(&mut self) -> Option<(ActivationReference, Option<BodyIndex>)> {
        let walked = self.walked.take()?;
        Some((walked, self.walked_in.take()))
    }

    /// The installed body holding the byte before `return_address`.
    fn installed_body_at(&self, return_address: usize) -> Option<&InstalledBody> {
        let index = self.installed_index_at(return_address)?;
        Some(&self.bodies[index as usize])
    }

    /// The index in `bodies` of the installed body holding the byte before
    /// `return_address`, unless it is reclaimed: a frame may stand in a body
    /// that was only unlinked.
    fn installed_index_at(&self, return_address: usize) -> Option<u32> {
        let zone = self.zone.as_ref()?;
        let base = zone.writer.zone().executable_address(CodeOffset(0));
        let offset = u32::try_from(return_address.checked_sub(base)?.checked_sub(1)?).ok()?;
        // A stub's address lies below every body: a leaf a stub calls
        // finds no body without searching for one, at every call.
        if offset < zone.bodies_start {
            return None;
        }
        let holds = |index: usize| {
            self.bodies.get(index).is_some_and(|body| {
                body.start <= offset && offset < body.end && !body.is_reclaimed()
            })
        };
        let (entry, other) = self.body_lookup.entries_of(offset);
        for each in [entry, other] {
            if let Some(index) = each.get().checked_sub(1)
                && holds(index as usize)
            {
                return Some(index);
            }
        }
        #[cfg(test)]
        self.body_lookup.searches.update(|searches| searches + 1);
        // Installed in ascending order, so the body holding the offset, if
        // one does, is the last that starts at or before it.
        let after = self.bodies.partition_point(|body| body.start <= offset);
        let index = after.checked_sub(1)?;
        if !holds(index) {
            return None;
        }
        let index = u32::try_from(index).ok()?;
        // The entry's last body moves to its pair's, so that two hot
        // bodies whose offsets meet in one entry both stay found.
        other.set(entry.get());
        entry.set(index + 1);
        Some(index)
    }

    /// The installed body at `index` in `bodies`, while something may enter
    /// it: what whoever is about to enter, link or compile beside it asks.
    fn entrant_body(&self, index: BodyIndex) -> Option<&InstalledBody> {
        self.bodies
            .get(index as usize)
            .filter(|body| body.is_entrant())
    }

    /// The installed body at `index` in `bodies`, unless it is reclaimed:
    /// what whoever reads a frame's code asks, since a frame stands in a
    /// body past its unlinking.
    fn kept_body(&self, index: BodyIndex) -> Option<&InstalledBody> {
        self.bodies
            .get(index as usize)
            .filter(|body| !body.is_reclaimed())
    }

    /// The body the call that returns to `return_address` was compiled in,
    /// which a frame holding that address keeps standing.
    #[cfg(all(test, ns_jit, debug_assertions))]
    pub(crate) fn body_returned_into(&self, return_address: u64) -> Option<BodyIndex> {
        let site = self.call_return(usize::try_from(return_address).ok()?)?;
        self.kept_body(site.body).map(|_| site.body)
    }

    /// A state with the JIT on and a zone of `bytes`, whatever the
    /// environment says, installing and entering at a push every body it
    /// compiles when `install_bodies_exiting_at_once` is set.
    #[cfg(all(test, ns_jit))]
    fn for_test(bytes: usize, install_bodies_exiting_at_once: bool) -> JitState {
        let layout = crate::heap::layout::Layout::apart();
        let Ok(zone) = reserve_zone(&layout, bytes) else {
            panic!("a zone")
        };
        JitState {
            zone: Some(zone),
            layout,
            unavailable: None,
            bodies: Vec::new(),
            returns: IdentityMap::default(),
            #[cfg(test)]
            return_lookups: Cell::new(0),
            body_lookup: BodyLookup::default(),
            enabled: true,
            counting: false,
            statistics: JitStatistics::default(),
            install_bodies_exiting_at_once,
            futures_exit: false,
            compile_at_entry: COMPILE_AT_ENTRY,
            compile_at_back_jump: COMPILE_AT_BACK_JUMP,
            #[cfg(ns_jit)]
            walk: materialize::Walk::default(),
            #[cfg(ns_jit)]
            raw_walk: materialize::RawWalk::default(),
            #[cfg(ns_jit)]
            last_stretch: standing::Description::default(),
            #[cfg(ns_jit)]
            last_held: standing::Description::default(),
            #[cfg(ns_jit)]
            held_names: standing::NamedByFrames::default(),
            #[cfg(ns_jit)]
            standing: None,
            #[cfg(ns_jit)]
            leaving: leaving::LeavingRecords::default(),
            #[cfg(ns_jit)]
            held: Vec::new(),
            #[cfg(ns_jit)]
            held_found: Cell::new(0),
            #[cfg(ns_jit)]
            described: IdentityMap::default(),
            #[cfg(ns_jit)]
            handlers_found: operations::HandlersFound::default(),
            #[cfg(all(test, ns_jit))]
            descriptions_read: Cell::new(0),
            #[cfg(all(test, ns_jit))]
            points_decoded: Cell::new(0),
            #[cfg(ns_jit)]
            stood_in: held::StoodIn::default(),
            #[cfg(ns_jit)]
            mark: None,
            #[cfg(ns_jit)]
            to_hold: None,
            #[cfg(ns_jit)]
            every_safepoint_exits: false,
            #[cfg(all(test, ns_jit))]
            copies_freed_at_safepoints: false,
            #[cfg(all(test, ns_jit, debug_assertions))]
            at_standing_safepoints: std::collections::VecDeque::new(),
            #[cfg(ns_jit)]
            withheld_by: None,
            #[cfg(ns_jit)]
            trapped_out: Vec::new(),
            #[cfg(ns_jit)]
            cut: cut::CutWalk::default(),
            walked: None,
            walked_in: None,
            exited_physical: None,
            #[cfg(ns_jit)]
            installations: 0,
            #[cfg(all(test, ns_jit))]
            before_resumption: None,
            #[cfg(all(test, ns_jit))]
            rebuild_at_return: None,
            #[cfg(all(test, ns_jit))]
            after_poll_exit: None,
            #[cfg(all(test, ns_jit))]
            left_at_poll: None,
            #[cfg(all(test, ns_jit))]
            before_search: None,
            #[cfg(all(test, ns_jit))]
            searches_stand: operations::SEARCHES_STAND.get(),
            #[cfg(all(test, ns_jit))]
            refuse_poll_entries: false,
            #[cfg(all(test, ns_jit))]
            fill_unlisted_words: false,
            #[cfg(all(test, ns_jit))]
            fail_optimizing_compiles: false,
            #[cfg(all(test, ns_jit))]
            recorder: None,
            refused_for_an_uncompiled_callee: false,
            #[cfg(ns_jit)]
            interpreted_callee: None,
            #[cfg(ns_jit)]
            unwind: None,
            #[cfg(debug_assertions)]
            interprets_callees: false,
            cut_declined_for_the_debugger: false,
            block: Rc::default(),
            block_stale: true,
            compaction_requested: false,
            zone_exhausted: false,
            wanted_bytes: 0,
            held_compiles: 0,
            fruitless_compactions: 0,
            bytes_freed_since_compaction: 0,
            unlinked: Vec::new(),
            #[cfg(debug_assertions)]
            unlinked_asked: 0,
            #[cfg(all(test, ns_jit))]
            stand_in: Vec::new(),
            zone_damping: crate::heap::limits::ShrinkDamping::default(),
            #[cfg(debug_assertions)]
            entries_in_progress: 0,
            abandoned: Vec::new(),
            revived_by_entries: false,
            revival_base: REVIVAL_ENTRIES,
            optimization_requests: Vec::new(),
            parked_for_recompilees: Vec::new(),
            budget_words_to_point: Vec::new(),
            optimization_budget: OPTIMIZATION_BUDGET,
            budget_set: OPTIMIZATION_BUDGET,
            switch_exit: false,
            replaced_wait: None,
            switch_enabled: true,
            run_floor: StackPosition::OUTERMOST,
            #[cfg(ns_jit)]
            customized: Vec::new(),
            #[cfg(ns_jit)]
            dependents: IdentityMap::default(),
            machine_words: crate::heap::machine_words::MachineWords::new(),
            tracer: crate::trace_events::EventTracer::default(),
            profile: None,
            #[cfg(ns_jit)]
            optimized_copies: None,
        }
    }
}

/// How a body's code lays its frame on the activation stack, in registers
/// of the physical frame (`docs/design/execution.md`, "The return addresses
/// lie in the frames").
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct FrameLayout {
    /// One past the last word the frame's code writes, but for a callee's
    /// frame: where the stack pointer of an architecture whose calls push
    /// stands while the body runs (`MacroAssembler::stand_at_extent`).
    pub(crate) extent: u32,
    /// One past the last word of the interpreter's frames an exit writes in
    /// this one's place (`Graph::rebuilt`), which may lie past the extent.
    pub(crate) rebuilt: u32,
    /// The first word of the area of the values' slots, past the arguments, the
    /// return address and the receiver (`r[vm.machine.raw-area]`).
    pub(crate) raw_start: u32,
    /// The words of that area; 0 for a body without one.
    pub(crate) raw_words: u16,
    /// Whether the arguments of every call end at the extent, as optimized
    /// code lays them; a frame of baseline code has them on the send's slots,
    /// where the interpreter has them.
    pub(crate) passes_at_the_end: bool,
    /// The words of the interpreter's header the frame holds while the code
    /// runs; the rest of the header of a frame the run loop pushed waits beside
    /// the stack (`Heap::take_over`).
    pub(crate) kept: HeaderWords,
    /// Where the frame's current class is found, if no word of it is that.
    pub(crate) own_class: optimizing::graph::OwnClass,
    /// Whether a frame whose registers a block may read holds every variable of
    /// its body, and not those alone that blocks name: baseline code's, and
    /// that of a copy compiled while a debugger has them all kept
    /// (`SnapshotTree::root_named`).
    pub(crate) holds_every_variable: bool,
}

impl FrameLayout {
    /// The layout of a frame without a raw area that ends before the
    /// register `extent`.
    pub(crate) fn of_registers(extent: u32) -> FrameLayout {
        FrameLayout {
            extent,
            rebuilt: extent,
            raw_start: extent,
            raw_words: 0,
            passes_at_the_end: false,
            kept: HeaderWords::ALL,
            own_class: optimizing::graph::OwnClass::Held,
            holds_every_variable: true,
        }
    }

    /// The words the stack must have room for from the frame's register 0 on:
    /// for the frame, and for those an exit writes in its place, which nothing
    /// can refuse.
    pub(crate) fn room(self) -> u32 {
        self.extent.max(self.rebuilt)
    }

    /// The register that register 0 of a callee taking `argument_count`
    /// arguments lies at, where the frame passes them at its end, so that each
    /// is stored once and no callee's words lie over the frame's
    /// (`r[vm.machine.raw-area]`). `None` where a callee lies on its send's
    /// slots.
    pub(crate) fn callee_register(self, argument_count: u16) -> Option<u32> {
        self.passes_at_the_end
            .then(|| self.extent - u32::from(argument_count))
    }
}

/// Where machine code is entered at a frame the run loop pushed.
#[derive(Clone, Copy)]
struct FrameEntry {
    entry: CodeOffset,
    /// One past the last word the entered code's frame reaches on the
    /// activation stack (`FrameLayout::extent`).
    end: StackPosition,
    /// The layout of that code's frame.
    layout: FrameLayout,
}

impl FrameEntry {
    /// The entry of baseline code at `entry`, whose frame is the interpreter's
    /// and ends before `end`.
    fn of_baseline(entry: CodeOffset, end: StackPosition) -> FrameEntry {
        FrameEntry {
            entry,
            end,
            layout: FrameLayout::default(),
        }
    }
}

/// An installed body, while it lives: its code, its method when it is
/// one's, and the feedback base it was compiled against.
#[derive(Clone)]
pub(crate) struct Installed {
    pub(crate) code: Rc<CompiledCode>,
    pub(crate) method: Option<Rc<MixinMethod>>,
    pub(crate) feedback_base: FeedbackBase,
    /// Whether the code may reify its frame (`InstalledBody::reifies`).
    pub(crate) reifies: bool,
    /// Whether the code is the body's optimized code (`Tier::Optimized`).
    pub(crate) optimized: bool,
    /// The body's index in `JitState::bodies`.
    pub(crate) index: u32,
    /// Whether the code is optimized code with an address
    /// `OptimizedMetadata::by_address` names: the only code whose metadata
    /// a leaf asks for its scope, found with the body, so that every other
    /// leaf call pays nothing for it and this one one probe of the
    /// metadata's table.
    pub(crate) described: bool,
    /// `InstalledBody::layout`.
    pub(crate) layout: FrameLayout,
}

/// The code machine code runs at an address inside it
/// (`JitState::running_at`), as the interpreter's activation of it would
/// name it: a leaf finds the instruction it is called for in it, without a
/// frame.
#[cfg(ns_jit)]
pub(crate) struct RunningCode {
    pub(crate) code: Rc<CompiledCode>,
    pub(crate) feedback_base: FeedbackBase,
    /// The scope whose code it is, where optimized code inlines it; `None`
    /// for a frame's own.
    pub(crate) inlined: Option<InlinedAt>,
}

/// An address of an installed copy of optimized code that
/// `OptimizedMetadata::by_address` names: the copy's metadata, and the
/// innermost scope the address lies in.
#[derive(Clone)]
pub(crate) struct InlinedAt {
    pub(crate) metadata: Rc<OptimizedMetadata>,
    pub(crate) scope: optimizing::graph::ScopeId,
}

impl InlinedAt {
    /// Whether the address lies in an inlined scope: one of the body's own
    /// is named only for what an exit there makes.
    #[cfg(ns_jit)]
    pub(crate) fn inlines(&self) -> bool {
        self.scope != optimizing::graph::ScopeId::ROOT
    }

    /// The body, method and feedback base of the inlined scope the address
    /// lies in.
    #[cfg(ns_jit)]
    pub(crate) fn scope(&self) -> &InlinedScope {
        self.metadata.scopes[self.scope.0 as usize]
            .as_ref()
            .expect("internal: an address's inlined scope is recorded")
    }
}

/// What an installed copy of optimized code keeps
/// (`docs/design/execution.md`, "The descriptions", "Inlining"): what its
/// frame is at every address of its code, which an exit rebuilds the
/// interpreter's frames from (`jit::materialize`), and what each inlined
/// scope runs.
#[cfg(ns_jit)]
pub(crate) struct OptimizedMetadata {
    pub(crate) descriptions: optimizing::description::Descriptions,
    /// The innermost scope of every address where the frame stands for more
    /// than its body's activation: one in an inlined scope, and one of the
    /// body's own where a block the compile eliminated is live
    /// (`InterruptPoint::stands_for_more_than_its_activation`). An exit's, a
    /// leaf call's and a call's return address, by its offset from the
    /// copy's start, which a compaction keeps. Asked where a description
    /// would be decoded for one number: by a leaf called in a scope, whose
    /// code and feedback base it takes, and by the profile.
    pub(crate) by_address: IdentityMap<u32, optimizing::graph::ScopeId>,
    /// Each scope's body, by its `ScopeId`; `None` for the copy's own,
    /// which its installed body names.
    pub(crate) scopes: Vec<Option<InlinedScope>>,
    /// The registers blocks share, which the code reads in the frame.
    pub(crate) shared: crate::bytecode::leftovers::SortedRanges,
}

#[cfg(ns_jit)]
impl OptimizedMetadata {
    /// The inlined scope of this number, which a description names; `None`
    /// for the copy's own.
    pub(crate) fn inlined_scope(&self, scope: u16) -> Option<&InlinedScope> {
        self.scopes[usize::from(scope)].as_ref()
    }
}

/// Without a JIT there is no copy.
#[cfg(not(ns_jit))]
pub(crate) struct OptimizedMetadata;

/// What an installed copy of optimized code relied on beyond its own body
/// and its key, recorded at its install (`docs/design/execution.md`,
/// "Invalidation"): whatever changes any of it frees the copy at once,
/// through the path every invalidation takes (`invalidate_copy`), so that
/// its cells, dispatching rows and machine entry rows are written afresh;
/// what the copy holds instead of relying on -- its inlined bodies' code
/// ids, which a full collection keeps named while it lives -- never
/// changes under it.
/// Its key's applications are not repeated here: the key's own rules free
/// a copy keyed on one (`invalidate_applications`, `forget_freed_copies`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct CopyDependencies {
    /// The instances guard of every application an arm or a customized
    /// read relied on: each type-case arm's guard, and each inlined
    /// scope's receiver's and entered application's -- whose chain, from
    /// the receiver's level up to the callee's definer, the lookup walked,
    /// whose layout a slot read takes its offset from and whose outer
    /// structure a lexical send walks. An install rebuilds every
    /// application one of whose levels it edits, so that replacing,
    /// removing or adding a method anywhere on that chain -- an override
    /// below the definer included -- rebuilds the receiver's application,
    /// and an edit of any other class none of these
    /// (`invalidate_applications`). A full collection that frees one
    /// mints it again for another application, which a type-case would
    /// take for the dead one (`forget_freed_copies`); it frees none while
    /// a customized copy's key lives without the copy
    /// (`copied_applications`), so
    /// that an application that lost its last class object -- a nested
    /// class's, made per enclosing object -- is found again in the
    /// application cache by the next class object made.
    pub(crate) applications: Vec<DispatchId>,
    /// Every inlined body's code id, a method's or a block's, by which the
    /// copy's interrupt points name its scopes
    /// (`optimizing::metadata::ScopeAtPoint`) and its polls' facts theirs
    /// (`optimizing::metadata::ScopeFact`), and every eliminated
    /// block's, whose closure an exit makes: a full collection names it
    /// while the copy lives, so that it is never freed and minted again
    /// for another body under it (`inlined_code_ids`). Never the copy's own
    /// for being its own, which may change under it: nothing the copy keeps
    /// names it (`r[vm.machine.zone-keeps-no-body-alive]`).
    pub(crate) code_ids: Vec<CodeId>,
}

impl CopyDependencies {
    /// The dependencies of a copy that relied on `relied_on`, its
    /// applications' guards read from `heap` at the safepoint the tree its
    /// plan was made from was taken at.
    #[cfg(ns_jit)]
    fn of_relied_on(heap: &Heap<'_>, relied_on: &optimizing::emit::ReliedOn) -> CopyDependencies {
        let mut applications: Vec<DispatchId> = relied_on.guards.clone();
        for index in &relied_on.applications {
            if let Some(application) = heap.application(*index) {
                let guard = application.dispatch_ids.instances;
                if guard != DispatchId::NONE && !applications.contains(&guard) {
                    applications.push(guard);
                }
            }
        }
        CopyDependencies {
            applications,
            code_ids: relied_on.bodies.clone(),
        }
    }
}

/// The body an inlined scope runs: held strongly, so that an exit can
/// write the scope's frame -- its code's row, its method's selector --
/// however long the copy lives, as a frame of the body would hold it.
#[cfg(ns_jit)]
pub(crate) struct InlinedScope {
    pub(crate) code: Rc<CompiledCode>,
    /// The method whose body it runs; `None` for a block's scope.
    pub(crate) method: Option<Rc<MixinMethod>>,
    /// The feedback base its sends' cells lie from -- a block's is its
    /// home's family's --, which a slide of the site ranges moves
    /// (`JitState::rewrite_moved_bases`).
    pub(crate) feedback_base: Cell<FeedbackBase>,
    /// Where its register 0 lies in the physical frame.
    pub(crate) offset: u16,
    /// How its current class is found, which an exit computes and
    /// writes: optimized code computes it only before a frame node.
    pub(crate) class: optimizing::graph::ClassRecipe,
    /// How many inlined scopes stand above the body's own where it runs,
    /// itself included, and the program counter of the body's own send they
    /// are inlined at (`optimizing::graph::Graph::way_to_the_root`).
    pub(crate) inlined_depth: u16,
    pub(crate) own_program_counter: u32,
}

/// How many bodies `BodyLookup` remembers: a power of two.
const BODY_LOOKUP_ENTRIES: usize = 256;

/// The bodies the last lookups by an address inside the code found, one
/// per entry an offset hashes to, each its index in `JitState::bodies`
/// plus one, 0 for none. The step and initializer leaves look their body
/// up by the code's own address, which the call returns do not record, and
/// DeltaBlue spent about a sixth of its time in the binary search over the
/// installed bodies such lookups made, a search a twin per closure-making
/// body lengthened. An entry is a hint, never trusted: it answers only
/// when the body it names still holds the offset and is not freed, and
/// only the body holding an offset can, since live installed bodies never
/// overlap -- so a compaction, a free or a replaced zone, which move, free
/// or drop bodies, need not clear it.
struct BodyLookup {
    entries: [Cell<u32>; BODY_LOOKUP_ENTRIES],
    /// The lookups that searched `bodies`, every one the entries did not
    /// answer: kept for the tests alone, so that no other build pays a
    /// store for it on every miss.
    #[cfg(test)]
    searches: Cell<u64>,
}

impl Default for BodyLookup {
    fn default() -> BodyLookup {
        BodyLookup {
            entries: std::array::from_fn(|_| Cell::new(0)),
            #[cfg(test)]
            searches: Cell::new(0),
        }
    }
}

impl BodyLookup {
    /// The two entries an offset into the zone hashes to, the first the
    /// one it is written into: the offsets of one body's leaf calls lie a few
    /// dozen bytes apart and bodies at least sixteen, so a multiplicative
    /// hash spreads both, and a pair of entries keeps two bodies whose
    /// offsets meet -- with one, two such leaf calls of a loop searched
    /// the bodies at every turn, bench_newarg 9% slower in a build whose
    /// layout made them meet.
    fn entries_of(&self, offset: u32) -> (&Cell<u32>, &Cell<u32>) {
        const SHIFT: u32 = u32::BITS - BODY_LOOKUP_ENTRIES.trailing_zeros();
        // Fibonacci hashing: 2^32 divided by the golden ratio, odd so that
        // the multiply is a bijection, whose top bits spread offsets that
        // differ in their low bits alone, as nearby leaf calls' do.
        const MULTIPLIER: u32 = 0x9E37_79B1;
        // The pair is the hash's with its lowest bit cleared, so that two
        // offsets meeting in it agree on which entry is the first.
        let first = (offset.wrapping_mul(MULTIPLIER) >> SHIFT) as usize & !1;
        (&self.entries[first], &self.entries[first + 1])
    }
}

/// `body` as `Installed`, while its code and method live. Inline, as
/// `JitState::body_of` is.
#[inline(always)]
fn upgraded(body: &InstalledBody, index: u32) -> Option<Installed> {
    let code = body.code.upgrade()?;
    let method = match &body.method {
        Some(method) => Some(method.upgrade()?),
        None => None,
    };
    Some(Installed {
        code,
        method,
        feedback_base: body.feedback_base,
        reifies: body.reifies,
        optimized: body.tier == Tier::Optimized,
        index,
        described: body.described,
        layout: body.layout,
    })
}

/// The paddings a measured build lays its code zone out with, set when it
/// is built (`NS_NEXT_ZONE_STUB_PADDING`, bytes before the first stub, and
/// `NS_NEXT_ZONE_BODY_PADDING`, bytes between the last stub and the first
/// body): the same machine code in another place in the zone runs at
/// another speed, so each of a measurement's builds carries its own
/// (`measuring-performance`). Unset, both are 0 and nothing is compiled in.
#[cfg(ns_jit)]
const ZONE_STUB_PADDING: u32 = padding_from(option_env!("NS_NEXT_ZONE_STUB_PADDING"));
#[cfg(ns_jit)]
const ZONE_BODY_PADDING: u32 = padding_from(option_env!("NS_NEXT_ZONE_BODY_PADDING"));

/// The largest padding a build accepts.
#[cfg(ns_jit)]
const MAXIMUM_ZONE_PADDING: u32 = 4096;

/// `text` as a padding: absent is 0; anything but a multiple of 16 up to
/// `MAXIMUM_ZONE_PADDING` in decimal fails the build.
#[cfg(ns_jit)]
const fn padding_from(text: Option<&str>) -> u32 {
    let Some(text) = text else {
        return 0;
    };
    let digits = text.as_bytes();
    assert!(!digits.is_empty(), "a zone padding is a decimal number");
    let mut value: u32 = 0;
    let mut index = 0;
    while index < digits.len() {
        assert!(
            digits[index].is_ascii_digit(),
            "a zone padding is a decimal number"
        );
        value = value * 10 + (digits[index] - b'0') as u32;
        assert!(
            value <= MAXIMUM_ZONE_PADDING,
            "a zone padding is at most 4096"
        );
        index += 1;
    }
    assert!(
        value.is_multiple_of(16),
        "a zone padding is a multiple of 16"
    );
    value
}

/// A zone of `bytes` with both stubs installed from its stub padding, or why there
/// is none: the reservation's error -- a system without what a zone needs
/// among them (`ns_memory::MemoryError::Unsupported`), which a host reports
/// rather than run interpreted unawares -- or stubs that do not fit.
#[cfg(ns_jit)]
fn reserve_zone(layout: &crate::heap::layout::Layout, bytes: usize) -> Result<Zone, String> {
    let writer = layout
        .reserve_code(bytes)
        .map_err(|error| error.to_string())?;
    zone_with_stubs(writer, bytes)
        .ok_or_else(|| format!("the code zone's stubs do not fit in {bytes} bytes"))
}

/// The zone `writer` writes, installing at most `bytes`, with every stub
/// installed from `stub_padding`; `None` when they do not fit.
#[cfg(ns_jit)]
fn zone_with_stubs(writer: ns_memory::CodeWriter, bytes: usize) -> Option<Zone> {
    zone_with_paddings(writer, bytes, ZONE_STUB_PADDING, ZONE_BODY_PADDING)
}

/// `zone_with_stubs`, the first stub `stub_padding` bytes into the zone and
/// the first body `body_padding` bytes past the last stub. The first body
/// starts there after a compaction and in a replaced zone too, since both
/// start from `bodies_start`.
#[cfg(ns_jit)]
fn zone_with_paddings(
    writer: ns_memory::CodeWriter,
    bytes: usize,
    stub_padding: u32,
    body_padding: u32,
) -> Option<Zone> {
    use macro_assembler::Abi;

    let limit = u32::try_from(bytes.min(writer.zone().size())).ok()?;
    let mut zone = Zone {
        writer,
        limit,
        next_offset: stub_padding,
        bodies_start: 0,
        entry_stub: CodeOffset(0),
        call_stub: CodeOffset(0),
        closure_call_stub: CodeOffset(0),
        exit_stub: CodeOffset(0),
        exit_past_standing: CodeOffset(0),
        resume_stub: CodeOffset(0),
        return_stub: CodeOffset(0),
        miss_stub: CodeOffset(0),
        refusing_stub: CodeOffset(0),
        cut_stub: CodeOffset(0),
        operation_stub: CodeOffset(0),
        polymorphic_stub: CodeOffset(0),
        megamorphic_stub: CodeOffset(0),
        dispatching_stub: CodeOffset(0),
        counting_dispatching_stub: CodeOffset(0),
        accessors: AccessorStubs {
            getters: Vec::new(),
            setters: Vec::new(),
            parameters: Vec::new(),
            mirror_methods: Vec::new(),
            row_stubs: Vec::new(),
            nil: CodeOffset(0),
            true_constant: CodeOffset(0),
            false_constant: CodeOffset(0),
            receiver: CodeOffset(0),
            act: CodeOffset(0),
            guarded_getters: Vec::new(),
            guarded_setters: Vec::new(),
            nested_classes: Vec::new(),
            guarded_nested_classes: Vec::new(),
            closure_values: Vec::new(),
            values_of_parameters: Vec::new(),
            culls: Vec::new(),
            builtin_classes: Vec::new(),
        },
    };
    zone.entry_stub = install(&mut zone, &stubs::assemble_entry_stub(Abi::host()).bytes).ok()?;
    zone.call_stub = install(&mut zone, &stubs::assemble_call_stub(Abi::host()).bytes).ok()?;
    zone.closure_call_stub = install(
        &mut zone,
        &stubs::assemble_closure_call_stub(Abi::host()).bytes,
    )
    .ok()?;
    let (exit_stub, past_standing) = stubs::assemble_exit_stub(Abi::host());
    zone.exit_stub = install(&mut zone, &exit_stub.bytes).ok()?;
    zone.exit_past_standing = CodeOffset(zone.exit_stub.0 + past_standing);
    zone.resume_stub = install(&mut zone, &stubs::assemble_resume_stub(Abi::host()).bytes).ok()?;
    zone.return_stub = install(&mut zone, &stubs::assemble_return_stub(Abi::host()).bytes).ok()?;
    zone.miss_stub = install(&mut zone, &stubs::assemble_miss_stub(Abi::host()).bytes).ok()?;
    zone.refusing_stub =
        install(&mut zone, &stubs::assemble_refusing_stub(Abi::host()).bytes).ok()?;
    zone.cut_stub = install(&mut zone, &stubs::assemble_cut_stub(Abi::host()).bytes).ok()?;
    zone.operation_stub = install(
        &mut zone,
        &stubs::assemble_operation_stub(Abi::host()).bytes,
    )
    .ok()?;
    zone.polymorphic_stub = install(
        &mut zone,
        &targets::assemble_polymorphic_stub(Abi::host()).bytes,
    )
    .ok()?;
    zone.megamorphic_stub = install(
        &mut zone,
        &targets::assemble_megamorphic_stub(Abi::host()).bytes,
    )
    .ok()?;
    zone.dispatching_stub = install(
        &mut zone,
        &targets::assemble_dispatching_stub(Abi::host(), false).bytes,
    )
    .ok()?;
    zone.counting_dispatching_stub = install(
        &mut zone,
        &targets::assemble_dispatching_stub(Abi::host(), true).bytes,
    )
    .ok()?;
    let (accessors, entries) = targets::assemble_accessor_stubs(Abi::host());
    let base = install(&mut zone, &accessors.bytes).ok()?.0;
    let placed = |offset: u32| CodeOffset(base + offset);
    zone.accessors = AccessorStubs {
        getters: entries
            .getters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        setters: entries
            .setters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        parameters: entries
            .parameters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        mirror_methods: entries
            .mirror_methods
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        row_stubs: entries
            .row_stubs
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        nil: placed(entries.nil),
        true_constant: placed(entries.true_constant),
        false_constant: placed(entries.false_constant),
        receiver: placed(entries.receiver),
        act: placed(entries.act),
        guarded_getters: entries
            .guarded_getters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        guarded_setters: entries
            .guarded_setters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        nested_classes: entries
            .nested_classes
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        guarded_nested_classes: entries
            .guarded_nested_classes
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        closure_values: entries
            .closure_values
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        values_of_parameters: entries
            .values_of_parameters
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
        culls: entries.culls.iter().map(|offset| placed(*offset)).collect(),
        builtin_classes: entries
            .builtin_classes
            .iter()
            .map(|offset| placed(*offset))
            .collect(),
    };
    zone.bodies_start = zone
        .next_offset
        .checked_add(body_padding)
        .filter(|start| *start <= zone.limit)?;
    zone.next_offset = zone.bodies_start;
    Some(zone)
}

#[cfg(not(ns_jit))]
fn reserve_zone(_layout: &crate::heap::layout::Layout, _bytes: usize) -> Result<Zone, String> {
    Err("this build has no machine code encoder".to_string())
}

/// Writes `bytes` at the zone's next aligned offset and answers it. Machine
/// code may be running from the zone meanwhile -- a leaf installs a callee
/// -- which holds no address an install moves: an install only appends,
/// and only a compaction, between entries, moves code (`jit::zone`).
fn install(zone: &mut Zone, bytes: &[u8]) -> Result<CodeOffset, Refusal> {
    install_aligned(zone, bytes, 1)
}

/// `install`, the code placed at a multiple of `alignment` bytes as well,
/// so that the data its assembler aligned from its start
/// (`Assembled::alignment`) is aligned in the zone.
fn install_aligned(zone: &mut Zone, bytes: &[u8], alignment: u32) -> Result<CodeOffset, Refusal> {
    let offset = zone
        .next_offset
        .checked_next_multiple_of(alignment.max(BODY_ALIGNMENT))
        .ok_or(Refusal::ZoneFull)?;
    let end = u32::try_from(bytes.len())
        .ok()
        .and_then(|length| offset.checked_add(length))
        .filter(|end| *end <= zone.limit)
        .ok_or(Refusal::ZoneFull)?;
    zone.writer
        .write(CodeOffset(offset), bytes)
        .map_err(|_| Refusal::ZoneFull)?;
    zone.next_offset = end
        .checked_next_multiple_of(BODY_ALIGNMENT)
        .unwrap_or(zone.limit);
    Ok(CodeOffset(offset))
}

/// The address a hit on an entry for `target` calls, its cell's `entry`
/// word (`inline_cache::cells::Cell`): a function of the target and of
/// this interpreter's JIT state, never of the send or the receiver, so
/// that the cell copies what the lookup decided. A site state that holds
/// no target of its own names the stub that finds one -- a polymorphic
/// site the polymorphic stub, which scans its block, a megamorphic one
/// the megamorphic stub, which probes the global cache's mirror
/// (`targets`) -- and a vacant one answers 0, as every target does where
/// there is no zone. A method machine code can run --
/// one with no fast path, found on any chain but a `doesNotUnderstand:`
/// handler's, whose body takes the method's arguments -- is reached
/// through its body's machine entry once its body has machine code in
/// this zone compiled against the entry's feedback base -- its optimized
/// code's once it has some (`JitState::entered_body`), whose install
/// writes every cell that named the baseline code afresh
/// (`optimize_requested`): behind a guard that is the receiver's own id,
/// the copy customized for the receiver's application and the one the
/// target's level names above it, once there is one
/// (`receiver_guarded_copy`), and the body's baseline code before; behind
/// a `super` or private lexical guard, S's or N's application word, the
/// body's dispatching entry once it has a customized copy, which finds
/// the receiver's (`dispatching_entry`); behind any other guard the
/// baseline code -- and through the
/// miss stub while its body may still be compiled, which compiles it and
/// rewrites the site's cell (`inline_cache::decide_at`). A factory's
/// body is reached the same way.
///
/// A target that is no method with code is reached through the stub
/// `stub_entry` chooses for it.
///
/// A body whose machine entry the cell is to name has its usage raised
/// (`InstalledBody::note_linked`): a cell is written only from its entry,
/// on the cold path of a miss, a fill or a refresh, so the hot path pays
/// nothing for the count, as Cog raises it only when it links a send.
pub(crate) fn cell_entry(
    state: &JitState,
    entry: &crate::interpreter::inline_cache::CacheEntry,
) -> u64 {
    entry_of_target(state, entry.guard, &entry.target, true)
}

/// `cell_entry` of the entry whose guard is `guard` and whose target is
/// `target`, for a holder that keeps the two apart: a global row, and a
/// cell made before its entry.
pub(crate) fn cell_entry_for(
    state: &JitState,
    guard: DispatchId,
    target: &crate::interpreter::inline_cache::Target,
) -> u64 {
    entry_of_target(state, guard, target, true)
}

/// `cell_entry_for` as a check of a cell reads it, raising no body's
/// usage: the verification of the cells (`InlineCaches::verify_cells`)
/// must not change which bodies a compaction frees.
pub(crate) fn expected_cell_entry(
    state: &JitState,
    guard: DispatchId,
    target: &crate::interpreter::inline_cache::Target,
) -> u64 {
    entry_of_target(state, guard, target, false)
}

/// The copy of `code` a cell guarded by `guard` names for a method target
/// found on `chain`, `level` superclass steps above the chain's start:
/// only a chain that starts at the receiver's class has the receiver's
/// own id as its guard, and so a receiver's application and, `level`
/// above it, the entered one -- the key's two halves. A `super` or
/// private lexical site's guard is the application of the class its
/// chain starts at, which tells nothing of the receiver.
fn receiver_guarded_copy<'state>(
    state: &'state JitState,
    code: &CompiledCode,
    guard: DispatchId,
    chain: crate::interpreter::resolve::Chain,
    level: u16,
) -> Option<&'state InstalledBody> {
    use crate::interpreter::resolve::Chain;
    if !matches!(chain, Chain::Public | Chain::Protected) || !code.jit.has_copies() {
        return None;
    }
    let key = code
        .jit
        .copies
        .borrow()
        .iter()
        .find(|copy| copy.key.receiver == guard && copy.level == Some(level))
        .map(|copy| copy.key)?;
    state.copy_of(code, key)
}

/// The dispatching entry of `code`'s lean body that a cell guarded on
/// `chain` names for a method target found against `feedback_base`,
/// raising the body's usage when `noting`: only
/// a `super` or private lexical chain's guard is the application word of
/// the class its chain starts at, which tells nothing of the receiver, so
/// such a cell names the entry once the body has a customized copy, and
/// its baseline code before (`targets::assemble_dispatching_stub`). The
/// entry lies in the lean body, whose usage the cell raises as a cell
/// naming its start does, and which a compaction moves it with.
#[cfg(ns_jit)]
fn dispatching_entry(
    state: &JitState,
    code: &CompiledCode,
    (chain, feedback_base): (crate::interpreter::resolve::Chain, FeedbackBase),
    noting: bool,
) -> Option<u64> {
    use crate::interpreter::resolve::Chain;
    if !matches!(chain, Chain::Private | Chain::Super) || !code.jit.has_copies() {
        return None;
    }
    let lean = state.installed(code)?;
    if lean.feedback_base != feedback_base || lean.dispatching.is_none() {
        return None;
    }
    // `copy_of` for each row, the body installed already: a row names
    // its own copy.
    let has_a_copy = code
        .jit
        .copies
        .borrow()
        .iter()
        .any(|copy| copy.body != NO_BODY && state.entrant_body(copy.body).is_some());
    if !has_a_copy {
        return None;
    }
    if noting {
        lean.note_linked();
    }
    state.dispatching_entry_address(code)
}

/// The dispatching entry `called` enters `code`'s lean body at, compiled
/// against `feedback_base`, while one to `DISPATCHING_ROWS` keys' rows
/// name an installed copy, so that every installed copy stands in a
/// dispatching row: no row is looked at further, since a row whose copy
/// is gone stands in no dispatching row and so sends the call to the
/// baseline code, which is what the call would enter without it. A body
/// with more copies is called through the key's lookup instead, which
/// reaches every copy (`called`). No cell is written from it.
#[cfg(ns_jit)]
fn called_dispatching_entry(
    state: &JitState,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
) -> Option<u64> {
    let copies = code.jit.installed_copies();
    if copies == 0 || copies > crate::heap::optimized_copies::DISPATCHING_ROWS {
        return None;
    }
    let lean = state.installed(code)?;
    let dispatching = lean
        .dispatching
        .filter(|_| lean.feedback_base == feedback_base)?;
    let zone = state.zone.as_ref()?;
    Some(
        zone.writer
            .zone()
            .executable_address(CodeOffset(lean.start + dispatching.entry)) as u64,
    )
}

/// No body has a dispatching entry without a JIT.
#[cfg(not(ns_jit))]
fn dispatching_entry(
    _state: &JitState,
    _code: &CompiledCode,
    _target: (crate::interpreter::resolve::Chain, FeedbackBase),
    _noting: bool,
) -> Option<u64> {
    None
}

/// `cell_entry_for`, raising the usage of the body it answers the
/// machine entry of when `noting`.
fn entry_of_target(
    state: &JitState,
    guard: DispatchId,
    target: &crate::interpreter::inline_cache::Target,
    noting: bool,
) -> u64 {
    let entry = decided_entry(state, guard, target, noting);
    #[cfg(debug_assertions)]
    if state.interprets_callees && state.runs_a_body(entry) {
        return if hands_over_for_stress(guard, target) {
            state.refusing_stub_address()
        } else {
            state.miss_stub_address()
        };
    }
    entry
}

/// Whether the cells of `target` for a receiver of `guard` refuse their calls
/// under the stress mode `INTERPRET_CALLEES` and hand the callee over, as those
/// of a body without machine code do, rather than name the miss stub, whose leaf
/// decides the send. About half of them, by what no slide and no compaction
/// changes, so that a cell written afresh says the same.
#[cfg(debug_assertions)]
fn hands_over_for_stress(
    guard: DispatchId,
    target: &crate::interpreter::inline_cache::Target,
) -> bool {
    use crate::interpreter::inline_cache::Target;
    let instructions = match target {
        Target::Method { method, .. } => method.code.instruction_count(),
        Target::Factory { code, .. } => code.instruction_count(),
        _ => 0,
    };
    (guard.bits() as usize + instructions).is_multiple_of(2)
}

/// `entry_of_target`, whatever the stress mode `INTERPRET_CALLEES` says.
fn decided_entry(
    state: &JitState,
    guard: DispatchId,
    target: &crate::interpreter::inline_cache::Target,
    noting: bool,
) -> u64 {
    use crate::interpreter::inline_cache::Target;
    let Some(zone) = state.zone.as_ref() else {
        return 0;
    };
    let address = |offset: CodeOffset| zone.writer.zone().executable_address(offset) as u64;
    let stubbed = match target {
        Target::Vacant => return 0,
        Target::Polymorphic { .. } => return address(zone.polymorphic_stub),
        Target::Megamorphic { .. } => return address(zone.megamorphic_stub),
        Target::Method {
            method,
            feedback_base,
            chain,
            level,
        } if runs_in_machine_code(method, *chain) => {
            if let Some(entry) =
                dispatching_entry(state, &method.code, (*chain, *feedback_base), noting)
            {
                return entry;
            }
            let body = receiver_guarded_copy(state, &method.code, guard, *chain, *level)
                .or_else(|| state.entered_body(&method.code, None))
                .filter(|body| body.feedback_base == *feedback_base);
            return match body {
                Some(body) => {
                    if noting {
                        body.note_linked();
                    }
                    address(CodeOffset(body.start))
                }
                None if state.may_compile(&method.code) => address(zone.miss_stub),
                None => address(zone.refusing_stub),
            };
        }
        Target::Method { method, chain, .. } => Stubbed::Method {
            method,
            chain: *chain,
        },
        Target::Slot {
            kind, chain, field, ..
        } => Stubbed::Slot {
            kind: *kind,
            chain: *chain,
            field: usize::try_from(*field).unwrap_or(usize::MAX),
        },
        Target::Primitive {
            primitive, chain, ..
        } => Stubbed::Primitive {
            primitive: *primitive,
            chain: *chain,
        },
        // A factory's body, entered on the class object the send
        // instantiates, as its receiver and its current class
        // (`baseline::BodyRole::Factory`). It has no sends, so its machine
        // code is compiled against the one base a body without sends has.
        // Nothing past a cell counts the arguments: every entry of a mixin
        // the heap names takes what its selector counts
        // (`Mixin::entry_defect`, `r[vm.activation.push-checks-arity]`).
        Target::Factory { code, .. } => {
            return match state.entered_body(code, None) {
                Some(body) => {
                    if noting {
                        body.note_linked();
                    }
                    address(CodeOffset(body.start))
                }
                None if state.may_compile(code) => address(zone.miss_stub),
                None => address(zone.refusing_stub),
            };
        }
        Target::NestedClass { field, chain, .. } => Stubbed::NestedClass {
            chain: *chain,
            field: *field,
        },
        // An initializer cell is written from its record, beside the
        // sites (`InlineCaches::refresh_initializer_cell`); a holder that
        // has only the target names no entry, and the initializer leaf
        // decides.
        Target::Initializer { .. } => return 0,
    };
    stub_entry(state, &stubbed).unwrap_or_else(|| address(zone.refusing_stub))
}

/// The machine entry of `code` an initializer cell names
/// (`inline_cache::initializer_entry`): its entered body's when that was
/// compiled against `feedback_base`, raising its usage when `noting`, and
/// 0 otherwise -- no stub, since the invocation that reads the cell calls
/// the initializer leaf for every entry it cannot call.
pub(crate) fn initializer_entry_address(
    state: &JitState,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    noting: bool,
) -> u64 {
    let Some(zone) = state.zone.as_ref() else {
        return 0;
    };
    // The initializer leaf decides every invocation then.
    #[cfg(debug_assertions)]
    if state.interprets_callees {
        return 0;
    }
    match state
        .entered_body(code, None)
        .filter(|body| body.feedback_base == feedback_base)
    {
        Some(body) => {
            if noting {
                body.note_linked();
            }
            zone.writer
                .zone()
                .executable_address(CodeOffset(body.start)) as u64
        }
        None => 0,
    }
}

/// A target that is no method with code, as a cache entry records it or
/// the lookup resolves it, for `stub_entry`.
pub(crate) enum Stubbed<'method> {
    /// A method with a fast path, or a `doesNotUnderstand:` handler.
    Method {
        method: &'method MixinMethod,
        chain: crate::interpreter::resolve::Chain,
    },
    Slot {
        kind: crate::mixin::AccessorKind,
        chain: crate::interpreter::resolve::Chain,
        field: usize,
    },
    Primitive {
        primitive: crate::builtins::primitive::Primitive,
        chain: crate::interpreter::resolve::Chain,
    },
    /// A nested class's accessor, its class cached in hidden slot `field`
    /// (`nested::NO_CACHED_FIELD` where no slot was recorded).
    NestedClass {
        chain: crate::interpreter::resolve::Chain,
        field: u32,
    },
}

/// The stub that does what `Mutator::act_with_base` does for `stubbed`
/// (`targets::assemble_accessor_stubs`; `docs/design/execution.md`, "Sends in
/// machine code"), chosen from it alone: a getter on a public or protected
/// chain, whose guard is the receiver's own, through its field's getter stub; a
/// quick method's constant, receiver or parameter through its stub, read off
/// the method, which is immutable, as `act` reads it on every hit; a setter on
/// a public or protected chain through its field's setter stub; a method whose
/// fast path is a leaf-safe mirror row through its row's own stub
/// (`MachineCall::Stub`) or, without one (`MachineCall::Leaf`), its row's
/// mirror method stub, through which one goes whose row is called with the
/// frames standing too; a method whose fast path activates a block -- a row
/// that activates its receiver (`BlockPrimitive::Value`), `^<parameter> value`
/// and `^<parameter> cull: self` of at most `SHIFTED_SLOTS` arguments --
/// through its closure stub (`targets::ClosureStub`); a builtin class's
/// accessor through its class's stub, which loads the class from the machine
/// words; a private or `super` slot accessor through its field's guarded stub,
/// which makes the guard check's first compare inline and goes on to the leaf
/// stub for the rest; a nested class's accessor on a public or protected chain
/// through its hidden slot's stub, and on a private or `super` chain through
/// its hidden slot's guarded stub, which compares the guard the entry recorded
/// as a guarded getter does; a getter or setter past the stubs' fields, a
/// nested class accessor past them or with no slot recorded and a primitive
/// that is a mirror send of a leaf-safe row through the leaf stub. `None` for
/// every other -- a row that gives the running frame an object or that the run
/// loop runs, a quick method activating a block at a send of more arguments
/// than a closure stub shifts past, a `doesNotUnderstand:` handler -- and where
/// there is no zone: the interpreter runs the send.
pub(crate) fn stub_entry(state: &JitState, stubbed: &Stubbed<'_>) -> Option<u64> {
    use crate::builtins::primitive::{BlockPrimitive, MachineCall, Primitive, mirror_entry};
    use crate::interpreter::resolve::Chain;
    use crate::mixin::{AccessorKind, MethodFastPath, QuickConstant};
    let zone = state.zone.as_ref()?;
    let address = |offset: CodeOffset| zone.writer.zone().executable_address(offset) as u64;
    let act = address(zone.accessors.act);
    let handler = |chain: Chain| {
        matches!(
            chain,
            Chain::DoesNotUnderstand | Chain::SuperDoesNotUnderstand
        )
    };
    let leaf_safe = |row| mirror_entry(row).machine_call.is_leaf_safe();
    match stubbed {
        Stubbed::Method { chain, .. }
        | Stubbed::Slot { chain, .. }
        | Stubbed::Primitive { chain, .. }
            if handler(*chain) =>
        {
            None
        }
        Stubbed::Method { method, .. } => match method.fast_path() {
            Some(MethodFastPath::Constant(constant)) => Some(address(match constant {
                QuickConstant::Nil => zone.accessors.nil,
                QuickConstant::True => zone.accessors.true_constant,
                QuickConstant::False => zone.accessors.false_constant,
            })),
            Some(MethodFastPath::Receiver) => Some(address(zone.accessors.receiver)),
            // A position past the send's arguments activates the method,
            // which no compiled send of the method's selector reaches.
            Some(MethodFastPath::Parameter(position))
                if usize::from(position) < method.argument_count =>
            {
                Some(
                    zone.accessors
                        .parameters
                        .get(usize::from(position))
                        .map_or(act, |entry| address(*entry)),
                )
            }
            Some(MethodFastPath::BuiltinClass(class)) => {
                // The mirror's class and `Top` have stubs only so that the
                // table is indexed by every class: no program names them,
                // so no accessor of theirs is ever recognized.
                debug_assert!(
                    !matches!(
                        class,
                        crate::types::BuiltinClass::VmMirror | crate::types::BuiltinClass::Top
                    ),
                    "internal: no accessor answers the mirror's class or Top"
                );
                Some(address(zone.accessors.builtin_classes[class as usize]))
            }
            // A row that activates its receiver, a closure, with the send's
            // arguments.
            Some(MethodFastPath::Mirror(row))
                if mirror_entry(row).primitive == Primitive::Block(BlockPrimitive::Value) =>
            {
                u8::try_from(method.argument_count)
                    .ok()
                    .and_then(|arity| zone.accessors.closure_values.get(usize::from(arity)))
                    .map(|entry| address(*entry))
            }
            // A position past the send's arguments activates the method,
            // as `Parameter`'s does.
            Some(MethodFastPath::ValueOfParameter(position)) => {
                parameter_stub_index(method.argument_count, usize::from(position))
                    .and_then(|index| zone.accessors.values_of_parameters.get(index))
                    .map(|entry| address(*entry))
            }
            Some(MethodFastPath::CullParameter(position)) => {
                parameter_stub_index(method.argument_count, usize::from(position))
                    .and_then(|index| zone.accessors.culls.get(index))
                    .map(|entry| address(*entry))
            }
            // The method of a row that runs a block activates that block, as
            // the entry says: the refused call pushes it
            // (`interpreted_calls::call`), for which a stub would first call a
            // leaf of its own.
            Some(MethodFastPath::Mirror(row))
                if mirror_entry(row).machine_call == MachineCall::Pushing
                    && matches!(mirror_entry(row).primitive, Primitive::Block(_)) =>
            {
                None
            }
            Some(MethodFastPath::Mirror(row)) => match mirror_entry(row).machine_call {
                MachineCall::Stub(_) => {
                    let Some(stub) = crate::builtins::primitive::row_stub_index(row.index()) else {
                        unreachable!("internal: a row with a stub has its stub's index");
                    };
                    Some(address(zone.accessors.row_stubs[stub]))
                }
                MachineCall::Leaf
                | MachineCall::Standing
                | MachineCall::Unwinding
                | MachineCall::Pushing => Some(
                    zone.accessors
                        .mirror_methods
                        .get(row.index())
                        .map_or(act, |entry| address(*entry)),
                ),
                MachineCall::OwnActivation | MachineCall::ByTheLoop => None,
            },
            _ => None,
        },
        Stubbed::Slot {
            kind: AccessorKind::Getter,
            chain: Chain::Public | Chain::Protected,
            field,
        } => Some(
            zone.accessors
                .getters
                .get(*field)
                .map_or(act, |entry| address(*entry)),
        ),
        Stubbed::Slot {
            kind: AccessorKind::Setter,
            chain: Chain::Public | Chain::Protected,
            field,
        } => Some(
            zone.accessors
                .setters
                .get(*field)
                .map_or(act, |entry| address(*entry)),
        ),
        Stubbed::Slot {
            kind,
            chain: Chain::Private | Chain::Super,
            field,
        } => Some(
            match kind {
                AccessorKind::Getter => &zone.accessors.guarded_getters,
                AccessorKind::Setter => &zone.accessors.guarded_setters,
            }
            .get(*field)
            .map_or(act, |entry| address(*entry)),
        ),
        Stubbed::Slot { .. } => Some(act),
        Stubbed::Primitive {
            primitive: Primitive::Mirror(row),
            ..
        } if leaf_safe(*row) => Some(act),
        Stubbed::Primitive { .. } => None,
        // On a chain whose cell compares the receiver's own guard the
        // recorded slot is the receiver's; past the stubs' slots the leaf
        // stub reads it as `act` does, and so does it where no slot was
        // recorded -- the miss leaf's lookup records none.
        Stubbed::NestedClass {
            chain: Chain::Public | Chain::Protected,
            field,
        } => Some(
            zone.accessors
                .nested_classes
                .get(usize::try_from(*field).unwrap_or(usize::MAX))
                .map_or(act, |entry| address(*entry)),
        ),
        // On a private or `super` chain the slot was decided from N's or
        // S's application: the guarded stub compares the receiver's guard
        // with the one the entry recorded first, and the leaf stub
        // decides every other receiver as `act` does.
        Stubbed::NestedClass {
            chain: Chain::Private | Chain::Super,
            field,
        } => Some(
            zone.accessors
                .guarded_nested_classes
                .get(usize::try_from(*field).unwrap_or(usize::MAX))
                .map_or(act, |entry| address(*entry)),
        ),
        Stubbed::NestedClass { .. } => None,
    }
}

/// The most arguments a send whose quick method activates a block may
/// place: a closure stub shifts the block's frame on past all the send's
/// slots, which its flags word holds in two bits
/// (`frames::CALL_SHIFT_BITS`), and so does the stub of a block row, whose
/// arities `targets::CLOSURE_VALUE_ARITIES` keeps within the same bound.
/// Every such quick method of the core library takes at most two.
pub(crate) const SHIFTED_SLOTS: u8 = 3;

/// The index of the closure stub of `^<parameter> value` or
/// `^<parameter> cull: self` for a send of `slots` arguments whose block
/// is the one at `position` (`targets::ClosureStub`): the entries of one
/// slot count, then of the next.
pub(crate) fn parameter_stub_index(slots: usize, position: usize) -> Option<usize> {
    (slots >= 1 && slots <= usize::from(SHIFTED_SLOTS) && position < slots)
        .then(|| slots * (slots - 1) / 2 + position)
}

/// Whether machine code runs `method`, found on `chain`, as an activation
/// of its body: exactly when `Mutator::act_with_base` pushes one for it --
/// no fast path, no `doesNotUnderstand:` handler -- and its body takes the
/// arguments its selector's send hands it, so that the call lays it on
/// the send's slots as the interpreter's push does.
pub(crate) fn runs_in_machine_code(
    method: &MixinMethod,
    chain: crate::interpreter::resolve::Chain,
) -> bool {
    use crate::interpreter::resolve::Chain;
    matches!(
        chain,
        Chain::Public | Chain::Protected | Chain::Private | Chain::Super
    ) && method.fast_path().is_none()
        && method.argument_count == usize::from(method.code.argument_count)
}

impl JitState {
    /// The address of the stub a send whose guard is not its cell's
    /// calls, the polymorphic stub; 0 where there is no zone.
    pub(crate) fn polymorphic_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.polymorphic_stub) as u64
        })
    }

    /// The address of the stub a `NonLocalReturn`'s template calls to cut
    /// the return (`stubs::assemble_cut_stub`); 0 where there is no zone.
    pub(crate) fn cut_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.cut_stub) as u64
        })
    }

    /// The address of the stub that has Rust run a mirror row with the frames
    /// standing (`stubs::assemble_operation_stub`); 0 where there is no zone.
    pub(crate) fn operation_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.operation_stub) as u64
        })
    }

    /// The address of the stub answering its receiver, which a compiled
    /// initializer invocation calls for a decision that runs no code
    /// (`jit::leaves`'s `initializer`); 0 where there is no zone.
    pub(crate) fn receiver_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer
                .zone()
                .executable_address(zone.accessors.receiver) as u64
        })
    }

    /// The address of the refusing stub, 0 where there is no zone.
    pub(crate) fn refusing_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.refusing_stub) as u64
        })
    }

    /// The address of the shared tail of every method body's dispatching
    /// entry (`targets::assemble_dispatching_stub`), 0 where there is no
    /// zone.
    pub(crate) fn dispatching_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.dispatching_stub) as u64
        })
    }

    /// The address of the dispatching entry's tail a body compiled with
    /// `counting` jumps to: the one that counts the calls it enters a copy
    /// by, or the shared tail; 0 where there is no zone.
    pub(crate) fn dispatching_tail_address(&self, counting: bool) -> u64 {
        if !counting {
            return self.dispatching_stub_address();
        }
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer
                .zone()
                .executable_address(zone.counting_dispatching_stub) as u64
        })
    }

    /// The listing `captured` makes of a body installed at `offset`: its
    /// base address, the one fact the install decides.
    #[cfg(ns_jit)]
    fn installed_listing(&self, captured: PendingCode, offset: CodeOffset) -> PendingListing {
        let Some(zone) = self.zone.as_ref() else {
            unreachable!("internal: a body is installed into a zone");
        };
        PendingListing::Code(PendingCode {
            base_address: zone.writer.zone().executable_address(offset) as u64,
            ..captured
        })
    }

    /// The address of the miss stub, 0 where there is no zone.
    pub(crate) fn miss_stub_address(&self) -> u64 {
        self.zone.as_ref().map_or(0, |zone| {
            zone.writer.zone().executable_address(zone.miss_stub) as u64
        })
    }

    /// The installed body `code`'s slot names, when it is compiled into
    /// this interpreter's zone and the JIT is on.
    fn installed(&self, code: &CompiledCode) -> Option<&InstalledBody> {
        let slot = &code.jit;
        let compiled =
            self.enabled && slot.state.get() == COMPILED && slot.zone.get() == self.zone_identity();
        compiled
            .then(|| self.entrant_body(slot.map.get()))
            .flatten()
    }

    /// The one uncustomized copy of optimized code installed beside the
    /// baseline code `installed` answers for `code`, if it has one.
    fn optimized(&self, code: &CompiledCode) -> Option<&InstalledBody> {
        self.installed(code)?;
        let index = code.jit.optimized.get();
        if index == NO_BODY {
            return None;
        }
        let body = self.entrant_body(index)?;
        debug_assert_eq!(
            body.tier,
            Tier::Optimized,
            "internal: a slot's optimized code is optimized"
        );
        Some(body)
    }

    /// Whether `copy`, or one that takes its place, can take a reified frame of
    /// its own body at a loop's head, one that keeps its registers for a block if
    /// `marked`: no block the compile eliminated stands in the way of that
    /// (`InstalledBody::takes_kept_blocks`), and one of its polls takes a frame
    /// of its own scope alone -- or it has none, and so lays out no loop of the
    /// frame's. One without a way for the frame is replaced
    /// (`RefusedAt::NoPoll`, `RefusedAt::NoSharingWay`).
    #[cfg(ns_jit)]
    fn takes_reified_frames(copy: &InstalledBody, marked: bool) -> bool {
        // A chain of one scope is the copy's own frame's alone.
        let mut own = (copy.polls.iter()).filter(|poll| poll.facts.scopes.len() == 1);
        let Some(first) = own.next() else {
            return true;
        };
        (!marked || copy.takes_kept_blocks)
            && std::iter::once(first)
                .chain(own)
                .any(|poll| !poll.facts.refused)
    }

    /// The customized copy of `code`'s optimized code installed for
    /// `key` beside the baseline code `installed` answers for it, if it
    /// has one.
    fn copy_of(&self, code: &CompiledCode, key: CustomizationKey) -> Option<&InstalledBody> {
        self.installed(code)?;
        let index = code.jit.copy_row(key)?.body;
        if index == NO_BODY {
            return None;
        }
        let body = self.entrant_body(index)?;
        debug_assert!(
            body.tier == Tier::Optimized && body.key == Some(key),
            "internal: a copy's row names its key's optimized code"
        );
        Some(body)
    }

    /// The optimized code an activation of `code` with `key` -- `None`
    /// for one whose key is not asked -- runs: the copy for its key once
    /// it has one, the body's one uncustomized copy otherwise, if it has
    /// that.
    fn optimized_for(
        &self,
        code: &CompiledCode,
        key: Option<CustomizationKey>,
    ) -> Option<&InstalledBody> {
        key.and_then(|key| self.copy_of(code, key))
            .or_else(|| self.optimized(code))
    }

    /// Whether `code` has optimized code of any kind here.
    fn has_optimized_code(&self, code: &CompiledCode) -> bool {
        self.optimized(code).is_some()
            || code
                .jit
                .copies
                .borrow()
                .iter()
                .any(|copy| copy.body != NO_BODY && self.copy_of(code, copy.key).is_some())
    }

    /// The machine code a push, a compiled call and a machine entry row
    /// enter `code` at for an activation with `key`: its optimized code for
    /// the key once it has some (`optimized_for`), its baseline code
    /// otherwise. Each starts with the same prologue and takes the same
    /// frame, so that whoever enters at the start needs no other change.
    /// Inline, since an interpreted send into machine code asks it on
    /// every call (`jit::called`), almost always without a key: a call
    /// out of line took 0.4% of CD's samples, a body without copies
    /// included.
    #[inline]
    fn entered_body(
        &self,
        code: &CompiledCode,
        key: Option<CustomizationKey>,
    ) -> Option<&InstalledBody> {
        match key {
            None => self.optimized(code).or_else(|| self.installed(code)),
            Some(key) => self.entered_copy(code, key),
        }
    }

    /// `entered_body` for `key`: `optimized_for`'s answer, else
    /// `installed`'s, with the slot's state read once.
    #[inline(never)]
    fn entered_copy(&self, code: &CompiledCode, key: CustomizationKey) -> Option<&InstalledBody> {
        let baseline = self.installed(code)?;
        let copy = code.jit.copy_row(key).map_or(NO_BODY, |row| row.body);
        let optimized = [copy, code.jit.optimized.get()]
            .into_iter()
            .filter(|&index| index != NO_BODY)
            .find_map(|index| self.entrant_body(index));
        debug_assert!(
            optimized.is_none_or(|body| body.tier == Tier::Optimized),
            "internal: a slot's optimized code is optimized"
        );
        Some(optimized.unwrap_or(baseline))
    }

    /// Where a compiled call enters `code`'s machine code for an
    /// activation with `key` -- its prologue, the body's first byte, its
    /// optimized code's for the key once it has some -- when it has
    /// machine code in this zone compiled against `feedback_base`.
    #[inline]
    fn machine_entry_of(
        &self,
        code: &CompiledCode,
        feedback_base: FeedbackBase,
        key: Option<CustomizationKey>,
    ) -> Option<CodeOffset> {
        let body = self.entered_body(code, key)?;
        (body.feedback_base == feedback_base).then_some(CodeOffset(body.start))
    }

    /// Where the run loop's push enters `code`'s optimized code for an
    /// activation with `key`, past its prologue, for an activation with
    /// `feedback_base`, when it has some.
    #[cfg(test)]
    fn optimized_push_entry(
        &self,
        code: &CompiledCode,
        feedback_base: FeedbackBase,
        key: Option<CustomizationKey>,
    ) -> Option<CodeOffset> {
        self.optimized_push(code, feedback_base, key)
            .map(|(entry, _, _)| entry)
    }

    /// `optimized_push_entry`, with the copy's deepest chain of inlined
    /// scopes and how its frame is laid out.
    fn optimized_push(
        &self,
        code: &CompiledCode,
        feedback_base: FeedbackBase,
        key: Option<CustomizationKey>,
    ) -> Option<(CodeOffset, u16, FrameLayout)> {
        let body = self.optimized_for(code, key)?;
        (body.feedback_base == feedback_base).then_some((
            CodeOffset(body.start + body.push_entry),
            body.deepest_chain,
            body.layout,
        ))
    }

    /// Where the run loop enters `code`'s baseline code at the instruction
    /// at `program_counter`, for an activation with `feedback_base`: a
    /// frame that goes on mid-body enters the only code with an entry at
    /// every instruction, and a push of a body with optimized code enters
    /// that instead (`optimized_push_entry`). Program counter 0 is read
    /// off the slot rather than searched for in the map.
    fn interpreter_entry(
        &self,
        code: &CompiledCode,
        feedback_base: FeedbackBase,
        program_counter: u32,
    ) -> Option<CodeOffset> {
        let body = self.installed(code)?;
        if body.feedback_base != feedback_base {
            return None;
        }
        if program_counter == 0 {
            return Some(CodeOffset(code.jit.first_instruction.get()));
        }
        let offset = body.map.machine_offset(program_counter)?;
        Some(CodeOffset(body.start + offset))
    }

    /// Whether an entry into `code` has nothing to count: the JIT is on
    /// and the body is compiled into this zone. Every
    /// other body's entry is `note_entry`'s -- one still counting, one
    /// compiled into another zone, and any while the JIT is off, which
    /// `note_entry` refuses.
    fn is_entered_here(&self, code: &CompiledCode) -> bool {
        self.enabled
            && code.jit.state.get() == COMPILED
            && code.jit.zone.get() == self.zone_identity()
    }

    /// Whether `code` may still be compiled into this zone: it is counting
    /// its entries, or compiled into another zone.
    fn may_compile(&self, code: &CompiledCode) -> bool {
        self.enabled && code.jit.state.get() <= COMPILED
    }

    /// Whether a cell's entry address `found` is one a cell of `expected`
    /// may still hold: the same, or the miss stub's, which the next miss
    /// at its site rewrites once its body is compiled or refused
    /// (`inline_cache::decide_at`).
    ///
    /// Under the stress mode `INTERPRET_CALLEES` the refusing stub's as well: a
    /// cell names it for a body that has machine code (`hands_over_for_stress`),
    /// and nothing rewrites it when that code is freed.
    pub(crate) fn cell_entry_may_be(&self, found: u64, expected: u64) -> bool {
        #[cfg(debug_assertions)]
        if self.interprets_callees && found != 0 && found == self.refusing_stub_address() {
            return true;
        }
        found == expected || (found != 0 && found == self.miss_stub_address())
    }

    /// Whether a call of `entry`, which a cell may name, enters a body: its own
    /// machine code or a closure stub.
    #[cfg(all(ns_jit, debug_assertions))]
    fn runs_a_body(&self, entry: u64) -> bool {
        use crate::trace_events::DeclinedStub;
        matches!(
            self.stub_at(entry),
            Some(DeclinedStub::Prologue | DeclinedStub::Dispatching | DeclinedStub::Closure)
        )
    }

    /// None is entered without a JIT.
    #[cfg(all(not(ns_jit), debug_assertions))]
    fn runs_a_body(&self, _entry: u64) -> bool {
        false
    }

    /// Whether the stress mode `INTERPRET_CALLEES` has the call that would
    /// enter `entry`, made by the code at `code_address`, go to the interpreter:
    /// one of optimized code that enters a body.
    #[cfg(ns_jit)]
    pub(crate) fn refuses_for_stress(&self, code_address: u64, entry: u64) -> bool {
        #[cfg(debug_assertions)]
        {
            self.interprets_callees
                && self.runs_a_body(entry)
                && self
                    .installed_body_at(materialize::return_address_of(code_address))
                    .is_some_and(|caller| caller.tier == Tier::Optimized)
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = (code_address, entry);
            false
        }
    }

    /// Whether `code`, called by the code at `address`, has machine code the
    /// stress mode `INTERPRET_CALLEES` keeps the call from.
    #[cfg(ns_jit)]
    fn runs_for_stress(&self, address: usize, code: &CompiledCode) -> bool {
        #[cfg(debug_assertions)]
        {
            self.interprets_callees
                && self.installed(code).is_some()
                && self
                    .installed_body_at(address)
                    .is_some_and(|caller| caller.tier == Tier::Optimized)
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = (address, code);
            false
        }
    }

    /// Whether the stress mode `INTERPRET_CALLEES` has the interpreter run the
    /// mirror row the code at `address` calls (`jit::operations`).
    #[cfg(all(ns_jit, debug_assertions))]
    fn keeps_an_operation(&self, address: usize) -> bool {
        self.interprets_callees
            && (self.installed_body_at(address))
                .is_some_and(|caller| caller.tier == Tier::Optimized)
    }

    /// Halves the exit count of every body compiled into this zone and of
    /// every abandoned one, and revives each abandoned body whose count
    /// fell below `REVIVAL_EXITS`: it counts its entries again
    /// (`JitSlot::forget`), its machine code long freed (`abandon`).
    /// Answers whether one was revived, here or by its entries since the
    /// last such answer (`note_abandoned_entry`), in which case the caller
    /// writes the cells that name the refusing stub afresh from their
    /// entries (`InlineCaches::refresh_all_cells`), so that a cell that named
    /// the refusing stub for a revived body names the miss stub again, which
    /// compiles it, and its callers call its machine code rather than have the
    /// interpreter run it above them.
    ///
    /// Run after every scavenge and full collection (`World::scavenge`,
    /// `World::collect`): the run's periodic event, as Strongtalk's zone
    /// sweeper divides each nmethod's uncommon-trap counter by its decay
    /// factor at every step (`nmethod::sweeper_step`,
    /// `prior-art/strongtalk/vm/code/nmethod.cpp:960-966`, run for each
    /// nmethod by `ZoneSweeper::nmethod_task`, `vm/runtime/sweeper.cpp:218`).
    /// A body that always exits is so compiled at most once per two of
    /// them; the pace is allocation's, and a run that allocates nothing
    /// revives by entries instead. The stress mode `COMPILE_EARLY` never
    /// abandons a body (`resumption_after_exit`), so it never revives one
    /// either.
    pub(crate) fn decay_exits(&mut self) -> bool {
        for (index, body) in self.bodies.iter().enumerate() {
            // Only the body its slot names, so that each slot's count is
            // halved once: one freed, or compiled anew since, is not.
            if let Some(code) = body.code.upgrade()
                && self.named_body(&code) == Some(index)
            {
                code.jit.decay_exits();
            }
            // Optimized code's own count, halved as its baseline code's
            // is, so that a rare exit of it does not add up to its
            // abandonment over a long run either.
            if body.tier == Tier::Optimized && body.is_entrant() {
                body.exits.update(|exits| exits / 2);
            }
        }
        let mut revived = 0;
        self.abandoned.retain(|body| {
            let Some(code) = body.upgrade() else {
                return false;
            };
            // A body refused since -- entered while the JIT was off -- is
            // no longer abandoned.
            if !code.jit.is_abandoned() {
                return false;
            }
            if code.jit.decay_exits() >= REVIVAL_EXITS {
                return true;
            }
            code.jit.forget();
            revived += 1;
            if self.tracer.traces(TraceCategory::Compile) {
                self.tracer.record(Pending::about(
                    TraceCategory::Compile,
                    &code,
                    PendingKind::Revived {
                        revival: Revival::Decay,
                    },
                ));
            }
            false
        });
        self.statistics.revived_bodies += revived;
        revived > 0 || std::mem::take(&mut self.revived_by_entries)
    }

    /// Counts an interpreted entry of the abandoned body `code`, and
    /// revives it at the last its abandonment waits for
    /// (`revival_entries`): the path to revival that needs no allocation,
    /// so that a run that never scavenges does not keep a lifetime budget.
    /// Deterministic, since it counts entries, never time. The count is the
    /// slot's state (`FIRST_ABANDONED`), which a push of the body adds to
    /// inline (`JitSlot::push_is_armed`); the misses that count the entry of
    /// a factory come here for each. The cells that refuse its calls are
    /// written afresh by the trigger's caller, which holds the mutator
    /// (`after_compile_trigger`).
    fn note_abandoned_entry(&mut self, code: &Rc<CompiledCode>) {
        let slot = &code.jit;
        let state = slot.state.get();
        if state < LAST_ABANDONED {
            slot.state.set(state + 1);
            return;
        }
        slot.forget();
        let revived = Rc::as_ptr(code);
        self.abandoned
            .retain(|body| !std::ptr::eq(body.as_ptr(), revived));
        self.statistics.revived_bodies += 1;
        self.revived_by_entries = true;
        if self.tracer.traces(TraceCategory::Compile) {
            self.tracer.record(Pending::about(
                TraceCategory::Compile,
                code,
                PendingKind::Revived {
                    revival: Revival::Entries,
                },
            ));
        }
    }

    /// Whether a body was revived by its entries since the cells were last
    /// written afresh for a revival, which the caller now does
    /// (`InlineCaches::refresh_all_cells`).
    pub(crate) fn take_revival(&mut self) -> bool {
        std::mem::take(&mut self.revived_by_entries)
    }
}

/// Where `code`'s machine code starts, when it is compiled into this
/// interpreter's zone and the JIT is on: a body compiled by another
/// interpreter, or into a zone since replaced, names a zone that is not
/// this one, and its offset means nothing here.
#[cfg(test)]
pub(crate) fn machine_entry(state: &JitState, code: &CompiledCode) -> Option<CodeOffset> {
    state.installed(code).map(|body| CodeOffset(body.start))
}

/// The address a compiled call enters `code` at for an activation with
/// `key` (`entry_key`), its machine entry, when it has machine code in
/// this zone compiled against `feedback_base`. Inline, as `entered_body`
/// is, for the interpreted sends into machine code (`called`,
/// `called_closure`).
#[inline]
pub(crate) fn machine_entry_address(
    state: &JitState,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    key: Option<CustomizationKey>,
) -> Option<u64> {
    let entry = state.machine_entry_of(code, feedback_base, key)?;
    let zone = state.zone.as_ref()?;
    Some(zone.writer.zone().executable_address(entry) as u64)
}

/// The key an entry into `code` on `receiver` at `current_class` asks
/// its copies for: `None` for a body with no copy installed for any key
/// (`JitSlot::has_installed_copy`), whose entry answers the same whatever
/// the key, so that only an entry into a customized body pays for the
/// lookups.
pub(crate) fn entry_key<'gc>(
    heap: &Heap<'gc>,
    code: &CompiledCode,
    receiver: Value<'gc>,
    current_class: Option<ClassReference<'gc>>,
) -> Option<CustomizationKey> {
    if !code.jit.has_installed_copy() {
        return None;
    }
    CustomizationKey::of_activation(heap, receiver, current_class)
}

/// `entry_key` for `activation`, read off its frame's header.
fn activation_key(
    heap: &Heap<'_>,
    code: &CompiledCode,
    activation: ActivationReference,
) -> Option<CustomizationKey> {
    if !code.jit.has_installed_copy() {
        return None;
    }
    let (receiver, current_class) = heap.activation_receiver_and_current_class(activation);
    CustomizationKey::of_activation(heap, receiver, current_class)
}

/// Counts an entry into `code`, an activation with `feedback_base` of
/// `method`'s body when it is one's; at its `COMPILE_AT_ENTRY`th, compiles
/// it. While the JIT is off, refuses it at once (`JitState::set_enabled`).
/// A body that cannot be compiled is refused for good; one that found no
/// room in the zone counts again, and while the zone stays exhausted
/// (`JitState::zone_exhausted`) entries of a body known not to fit the
/// room left are counted but compile nothing, each held compile counting
/// towards the next compaction (`JitState::hold_compile`).
/// A body compiled into a zone that is not this interpreter's -- another
/// interpreter's, or one since replaced -- is compiled again into this
/// one.
///
/// A caller that holds the mutator then calls `after_compile_trigger`,
/// which passes the compaction a full zone asks for on to the heap's
/// safepoint request and writes the cells a revival changed. `trigger`
/// is what the trace says made the compile: a compiled call's miss, or
/// an interpreted entry.
pub(crate) fn note_entry(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    method: Option<&Rc<MixinMethod>>,
    trigger: CompileTrigger,
) {
    let slot = &code.jit;
    if !state.enabled {
        // Once per body: a refused body is entered interpreted from then
        // on, but a test may refuse it again.
        if state.tracer.traces(TraceCategory::Compile) && slot.state.get() != REFUSED {
            state.tracer.record(Pending::about(
                TraceCategory::Compile,
                code,
                PendingKind::CompileRefused {
                    trigger,
                    reason: CompileRefusal::JitOff,
                },
            ));
        }
        slot.refuse();
        state.statistics.refused_bodies += 1;
        return;
    }
    match slot.state.get() {
        REFUSED | EXITS_AT_ONCE => {}
        FIRST_ABANDONED..=LAST_ABANDONED => state.note_abandoned_entry(code),
        COMPILED if slot.zone.get() == state.zone_identity() => {}
        // A body two interpreters ran in turn would be compiled again at
        // every switch, each time leaving its old code in the other's
        // zone; no body is run by two interpreters today
        // (`docs/issues/0019-a-body-shared-by-two-interpreters-would-be.md`).
        COMPILED => {
            if state.may_compile_now(slot) {
                compile_into_slot(state, code, feedback_base, literal_base, method, trigger);
            } else {
                hold_compile_of(state, code, Some(trigger));
            }
        }
        entries => {
            let entries = entries + 1;
            if entries < state.compile_at_entry {
                slot.state.set(entries);
            } else if state.may_compile_now(slot) {
                compile_into_slot(state, code, feedback_base, literal_base, method, trigger);
            } else {
                // Held at the entry that compiles, so that the first entry
                // after the zone has room again compiles a body that came
                // due meanwhile.
                slot.state.set(state.compile_at_entry);
                hold_compile_of(state, code, Some(trigger));
            }
        }
    }
}

/// Holds a compile of `code` the exhausted zone is known to have no room
/// for (`JitState::hold_compile`) -- its twin's for no `trigger` -- and
/// traces its first hold since it was last compiled: a body due at every
/// entry while the zone stays exhausted would otherwise be a line at
/// each, or, untraced, held without a word.
fn hold_compile_of(state: &mut JitState, code: &Rc<CompiledCode>, trigger: Option<CompileTrigger>) {
    state.hold_compile();
    if state.tracer.traces(TraceCategory::Compile)
        && state.tracer.first_hold(
            code,
            if trigger.is_none() {
                HeldCode::Twin
            } else {
                HeldCode::Body
            },
        )
    {
        let reason = HoldReason::ZoneFull;
        let kind = match trigger {
            Some(trigger) => PendingKind::CompileHeld { trigger, reason },
            None => PendingKind::TwinHeld { reason },
        };
        state
            .tracer
            .record(Pending::about(TraceCategory::Compile, code, kind));
    }
}

/// `note_entry` for a compiled call that found no machine code for its
/// callee (`inline_cache::decide_at`): the entry is counted only when it is
/// the one that compiles the body -- its `COMPILE_AT_ENTRY`th, or a body
/// compiled into another zone -- since the call is then made in machine
/// code. Otherwise nothing is counted: the call is refused, and the
/// interpreter's push of the callee, running the send again, counts it, so
/// that each push counts once.
pub(crate) fn note_entry_by_call(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    method: Option<&Rc<MixinMethod>>,
) {
    let compiles = state.enabled
        && state.may_compile_now(&code.jit)
        && match code.jit.state.get() {
            REFUSED | EXITS_AT_ONCE | FIRST_ABANDONED..=LAST_ABANDONED => false,
            COMPILED => code.jit.zone.get() != state.zone_identity(),
            entries => entries + 1 >= state.compile_at_entry,
        };
    if compiles {
        note_entry(
            state,
            code,
            feedback_base,
            literal_base,
            method,
            CompileTrigger::Call,
        );
    }
}

/// Compiles `code` into the zone and records the outcome in its slot and
/// the statistics, and for the trace with the `trigger` that asked for
/// it.
fn compile_into_slot(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    method: Option<&Rc<MixinMethod>>,
    trigger: CompileTrigger,
) {
    let started = std::time::Instant::now();
    let outcome = compile(state, code, feedback_base, literal_base, method);
    state.statistics.count_compile_time(started);
    // A full zone's refusal too: the body counts its entries again, and
    // the trace says why it was not compiled at the entry it came due.
    if state.tracer.traces(TraceCategory::Compile) {
        let kind = match &outcome {
            Ok((_, index, _)) => {
                let body = &state.bodies[*index as usize];
                PendingKind::Compiled {
                    trigger,
                    bytes: (body.end - body.start) as usize,
                }
            }
            Err(refusal) => PendingKind::CompileRefused {
                trigger,
                reason: CompileRefusal::from_refusal(*refusal),
            },
        };
        state
            .tracer
            .record(Pending::about(TraceCategory::Compile, code, kind));
    }
    match outcome {
        Ok((offsets, map, listing)) => {
            // After the compile's event, which the listing follows.
            if let Some(listing) = listing {
                state.tracer.record_listing(code, listing);
            }
            code.jit.compiled(state.zone_identity(), offsets, map);
            state.statistics.compiled_bodies += 1;
            if state.tracer.is_on() {
                state.tracer.body_compiled(code, false);
            }
        }
        Err(Refusal::ExitsAtOnce) => {
            code.jit.settle(EXITS_AT_ONCE);
            state.statistics.bodies_exiting_at_once += 1;
        }
        // No room is no reason to refuse the body for good: it counts its
        // entries again, and the zone is compacted at the next safepoint,
        // as Cog forgets which methods it could not compile at every
        // compaction (`nilUncoggableMethods`, `cointerp.c:18127-18128`).
        // A compile from inside a leaf, which cannot compact, only sets
        // the flags.
        // While the zone is already exhausted, a body that does not fit
        // the room left asks for nothing: only the held compiles do, so
        // that the retries keep their backoff.
        Err(Refusal::ZoneFull) => {
            code.jit.forget();
            if state.zone_exhausted {
                state.hold_compile();
            } else {
                state.compaction_requested = true;
                state.zone_exhausted = true;
            }
        }
        Err(
            Refusal::TooManyInstructions
            | Refusal::Unassembled(_)
            | Refusal::TooLarge
            | Refusal::TooManyDeadRegisters
            | Refusal::TooManyRegisters
            | Refusal::MakesItsActivation
            | Refusal::Internal(_),
        ) => {
            code.jit.refuse();
            state.statistics.refused_bodies += 1;
        }
    }
}

/// What follows every compile trigger that holds the mutator -- a push, a
/// miss, an initializer invocation, a future forced -- since `note_entry`
/// itself reaches only the JIT's state: the one place, so that no trigger
/// can skip either part.
/// - A compaction a compile asked for (`JitState::compaction_requested`)
///   is passed on to the heap, whose safepoint request the run loop polls.
///   Only a request: a leaf may call this, and the compaction waits for the
///   run loop's safepoint, where no machine code runs.
/// - A body the trigger's entry revived (`JitState::note_abandoned_entry`)
///   has every cell that names the refusing stub written afresh from its
///   entry (`InlineCaches::refresh_all_cells`), so that every caller's cell
///   of it names the miss stub again, not only the site that counted. A
///   leaf may write cells, as the miss leaf writes its own site's.
/// - Each body the trigger installed has its budget word pointed at its
///   row, armed with `OPTIMIZATION_BUDGET` unless it is armed already
///   (`point_budget_words`), before its code first runs.
/// - The trace events the trigger recorded are delivered
///   (`trace_events::flush`), but by a leaf's trigger
///   (`after_compile_trigger_in_leaf`).
///
/// Only the tests -- for a body installed, a compaction asked for, a
/// revival and a trace event pending -- stay inline, every part they
/// guard out of line (`trace_events::flush` is cold), so that the trigger
/// inlines into its callers and writes nothing into the JIT's state when
/// nothing happened.
pub(crate) fn after_compile_trigger(mutator: &mut Mutator<'_>) {
    after_compile_trigger_in_leaf(mutator);
    // What the trigger recorded is delivered before the code it compiled
    // runs, so that the sink hears of a body before it hears of its exits.
    if mutator.jit.tracer.has_pending() {
        crate::trace_events::flush(mutator);
    }
}

/// `after_compile_trigger` for a trigger a leaf makes -- the miss, the
/// initializer, the forcing and the twin leaf -- which records the trace
/// events and delivers none: a flush names bodies by walking the heap's
/// tables and runs the host's sink, which must not run while machine code
/// waits for the leaf: a sink's panic would unwind across the leaf's
/// shim. They wait for the next safepoint the run
/// reaches on its own (`Interpreter::safepoint`) or the host's run's
/// return, whichever comes first: no safepoint is requested for them,
/// since a forced one would make machine code exit at its next poll, and
/// the trace would show exits only tracing caused. The queue stays
/// bounded without one: what the leaves record is bounded by the program
/// -- a compile per body and per twin, at most three cache transitions
/// per send site -- however long the stretch in machine code.
///
/// Every initializer invocation a leaf decides passes through here,
/// nearly always with nothing installed and nothing recorded.
#[inline]
pub(crate) fn after_compile_trigger_in_leaf(mutator: &mut Mutator<'_>) {
    #[cfg(ns_jit)]
    if !mutator.jit.budget_words_to_point.is_empty() {
        point_budget_words(mutator);
    }
    if mutator.jit.compaction_requested {
        mutator.heap.request_safepoint();
    }
    if mutator.jit.take_revival() {
        mutator.caches.refresh_all_cells(&mutator.jit);
    }
}

/// What a compile answers: the body's offset and that of its instruction
/// at program counter 0, its index among the installed bodies, and its
/// listing when machine code is printed.
type Compiled = ([CodeOffset; 2], u32, Option<PendingListing>);

/// Compiles `code`, its sends' cells those of `feedback_base`'s range,
/// and installs its lean body, answering its offset and that of its
/// instruction at program counter 0, its index among the installed
/// bodies and, when machine code is printed, its listing. Its twin waits
/// for the first transfer or resumption that needs it (`compile_twin`).
#[cfg(ns_jit)]
fn compile(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    literal_base: Option<u32>,
    method: Option<&Rc<MixinMethod>>,
) -> Result<Compiled, Refusal> {
    let settings = CompileSettings {
        counting: state.counting,
        futures_exit: state.futures_exit,
        annotate: state.tracer.prints_code(),
        literal_base,
    };
    let body = assemble(
        macro_assembler::Abi::host(),
        settings,
        code,
        feedback_base,
        method,
        baseline::BodyCopy::Lean,
    )?;
    if body.exits_at_once && !state.install_bodies_exiting_at_once {
        return Err(Refusal::ExitsAtOnce);
    }
    // Every body has an instruction, its last a return or a jump, so a
    // map without program counter 0 is the JIT's own defect.
    let Some(first_instruction) = body.map.machine_offset(0) else {
        panic!("internal: a compiled body has no code for its first instruction");
    };
    let needed = needed_bytes(&body);
    let captured = settings
        .annotate
        .then(|| captured_code(&body, CodeTier::Baseline));
    let map = match install_body(state, code, method, feedback_base, body, settings, None) {
        Ok(map) => map,
        Err(Refusal::ZoneFull) => {
            state.wanted_bytes = state.wanted_bytes.max(needed);
            code.jit.needed.set(needed);
            return Err(Refusal::ZoneFull);
        }
        Err(refusal) => return Err(refusal),
    };
    let offset = CodeOffset(state.bodies[map as usize].start);
    let first_instruction = CodeOffset(offset.0 + first_instruction);
    let listing = captured.map(|captured| state.installed_listing(captured, offset));
    Ok(([offset, first_instruction], map, listing))
}

/// The listing of `body`, compiled as its `tier`, as it was assembled: its
/// bytes, its data words zeroed, and where they lie, its positions and
/// its annotations -- every fact but its base address, which its install
/// decides (`JitState::installed_listing`). Copied before the install,
/// which takes the body, and kept apart from the zone, where the code may
/// move or be freed before a flush delivers the listing.
#[cfg(ns_jit)]
fn captured_code(body: &baseline::BaselineBody, tier: CodeTier) -> PendingCode {
    let bytes = body.code.bytes.clone();
    let code_end = body.instructions_end;
    let words = body.words.as_ref().map_or_else(Vec::new, |words| {
        let named = |index: usize| {
            if body.budget_word == Some(index) {
                DataWord::Budget
            } else if body
                .dispatching
                .is_some_and(|dispatching| dispatching.rows_word == index)
            {
                DataWord::DispatchingRows
            } else if body
                .dispatching
                .is_some_and(|dispatching| dispatching.tail_word == index)
            {
                DataWord::DispatchingTail
            } else if let Some(transfer) = body
                .twin_transfers
                .iter()
                .find(|transfer| transfer.word == index)
            {
                DataWord::TwinTransfer {
                    program_counter: transfer.program_counter,
                }
            } else {
                DataWord::Other
            }
        };
        (words.start..words.end)
            .step_by(8)
            .zip(0usize..)
            .map(|(offset, index)| (offset, named(index)))
            .collect()
    });
    PendingCode {
        tier,
        key: None,
        architecture: macro_assembler::Abi::host().architecture(),
        base_address: 0,
        bytes,
        code_end,
        words,
        positions: body.positions.clone(),
        annotations: body.annotations.clone(),
        scopes: Vec::new(),
    }
}

/// The listing of the machine code a return to `scope`, a frame the debugger
/// names `name`, goes on in, marked at the return of the call it waits on;
/// `None` of one that goes on interpreted. A frame of optimized code that
/// stands goes on in that code (`standing_code_listing`), unless it is to leave
/// it: then, and as any other compiled frame, in its body's baseline code
/// (`baseline_code_listing`). `name_of` names a scope as the debugger does.
#[cfg(ns_jit)]
pub(crate) fn frame_code_listing<'gc>(
    mutator: &Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    name: &str,
    name_of: impl Fn(ScopeCursor<'gc>) -> String,
) -> Option<CodeListing> {
    if let Some(running) = scope.compiled() {
        if let Some((body, returns_to)) = held::stays_in(mutator, running.frame()) {
            let own = crate::heap::walk::RunningScope::own_of(running.frame());
            let own = ScopeCursor::running(&mutator.heap, own);
            return standing_code_listing(mutator, body, returns_to, own, &name_of(own));
        }
    } else if !(scope.activation())
        .is_some_and(|activation| mutator.heap.activation_is_compiled(activation))
    {
        return None;
    }
    baseline_code_listing(mutator, scope, name)
}

/// The listing of the optimized code installed at `body`, which `own`, named
/// `name`, stands in with every scope the code inlined, marked at `returns_to`,
/// the offset its callee returns to. Its bytes alone, with no position of an
/// instruction and no name of what a call reaches: an install keeps neither, and
/// the copy cannot be compiled again as it was, since what its plan was made
/// from has changed. The data words are zeroed, as in every listing.
#[cfg(ns_jit)]
fn standing_code_listing<'gc>(
    mutator: &Mutator<'gc>,
    body: BodyIndex,
    returns_to: u32,
    own: ScopeCursor<'gc>,
    name: &str,
) -> Option<CodeListing> {
    let state = &mutator.jit;
    let installed = &state.bodies[body as usize];
    let zone = state.zone.as_ref()?;
    let words = installed.words..installed.words_end;
    let mut bytes = zone.writer.bytes(installed.start..words.end)?;
    bytes[(words.start - installed.start) as usize..].fill(0);
    let listed = PendingCode {
        tier: CodeTier::Optimized,
        key: None,
        architecture: macro_assembler::Abi::host().architecture(),
        base_address: zone
            .writer
            .zone()
            .executable_address(CodeOffset(installed.start)) as u64,
        bytes,
        code_end: installed.instructions_end,
        words: words
            .step_by(8)
            .map(|word| (word - installed.start, DataWord::Other))
            .collect(),
        positions: Vec::new(),
        annotations: Vec::new(),
        scopes: Vec::new(),
    };
    let key = (installed.key).map(|key| crate::trace_events::key_names(mutator, key));
    Some(CodeListing {
        key,
        ..listed.frame_listing(&own.code(&mutator.heap), name, returns_to)
    })
}

/// The listing of the baseline code a return to `scope`, a frame stopped in
/// machine code and named `name`, resumes, marked at the return of the call it
/// waits on, as `resumed` would find that code: its body's lean code compiled into this zone
/// against the frame's feedback base, or that code's twin for a frame
/// reified. `None` where `resumed` would go on interpreted, and for a
/// reified frame whose twin is not compiled yet, which its resumption
/// would compile: a listing compiles nothing, so that asking for it
/// changes nothing it observes.
///
/// The bytes are read from the zone; the positions and the annotations,
/// which an install keeps nowhere, are those of the same body assembled
/// again with annotating on -- the precedent of the debugger's metadata,
/// compiled again on demand -- which changes no byte of its code: a debug
/// build checks that every byte up to the code's end is the zone's, once
/// the places a slide of the site ranges rewrote since are rewritten there
/// too. The data words are listed by kind with their bytes zeroed, as an install's
/// listing has them: the zone's hold addresses of the run.
#[cfg(ns_jit)]
fn baseline_code_listing<'gc>(
    mutator: &Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    name: &str,
) -> Option<CodeListing> {
    let state = &mutator.jit;
    let code = scope.code(&mutator.heap);
    let program_counter = scope.program_counter(&mutator.heap);
    let lean = state.installed(&code)?;
    if lean.feedback_base != scope.feedback_base(&mutator.heap) {
        return None;
    }
    let (body, tier, copy) = if scope.object(&mutator.heap).is_some() {
        let twin = state.entrant_body(lean.twin?)?;
        (twin, CodeTier::Twin, baseline::BodyCopy::Twin)
    } else {
        (lean, CodeTier::Baseline, baseline::BodyCopy::Lean)
    };
    let method = match &body.method {
        Some(method) => Some(method.upgrade()?),
        None => None,
    };
    let settings = CompileSettings {
        annotate: true,
        ..body.settings
    };
    let assembled = assemble(
        macro_assembler::Abi::host(),
        settings,
        &code,
        body.assembled_base,
        method.as_ref(),
        copy,
    )
    .ok()?;
    // A send's template makes one call, whose return is where the frame
    // goes on; a second would leave the mark ambiguous.
    let mut returns = body
        .map
        .returns
        .iter()
        .filter(|call| call.program_counter == program_counter);
    let mark = returns.next()?.machine_offset;
    debug_assert!(
        returns.next().is_none(),
        "internal: one call of a body returns into the send at a program counter"
    );
    let mut captured = captured_code(&assembled, tier);
    let zone = state.zone.as_ref()?;
    let code_end = captured.code_end;
    let installed = zone.writer.bytes(body.start..body.start + code_end)?;
    #[cfg(debug_assertions)]
    {
        let (assembled, current) = (body.assembled_base.raw(), body.feedback_base.raw());
        site_places::rewrite(
            macro_assembler::Abi::host(),
            &mut captured.bytes,
            &body.site_places,
            |site| site - assembled + current,
            body.feedback_base,
        );
        assert_eq!(
            installed[..],
            captured.bytes[..code_end as usize],
            "internal: a body assembled again is the body installed"
        );
    }
    captured.bytes.splice(..code_end as usize, installed);
    captured.base_address = zone
        .writer
        .zone()
        .executable_address(CodeOffset(body.start)) as u64;
    Some(captured.frame_listing(&code, name, mark))
}

#[cfg(not(ns_jit))]
pub(crate) fn frame_code_listing<'gc>(
    _mutator: &Mutator<'gc>,
    _scope: crate::heap::walk::ScopeCursor<'gc>,
    _name: &str,
    _name_of: impl Fn(crate::heap::walk::ScopeCursor<'gc>) -> String,
) -> Option<CodeListing> {
    None
}

/// `code` assembled for `abi` as its body's `copy` under `settings`, for
/// `method` when it is one's body, its sends' cells those of
/// `feedback_base`'s range. The JIT assembles for the host's convention;
/// a test assembles for another's, so that no host is needed to find an
/// operation its encoder cannot lay out.
#[cfg(ns_jit)]
fn assemble(
    abi: macro_assembler::Abi,
    settings: CompileSettings,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    method: Option<&Rc<MixinMethod>>,
    copy: baseline::BodyCopy,
) -> Result<baseline::BaselineBody, Refusal> {
    let mut macro_assembler = macro_assembler::MacroAssembler::new(abi);
    macro_assembler.set_count_back_edges(settings.counting);
    macro_assembler.set_annotating(settings.annotate);
    let role = baseline::BodyRole::of_code(code, method.is_some());
    baseline::compile(
        code,
        macro_assembler,
        feedback_base,
        settings.literal_base,
        role,
        settings.futures_exit,
        copy,
    )
}

/// The bytes `body` needs of the zone, its alignment's slack included:
/// what a compile that found no room records, so that an exhausted zone
/// assembles it again only once it has that much (`may_compile_now`).
#[cfg(ns_jit)]
fn needed_bytes(body: &baseline::BaselineBody) -> u32 {
    u32::try_from(body.code.bytes.len())
        .unwrap_or(u32::MAX)
        .saturating_add(body.code.alignment.max(BODY_ALIGNMENT))
}

/// Installs `body`, a compile of `code` -- `method`'s body when it is
/// one's -- against `feedback_base`, and records its call returns,
/// answering its index among the installed bodies: `Refusal::TooLarge`
/// for a body the zone could not hold even with every other body freed,
/// and `Refusal::ZoneFull` for one the room left does not hold.
/// `optimized` names the lean body whose optimized code `body` is, and
/// what the copy keeps of its inlining; `None` for baseline code.
#[cfg(ns_jit)]
fn install_body(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    method: Option<&Rc<MixinMethod>>,
    feedback_base: FeedbackBase,
    body: baseline::BaselineBody,
    settings: CompileSettings,
    mut optimized: Option<OptimizedInstall>,
) -> Result<u32, Refusal> {
    let baseline = optimized.as_ref().map(|optimized| optimized.baseline);
    let metadata = optimized
        .as_ref()
        .map(|optimized| Rc::clone(&optimized.metadata));
    let described = metadata
        .as_ref()
        .is_some_and(|metadata| !metadata.by_address.is_empty());
    // An id a poll's facts name and no collection keeps for the copy would
    // be freed under it, and the poll refuse every frame from then on.
    debug_assert!(
        optimized.as_ref().is_none_or(|optimized| {
            let kept = &optimized.dependencies.code_ids;
            let mut scopes = optimized.polls.iter().flat_map(|poll| &poll.facts.scopes);
            scopes.all(|scope| scope.inlined.is_none_or(|inlined| kept.contains(&inlined)))
        }),
        "internal: a copy keeps the inlined bodies its polls name"
    );
    let Some(zone) = state.zone.as_mut() else {
        panic!("internal: the JIT is on without a zone");
    };
    let map = u32::try_from(state.bodies.len()).map_err(|_| Refusal::ZoneFull)?;
    // A body the zone could not hold even with every other body freed is
    // refused for good, rather than compacting the zone in vain at every
    // second entry.
    if !zone.holds_when_empty(&body.code) {
        return Err(Refusal::TooLarge);
    }
    // The body's data words, its closure sites and its transfers among
    // them, are installed with it, zeroed, so that each is filled at its
    // first run; a zone too full for the code and its words refuses both,
    // and the compaction that follows frees room for them at least.
    let offset = install_aligned(zone, &body.code.bytes, body.code.alignment)?;
    let length = u32::try_from(body.code.bytes.len()).map_err(|_| Refusal::ZoneFull)?;
    for call in &body.map.returns {
        // A call made inside an inlined scope is its scope's body's send,
        // its slots numbered in the scope.
        let scope = metadata.as_ref().and_then(|metadata| {
            let scope = metadata.by_address.get(&call.machine_offset)?;
            metadata.scopes[scope.0 as usize].as_ref()
        });
        let call_code = scope.map_or(code, |scope| &scope.code);
        // Every call of a body is a cached send's or an initializer
        // invocation's (`sends`).
        let Some(slots) = sends::call_slots(call_code, call.program_counter) else {
            unreachable!("internal: a body calls only at a cached send or an initializer's");
        };
        state.returns.insert(
            offset.0 + call.machine_offset,
            ReturnSite {
                body: map,
                program_counter: call.program_counter,
                argument_base: slots.argument_base,
                argument_count: slots.argument_count,
                scope_offset: scope.map_or(0, |scope| scope.offset),
                inlined_depth: scope.map_or(0, |scope| scope.inlined_depth),
                own_program_counter: scope
                    .map_or(call.program_counter, |scope| scope.own_program_counter),
                selector: slots.selector,
            },
        );
    }
    let words = body.words.as_ref().map_or(length, |words| words.start);
    let twin_transfers = body
        .twin_transfers
        .iter()
        .map(|transfer| {
            let Some(offset) = u32::try_from(transfer.word)
                .ok()
                .and_then(|word| word.checked_mul(8))
                .and_then(|bytes| bytes.checked_add(words))
            else {
                unreachable!("internal: a body's data words lie within its bytes");
            };
            TwinTransferWord {
                program_counter: transfer.program_counter,
                offset,
            }
        })
        .collect();
    let budget_word = body.budget_word.map(|word| {
        let Some(offset) = u32::try_from(word)
            .ok()
            .and_then(|word| word.checked_mul(8))
            .and_then(|bytes| bytes.checked_add(words))
        else {
            unreachable!("internal: a body's data words lie within its bytes");
        };
        offset
    });
    let unpointed = budget_word.map(|_| state.unpointed_budget_address());
    let push_entry = body.map.machine_offset(0).unwrap_or(0);
    let word_offset = |word: usize| {
        let Some(offset) = u32::try_from(word)
            .ok()
            .and_then(|word| word.checked_mul(8))
            .and_then(|bytes| bytes.checked_add(words))
        else {
            unreachable!("internal: a body's data words lie within its bytes");
        };
        offset
    };
    let dispatching = body.dispatching.map(|dispatching| InstalledDispatching {
        entry: dispatching.entry,
        rows_word: word_offset(dispatching.rows_word),
        tail_word: word_offset(dispatching.tail_word),
        rows: 0,
    });
    state.bodies.push(InstalledBody {
        code: Rc::downgrade(code),
        method: method.map(Rc::downgrade),
        kept: None,
        feedback_base,
        #[cfg(ns_jit)]
        assembled_base: feedback_base,
        #[cfg(ns_jit)]
        site_places: body.site_places,
        #[cfg(all(ns_jit, debug_assertions))]
        operation_starts: body.code.operation_starts,
        #[cfg(ns_jit)]
        instructions_end: body.instructions_end,
        reifies: body.reifies,
        twin: None,
        lean: None,
        #[cfg(ns_jit)]
        takes_kept_blocks: optimized
            .as_ref()
            .is_some_and(|optimized| optimized.takes_kept_blocks),
        twin_transfers,
        twin_needed: 0,
        settings,
        start: offset.0,
        end: offset.0 + length,
        words: offset.0 + words,
        words_end: offset.0 + body.words.as_ref().map_or(length, |words| words.end),
        map: body.map,
        alignment: body.code.alignment.max(BODY_ALIGNMENT),
        usage: Cell::new(zone::INITIAL_USAGE),
        state: BodyState::Entrant,
        budget_word,
        tier: if baseline.is_some() {
            Tier::Optimized
        } else {
            Tier::Baseline
        },
        baseline,
        push_entry,
        exits: Cell::new(0),
        #[cfg(ns_jit)]
        given_up: false,
        trapped_sites: RefCell::new(Vec::new()),
        optimized_needed: 0,
        key: None,
        dispatching,
        metadata,
        described,
        deepest_chain: optimized
            .as_ref()
            .map_or(0, |optimized| optimized.deepest_chain),
        layout: optimized.as_ref().map_or_else(
            || FrameLayout::of_registers(u32::from(sends::window_end(code))),
            |optimized| optimized.layout,
        ),
        argument_count: code.argument_count,
        is_block: code.kind == crate::bytecode::CodeKind::Block,
        polls: optimized
            .as_ref()
            .map_or_else(Vec::new, |optimized| optimized.polls.clone()),
        stands: optimized
            .as_mut()
            .map_or_else(Vec::new, |optimized| std::mem::take(&mut optimized.stands)),
        dependencies: optimized.map_or_else(CopyDependencies::default, |optimized| {
            optimized.dependencies
        }),
        installation: state.installations,
    });
    state.installations += 1;
    // Until it is pointed at its row the code spends from the unpointed
    // budget, whose first spend calls the leaf: the word is never one the
    // spend must test for.
    if let Some(unpointed) = unpointed {
        state.write_budget_word(map, unpointed);
        state.budget_words_to_point.push(map);
    }
    // Likewise its dispatching entry finds no copy until its word is
    // pointed with the budget's (`point_budget_word`); the tail never
    // moves.
    if dispatching.is_some() {
        let vacant = state.copies_table().vacant_address();
        let tail = state.dispatching_tail_address(settings.counting);
        state.write_dispatching_words(map, Some(vacant), Some(tail));
    }
    Ok(map)
}

/// Compiles the twin of the lean body at `lean` in `bodies` -- the same
/// instructions compiled to reify their frame (`baseline::BodyCopy::Twin`)
/// -- installs it, and writes the lean body's transfer words with the
/// twin's address of each `MakeClosure`, answering the twin's index; the
/// twin's, if it is compiled already. Called by the twin leaf at a
/// transfer and by the resumption of a reified frame, both before
/// anything of the frame is written; an install only appends, so no
/// address a frame or a holder keeps moves. A zone with no room for the
/// twin is treated as for any body that finds none (`compile_into_slot`):
/// a compaction is asked for, and while the zone stays exhausted a twin
/// known not to fit the room left is not assembled again.
#[cfg(ns_jit)]
fn compile_twin(state: &mut JitState, lean: u32) -> Result<u32, Refusal> {
    let Some(body) = state.entrant_body(lean) else {
        unreachable!("internal: a twin is compiled for a live lean body");
    };
    debug_assert!(body.lean.is_none(), "internal: a twin has no twin");
    if let Some(twin) = body.twin {
        return Ok(twin);
    }
    let (needed, mut settings) = (body.twin_needed, body.settings);
    settings.annotate = state.tracer.prints_code();
    let Some(installed) = upgraded(body, lean) else {
        unreachable!("internal: a lean body running or resumed lives");
    };
    if installed.code.jit.twin_refused.get() {
        return Err(Refusal::TooLarge);
    }
    if !state.may_compile_needing(needed) {
        hold_compile_of(state, &installed.code, None);
        return Err(Refusal::ZoneFull);
    }
    let started = std::time::Instant::now();
    let twin = match assemble(
        macro_assembler::Abi::host(),
        settings,
        &installed.code,
        installed.feedback_base,
        installed.method.as_ref(),
        baseline::BodyCopy::Twin,
    ) {
        Ok(twin) => twin,
        Err(refusal) => {
            state.statistics.count_compile_time(started);
            installed
                .code
                .jit
                .twin_refused
                .set(refusal != Refusal::ZoneFull);
            return Err(refusal);
        }
    };
    let needed = needed_bytes(&twin);
    let captured = settings
        .annotate
        .then(|| captured_code(&twin, CodeTier::Twin));
    let installation = install_body(
        state,
        &installed.code,
        installed.method.as_ref(),
        installed.feedback_base,
        twin,
        settings,
        None,
    );
    state.statistics.count_compile_time(started);
    let index = match installation {
        Ok(index) => index,
        Err(Refusal::ZoneFull) => {
            state.wanted_bytes = state.wanted_bytes.max(needed);
            state.bodies[lean as usize].twin_needed = needed;
            if state.zone_exhausted {
                hold_compile_of(state, &installed.code, None);
            } else {
                state.compaction_requested = true;
                state.zone_exhausted = true;
            }
            return Err(Refusal::ZoneFull);
        }
        Err(refusal) => {
            installed.code.jit.twin_refused.set(true);
            return Err(refusal);
        }
    };
    // A twin is as used as its lean body: the pair is freed as one.
    let usage = state.bodies[lean as usize].usage.get();
    let twin_body = &mut state.bodies[index as usize];
    twin_body.lean = Some(lean);
    twin_body.usage.set(usage);
    let lean_body = &mut state.bodies[lean as usize];
    lean_body.twin = Some(index);
    lean_body.twin_needed = 0;
    state.write_transfer_words(lean);
    state.statistics.compiled_twins += 1;
    if state.tracer.traces(TraceCategory::Compile) {
        let twin = &state.bodies[index as usize];
        let bytes = (twin.end - twin.start) as usize;
        state.tracer.record(Pending::about(
            TraceCategory::Compile,
            &installed.code,
            PendingKind::CompiledTwin { bytes },
        ));
    }
    // After the compile's event, which the listing follows; delivered at
    // the next flush, which a twin compiled in its leaf waits for.
    if let Some(captured) = captured {
        let offset = CodeOffset(state.bodies[index as usize].start);
        let listing = state.installed_listing(captured, offset);
        state.tracer.record_listing(&installed.code, listing);
    }
    if state.tracer.is_on() {
        state.tracer.body_compiled(&installed.code, true);
    }
    Ok(index)
}

/// The twin leaf's work (`leaves::twin`): the twin of the lean body the
/// address inside the code `code_address` lies in compiled, unless it is,
/// answering whether it is. A body that was unlinked gets none, and its
/// frame leaves for the interpreter: a twin compiled now would be one of
/// code nothing enters any more.
#[cfg(ns_jit)]
pub(crate) fn compile_twin_at(state: &mut JitState, code_address: usize) -> bool {
    let Some(index) = state.installed_index_at(code_address) else {
        unreachable!("internal: a transfer lies in an installed body");
    };
    if !state.bodies[index as usize].is_entrant() {
        return false;
    }
    compile_twin(state, index).is_ok()
}

/// Points the budget word of every body installed since the last trigger
/// at its body's row (`point_budget_word`), before its code first runs
/// (`after_compile_trigger`).
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn point_budget_words(mutator: &mut Mutator<'_>) {
    for index in std::mem::take(&mut mutator.jit.budget_words_to_point) {
        // Here and not at the compile, which reaches the JIT's state alone.
        if !mutator.jit.bodies[index as usize].reifies {
            mutator.stress.compile_early.act();
        }
        point_budget_word(mutator, index, None);
    }
}

/// What is left of each installed body's armed budget, by the body's
/// address, read before a full collection's `reclaim_ids` frees the ids
/// the rows are indexed by and clears their rows: the after-collection
/// pass arms each body's row of the id it has then with it
/// (`point_budget_words_after_collection`), so that a body whose id was
/// freed -- every method no activation runs -- keeps the budget it spent
/// rather than starting afresh at every collection.
#[cfg(ns_jit)]
pub(crate) fn budgets_before_collection(mutator: &Mutator<'_>) -> IdentityMap<usize, i64> {
    let mut budgets = IdentityMap::default();
    for body in mutator
        .jit
        .bodies
        .iter()
        .filter(|body| !body.is_reclaimed())
    {
        if let Some(code) = body.code.upgrade()
            && let Some(budget) = mutator.heap.armed_optimization_budget(&code)
        {
            budgets.insert(Rc::as_ptr(&code) as usize, budget);
        }
    }
    budgets
}

/// Without a JIT no body has a budget.
#[cfg(not(ns_jit))]
pub(crate) fn budgets_before_collection(_mutator: &Mutator<'_>) -> IdentityMap<usize, i64> {
    IdentityMap::default()
}

/// Points the budget word of every installed body afresh after a full
/// collection's `reclaim_ids`, which may have freed the code ids the rows
/// are indexed by, and before the table gives the rows past the code
/// table back (`World::collect`): the id of a body that lives is asked of
/// the heap again -- minted afresh for one whose id was freed, which only
/// what holds the body keeps alive, so that no body outlives its holders
/// for its machine code's sake -- and its row armed with what was left of
/// its budget, `carried` (`budgets_before_collection`); a dead body's
/// word names the unpointed budget.
#[cfg(ns_jit)]
pub(crate) fn point_budget_words_after_collection(
    mutator: &mut Mutator<'_>,
    carried: &IdentityMap<usize, i64>,
) {
    mutator.jit.budget_words_to_point.clear();
    vacate_released_dispatching_blocks(mutator);
    let unpointed = mutator.jit.unpointed_budget_address();
    for index in 0..mutator.jit.bodies.len() {
        let index = u32::try_from(index).expect("internal: a body's index fits a u32");
        if !point_budget_word(mutator, index, Some(carried)) {
            mutator.jit.write_budget_word(index, unpointed);
            // A dead body's word may name a block whose id was minted for
            // another body.
            mutator.jit.point_dispatching_rows(index, None);
        }
    }
    #[cfg(debug_assertions)]
    mutator.jit.verify_no_block_is_left_with_rows();
}

/// Writes vacant, at the start of the pass after a full collection
/// (`point_budget_words_after_collection`), the block of every lean body
/// whose code died or had its code id freed by the collection: the pass
/// points such a body's word at the vacant block, or at the block of the
/// id minted for it afresh, and the collection frees a dead body's
/// copies (`unlink_dead_bodies`), so that the old block would keep rows
/// naming its copies that no word names any more -- rows that only the
/// next owner's writing would clear. Before the pass mints any id, such
/// a block is no live body's: the block of an id belongs to the one code
/// the id names.
#[cfg(ns_jit)]
fn vacate_released_dispatching_blocks(mutator: &mut Mutator<'_>) {
    let jit = &mut mutator.jit;
    let Some(table) = jit.optimized_copies.as_mut() else {
        return;
    };
    for body in jit.bodies.iter().filter(|body| body.is_entrant()) {
        let Some(dispatching) = body.dispatching else {
            continue;
        };
        let released = body
            .code
            .upgrade()
            .is_none_or(|code| !mutator.heap.has_code_id(&code));
        if released {
            table.write(dispatching.rows, &[]);
        }
    }
}

/// Without a JIT no body spends a budget.
#[cfg(not(ns_jit))]
pub(crate) fn point_budget_words_after_collection(
    _mutator: &mut Mutator<'_>,
    _carried: &IdentityMap<usize, i64>,
) {
}

/// Points the budget word of the body at `index` in `bodies` at the row
/// of the id its body has now -- the sink for an id past the table --
/// arming the row unless it is armed already: with what `carried` keeps
/// for the body across a collection, or else the state's budget; and a
/// method's lean body's dispatching rows' word at the block of the same
/// id (`JitState::point_dispatching_rows`), for the same reason. Answers
/// whether the body lives to have a row.
#[cfg(ns_jit)]
fn point_budget_word(
    mutator: &mut Mutator<'_>,
    index: u32,
    carried: Option<&IdentityMap<usize, i64>>,
) -> bool {
    let Some(code) = mutator
        .jit
        .kept_body(index)
        .and_then(|body| body.code.upgrade())
    else {
        return false;
    };
    let budget = mutator.heap.optimization_budget_of(&code);
    if !budget.armed && !budget.sink {
        let carried = carried
            .and_then(|carried| carried.get(&(Rc::as_ptr(&code) as usize)))
            .copied();
        // What a collection carries is what was left of the arming the
        // body keeps, a pending arming for a switch with it.
        match carried {
            Some(held) => budgets::carry_over(mutator, &code, held),
            None => budgets::start_afresh(mutator, &code),
        }
    }
    mutator.jit.write_budget_word(index, budget.address);
    mutator
        .jit
        .point_dispatching_rows(index, Some(budget.id.index()));
    true
}

/// The budget leaf's work (`leaves::budget`): a spend of the body the
/// address inside the code `code_address` lies in left the word at
/// `spent_from` below zero. A row that ran out -- the one the body's id
/// names now, and armed -- is parked, and answers whether the run-out
/// asks for an optimization, which the run loop requests after the exit
/// that follows (`stubs::ExitKind::BudgetSpent`), once its walk up the
/// stack has found the frame to request (`find_recompilee`): a walk no
/// leaf may make. Anything else spent from a word that names no budget
/// of this body's: the unpointed budget, written back negative, or a row
/// cleared since, and the word is pointed at the body's row, armed
/// afresh; the sink an id past the table spends from is parked again.
///
/// A method's body is optimized per key (`CustomizationKey`), its budget still
/// one per body: the run-out of a frame of a key that has a refused row, or of
/// a body refused, asks for nothing (`optimization_due`) -- read off the header
/// its call wrote for the spending frame, at `frame_address` -- so that a
/// run-out a request would not follow walks nothing either. The run-out of a
/// frame of a pair whose copy is installed asks for the switch into it, at a
/// backward jump (`spend`), the switch enabled -- a reified frame's where the
/// copy can take it (`docs/design/execution.md`, "On-stack replacement into
/// optimized code"). Any other such run-out -- at the body's entry, or with the
/// switch off -- asks for nothing, its budget armed at the plain wait, as
/// before a copy could be switched into.
///
/// The run-out of a row whose arming a frame withheld and that was made
/// again (`budgets::end_withholding`)
/// says nothing of how often the body ran. At a backward jump it leaves
/// for the exit, which switches the frame where a copy takes it -- also a
/// frame whose pair has no copy, since a caller's may hold its loop --
/// and at the body's entry, or for a frame nothing can take, it puts the
/// wait the arming replaced back, less what was spent. Only where that
/// wait ran out as well is it the run-out it would have been without the
/// arming. A frame a trap threw out of its copy (`held_out_of`), which may
/// not switch, takes no arming at a backward jump: the wait goes on, and the
/// arming is made again for the activation it was meant for.
///
/// Under the stress mode `OPTIMIZE_EARLY`, whose budgets are armed at 0 so that
/// each body's first spend requests that body's optimization
/// (`JitState::follow_optimize_early`), a run-out says nothing of how often
/// anything ran, so that no walk could find a better recompilee: the
/// leaf requests the spending frame's own, as the walk answering it
/// would, and the code goes on, its feedback filling as it would without
/// the stress mode, rather than leave its frame to an interpreter that
/// takes the safepoint -- and compiles the copy -- before the frame's
/// next sends have run once.
#[cfg(ns_jit)]
pub(crate) fn budget_spent(
    mutator: &mut Mutator<'_>,
    spent_from: u64,
    frame_address: u64,
    code_address: usize,
    spend: Spend,
) -> bool {
    let Some(index) = mutator.jit.installed_index_at(code_address) else {
        unreachable!("internal: a budget is spent by an installed body");
    };
    let Some(code) = mutator
        .jit
        .kept_body(index)
        .and_then(|body| body.code.upgrade())
    else {
        unreachable!("internal: a body running machine code lives");
    };
    if spent_from == mutator.jit.unpointed_budget_address() {
        use crate::heap::machine_words::{MachineWord, UNPOINTED_BUDGET};
        mutator.jit.machine_words.set(
            MachineWord::UnpointedBudget,
            UNPOINTED_BUDGET.cast_unsigned(),
        );
    }
    let budget = mutator.heap.optimization_budget_of(&code);
    if budget.sink {
        mutator.heap.park_optimization_budget_sink();
    }
    if budget.sink || spent_from != budget.address || !budget.armed {
        point_budget_word(mutator, index, None);
        return false;
    }
    let budgets::RunOut {
        armed_for,
        recorded,
        left,
    } = budgets::run_out(mutator, &code);
    // What an arming's run-out left of the body's own wait; an install's
    // stands for the plain one.
    let (kept_wait, kept_arming) = match armed_for {
        SwitchArming::None => (None, recorded),
        SwitchArming::MadeAgain { wait } => (Some(wait_after(wait, left)), recorded),
        SwitchArming::Install => {
            let plain = mutator.jit.optimization_budget;
            let arming = budgets::BudgetArming {
                armed: plain,
                plain,
            };
            (Some(plain.saturating_add(left)), arming)
        }
    };
    if let Some(wait) = kept_wait.filter(|wait| *wait >= 0) {
        // An arming another activation was meant to take: it says nothing
        // of the wait the frame a trap threw out is held to.
        if spend == Spend::BackJump && entry_frame_is_held(mutator, frame_address) {
            budgets::put_back(mutator, &code, kept_arming, wait);
            withhold_until_the_stretch_ends(mutator, &code);
            return false;
        }
    } else {
        code.jit.budget.count_run_out();
    }
    let customized = code.kind == crate::bytecode::CodeKind::Method
        && mutator
            .jit
            .kept_body(index)
            .is_some_and(|body| body.method.is_some());
    let frame = if customized {
        let Some(frame) = mutator
            .heap
            .machine_frame_receiver_and_current_class(frame_address, code.argument_count)
        else {
            unreachable!("internal: a budget is spent by a frame in the activation stack");
        };
        Some(frame)
    } else {
        None
    };
    let due = optimization_due(mutator, &code, frame);
    if let (SwitchArming::MadeAgain { .. }, Some(carried)) = (armed_for, kept_wait) {
        let may_switch = match due {
            Due::Not => false,
            Due::Optimize => true,
            Due::Switch => !reified_beyond_its_copy(mutator, index, frame_address, &code, frame),
        };
        if spend == Spend::BackJump && mutator.jit.switch_enabled && may_switch {
            mutator.jit.switch_exit = due == Due::Switch;
            mutator.jit.replaced_wait = Some(carried);
            return true;
        }
        if carried >= 0 {
            // For a refused pair `optimization_due` armed the row afresh,
            // as at a run-out of the wait itself.
            budgets::put_back(mutator, &code, recorded, carried);
            return false;
        }
    }
    // The run-out an install armed, by a frame of another key: the spend
    // counted against the plain wait, which an install armed before, so
    // that the frame asks for its copy only where that wait ran out too.
    if armed_for == SwitchArming::Install
        && due == Due::Optimize
        && let Some(carried) = kept_wait.filter(|wait| *wait >= 0)
    {
        budgets::put_back(mutator, &code, kept_arming, carried);
        return false;
    }
    match due {
        // The frame leaves for the interpreter, whose next backward jump
        // switches it into the copy (`at_back_edge`), under any stress
        // mode -- where it can switch at all.
        Due::Switch
            if spend == Spend::BackJump
                && mutator.jit.switch_enabled
                && !reified_beyond_its_copy(mutator, index, frame_address, &code, frame) =>
        {
            mutator.stress.reenter_loops.act();
            mutator.jit.switch_exit = true;
            true
        }
        Due::Switch => {
            rearm_without_switch(mutator, &code);
            false
        }
        // Under the stress mode `REENTER_LOOPS` the run-out leaves for the
        // exit, which switches the frame where a caller's copy inlined its body
        // and asks for the optimization otherwise.
        Due::Optimize
            if mutator.stress.optimize_early.is_on() && !mutator.stress.reenter_loops.is_on() =>
        {
            mutator.stress.optimize_early.act();
            let cause = RequestCause {
                spent_by: &code,
                walk_end: RecompileWalkEnd::NotWalked,
            };
            request_optimization(mutator, &code, frame, cause);
            false
        }
        Due::Optimize => {
            mutator.stress.optimize_early.act();
            true
        }
        Due::Not => false,
    }
}

/// What is left of `wait`, which an arming made again replaced, once the
/// run-out of that arming left `left` in the row, below zero. A parked
/// wait stays parked, whatever is spent.
#[cfg(ns_jit)]
fn wait_after(wait: i64, left: i64) -> i64 {
    if wait == crate::heap::OPTIMIZATION_BUDGET_PARKED {
        wait
    } else {
        wait.saturating_add(left)
    }
}

/// What the run-out of a body's budget by a frame asks for
/// (`optimization_due`).
#[cfg(ns_jit)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Due {
    /// Nothing: the pair is refused, its budget armed afresh for the
    /// others where any is left (`rearm_for_other_pairs`).
    Not,
    /// The pair's optimized copy.
    Optimize,
    /// The switch of the frame into the pair's copy, installed already,
    /// at the next backward jump the interpreter makes for it
    /// (`switch_into_optimized`).
    Switch,
}

/// What the run-out of `code`'s budget by a frame of the receiver and
/// current class `frame` names -- `None` for a body optimized as one
/// copy, a block's or an initializer's -- asks for: the copy for the
/// frame's key, unless the key has a refused row, whose budget is armed
/// afresh while another pair is not refused (`rearm_for_other_pairs`), or
/// a copy, whose frame runs baseline code only where it went on mid-body
/// or was entered where no entry asks for the key (a `super` or private
/// lexical send), and is switched into the copy at its next backward
/// jump; for a frame without a key -- its receiver or its class of an
/// application with no minted id -- and a body optimized as one copy, the
/// body's one uncustomized copy, unless the body is refused, whose budget
/// is left to `rearm_for_other_pairs`, or has that copy installed, into
/// which the frame is switched. Requests nothing.
#[cfg(ns_jit)]
fn optimization_due<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &Rc<CompiledCode>,
    frame: Option<(Value<'gc>, Option<ClassReference<'gc>>)>,
) -> Due {
    let key = frame.and_then(|(receiver, current_class)| {
        CustomizationKey::of_activation(&mutator.heap, receiver, current_class)
    });
    if let Some(key) = key {
        return match code.jit.copy_row(key) {
            Some(row) if row.refused => {
                rearm_for_other_pairs(mutator, code);
                Due::Not
            }
            Some(_) if mutator.jit.copy_of(code, key).is_some() => Due::Switch,
            _ => Due::Optimize,
        };
    }
    if code.jit.optimized_refused.get() {
        rearm_for_other_pairs(mutator, code);
        return Due::Not;
    }
    if mutator.jit.optimized(code).is_some() {
        Due::Switch
    } else {
        Due::Optimize
    }
}

/// Whether `activation` may not switch into `copy`, the copy of its body:
/// a trap threw it out of that very copy, whose speculation would most
/// likely fail for it again and retire the copy, and its body's budget has
/// not run out of its own wait since. A copy compiled in its place, with
/// the feedback the trap widened, holds nothing back.
#[cfg(ns_jit)]
fn held_out_of(heap: &Heap<'_>, activation: ActivationReference, copy: &InstalledBody) -> bool {
    heap.activation_trapped_in(activation)
        .is_some_and(|trapped_in| {
            let slot = &heap.activation_code(activation).jit.budget;
            trapped_in.installation == copy.installation && trapped_in.run_outs == slot.run_outs()
        })
}

/// `held_out_of` for `activation` and the copy it has, if it has one.
#[cfg(ns_jit)]
fn is_held(mutator: &Mutator<'_>, activation: ActivationReference) -> bool {
    // The mark first: hardly a frame has one, and the search for its copy
    // reads the key and the body's rows.
    mutator.heap.activation_trapped_in(activation).is_some()
        && copy_of_activation(&mutator.jit, &mutator.heap, activation)
            .is_some_and(|(_, copy)| held_out_of(&mutator.heap, activation, copy))
}

/// `is_held` for the frame whose register 0 is at `frame_address`, running
/// machine code: only the frame the run loop entered the stretch at can be
/// marked, since a frame a compiled call entered was never thrown out.
#[cfg(ns_jit)]
fn entry_frame_is_held(mutator: &Mutator<'_>, frame_address: u64) -> bool {
    let heap = &mutator.heap;
    // Optimized code may run on the entry's frame, below the one that asks.
    heap.innermost_frame().is_some_and(|entry| {
        heap.position_of_machine_address(frame_address) == Some(heap.walked_registers(entry))
            // Baseline code asks, which keeps the whole header in its frame.
            && is_held(mutator, heap.machine_activation_at(entry))
    })
}

/// The innermost activation where the interpreter has it: before machine code
/// is entered, once an exit has written the frames it left, and under baseline
/// code entered at it. The one place code of the JIT names an activation by its
/// place on top, and it refuses in a debug build one optimized code runs on
/// (`Heap::innermost_frame` for whoever may meet that one).
#[cfg(ns_jit)]
fn innermost_of_the_interpreter(mutator: &Mutator<'_>) -> ActivationReference {
    let Some(innermost) = mutator.heap.top_activation() else {
        unreachable!("internal: machine code runs above a frame of the interpreter's");
    };
    innermost
}

/// Withholds the arming of `code`'s budget the stretch's entry frame just
/// took, which may not switch, until the stretch of machine code ends,
/// whichever way: an exit settles what is owed after it
/// (`settle_after_exit`), and a return of the entry frame, which leaves by
/// no exit, applies its continuation (`returned_withholding`). Both tests
/// are made there anyway, so that no other return or exit pays for a frame
/// that is held, and none has to be known as held when it is entered: a
/// cut inside the stretch ends at the entry frame at the latest, and
/// whatever unwinds past it, moves the code or frees it comes after an
/// exit. A collection the stretch stands through leaves its frames, their
/// code and what is owed where they are, and the stretch ends later.
#[cfg(ns_jit)]
#[cold]
fn withhold_until_the_stretch_ends(mutator: &mut Mutator<'_>, code: &CompiledCode) {
    code.jit.budget.withhold();
    // This stretch withheld one before.
    if mutator.jit.withheld_by.is_some() {
        return;
    }
    let entry = innermost_of_the_interpreter(mutator);
    mutator.heap.withhold_arming_until_return(entry);
    mutator.jit.withheld_by = Some(Heap::physical_frame_of(entry));
}

/// Makes the arming of `code`'s budget again that a frame withheld which
/// returned from its machine code: the stretch ended, and no exit settles
/// what it owed (`withhold_until_the_stretch_ends`).
#[cfg(ns_jit)]
pub(crate) fn returned_withholding(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    debug_assert!(
        mutator.jit.withheld_by.is_some(),
        "internal: the stretch withheld the arming"
    );
    mutator.jit.withheld_by = None;
    budgets::end_withholding(mutator, code);
}

#[cfg(not(ns_jit))]
pub(crate) fn returned_withholding(_mutator: &mut Mutator<'_>, _code: &Rc<CompiledCode>) {
    unreachable!("internal: no frame withholds an arming without a JIT")
}

/// Marks the frames the trap's exit just taken threw out of the copy that
/// trapped, the innermost's: it, and every caller that ran the same copy,
/// whose next pass over the site would meet what this one met. A caller
/// that ran another copy is left unmarked, since nothing that copy
/// speculated on failed, and so is a scope the copy had inlined: the copy
/// is its caller's, whose mark keeps the scope's loop out of it too, and
/// the scope's own copy did not trap. Nor is a frame whose body has no
/// budget row, its code id past the table: no run-out would ever end its
/// mark. Called once the trap is counted: a copy it retired holds no frame
/// back.
///
/// What is left of an arming of a marked frame's body ends with the mark: a
/// frame enters its copy at the interpreter's backward jump and by a push
/// without spending the row, which stays at 0 behind it. The frame may not
/// switch on it, and could only take it again and again: withheld and made
/// again for another (`withhold_until_the_stretch_ends`), it would have a
/// frame whose callee exits at every turn call the budget leaf at each.
#[cfg(ns_jit)]
fn mark_trapped_frames(mutator: &mut Mutator<'_>) {
    let trapped_out = std::mem::take(&mut mutator.jit.trapped_out);
    let Some(installation) = trapped_out.last().map(|frame| frame.installation) else {
        unreachable!("internal: a trap leaves a frame of optimized code");
    };
    for frame in trapped_out {
        if frame.installation != installation {
            continue;
        }
        let activation = mutator.heap.machine_activation_at(frame.frame);
        let stands = copy_of_activation(&mutator.jit, &mutator.heap, activation)
            .is_some_and(|(_, copy)| copy.installation == installation);
        if !stands {
            continue;
        }
        let code = mutator.heap.activation_code(activation);
        if !mutator.heap.optimization_budget_of(&code).sink {
            let trapped_in = crate::heap::TrappedIn {
                installation,
                run_outs: code.jit.budget.run_outs(),
            };
            mutator
                .heap
                .set_activation_trapped_in(activation, trapped_in);
            budgets::end_switch_arming(mutator, &code);
        }
    }
}

/// Whether the frame at `frame_address`, of the receiver and current
/// class `frame` names, running the body at `index` in `bodies` of
/// `code`, is reified and its own copy can never take it: a reified frame
/// switches only into its own copy, so none takes it where the copy's code
/// does not test for a frame's object, where the frame keeps its registers
/// for a block the copy does not share them with, or where every poll of
/// the copy's own scope holds a block the compile eliminated
/// (`JitState::takes_reified_frames`). Such a frame is not sent to the
/// interpreter to be refused at every run-out, but waits the plain wait in
/// its baseline code. Only a twin's code runs a reified frame here, and only
/// the header words it writes are read (`Heap::machine_frame_reified`,
/// `Heap::machine_frame_retains_registers`).
#[cfg(ns_jit)]
fn reified_beyond_its_copy<'gc>(
    mutator: &Mutator<'gc>,
    index: u32,
    frame_address: u64,
    code: &Rc<CompiledCode>,
    frame: Option<(Value<'gc>, Option<ClassReference<'gc>>)>,
) -> bool {
    let reifies = mutator
        .jit
        .kept_body(index)
        .is_some_and(|body| body.reifies);
    if !reifies
        || !mutator
            .heap
            .machine_frame_reified(frame_address, code.argument_count)
    {
        return false;
    }
    let key = frame.and_then(|(receiver, current_class)| {
        CustomizationKey::of_activation(&mutator.heap, receiver, current_class)
    });
    let copy = match key {
        Some(key) => mutator.jit.copy_of(code, key),
        None => mutator.jit.optimized(code),
    };
    let marked = mutator
        .heap
        .machine_frame_retains_registers(frame_address, code.argument_count);
    copy.is_some_and(|copy| !JitState::takes_reified_frames(copy, marked))
}

/// Arms `code`'s budget for the next try of a frame of it to switch into
/// a copy (`switch_into_optimized`): the plain wait, never a stress mode's
/// 0, so that a frame a copy's facts refuse tries again a budget later -- but
/// 0 under the stress mode `REENTER_LOOPS`, so that every backward jump of its
/// baseline code tries.
#[cfg(ns_jit)]
fn rearm_for_switch(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let armed = if mutator.stress.reenter_loops.is_on() {
        0
    } else {
        mutator.jit.budget_set
    };
    budgets::arm_wait(mutator, code, armed, armed);
}

/// Arms `code`'s budget at the plain wait after a run-out of a frame of a
/// pair whose copy is installed that cannot switch into it -- at the
/// body's entry, or with the switch off -- as before a copy could
/// be switched into: the next run-out is another frame's, perhaps of
/// another key, which has its own copy to ask for, so that under the
/// stress mode `OPTIMIZE_EARLY` it is at once.
#[cfg(ns_jit)]
fn rearm_without_switch(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    rearm_optimization_budget(mutator, code, 0);
}

/// Whether a frame of `innermost`'s, or a caller's within
/// `SWITCH_SEARCH_LENGTH` and above the run's base, has an optimized copy with
/// a poll at the loop head `target` of `innermost`'s body that stands for the
/// frames between them and takes frames at all -- holding no eliminated block
/// -- none of the frames between reified, which optimized code keeps no reified
/// word for, and the copy's own reified only where the copy's code tests for
/// its object: what a run-out at that head asks for before an optimization, the
/// switch at the interpreter's next backward jump (`switch_into_optimized`),
/// which checks the poll's facts. A poll whose facts the frames between fail
/// for good (`refusal_lasts`) -- another receiver class, another scope chain --
/// stands for none of them, so that a frame no copy can ever take is never sent
/// there, but asks for the walk as a frame below no copy does. So does a
/// caller's copy whose loop took a value for another kind than the frame
/// brings: it stands for nothing, and the frame's body gets a copy of its own.
#[cfg(ns_jit)]
fn switch_candidate(mutator: &Mutator<'_>, innermost: ActivationReference, target: u32) -> bool {
    if !mutator.jit.switch_enabled {
        return false;
    }
    let heap = &mutator.heap;
    let code_id = heap.activation_code_id(innermost);
    let mut chain = vec![innermost];
    loop {
        let activation = *chain.last().expect("internal: the chain holds the frame");
        if !heap.lies_above(activation, mutator.jit.run_floor) {
            return false;
        }
        let reified = heap.activation_reified(activation).is_some();
        let stands = copy_of_activation(&mutator.jit, heap, activation).is_some_and(|(_, copy)| {
            !held_out_of(heap, activation, copy) && may_take(mutator, copy, code_id, target, &chain)
        });
        if stands {
            return true;
        }
        // A reified frame is refused by every longer chain, which holds it
        // among the inlined scopes.
        if reified || chain.len() > SWITCH_SEARCH_LENGTH {
            return false;
        }
        match held::below_unless_held(mutator, activation) {
            Some(sender) => chain.push(sender.standing_activation()),
            None => return false,
        }
    }
}

/// Whether `body`, a copy, has a poll at the loop head `target` of the body
/// `code_id` names, standing for `chain` -- the frame at the backward jump
/// first, the copy's frame last -- whose facts the frames hold, or fail only
/// for a reason that can change while they live (`refusal_lasts`).
#[cfg(ns_jit)]
fn may_take(
    mutator: &Mutator<'_>,
    body: &InstalledBody,
    code_id: CodeId,
    target: u32,
    chain: &[ActivationReference],
) -> bool {
    body.polls.iter().any(|poll| {
        poll.facts.scopes.len() == chain.len()
            && poll
                .facts
                .scopes
                .first()
                .is_some_and(|scope| scope.runs(code_id) && scope.program_counter == target)
            && switch_refusal(mutator, body, poll, chain)
                .is_none_or(|reason| !refusal_lasts(reason))
    })
}

/// Whether the switch's refusal `reason` stands until a copy that differs is
/// compiled: everything but the room, which the stack gives back. What a frame
/// brings in a register can change at the next turn, but nothing says that it
/// will, and a loop that has turned to another kind keeps it as a rule: such a
/// refusal is recorded and answered by a compile (`own_copy_refuses`).
#[cfg(ns_jit)]
fn refusal_lasts(reason: OptimizedSwitchRefusal) -> bool {
    match reason {
        OptimizedSwitchRefusal::NoPoll
        | OptimizedSwitchRefusal::EliminatedBlock
        | OptimizedSwitchRefusal::FrameReified
        | OptimizedSwitchRefusal::RegistersRetained
        | OptimizedSwitchRefusal::ScopeChain
        | OptimizedSwitchRefusal::ReceiverClass
        | OptimizedSwitchRefusal::FeedbackBase
        | OptimizedSwitchRefusal::ValueKind
        | OptimizedSwitchRefusal::Constant
        | OptimizedSwitchRefusal::SharedValue => true,
        OptimizedSwitchRefusal::NoRoom => false,
    }
}

/// The polls of `copy` at the head `head` of a loop of its own body, for its
/// own frame alone.
#[cfg(ns_jit)]
fn own_polls_at(
    copy: &InstalledBody,
    head: u32,
) -> impl Iterator<Item = &optimizing::emit::PollEntry> {
    copy.polls.iter().filter(move |poll| {
        let scopes = &poll.facts.scopes;
        scopes.len() == 1 && scopes[0].program_counter == head
    })
}

/// Whether `poll`, one of `copy`'s own scope alone, stands on a way for the
/// copy's own frame where it shares its registers as `sharing` says.
#[cfg(ns_jit)]
fn takes_own(
    copy: &InstalledBody,
    poll: &optimizing::emit::PollEntry,
    sharing: SharingState,
) -> bool {
    poll.facts.scopes[0].takes(sharing)
        && (sharing != SharingState::Open || copy.takes_reified(true))
}

/// How `activation` shares its registers: with a block that names them and may
/// read and write them through its frame object, or with none.
#[cfg(ns_jit)]
fn sharing_of(mutator: &Mutator<'_>, activation: ActivationReference) -> SharingState {
    if held::keeps_registers(mutator, activation) {
        SharingState::Open
    } else {
        SharingState::Free
    }
}

/// Why `activation`'s own copy refuses it at the backward jump to `target`,
/// where a copy compiled with that in mind would not: the copy lays out no way
/// around the loop, or none of a frame that shares its registers as this one
/// does, or took a register for a kind, a constant or another register's value
/// the frame does not hold there. With it the key and the
/// installation of the copy. `None` for a frame the copy takes, one it refuses
/// for what no compile changes -- an eliminated block, which no frame that runs
/// without the copy has, or one that stands where another block may write, the
/// room --, one without a copy and one held out of it.
#[cfg(ns_jit)]
fn own_copy_refuses(
    mutator: &Mutator<'_>,
    activation: ActivationReference,
    target: u32,
) -> Option<(Option<CustomizationKey>, u64, RefusedAt)> {
    let (_, copy) = copy_of_activation(&mutator.jit, &mutator.heap, activation)?;
    if held_out_of(&mutator.heap, activation, copy) {
        return None;
    }
    let chain = [activation];
    let sharing = sharing_of(mutator, activation);
    // Every poll of a head on one way has the same facts.
    let mut polls = own_polls_at(copy, target).peekable();
    let laid_out = polls.peek().is_some();
    let refused = match polls.find(|poll| takes_own(copy, poll, sharing)) {
        None if !laid_out || sharing == SharingState::Free => RefusedAt::NoPoll(sharing),
        // An eliminated block stands in the way of every such copy.
        None if sharing == SharingState::Open && !copy.takes_kept_blocks => return None,
        None => RefusedAt::NoSharingWay(sharing),
        Some(poll) => match switch_refusal(mutator, copy, poll, &chain)? {
            OptimizedSwitchRefusal::ValueKind
            | OptimizedSwitchRefusal::Constant
            | OptimizedSwitchRefusal::SharedValue => {
                let mut failed: Vec<(u16, Arrived)> = failed_words(mutator, &poll.facts, &chain)
                    .map(|failed| (failed.register.register, failed.arrived))
                    .collect();
                // The facts come by value; a record is joined by register.
                failed.sort_unstable_by_key(|(register, _)| *register);
                RefusedAt::Values(failed)
            }
            _ => return None,
        },
    };
    Some((copy.key, copy.installation, refused))
}

/// Records that the own copy of `innermost` refused it at the backward jump to
/// `target` for something a compile can change (`own_copy_refuses`), and, where
/// no refusal did since the copy was compiled, arms the body's budget at the
/// wait of the compile that replaces it: four times the last wait, twice at
/// most (`arrivals::MOST_REPLACEMENTS`). No version is raised: the copy did
/// nothing wrong, and serves every other frame until then.
#[cfg(ns_jit)]
fn note_refused_switch(mutator: &mut Mutator<'_>, innermost: ActivationReference, target: u32) {
    let Some((key, _, refused)) = own_copy_refuses(mutator, innermost, target) else {
        return;
    };
    let code = mutator.heap.activation_code(innermost);
    let waits = (code.jit.arrivals.borrow_mut()).note(key, target, &refused);
    if let Some(waits) = waits {
        let version = code.jit.optimized_version(key).saturating_add(waits);
        rearm_optimization_budget(mutator, &code, version);
    }
}

/// What the run-out of the budget of `innermost`'s body at the backward jump to
/// `target` asks for where no copy takes the frame and its own refuses it
/// (`own_copy_refuses`), answering whether it asked: first the try at the
/// interpreter's next backward jump, whose refusal is recorded
/// (`note_refused_switch`), and once the wait that armed is spent, the compile
/// of a copy in the place of the one that refused. A head that has had every
/// compile it gets asks for nothing.
#[cfg(ns_jit)]
fn request_replacement(
    mutator: &mut Mutator<'_>,
    innermost: ActivationReference,
    target: u32,
) -> bool {
    if !mutator.jit.switch_enabled {
        return false;
    }
    let Some((key, installation, refused)) = own_copy_refuses(mutator, innermost, target) else {
        return false;
    };
    let code = mutator.heap.activation_code(innermost);
    let asks = code.jit.arrivals.borrow().asks(key, target);
    match asks {
        Asks::Nothing => false,
        Asks::Refusal => {
            rearm_for_switch(mutator, &code);
            true
        }
        Asks::Replacement => {
            (code.jit.arrivals.borrow_mut()).note(key, target, &refused);
            let current_class = mutator
                .heap
                .activation_receiver_and_current_class(innermost)
                .1;
            let entered = key
                .and(current_class)
                .and_then(|class| mutator.heap.class_application(class))
                .map_or_else(Weak::new, |application| Rc::downgrade(&application));
            let cause = RequestCause {
                spent_by: &code,
                walk_end: RecompileWalkEnd::RefusedSwitch,
            };
            let replacement = OptimizationRequest {
                code: Rc::downgrade(&code),
                key,
                entered,
                replaces: Some(installation),
            };
            request(mutator, replacement, cause);
            true
        }
    }
}

/// After a run-out by a frame of a pair refused for good -- a key's row,
/// or the body's one uncustomized copy -- whose budget `budget_spent`
/// parked: the budget is one per body, so that parked it would starve
/// every other pair of the body for good -- a key waiting for the
/// recompile of a copy made not entrant, and a key that has no copy yet.
/// Armed afresh at the plain wait while the body has a pair not refused,
/// since the run-out says that what any waiting pair waited for was
/// spent; left parked only once the body's one uncustomized copy is
/// refused as well as every key's row, so that a body refused throughout
/// calls no leaf once per budget for the rest of the run. A method body
/// whose uncustomized copy was never refused -- a frame without a key
/// never asked for it -- counts as a pair not refused, and so keeps its
/// budget armed, however many of its keys are.
#[cfg(ns_jit)]
fn rearm_for_other_pairs(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let any_left = !code.jit.optimized_refused.get()
        || code.jit.copies.borrow().iter().any(|copy| !copy.refused);
    if any_left {
        rearm_optimization_budget(mutator, code, 0);
    }
}

/// Records `request` unless one for its body and key is pending, and
/// requests the safepoint that takes it up; traced as requested when it
/// is recorded, with what led to it (`cause`).
#[cfg(ns_jit)]
fn request(mutator: &mut Mutator<'_>, request: OptimizationRequest, cause: RequestCause<'_>) {
    let requests = &mut mutator.jit.optimization_requests;
    requests.retain(|pending| pending.code.strong_count() > 0);
    let pending = requests.iter().any(|pending| {
        std::ptr::eq(pending.code.as_ptr(), request.code.as_ptr()) && pending.key == request.key
    });
    if pending {
        return;
    }
    if mutator.jit.tracer.traces(TraceCategory::Optimize)
        && let Some(code) = request.code.upgrade()
    {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Optimize,
            &code,
            PendingKind::OptimizationRequested {
                spent_by: Rc::clone(cause.spent_by),
                walk_end: cause.walk_end,
                key: request.key,
            },
        ));
    }
    let requests = &mut mutator.jit.optimization_requests;
    requests.push(request);
    mutator.jit.statistics.optimization_requests += 1;
    mutator.heap.request_safepoint();
}

/// What led to an optimization request, for the trace: the body whose
/// budget ran out, and why the walk up the stack from its frame stopped
/// at the recompilee (`find_recompilee`), `NotWalked` for a request no
/// walk decided -- `OPTIMIZE_EARLY`'s, a test's.
#[cfg(ns_jit)]
#[derive(Clone, Copy)]
struct RequestCause<'code> {
    spent_by: &'code Rc<CompiledCode>,
    walk_end: RecompileWalkEnd,
}

/// Whether `code` asks for its own activation (`MachineCall::OwnActivation`).
#[cfg(ns_jit)]
fn makes_its_activation(code: &CompiledCode) -> bool {
    (0..code.instruction_count()).any(|index| {
        matches!(
            code.instruction(index),
            crate::bytecode::Instruction::SendMirror { primitive, .. }
                if crate::builtins::primitive::mirror_entry(primitive).machine_call
                    == crate::builtins::primitive::MachineCall::OwnActivation
        )
    })
}

/// How many frames up the stack the walk for the recompilee goes at most
/// (`find_recompilee`): Strongtalk's `MaxRecompilationSearchLength`
/// (`recompiler/recompiler.cpp:56-121`). The frames a block's or a block
/// argument's home lies below the frame that goes to it are counted, and no
/// home is looked for past them, so that the bound is one of the stack, not
/// of the steps, and a run-out costs the same however deep the program stands.
pub(crate) const RECOMPILEE_SEARCH_LENGTH: usize = 10;

/// The frame whose optimization the run-out of `triggering`'s budget
/// requests (`docs/design/execution.md`, "Inlining", "The recompilee walk"):
/// Strongtalk's `findTopInlinableFrame`
/// (`recompiler/recompiler.cpp:56-121`). From the triggering frame the
/// walk goes up -- to a block's home, to the home of a method's block
/// arguments, to a method's sender (`step_up`) -- while the
/// frame it would go to could be optimized (`recompilable`) and its
/// inlining plan would inline the body of the frame it comes from
/// (`inlines`), up to `RECOMPILEE_SEARCH_LENGTH` frames: a compile of that
/// frame takes in the hot body, and the loop around it, which a compile
/// of the hot body alone would leave to a send. Answers `triggering`
/// itself when it goes nowhere, and with the frame why the walk stopped
/// there, which only the trace reads.
///
/// Run by the run loop after the exit a run-out takes, which writes the
/// frame that left alone: the walk reads those below where they stand, each
/// as it comes to it, in baseline and in optimized code alike
/// (`held::make_sender_readable`). A scope a standing frame inlined ends it,
/// whether its copy is installed still or was given up: as a rule the next
/// version of that copy inlines the scope again. One an exit rebuilt ends it
/// only while the copy is installed (`inlined_into_a_copy_below`).
#[cfg(ns_jit)]
pub(crate) fn find_recompilee<'gc>(
    mutator: &mut Mutator<'gc>,
    triggering: ActivationReference,
) -> (ScopeCursor<'gc>, RecompileWalkEnd) {
    let mut current = ScopeCursor::standing(triggering);
    let mut distance = 0;
    loop {
        let (next, step, frames) = match step_up(mutator, current) {
            Ok(above) => above,
            Err(walk_end) => return (current, walk_end),
        };
        distance += frames;
        if distance > RECOMPILEE_SEARCH_LENGTH {
            return (current, RecompileWalkEnd::SearchLength);
        }
        // A frame whose body a copy below it inlined -- a scope an exit
        // rebuilt, now or earlier, or a frame its caller's baseline code
        // pushed while that caller has its copy -- would have a copy of its
        // own that the copy below never enters: the walk stops, as Strongtalk
        // stops at a compiled frame. So it does at a scope of a standing
        // frame, whose copy may have been given up since: as a rule the next
        // version inlines the scope again.
        let inlined = next.compiled().is_some_and(|name| !name.is_own());
        if inlined || inlined_into_a_copy_below(mutator, next) {
            return (current, RecompileWalkEnd::InlinedIntoACopyBelow);
        }
        let Some(candidate) = recompilable(mutator, next, step) else {
            return (current, RecompileWalkEnd::NotRecompilable);
        };
        // A sender inlines the body at its send; a home anywhere in its
        // plan, at a send of a body it inlines.
        let send = match step {
            Step::Sender => Some(next.program_counter(&mutator.heap)),
            Step::Home => None,
        };
        if !inlines(mutator, &candidate, current, send) {
            return (current, RecompileWalkEnd::NotInlined);
        }
        current = next;
    }
}

/// The scope below `scope` on the stack, read where it stands.
#[cfg(ns_jit)]
fn read_below<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Option<ScopeCursor<'gc>> {
    held::make_sender_readable(mutator, scope);
    scope.below(&mutator.heap)
}

/// Whether `scope`'s body is inlined into the copy of a frame below
/// it: a frame down its senders, within `RECOMPILEE_SEARCH_LENGTH`, whose
/// pair has its copy installed (`JitState::optimized_for`) and whose
/// copy's inlined bodies (`CopyDependencies::code_ids`) hold
/// `scope`'s and every body between. A copy that does not hold them
/// -- a body between that is hot elsewhere and has a copy of its own,
/// which did not inline the bodies above, while a copy further down
/// inlined it with them -- is passed, not taken for the answer. Conservative where the copy
/// inlines the body at another site than the one that sent it: the walk
/// then requests the frame above, as it would without the copy.
#[cfg(ns_jit)]
fn inlined_into_a_copy_below<'gc>(mutator: &mut Mutator<'gc>, scope: ScopeCursor<'gc>) -> bool {
    let mut bodies = vec![scope.code_id(&mutator.heap)];
    let mut current = scope;
    for _ in 0..RECOMPILEE_SEARCH_LENGTH {
        let Some(sender) = read_below(mutator, current) else {
            return false;
        };
        let heap = &mutator.heap;
        let code = sender.code(heap);
        let key = (code.jit.has_installed_copy())
            .then(|| CustomizationKey::of_scope(heap, sender))
            .flatten();
        if let Some(copy) = mutator.jit.optimized_for(&code, key)
            && bodies
                .iter()
                .all(|body| copy.dependencies.code_ids.contains(body))
        {
            return true;
        }
        bodies.push(sender.code_id(heap));
        current = sender;
    }
    false
}

/// How the walk went up from a frame (`step_up`).
#[cfg(ns_jit)]
#[derive(Clone, Copy)]
enum Step {
    Sender,
    Home,
}

/// Where the walk goes up from `scope`, and how many frames that is,
/// Strongtalk's `senderOrParentOf` (`recompiler/recompiler.cpp:217-257`): a
/// block's home, the method that made it, whose compile is the one that can
/// inline it, when it runs below the block; a method's lowest-lying home
/// of a block among its arguments, which can inline the method with the
/// block, when one runs below it; and the sender otherwise. Where there is
/// none of them, why the walk ends: `BottomOfStack`, or `NoFramesBetween` for
/// a home past `RECOMPILEE_SEARCH_LENGTH`.
///
/// Whether a home runs below is read off its object, and the home itself is
/// looked for among the scopes the walk may go to, as Strongtalk's
/// `parentOfBlock` does, so that no more than `RECOMPILEE_SEARCH_LENGTH`
/// frames are read for one far down the stack.
#[cfg(ns_jit)]
fn step_up<'gc>(
    mutator: &mut Mutator<'gc>,
    scope: ScopeCursor<'gc>,
) -> Result<(ScopeCursor<'gc>, Step, usize), RecompileWalkEnd> {
    let mut homes = homes_below(&mutator.heap, scope);
    if homes.is_empty() {
        let sender = read_below(mutator, scope).ok_or(RecompileWalkEnd::BottomOfStack)?;
        return Ok((sender, Step::Sender, 1));
    }
    let mut current = scope;
    for frames in 1..=RECOMPILEE_SEARCH_LENGTH {
        let Some(below) = read_below(mutator, current) else {
            break;
        };
        let heap = &mutator.heap;
        // Of a frame that is read, as whoever asks which scope an object is
        // of has to have it.
        homes.retain(|home| {
            heap.physical_frame_of_frame(*home) != below.name().map(RunningScope::frame)
                || !below.is_scope_of(heap, *home)
        });
        if homes.is_empty() {
            return Ok((below, Step::Home, frames));
        }
        current = below;
    }
    Err(RecompileWalkEnd::NoFramesBetween)
}

/// The homes `step_up` may go to from `scope`, the own body of its frame: a
/// block's, or those of the blocks among a method's arguments, as far as they
/// run below it.
#[cfg(ns_jit)]
fn homes_below<'gc>(heap: &Heap<'gc>, scope: ScopeCursor<'gc>) -> Vec<FrameReference<'gc>> {
    let Some(frame) = scope.name().map(RunningScope::frame) else {
        unreachable!("internal: the walk goes over what stands on the stack");
    };
    let runs_below = |home: &FrameReference<'gc>| {
        (heap.physical_frame_of_frame(*home)).is_some_and(|home| frame.is_above(home))
    };
    if scope.runs_a_block(heap) {
        let home = (scope.closure(heap)).and_then(|closure| heap.closure_home(closure));
        return home.into_iter().filter(runs_below).collect();
    }
    // An argument the method needs no more may have been dropped, and its
    // block then runs no more below the method.
    (0..scope.code(heap).argument_count)
        .filter_map(|index| scope.held_object(heap, index))
        .filter(|object| heap.is_closure(*object))
        .filter_map(|closure| heap.closure_home(closure))
        .filter(runs_below)
        .collect()
}

/// A frame the walk may request (`recompilable`): its body, the feedback
/// base and key its compile would read, and its key's own-slot base.
#[cfg(ns_jit)]
struct Recompilable {
    code: Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    key: Option<CustomizationKey>,
    customization: Option<optimizing::snapshot::Customization>,
}

/// What a compile of `scope`'s body would be made of, if a request
/// for it would compile one: a frame whose body has no breakpoint in it,
/// past which a copy would run, so that `optimize` would put the request
/// off -- the frame the walk came from is asked for instead --, which has
/// baseline code here, beside which optimized code is installed, is no
/// top-level activation,
/// which machine code never runs, whose pair -- its key's row, or the
/// body's one uncustomized copy, as the request would name it -- is
/// neither refused nor has its copy, and which is entered often enough
/// for its copy to be entered at all: until on-stack replacement into
/// optimized code (stage 6) the running activation never enters the
/// copy, only the calls to come do. A sender whose body has spent less
/// than `plan::LEAST_BUDGET_SHARE` of its budget sent too rarely to be
/// worth a compile of its own. A home reached from its block (`step`),
/// which hands its block to a loop and spends a few instructions a call,
/// is held to its calls instead (`called_repeatedly`): at least
/// `LEAST_HOME_CALLS` of them, which only a body without a loop of its
/// own can show, its back edges spending the same budget. Both are
/// HotSpot's call predicate,
/// which compiles an enclosing method at an inlinee's back-branch event
/// only on its invocation count
/// (`compiler/compilationPolicy.cpp`, `method_back_branch_event`), and
/// Strongtalk's `MinSendsBeforeRecompile`: the walk answers the block
/// below, whose loop's caller calls it at once, where a copy of the home
/// would wait for the home's next call -- Bounce's `bench`, called once a
/// run, waited a budget (`docs/design/execution.md`, "What inlining
/// moved"). A home called often goes on being requested, its block
/// inlined into it.
///
/// A copy installed stops the walk because it is young -- installed
/// within the last `OPTIMIZATION_BUDGET` of its spend, Strongtalk's
/// `nmethod::isYoung` (`code/nmethod.cpp:970-979`) -- and no copy is old
/// yet: optimized code spends no budget (`BodyAssembler::spend_budget`),
/// so that no row records a copy's spend since its install, and a request
/// for a pair with a copy would be dropped (`optimize`).
#[cfg(ns_jit)]
fn recompilable<'gc>(
    mutator: &Mutator<'gc>,
    scope: ScopeCursor<'gc>,
    step: Step,
) -> Option<Recompilable> {
    let heap = &mutator.heap;
    if matches!(scope.kind(heap), crate::types::ActivationKind::TopLevel) {
        return None;
    }
    let code = scope.code(heap);
    if code.has_patches() {
        return None;
    }
    let body = mutator.jit.installed(&code)?;
    let customized = code.kind == crate::bytecode::CodeKind::Method && body.method.is_some();
    let feedback_base = body.feedback_base;
    let (key, current_class) = if customized {
        let key = CustomizationKey::of_scope(heap, scope);
        (key, scope.current_class(heap))
    } else {
        (None, None)
    };
    let settled = match key {
        Some(key) => {
            code.jit.copy_row(key).is_some_and(|row| row.refused)
                || mutator.jit.copy_of(&code, key).is_some()
        }
        None => code.jit.optimized_refused.get() || mutator.jit.optimized(&code).is_some(),
    };
    if settled {
        return None;
    }
    let share = budget_share_of(heap, &code)?;
    match step {
        Step::Sender if share < optimizing::plan::LEAST_BUDGET_SHARE => return None,
        Step::Home if !called_repeatedly(heap, &code) => return None,
        _ => {}
    }
    // As `optimize` customizes the copy for the key the request names.
    let customization = key.and_then(|key| {
        let application = current_class.and_then(|class| heap.class_application(class))?;
        optimizing::snapshot::Customization::entered_at(heap, key, &application)
    });
    Some(Recompilable {
        code,
        feedback_base,
        key,
        customization,
    })
}

/// The least calls a home must have taken, since its budget was armed,
/// for the walk to go up to it from its block (`recompilable`): HotSpot's
/// invocation minimum (`Tier3MinInvocationThreshold`,
/// `compiler/compiler_globals.hpp`; `compilationPolicy.cpp`'s
/// `call_predicate_helper`), below which a method whose back edges are
/// hot is not compiled with a normal entry. Measured, as the plan's
/// limits are: HotSpot's 100 kept DeltaBlueTon80's homes called 3 to 53
/// times from their copies and ran it 5% slower than with no minimum; 4
/// keeps all but the one called 3 times, as fast as none, and still
/// refuses Bounce's `bench`, called once or twice
/// (`docs/design/execution.md`, "What inlining moved").
#[cfg(ns_jit)]
pub(crate) const LEAST_HOME_CALLS: i64 = 4;

/// Whether the home running `code` is called often enough for a copy of
/// it to be entered: its calls since its budget was armed at least
/// `LEAST_HOME_CALLS`, whatever budget is armed, since a home called once
/// never enters its copy however small its budget. Only a body without a
/// backward jump can say so: its budget is spent by its entries alone,
/// each its instruction count, while a loop's back edges spend the same
/// row, and a loop run once -- one the frame has left, or stands in --
/// would read as calls. A body with a loop of its own runs out its own
/// budget on its calls and back edges, and is optimized at its own
/// run-out, inlining the block if its plan does; the rule holds under
/// every budget. A budget of nothing, `OPTIMIZE_EARLY`'s, says nothing of
/// calls: a home without a loop is taken as called often there, as before the
/// rule, and one with a loop is refused, its own next spend running out its
/// budget.
#[cfg(ns_jit)]
fn called_repeatedly(heap: &Heap<'_>, code: &Rc<CompiledCode>) -> bool {
    let instructions = code.instructions();
    let loops = instructions.iter().enumerate().any(|(index, instruction)| {
        crate::bytecode::jump_target(instruction).is_some_and(|target| target as usize <= index)
    });
    if loops {
        return false;
    }
    let arming = code.jit.budget.arming();
    if arming.plain <= 0 {
        return true;
    }
    let Some(remaining) = budget_left(heap, code) else {
        return false;
    };
    if remaining == i64::MAX {
        return true;
    }
    let spent = arming.armed.saturating_sub(remaining).max(0);
    let per_entry = i64::try_from(code.instruction_count())
        .unwrap_or(i64::MAX)
        .max(1);
    spent / per_entry >= LEAST_HOME_CALLS
}

/// The share of the plain budget `code`'s armed budget row says the
/// body spent since its last arming (`plan::budget_share`), `None` for a
/// row not armed: what the walk's stop and the plan's frequency read
/// alike.
#[cfg(ns_jit)]
pub(crate) fn budget_share_of(heap: &Heap<'_>, code: &Rc<CompiledCode>) -> Option<f64> {
    let remaining = budget_left(heap, code)?;
    let arming = code.jit.budget.arming();
    Some(optimizing::plan::budget_share(
        remaining,
        arming.armed,
        arming.plain,
    ))
}

/// Re-arms every armed budget row with `budget` (`budgets::rearm_all`):
/// what the test hooks that set the budget or a stress mode do.
#[cfg(ns_jit)]
pub(crate) fn rearm_all_budgets(mutator: &mut Mutator<'_>, budget: i64) {
    budgets::rearm_all(mutator, budget);
}

/// Without a JIT no body has a budget.
#[cfg(not(ns_jit))]
pub(crate) fn rearm_all_budgets(_mutator: &mut Mutator<'_>, _budget: i64) {}

/// Whether the inlining plan a compile of `candidate` would make inlines
/// the body `callee` runs -- at the send at `send` of its root, when the
/// candidate is the callee's sender, or anywhere when it is the home of
/// the callee's block: the plan itself (`plan::plan_of_a_compile`), on the
/// tree the compile would take (`SnapshotTree::take`), so that the walk's
/// answer is the compile's as of now.
#[cfg(ns_jit)]
fn inlines<'gc>(
    mutator: &mut Mutator<'gc>,
    candidate: &Recompilable,
    callee: ScopeCursor<'gc>,
    send: Option<u32>,
) -> bool {
    let callee = callee.code_id(&mutator.heap);
    let tree = optimizing::tree::SnapshotTree::take(
        &candidate.code,
        &mut mutator.heap,
        &mutator.caches,
        candidate.feedback_base,
        candidate.customization,
        &optimizing::plan::Limits::of_a_compile(),
    );
    // A body no compile takes inlines nothing.
    let Some(tree) = tree else {
        return false;
    };
    let plan = optimizing::plan::plan_of_a_compile(
        &tree,
        optimizing::Speculation::at_version(candidate.code.jit.optimized_version(candidate.key)),
    );
    let Ok(plan) = plan else {
        return false;
    };
    let parent = send.map(|send| (optimizing::plan::ScopeId::ROOT, send));
    plan.scopes
        .iter()
        .any(|scope| scope.code_id == callee && (parent.is_none() || scope.parent == parent))
}

/// Requests the optimization of `recompilee`'s body, the frame the walk
/// from `triggering`, whose budget ran out, answered (`find_recompilee`),
/// for the key its receiver and its class give (`frame_of`), as
/// `budget_spent` decided it for the triggering frame (`optimization_due`):
/// the copy for its key, or the body's one uncustomized copy. The triggering
/// frame's own request when
/// the walk went nowhere, its budget parked by the run-out; otherwise the
/// recompilee's budget is parked for its request as a run-out parks it,
/// and the triggering body's left parked until the safepoint has
/// compiled the request, where it is armed afresh at the wait its key's
/// copy earned (`JitState::parked_for_recompilees`), since its run-out
/// requested nothing of its own. `walk_end` is why the walk stopped at
/// the recompilee, which only the trace reads.
#[cfg(ns_jit)]
fn request_recompilee<'gc>(
    mutator: &mut Mutator<'gc>,
    triggering: ActivationReference,
    recompilee: ScopeCursor<'gc>,
    walk_end: RecompileWalkEnd,
) {
    let spent_by = mutator.heap.activation_code(triggering);
    let triggering = ScopeCursor::standing(triggering);
    if !recompilee.is_at(triggering) {
        mutator.jit.statistics.recompilees_above += 1;
        let key = frame_of(mutator, &spent_by, triggering).and_then(|(receiver, current_class)| {
            CustomizationKey::of_activation(&mutator.heap, receiver, current_class)
        });
        let version = spent_by.jit.optimized_version(key);
        mutator
            .jit
            .parked_for_recompilees
            .push((Rc::downgrade(&spent_by), version));
        let code = recompilee.code(&mutator.heap);
        budgets::park(mutator, &code);
        let frame = frame_of(mutator, &code, recompilee);
        // Due, as `recompilable` found it, unless its decision settled the
        // pair after all. A pair with its copy installed asks for no
        // compile: its budget waits the plain wait for another pair's.
        let due = optimization_due(mutator, &code, frame);
        if due == Due::Switch {
            rearm_optimization_budget(mutator, &code, 0);
        }
        if due == Due::Optimize {
            let cause = RequestCause {
                spent_by: &spent_by,
                walk_end,
            };
            request_optimization(mutator, &code, frame, cause);
        } else if mutator.jit.tracer.traces(TraceCategory::Optimize) {
            let key = frame.and_then(|(receiver, current_class)| {
                CustomizationKey::of_activation(&mutator.heap, receiver, current_class)
            });
            mutator.jit.tracer.record(Pending::about(
                TraceCategory::Optimize,
                &code,
                PendingKind::OptimizationNotDue {
                    spent_by: Rc::clone(&spent_by),
                    walk_end,
                    key,
                },
            ));
        }
        return;
    }
    let frame = frame_of(mutator, &spent_by, triggering);
    let cause = RequestCause {
        spent_by: &spent_by,
        walk_end,
    };
    request_optimization(mutator, &spent_by, frame, cause);
}

/// The receiver and current class of `scope`, which runs `code`,
/// when its body is optimized a copy per key -- a method's whose baseline
/// code is installed here as one, as `budget_spent` asks it -- and `None`
/// otherwise.
#[cfg(ns_jit)]
fn frame_of<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &CompiledCode,
    scope: ScopeCursor<'gc>,
) -> Option<(Value<'gc>, Option<ClassReference<'gc>>)> {
    let customized = code.kind == crate::bytecode::CodeKind::Method
        && mutator
            .jit
            .installed(code)
            .is_some_and(|body| body.method.is_some());
    customized.then(|| {
        let receiver = held::receiver(mutator, scope);
        (receiver, scope.current_class(&mutator.heap))
    })
}

/// The request `optimization_due` found due for `code`, run by a frame
/// of the receiver and current class `frame` names: the copy for the
/// frame's key (`request_copy`), or the body's one uncustomized copy;
/// `cause` what led to it, for the trace (`request`).
#[cfg(ns_jit)]
fn request_optimization<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &Rc<CompiledCode>,
    frame: Option<(Value<'gc>, Option<ClassReference<'gc>>)>,
    cause: RequestCause<'_>,
) {
    if let Some((receiver, current_class)) = frame
        && request_copy(mutator, code, receiver, current_class, cause)
    {
        return;
    }
    request(mutator, OptimizationRequest::uncustomized(code), cause);
}

/// The request of `code`'s copy for the key of a frame of `receiver` and
/// `current_class`, a method's activation -- read off the header its call
/// wrote, never another activation's -- which `optimization_due` found
/// due. A key first requested gets its row, which records the level the
/// frame was entered at above the receiver's class. Answers whether the
/// frame had a key: a frame without one -- its receiver or its class of
/// an application with no minted id -- is requested the body's one
/// uncustomized copy.
#[cfg(ns_jit)]
fn request_copy<'gc>(
    mutator: &mut Mutator<'gc>,
    code: &Rc<CompiledCode>,
    receiver: Value<'gc>,
    current_class: Option<ClassReference<'gc>>,
    cause: RequestCause<'_>,
) -> bool {
    let Some(key) = CustomizationKey::of_activation(&mutator.heap, receiver, current_class) else {
        return false;
    };
    if code.jit.copy_row(key).is_none() {
        let level = current_class.and_then(|class| levels_to(mutator, receiver, class));
        // A key exists only for a class of an application, whose class
        // objects hold its word.
        let entered_word = current_class
            .and_then(|class| mutator.heap.class_application_word(class))
            .unwrap_or(crate::heap::optimized_copies::VACANT);
        if !code.jit.has_copies() {
            mutator.jit.customized.push(Rc::downgrade(code));
        }
        code.jit.copies.borrow_mut().push(CustomizedCopy {
            key,
            body: NO_BODY,
            version: 0,
            traps: 0,
            refused: false,
            level,
            entered_word,
        });
    }
    let entered = current_class
        .and_then(|class| mutator.heap.class_application(class))
        .map_or_else(Weak::new, |application| Rc::downgrade(&application));
    request(
        mutator,
        OptimizationRequest {
            code: Rc::downgrade(code),
            key: Some(key),
            entered,
            replaces: None,
        },
        cause,
    );
    true
}

/// How many superclass steps from `receiver`'s class reach `class`, as a
/// cache entry counts its target's level from a receiver's class
/// (`inline_cache::levels_between`); `None` past `u16::MAX` or off the
/// chain.
#[cfg(ns_jit)]
fn levels_to<'gc>(
    mutator: &Mutator<'gc>,
    receiver: Value<'gc>,
    class: ClassReference<'gc>,
) -> Option<u16> {
    let mut current = mutator.class_of(receiver);
    for steps in 0..=u16::MAX {
        if current.same(class) {
            return Some(steps);
        }
        current = mutator.heap.class_superclass(current)?;
    }
    None
}

/// Arms `code`'s budget afresh at the wait a copy at `version` earned
/// (`optimization_budget_after`). The budget is one per body, shared by
/// its pairs, and an arming replaces what is left of the last: a re-arm
/// at the plain wait for another key -- after a keyed install, or a
/// run-out by a frame of a key with a copy or of a refused pair
/// (`rearm_for_other_pairs`) -- can cut short a retired key's wait of 4
/// to its version. Mostly it cuts nothing: a run-out parked the budget,
/// so the wait it held was spent, by whichever pair's frames. Only an
/// install of a request still pending when another key's copy retired
/// shortens a wait, by its arming. Keeping the longer of the two instead
/// would keep a wait that is no retired key's too -- a cache fill raises a
/// running body's budget for its feedback to settle
/// (`budgets::raise_running`) -- and hold back the next
/// key's first copy behind it.
///
/// An arming made again for the body stays (`budgets::arm_wait`): the
/// wait is what its run-out puts back. Answers what the row holds.
#[cfg(ns_jit)]
fn rearm_optimization_budget(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    version: u8,
) -> i64 {
    let plain = mutator.jit.optimization_budget;
    let armed = optimization_budget_after(plain, version);
    budgets::arm_wait(mutator, code, armed, plain)
}

/// `rearm_optimization_budget` for a body a copy of which was just freed,
/// retired or invalidated, at the wait of `version`. A pending arming for a
/// switch ends where no copy is left that a frame of the body could go back into,
/// its own for any key or one that inlined it; it stays for a frame of
/// another copy's.
#[cfg(ns_jit)]
fn rearm_after_a_free(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, version: u8) -> i64 {
    if code.jit.budget.replaced_wait().is_some() && !stands_in_a_copy(mutator, code) {
        budgets::end_switch_arming(mutator, code);
    }
    rearm_optimization_budget(mutator, code, version)
}

/// Whether an installed copy of optimized code runs `code`: its own, for
/// any key, or one of another body that inlined it
/// (`CopyDependencies::code_ids`). A scan of every body, asked only where
/// a copy was freed with an arming made again pending.
#[cfg(ns_jit)]
fn stands_in_a_copy(mutator: &Mutator<'_>, code: &Rc<CompiledCode>) -> bool {
    let code_id = mutator.heap.minted_code_id(code);
    mutator
        .jit
        .bodies
        .iter()
        .filter(|body| body.is_entrant() && body.tier == Tier::Optimized)
        .any(|body| {
            std::ptr::eq(body.code.as_ptr(), Rc::as_ptr(code))
                || code_id.is_some_and(|code_id| body.dependencies.code_ids.contains(&code_id))
        })
}

/// Compiles the optimized code of every body whose budget ran out since
/// the last safepoint (`JitState::optimization_requests`) and installs it
/// beside the body's baseline code (`docs/design/execution.md`, "The
/// optimizing JIT"). Run at the run loop's safepoint
/// (`Interpreter::safepoint`), with compiled frames standing or without:
/// the compile reads only its snapshot, and the install only appends, so
/// neither collects nor moves code, and no frame's address changes.
///
/// Then the budget of every body whose run-out requested another frame
/// (`JitState::parked_for_recompilees`) is armed afresh, unless something
/// armed it since: should the recompilee's compile not have taken the
/// body in -- its feedback changed, the compile was held -- its next
/// run-out walks again.
#[cfg(ns_jit)]
pub(crate) fn optimize_requested(mutator: &mut Mutator<'_>) {
    for request in std::mem::take(&mut mutator.jit.optimization_requests) {
        if let Some(code) = request.code.upgrade() {
            let copy = (request.key, request.replaces);
            optimize(mutator, &code, copy, &request.entered);
        }
    }
    for (code, version) in std::mem::take(&mut mutator.jit.parked_for_recompilees) {
        let Some(code) = code.upgrade() else {
            continue;
        };
        if budget_left(&mutator.heap, &code) != Some(crate::heap::OPTIMIZATION_BUDGET_PARKED) {
            continue;
        }
        rearm_optimization_budget(mutator, &code, version);
    }
}

/// Without a JIT nothing is requested.
#[cfg(not(ns_jit))]
pub(crate) fn optimize_requested(mutator: &mut Mutator<'_>) {
    mutator.jit.optimization_requests.clear();
    mutator.jit.parked_for_recompilees.clear();
}

/// `code`'s optimized code compiled and installed, when its baseline code
/// is still installed in this zone and has none beside it: from then on a
/// push, every cell of a method it is the body of and its machine entry
/// row enter the optimized code, its prologue the baseline's, while a
/// frame that goes on mid-body goes on in the baseline code. A body the
/// optimizing compiler refuses stays in baseline code, its budget parked,
/// as its request left it, and the refusal recorded
/// (`JitSlot::optimized_refused`), so that it is not requested again,
/// whatever becomes of its baseline code; one whose code the zone has no
/// room for asks for a compaction and has its budget armed afresh.
///
/// A request with a key compiles the copy for it, entered at `entered`,
/// into the key's row (`JitSlot::copies`), unless the row has a copy or
/// a refusal: its refusal is the row's, and once it is installed the
/// body's budget is armed afresh, so that the next run-out, by another
/// key, compiles that key's copy.
///
/// A request that names the installation a copy has (`replaces`) compiles one
/// in its place, from what the frames it refused brought (`arrivals`): the copy
/// stands, and is entered, until the new one is installed, which every way into
/// it is written afresh to enter then. The version stays, and a compile the
/// compiler refuses leaves the copy where it is, whose heads ask no more.
#[cfg(ns_jit)]
fn optimize(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    (key, replaces): (Option<CustomizationKey>, Option<u64>),
    entered: &Weak<MixinApplication>,
) {
    let (refused, stands) = match key {
        None => (
            code.jit.optimized_refused.get(),
            mutator.jit.optimized(code),
        ),
        Some(key) => (
            code.jit.copy_row(key).is_none_or(|row| row.refused),
            mutator.jit.copy_of(code, key),
        ),
    };
    // A copy freed or replaced since the request, whose freeing armed the
    // budget, leaves nothing to replace.
    let stands = stands.map(|copy| copy.installation);
    if refused || stands != replaces {
        return;
    }
    // A body a breakpoint patched stays in its baseline code, which exits
    // at the patch for the interpreter to stop there: optimized code would
    // run past it. Put off rather than refused, so that the body is
    // optimized once the breakpoint is gone.
    if code.has_patches() {
        defer_optimization(mutator, code, key, Deferral::Patched);
        return;
    }
    debug_assert!(
        entered.upgrade().is_none_or(|application| {
            key.is_some_and(|key| key.entered == application.dispatch_ids.instances)
        }),
        "internal: a request's entered application is its key's"
    );
    let Some(body) = mutator.jit.installed(code) else {
        return;
    };
    // A twin is never named by its slot: `installed` answers the lean body.
    let (lean, start, feedback_base, settings, needed) = (
        code.jit.map.get(),
        body.start,
        body.feedback_base,
        body.settings,
        body.optimized_needed,
    );
    // While the zone is exhausted, optimized code known not to fit the
    // room left is not snapshotted, compiled and emitted in vain once per
    // budget: the request is held, as a baseline compile's is.
    if !mutator.jit.may_compile_needing(needed) {
        mutator.jit.hold_compile();
        defer_optimization(mutator, code, key, Deferral::ZoneFull);
        return;
    }
    let method = match &body.method {
        Some(method) => match method.upgrade() {
            Some(method) => Some(method),
            None => return,
        },
        None => None,
    };
    // A copy whose entered application is gone, or whose slot base no
    // index holds, is compiled as the shared body is: its own-slot
    // instructions keep their templates, which find the base and check
    // the guard, and are right for any key.
    let customization = key.and_then(|key| {
        let entered = entered.upgrade()?;
        optimizing::snapshot::Customization::entered_at(&mutator.heap, key, &entered)
    });
    let started = std::time::Instant::now();
    let speculation = optimizing::Speculation::at_version(code.jit.optimized_version(key));
    let role = baseline::BodyRole::of_code(code, method.is_some());
    let makes_its_activation = makes_its_activation(code);
    let mut tree = (!makes_its_activation)
        .then(|| {
            optimizing::tree::SnapshotTree::take(
                code,
                &mut mutator.heap,
                &mutator.caches,
                feedback_base,
                customization,
                &optimizing::plan::Limits::of_a_compile(),
            )
        })
        .flatten();
    if let Some(tree) = &mut tree {
        tree.root.arrivals = code.jit.arrivals.borrow().of_key(key);
        if role == baseline::BodyRole::Factory {
            tree.root.own_class = optimizing::graph::OwnClass::Receiver;
        }
        optimizing::build::run_to_reached_loops(&mut tree.root, speculation);
    }
    // The state's, not the baseline body's: a copy is listed if machine
    // code is printed when it is compiled.
    let settings = CompileSettings {
        annotate: mutator.jit.tracer.prints_code(),
        ..settings
    };
    // Under the stress mode `DISCARD_OPTIMIZED` the countdown's last point
    // leaves for the safepoint that runs its round
    // (`Stress::invalidation_due`). The entry is a point of the countdown
    // under both: a copy whose callees are all inlined has no other on a path
    // without a loop.
    let countdown = mutator.stress.counts_down();
    let state = &mutator.jit;
    let macro_assembler = || {
        let abi = macro_assembler::Abi::host();
        let mut macro_assembler = macro_assembler::MacroAssembler::new(abi);
        macro_assembler.set_count_back_edges(settings.counting);
        macro_assembler.set_annotating(settings.annotate);
        macro_assembler.set_deoptimize_by_countdown(countdown);
        macro_assembler.set_count_down_at_entry(countdown);
        #[cfg(test)]
        macro_assembler.set_refuse_poll_entries(state.refuse_poll_entries);
        #[cfg(test)]
        macro_assembler.set_unlisted_words(state.fill_unlisted_words.then(Default::default));
        macro_assembler
    };
    let fits = |code: &ns_assembler::Assembled| {
        (state.zone.as_ref()).is_none_or(|zone| zone.holds_when_empty(code))
    };
    // What the copy inlined -- its scopes, type-case arms, eliminated
    // blocks and sites -- counted once it is installed.
    let mut inlined = (0_u64, 0_u64, 0_u64, 0_u64);
    // The plan's decisions, traced whether the copy is installed or
    // refused, so that a refusal after the plan says what it planned.
    // The compile and the metadata it is described by, which write nothing
    // but what they own: a failed check of their own refuses the copy in a
    // build without debug assertions (`optimizing::internal_failures`).
    let heap = &mutator.heap;
    #[cfg(test)]
    let failing = mutator.jit.fail_optimizing_compiles;
    #[cfg(not(test))]
    let failing = false;
    let (compiled, decisions) = optimizing::internal_failures::refusing(failing, || {
        // The check a test fails (`JitState::fail_optimizing_compiles`),
        // which no other build makes.
        assert!(!failing, "internal: the test's failed check");
        let Some(tree) = &tree else {
            let refusal = if makes_its_activation {
                Refusal::MakesItsActivation
            } else {
                Refusal::TooManyDeadRegisters
            };
            return (Err(refusal), None);
        };
        let (compiled, decisions) = optimizing::compile_tree_explained(
            tree,
            macro_assembler,
            (role, settings.futures_exit, speculation),
            fits,
        );
        let described = compiled.and_then(|mut optimized| {
            optimized.layout.holds_every_variable = heap.keeps_every_variable();
            let metadata = optimized_metadata(heap, &mut optimized)?;
            Ok((optimized, metadata))
        });
        (described, decisions)
    })
    .unwrap_or_else(|refusal| (Err(refusal), None));
    let installation = compiled.and_then(|(optimized, metadata)| {
        inlined = (
            optimized.scopes.iter().skip(1).flatten().count() as u64,
            u64::from(optimized.type_case_arms),
            optimized.eliminated.len() as u64,
            u64::from(optimized.inlined_sites),
        );
        let dependencies = CopyDependencies::of_relied_on(&mutator.heap, &optimized.relied_on);
        install_optimized(
            &mut mutator.jit,
            code,
            method.as_ref(),
            (lean, feedback_base, settings, key),
            optimized,
            (metadata, dependencies),
        )
    });
    let elapsed = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    let statistics = &mut mutator.jit.statistics;
    statistics.optimize_nanoseconds = statistics.optimize_nanoseconds.saturating_add(elapsed);
    if mutator.jit.tracer.traces(TraceCategory::Inlining)
        && let Some(decisions) = decisions.as_ref()
        // Where plans are printed, the events go wherever their plan goes:
        // a compile whose plan `record_plan` withholds traces none, since
        // where the plan is the only outcome a reader hears, a withheld one
        // would leave them waiting for the next compile of the same copy,
        // whose plan would conclude both (`developer-tool.md`, "The
        // inlining events and a withheld plan").
        && (!mutator.jit.tracer.prints_inlining()
            || inlined_scopes(mutator, decisions).is_some())
    {
        trace_inlining(mutator, code, key, decisions);
    }
    let (index, captured) = match installation {
        Ok(installed) => installed,
        // No room is no reason to give the body up: as for a baseline
        // compile, the zone is compacted -- at this same safepoint, which
        // serves the compaction next -- and the body's budget armed
        // afresh, so that it is requested again once it has run as long.
        Err(Refusal::ZoneFull) => {
            if mutator.jit.zone_exhausted {
                mutator.jit.hold_compile();
            } else {
                mutator.jit.compaction_requested = true;
                mutator.jit.zone_exhausted = true;
            }
            defer_optimization(mutator, code, key, Deferral::ZoneFull);
            record_plan(
                mutator,
                code,
                key,
                decisions.as_ref(),
                InliningOutcome::Refused(CompileRefusal::ZoneFull),
            );
            return;
        }
        Err(refusal) => {
            if replaces.is_some() {
                (code.jit.arrivals.borrow_mut()).settle(key, true, true, |_| true);
                rearm_without_switch(mutator, code);
            } else {
                match key {
                    None => code.jit.optimized_refused.set(true),
                    Some(key) => code.jit.refuse_copy(key),
                }
            }
            if let Refusal::Internal(_) = refusal {
                mutator.jit.statistics.internal_refusals += 1;
            }
            let reason = CompileRefusal::from_refusal(refusal);
            if mutator.jit.tracer.traces(TraceCategory::Optimize) {
                mutator.jit.tracer.record(Pending::about(
                    TraceCategory::Optimize,
                    code,
                    PendingKind::OptimizationRefused { key, reason },
                ));
            }
            record_plan(
                mutator,
                code,
                key,
                decisions.as_ref(),
                InliningOutcome::Refused(reason),
            );
            return;
        }
    };
    mutator.jit.bodies[lean as usize].optimized_needed = 0;
    // Both copies are installed for a moment, in which nothing runs: the old
    // one goes first from every place that names it, and what named it is
    // written afresh once the slot names the new one.
    let mut entries = Vec::new();
    if replaces.is_some() {
        replace_copy(mutator, code, key, &mut entries);
    }
    settle_arrivals(mutator, code, key, (index, replaces.is_some()));
    match key {
        // An installed copy counts its traps from none, whether its
        // predecessor was retired or freed with its baseline code.
        None => {
            code.jit.optimized.set(index);
            code.jit.optimized_traps.set(0);
        }
        Some(key) => {
            code.jit.set_copy_body(key, index);
            mutator.jit.statistics.customized_copies += 1;
            mutator.jit.write_dispatching_rows(lean);
        }
    }
    let statistics = &mut mutator.jit.statistics;
    statistics.optimized_bodies += 1;
    statistics.inlined_scopes += inlined.0;
    statistics.type_case_arms += inlined.1;
    statistics.eliminated_blocks += inlined.2;
    statistics.inlined_sites += inlined.3;
    let bytes = {
        let installed = &mutator.jit.bodies[index as usize];
        (installed.end - installed.start) as usize
    };
    if mutator.jit.tracer.traces(TraceCategory::Optimize) {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Optimize,
            code,
            PendingKind::Optimized {
                key,
                bytes,
                inlined_scopes: inlined.0,
                inlined_sites: inlined.3,
                type_case_arms: inlined.1,
                eliminated_blocks: inlined.2,
            },
        ));
    }
    // After the compile's event, which the listings follow: the plan, then
    // the code whose positions name its scopes.
    record_plan(
        mutator,
        code,
        key,
        decisions.as_ref(),
        InliningOutcome::Installed { bytes },
    );
    if let Some(captured) = captured
        && let Some(listing) = optimized_listing(mutator, index, captured, key, decisions.as_ref())
    {
        mutator.jit.tracer.record_listing(code, listing);
    }
    // Every cell that called the baseline code is written afresh from its
    // entry, which names the optimized code now; and the row the closure
    // stubs enter a block through, once one was written.
    if let Some(zone) = mutator.jit.zone.as_ref() {
        let baseline_entry = zone.writer.zone().executable_address(CodeOffset(start)) as u64;
        mutator
            .caches
            .refresh_cells_entering(baseline_entry, &mutator.jit);
    }
    refresh_cells_entering(mutator, entries);
    if let Some(id) = mutator.heap.clear_machine_entry_row(code) {
        note_block_entry(mutator, id, code);
    }
    if replaces.is_some() {
        mutator.reclaim_unlinked();
    }
    // The frame whose run-out asked for the copy goes on in the baseline
    // code meanwhile: its next spend leaves it for the switch into the
    // copy, and the run-out of a frame of another key arms the plain wait,
    // as an install did before, so that the next run-out is that key's.
    budgets::arm_for_install(mutator, code);
}

/// Frees `code`'s copy for `key`, whose replacement was just installed, adding
/// the addresses cells may name of it to `entries` (`unlink_copy`). A frame that
/// stands in it goes on there, as one does in a copy abandoned or compacted
/// away: what the copy relied on is as it was, and an invalidation gives it up
/// as it would have before (`JitState::give_up_unlinked`).
#[cfg(ns_jit)]
fn replace_copy(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    entries: &mut Vec<u64>,
) {
    if unlink_copy(mutator, code, key, entries).is_none() {
        unreachable!("internal: a copy is replaced while it stands");
    }
    let old = (mutator.jit.unlinked.last()).expect("internal: the copy was just unlinked");
    mutator.jit.bodies[*old as usize].given_up = false;
    mutator.jit.statistics.replaced_copies += 1;
    if mutator.jit.tracer.traces(TraceCategory::Deoptimize) {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Deoptimize,
            code,
            PendingKind::Invalidated {
                key,
                cause: InvalidationCause::Replaced,
            },
        ));
    }
}

/// Settles what `code`'s loop heads wanted for `key`, the copy at `index` in
/// `bodies` having been compiled from their records, in the place of another or
/// not (`ArrivalRecords::settle`).
#[cfg(ns_jit)]
fn settle_arrivals(
    mutator: &Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    (index, replaced): (u32, bool),
) {
    let copy = &mutator.jit.bodies[index as usize];
    let takes = |arrivals: &arrivals::LoopArrivals| {
        let has_way =
            |sharing| own_polls_at(copy, arrivals.head).any(|poll| takes_own(copy, poll, sharing));
        // A frame that shares them came to a head no way led to, and need not
        // have been the only one.
        let reached = !arrivals.reached || own_polls_at(copy, arrivals.head).next().is_some();
        reached && (arrivals.sharing == SharingState::Free || has_way(arrivals.sharing))
    };
    (code.jit.arrivals.borrow_mut()).settle(key, replaced, false, takes);
}

/// The listing of the copy for `key` installed at `index`, captured as
/// `captured`, with the tree of the scopes its plan, `decisions`, laid out:
/// each inlined scope's body found in the heap, which registered it when the
/// tree was taken, at this safepoint, so that the listing holds it whatever
/// becomes of its code id before the flush names it; `None` for a copy one of
/// whose scopes' bodies the heap no longer names, which no compile right after
/// its tree meets: `optimized_metadata` refuses such a copy, and a debug build
/// says so.
#[cfg(ns_jit)]
fn optimized_listing(
    mutator: &Mutator<'_>,
    index: u32,
    captured: PendingCode,
    key: Option<CustomizationKey>,
    decisions: Option<&optimizing::PlanDecisions>,
) -> Option<PendingListing> {
    let scopes = decisions.map_or_else(
        || Some(Vec::new()),
        |decisions| {
            let scopes = inlined_scopes(mutator, decisions);
            debug_assert!(
                scopes.is_some(),
                "internal: an inlined scope's body is registered while its copy installs"
            );
            scopes
        },
    )?;
    let offset = CodeOffset(mutator.jit.bodies[index as usize].start);
    Some(mutator.jit.installed_listing(
        PendingCode {
            key,
            scopes,
            ..captured
        },
        offset,
    ))
}

/// The scopes `decisions` lays out below the body's own, each with its
/// body, which the heap registered when the tree was taken at this
/// safepoint, so that a listing holds it whatever becomes of its code id
/// before the flush names it; `None` where the heap no longer names one.
#[cfg(ns_jit)]
fn inlined_scopes(
    mutator: &Mutator<'_>,
    decisions: &optimizing::PlanDecisions,
) -> Option<Vec<PendingScope>> {
    decisions
        .scopes
        .iter()
        .skip(1)
        .map(|scope| {
            Some(PendingScope {
                number: scope.number,
                code: mutator.heap.code(scope.code_id)?,
                parent: scope.parent,
            })
        })
        .collect()
}

/// Records, when inlining plans are printed, the plan `decisions` of the
/// compile of `code`'s copy for `key` with its `outcome`, once that is
/// known, after the compile's events (decision 13). A compile refused
/// before its plan was made has no plan to print, nor has one a scope of
/// which the heap no longer names, which no compile at the tree's
/// safepoint meets. An arm or a decline in a scope the code lays out
/// nothing for -- the graph sends at that scope's site instead -- has no
/// number to name its scope by and is left out: it is no part of the copy.
#[cfg(ns_jit)]
fn record_plan(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    decisions: Option<&optimizing::PlanDecisions>,
    outcome: InliningOutcome,
) {
    if !mutator.jit.tracer.prints_inlining() {
        return;
    }
    let Some(decisions) = decisions else {
        return;
    };
    let Some(scopes) = inlined_scopes(mutator, decisions) else {
        return;
    };
    let arms = decisions
        .arms
        .iter()
        .filter_map(|&(scope, program_counter, receiver, inlined)| {
            Some(PendingArm {
                scope: decisions.number_of(scope)?,
                program_counter,
                receiver,
                named: None,
                inlined,
            })
        })
        .collect();
    let declined = decisions
        .declined
        .iter()
        .filter_map(|declined| {
            Some(PendingDecline {
                scope: decisions.number_of(declined.scope)?,
                program_counter: declined.program_counter,
                callee: declined.callee.and_then(|callee| mutator.heap.code(callee)),
                reason: declined.reason,
            })
        })
        .collect();
    let listing = PendingListing::Inlining(PendingInlining {
        key,
        scopes,
        arms,
        declined,
        outcome,
    });
    mutator.jit.tracer.record_listing(code, listing);
}

/// Puts off `code`'s optimization, which found no room or knows it would
/// not, or which a breakpoint's patch holds back (`reason`): a compaction
/// asked for is passed on to the heap, and the body's budget armed
/// afresh, so that it is requested again once it has run as long -- as
/// long as the version of the copy for `key` says
/// (`optimization_budget_after`), which a full zone does not reset.
#[cfg(ns_jit)]
fn defer_optimization(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    reason: Deferral,
) {
    if mutator.jit.compaction_requested {
        mutator.heap.request_safepoint();
    }
    rearm_optimization_budget(mutator, code, code.jit.optimized_version(key));
    if mutator.jit.tracer.traces(TraceCategory::Optimize) {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Optimize,
            code,
            PendingKind::OptimizationDeferred { key, reason },
        ));
    }
}

/// Records the inlining plan's decisions for the copy of `code` for
/// `key`: each scope the copy lays out below its own, by its sender
/// scope's body, the send's program counter and its own body, and each
/// callee the plan sent rather than inline (`PlanDecisions`), the
/// callees that are no body folded into one event counting them by
/// reason, and each scope whose ways the copy keeps apart, or would but for
/// the limit. Bodies are named by their code ids at this safepoint, where
/// the tree that registered them was taken; an id the heap no longer
/// names is left out, and a callee's such id counted as no body.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn trace_inlining(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    decisions: &optimizing::PlanDecisions,
) {
    for &(in_body, program_counter, callee) in &decisions.inlined {
        let (Some(in_body), Some(callee)) = (mutator.heap.code(in_body), mutator.heap.code(callee))
        else {
            continue;
        };
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Inlining,
            code,
            PendingKind::Inlined {
                key,
                in_body,
                program_counter,
                callee,
            },
        ));
    }
    if let Some(apart) = decisions.split {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Inlining,
            code,
            PendingKind::Split {
                key,
                in_body: Rc::clone(code),
                apart,
            },
        ));
    }
    let mut no_body = Vec::new();
    for declined in &decisions.declined {
        let Some(callee) = declined.callee.and_then(|callee| mutator.heap.code(callee)) else {
            no_body.push(declined.reason);
            continue;
        };
        let Some(in_body) = mutator.heap.code(declined.scope_code) else {
            continue;
        };
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Inlining,
            code,
            PendingKind::InlineDeclined {
                key,
                in_body,
                program_counter: declined.program_counter,
                callee,
                reason: declined.reason,
            },
        ));
    }
    // One event for the callees that are no body: each would name
    // nothing, and every inlined `==` declines one.
    if !no_body.is_empty() {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Inlining,
            code,
            PendingKind::InlineDeclinedNoBody {
                key,
                reasons: InlineDecline::counted(no_body),
            },
        ));
    }
}

/// Installs `optimized`, the optimized code of `code` -- `method`'s body
/// when it is one's -- beside its lean baseline body at `lean` in
/// `bodies`, compiled against `feedback_base` under `settings` for `key`
/// (`None` for the body's one uncustomized copy), with what it keeps of
/// its inlining, `metadata`, and what it relied on, `dependencies`,
/// answering its index among the installed bodies and, when machine code
/// is printed, its listing but for its base address, key and scopes. Its
/// call returns are recorded as the baseline's are, so that a leaf and
/// the exit's walk find the send each of its calls returns to; its
/// program-counter map has no instruction's start, since no frame goes
/// on mid-body in optimized code.
#[cfg(ns_jit)]
fn install_optimized(
    state: &mut JitState,
    code: &Rc<CompiledCode>,
    method: Option<&Rc<MixinMethod>>,
    (lean, feedback_base, settings, key): (
        u32,
        FeedbackBase,
        CompileSettings,
        Option<CustomizationKey>,
    ),
    optimized: optimizing::emit::OptimizedBody,
    (metadata, dependencies): (Rc<OptimizedMetadata>, CopyDependencies),
) -> Result<(u32, Option<PendingCode>), Refusal> {
    let optimizing::emit::OptimizedBody {
        code: assembled,
        returns,
        words,
        site_places,
        instructions_end,
        reifies,
        takes_kept_blocks,
        push_entry,
        deepest_chain,
        layout,
        polls,
        stands,
        annotations,
        positions,
        ..
    } = optimized;
    let mut returns: Vec<CallReturn> = returns
        .iter()
        .map(|(label, program_counter)| CallReturn {
            machine_offset: assembled.label_offsets[label.index()]
                .expect("internal: every recorded label is bound"),
            program_counter: *program_counter,
        })
        .collect();
    returns.sort_unstable_by_key(|call| call.machine_offset);
    let body = baseline::BaselineBody {
        code: assembled,
        map: ProgramCounterMap::new(Vec::new(), returns),
        // Not asked of optimized code: its baseline code was installed,
        // so it does not exit at once either (or the stress mode
        // `COMPILE_EARLY` installs every body), and it exits where the baseline
        // does.
        exits_at_once: false,
        reifies,
        words,
        site_places,
        instructions_end,
        // It makes its blocks over the frame itself.
        twin_transfers: Vec::new(),
        budget_word: None,
        dispatching: None,
        annotations,
        positions,
    };
    let needed = needed_bytes(&body);
    let captured = settings
        .annotate
        .then(|| captured_code(&body, CodeTier::Optimized));
    let index = install_body(
        state,
        code,
        method,
        feedback_base,
        body,
        settings,
        Some(OptimizedInstall {
            baseline: lean,
            metadata,
            deepest_chain,
            layout,
            dependencies,
            polls,
            stands,
            takes_kept_blocks,
        }),
    )
    .inspect_err(|refusal| {
        // What a compaction must free, and what the body waits for while
        // the zone stays exhausted, as for a baseline compile.
        if *refusal == Refusal::ZoneFull {
            state.wanted_bytes = state.wanted_bytes.max(needed);
            state.bodies[lean as usize].optimized_needed = needed;
        }
    })?;
    state.bodies[index as usize].push_entry = push_entry;
    state.bodies[index as usize].key = key;
    state.list_dependents(index);
    Ok((index, captured))
}

/// What an install of optimized code takes beside its code: the lean
/// body it is the optimized code of, by its index in `bodies`, and what
/// it keeps of its inlining.
#[cfg(ns_jit)]
struct OptimizedInstall {
    baseline: u32,
    metadata: Rc<OptimizedMetadata>,
    deepest_chain: u16,
    layout: FrameLayout,
    dependencies: CopyDependencies,
    polls: Vec<optimizing::emit::PollEntry>,
    stands: Vec<optimizing::emit::StandingExit>,
    takes_kept_blocks: bool,
}

/// What a copy of `optimized` keeps of its interrupt points
/// (`OptimizedMetadata`), each scope's body and the body of each block it
/// eliminated found in `heap`, which registered them -- a method's body with
/// its method -- when the tree was taken, at a copy's safepoint or a twin's
/// switch, right before the compile, and `None` for each scope the graph laid
/// no code out for (`optimizing::laid_out_scopes`). Refused where `heap` no
/// longer names a body, which no compile right after its tree meets.
#[cfg(ns_jit)]
fn optimized_metadata(
    heap: &Heap<'_>,
    optimized: &mut optimizing::emit::OptimizedBody,
) -> Result<Rc<OptimizedMetadata>, Refusal> {
    let by_address: IdentityMap<u32, optimizing::graph::ScopeId> = optimized
        .sites
        .iter()
        .filter_map(|(offset, point)| {
            // The entry's exit is no interrupt point: its frame is the
            // interpreter's.
            let point = optimized.metadata.points.get(*point as usize)?;
            point
                .stands_for_more_than_its_activation()
                .then(|| (*offset, point.scopes[0].scope))
        })
        .collect();
    let mut scopes = vec![None];
    for scope in optimized.scopes.iter().skip(1) {
        // A scope the graph laid no code out for has no point to name it,
        // and the copy holds no body for it.
        let Some(scope) = scope else {
            scopes.push(None);
            continue;
        };
        let Some(code) = heap.code(scope.code_id) else {
            return Err(Refusal::Unassembled(None));
        };
        // A block's body is no method's: its frame is its closure's.
        let method = match scope.block {
            Some(_) => None,
            None => Some(
                heap.code_method(scope.code_id)
                    .ok_or(Refusal::Unassembled(None))?,
            ),
        };
        // The cut pops a frame by the marker of its own body alone
        // (`cut::cut_frame`).
        debug_assert!(
            code.unwind_marker.is_none(),
            "internal: no body with an unwind marker is inlined"
        );
        scopes.push(Some(InlinedScope {
            code,
            method,
            feedback_base: Cell::new(scope.feedback_base),
            offset: scope.offset,
            class: scope.class.ok_or(Refusal::Unassembled(None))?,
            inlined_depth: scope.inlined_depth,
            own_program_counter: scope
                .own_program_counter
                .ok_or(Refusal::Unassembled(None))?,
        }));
    }
    for block in &optimized.eliminated {
        debug_assert!(
            optimized.relied_on.bodies.contains(&block.code_id),
            "internal: a copy keeps the bodies of its blocks named"
        );
        if heap.code(block.code_id).is_none() {
            return Err(Refusal::Unassembled(None));
        }
    }
    Ok(Rc::new(OptimizedMetadata {
        descriptions: std::mem::take(&mut optimized.descriptions),
        by_address,
        scopes,
        shared: std::mem::take(&mut optimized.shared),
    }))
}

#[cfg(not(ns_jit))]
fn compile(
    _state: &mut JitState,
    _code: &Rc<CompiledCode>,
    _feedback_base: FeedbackBase,
    _literal_base: Option<u32>,
    _method: Option<&Rc<MixinMethod>>,
) -> Result<Compiled, Refusal> {
    Err(Refusal::Unassembled(None))
}

/// Where the run loop goes on after it entered machine code.
pub(crate) enum Resumption {
    /// Interpreted: `activation`, the frame the run loop entered or the
    /// innermost one an exit materialized above it, at this program
    /// counter -- the entry's own when no machine code ran.
    Interpreted {
        activation: ActivationReference,
        program_counter: u32,
    },
    /// Machine code left at the mirror send at this program counter of
    /// `activation`, whose row the loop runs (`MachineCall::ByTheLoop`). The
    /// frame, which the exit made the interpreter's, goes on in its machine code
    /// behind the send, where it has any then.
    AtARow {
        activation: ActivationReference,
        program_counter: u32,
    },
    /// Machine code called a callee without machine code, whose frame
    /// `activation` was pushed above it (`interpreted_calls`): the loop goes on
    /// at its first instruction as after a push of its own, which takes a
    /// safepoint requested, and which counts the body's entry and may find it
    /// compiled by then, but for a callee that is not counted (`counts_entry`).
    Pushed {
        activation: ActivationReference,
        counts_entry: bool,
    },
    /// Machine code found a safepoint requested before the instruction at
    /// this program counter of `activation`; the loop takes it there, as a
    /// backward jump that found one does.
    Safepoint {
        activation: ActivationReference,
        program_counter: u32,
    },
    /// The frame the run loop entered -- its own, or a caller's whose
    /// optimized copy took the activations above it in -- returned the value
    /// whose word this is: the loop pops it by what the heap took of it
    /// before the entry (`Heap::pop_returned`) and applies its continuation,
    /// as for a return it ran itself (`vm::finish`). Nothing reads the frame
    /// any more (`r[vm.machine.returned-frame-never-read]`).
    Returned { value: u64 },
    /// The callee the run loop called returned the value whose word this is
    /// to `sender`'s send, after its frames stood through a safepoint
    /// (`standing::resumed`), where the call's own answer
    /// (`Called::Returned`) came too late; or the callee of a frame that was
    /// to leave its code then, `sender`, the interpreter's from here on
    /// (`leaving`).
    ReturnedToSend {
        sender: ActivationReference,
        value: u64,
    },
    /// A row machine code called ended in an unwind, which nothing is done of
    /// yet: the loop takes it up (`take_unwind`) and carries it on, from the
    /// compiled frames that stand on top of the stack down.
    Unwinds,
}

/// The frame above the innermost held stretch returned the value whose word
/// this is into it (`held::returned_into`).
#[cfg(ns_jit)]
pub(crate) fn returned_into_standing(mutator: &mut Mutator<'_>, value: u64) -> Resumption {
    held::returned_into(mutator, value)
}

/// The unwind a stretch that `Resumption::Unwinds` left is for.
#[cfg(ns_jit)]
pub(crate) fn take_unwind<'gc>(
    mutator: &mut Mutator<'gc>,
) -> crate::interpreter::mirror::RowUnwind<'gc> {
    operations::take_unwind(mutator)
}

/// The compiled frames that stood through the safepoint just served go on
/// in their code (`standing::resumed`).
#[cfg(ns_jit)]
pub(crate) fn frames_go_on(mutator: &mut Mutator<'_>) -> Resumption {
    standing::resumed(mutator)
}

/// Without a JIT no compiled frame stands.
#[cfg(not(ns_jit))]
pub(crate) fn frames_go_on(_mutator: &mut Mutator<'_>) -> Resumption {
    unreachable!("internal: no frame stands without a JIT")
}

/// A push of `activation`, whose body `code` has an armed slot, at
/// program counter 0: counts the entry, unless the body is compiled into
/// this zone already, and runs the body's machine code when it has some
/// in this interpreter's zone -- its optimized code once it has some. Out of line, so that the run loop pays only
/// `JitSlot::push_is_armed` for the JIT on a push.
#[cold]
#[inline(never)]
pub(crate) fn entered(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    register_base: RegisterBase,
) -> Resumption {
    // An abandoned body has no machine code, and a push hands it here only
    // at the entry that revives it (`JitSlot::push_is_armed`), its others
    // counted inline.
    if code.jit.is_abandoned() && mutator.jit.enabled {
        mutator.jit.statistics.abandoned_entries_out_of_line += 1;
        mutator.jit.note_abandoned_entry(code);
        after_compile_trigger(mutator);
        return Resumption::Interpreted {
            activation,
            program_counter: 0,
        };
    }
    let feedback_base = mutator.heap.activation_feedback_base(activation);
    if !mutator.jit.is_entered_here(code) {
        // A top-level activation, which only a host pushes, has no kind
        // its code says: compiled as a factory's, its frame would be
        // reified and materialized as one. It stays interpreted.
        if matches!(
            mutator.heap.activation_kind(activation),
            crate::types::ActivationKind::TopLevel
        ) {
            code.jit.refuse();
            mutator.jit.statistics.refused_bodies += 1;
            return Resumption::Interpreted {
                activation,
                program_counter: 0,
            };
        }
        let method = mutator.heap.activation_method(activation);
        let literal_base = mutator.heap.literal_base(code);
        note_entry(
            &mut mutator.jit,
            code,
            feedback_base,
            literal_base,
            method.as_ref(),
            CompileTrigger::Entry,
        );
        after_compile_trigger(mutator);
    }
    // Every push of a block keeps its row current, the compiling one and
    // each after it: a full collection may have minted its id again, and
    // the interpreter calls (`called_closure`) only a block whose row is
    // written.
    #[cfg(ns_jit)]
    if code.kind == crate::bytecode::CodeKind::Block {
        let id = mutator.heap.activation_code_id(activation);
        note_block_entry(mutator, id, code);
    }
    // A body compiled at another push stays a body no top-level
    // activation runs: only a host pushes one, of code of its own.
    debug_assert!(
        !matches!(
            mutator.heap.activation_kind(activation),
            crate::types::ActivationKind::TopLevel
        ),
        "internal: machine code is entered for a top-level activation"
    );
    // A push enters the body's optimized code for the frame's key once it
    // has some, unless the frame is reified already, which only the twin,
    // baseline code, keeps (`entry_of_frame`).
    // A copy whose inlined scopes the depth limit, or whose frame's extent
    // the stack's room, would not hold is not entered either: its baseline code
    // pushes them one by one, and overflows or grows the stack where the
    // interpreter does, as optimized code's prologue refuses a call for
    // them (`sends::prologue`). So none that inlines is entered while the
    // debugger waits for the next push, for which the limit is 0: only a run's
    // first activation comes here then, any other push takes the safepoint first.
    let key = activation_key(&mutator.heap, code, activation);
    let optimized = mutator
        .jit
        .optimized_push(code, feedback_base, key)
        .filter(|_| mutator.heap.activation_reified(activation).is_none())
        .filter(|(_, chain, layout)| {
            mutator.heap.machine_frame_fits(
                Heap::register_base_position(register_base),
                *chain,
                layout.room(),
            )
        })
        .map(|(entry, _, layout)| FrameEntry {
            entry,
            end: Heap::register_base_position(register_base).register(layout.extent),
            layout,
        });
    let entry = optimized.or_else(|| {
        let entry = entry_of_frame(mutator, activation, code, feedback_base, 0)?;
        let end = mutator.heap.activation_stack_top();
        Some(FrameEntry::of_baseline(entry, end))
    });
    match entry {
        Some(entry) => run_machine_code(mutator, activation, register_base, entry),
        None => Resumption::Interpreted {
            activation,
            program_counter: 0,
        },
    }
}

/// Where the run loop enters `code`'s machine code for `activation`, with
/// `feedback_base`, at the instruction at `program_counter`: in the lean
/// body for a frame whose reified word is nil, and in the twin for one the
/// interpreter reified -- a frame an exit left, whose sender walk, or the
/// `MakeClosure` the exit handed over, reified it -- compiled now if it is
/// not yet, so that its sends store their program counters and its return
/// divorces it, as the interpreter's pop would (`docs/design/execution.md`,
/// "A frame reifies only in its body's twin"). `None` for a body without
/// machine code here, and for a twin the zone has no room for.
fn entry_of_frame(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    program_counter: u32,
) -> Option<CodeOffset> {
    if mutator.heap.activation_reified(activation).is_none() {
        return mutator
            .jit
            .interpreter_entry(code, feedback_base, program_counter);
    }
    let entry = twin_entry(&mut mutator.jit, code, feedback_base, program_counter);
    after_compile_trigger(mutator);
    #[cfg(ns_jit)]
    if entry.is_none() && code.jit.twin_refused.get() {
        let code = mutator.heap.activation_code(activation);
        refuse_for_its_twin(mutator, &code);
    }
    entry
}

/// Where `code`'s twin, compiled against `feedback_base`, starts the
/// instruction at `program_counter`, the twin compiled if it is not yet.
#[cfg(ns_jit)]
fn twin_entry(
    state: &mut JitState,
    code: &CompiledCode,
    feedback_base: FeedbackBase,
    program_counter: u32,
) -> Option<CodeOffset> {
    let lean = u32::try_from(state.named_body(code)?).ok()?;
    if !state.is_entered_here(code) || state.bodies[lean as usize].feedback_base != feedback_base {
        return None;
    }
    let twin = compile_twin(state, lean).ok()?;
    let twin = &state.bodies[twin as usize];
    let offset = twin.map.machine_offset(program_counter)?;
    Some(CodeOffset(twin.start + offset))
}

#[cfg(not(ns_jit))]
fn twin_entry(
    _state: &mut JitState,
    _code: &CompiledCode,
    _feedback_base: FeedbackBase,
    _program_counter: u32,
) -> Option<CodeOffset> {
    None
}

/// A frame returned to, which an exit above it left stopped in machine
/// code (`Heap::activation_is_compiled`), its callee's value delivered:
/// runs its machine code from `program_counter`, the instruction after the
/// call -- a cached send, an initializer invocation, or a `ResolveFuture`
/// that called a future's `resolve` (`sends::call_slots`) -- when its body
/// has machine code in this zone, or clears the bit and goes on
/// interpreted.
#[cold]
#[inline(never)]
pub(crate) fn resumed(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    register_base: RegisterBase,
    program_counter: u32,
) -> Resumption {
    #[cfg(all(test, ns_jit))]
    if let Some(hook) = mutator.jit.before_resumption {
        hook(mutator);
    }
    let feedback_base = mutator.heap.activation_feedback_base(activation);
    match entry_of_frame(mutator, activation, code, feedback_base, program_counter) {
        Some(entry) if has_room_to_enter(mutator, |counts| &mut counts.after_a_send) => {
            #[cfg(all(test, ns_jit))]
            inlining_tests::record_resumption(mutator, activation, program_counter, entry);
            mutator.jit.statistics.resumed_entries += 1;
            if mutator.jit.has_optimized_code(code) {
                mutator.jit.statistics.optimized_bodies_resumed += 1;
            }
            let end = mutator.heap.activation_stack_top();
            let entry = FrameEntry::of_baseline(entry, end);
            run_machine_code(mutator, activation, register_base, entry)
        }
        _ => {
            mutator.heap.clear_compiled(activation);
            Resumption::Interpreted {
                activation,
                program_counter,
            }
        }
    }
}

/// An interpreted backward jump of `activation`, whose body `code` has an
/// armed slot (`JitSlot::back_edge_is_armed`), to `target`, the head of
/// the loop it closes: answers whether the frame switches into machine
/// code there, on-stack replacement (`docs/design/execution.md`, "Between
/// the tiers"), so that the run loop ends its stretch for `at_back_edge`
/// only when the switch happens. A body without machine code in this zone
/// counts the jump, and at its `JitState::compile_at_back_jump`th is
/// compiled as an entry compiles it; one compiled into another zone is
/// compiled into this one at once, as `note_entry` compiles it at its next
/// entry, unless the exhausted zone would hold the compile, when it counts
/// its jumps as a body not yet compiled does. A body with machine code switches
/// when the frame can enter it at `target` -- its feedback base the
/// body's, the twin compiled for a reified frame, room on both
/// stacks (`entry_of_frame`, `stacks_have_room`); when it cannot, the body
/// waits as many back jumps again before it tries, so that neither a frame that
/// never can nor a twin an exhausted zone holds costs every turn a try. Out of
/// line, so that the interpreter's backward jump pays only the slot's test for
/// the JIT inline.
#[cold]
#[inline(never)]
pub(crate) fn back_edge_ready(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    target: usize,
) -> bool {
    let slot = &code.jit;
    let Ok(target) = u32::try_from(target) else {
        unreachable!("internal: a program counter fits 32 bits");
    };
    let feedback_base = mutator.heap.activation_feedback_base(activation);
    if mutator.jit.is_entered_here(code) {
        // A body whose frame could not enter at its last try waits.
        if slot.back_jumps.get() > 0 && !slot.count_back_jump(mutator.jit.compile_at_back_jump) {
            return false;
        }
    } else {
        // Refused as `note_entry` refuses a body entered while the JIT is
        // off, and as `entered` refuses a top-level activation's, whose
        // frame machine code would treat as a factory's.
        if !mutator.jit.enabled
            || matches!(
                mutator.heap.activation_kind(activation),
                crate::types::ActivationKind::TopLevel
            )
        {
            // Only the JIT switched off is traced: a top-level
            // activation's body is refused for its frame, which no
            // compile was asked for, as at `entered`.
            if !mutator.jit.enabled
                && mutator.jit.tracer.traces(TraceCategory::Compile)
                && slot.state.get() != REFUSED
            {
                mutator.jit.tracer.record(Pending::about(
                    TraceCategory::Compile,
                    code,
                    PendingKind::CompileRefused {
                        trigger: CompileTrigger::BackJump,
                        reason: CompileRefusal::JitOff,
                    },
                ));
            }
            slot.refuse();
            mutator.jit.statistics.refused_bodies += 1;
            return false;
        }
        // A body compiled into another zone is compiled into this one at
        // once, as `note_entry` compiles it at its next entry: it came due
        // already, where it was compiled first. Only when the zone has
        // room: a compile the exhausted zone holds waits its back jumps,
        // so that a held body costs a try, and a held compile towards
        // the next compaction, once per wait and not every turn.
        if slot.state.get() == COMPILED && mutator.jit.may_compile_now(slot) {
            slot.back_jumps.set(0);
        } else if !slot.count_back_jump(mutator.jit.compile_at_back_jump) {
            return false;
        }
        if mutator.jit.may_compile_now(slot) {
            let method = mutator.heap.activation_method(activation);
            let literal_base = mutator.heap.literal_base(code);
            compile_into_slot(
                &mut mutator.jit,
                code,
                feedback_base,
                literal_base,
                method.as_ref(),
                CompileTrigger::BackJump,
            );
        } else {
            hold_compile_of(&mut mutator.jit, code, Some(CompileTrigger::BackJump));
        }
        after_compile_trigger(mutator);
        if !mutator.jit.is_entered_here(code) {
            return false;
        }
        mutator.jit.statistics.back_edge_compiles += 1;
        if mutator.jit.tracer.traces(TraceCategory::Osr) {
            mutator.jit.tracer.record(Pending::about(
                TraceCategory::Osr,
                code,
                PendingKind::OsrCompiled { loop_head: target },
            ));
        }
        // The row the closure stubs enter a block through, which only a
        // push writes otherwise (`note_block_entry`).
        #[cfg(ns_jit)]
        if code.kind == crate::bytecode::CodeKind::Block {
            let id = mutator.heap.activation_code_id(activation);
            note_block_entry(mutator, id, code);
        }
    }
    let ready = has_room_to_enter(mutator, |counts| &mut counts.at_a_loop_head)
        && entry_of_frame(mutator, activation, code, feedback_base, target).is_some();
    if !ready && mutator.jit.is_entered_here(code) {
        slot.back_jumps.set(1);
        if mutator.jit.tracer.traces(TraceCategory::Osr) {
            record_osr_refusal(mutator, activation, code, feedback_base, target);
        }
    }
    ready
}

/// Records why `activation`, running `code` against `feedback_base`, did
/// not switch into the body's machine code at the backward jump to
/// `target`: read after the decision from what `entry_of_frame` read, so
/// that the decision itself stays as it was untraced.
#[cold]
#[inline(never)]
fn record_osr_refusal(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    target: u32,
) {
    let reason = if !native_stack_has_room() {
        OsrRefusal::NativeStackFull
    } else if !mutator.heap.has_fault_room() {
        OsrRefusal::ActivationStackFull
    } else {
        match mutator.jit.installed(code) {
            None => OsrRefusal::NoMachineCode,
            Some(body) if body.feedback_base != feedback_base => OsrRefusal::OtherFeedbackBase,
            Some(body) => {
                // A twin refused for good refuses its body at once
                // (`refuse_for_its_twin`), traced as such, and frees the
                // code: no frame is refused for it here.
                if mutator.heap.activation_reified(activation).is_none() {
                    OsrRefusal::NoEntry
                } else if body.twin.is_none() {
                    OsrRefusal::TwinHeld
                } else {
                    OsrRefusal::NoEntry
                }
            }
        }
    };
    // A frame that can never switch tries once per wait: one line per
    // reason, not one per wait.
    if !mutator.jit.tracer.first_osr_refusal(code, target, reason) {
        return;
    }
    mutator.jit.tracer.record(Pending::about(
        TraceCategory::Osr,
        code,
        PendingKind::OsrRefused {
            loop_head: target,
            reason,
        },
    ));
}

/// The switch `back_edge_ready` answered for: runs `activation`'s
/// machine code from `target`, the loop's head, through its
/// program-counter map -- the twin's for a reified frame, as for a frame
/// returned to (`entry_of_frame`) -- since at a back edge baseline code
/// holds every value in the frame's words, which are already machine
/// code's. Counts nothing and compiles nothing but a twin. `None` when
/// the frame goes on interpreted at `target`: its body has no machine
/// code here it can enter.
///
/// First, the frame -- with the activations above a caller whose copy
/// inlined their bodies -- is switched into an optimized copy at the poll
/// of the loop's head where the copy's facts hold
/// (`switch_into_optimized`): the frame entered, and so the one that may
/// return, is the copy's then, the caller's or its own; `floor` is the
/// run's base, below which no frame is the run's to switch. A frame a trap
/// threw out of its copy is not switched (`held_out_of`); it goes on in
/// baseline code, where it spends the budget it waits for, and an arming it
/// takes from the row meanwhile is withheld until its stretch of machine
/// code ends (`withhold_until_the_stretch_ends`).
#[cold]
#[inline(never)]
pub(crate) fn at_back_edge(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    code: &Rc<CompiledCode>,
    register_base: RegisterBase,
    target: u32,
    floor: StackPosition,
) -> Option<Resumption> {
    // The jump took the safepoint instead, or `vm::after_safepoint` refused:
    // only the VM's thread sets these two.
    debug_assert_eq!(
        mutator.heap.debugger_bits() & (crate::heap::DEBUGGER_STEP | crate::heap::DEBUGGER_STOP),
        0,
        "internal: a frame enters no copy at a loop's head while the debugger waits for a push"
    );
    // `run_machine_code` would answer program counter 0 without room.
    if !mutator.jit.is_entered_here(code)
        || !has_room_to_enter(mutator, |counts| &mut counts.at_a_loop_head)
    {
        return None;
    }
    #[cfg(ns_jit)]
    if let Some(switched) = switched_into_optimized(mutator, activation, target, floor) {
        return Some(switched);
    }
    #[cfg(not(ns_jit))]
    let _ = floor;
    // `back_edge_ready` refuses a top-level activation's body before it
    // compiles it, and a body compiled at a push stays one no top-level
    // activation runs, as at `entered`.
    debug_assert!(
        !matches!(
            mutator.heap.activation_kind(activation),
            crate::types::ActivationKind::TopLevel
        ),
        "internal: machine code is entered for a top-level activation"
    );
    let feedback_base = mutator.heap.activation_feedback_base(activation);
    let Some(entry) = entry_of_frame(mutator, activation, code, feedback_base, target) else {
        if mutator.jit.tracer.traces(TraceCategory::Osr) {
            record_osr_refusal(mutator, activation, code, feedback_base, target);
        }
        return None;
    };
    #[cfg(all(test, ns_jit))]
    inlining_tests::record_resumption(mutator, activation, target, entry);
    mutator.jit.statistics.back_edge_switches += 1;
    if mutator.jit.tracer.traces(TraceCategory::Osr) {
        mutator.jit.tracer.osr_entered(code, target);
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Osr,
            code,
            PendingKind::OsrEntered { loop_head: target },
        ));
    }
    let end = mutator.heap.activation_stack_top();
    Some(run_machine_code(
        mutator,
        activation,
        register_base,
        FrameEntry::of_baseline(entry, end),
    ))
}

/// How many frames up the stack from a frame at a backward jump the
/// switch into optimized code looks for a copy whose poll at the loop's
/// head stands for the frames above it (`switch_into_optimized`): as far
/// as the recompilee walk goes, which decides the copies that inline them.
#[cfg(ns_jit)]
const SWITCH_SEARCH_LENGTH: usize = RECOMPILEE_SEARCH_LENGTH;

/// A switch into optimized code `switch_into_optimized` found the facts
/// for: the copy's frame, where it enters the copy -- the head's entry --
/// how many activations above it the copy inlined, and whether the frame
/// had its object already.
#[cfg(ns_jit)]
struct OptimizedSwitch {
    physical: ActivationReference,
    entry: FrameEntry,
    /// `FrameLayout::room` of the copy.
    room: u32,
    inlined: u16,
    reified: bool,
    /// The way entered.
    #[cfg(test)]
    way: optimizing::graph::SharingWay,
}

/// The installed copy of `activation`'s body for its key -- or the
/// body's one uncustomized copy where it has no key -- by its index in
/// `bodies`, with the copy.
#[cfg(ns_jit)]
fn copy_of_activation<'state>(
    state: &'state JitState,
    heap: &Heap<'_>,
    activation: ActivationReference,
) -> Option<(u32, &'state InstalledBody)> {
    let code = heap.activation_code(activation);
    let (index, body) = match activation_key(heap, &code, activation) {
        Some(key) => (code.jit.copy_row(key)?.body, state.copy_of(&code, key)?),
        None => (code.jit.optimized.get(), state.optimized(&code)?),
    };
    // A poll's facts name the copy's own body by nothing (`ScopeFact::runs`),
    // and two methods run on one receiver at one level have one key: a slot
    // that named another body's copy would have the frame switch into code
    // that is not its own, at exit status 0.
    debug_assert!(
        std::ptr::eq(body.code.as_ptr(), Rc::as_ptr(&code)),
        "internal: a body's slot names a copy of its own code"
    );
    Some((index, body))
}

/// The loop heads of the body `code_id` names, that of the innermost of the
/// scopes of a frame of `body`'s, a copy, that share their registers as
/// `sharing` says, innermost first, at which the copy has a poll that stands
/// for such a chain and takes frames at all, holding no eliminated block.
#[cfg(ns_jit)]
fn standing_polls<'body>(
    body: &'body InstalledBody,
    code_id: CodeId,
    sharing: &'body [SharingState],
) -> impl Iterator<Item = u32> {
    body.polls.iter().filter_map(move |poll| {
        let scopes = &poll.facts.scopes;
        let scope = scopes.first()?;
        let takes = || (scopes.iter().zip(sharing)).all(|(scope, sharing)| scope.takes(*sharing));
        (!poll.facts.refused && scopes.len() == sharing.len() && scope.runs(code_id) && takes())
            .then_some(scope.program_counter)
    })
}

/// The switch of `innermost`, interpreted at the backward jump to
/// `target`, into optimized code (`docs/design/execution.md`, "On-stack
/// replacement into optimized code"), made when `switch_into_optimized`
/// finds one: the activations the copy inlined taken out of the stack's
/// bookkeeping (`Heap::fold_inlined_scopes`),
/// and the copy's frame run from the head's entry. A refusal is traced
/// and counted in the profile, and the frame goes on as it would have,
/// into baseline code. Not a trap: nothing of the copy changes. One by its own
/// copy that another compile can answer is recorded (`note_refused_switch`),
/// and the frame tries again at a run-out of its body's budget
/// (`resumption_after_exit`).
#[cfg(ns_jit)]
fn switched_into_optimized(
    mutator: &mut Mutator<'_>,
    innermost: ActivationReference,
    target: u32,
    floor: StackPosition,
) -> Option<Resumption> {
    if !mutator.jit.switch_enabled {
        return None;
    }
    held::make_baseline_callers_readable(mutator, innermost, SWITCH_SEARCH_LENGTH);
    let switch = match switch_into_optimized(mutator, innermost, target, floor) {
        Ok(switch) => switch,
        Err(None) => return None,
        Err(Some(reason)) => {
            mutator.jit.statistics.optimized_switch_refusals += 1;
            note_refused_switch(mutator, innermost, target);
            let code = mutator.heap.activation_code(innermost);
            if mutator.jit.tracer.traces(TraceCategory::Osr) {
                mutator.jit.tracer.record(Pending::about(
                    TraceCategory::Osr,
                    &code,
                    PendingKind::OsrOptimizedRefused {
                        loop_head: target,
                        reason,
                    },
                ));
            }
            crate::trace_events::profile::count(
                mutator,
                crate::trace_events::ProfileKind::OptimizedSwitchRefused(reason),
                Some((code, target as usize)),
                None,
            );
            return None;
        }
    };
    let OptimizedSwitch {
        physical,
        entry,
        room,
        inlined,
        reified,
        #[cfg(test)]
        way,
    } = switch;
    // The copy's frame takes in callers that stood in baseline code, which
    // are the interpreter's for it.
    let (physical, innermost) = if mutator.jit.held.is_empty() {
        (physical, innermost)
    } else {
        let frame = Heap::physical_frame_of(physical);
        held::make_all_interpreted_down_to(mutator, frame);
        let heap = &mutator.heap;
        let innermost = Heap::physical_frame_of(innermost);
        (
            heap.machine_activation_at(frame),
            heap.machine_activation_at(innermost),
        )
    };
    if mutator.jit.tracer.traces(TraceCategory::Osr) {
        let code = mutator.heap.activation_code(innermost);
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Osr,
            &code,
            PendingKind::OsrOptimizedEntered {
                loop_head: target,
                folded: inlined,
            },
        ));
    }
    #[cfg(test)]
    inlining_tests::record_optimized_switch(mutator, (innermost, physical), inlined, way);
    // The frame runs its body's baseline code no longer, so that the wait its
    // run-out was given (`rearm_for_switch`) is no retry's: the next run-out is
    // another frame's, perhaps of a key that has its own copy to ask for, which
    // the stress mode asks for at once.
    if mutator.stress.optimize_early.is_on() {
        let code = mutator.heap.activation_code(innermost);
        rearm_without_switch(mutator, &code);
    }
    // A caller that stopped at its send in baseline code is the copy's
    // frame now: no return goes back to it.
    if mutator.heap.activation_is_compiled(physical) {
        mutator.heap.clear_compiled(physical);
    }
    #[cfg(debug_assertions)]
    check_none_taken_in_is_waited_for(mutator, innermost, physical);
    let registers = mutator.heap.activation_register_base(physical);
    let registers = Heap::register_base_position(registers);
    let end = (mutator.heap).copy_frames_beyond(registers, innermost, room);
    mutator.heap.fold_inlined_scopes(physical, inlined);
    let statistics = &mut mutator.jit.statistics;
    statistics.optimized_switches += 1;
    if inlined > 0 {
        statistics.optimized_switches_folding += 1;
    }
    if reified {
        statistics.optimized_switches_reified += 1;
    }
    let register_base = mutator.heap.activation_register_base(physical);
    let entry = FrameEntry { end, ..entry };
    // `at_back_edge` and `switch_refusal` found both stacks' room, and the
    // frame cannot start over at its first instruction, as
    // `run_machine_code` starts one without room.
    let resumption = enter_machine_code(mutator, physical, register_base, entry);
    if inlined > 0 && matches!(resumption, Resumption::Returned { .. }) {
        mutator.jit.statistics.folding_entries_returned += 1;
    }
    Some(resumption)
}

/// What a debugger waits for in a frame it waits for by a slot it patched in the
/// frame's body, and no copy holds a patched body. So none of the activations
/// from `innermost` down to `physical`, which a frame of a copy takes in, is
/// waited for, and no name of a step's changes with the switch. One that is
/// named all the same has the place of a frame that left while the step still
/// named it.
#[cfg(all(ns_jit, debug_assertions))]
fn check_none_taken_in_is_waited_for(
    mutator: &Mutator<'_>,
    innermost: ActivationReference,
    physical: ActivationReference,
) {
    use crate::debugger::stepping::Holder;
    let holders = mutator.breakpoints.one_shot_holders();
    let mut inlined = innermost;
    loop {
        let named = Holder::running(inlined);
        assert!(
            !holders.iter().any(|holder| holder.same_frame(named)),
            "internal: a copy takes in a frame a one-shot waits for"
        );
        if inlined.names(physical) {
            break;
        }
        let Some(below) = ScopeCursor::standing(inlined).below(&mutator.heap) else {
            unreachable!("internal: the copy's frame is one of those on the stack");
        };
        inlined = below.standing_activation();
    }
}

/// Where `innermost`, interpreted at the backward jump to `target`, enters
/// optimized code: the entry at that loop's head of the copy of its own
/// frame or of a caller's -- `SWITCH_SEARCH_LENGTH` frames at most, none
/// below `floor`, the outermost whose facts hold preferred, since its
/// copy takes the most of the stack in -- whose scopes the frames between
/// stand for, every fact of the poll's (`metadata::EntryFacts`) checked
/// against them (`switch_refusal`). A reified frame enters its own copy
/// alone, whether that tests for the frame's object or not, and is the last
/// frame searched: a longer chain would hold it among the inlined
/// scopes. The head's entry brings what the code reads from the head on
/// from the very words checked, each phi's from its own register's, so that
/// the code computes what the interpreter would. `Err(None)` where no frame has a
/// copy with a poll at the head of `innermost`'s body but for the frame
/// itself, `Err(Some)` with the first fact the innermost candidate did
/// not hold otherwise.
#[cfg(ns_jit)]
fn switch_into_optimized(
    mutator: &Mutator<'_>,
    innermost: ActivationReference,
    target: u32,
    floor: StackPosition,
) -> Result<OptimizedSwitch, Option<OptimizedSwitchRefusal>> {
    let heap = &mutator.heap;
    let code_id = heap.activation_code_id(innermost);
    let mut chain = vec![innermost];
    let mut found = None;
    let mut refusal = None;
    loop {
        let physical = *chain.last().expect("internal: the chain holds the frame");
        if !heap.lies_above(physical, floor) {
            break;
        }
        let reified = heap.activation_reified(physical).is_some();
        // A copy a trap threw the frame out of is none it tries, and no
        // refusal: the frame looks for another as though it had none.
        let copy = copy_of_activation(&mutator.jit, heap, physical)
            .map(|(_, copy)| copy)
            .filter(|copy| !held_out_of(heap, physical, copy));
        if let Some(body) = copy {
            // A poll's head is an instruction of the looping scope's own,
            // its first included -- which neither lowering makes a loop's
            // head, but a body an image carries may: a backward jump to a
            // scope's first instruction stands past the inlined scope's
            // entry, which a poll describes at the sender's send
            // (`liveness::point_of`; `docs/design/execution.md`, "On-stack
            // replacement into optimized code").
            let standing =
                body.polls.iter().filter(|poll| {
                    poll.facts.scopes.len() == chain.len()
                        && poll.facts.scopes.first().is_some_and(|scope| {
                            scope.runs(code_id) && scope.program_counter == target
                        })
                });
            let mut first_refusal = None;
            let mut entry = None;
            for poll in standing {
                match switch_refusal(mutator, body, poll, &chain) {
                    None => {
                        entry = Some(poll);
                        break;
                    }
                    // What the way for the frame lacks says more than that
                    // another is none.
                    Some(reason) => {
                        first_refusal = first_refusal
                            .filter(|first| *first != OptimizedSwitchRefusal::RegistersRetained)
                            .or(Some(reason));
                    }
                }
            }
            match entry {
                Some(poll) => {
                    let base = mutator.heap.activation_register_base(physical);
                    let end = Heap::register_base_position(base).register(body.layout.extent);
                    found = Some(OptimizedSwitch {
                        physical,
                        entry: FrameEntry {
                            entry: CodeOffset(body.start + poll.entry),
                            end,
                            layout: body.layout,
                        },
                        room: body.layout.room(),
                        inlined: u16::try_from(chain.len() - 1)
                            .expect("internal: the search is bounded"),
                        reified,
                        #[cfg(test)]
                        way: poll.facts.scopes[0].way,
                    });
                }
                None if refusal.is_none() => {
                    // The frame's own copy without a poll at its head is
                    // a refusal; a caller's, which need not inline the
                    // frame's body at all, is not.
                    refusal = first_refusal
                        .or((chain.len() == 1).then_some(OptimizedSwitchRefusal::NoPoll));
                }
                None => {}
            }
        }
        if reified || chain.len() > SWITCH_SEARCH_LENGTH {
            break;
        }
        match held::below_unless_held(mutator, physical) {
            Some(sender) => chain.push(sender.standing_activation()),
            None => break,
        }
    }
    found.ok_or(refusal)
}

/// The first fact of `poll`'s, of the copy `body`, that `chain` -- the frame at
/// the backward jump to the poll's loop head first, the copy's frame last --
/// does not hold, or `None` where it holds every one: each activation the scope
/// the poll stops in, at its instruction, its registers where the copy lays the
/// scope, its feedback base the one its body was compiled against and, but for
/// the copy's own, delivering to the next as an inlined scope's return does;
/// none reified but the copy's own frame; marked to retain its registers only
/// where the scope's code decides the mark, and, holding a block that reads
/// them, only where the copy shares them with it and tests for the frame's
/// object at its returns; its receiver's and its entered application and its
/// current class those the copy was compiled for; every word of a value the
/// copy took to be of a kind, a `Float` it decodes, a constant or another
/// word's, so; and the room the copy's frame needs.
#[cfg(ns_jit)]
fn switch_refusal<'gc>(
    mutator: &Mutator<'gc>,
    body: &InstalledBody,
    poll: &optimizing::emit::PollEntry,
    chain: &[ActivationReference],
) -> Option<OptimizedSwitchRefusal> {
    let heap = &mutator.heap;
    let facts = &*poll.facts;
    if facts.refused {
        return Some(OptimizedSwitchRefusal::EliminatedBlock);
    }
    // `None` says that the frame enters, so whatever is missing here is an
    // error, never a `?`.
    let Some((&physical, inner)) = chain.split_last() else {
        unreachable!("internal: the frame at the backward jump is in its own chain");
    };
    let Ok(inlined) = u16::try_from(inner.len()) else {
        unreachable!("internal: the search is bounded");
    };
    // An inlined scope's frame is never reified in optimized code. The copy's
    // own ends its object at the copy's returns, or in the run loop past them
    // where the copy tests for none: too late for one whose registers a block
    // still reads.
    let reified = heap.activation_reified(physical).is_some();
    if inner
        .iter()
        .any(|activation| heap.activation_reified(*activation).is_some())
        || (reified && !body.reifies && held::keeps_registers(mutator, physical))
    {
        return Some(OptimizedSwitchRefusal::FrameReified);
    }
    // A frame a block shares its registers with goes on only where the code
    // keeps those in their words (`SharingWay::takes`): a block may read and
    // write them while the copy runs, and only the copy's own return can keep
    // them for it past that.
    if chain
        .iter()
        .zip(&facts.scopes)
        .any(|(activation, scope)| !scope.takes(sharing_of(mutator, *activation)))
        || (reified && !body.takes_reified(held::keeps_registers(mutator, physical)))
    {
        return Some(OptimizedSwitchRefusal::RegistersRetained);
    }
    if heap.activation_feedback_base(physical) != body.feedback_base {
        return Some(OptimizedSwitchRefusal::FeedbackBase);
    }
    let physical_base = heap.activation_register_base(physical);
    let physical_position = Heap::register_base_position(physical_base);
    for (index, (activation, scope)) in chain.iter().zip(&facts.scopes).enumerate() {
        let own = index + 1 == chain.len();
        let feedback_base = if own {
            body.feedback_base
        } else {
            let Some(inlined) = body
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.scopes[scope.scope.0 as usize].as_ref())
            else {
                unreachable!("internal: a poll stops in scopes its copy describes");
            };
            inlined.feedback_base.get()
        };
        let at_scope = scope.runs(heap.activation_code_id(*activation))
            && (index == 0
                || heap.activation_program_counter(*activation) == scope.program_counter as usize)
            && Heap::register_base_position(heap.activation_register_base(*activation))
                == physical_position.register(u32::from(scope.offset))
            && heap.activation_feedback_base(*activation) == feedback_base
            && (own
                || (heap.activation_delivers(*activation)
                    && !heap.activation_runs_a_block(*activation)));
        if !at_scope {
            return Some(OptimizedSwitchRefusal::ScopeChain);
        }
        let (receiver, current_class) = heap.activation_receiver_and_current_class(*activation);
        let application = |class: Option<ClassReference<'gc>>| {
            class.and_then(|class| heap.class_application_index(class))
        };
        let receiver_holds = scope
            .receiver
            .is_none_or(|expected| application(Some(mutator.class_of(receiver))) == Some(expected));
        let entered_holds = scope
            .entered
            .is_none_or(|expected| application(current_class) == Some(expected));
        let class_holds = own
            || scope.class.is_none_or(|recipe| {
                recipe_class(mutator, recipe, receiver, chain, &facts.scopes)
                    .is_some_and(|class| current_class.is_some_and(|current| current.same(class)))
            });
        if !(receiver_holds && entered_holds && class_holds) {
            return Some(OptimizedSwitchRefusal::ReceiverClass);
        }
    }
    // The words of the frames that enter are copied past the room the copy's
    // needs, and read from there (`optimizing::metadata::head_restores`).
    let room = body.layout.room() + heap.words_through(physical_position, chain[0]);
    if !heap.machine_frame_fits_without(physical_position, (body.deepest_chain, room), inlined) {
        return Some(OptimizedSwitchRefusal::NoRoom);
    }
    failed_words(mutator, facts, chain)
        .next()
        .map(|failed| failed.reason)
}

/// A word of a frame at a loop's head that does not hold what the copy takes it
/// for: its register, why, and what it holds.
#[cfg(ns_jit)]
#[derive(Debug, PartialEq, Eq)]
struct FailedWord {
    register: optimizing::metadata::ScopeRegister,
    reason: OptimizedSwitchRefusal,
    arrived: Arrived,
}

/// The words of the frames of `chain` that fail one of `facts`, which name the
/// chain's scopes. One look at each fact.
#[cfg(ns_jit)]
fn failed_words<'mutator>(
    mutator: &'mutator Mutator<'_>,
    facts: &'mutator optimizing::metadata::EntryFacts,
    chain: &'mutator [ActivationReference],
) -> impl Iterator<Item = FailedWord> + 'mutator {
    let heap = &mutator.heap;
    failed_facts(
        &facts.words,
        move |fact| {
            let activation = chain[usize::from(fact.register.scope)];
            let base = heap.activation_register_base(activation);
            let bits = heap.frame_word_bits(base, fact.register.register);
            debug_assert_ne!(
                bits,
                crate::heap::Word::DEAD_REGISTER_BITS,
                "internal: {:?} is a register the frame needs",
                fact.register
            );
            bits
        },
        |bits| heap.word_float(bits),
    )
}

/// The facts of `facts` that fail, where `held` answers the word of a fact's
/// register and `float` the double of a `Float`'s word.
///
/// The facts of one value lie one after another (`metadata::entry_facts`). The
/// first of its registers is held to what the value is, and every later one to
/// that word.
///
/// A register held to the word of another that failed fails with it, though the
/// two words may still be one, so that registers that turned together are not
/// named one a refusal. It comes after that one, so that the first word that
/// fails, and whether one does, is what the facts say.
#[cfg(ns_jit)]
fn failed_facts<'facts>(
    facts: &'facts [optimizing::metadata::WordFact],
    held: impl Fn(&optimizing::metadata::WordFact) -> u64 + 'facts,
    float: impl Fn(u64) -> Option<f64> + 'facts,
) -> impl Iterator<Item = FailedWord> + 'facts {
    use crate::heap::Immediate;
    use optimizing::metadata::Holds;

    let is_boolean = |bits: u64| {
        bits == Immediate::boolean(true).bits() || bits == Immediate::boolean(false).bits()
    };
    // What the value at hand is, and the word that stands for it with whether
    // that one failed.
    let mut value = Holds::Any;
    let mut standing: Option<(u64, bool)> = None;
    facts.iter().filter_map(move |fact| {
        if fact.holds != Holds::SameValue {
            value = fact.holds;
            standing = None;
        }
        let bits = held(fact);
        let (holds, reason) = match (standing, value) {
            // Two boxes of one double are one value, which an exit may have
            // boxed twice (`r[vm.machine.float-shadow]`).
            (Some((other, failed)), _) => {
                let same_float = || {
                    float(bits).is_some_and(|number| {
                        float(other).is_some_and(|other| other.to_bits() == number.to_bits())
                    })
                };
                (
                    !failed && (bits == other || same_float()),
                    OptimizedSwitchRefusal::SharedValue,
                )
            }
            (None, Holds::Any) => (true, OptimizedSwitchRefusal::ValueKind),
            (None, Holds::SmallInteger) => (
                Immediate::is_small_integer_word(bits),
                OptimizedSwitchRefusal::ValueKind,
            ),
            (None, Holds::Boolean) => (is_boolean(bits), OptimizedSwitchRefusal::ValueKind),
            (None, Holds::Float) => (float(bits).is_some(), OptimizedSwitchRefusal::ValueKind),
            (None, Holds::Word(expected)) => (bits == expected, OptimizedSwitchRefusal::Constant),
            (None, Holds::SameValue) => {
                unreachable!("internal: a value's first fact says what it is")
            }
        };
        standing.get_or_insert((bits, !holds));
        if holds {
            return None;
        }
        Some(FailedWord {
            register: fact.register,
            reason,
            arrived: if Immediate::is_small_integer_word(bits) {
                Arrived::SmallInteger
            } else if is_boolean(bits) {
                Arrived::Boolean
            } else if float(bits).is_some() {
                Arrived::Float
            } else {
                Arrived::Any
            },
        })
    })
}

/// The current class `recipe` finds for an inlined scope whose activation
/// holds `receiver`, as the poll's exit computes it for the scope's header
/// (`materialize::scope_class`): from the receiver, or from the current
/// class of the activation of a scope further out on `chain`, whose scope
/// `scopes` names at the same index. `None` where a step finds no class.
#[cfg(ns_jit)]
fn recipe_class<'gc>(
    mutator: &Mutator<'gc>,
    recipe: optimizing::graph::ClassRecipe,
    receiver: Value<'gc>,
    chain: &[ActivationReference],
    scopes: &[optimizing::metadata::ScopeFact],
) -> Option<ClassReference<'gc>> {
    let start = match recipe.from {
        None => receiver,
        Some(source) => {
            let index = scopes.iter().position(|scope| scope.scope == source)?;
            let (_, class) = mutator
                .heap
                .activation_receiver_and_current_class(*chain.get(index)?);
            Value::object(class?)
        }
    };
    let mut class = match recipe.start {
        optimizing::graph::ClassStart::ClassOf => mutator.class_of(start),
        optimizing::graph::ClassStart::Class => start.as_object()?,
    };
    for _ in 0..recipe.steps {
        class = mutator.heap.class_superclass(class)?;
    }
    Some(class)
}

/// Runs the machine code at `entry` on `activation`'s frame, whose
/// registers start at `register_base` and which reaches as far as the entry
/// says, and answers where the interpreter goes on: at 0, running nothing,
/// when either stack lacks the room machine code needs of it
/// (`stacks_have_room`).
///
/// # Panics
///
/// On a debug build's read of a dead register, with the interpreter's own
/// refusal of one (`Heap::refuse_dead_register`).
#[cfg(ns_jit)]
fn run_machine_code(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    entry: FrameEntry,
) -> Resumption {
    if !has_room_to_enter(mutator, |counts| &mut counts.at_a_push) {
        return Resumption::Interpreted {
            activation,
            program_counter: 0,
        };
    }
    enter_machine_code(mutator, activation, register_base, entry)
}

/// `run_machine_code` once both stacks' room is known.
#[cfg(ns_jit)]
fn enter_machine_code(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    register_base: RegisterBase,
    FrameEntry { entry, end, layout }: FrameEntry,
) -> Resumption {
    let Some(zone) = mutator.jit.zone.as_ref() else {
        panic!("internal: machine code is entered without a zone");
    };
    // The zone is held apart from the mutator, which `enter` lends to the
    // code as its context.
    let code = Rc::clone(zone.writer.zone());
    let entry_stub = zone.entry_stub;
    let return_address = mutator.heap.machine_return_address_place(activation);
    let block = prepared_block(
        mutator,
        Heap::register_base_position(register_base),
        code.executable_address(entry) as u64,
        (mutator.heap.last_word_address(end), return_address),
    );
    mutator.jit.statistics.machine_entries += 1;
    forget_last_exit(mutator);
    #[cfg(debug_assertions)]
    mutator.jit.verify_no_record();
    mutator.heap.note_entered_frame(activation);
    if layout.kept != HeaderWords::ALL {
        (mutator.heap).take_over(activation, layout.kept, layout.holds_every_variable);
    }
    let kind = enter_block(mutator, &code, entry_stub, &block);
    left_a_push(mutator, activation, &block, kind)
}

#[cfg(all(ns_jit, debug_assertions))]
impl JitState {
    /// A debug build's check at every entry into machine code that whoever an
    /// exit noted something for has taken it: each names a frame by where it
    /// lies, and another may lie there once code runs again. What the run loop
    /// may leave untaken `forget_last_exit` drops.
    fn verify_last_exit_served(&self) {
        assert!(
            self.to_hold.is_none(),
            "internal: the frames an exit left standing are held before the next entry"
        );
        assert!(
            self.interpreted_callee.is_none(),
            "internal: a callee pushed for the interpreter runs before the next entry"
        );
        assert!(
            self.unwind.is_none(),
            "internal: a row's unwind is carried on before the next entry"
        );
        assert!(
            self.trapped_out.is_empty(),
            "internal: the frames a trap threw out are marked before the next entry"
        );
    }

    /// A debug build's check that a stretch the run loop is about to begin
    /// finds no record of a frame: each is of one that stands, and none of this
    /// stretch does (`r[vm.machine.leaving-frames]`).
    fn verify_no_record(&self) {
        assert!(
            self.leaving.is_empty(),
            "internal: a new stretch of machine code finds no record of a frame"
        );
    }
}

/// Forgets what the last exit left behind, before machine code runs again.
#[cfg(ns_jit)]
fn forget_last_exit(mutator: &mut Mutator<'_>) {
    mutator.jit.walked = None;
    mutator.jit.walked_in = None;
    mutator.jit.exited_physical = None;
    mutator.jit.refused_for_an_uncompiled_callee = false;
    mutator.jit.cut_declined_for_the_debugger = false;
}

/// What the run loop goes on with once the stretch of machine code entered
/// at `activation` left with `kind`: with its return, with the safepoint its
/// frames stand through, or where its exit left it.
#[cfg(ns_jit)]
fn left_a_push(
    mutator: &mut Mutator<'_>,
    activation: ActivationReference,
    block: &EntryBlock,
    kind: u64,
) -> Resumption {
    use stubs::{BlockWord, ExitKind};

    // A return first: the frame the run loop entered returned, so no frame
    // was materialized, none goes on interpreted and nothing exited.
    if kind == ExitKind::Returned as u64 {
        mutator.heap.end_taken_over(activation);
        return Resumption::Returned {
            value: block.get(BlockWord::ExitProgramCounter.index()),
        };
    }
    if mutator.jit.standing.is_some() {
        return standing::left_standing(mutator, standing::EnteredBy::APush(activation));
    }
    if kind == ExitKind::CallInterpreted as u64 {
        return interpreted_calls::pushed(mutator, standing::EnteredBy::APush(activation));
    }
    if kind == ExitKind::Unwinds as u64 {
        return operations::left_for_the_unwind(mutator, standing::EnteredBy::APush(activation));
    }
    if !held::hold(mutator, standing::EnteredBy::APush(activation)) {
        mutator.jit.forget_leaving_frames();
        mutator.heap.forget_entered_frame();
        // The frame returns into the interpreter from here on: no address
        // into the zone stays in it
        // (`r[vm.machine.no-return-address-at-safepoint]`).
        mutator.heap.clear_return_address(activation);
    }
    // The innermost frame the exit materialized, or the entry's when no
    // compiled frame lay above it.
    let (innermost, left) = match mutator.jit.take_walked() {
        Some(walked) => walked,
        // The entry's own frame exited, in the code the exit names --
        // inside an inlined scope of it, whose scopes the exit leaves it
        // standing for.
        None => {
            let left = mutator.jit.exited_body(block);
            let innermost = materialize::materialize_at_entry(mutator, activation, kind);
            #[cfg(debug_assertions)]
            assert!(
                !mutator.heap.is_taken_over(activation),
                "internal: the entry's frame that left its code has its header again"
            );
            (innermost.unwrap_or(activation), left)
        }
    };
    resumption_after_exit(mutator, block, kind, innermost, left)
}

/// What an interpreter's send answers once it called a compiled
/// callee's machine code (`called`).
pub(crate) enum Called {
    /// Nothing ran: the body has no machine code in this zone for the
    /// step's feedback base, a stack has too little room, or the
    /// callee's prologue refused the call before it wrote anything -- at
    /// the depth limit's bound, past the stack's room, or with a safepoint
    /// requested. The interpreter pushes the callee as it pushes a body
    /// without machine code, and so raises the overflow, grows the stack
    /// or takes the safepoint.
    Refused,
    /// The callee returned the value whose word this is, for the send's
    /// destination.
    Returned { value: u64 },
    /// Machine code exited above the interpreted sender: the run loop goes
    /// on at the innermost frame the exit materialized, interpreted or at
    /// a safepoint; never `Resumption::Returned`.
    Stopped(Resumption),
}

/// An interpreter's send of `sender`, whose registers start at
/// `register_base`, decided to activate `code`'s method on `receiver`
/// with `defining_class` as its current class, the arguments in the
/// send's slots from register `argument_base`, at `feedback_base`: calls
/// the body's machine entry through the call stub, as a compiled send
/// calls it, when it has machine code in this zone compiled against
/// `feedback_base` and both stacks have room
/// (`docs/design/execution.md`, "The entry at a send"). The callee's
/// prologue checks and counts the push and writes the frame as a
/// compiled call's callee does, so no frame is pushed here, and none is
/// popped once it returns. Out of line, so that the run loop pays only
/// the test of the slot (`JitSlot::is_compiled`) on a send.
///
/// # Panics
///
/// On a debug build's read of a dead register, as `run_machine_code`.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "what the interpreter's push takes, as the send decided it, apart"
)]
pub(crate) fn called<'gc>(
    mutator: &mut Mutator<'gc>,
    sender: ActivationReference,
    register_base: RegisterBase,
    argument_base: u16,
    receiver: Value<'gc>,
    defining_class: ClassReference<'gc>,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
) -> Called {
    // A body with a customized copy is called at its dispatching entry,
    // whose rows find the receiver's copy in machine code, as a `super` or
    // private lexical site's cell does: the key's lookups on this side
    // took 1.4% of CD's samples, on its interpreted sends alone. A body
    // with more copies than its rows hold takes the lookup, which reaches
    // every copy, and a body with none enters its code without a key.
    let machine_entry = called_dispatching_entry(&mutator.jit, code, feedback_base).or_else(|| {
        let key = entry_key(&mutator.heap, code, receiver, Some(defining_class));
        machine_entry_address(&mutator.jit, code, feedback_base, key)
    });
    let Some(machine_entry) = machine_entry else {
        return Called::Refused;
    };
    if !has_room_to_enter(mutator, |counts| &mut counts.by_a_call) {
        return Called::Refused;
    }
    mutator.heap.hand_machine_callee(receiver, defining_class);
    let called = call_through(
        mutator,
        |zone| zone.call_stub,
        sender,
        register_base,
        (argument_base, code.argument_count),
        machine_entry,
        true,
    );
    if matches!(called, Called::Returned { .. }) {
        mutator.jit.count_returned(|counts| &mut counts.by_a_call);
    }
    called
}

/// An interpreter's send of `sender`, whose registers start at
/// `register_base`, decided to activate `closure`, whose body is `code`,
/// on its arguments in the send's slots from register `argument_base`, at
/// the closure's `feedback_base`, counted against the depth limit or
/// exempt as `counted` says, as `Mutator::push_step`'s `Step::Block` arm
/// decides it: calls the block's machine entry through the closure call
/// stub, as a closure stub calls it from machine code, when it has machine
/// code in this zone compiled against `feedback_base` and both stacks
/// have room (`docs/design/execution.md`, "Stage 4: closures, non-local
/// return, allocation and the barrier"). The block's prologue checks the
/// push and counts it as a method's does, so an exempt activation's count
/// is taken off first and given back once nothing stands in its place --
/// at its return and at a refusal -- while one an exit materialized stays
/// on the stack exempt, as its flags word says, and its pop takes nothing
/// off. Out of line, as `called` is.
///
/// # Panics
///
/// On a debug build's read of a dead register, as `run_machine_code`.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "what the interpreter's push takes, as the send decided it, apart"
)]
pub(crate) fn called_closure<'gc>(
    mutator: &mut Mutator<'gc>,
    sender: ActivationReference,
    register_base: RegisterBase,
    argument_base: u16,
    closure: crate::heap::ObjectReference<'gc>,
    code: &Rc<CompiledCode>,
    feedback_base: FeedbackBase,
    counted: bool,
) -> Called {
    let Some(machine_entry) = machine_entry_address(&mutator.jit, code, feedback_base, None) else {
        return Called::Refused;
    };
    if !has_room_to_enter(mutator, |counts| &mut counts.by_a_closure_call) {
        return Called::Refused;
    }
    let Some(captured) = mutator.heap.closure_captured_frame(closure) else {
        unreachable!("internal: a block step is decided only for a closure that captured a frame");
    };
    // No row to note: the send calls only a block whose row names its
    // machine code already (`Heap::closure_has_machine_entry`).
    let receiver = mutator.heap.frame_receiver(captured);
    let current_class = mutator.heap.frame_current_class(captured);
    mutator
        .heap
        .hand_machine_closure(receiver, current_class, closure, counted);
    if !counted {
        mutator.heap.adjust_counted_depth(-1);
    }
    let called = call_through(
        mutator,
        |zone| zone.closure_call_stub,
        sender,
        register_base,
        (argument_base, code.argument_count),
        machine_entry,
        counted,
    );
    if matches!(called, Called::Returned { .. }) {
        mutator
            .jit
            .count_returned(|counts| &mut counts.by_a_closure_call);
    }
    if !counted && !matches!(called, Called::Stopped(_)) {
        mutator.heap.adjust_counted_depth(1);
    }
    called
}

/// The call `called` and `called_closure` make, once the callee's machine
/// entry is known and what its prologue is handed lies in the machine
/// words: through the stub `stub` picks, its walk seeded with the sender,
/// whose send's callee lies on its slots from register `argument_base`,
/// as many as the callee takes (`slots`). `counted` says whether the
/// activation counts against the depth limit, for whoever settles its count
/// after its frames stood.
#[cfg(ns_jit)]
fn call_through(
    mutator: &mut Mutator<'_>,
    stub: impl FnOnce(&Zone) -> CodeOffset,
    sender: ActivationReference,
    register_base: RegisterBase,
    (argument_base, slots): (u16, u16),
    machine_entry: u64,
    counted: bool,
) -> Called {
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: a body has machine code only in a zone");
    };
    let zone_code = Rc::clone(zone.writer.zone());
    let call_stub = stub(zone);
    let callee = Heap::register_base_position(register_base).register(u32::from(argument_base));
    mutator
        .jit
        .walk
        .seed_call(Heap::physical_frame_of(sender), callee);
    // The call writes the callee's return address, past its last argument.
    let place = callee.register(u32::from(slots));
    let block = prepared_block(
        mutator,
        callee,
        machine_entry,
        (
            mutator.heap.last_word_address(place),
            mutator.heap.machine_address_of(place),
        ),
    );
    mutator.jit.statistics.called_entries += 1;
    forget_last_exit(mutator);
    #[cfg(debug_assertions)]
    mutator.jit.verify_no_record();
    let kind = enter_block(mutator, &zone_code, call_stub, &block);
    left_a_call(mutator, sender, &block, kind, counted)
}

/// What `sender`'s send goes on with once the stretch of machine code its
/// call entered left with `kind` (`left_a_push`).
#[cfg(ns_jit)]
fn left_a_call(
    mutator: &mut Mutator<'_>,
    sender: ActivationReference,
    block: &EntryBlock,
    kind: u64,
    counted: bool,
) -> Called {
    use stubs::{BlockWord, ExitKind};

    if kind == ExitKind::Returned as u64 {
        // No exit took the seed.
        mutator.jit.walk.clear();
        return Called::Returned {
            value: block.get(BlockWord::ExitProgramCounter.index()),
        };
    }
    if mutator.jit.standing.is_some() {
        let entered = standing::EnteredBy::ACall { sender, counted };
        return Called::Stopped(standing::left_standing(mutator, entered));
    }
    if kind == ExitKind::CallInterpreted as u64 {
        // No walk took the seed.
        mutator.jit.walk.clear();
        let entered = standing::EnteredBy::ACall { sender, counted };
        return Called::Stopped(interpreted_calls::pushed(mutator, entered));
    }
    if kind == ExitKind::Unwinds as u64 {
        // No walk took the seed.
        mutator.jit.walk.clear();
        let entered = standing::EnteredBy::ACall { sender, counted };
        return Called::Stopped(operations::left_for_the_unwind(mutator, entered));
    }
    if !held::hold(mutator, standing::EnteredBy::ACall { sender, counted }) {
        mutator.jit.forget_leaving_frames();
    }
    let Some((innermost, left)) = mutator.jit.take_walked() else {
        unreachable!("internal: an exit of a called body materializes its innermost frame");
    };
    // A refused call that left the sender the innermost was refused by the
    // callee's own prologue: the interpreter pushes the callee rather than
    // run the send again, which would only call it again.
    if kind == ExitKind::PushRefused as u64
        && Heap::physical_frame_of(innermost) == Heap::physical_frame_of(sender)
    {
        // An exit all the same, which `resumption_after_exit` would have
        // counted.
        mutator.jit.statistics.exits += 1;
        mutator.jit.statistics.pushes_refused += 1;
        if mutator.jit.profile.is_some() {
            profile_refused_call(mutator, sender);
        }
        return Called::Refused;
    }
    Called::Stopped(resumption_after_exit(mutator, block, kind, innermost, left))
}

#[cfg(not(ns_jit))]
#[expect(
    clippy::too_many_arguments,
    reason = "what the interpreter's push takes, as the send decided it, apart"
)]
pub(crate) fn called<'gc>(
    _mutator: &mut Mutator<'gc>,
    _sender: ActivationReference,
    _register_base: RegisterBase,
    _argument_base: u16,
    _receiver: Value<'gc>,
    _defining_class: ClassReference<'gc>,
    _code: &Rc<CompiledCode>,
    _feedback_base: FeedbackBase,
) -> Called {
    unreachable!("internal: no body has machine code without a JIT")
}

#[cfg(not(ns_jit))]
#[expect(
    clippy::too_many_arguments,
    reason = "what the interpreter's push takes, as the send decided it, apart"
)]
pub(crate) fn called_closure<'gc>(
    _mutator: &mut Mutator<'gc>,
    _sender: ActivationReference,
    _register_base: RegisterBase,
    _argument_base: u16,
    _closure: crate::heap::ObjectReference<'gc>,
    _code: &Rc<CompiledCode>,
    _feedback_base: FeedbackBase,
    _counted: bool,
) -> Called {
    unreachable!("internal: no body has machine code without a JIT")
}

/// Records where the block body `code`, whose id is `id`, enters machine
/// code -- its optimized code once it has some (`JitState::entered_body`)
/// -- in the machine entry table the closure stubs read
/// (`heap/machine_entries.rs`), when it has machine code in this zone:
/// asked wherever the interpreter pushes a block -- `entered`, which
/// compiles it -- so that a body compiled, or a code id minted again after
/// a full collection freed it, is found by the closure stubs, and by an
/// interpreter's `value` send (`Mutator::enter_sent`), from the next call
/// on. A body compiled against no feedback base is left out: a closure
/// that has none is given its own at its first activation, which only the
/// interpreter's push does.
///
/// A row once written names its body until something clears it -- the
/// free of its id, the body's abandonment, the zone's replacement, a
/// switch of the JIT on or off, the install of its optimized code, which
/// writes it afresh -- so a row the table records is current, and a push of a block whose row is
/// recorded costs the test of a bit (`Heap::machine_entry_recorded`): the
/// body's lookup and the row's comparison cost every push of a block in
/// a run of closures a percent and more. A debug build compares the row
/// all the same (`Heap::record_machine_entry`).
#[cfg(ns_jit)]
pub(crate) fn note_block_entry(mutator: &mut Mutator<'_>, id: CodeId, code: &CompiledCode) {
    let recorded = mutator.heap.machine_entry_recorded(id);
    if !cfg!(debug_assertions) && recorded {
        return;
    }
    let Some(body) = mutator.jit.entered_body(code, None) else {
        return;
    };
    if body.feedback_base == FeedbackBase::NOT_ASSIGNED {
        return;
    }
    // A row written to name the body raises its usage, as a cell does
    // (`cell_entry`); a debug build's comparison of a recorded row writes
    // nothing, and raises nothing, so that both builds free alike.
    if !recorded {
        body.note_linked();
    }
    let (start, feedback_base) = (body.start, body.feedback_base);
    let Some(zone) = mutator.jit.zone.as_ref() else {
        return;
    };
    let entry = zone.writer.zone().executable_address(CodeOffset(start)) as u64;
    mutator
        .heap
        .record_machine_entry(id, entry, feedback_base, code.argument_count);
}

/// What the entry block's `RegisterBase` holds for a frame whose register 0
/// lies at `register_base`, from which the entry stub finds its address.
#[cfg(ns_jit)]
fn register_base_word(register_base: StackPosition) -> u64 {
    register_base.as_machine_words()
}

/// The entry block for an entry into the frame whose registers start at
/// `register_base`, at `machine_entry`, machine code's stack pointer to
/// begin at `stack_pointer` and the frame's return address to lie at
/// `return_address`. The words that name the frame and
/// the code are written at every entry; the others name what does not move
/// between entries -- reservations, the stubs, the global cache's mask --
/// and are written afresh only once something marked the block stale
/// (`JitState::mark_block_stale`), which a debug build checks at every
/// entry.
#[cfg(ns_jit)]
fn prepared_block(
    mutator: &mut Mutator<'_>,
    register_base: StackPosition,
    machine_entry: u64,
    (stack_pointer, return_address): (u64, u64),
) -> Rc<EntryBlock> {
    use stubs::BlockWord;

    // Held apart from the mutator, which `enter` lends to the code.
    let block = mutator.jit.block.clone();
    refresh_lasting_words(mutator, &block);
    block.set(
        BlockWord::RegisterBase.index(),
        register_base_word(register_base),
    );
    block.set(BlockWord::MachineEntry.index(), machine_entry);
    block.set(BlockWord::EnteredStackPointer.index(), stack_pointer);
    block.set(BlockWord::EnteredReturnAddress.index(), return_address);
    reset_counting_words(mutator, &block);
    block
}

/// Writes the words of `block` that last between entries afresh, where
/// something marked them stale.
#[cfg(ns_jit)]
#[inline]
fn refresh_lasting_words(mutator: &mut Mutator<'_>, block: &EntryBlock) {
    if mutator.jit.block_stale {
        write_lasting_words(mutator, block);
    } else {
        debug_assert!(
            lasting_block_words(mutator, exit_stub_address(mutator))
                .iter()
                .all(|(word, value)| block.get(word.index()) == *value),
            "internal: a word of the entry block changed and nothing marked it stale"
        );
    }
}

#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn write_lasting_words(mutator: &mut Mutator<'_>, block: &EntryBlock) {
    for (word, value) in lasting_block_words(mutator, exit_stub_address(mutator)) {
        block.set(word.index(), value);
    }
    #[cfg(debug_assertions)]
    refuse_code_addresses(mutator);
    mutator.jit.block_stale = false;
}

#[cfg(ns_jit)]
fn exit_stub_address(mutator: &Mutator<'_>) -> u64 {
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: machine code is entered in a zone");
    };
    zone.writer.zone().executable_address(zone.exit_stub) as u64
}

/// Starts the counts code that counts keeps in `block` afresh, which the
/// return into Rust adds to the statistics (`enter_block`).
#[cfg(ns_jit)]
fn reset_counting_words(mutator: &Mutator<'_>, block: &EntryBlock) {
    use stubs::BlockWord;

    if mutator.jit.counting {
        block.set(BlockWord::BackEdges.index(), 0);
        block.set(BlockWord::CompiledCalls.index(), 0);
        block.set(BlockWord::DispatchedCalls.index(), 0);
    }
}

/// Has a debug build's trace of the activation stack refuse every address
/// of the zone machine code is entered in
/// (`r[vm.machine.no-return-address-at-safepoint]`).
#[cfg(all(ns_jit, debug_assertions))]
fn refuse_code_addresses(mutator: &mut Mutator<'_>) {
    let Some(zone) = mutator.jit.zone.as_ref() else {
        unreachable!("internal: machine code is entered in a zone");
    };
    let zone = zone.writer.zone();
    let start = zone.executable_address(CodeOffset(0)) as u64;
    let bytes = zone.size() as u64;
    mutator.heap.refuse_code_addresses(start..start + bytes);
}

/// How deep the leaves go on the thread's stack, for the test that holds
/// `NATIVE_STACK_NEED` to it.
#[cfg(all(test, ns_jit))]
mod leaf_stack {
    use std::cell::Cell;

    use ns_memory::native_stack::{PaintedStack, paint_below, remaining_bytes};

    use super::JitStatistics;

    /// More than any leaf takes, so that how much it takes is seen.
    const PAINTED: usize = 1 << 20;

    thread_local! {
        /// The deepest use found below the check of an entry's room; `None`
        /// while nothing is measured.
        static DEEPEST: Cell<Option<usize>> = const { Cell::new(None) };
        /// The entries `DEEPEST` is taken over.
        static OVER: Cell<Over> = const { Cell::new(Over::EveryEntry) };
        /// What was left of the stack at the last check.
        static LEFT_AT_THE_CHECK: Cell<usize> = const { Cell::new(0) };
    }

    /// The entries a measurement is taken over.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum Over {
        EveryEntry,
        /// Those in which a leaf compiled a body or a twin.
        CompilingEntries,
    }

    /// An entry about to be made: what was left at its check and is left
    /// now, the bodies compiled so far, and the painted stack below.
    pub(super) struct Entry {
        above: usize,
        compiled: u64,
        painted: PaintedStack,
    }

    fn compiled(statistics: &JitStatistics) -> u64 {
        statistics.compiled_bodies + statistics.compiled_twins
    }

    pub(super) fn note_check() {
        if DEEPEST.get().is_some() {
            LEFT_AT_THE_CHECK.set(remaining_bytes().expect("known here"));
        }
    }

    pub(super) fn before_entry(statistics: &JitStatistics) -> Option<Entry> {
        DEEPEST.get()?;
        let left = remaining_bytes().expect("known here");
        Some(Entry {
            above: LEFT_AT_THE_CHECK.get() - left,
            compiled: compiled(statistics),
            painted: paint_below(PAINTED),
        })
    }

    pub(super) fn after_entry(entry: Option<Entry>, statistics: &JitStatistics) {
        if let Some(entry) = entry
            && (OVER.get() == Over::EveryEntry || compiled(statistics) > entry.compiled)
        {
            let used = entry.above + entry.painted.deepest_use();
            DEEPEST.set(DEEPEST.get().max(Some(used)));
        }
    }

    /// The deepest use of the thread's stack below its check by those of the
    /// entries `action` makes that `over` names; 0 where it makes none.
    pub(super) fn deepest_over(over: Over, action: impl FnOnce()) -> usize {
        OVER.set(over);
        DEEPEST.set(Some(0));
        action();
        DEEPEST.take().unwrap_or(0)
    }
}

/// Writes over what lies below the stack pointer the code is entered with, or,
/// where it `resumes`, goes on with (`Heap::overwrite_below_stack_pointer`).
#[cfg(all(ns_jit, debug_assertions))]
fn overwrite_below_entry(mutator: &mut Mutator<'_>, resumes: bool, block: &EntryBlock) {
    use stubs::{BlockWord, SavedRegisters};

    let abi = macro_assembler::Abi::host();
    if !abi.calls_push() {
        return;
    }
    let word = if resumes {
        SavedRegisters::word_of(macro_assembler::Roles::of_abi(abi).stack_pointer.0)
    } else {
        BlockWord::EnteredStackPointer.index()
    };
    (mutator.heap).overwrite_below_stack_pointer(block.get(word));
}

/// Enters `zone`'s machine code at `stub`, the entry or the call stub,
/// with `block`, and answers the kind of exit or return it left with, the
/// counters the code kept added to the statistics.
#[cfg(ns_jit)]
fn enter_block(
    mutator: &mut Mutator<'_>,
    zone: &ns_memory::CodeZone,
    stub: CodeOffset,
    block: &EntryBlock,
) -> u64 {
    use stubs::BlockWord;

    #[cfg(all(test, debug_assertions))]
    mutator.record_program();
    #[cfg(debug_assertions)]
    {
        assert_eq!(
            mutator.jit.entries_in_progress, 0,
            "internal: an entry into machine code nests in another"
        );
        mutator.jit.verify_unlinked_asked();
        mutator.jit.verify_last_exit_served();
        mutator.jit.entries_in_progress += 1;
        let resumes = (mutator.jit.zone.as_ref()).is_some_and(|zone| stub == zone.resume_stub);
        overwrite_below_entry(mutator, resumes, block);
    }
    // The leaves the code calls: the counting copies while the profile
    // counts, so that a plain leaf tests nothing for it.
    let leaves = if mutator.jit.profile.is_some() {
        leaves::counting_table()
    } else {
        leaves::table()
    };
    #[cfg(test)]
    let measured = leaf_stack::before_entry(&mutator.jit.statistics);
    let kind = zone.enter(stub, block, mutator, leaves);
    debug_assert!(
        kind != stubs::ExitKind::Returned as u64 || mutator.jit.leaving.is_empty(),
        "internal: a stretch that returned leaves no record of a frame"
    );
    #[cfg(test)]
    leaf_stack::after_entry(measured, &mutator.jit.statistics);
    #[cfg(debug_assertions)]
    {
        mutator.jit.entries_in_progress -= 1;
    }
    debug_assert_eq!(
        kind,
        block.get(BlockWord::ExitKind.index()),
        "internal: the exit stub answers the kind it wrote"
    );
    mutator.jit.handlers_found.forget();
    // Before anything of the stack is read.
    #[cfg(debug_assertions)]
    if kind == stubs::ExitKind::Returned as u64 {
        let place = block.get(BlockWord::EnteredReturnAddress.index());
        mutator.heap.overwrite_returned_frame(place);
    }
    #[cfg(debug_assertions)]
    verify_stands_at_extent(mutator, block, kind);
    if mutator.jit.counting {
        mutator.jit.statistics.machine_back_edges += block.get(BlockWord::BackEdges.index());
        mutator.jit.statistics.compiled_calls += block.get(BlockWord::CompiledCalls.index());
        mutator.jit.statistics.dispatched_calls += block.get(BlockWord::DispatchedCalls.index());
    }
    kind
}

/// Checks that machine code which left by an exit of `kind` stood where
/// every body stands outside a call, the stack pointer at the last word of
/// its frame's extent (`MacroAssembler::stand_at_extent`): higher, what a
/// signal's handler or the next call writes below it is a register's or a
/// raw word; lower, frames nest deeper than the prologues count. A refused
/// call is left out, whose callee has no frame, and a return into the return
/// stub, whose callee has none any more; and an `InitializeInstance`
/// whose leaf declines leaves past the copies of its body's arguments, which
/// it laid behind the extent. A frame the run loop pushed may stand
/// further down until its first call, at the top it was pushed under, its
/// sender's window's end.
///
/// # Panics
///
/// Where it stood elsewhere.
#[cfg(all(ns_jit, debug_assertions))]
fn verify_stands_at_extent(mutator: &mut Mutator<'_>, block: &EntryBlock, kind: u64) {
    use stubs::{BlockWord, ExitKind, SavedRegisters};

    let abi = macro_assembler::Abi::host();
    let left = kind == ExitKind::Returned as u64
        || kind == ExitKind::PushRefused as u64
        || kind == ExitKind::CallInterpreted as u64
        || kind == ExitKind::Unwinds as u64
        || kind == ExitKind::LeftAtReturn as u64;
    if left || !abi.calls_push() {
        return;
    }
    let address = materialize::return_address_of(block.get(BlockWord::ExitCodeAddress.index()));
    let Some(body) = mutator.jit.body_at_code_address(address) else {
        return;
    };
    let roles = macro_assembler::Roles::of_abi(abi);
    let saved = |register: ns_assembler::Register| block.get(SavedRegisters::word_of(register.0));
    let extent = u64::from(body.layout.extent);
    let stands_at = saved(roles.stack_pointer);
    let words = (saved(roles.frame) - stands_at) / 8 + 1;
    assert!(
        words == extent
            || words == extent + u64::from(body.code.argument_count)
            || (words > extent && stands_at == block.get(BlockWord::EnteredStackPointer.index())),
        "internal: machine code exits standing at {words} words of a frame of {extent}"
    );
}

/// Whether the exit just taken was one `FORCE_DEOPTS`'s or
/// `DISCARD_OPTIMIZED`'s countdown forced (`Stress::take_forced_exit`): the
/// safepoint request is then held, so that the stretch the exit goes on in
/// leaves for the safepoint that sets the next countdown -- under the stress
/// mode `DISCARD_OPTIMIZED`, the one that runs its round
/// (`Stress::invalidation_due`).
#[cfg(ns_jit)]
fn take_forced_exit(mutator: &mut Mutator<'_>) -> bool {
    if !mutator.stress.take_forced_exit(&mutator.jit.machine_words) {
        return false;
    }
    mutator.heap.hold_safepoint_request();
    let statistics = &mut mutator.jit.statistics;
    statistics.forced_exits += 1;
    statistics.deepest_forced_exit = statistics
        .deepest_forced_exit
        .max(mutator.stress.armed_countdown());
    true
}

/// Where the run loop goes on after machine code exited with `kind`, no
/// return, as `block` describes the exit, `innermost` the innermost frame
/// the exit materialized or the entry's, `left` the body it stood in, `None`
/// for one only a stub refused a call of: the exit counted, a body that has
/// spent its budget abandoned, and the innermost frame interpreted from
/// here.
#[cfg(ns_jit)]
fn resumption_after_exit(
    mutator: &mut Mutator<'_>,
    block: &EntryBlock,
    kind: u64,
    innermost: ActivationReference,
    left: Option<BodyIndex>,
) -> Resumption {
    use stubs::MachineExit;

    let optimized =
        left.is_some_and(|left| mutator.jit.bodies[left as usize].tier == Tier::Optimized);
    let exit = stubs::decode_exit(block, kind);
    mutator.jit.statistics.exits += 1;
    // The frame of the copy the exit left, when the innermost frame is an
    // inlined scope of it.
    let physical = mutator.jit.exited_physical.take();
    // `FORCE_DEOPTS`'s forced exits count against no budget, as `EXIT_LOOPS`'s
    // forced polls do not: they say nothing of the code, and counted they would
    // abandon every optimized body within a few dozen of its points, under a
    // mode that optimizes it again at once.
    let forced = optimized && take_forced_exit(mutator);
    #[cfg(all(test, debug_assertions))]
    if forced && mutator.stress.force_deopts.is_on() {
        operations::count_forced_at_a_row(mutator, innermost);
    }
    if optimized {
        mutator.jit.statistics.optimized_exits += 1;
    }
    // Counted on every exit, not only while counting, since the abandonment
    // and the tests read it: a match on the exit's slot, which decodes
    // nothing (`CompiledCode::is_send`), on a path that has just left
    // machine code.
    let at_a_send = match exit {
        MachineExit::PushRefused { .. } => true,
        MachineExit::Reexecute { program_counter } => mutator
            .heap
            .activation_code(innermost)
            .is_send(program_counter as usize),
        _ => false,
    };
    if at_a_send {
        mutator.jit.statistics.send_exits += 1;
    }
    let at_a_breakpoint = match exit {
        MachineExit::Reexecute { program_counter } => mutator
            .heap
            .activation_code(innermost)
            .is_patched(program_counter as usize),
        _ => false,
    };
    if at_a_breakpoint {
        mutator.jit.statistics.breakpoint_exits += 1;
    }
    let for_the_debugger =
        at_a_breakpoint || std::mem::take(&mut mutator.jit.cut_declined_for_the_debugger);
    let circumstances = ExitCircumstances {
        for_the_debugger,
        real_request: mutator.heap.real_safepoint_requested(),
        forced,
        refused_for_an_uncompiled_callee: std::mem::take(
            &mut mutator.jit.refused_for_an_uncompiled_callee,
        ),
        at_a_builtin_operation: is_at_a_builtin_operation(mutator, exit, innermost),
        installed_whatever_it_exits_at: mutator.jit.install_bodies_exiting_at_once,
    };
    if exit_counts(exit, circumstances) {
        // An exit inside an inlined scope is the physical frame's copy's.
        let physical = physical.unwrap_or(innermost);
        let code = mutator.heap.activation_code(physical);
        count_exit(mutator, &code, left);
    }
    #[cfg(test)]
    inlining_tests::record_exit(
        mutator,
        innermost,
        physical.is_some(),
        matches!(exit, MachineExit::Trap { .. }),
    );
    if mutator.jit.profile.is_some() {
        profile_exit(mutator, exit, innermost);
    }
    // The innermost frame goes on interpreted from here: it no longer
    // stands in machine code, which only the frames below it still do -- but
    // for one whose send has its value, and one whose row the run loop runs for
    // it, which go on as those do.
    let at_a_row = match exit {
        MachineExit::Reexecute { program_counter }
            if !forced
                && !at_a_breakpoint
                && the_loop_runs_a_row_at(mutator, innermost, program_counter) =>
        {
            mutator.jit.statistics.operations_by_the_loop += 1;
            Some(program_counter)
        }
        _ => None,
    };
    if !matches!(exit, MachineExit::LeftAtReturn { .. }) && at_a_row.is_none() {
        mutator.heap.clear_compiled(innermost);
    }
    let resumption = match exit {
        MachineExit::Returned { .. } => {
            unreachable!("internal: a return is answered before the exit is decoded")
        }
        MachineExit::Reexecute { program_counter } if at_a_row.is_some() => Resumption::AtARow {
            activation: innermost,
            program_counter,
        },
        MachineExit::Reexecute { program_counter } => Resumption::Interpreted {
            activation: innermost,
            program_counter,
        },
        // A trap runs its instruction again, as a template's exit does,
        // which widens the feedback the speculation failed on.
        MachineExit::Trap {
            program_counter,
            site,
        } => {
            let Some(left) = left.filter(|_| optimized) else {
                unreachable!("internal: only optimized code traps");
            };
            count_trap(
                mutator,
                innermost,
                (physical, left),
                (site, program_counter),
            );
            mark_trapped_frames(mutator);
            Resumption::Interpreted {
                activation: innermost,
                program_counter,
            }
        }
        // An allocation found eden full: the instruction runs again, its
        // leaf allocating as the interpreter does. No speculation failed,
        // so nothing is counted against the copy, which the next entry
        // enters as it was; counted, a loop that allocates would retire
        // its copy for every few scavenges.
        MachineExit::EdenFull { program_counter } => {
            debug_assert!(optimized, "internal: only optimized code exits for eden");
            mutator.jit.statistics.eden_full_exits += 1;
            Resumption::Interpreted {
                activation: innermost,
                program_counter,
            }
        }
        // The send the innermost frame waits at takes the value its callee
        // returned, and the frame goes on after it as any does whose callee
        // the interpreter ran.
        MachineExit::LeftAtReturn { value } => {
            mutator.jit.statistics.exits_at_a_return += 1;
            Resumption::ReturnedToSend {
                sender: innermost,
                value,
            }
        }
        // The innermost frame is the caller, stopped at the send the walk
        // wrote as its program counter: it runs the send again.
        MachineExit::PushRefused { .. } => {
            mutator.jit.statistics.pushes_refused += 1;
            let program_counter = mutator.heap.activation_program_counter(innermost);
            Resumption::Interpreted {
                activation: innermost,
                program_counter: u32::try_from(program_counter)
                    .expect("internal: a program counter fits 32 bits"),
            }
        }
        MachineExit::Safepoint { program_counter } => {
            mutator.jit.statistics.safepoint_exits += 1;
            #[cfg(debug_assertions)]
            if !forced && !mutator.heap.safepoint_requested() {
                mutator.stress.exit_loops.act();
                #[cfg(test)]
                operations::count_poll_beside_a_row(mutator, innermost);
            }
            Resumption::Safepoint {
                activation: innermost,
                program_counter,
            }
        }
        // The register is numbered in the physical frame
        // (`MacroAssembler::load_frame_slot`): named in the innermost
        // scope's frame where it lies in it, and in the physical frame's
        // where it lies below it, in a scope further out.
        MachineExit::DeadRegister { register, .. } => {
            let (frame, register) = match physical {
                Some(physical) => {
                    let position = |activation| {
                        Heap::register_base_position(
                            mutator.heap.activation_register_base(activation),
                        )
                    };
                    let scope_start = position(physical).register_at(position(innermost));
                    match scope_start
                        .and_then(|start| u16::try_from(start).ok())
                        .and_then(|start| register.checked_sub(start))
                    {
                        Some(register) => (innermost, register),
                        None => (physical, register),
                    }
                }
                None => (innermost, register),
            };
            mutator.heap.refuse_dead_register(frame, register)
        }
        // The budget leaf found an optimization due: the walk from the
        // frame that ran its budget out decides which frame's, among it and
        // those that stand below it, and the frame goes on interpreted,
        // until its next backward jump or return enters machine code
        // again. Counted against no exit budget, above.
        MachineExit::BudgetSpent { program_counter } => {
            mutator.jit.statistics.budget_exits += 1;
            // A frame of a pair with its copy installed, or below a
            // caller's copy that inlined it, asks for no compile: it goes
            // on interpreted to the backward jump, which switches it into
            // the copy where the copy's facts hold (`at_back_edge`), and
            // the next run-out of its budget tries again.
            // A frame its own copy refuses for what it brings asks for a copy
            // in that one's place, a wait later. A frame no copy can take for
            // good asks for the walk instead: where its own pair has its copy
            // and the walk goes nowhere, nothing is due, and its budget waits
            // the plain wait.
            let asked = std::mem::take(&mut mutator.jit.switch_exit);
            let replaced = mutator.jit.replaced_wait.take();
            let code = mutator.heap.activation_code(innermost);
            held::make_baseline_callers_readable(mutator, innermost, SWITCH_SEARCH_LENGTH);
            // Where a withheld arming was made again, the run-out says nothing
            // of how often the body ran: the wait goes on where it stood,
            // the frame switched or not.
            if let Some(wait) = replaced.filter(|wait| *wait >= 0) {
                let recorded = code.jit.budget.arming();
                budgets::put_back(mutator, &code, recorded, wait);
            } else if switch_candidate(mutator, innermost, program_counter) {
                rearm_for_switch(mutator, &code);
            } else if !request_replacement(mutator, innermost, program_counter) {
                let (recompilee, walk_end) = find_recompilee(mutator, innermost);
                if asked && recompilee.is_at(ScopeCursor::standing(innermost)) {
                    rearm_without_switch(mutator, &code);
                } else {
                    request_recompilee(mutator, innermost, recompilee, walk_end);
                }
            }
            Resumption::Interpreted {
                activation: innermost,
                program_counter,
            }
        }
    };
    // After the exit's own work, which may have armed or parked a row whose
    // wait an arming here has to keep.
    if mutator.jit.withheld_by.is_some() {
        settle_after_exit(mutator);
    }
    resumption
}

/// Makes the arming the stretch's entry frame withheld again, unless one made
/// or ended meanwhile stands for it. Apart from the exit, since most stretches
/// withheld none.
#[cfg(ns_jit)]
#[cold]
fn settle_after_exit(mutator: &mut Mutator<'_>) {
    let Some(frame) = mutator.jit.withheld_by.take() else {
        unreachable!("internal: asked by the caller");
    };
    let entry = mutator.heap.machine_activation_at(frame);
    let code = mutator.heap.end_withholding_continuation(entry);
    budgets::end_withholding(mutator, &code);
}

/// Counts `exit` in the profile (`trace_events::profile`), at the site of
/// `innermost`, the frame the exit left -- an inlined scope's own inside
/// optimized code: the instruction the exit stands at, or, for a refused
/// push, the caller's send, with what refused it (`declined_stub`) and
/// its receiver. Takes the note a leaf left of the send, whichever exit
/// this is, so that no note outlives the stretch it was made in.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn profile_exit(
    mutator: &mut Mutator<'_>,
    exit: stubs::MachineExit,
    innermost: ActivationReference,
) {
    use crate::trace_events::{ProfileExit, ProfileKind};
    use stubs::MachineExit;

    let code = mutator.heap.activation_code(innermost);
    let program_counter = match exit {
        MachineExit::Reexecute { program_counter }
        | MachineExit::Safepoint { program_counter }
        | MachineExit::DeadRegister {
            program_counter, ..
        }
        | MachineExit::Trap {
            program_counter, ..
        }
        | MachineExit::BudgetSpent { program_counter }
        | MachineExit::EdenFull { program_counter } => program_counter,
        MachineExit::PushRefused { .. } | MachineExit::LeftAtReturn { .. } => {
            u32::try_from(mutator.heap.activation_program_counter(innermost))
                .expect("internal: a program counter fits 32 bits")
        }
        MachineExit::Returned { .. } => {
            unreachable!("internal: a return is answered before the exit is decoded")
        }
    };
    let site = (code, program_counter as usize);
    let noted = mutator
        .jit
        .profile
        .as_mut()
        .and_then(|profile| profile.take_noted(Some(&site)));
    let (kind, receiver) = match exit {
        MachineExit::PushRefused {
            at_the_bound,
            for_its_inlining,
        } => {
            let (stub, receiver) = declined_stub(
                mutator,
                innermost,
                program_counter,
                noted,
                at_the_bound || for_its_inlining,
            );
            (ProfileKind::PushRefused(stub), receiver)
        }
        MachineExit::Reexecute { .. } => (ProfileKind::Exit(ProfileExit::Reexecute), None),
        MachineExit::Safepoint { .. } => (ProfileKind::Exit(ProfileExit::Safepoint), None),
        MachineExit::DeadRegister { .. } => (ProfileKind::Exit(ProfileExit::DeadRegister), None),
        MachineExit::Trap { .. } => (ProfileKind::Exit(ProfileExit::Trap), None),
        MachineExit::BudgetSpent { .. } => (ProfileKind::Exit(ProfileExit::BudgetSpent), None),
        MachineExit::EdenFull { .. } => (ProfileKind::Exit(ProfileExit::EdenFull), None),
        MachineExit::LeftAtReturn { .. } => (ProfileKind::Exit(ProfileExit::LeftAtReturn), None),
        MachineExit::Returned { .. } => {
            unreachable!("internal: a return is answered before the exit is decoded")
        }
    };
    crate::trace_events::profile::count(mutator, kind, Some(site), receiver);
}

/// Counts in the profile the call an interpreted `sender` made into
/// machine code that the callee's prologue refused, which leaves no exit
/// for `resumption_after_exit` to count: at the send the sender stands at,
/// whose program counter its send wrote before deciding.
#[cfg(ns_jit)]
#[cold]
#[inline(never)]
fn profile_refused_call(mutator: &mut Mutator<'_>, sender: ActivationReference) {
    use crate::trace_events::{DeclinedStub, ProfileKind};
    let site = (
        mutator.heap.activation_code(sender),
        mutator.heap.activation_program_counter(sender),
    );
    if let Some(profile) = mutator.jit.profile.as_mut() {
        let _ = profile.take_noted(None);
    }
    crate::trace_events::profile::count(
        mutator,
        ProfileKind::PushRefused(DeclinedStub::Prologue),
        Some(site),
        None,
    );
}

/// What refused the compiled call of the send at `program_counter` of
/// `activation`, and its receiver's dispatch id: every stub's decline
/// jumps to one exit, so the refuser is read afterwards. A prologue's
/// refusal the exit's word names says so itself. A leaf's own decline or
/// refusal of the call comes next: a decline exits at once, so the note
/// is this exit's -- the miss leaf's refusal even where it wrote the
/// cells since, the leaf a leaf stub or a mirror method stub declined in
/// but where the cell names a row's stub, whose fallback that leaf is.
/// Then the entry the send's cells name for its receiver now
/// (`inline_cache::entry_called_at`). Last, the address the miss leaf
/// entered the call at, only where the cells hold no entry for the
/// receiver: that note survives the calls the site made since without a
/// leaf, the other receivers' at a polymorphic site among them, so it is
/// trusted only where nothing newer says. `Unknown` where nothing says.
#[cfg(ns_jit)]
fn declined_stub(
    mutator: &Mutator<'_>,
    activation: ActivationReference,
    program_counter: u32,
    noted: Option<crate::trace_events::profile::Noted>,
    by_a_prologue: bool,
) -> (crate::trace_events::DeclinedStub, Option<DispatchId>) {
    use crate::trace_events::DeclinedStub;
    use crate::trace_events::profile::Noted;

    let (reached, receiver) =
        crate::interpreter::inline_cache::entry_called_at(mutator, activation, program_counter);
    if by_a_prologue {
        return (DeclinedStub::Prologue, receiver);
    }
    let reached = reached.and_then(|address| mutator.jit.stub_at(address));
    let stub = match (noted, reached) {
        (
            Some(Noted::Declined(DeclinedStub::Leaf)),
            Some(stub @ (DeclinedStub::Row | DeclinedStub::Float)),
        ) => stub,
        (Some(Noted::Declined(stub)), _) | (_, Some(stub)) => stub,
        (Some(Noted::Entered(address)), None) => mutator
            .jit
            .stub_at(address)
            .unwrap_or(DeclinedStub::Unknown),
        (None, None) => DeclinedStub::Unknown,
    };
    (stub, receiver)
}

/// What beside an exit itself decides whether it counts against an exit
/// budget (`exit_counts`): whether the debugger made it -- at a slot a
/// breakpoint patched, or a non-local return the cut declined for a
/// method breakpoint's exit -- whether a real safepoint request stands, whether
/// the stress mode `FORCE_DEOPTS` forced it, whether the call was refused for a
/// callee without machine code, whether the exit calls a builtin operation,
/// and whether the stress mode `COMPILE_EARLY` installs every body whatever it
/// exits at.
#[cfg(ns_jit)]
#[derive(Clone, Copy, Default)]
struct ExitCircumstances {
    for_the_debugger: bool,
    real_request: bool,
    forced: bool,
    refused_for_an_uncompiled_callee: bool,
    at_a_builtin_operation: bool,
    installed_whatever_it_exits_at: bool,
}

/// Whether `exit` counts against its body's exit budget (`count_exit`):
/// an exit at an instruction and a refused push do, unless what refused
/// it says nothing of the code; no other exit -- a poll, a trap, a
/// return, a budget's run-out, an allocation that found eden full --
/// does.
#[cfg(ns_jit)]
fn exit_counts(exit: stubs::MachineExit, circumstances: ExitCircumstances) -> bool {
    use stubs::MachineExit;

    // A push the callee's prologue refused at the depth limit word while a
    // real safepoint request stands was refused for the request, which
    // lowered the word to 0 -- often the optimization request a freshly
    // compiled callee's first spend made -- whatever the depth: like a
    // forced exit it says nothing of the caller's code, and counted it
    // would abandon a hot caller of callees optimized one after another.
    // The interpreter's push, at the safepoint, decides the depth limit.
    let refused_for_a_request = matches!(
        exit,
        MachineExit::PushRefused {
            at_the_bound: true,
            ..
        }
    ) && circumstances.real_request;
    // Nor does a push optimized code's prologue refused for its inlined
    // scopes alone: the interpreter's push goes on in the callee's
    // baseline code (`entered`), which overflows only where the
    // interpreter does.
    let refused_for_its_inlining = matches!(
        exit,
        MachineExit::PushRefused {
            for_its_inlining: true,
            ..
        }
    );
    // A call refused because its callee has no machine code says nothing of
    // the caller's code either, whatever keeps the callee from it: the
    // caller's frame stands below the interpreter's frame wherever it can
    // (`interpreted_calls`), and where it cannot -- at the depth limit, in a
    // step -- the caller's code is no worse for it.
    let refused_for_an_uncompiled_callee = circumstances.refused_for_an_uncompiled_callee
        && matches!(
            exit,
            MachineExit::PushRefused {
                at_the_bound: false,
                for_its_inlining: false,
            }
        );
    // A builtin operation is the VM's, whatever machine code has to leave for
    // it: given up for its calls of one, a body would run interpreted for work
    // the interpreter does no faster, and every send of it with it. Left at the
    // depth limit, a call is refused for the limit, not for its callee.
    let at_a_builtin_operation = circumstances.at_a_builtin_operation
        && !matches!(
            exit,
            MachineExit::PushRefused {
                at_the_bound: true,
                ..
            }
        );
    // The stress mode enters every body at every push, however often it
    // leaves. An exit at a breakpoint's patch, or at a non-local return the
    // cut declined for a method breakpoint, is the debugger's, not the
    // code's: counted, a body stopped at often would be abandoned, and
    // revived later, after the breakpoint is gone, for the user's stops.
    matches!(
        exit,
        MachineExit::Reexecute { .. } | MachineExit::PushRefused { .. }
    ) && !circumstances.installed_whatever_it_exits_at
        && !circumstances.for_the_debugger
        && !circumstances.forced
        && !refused_for_a_request
        && !refused_for_its_inlining
        && !refused_for_an_uncompiled_callee
        && !at_a_builtin_operation
}

/// Whether the instruction at `program_counter` of `activation`, which its
/// machine code left at, is the mirror send of a row the run loop runs for it
/// (`MachineCall::ByTheLoop`). Not while the debugger evaluates an expression,
/// whose checked form asks each row for its effect, nor while the profile counts
/// the sends the interpreter makes.
#[cfg(ns_jit)]
fn the_loop_runs_a_row_at(
    mutator: &Mutator<'_>,
    activation: ActivationReference,
    program_counter: u32,
) -> bool {
    use crate::builtins::primitive::{MachineCall, mirror_entry};

    let code = mutator.heap.activation_code(activation);
    matches!(
        code.instruction(program_counter as usize),
        crate::bytecode::Instruction::SendMirror { primitive, .. }
            if mirror_entry(primitive).machine_call == MachineCall::ByTheLoop
    ) && !mutator.breakpoints.evaluating()
        && mutator.jit.profile.is_none()
}

/// Whether `exit`, which left `activation`, calls a builtin operation there, a
/// row of the VM mirror: by a mirror send of the body's own, or by a send whose
/// callee is a method that only makes one (`inline_cache::calls_a_row_at`).
#[cfg(ns_jit)]
fn is_at_a_builtin_operation(
    mutator: &Mutator<'_>,
    exit: stubs::MachineExit,
    activation: ActivationReference,
) -> bool {
    use stubs::MachineExit;

    let program_counter = match exit {
        MachineExit::Reexecute { program_counter } => program_counter,
        MachineExit::PushRefused { .. } => {
            let Ok(program_counter) =
                u32::try_from(mutator.heap.activation_program_counter(activation))
            else {
                unreachable!("internal: a program counter fits 32 bits");
            };
            program_counter
        }
        _ => return false,
    };
    let code = mutator.heap.activation_code(activation);
    match code.cached_send(program_counter as usize) {
        Some(_) => {
            crate::interpreter::inline_cache::calls_a_row_at(mutator, activation, program_counter)
        }
        None => matches!(
            code.instruction(program_counter as usize),
            crate::bytecode::Instruction::SendMirror { .. }
        ),
    }
}

/// The words of the entry block that name what lasts from one entry to
/// the next, with what they name now: the reservations machine code reads
/// and writes, the stubs it reaches through the block -- the exit stub at
/// `exit_stub`, the polymorphic stub and the cut stub -- and the global
/// cache's mask.
#[cfg(ns_jit)]
fn lasting_block_words(mutator: &Mutator<'_>, exit_stub: u64) -> [(stubs::BlockWord, u64); 14] {
    use stubs::BlockWord;
    [
        (
            BlockWord::ObjectSpaceBase,
            mutator.heap.object_space_base_address() as u64,
        ),
        (
            BlockWord::StackOrigin,
            mutator.heap.activation_stack_origin_address(),
        ),
        (
            BlockWord::MachineWords,
            mutator.heap.machine_words_address() as u64,
        ),
        (BlockWord::ExitStub, exit_stub),
        (BlockWord::Cells, mutator.caches.site_cells_address() as u64),
        (
            BlockWord::PolymorphicStub,
            mutator.jit.polymorphic_stub_address(),
        ),
        (
            BlockWord::PolymorphicBlocks,
            mutator.caches.block_cells_address() as u64,
        ),
        (
            BlockWord::GlobalRows,
            mutator.caches.global_rows_address() as u64,
        ),
        (BlockWord::GlobalMask, mutator.caches.global_mask()),
        (
            BlockWord::EdenCursor,
            mutator.heap.eden_cursor_address() as u64,
        ),
        (
            BlockWord::MachineEntries,
            mutator.heap.machine_entries_address() as u64,
        ),
        (BlockWord::CutStub, mutator.jit.cut_stub_address()),
        (
            BlockWord::OperationStub,
            mutator.jit.operation_stub_address(),
        ),
        (BlockWord::LiteralRows, mutator.heap.literal_rows_address()),
    ]
}

/// Abandons `code`, whose machine code has spent its `EXIT_BUDGET`: its
/// body is settled abandoned (`FIRST_ABANDONED`), so that no push and no frame returned to
/// enters it in machine code again until it is revived -- its exits decay
/// (`JitState::decay_exits`) or its interpreted entries add up
/// (`JitState::note_abandoned_entry`) -- and
/// every cell that names its machine entry is written afresh from its
/// entry, which now names the stub that refuses the call. Its machine code
/// -- baseline and optimized code alike -- is unlinked at once
/// (`JitState::unlink`) and reclaimed once no frame stands in it
/// (`Mutator::reclaim_unlinked`), so that a revived body is compiled anew:
/// abandonment runs only once an exit has written its topmost frame as the
/// interpreter's (`resumption_after_exit`), which resumes interpreted
/// (`resumed`), as every frame stopped in freed code does. A frame further down
/// that stands in the code goes on in it (`jit::held`): it still says what the
/// interpreter does.
#[cfg(ns_jit)]
fn abandon(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    if mutator.jit.tracer.traces(TraceCategory::Compile) {
        let exits = code.jit.exits.get();
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Compile,
            code,
            PendingKind::Abandoned { exits },
        ));
    }
    let entries = mutator.jit.unlink_entered_code(code, FreeCause::Abandoned);
    code.jit.abandon(mutator.jit.revival_base);
    mutator.jit.abandoned.push(Rc::downgrade(code));
    mutator.jit.statistics.abandoned_bodies += 1;
    // A block's closure stubs call it no more either.
    mutator.heap.forget_machine_entry(code);
    mutator
        .caches
        .refresh_cells_entering_any(&entries, &mutator.jit);
    mutator.reclaim_unlinked();
}

/// Counts an exit that handed `code`'s frame to the interpreter, which
/// stood in the body `left`, and gives up what
/// keeps exiting: a body whose twin the compiler refused is refused for
/// good, whichever code exited, since every copy exits where it makes a
/// closure; an exit of optimized code counts against the optimized
/// code's own `EXIT_BUDGET`, which, spent, abandons it alone
/// (`abandon_optimized`), its baseline code staying installed; an exit of
/// baseline code against the slot's, which, spent, abandons the body --
/// baseline and optimized code alike (`abandon`). An exit of a body nothing
/// enters any more, unlinked while the frame stood in it, counts against
/// none: it says nothing of what the slot names now. Between entries only.
#[cfg(ns_jit)]
fn count_exit(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>, left: Option<BodyIndex>) {
    if code.jit.twin_refused.get() {
        refuse_for_its_twin(mutator, code);
        return;
    }
    if let Some(left) = left {
        let body = &mutator.jit.bodies[left as usize];
        if !body.is_entrant() {
            return;
        }
        if body.tier == Tier::Optimized {
            let key = body.key;
            if body.note_exit() {
                abandon_optimized(mutator, code, key);
            }
            return;
        }
    }
    if code.jit.note_exit() {
        abandon(mutator, code);
    }
}

/// Abandons `code`'s optimized code for `key`, which has spent its
/// `EXIT_BUDGET` -- the templates' exits, never its traps: retired as a
/// copy made not entrant is (`retire_optimized`), since an abandonment is
/// a version too, so that code with no trap that keeps exiting backs off
/// as a trap's recompile does, and is left in baseline code for good past
/// its last version, as HotSpot stays interpreted past
/// `PerMethodRecompilationCutoff` (`docs/design/execution.md`, "Speculation
/// and its failure"). Its exits and its usage stay what they were.
#[cfg(ns_jit)]
fn abandon_optimized(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
) {
    if retire_optimized(mutator, code, key, RetireReason::Exits) {
        mutator.jit.statistics.abandoned_optimized_bodies += 1;
    }
}

/// The site of a trap that rests on none -- a loop's entry check of a
/// `Float64` accumulator (`Node::TaggedToFloat`) -- whose trapped bit is
/// no cache's. `count_trap` records it among the copy's trapped sites as
/// any other, so a copy whose loop entry traps twice is made not entrant:
/// the check failed again, in code that will go on failing it. Since no
/// cache records it, `count_trap` records the loop's head on the body of
/// the scope that trapped (`JitSlot::entries_trapped`), and every later
/// compile leaves that loop's phis tagged, so the body is retired for it
/// once, not at every version.
#[cfg(ns_jit)]
pub(crate) const NO_SITE: u32 = u32::MAX;

/// Counts a trap of the optimized code the innermost frame of an exit,
/// `innermost`, ran, at a speculation resting on `site`: the site's
/// trapped bit is set, so that the next compile gives it its slow path,
/// and the copy is made not entrant (`retire_optimized`) when it had
/// trapped at the site before (`InstalledBody::trapped_sites`) -- the
/// same speculation failed again, in code that will go on failing it --
/// or the copy's traps reach `TRAP_LIMIT`. The copy is the one the frame
/// stood in, `left`; one nothing enters any more, unlinked while the frame
/// stood in it, only has the site's bit set.
/// Counted against no exit budget: a trap says the feedback has widened,
/// not that the code exits where it must. Between entries only, as every
/// retirement is.
#[cfg(ns_jit)]
fn count_trap(
    mutator: &mut Mutator<'_>,
    innermost: ActivationReference,
    (physical, left): (Option<ActivationReference>, BodyIndex),
    (site, program_counter): (u32, u32),
) {
    mutator.jit.statistics.traps += 1;
    // A loop's entry check rests on no site: its head is recorded on the
    // body of the scope that trapped, whose next compile leaves the
    // loop's phis tagged.
    if site == NO_SITE {
        mutator
            .heap
            .activation_code(innermost)
            .jit
            .note_entry_trap(program_counter);
    }
    // A trap inside an inlined scope counts against the physical frame's
    // copy, at the site of the scope that trapped, whose bit every compile
    // inlining its body reads.
    let frame = physical.unwrap_or(innermost);
    let code = mutator.heap.activation_code(frame);
    let body = &mutator.jit.bodies[left as usize];
    let is_entrant = body.is_entrant();
    let (mut feedback_base, copy) = (body.feedback_base, body.key);
    let mut family_size = code.family_size;
    if physical.is_some() {
        feedback_base = mutator.heap.activation_feedback_base(innermost);
        family_size = mutator.heap.activation_code(innermost).family_size;
    }
    // A site past the family runs uncached and records nothing, as one of
    // a family without a range does, and its bit would be a neighbouring
    // family's: it reads as trapped before, as the snapshot reads it.
    // Otherwise the bit is set for every later compile, but it counts as a
    // repeat only where this copy trapped before: a copy lays a trap only
    // at a site whose bit was clear when it was compiled, so another copy's
    // trap since says nothing of this copy's check.
    let trapped_before = site != NO_SITE && site >= family_size || {
        let mut trapped_sites = body.trapped_sites.borrow_mut();
        let known = trapped_sites.contains(&(feedback_base, site));
        if !known {
            trapped_sites.push((feedback_base, site));
        }
        known
    };
    if site < family_size {
        mutator.caches.note_trap(feedback_base, site);
    }
    if !is_entrant {
        return;
    }
    let traps = code.jit.count_trap(copy);
    if (trapped_before || traps >= TRAP_LIMIT)
        && retire_optimized(mutator, &code, copy, RetireReason::Traps)
    {
        mutator.jit.statistics.made_not_entrant += 1;
    }
}

/// Retires `code`'s optimized code for `key` (`JitState::optimized_for`),
/// made not entrant for its traps or abandoned for its exits, as `reason`
/// says, answering whether it had some: it alone is freed
/// (`JitState::unlink_optimized`) -- the body's other copies staying -- and the
/// body goes on in its baseline code, which every cell, dispatching row and
/// machine entry row that entered the copy is written afresh to enter, as the
/// copy's install wrote them to enter it. Its version is raised
/// (`JitSlot::raise_version`) and the body's budget armed at the new version's
/// wait (`optimization_budget_after`), so that a copy that keeps failing is
/// compiled again ever more rarely, as Strongtalk backs off a recompilation,
/// and past `LAST_VERSION` without a trap; one that fails past it is refused
/// for good, its key never requested again, and the budget left as it is for
/// the body's other keys -- and re-armed for them whenever a frame of the
/// refused pair runs it out (`rearm_for_other_pairs`). At a safepoint or
/// between entries only: a frame that stands in the copy leaves it once its
/// callee returns (`leaving`), and one an exit left stopped in it goes on in
/// baseline code, as every frame returned to does.
#[cfg(ns_jit)]
fn retire_optimized(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    reason: RetireReason,
) -> bool {
    let mut entries = Vec::new();
    let Some(copy) = unlink_copy(mutator, code, key, &mut entries) else {
        return false;
    };
    refresh_cells_entering(mutator, entries);
    mutator.reclaim_unlinked();
    let version = code.jit.raise_version(copy);
    match version {
        Some(version) => {
            rearm_after_a_free(mutator, code, version);
        }
        None => mutator.jit.statistics.refused_for_good += 1,
    }
    if mutator.jit.tracer.traces(TraceCategory::Deoptimize) {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Deoptimize,
            code,
            PendingKind::Retired {
                key: copy,
                reason,
                version,
            },
        ));
    }
    true
}

/// Unlinks `code`'s optimized code for `key` (`JitState::unlink_optimized`)
/// and writes afresh the machine entry row that named it, answering the
/// key it was compiled for, `None` for the uncustomized copy, and adding
/// to `entries` the addresses a cell may name of it -- its start, and the
/// body's dispatching entry, which a `super` or private lexical cell
/// names only while the body has a copy -- for the caller to write the
/// cells naming them afresh, once for every copy it frees
/// (`refresh_cells_entering`), and then to reclaim them
/// (`Mutator::reclaim_unlinked`). Its dispatching rows are written afresh by
/// the unlinking itself. Between entries only.
#[cfg(ns_jit)]
fn unlink_copy(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    entries: &mut Vec<u64>,
) -> Option<Option<CustomizationKey>> {
    let (start, copy) = mutator.jit.unlink_optimized(code, key)?;
    if let Some(zone) = mutator.jit.zone.as_ref() {
        entries.push(zone.writer.zone().executable_address(CodeOffset(start)) as u64);
    }
    entries.extend(mutator.jit.dispatching_entry_address(code));
    if let Some(id) = mutator.heap.clear_machine_entry_row(code) {
        note_block_entry(mutator, id, code);
    }
    Some(copy)
}

/// Writes afresh from its entry every cell that names one of `entries`
/// (`InlineCaches::refresh_cells_entering_any`): one walk of the cells for
/// all the copies an invalidation freed.
#[cfg(ns_jit)]
fn refresh_cells_entering(mutator: &mut Mutator<'_>, mut entries: Vec<u64>) {
    if entries.is_empty() {
        return;
    }
    entries.sort_unstable();
    entries.dedup();
    mutator
        .caches
        .refresh_cells_entering_any(&entries, &mutator.jit);
}

/// Frees exactly `code`'s optimized code for `key` -- the key's copy, or
/// for `None` the body's one uncustomized copy, never the one an
/// activation of the key would run in its place -- as an invalidation
/// for `cause` does, counting it (`JitStatistics::invalidated_copies`),
/// and answers whether it had some. No version is raised and no trap counted: what
/// the copy was compiled against changed, which says nothing of its
/// speculations (`docs/design/execution.md`, "Speculation", "Invalidation").
#[cfg(ns_jit)]
fn invalidate_copy(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    key: Option<CustomizationKey>,
    cause: InvalidationCause,
    entries: &mut Vec<u64>,
) -> bool {
    let exists = match key {
        Some(key) => mutator.jit.copy_of(code, key).is_some(),
        None => mutator.jit.optimized(code).is_some(),
    };
    if !exists {
        return false;
    }
    let Some(copy) = unlink_copy(mutator, code, key, entries) else {
        return false;
    };
    mutator.jit.statistics.invalidated_copies += 1;
    if mutator.jit.tracer.traces(TraceCategory::Deoptimize) {
        mutator.jit.tracer.record(Pending::about(
            TraceCategory::Deoptimize,
            code,
            PendingKind::Invalidated { key: copy, cause },
        ));
    }
    true
}

/// Frees every customized copy of `code` whose key `stale` says is stale,
/// for `cause`, and the body's one uncustomized copy too when
/// `uncustomized` is set, adding
/// the addresses cells may name of them to `entries`; then, if any was
/// freed, arms the body's budget afresh at the longest wait the freed
/// copies' versions earned (`optimization_budget_after`), so that the next
/// copy waits for feedback gathered since -- as long as a failure of the
/// freed one would have it wait, no longer, since an invalidation is no
/// failure -- and answers what the body's row holds then
/// (`rearm_after_a_free`), `None` if it freed none.
#[cfg(ns_jit)]
fn invalidate_copies_of(
    mutator: &mut Mutator<'_>,
    code: &Rc<CompiledCode>,
    stale: &dyn Fn(CustomizationKey) -> bool,
    uncustomized: bool,
    cause: InvalidationCause,
    entries: &mut Vec<u64>,
) -> Option<i64> {
    let keys: Vec<(CustomizationKey, u8)> = code
        .jit
        .copies
        .borrow()
        .iter()
        .filter(|copy| stale(copy.key))
        .map(|copy| (copy.key, copy.version))
        .collect();
    let mut wait: Option<u8> = None;
    let mut note = |version: u8| wait = Some(wait.map_or(version, |longest| longest.max(version)));
    if uncustomized && invalidate_copy(mutator, code, None, cause, entries) {
        note(code.jit.optimized_version(None));
    }
    for (key, version) in keys {
        if invalidate_copy(mutator, code, Some(key), cause, entries) {
            note(version);
        }
    }
    wait.map(|version| rearm_after_a_free(mutator, code, version))
}

/// The keys of some of a body's copies.
#[cfg(ns_jit)]
type CopyKeys = HashSet<CustomizationKey, IdentityBuildHasher>;

/// Frees each of `copies` -- a body and the key of one of its copies,
/// `None` for its uncustomized one -- as an invalidation for `cause` does
/// (`invalidate_copies_of`), adding the addresses cells may name of them
/// to `entries`, and answers each body whose copies it freed with what its
/// budget row holds then.
#[cfg(ns_jit)]
fn invalidate_dependent_copies(
    mutator: &mut Mutator<'_>,
    copies: Vec<(Rc<CompiledCode>, Option<CustomizationKey>)>,
    cause: InvalidationCause,
    entries: &mut Vec<u64>,
) -> Vec<(Rc<CompiledCode>, i64)> {
    // In the order of `copies`, which the events are traced in.
    let mut by_body: Vec<(Rc<CompiledCode>, CopyKeys, bool)> = Vec::new();
    let mut positions: IdentityMap<usize, usize> = IdentityMap::default();
    for (code, key) in copies {
        let position = *positions
            .entry(Rc::as_ptr(&code) as usize)
            .or_insert_with(|| {
                by_body.push((code, CopyKeys::default(), false));
                by_body.len() - 1
            });
        match key {
            Some(key) => {
                by_body[position].1.insert(key);
            }
            None => by_body[position].2 = true,
        }
    }
    let mut armed = Vec::new();
    for (code, keys, uncustomized) in by_body {
        let stale = |key: CustomizationKey| keys.contains(&key);
        if let Some(held) =
            invalidate_copies_of(mutator, &code, &stale, uncustomized, cause, entries)
        {
            armed.push((code, held));
        }
    }
    armed
}

/// Records in `carried`, what a full collection carries of each body's
/// budget to the id it has after it (`budgets_before_collection`), the
/// arming each body of `armed` was given in the collection, or the
/// collection would arm a body whose id it frees with what was left
/// before.
#[cfg(ns_jit)]
fn carry_armings(armed: Vec<(Rc<CompiledCode>, i64)>, carried: &mut IdentityMap<usize, i64>) {
    for (code, held) in armed {
        carried.insert(Rc::as_ptr(&code) as usize, held);
    }
}

/// Frees every customized copy whose key names one of `rebuilt` -- the
/// instances ids of the applications an install replaced
/// (`Mutator::commit_install`) -- as its receiver's or its entered
/// application: each was compiled against a layout, a lookup or an outer
/// structure the install changed -- and every copy, of any key, whose
/// dependencies name one (`CopyDependencies::applications`), since an arm
/// or an inlined scope of it relied on the same -- each found through the
/// dependency index (`JitState::copies_depending_on`), as HotSpot finds a
/// class's dependent methods and V8 a map's dependent code, never by a
/// walk of every body. Every other copy stays, and so does
/// each key's row, whose ids no receiver carries any more once the
/// install restamped or forwarded every instance; a full collection
/// drops the rows once it reclaims the ids (`forget_freed_copies`).
/// Freed at once, with their cells, dispatching rows and machine entry
/// rows written afresh. A frame an exit left standing in one leaves the copy
/// as its callee returns, in the classes its scopes run in, which the install
/// had kept first (`held::keep_classes`), and goes on in its baseline code
/// (`docs/design/execution.md`, "Speculation", "Invalidation"). No
/// version is raised (`invalidate_copy`).
#[cfg(ns_jit)]
pub(crate) fn invalidate_applications(mutator: &mut Mutator<'_>, rebuilt: &[DispatchId]) {
    if rebuilt.is_empty() {
        return;
    }
    let rebuilt: std::collections::HashSet<DispatchId, crate::hash::IdentityBuildHasher> =
        rebuilt.iter().copied().collect();
    let stale =
        |key: CustomizationKey| rebuilt.contains(&key.receiver) || rebuilt.contains(&key.entered);
    // A request still pending would compile a copy for the old layout.
    let dropped = drop_stale_requests(mutator, &stale, InvalidationCause::Edit);
    let mut entries = Vec::new();
    #[cfg(debug_assertions)]
    mutator.jit.verify_dependents();
    // A copy keyed on a rebuilt application, and a copy of any key, the
    // uncustomized one too, whose arm or inlined scope relied on one:
    // what its lookup found, its layout or its outer structure may have
    // changed.
    let dependent = mutator.jit.copies_depending_on(&rebuilt);
    invalidate_dependent_copies(mutator, dependent, InvalidationCause::Edit, &mut entries);
    rearm_after_dropped_requests(mutator, dropped, None);
    refresh_cells_entering(mutator, entries);
    (mutator.jit).give_up_unlinked(|body| {
        body.tier == Tier::Optimized
            && (body.depended_on_guards().into_iter()).any(|guard| rebuilt.contains(&guard))
    });
    mutator.reclaim_unlinked();
}

/// Drops every pending request whose key `stale` says is stale, for
/// `cause`, answering each body a request was dropped for, once, with the
/// longest wait its dropped keys' rows earned (`CustomizedCopy::version`).
#[cfg(ns_jit)]
fn drop_stale_requests(
    mutator: &mut Mutator<'_>,
    stale: &dyn Fn(CustomizationKey) -> bool,
    cause: InvalidationCause,
) -> Vec<(Rc<CompiledCode>, u8)> {
    let mut dropped: Vec<(Rc<CompiledCode>, u8)> = Vec::new();
    let tracer = &mut mutator.jit.tracer;
    mutator.jit.optimization_requests.retain(|request| {
        let Some(key) = request.key.filter(|key| stale(*key)) else {
            return true;
        };
        if let Some(code) = request.code.upgrade() {
            // The request was traced; so is its end, which no install or
            // refusal will be.
            if tracer.traces(TraceCategory::Optimize) {
                tracer.record(Pending::about(
                    TraceCategory::Optimize,
                    &code,
                    PendingKind::OptimizationDropped {
                        key: Some(key),
                        cause,
                    },
                ));
            }
            let version = code.jit.copy_row(key).map_or(0, |row| row.version);
            match dropped
                .iter_mut()
                .find(|(known, _)| Rc::ptr_eq(known, &code))
            {
                Some((_, longest)) => *longest = (*longest).max(version),
                None => dropped.push((code, version)),
            }
        }
        false
    });
    dropped
}

/// Arms afresh, at the wait `dropped` names for it, the budget of each
/// body whose pending request `drop_stale_requests` dropped, unless a
/// request for the body is still pending or something armed the budget
/// since: the run-out that made the request parked the budget, which only
/// the request's install or refusal would have armed again, so that a
/// body left parked with nothing pending would never be requested again,
/// for any key, until a compaction cleared its row. A body whose copies
/// the same invalidation freed keeps the arming that freeing gave it.
///
/// In a full collection, `carried` is what the collection carries of each
/// body's budget to the id it has after it (`budgets_before_collection`),
/// read before this arming: it takes the arming too, or a body whose id
/// the collection frees would be parked again at its new id.
#[cfg(ns_jit)]
fn rearm_after_dropped_requests(
    mutator: &mut Mutator<'_>,
    dropped: Vec<(Rc<CompiledCode>, u8)>,
    mut carried: Option<&mut IdentityMap<usize, i64>>,
) {
    for (code, version) in dropped {
        let pending = mutator
            .jit
            .optimization_requests
            .iter()
            .any(|request| std::ptr::eq(request.code.as_ptr(), Rc::as_ptr(&code)));
        let parked =
            budget_left(&mutator.heap, &code) == Some(crate::heap::OPTIMIZATION_BUDGET_PARKED);
        if pending || !parked {
            continue;
        }
        let armed = rearm_optimization_budget(mutator, &code, version);
        if let Some(carried) = carried.as_deref_mut() {
            carried.insert(Rc::as_ptr(&code) as usize, armed);
        }
    }
}

/// Frees every optimized copy there is, customized or not: what a bulk
/// forward (`elementsOf:forwardIdentityToElementsOf:ifFail:`) does, since
/// a forwarded object may be the receiver a copy was verified for or
/// reached through any of its slots; `DISCARD_OPTIMIZED`'s rounds
/// free the same, but for the bodies backing off
/// (`invalidate_optimized_for_stress`). Freed at once, as
/// `invalidate_applications` frees, under frames that stand. A breakpoint
/// frees the same, for `cause`, when it
/// switches a method's fast path or patches a lazy slot's getter
/// (`free_for_patch`).
/// No version is raised (`invalidate_copy`).
#[cfg(ns_jit)]
pub(crate) fn invalidate_all_optimized(mutator: &mut Mutator<'_>, cause: InvalidationCause) {
    let mut entries = Vec::new();
    for code in mutator.jit.codes_with_optimized_bodies() {
        invalidate_copies_of(mutator, &code, &|_| true, true, cause, &mut entries);
    }
    refresh_cells_entering(mutator, entries);
    mutator
        .jit
        .give_up_unlinked(|body| body.tier == Tier::Optimized);
    mutator.reclaim_unlinked();
}

/// `DISCARD_OPTIMIZED`'s round (`NS_NEXT_STRESS_DISCARD_OPTIMIZED`), at
/// the run loop's safepoint once optimized code has spent the countdown
/// (`Stress::invalidation_due`), before what was requested
/// since the last one is installed: frees every body's copies as
/// `invalidate_all_optimized` does, but those of a body that sits this
/// round out (`StressBackOff`), and arms the countdown afresh. Nothing
/// outside the mode, or before the countdown is spent.
#[cfg(ns_jit)]
pub(crate) fn invalidate_optimized_for_stress(mutator: &mut Mutator<'_>) {
    #[cfg(test)]
    if mutator.jit.copies_freed_at_safepoints {
        invalidate_all_optimized(mutator, InvalidationCause::Stress);
    }
    if !mutator.stress.invalidation_due(&mutator.jit.machine_words) {
        return;
    }
    let mut freed = false;
    let mut entries = Vec::new();
    for code in mutator.jit.codes_with_optimized_bodies() {
        if mutator.stress.round_frees(&code) {
            freed = true;
            invalidate_copies_of(
                mutator,
                &code,
                &|_| true,
                true,
                InvalidationCause::Stress,
                &mut entries,
            );
        }
    }
    refresh_cells_entering(mutator, entries);
    mutator.reclaim_unlinked();
    mutator.stress.end_round(&mutator.jit.machine_words, freed);
}

/// Turns the stress mode `COMPILE_EARLY` on or off
/// (`Interpreter::set_stress`).
pub(crate) fn set_compile_early(mutator: &mut Mutator<'_>, enabled: bool) {
    mutator.stress.compile_early.set(enabled);
    mutator.jit.follow_compile_early(&mutator.stress);
}

/// Turns the stress mode `OPTIMIZE_EARLY` on or off
/// (`Interpreter::set_stress`): every budget armed already is armed at 0, or
/// at the budget last set.
pub(crate) fn set_optimize_early(mutator: &mut Mutator<'_>, enabled: bool) {
    mutator.stress.switch_optimize_early(enabled);
    let budget = mutator.jit.follow_optimize_early(&mutator.stress);
    rearm_all_budgets(mutator, budget);
}

/// Has the calls of optimized code go to the interpreter from now on, or no
/// more (`JitState::interprets_callees`). The caller invalidates the caches,
/// whose cells name bodies or none by it.
#[cfg(debug_assertions)]
pub(crate) fn set_interpret_callees(mutator: &mut Mutator<'_>, enabled: bool) {
    mutator.jit.interprets_callees = enabled;
}

/// Turns `mode`, which implies `OPTIMIZE_EARLY`, on with it or off without it
/// (`Interpreter::set_stress`). Optimized code compiled before keeps its points
/// uncounted.
pub(crate) fn set_implying(mutator: &mut Mutator<'_>, mode: ImplyingMode, enabled: bool) {
    mutator.stress.switch_implying(mode, enabled);
    let budget = if enabled {
        mutator.jit.follow_optimize_early(&mutator.stress)
    } else {
        mutator.jit.optimization_budget
    };
    let words = &mutator.jit.machine_words;
    match mode {
        ImplyingMode::ForceDeopts => mutator.stress.start_unseeded_countdown(words),
        ImplyingMode::DiscardOptimized => mutator.stress.arm_invalidation_count(words),
        ImplyingMode::ReenterLoops => {}
    }
    rearm_all_budgets(mutator, budget);
}

impl JitState {
    /// How many bodies the installed optimized copies of `code` inlined,
    /// counted once per copy that inlines each. For tests.
    pub(crate) fn inlined_bodies(&self, code: &CompiledCode) -> usize {
        let Some(lean) = self.installed(code).map(|_| code.jit.map.get()) else {
            return 0;
        };
        self.optimized_copies_of(lean)
            .into_iter()
            .map(|index| self.bodies[index as usize].dependencies.code_ids.len())
            .sum()
    }

    /// Lists the optimized copy installed at `index` under every
    /// application it depends on (`InstalledBody::depended_on_guards`).
    #[cfg(ns_jit)]
    fn list_dependents(&mut self, index: u32) {
        let body = &self.bodies[index as usize];
        let handle = CopyHandle {
            code: body.code.clone(),
            key: body.key,
        };
        let installation = body.installation;
        for guard in body.depended_on_guards() {
            self.dependents
                .entry(guard)
                .or_default()
                .insert(installation, handle.clone());
        }
    }

    /// The body and key of every installed optimized copy that depends on
    /// an application of `guards` -- by its recorded dependencies or its
    /// key -- each once, in the order they were installed, read from the dependency
    /// index (`dependents`).
    #[cfg(ns_jit)]
    pub(crate) fn copies_depending_on(
        &self,
        guards: &std::collections::HashSet<DispatchId, crate::hash::IdentityBuildHasher>,
    ) -> Dependents {
        // By installation, so ascending and each once.
        let handles: BTreeMap<&u64, &CopyHandle> = guards
            .iter()
            .filter_map(|guard| self.dependents.get(guard))
            .flatten()
            .collect();
        handles
            .into_values()
            .filter_map(|handle| Some((handle.code.upgrade()?, handle.key)))
            .collect()
    }

    /// A debug build's check that the dependency index lists exactly the
    /// installed optimized copies, each under exactly the applications it
    /// depends on: a copy missing from a list would survive the change
    /// of an application it relied on, and a freed one left in a list
    /// would be freed again under another copy's install.
    #[cfg(all(ns_jit, debug_assertions))]
    fn verify_dependents(&self) {
        let mut expected: IdentityMap<DispatchId, Vec<u64>> = IdentityMap::default();
        for body in &self.bodies {
            if !body.is_entrant() || body.tier != Tier::Optimized {
                continue;
            }
            for guard in body.depended_on_guards() {
                expected.entry(guard).or_default().push(body.installation);
            }
        }
        assert_eq!(
            expected.len(),
            self.dependents.len(),
            "internal: the dependency index lists other applications than the copies depend on"
        );
        for (guard, installations) in &mut expected {
            let listed: Vec<u64> = self
                .dependents
                .get(guard)
                .map_or_else(Vec::new, |handles| handles.keys().copied().collect());
            installations.sort_unstable();
            assert_eq!(
                *installations, listed,
                "internal: the dependency index lists other copies than depend on an application"
            );
        }
    }

    /// The body and key of every installed optimized copy whose dependencies
    /// `depends` answers true for: the scan for what the dependency index does
    /// not list, the inlined code ids.
    #[cfg(ns_jit)]
    fn copies_depending(&self, depends: impl Fn(&CopyDependencies) -> bool) -> Dependents {
        self.bodies
            .iter()
            .filter(|body| {
                body.is_entrant() && body.tier == Tier::Optimized && depends(&body.dependencies)
            })
            .filter_map(|body| Some((body.code.upgrade()?, body.key)))
            .collect()
    }

    /// Every live body with optimized code installed, each once, in the
    /// order their first such code was installed, which is the order an
    /// invalidation's events are traced in.
    #[cfg(ns_jit)]
    fn codes_with_optimized_bodies(&self) -> Vec<Rc<CompiledCode>> {
        let mut codes: Vec<Rc<CompiledCode>> = Vec::new();
        let mut known: HashSet<usize, IdentityBuildHasher> = HashSet::default();
        for body in &self.bodies {
            if !body.is_entrant() || body.tier != Tier::Optimized {
                continue;
            }
            if let Some(code) = body.code.upgrade()
                && known.insert(Rc::as_ptr(&code) as usize)
            {
                codes.push(code);
            }
        }
        codes
    }
}

/// Drops every key's row whose receiver's or entered application's id a
/// full collection reclaimed (`Mutator::reclaim_ids`), with its copy and
/// every pending request for it: the id is minted again for another
/// application, of another layout, which must meet neither the copy nor
/// what the row says of the dead one -- a refusal that would block the
/// new key for good, a version that would hold back its first copy, the
/// level and the application word its cells and dispatching rows would
/// match it by. A copy whose key lives keeps every application it relied
/// on (`copied_applications`), so a customized copy is freed here only
/// with its key's application, and an uncustomized one with an
/// application it relied on.
/// Run in the collection, between marking and compaction, where nothing
/// runs; it allocates nothing and moves nothing. No version is raised:
/// the row it would be raised in is gone. A body whose pending request it
/// dropped has its parked budget armed afresh at the plain wait
/// (`rearm_after_dropped_requests`), and `carried`, what the collection
/// carries of each body's budget to the id it has after it
/// (`budgets_before_collection`), takes the arming too. Every copy whose
/// dependencies name a reclaimed id (`CopyDependencies::applications`)
/// is freed as well, its key's row staying, and its body's budget armed
/// as an invalidation arms it, which `carried` takes too.
#[cfg(ns_jit)]
pub(crate) fn forget_freed_copies(
    mutator: &mut Mutator<'_>,
    freed: &crate::heap::reclaim::FreedIds,
    carried: &mut IdentityMap<usize, i64>,
) {
    if freed.guards.is_empty() {
        return;
    }
    let stale = |key: CustomizationKey| {
        freed.guards.contains(&key.receiver) || freed.guards.contains(&key.entered)
    };
    // The dropped key's row goes too, so its version is no wait of the
    // body's any more: the plain one.
    let dropped = drop_stale_requests(mutator, &stale, InvalidationCause::ReclaimedId)
        .into_iter()
        .map(|(code, _)| (code, 0))
        .collect();
    rearm_after_dropped_requests(mutator, dropped, Some(carried));
    let mut entries = Vec::new();
    for code in mutator.jit.customized_codes() {
        let keys: Vec<CustomizationKey> = code
            .jit
            .copies
            .borrow()
            .iter()
            .map(|copy| copy.key)
            .filter(|key| stale(*key))
            .collect();
        for key in keys {
            invalidate_copy(
                mutator,
                &code,
                Some(key),
                InvalidationCause::ReclaimedId,
                &mut entries,
            );
        }
        code.jit.copies.borrow_mut().retain(|copy| !stale(copy.key));
        code.jit.arrivals.borrow_mut().forget(stale);
    }
    // A type-case's arm tests a guard the collection mints again for
    // another application, which would run the inlined callee of the dead
    // one: its copy goes too, its key's row staying.
    let dependent = mutator.jit.copies_depending_on(&freed.guards);
    let armed = invalidate_dependent_copies(
        mutator,
        dependent,
        InvalidationCause::ReclaimedId,
        &mut entries,
    );
    carry_armings(armed, carried);
    mutator
        .jit
        .customized
        .retain(|code| code.upgrade().is_some_and(|code| code.jit.has_copies()));
    refresh_cells_entering(mutator, entries);
    mutator.reclaim_unlinked();
}

/// The code ids every live copy of optimized code inlined
/// (`CopyDependencies::code_ids`), which a full collection names beside
/// the running activations' (`Mutator::reclaim_ids`): an inlined method
/// may be run by no activation, every call of it inlined, and freeing its
/// id at every collection would free the copy that names its scopes by
/// it, throwing the tier's work away. Named, the id cannot go stale while
/// the copy lives, or a frame may still stand in it after it was unlinked;
/// once the copy is reclaimed -- freed by its applications or its key,
/// or with its baseline code -- nothing names the id, and a later
/// collection frees it.
#[cfg(ns_jit)]
pub(crate) fn inlined_code_ids(mutator: &Mutator<'_>) -> Vec<CodeId> {
    let mut code_ids = Vec::new();
    for body in &mutator.jit.bodies {
        if !body.is_reclaimed() && body.tier == Tier::Optimized {
            code_ids.extend_from_slice(&body.dependencies.code_ids);
        }
    }
    code_ids
}

/// The code id of every body that was unlinked and not reclaimed yet,
/// which a full collection names beside the running activations'
/// (`Mutator::reclaim_ids`): a frame may stand in the code, whose
/// descriptions name the frame's body by its id, however little else
/// still names the body. Its code and its method the body holds itself
/// (`InstalledBody::kept`). The frames a collection finds standing name
/// their bodies too (`standing::roots_into`); this holds the id for as long
/// as the code is kept, without asking who stands in it.
#[cfg(ns_jit)]
pub(crate) fn unlinked_code_ids(mutator: &Mutator<'_>) -> Vec<CodeId> {
    mutator
        .jit
        .unlinked
        .iter()
        .filter_map(|index| {
            let (code, _) = mutator.jit.kept_body(*index)?.kept.as_ref()?;
            mutator.heap.minted_code_id(code)
        })
        .collect()
}

/// Without a JIT no machine code is unlinked.
#[cfg(not(ns_jit))]
pub(crate) fn unlinked_code_ids(_mutator: &Mutator<'_>) -> Vec<CodeId> {
    Vec::new()
}

/// What a copy of optimized code names, all by their guards: every
/// application it relied on (`CopyDependencies::applications`), and the
/// receiver and the entered application of the key it roots them by.
pub(crate) struct CopiedApplications {
    /// The key both of whose applications must live, without the copy, for
    /// it to root what it relied on; `None` for a copy that was unlinked or
    /// that a frame stands in, which roots its applications, its key's among
    /// them, whatever lives.
    pub(crate) rooted_by: Option<CustomizationKey>,
    pub(crate) relied_on: Vec<DispatchId>,
}

/// What every live customized copy names, which a full collection keeps
/// once the copy's key lives without it (`Mutator::reclaim_ids`). A
/// nested class's class object is made per enclosing object, so its
/// application loses its last class object whenever no instance of the
/// enclosing class lives, though the program makes the next one at once:
/// kept, it is found again in the application cache under its id, and a
/// copy whose type-case arm tests it runs on instead of being freed and
/// compiled again (`docs/design/execution.md`, "Invalidation"). Only a
/// key that lives without the copy roots what it relied on: the copy's
/// entered application holds the mixin whose tree holds the copy's own
/// body, so a copy rooting its own key would keep a dead module alive
/// until a compaction of the zone freed it. A copy without a key, a
/// body's one uncustomized copy, roots nothing. An unlinked copy, keyed or
/// not, roots all it names: a frame may stand in it, and what the copy
/// speculated on must not be minted again for another application under
/// that frame; it is reclaimed once none stands there, so it keeps no
/// dead module alive. So does one a frame stands in while the collection
/// runs, unlinked or not (`standing`).
#[cfg(ns_jit)]
pub(crate) fn copied_applications(mutator: &Mutator<'_>) -> Vec<CopiedApplications> {
    mutator
        .jit
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| !body.is_reclaimed() && body.tier == Tier::Optimized)
        .filter_map(|(index, body)| {
            let stands = u32::try_from(index)
                .is_ok_and(|index| standing::bodies(&mutator.jit).binary_search(&index).is_ok());
            if stands || !body.is_entrant() {
                return Some(CopiedApplications {
                    rooted_by: None,
                    relied_on: body.depended_on_guards(),
                });
            }
            Some(CopiedApplications {
                rooted_by: Some(body.key?),
                relied_on: body.dependencies.applications.clone(),
            })
        })
        .collect()
}

/// Without a JIT no copy names an application.
#[cfg(not(ns_jit))]
pub(crate) fn copied_applications(_mutator: &Mutator<'_>) -> Vec<CopiedApplications> {
    Vec::new()
}

/// A debug build's check, after a full collection freed the code ids
/// nothing named, that every live copy's inlined code ids still name the
/// bodies it inlined (`inlined_code_ids`): a freed one would be minted
/// again for another body.
#[cfg(all(ns_jit, debug_assertions))]
pub(crate) fn verify_inlined_code_ids(mutator: &Mutator<'_>) {
    for body in &mutator.jit.bodies {
        if body.is_reclaimed() || body.tier != Tier::Optimized {
            continue;
        }
        let Some(metadata) = &body.metadata else {
            continue;
        };
        let dependencies = &body.dependencies;
        assert!(
            dependencies
                .code_ids
                .iter()
                .all(|code_id| mutator.heap.code(*code_id).is_some()),
            "internal: a code id a live copy names was reclaimed"
        );
        for held in metadata.scopes.iter().flatten().map(|scope| &scope.code) {
            assert!(
                dependencies.code_ids.iter().any(|code_id| {
                    mutator
                        .heap
                        .code(*code_id)
                        .is_some_and(|code| Rc::ptr_eq(&code, held))
                }),
                "internal: a live copy's inlined code id was reclaimed"
            );
        }
    }
}

/// Without a JIT no copy inlines a body.
#[cfg(not(ns_jit))]
pub(crate) fn inlined_code_ids(_mutator: &Mutator<'_>) -> Vec<CodeId> {
    Vec::new()
}

/// Without a JIT there is no optimized code to invalidate.
#[cfg(not(ns_jit))]
pub(crate) fn invalidate_applications(_mutator: &mut Mutator<'_>, _rebuilt: &[DispatchId]) {}

/// Without a JIT there is no optimized code to invalidate.
#[cfg(not(ns_jit))]
pub(crate) fn invalidate_all_optimized(
    _mutator: &mut Mutator<'_>,
    _cause: crate::trace_events::InvalidationCause,
) {
}

/// Without a JIT there is no optimized code to invalidate.
#[cfg(not(ns_jit))]
pub(crate) fn invalidate_optimized_for_stress(_mutator: &mut Mutator<'_>) {}

/// Without a JIT no body has a key's row.
#[cfg(not(ns_jit))]
pub(crate) fn forget_freed_copies(
    _mutator: &mut Mutator<'_>,
    _freed: &crate::heap::reclaim::FreedIds,
    _carried: &mut IdentityMap<usize, i64>,
) {
}

/// The budget a body is armed with for a copy at `version`: `budget` times
/// 4 to the version, saturating, Strongtalk's wait before a recompile
/// (`docs/design/execution.md`, "Speculation", "Versions and the refusal
/// for good"), so that a
/// copy compiled at its first run-out waits the plain budget and each
/// failure quadruples the next wait.
fn optimization_budget_after(budget: i64, version: u8) -> i64 {
    budget.saturating_mul(4_i64.saturating_pow(u32::from(version)))
}

impl JitState {
    /// The body the innermost frame of an exit that walked no frame -- the
    /// entry's own -- stood in: that of the code the exit names
    /// (`stubs::BlockWord::ExitCodeAddress`).
    #[cfg(ns_jit)]
    fn exited_body(&self, block: &EntryBlock) -> Option<BodyIndex> {
        let address = block.get(stubs::BlockWord::ExitCodeAddress.index());
        let installed = self.body_of(usize::try_from(address).ok()?)?;
        Some(installed.index)
    }

    /// Gives up every body unlinked but not reclaimed that `goes` is true of:
    /// one unlinked for no fault of its code, as an abandonment or a compaction
    /// unlinks, keeps its frames, but no index lists it any more, so that
    /// whoever changes what code relies on asks here beside. The caller has the
    /// frames asked about afterwards (`Mutator::reclaim_unlinked`), which is
    /// what has them told. One step an unlinked body.
    #[cfg(ns_jit)]
    fn give_up_unlinked(&mut self, goes: impl Fn(&InstalledBody) -> bool) {
        for index in &self.unlinked {
            let body = &mut self.bodies[*index as usize];
            if body.state == BodyState::NotEntrant && goes(body) {
                body.given_up = true;
            }
        }
    }

    /// Unlinks `code`'s optimized code for `key` alone (`optimized_for`), if
    /// it has some here, and forgets it in the slot -- the key's row
    /// staying -- answering its start for the cells that named it and the
    /// key it was compiled for, `None` for the uncustomized copy: its
    /// baseline code, its other copies, its twin and their exits stay.
    #[cfg(ns_jit)]
    fn unlink_optimized(
        &mut self,
        code: &CompiledCode,
        key: Option<CustomizationKey>,
    ) -> Option<(u32, Option<CustomizationKey>)> {
        let body = self.optimized_for(code, key)?;
        let (start, copy) = (body.start, body.key);
        let index = match copy {
            Some(copy) => code.jit.copy_row(copy).map(|row| row.body),
            None => Some(code.jit.optimized.get()),
        };
        let Some(index) = index else {
            unreachable!("internal: a live copy has its row");
        };
        self.bodies[index as usize].given_up = true;
        if standing::bodies(self).binary_search(&index).is_ok() {
            self.statistics.copies_freed_under_frames += 1;
        }
        // Its `deoptimize` event, the caller's, says why.
        self.unlink(index, None);
        match copy {
            Some(copy) => code.jit.set_copy_body(copy, NO_BODY),
            None => code.jit.optimized.set(NO_BODY),
        }
        Some((start, copy))
    }

    /// Unlinks `code`'s baseline code and the optimized code beside it -- its
    /// one copy and every customized one -- for `cause`, if it has machine
    /// code here (`JitState::unlink`), answering the addresses a cell may name of
    /// them -- each copy's start, sorted -- for the caller to write afresh
    /// once the slot says what it says now.
    #[cfg(ns_jit)]
    fn unlink_entered_code(&mut self, code: &CompiledCode, cause: FreeCause) -> Vec<u64> {
        let Some(lean) = self.installed(code).map(|_| code.jit.map.get()) else {
            return Vec::new();
        };
        let dispatching = self.bodies[lean as usize]
            .dispatching
            .map(|dispatching| self.bodies[lean as usize].start + dispatching.entry);
        let starts: Vec<u32> = std::iter::once(lean)
            .chain(self.optimized_copies_of(lean))
            .map(|index| self.bodies[index as usize].start)
            .chain(dispatching)
            .collect();
        self.unlink(code.jit.map.get(), Some(cause));
        let Some(zone) = self.zone.as_ref() else {
            return Vec::new();
        };
        let mut entries: Vec<u64> = starts
            .into_iter()
            .map(|start| zone.writer.zone().executable_address(CodeOffset(start)) as u64)
            .collect();
        entries.sort_unstable();
        entries
    }
}

/// Refuses `code` for good once the compiler refused its twin for a reason
/// no compaction removes (`JitSlot::twin_refused`): every activation that
/// reifies its frame in machine code would exit, so the body stays
/// interpreted, as a reifying body the compiler refused did before twins.
/// Its machine code and its twin's are freed, and every cell and machine
/// entry row that named it written afresh, as an abandonment does
/// (`abandon`); between entries only.
#[cfg(ns_jit)]
fn refuse_for_its_twin(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let entries = mutator
        .jit
        .unlink_entered_code(code, FreeCause::RefusedForItsTwin);
    if code.jit.state.get() != REFUSED {
        code.jit.refuse();
        mutator.jit.statistics.refused_bodies += 1;
        if mutator.jit.tracer.traces(TraceCategory::Compile) {
            mutator.jit.tracer.record(Pending::about(
                TraceCategory::Compile,
                code,
                PendingKind::RefusedForItsTwin,
            ));
        }
    }
    mutator.heap.forget_machine_entry(code);
    mutator
        .caches
        .refresh_cells_entering_any(&entries, &mutator.jit);
    mutator.reclaim_unlinked();
}

/// Frees what machine code `code` runs in, since a breakpoint patched or
/// restored one of its slots (`docs/design/debugger.md`, "Breakpoints by
/// body, and reclaimed code ids"): its baseline code, its twin and its
/// optimized copies, as an abandonment frees them (`abandon`), and every
/// optimized copy of another body that inlined it, found by its code id
/// among the copies' dependencies (`CopyDependencies::code_ids`), as an
/// invalidation frees them. Code compiled before the change runs the
/// slot as it was: past a breakpoint set since, or into an exit at one
/// removed since. The body counts its entries afresh, whatever it was --
/// compiled, abandoned or exiting at once -- unless it was refused for a
/// reason no patch changes, so that it is compiled again with the slots
/// as they are now, its patches lowered as exits (`baseline::compile`),
/// and is never left interpreted for good by a breakpoint. Every cell
/// that named the code freed is written afresh from its entry, and every
/// cell at all when the body was abandoned or exiting at once, since a
/// cell that refused its calls then refuses them no more. Only between
/// entries: at the run loop's safepoint, between runs, or in the
/// interpreter's own instruction, where compiled frames may stand below the
/// interpreter's, as while an install resolves a breakpoint again. The caller,
/// which may patch many bodies at once, gives up what such a frame may stand
/// in (`give_up_for_patches`) and reclaims what was unlinked
/// (`Mutator::reclaim_unlinked`) after the last of them, so that the unlinked
/// bodies and the frames are walked once.
#[cfg(ns_jit)]
pub(crate) fn free_for_patch(mutator: &mut Mutator<'_>, code: &Rc<CompiledCode>) {
    let mut entries = mutator.jit.unlink_entered_code(code, FreeCause::Breakpoint);
    let state = code.jit.state.get();
    // A cell names the stub that refuses the call of a body abandoned or
    // exiting at once, which a revival writes afresh everywhere
    // (`after_compile_trigger`).
    let refused_by_cells = code.jit.is_abandoned() || state == EXITS_AT_ONCE;
    if state != REFUSED {
        code.jit.forget();
    }
    mutator.heap.forget_machine_entry(code);
    if let Some(code_id) = mutator.heap.minted_code_id(code) {
        let dependent = mutator
            .jit
            .copies_depending(|dependencies| dependencies.code_ids.contains(&code_id));
        invalidate_dependent_copies(
            mutator,
            dependent,
            InvalidationCause::Breakpoint,
            &mut entries,
        );
    }
    // An inlined lazy slot's getter reads the slot without naming the
    // getter's code id (`AlwaysInlined::LazyGetter`), and so would answer
    // a filled slot past a breakpoint at the getter's first instruction:
    // a method breakpoint's entry and exit, which stand there. Every copy
    // goes, since none names the getter; a copy compiled while the patch
    // stands calls the getter (`tree::Walk::method`).
    let lazy_getter = code.instruction_count() > 0
        && matches!(
            code.instruction(0),
            crate::bytecode::Instruction::ReturnSlotIfFilled { .. }
        );
    refresh_cells_entering(mutator, entries);
    if lazy_getter {
        invalidate_all_optimized(mutator, InvalidationCause::Breakpoint);
    }
    if refused_by_cells {
        mutator.caches.refresh_all_cells(&mutator.jit);
    }
}

/// Has no frame go on in machine code that runs a body of `changed` as it was
/// before a breakpoint patched or restored one of its slots: every body
/// unlinked that was compiled from one, or inlined one, counts as given up, the
/// baseline code and its twin included, so that a frame standing in it leaves
/// it as its callee returns (`held::place_mark`) and goes on interpreted
/// (`materialize::write_baseline_frame`), until a loop's head switches it into
/// what the body is compiled to with the patch, or, out of optimized code, in
/// that at once. Unlinked just now (`free_for_patch`) or
/// long before, by an abandonment or a compaction. One pass over the unlinked
/// bodies, however many slots changed.
#[cfg(ns_jit)]
pub(crate) fn give_up_for_patches(mutator: &mut Mutator<'_>, changed: &[Rc<CompiledCode>]) {
    if changed.is_empty() {
        return;
    }
    let bodies: HashSet<usize, IdentityBuildHasher> =
        (changed.iter().map(|code| Rc::as_ptr(code) as usize)).collect();
    let code_ids: std::collections::BTreeSet<_> = changed
        .iter()
        .filter_map(|code| mutator.heap.minted_code_id(code))
        .map(CodeId::index)
        .collect();
    mutator.jit.give_up_unlinked(|body| {
        bodies.contains(&(body.code.as_ptr() as usize))
            || (body.dependencies.code_ids.iter()).any(|id| code_ids.contains(&id.index()))
    });
}

/// Without a JIT no machine code runs a patched slot.
#[cfg(not(ns_jit))]
pub(crate) fn free_for_patch(_mutator: &mut Mutator<'_>, _code: &Rc<CompiledCode>) {}

/// Without a JIT no frame stands in machine code.
#[cfg(not(ns_jit))]
pub(crate) fn give_up_for_patches(_mutator: &mut Mutator<'_>, _changed: &[Rc<CompiledCode>]) {}

#[cfg(not(ns_jit))]
fn run_machine_code(
    _mutator: &mut Mutator<'_>,
    _activation: ActivationReference,
    _register_base: RegisterBase,
    _entry: FrameEntry,
) -> Resumption {
    unreachable!("internal: no body has machine code without a JIT")
}

#[cfg(test)]
mod tests {
    use super::{CallReturn, JitSlot, ProgramCounterMap};

    #[test]
    fn the_jit_is_available_on_its_architectures() {
        let has_a_back_end = (cfg!(target_arch = "x86_64") && !cfg!(target_os = "macos"))
            || (cfg!(target_arch = "aarch64")
                && (cfg!(target_os = "linux") || cfg!(target_os = "macos")));
        assert_eq!(has_a_back_end, super::available());
    }

    #[test]
    fn a_program_counter_map_answers_both_ways() {
        let map = ProgramCounterMap::new(vec![0, 16, 16, 40], Vec::new());
        assert_eq!(map.machine_offset(1), Some(16));
        assert_eq!(map.machine_offset(4), None);
        assert_eq!(map.program_counter_at(0), Some(0));
        assert_eq!(
            map.program_counter_at(16),
            Some(2),
            "the one whose code runs there"
        );
        assert_eq!(map.program_counter_at(40), Some(3));
        assert_eq!(map.program_counter_at(20), None, "inside an instruction");
        assert_eq!(map.program_counter_at(41), None);
    }

    #[test]
    fn a_return_address_maps_to_the_send_whose_call_returns_there() {
        let map = ProgramCounterMap::new(
            vec![0, 16, 40, 64],
            vec![
                CallReturn {
                    machine_offset: 29,
                    program_counter: 1,
                },
                CallReturn {
                    machine_offset: 52,
                    program_counter: 2,
                },
            ],
        );
        assert_eq!(map.program_counter_of_return(29), Some(1));
        assert_eq!(map.program_counter_of_return(52), Some(2));
        assert_eq!(
            map.program_counter_of_return(16),
            None,
            "a start, not a return"
        );
        assert_eq!(map.program_counter_of_return(30), None);
        assert_eq!(map.program_counter_of_return(u32::MAX), None);
    }

    #[test]
    fn the_entries_a_revival_waits_for_double_up_to_their_cap() {
        use super::{REVIVAL_ENTRIES, revival_entries};
        assert_eq!(revival_entries(REVIVAL_ENTRIES, 1), 4096);
        assert_eq!(revival_entries(REVIVAL_ENTRIES, 2), 8192);
        assert_eq!(revival_entries(REVIVAL_ENTRIES, 5), 65_536);
        assert_eq!(revival_entries(REVIVAL_ENTRIES, 6), 65_536, "capped");
        assert_eq!(revival_entries(REVIVAL_ENTRIES, u32::MAX), 65_536);
        assert_eq!(
            revival_entries(u32::MAX, 5),
            65_536,
            "never past the states a slot has"
        );
        assert_eq!(revival_entries(0, 1), 1, "at least one");
    }

    #[test]
    fn a_decay_halves_the_abandonments() {
        let slot = JitSlot::default();
        for _ in 0..4 {
            slot.abandon(super::REVIVAL_ENTRIES);
        }
        assert_eq!(slot.entries_before_revival(), 32_768);
        slot.decay_exits();
        slot.abandon(super::REVIVAL_ENTRIES);
        assert_eq!(
            slot.entries_before_revival(),
            16_384,
            "the third abandonment's wait, after the halving"
        );
    }

    #[test]
    fn the_wait_grows_as_four_to_the_version() {
        use super::optimization_budget_after;
        assert_eq!(optimization_budget_after(240_000, 0), 240_000);
        assert_eq!(optimization_budget_after(240_000, 2), 3_840_000);
        assert_eq!(optimization_budget_after(0, 4), 0, "OPTIMIZE_EARLY's");
        assert_eq!(
            optimization_budget_after(i64::MAX / 2, 3),
            i64::MAX,
            "saturating"
        );
    }

    /// A row for one key, as a run-out makes it.
    fn row_of_a_key() -> (JitSlot, super::CustomizationKey) {
        use crate::mixin::DispatchId;
        let key = super::CustomizationKey {
            receiver: DispatchId::from_counter(DispatchId::FIRST_MINTED),
            entered: DispatchId::from_counter(DispatchId::FIRST_MINTED + 1),
        };
        let slot = JitSlot::default();
        slot.copies.borrow_mut().push(super::CustomizedCopy {
            key,
            body: super::NO_BODY,
            version: 0,
            traps: 0,
            refused: false,
            level: Some(0),
            entered_word: 0,
        });
        (slot, key)
    }

    #[test]
    fn a_decay_halves_a_copy_s_traps() {
        let (slot, key) = row_of_a_key();
        for traps in 1..=4 {
            assert_eq!(slot.count_trap(Some(key)), traps);
            assert_eq!(slot.count_trap(None), traps);
        }
        slot.raise_version(Some(key));
        slot.raise_version(None);
        for _ in 0..4 {
            slot.count_trap(Some(key));
            slot.count_trap(None);
        }
        slot.decay_exits();
        let row = slot.copy_row(key).expect("the row");
        assert_eq!(row.traps, 2);
        assert_eq!(slot.optimized_traps.get(), 2);
        assert_eq!(row.version, 1, "a version never decays");
        assert_eq!(slot.optimized_version.get(), 1);
    }

    /// A key's versions climb to one past `LAST_VERSION`, each counting
    /// its traps from none, and a failure there refuses the key for good,
    /// as it refuses the uncustomized copy.
    #[test]
    fn a_failure_past_the_last_version_refuses_for_good() {
        use super::LAST_VERSION;
        let (slot, key) = row_of_a_key();
        for version in 1..=LAST_VERSION + 1 {
            slot.count_trap(Some(key));
            slot.count_trap(None);
            assert_eq!(slot.raise_version(Some(key)), Some(version));
            assert_eq!(slot.raise_version(None), Some(version));
            assert_eq!(slot.copy_row(key).expect("the row").traps, 0);
            assert_eq!(slot.optimized_traps.get(), 0);
        }
        assert_eq!(slot.optimized_version(Some(key)), LAST_VERSION + 1);
        assert!(!slot.copy_row(key).expect("the row").refused);
        assert!(!slot.optimized_refused.get());
        assert_eq!(slot.raise_version(Some(key)), None);
        assert_eq!(slot.raise_version(None), None);
        let row = slot.copy_row(key).expect("the row");
        assert!(row.refused);
        assert_eq!(row.version, LAST_VERSION + 1, "kept where it failed");
        assert!(slot.optimized_refused.get());
    }

    #[test]
    fn a_copy_speculates_up_to_its_last_version() {
        use super::LAST_VERSION;
        use super::optimizing::Speculation;
        assert_eq!(Speculation::at_version(0), Speculation::Traps);
        assert_eq!(Speculation::at_version(LAST_VERSION), Speculation::Traps);
        assert_eq!(Speculation::at_version(LAST_VERSION + 1), Speculation::None);
    }

    #[test]
    fn a_push_counts_an_abandoned_body_inline_and_arms_only_the_revival() {
        let slot = JitSlot::default();
        for _ in 0..5 {
            slot.abandon(super::REVIVAL_ENTRIES);
        }
        assert_eq!(slot.entries_before_revival(), 65_536, "the longest wait");
        for entry in 1..65_536 {
            assert!(!slot.push_is_armed(), "entry {entry} is counted inline");
        }
        assert_eq!(slot.entries_before_revival(), 1);
        assert!(slot.push_is_armed(), "the entry that revives it");
        assert!(slot.push_is_armed(), "until `entered` revives it");
        assert!(slot.is_abandoned());
    }

    #[test]
    fn an_abandoned_body_is_unarmed_and_its_compile_counts_exits_afresh() {
        let slot = JitSlot::default();
        let offsets = [ns_memory::CodeOffset(64), ns_memory::CodeOffset(80)];
        slot.compiled(7, offsets, 3);
        for _ in 0..super::EXIT_BUDGET - 1 {
            assert!(!slot.note_exit());
        }
        assert!(slot.note_exit(), "the budget is spent");
        slot.abandon(super::REVIVAL_ENTRIES);
        assert!(!slot.push_is_armed(), "a push counts its entry inline");
        assert!(!slot.is_compiled());
        assert_eq!(slot.entries_before_revival(), 4095);
        assert_eq!(format!("{slot:?}"), "JitSlot::Abandoned(64)");
        slot.compiled(8, offsets, 4);
        assert!(
            !slot.note_exit(),
            "a compile into another zone counts afresh"
        );
    }

    #[test]
    fn a_copied_slot_counts_afresh() {
        let slot = JitSlot::default();
        let offsets = [ns_memory::CodeOffset(64), ns_memory::CodeOffset(80)];
        slot.compiled(7, offsets, 3);
        assert_eq!(
            format!("{slot:?}"),
            "JitSlot::Compiled { zone: 7, offset: 64, first_instruction: 80, map: 3 }"
        );
        assert!(slot.push_is_armed(), "a push enters every compiled body");
        assert!(slot.is_compiled());
        assert_eq!(format!("{:?}", slot.clone()), "JitSlot::Counting(0)");
        slot.refuse();
        assert!(!slot.push_is_armed());
        assert_eq!(format!("{slot:?}"), "JitSlot::Refused");
    }

    /// The machine-code tests, where the build emits machine code.
    #[cfg(ns_jit)]
    pub(in crate::jit) mod machine {
        use crate::StressMode;
        use std::rc::Rc;

        use ns_memory::Leaf;

        use crate::bytecode::{CodeKind, CompiledCode, Instruction, Literal};
        use crate::heap::Immediate;
        use crate::interpreter::FeedbackBase;
        use crate::interpreter::Interpreter;
        use crate::jit::macro_assembler::{Abi, LeafArgument, LeafIndex, MacroAssembler};
        use crate::jit::stubs::testing::run_in;
        use crate::jit::stubs::{ExitKind, MachineExit};
        use ns_memory::CodeOffset;

        use crate::jit::{JitState, compile_twin, install, machine_entry, note_entry};

        fn body() -> Rc<CompiledCode> {
            Rc::new(CompiledCode::new(
                CodeKind::Method,
                vec![
                    Instruction::LoadLiteral {
                        destination: 14,
                        literal: Literal::SmallInteger(3),
                    },
                    Instruction::Return { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ))
        }

        /// A body whose first instruction, an error the interpreter raises,
        /// is an exit.
        fn body_exiting_at_once() -> Rc<CompiledCode> {
            Rc::new(CompiledCode::new(
                CodeKind::Method,
                vec![Instruction::SignalNonBoolean { register: 14 }],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ))
        }

        /// A body whose template is followed by an exit.
        fn body_exiting_after_a_template() -> Rc<CompiledCode> {
            Rc::new(CompiledCode::new(
                CodeKind::Method,
                vec![
                    Instruction::LoadLiteral {
                        destination: 14,
                        literal: Literal::SmallInteger(3),
                    },
                    Instruction::SignalNonBoolean { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ))
        }

        /// An interpreter with the JIT on and the stress mode `OPTIMIZE_EARLY`
        /// off, whatever the environment says, for the tests that pin the
        /// budget's own arithmetic and the second entry's compile, both of
        /// which the mode overrides by design: what the boot did under it
        /// -- its requests and their optimizations -- forgotten, so that
        /// the counts are the test's own.
        fn pinning_the_budget() -> Interpreter {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` patched is neither
            // optimized nor inlined, and its baseline code exits at every
            // statement.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::OptimizeEarly, false);
            interpreter.enter(|mutator| {
                mutator.jit.optimization_requests.clear();
                mutator.jit.statistics = super::super::JitStatistics::default();
            });
            interpreter
        }

        /// A body whose templates jump back before its return: a loop that
        /// runs while its register holds `true`, which it never does.
        pub(in crate::jit) fn body_with_a_loop() -> Rc<CompiledCode> {
            Rc::new(CompiledCode::new(
                CodeKind::Method,
                vec![
                    Instruction::LoadLiteral {
                        destination: 14,
                        literal: Literal::Boolean(false),
                    },
                    Instruction::BranchIfTrue {
                        register: 14,
                        target: 0,
                    },
                    Instruction::Return { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ))
        }

        /// The size of a zone with `room` bytes past its stubs: a test that
        /// fills a zone fixes the room, since the stubs' size is the
        /// architecture's and its ABI's.
        fn zone_bytes_with_room(room: usize) -> usize {
            let state = JitState::for_test(1 << 20, true);
            let zone = state.zone.as_ref().expect("a zone");
            zone.next_offset as usize + room
        }

        pub(in crate::jit) fn enter_twice(state: &mut JitState, code: &Rc<CompiledCode>) {
            note_entry(
                state,
                code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            note_entry(
                state,
                code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
        }

        /// A body whose code runs straight to its return is compiled, and
        /// entered at a push as at a send.
        #[test]
        fn a_body_that_runs_to_a_return_is_compiled() {
            let mut state = JitState::for_test(1 << 16, false);
            let code = body();
            enter_twice(&mut state, &code);
            assert!(machine_entry(&state, &code).is_some());
            assert!(code.jit.push_is_armed(), "a push enters it");
            assert!(state.is_entered_here(&code));
            assert!(
                state
                    .interpreter_entry(&code, FeedbackBase::NOT_ASSIGNED, 0)
                    .is_some()
            );
            assert_eq!(state.statistics().compiled_bodies, 1);
            assert_eq!(state.statistics().bodies_exiting_at_once, 0);
        }

        #[test]
        fn a_body_exiting_at_once_is_never_entered() {
            let mut state = JitState::for_test(1 << 16, false);
            let exiting_at_once = body_exiting_at_once();
            let exiting_after_a_template = body_exiting_after_a_template();
            for code in [&exiting_at_once, &exiting_after_a_template] {
                enter_twice(&mut state, code);
                assert_eq!(format!("{:?}", code.jit), "JitSlot::ExitsAtOnce");
                assert!(!code.jit.push_is_armed(), "a push leaves it alone");
                assert_eq!(machine_entry(&state, code), None);
            }
            let statistics = state.statistics();
            assert_eq!(statistics.bodies_exiting_at_once, 2);
            assert_eq!(statistics.compiled_bodies, 0);
            assert_eq!(statistics.refused_bodies, 0);
        }

        #[test]
        fn a_body_that_can_jump_back_before_it_leaves_is_compiled() {
            let mut state = JitState::for_test(1 << 16, false);
            let code = body_with_a_loop();
            enter_twice(&mut state, &code);
            assert!(machine_entry(&state, &code).is_some());
            assert!(code.jit.push_is_armed(), "a push enters it");
            assert!(
                state
                    .interpreter_entry(&code, FeedbackBase::NOT_ASSIGNED, 0)
                    .is_some()
            );
            assert_eq!(state.statistics().compiled_bodies, 1);
            assert_eq!(state.statistics().bodies_exiting_at_once, 0);
        }

        #[test]
        fn a_disabled_jit_refuses_a_body_at_its_first_entry() {
            let mut state = JitState::for_test(1 << 16, true);
            let code = body();
            let _ = state.set_enabled(false);
            note_entry(
                &mut state,
                &code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            assert_eq!(format!("{:?}", code.jit), "JitSlot::Refused");
            assert!(
                !code.jit.push_is_armed(),
                "a later push pays only the compare"
            );
            assert_eq!(state.statistics().refused_bodies, 1);
            let _ = state.set_enabled(true);
            note_entry(
                &mut state,
                &code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            assert_eq!(machine_entry(&state, &code), None, "not revived");
            assert_eq!(state.statistics().refused_bodies, 1);
            assert_eq!(state.statistics().compiled_bodies, 0);
        }

        /// An abandoned body counts its pushes inline and reaches `entered`
        /// only at the one that would revive it, so switching the JIT off
        /// refuses it at once: no push pays the count while the JIT is off,
        /// and turning it on again revives nothing entered meanwhile.
        #[test]
        fn a_disabled_jit_refuses_an_abandoned_body_for_good() {
            let mut state = JitState::for_test(1 << 16, true);
            let code = body();
            enter_twice(&mut state, &code);
            assert!(machine_entry(&state, &code).is_some());
            code.jit.abandon(state.revival_base);
            state.abandoned.push(Rc::downgrade(&code));
            let refused = state.statistics().refused_bodies;
            let _ = state.set_enabled(false);
            assert_eq!(format!("{:?}", code.jit), "JitSlot::Refused");
            assert_eq!(state.statistics().refused_bodies, refused + 1);
            let _ = state.set_enabled(true);
            for _ in 0..super::super::REVIVAL_ENTRIES {
                assert!(!code.jit.push_is_armed(), "a refused push pays the compare");
            }
            assert!(!state.decay_exits(), "nothing to revive");
            assert_eq!(format!("{:?}", code.jit), "JitSlot::Refused");
        }

        /// A replaced zone keeps an abandoned body abandoned, to be revived
        /// into the new zone; a replacement that leaves the JIT off, its
        /// zone not reserved, refuses it as switching the JIT off does.
        #[test]
        fn a_replaced_zone_refuses_an_abandoned_body_only_when_the_jit_is_left_off() {
            let mut state = JitState::for_test(1 << 16, true);
            let code = body();
            enter_twice(&mut state, &code);
            code.jit.abandon(state.revival_base);
            state.abandoned.push(Rc::downgrade(&code));
            state.replace_zone(1 << 16);
            assert!(state.is_enabled());
            assert!(
                code.jit.is_abandoned(),
                "kept, to be revived into the new zone"
            );
            let refused = state.statistics().refused_bodies;
            state.replace_zone(16);
            assert!(!state.is_enabled(), "the stubs do not fit");
            assert_eq!(format!("{:?}", code.jit), "JitSlot::Refused");
            assert_eq!(state.statistics().refused_bodies, refused + 1);
        }

        #[test]
        fn a_body_compiled_into_another_zone_is_compiled_again() {
            let mut first = JitState::for_test(1 << 16, true);
            let mut second = JitState::for_test(1 << 16, true);
            let code = body();
            enter_twice(&mut first, &code);
            assert!(machine_entry(&first, &code).is_some());
            assert_eq!(
                machine_entry(&second, &code),
                None,
                "an offset into the first zone means nothing in the second"
            );
            note_entry(
                &mut second,
                &code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            assert!(machine_entry(&second, &code).is_some());
            assert_eq!(machine_entry(&first, &code), None);
            assert_eq!(second.statistics().compiled_bodies, 1);
        }

        /// What the leaf that compiles a body while machine code runs is
        /// handed: the JIT's state, as a miss leaf reaches it through the
        /// mutator, and the body it compiles.
        struct Compiling {
            state: JitState,
            code: Rc<CompiledCode>,
        }

        fn compile_the_body(context: &mut Compiling, _arguments: [u64; 3]) -> u64 {
            enter_twice(&mut context.state, &context.code);
            0
        }

        #[test]
        fn a_leaf_can_install_while_machine_code_runs() {
            let mut context = Compiling {
                state: JitState::for_test(1 << 16, false),
                code: body_with_a_loop(),
            };
            let mut macro_assembler = MacroAssembler::new(Abi::host());
            macro_assembler.call_leaf(LeafIndex(0), [LeafArgument::Immediate(0); 3]);
            macro_assembler.exit(ExitKind::Reexecute, 0);
            let caller = macro_assembler.finish().expect("assembled");
            let zone = context.state.zone.as_mut().expect("a zone");
            let caller = install(zone, &caller.bytes).expect("installed");
            let stubs = [zone.entry_stub, zone.exit_stub];
            let executable = Rc::clone(zone.writer.zone());
            let mut frame = [0u64; 16];
            let leaves: [Leaf<Compiling>; 1] = [compile_the_body];
            let (exit, _) = run_in(
                &executable,
                stubs,
                caller,
                (&mut frame, 0, None),
                false,
                &mut context,
                &leaves,
                &[],
            );
            assert_eq!(exit, MachineExit::Reexecute { program_counter: 0 });
            let entry = context
                .state
                .interpreter_entry(&context.code, FeedbackBase::NOT_ASSIGNED, 0)
                .expect("compiled and installed while the caller ran");
            // Its next push enters it: the loop's test fails, and its
            // return hands the value back to the entry stub.
            let (exit, _) = run_in(
                &executable,
                stubs,
                entry,
                (&mut frame, 0, Some((0, 15))),
                false,
                &mut (),
                &[],
                &[],
            );
            assert_eq!(
                exit,
                MachineExit::Returned {
                    value: Immediate::boolean(false).bits()
                }
            );
            assert_eq!(frame[14], Immediate::boolean(false).bits());
        }

        #[test]
        fn a_zone_laid_out_with_paddings_starts_its_stubs_and_bodies_there() {
            let writer = ns_memory::CodeZone::reserve(1 << 16).expect("a zone");
            let mut zone = crate::jit::zone_with_paddings(writer, 1 << 16, 208, 48).expect("fits");
            assert_eq!(zone.entry_stub.0, 208, "the first stub");
            let plain = ns_memory::CodeZone::reserve(1 << 16).expect("a zone");
            let plain = crate::jit::zone_with_paddings(plain, 1 << 16, 0, 0).expect("fits");
            assert_eq!(zone.bodies_start, plain.bodies_start + 208 + 48);
            assert_eq!(zone.next_offset, zone.bodies_start);
            let first = install(&mut zone, &[0x90; 8]).expect("room");
            assert_eq!(first.0, zone.bodies_start, "the first body, padded");
        }

        #[test]
        fn the_protocol_s_three_builds_have_distinct_phases() {
            // (stub padding, body padding) of builds a, b and c
            // (`measuring-performance`).
            let builds = [(0u32, 0u32), (208, 32), (96, 176)];
            for (index, (stubs, bodies)) in builds.iter().enumerate() {
                assert!(stubs % 16 == 0 && bodies % 16 == 0);
                for (other_stubs, other_bodies) in &builds[index + 1..] {
                    assert_ne!(stubs % 64, other_stubs % 64, "the stubs' phases");
                    assert_ne!(
                        (stubs + bodies) % 64,
                        (other_stubs + other_bodies) % 64,
                        "the bodies' phases"
                    );
                }
            }
        }

        #[test]
        fn a_padding_is_a_multiple_of_sixteen_up_to_4096() {
            use crate::jit::padding_from;
            assert_eq!(padding_from(None), 0);
            assert_eq!(padding_from(Some("0")), 0);
            assert_eq!(padding_from(Some("16")), 16);
            assert_eq!(padding_from(Some("4096")), 4096);
            for text in ["17", "4112", "x", ""] {
                let outcome = std::panic::catch_unwind(|| padding_from(Some(text)));
                assert!(outcome.is_err(), "{text:?} is refused");
            }
        }

        /// A lookup by an address inside the code, which the step and
        /// initializer leaves make, searches the installed bodies once per
        /// address, and its remembered answer is never trusted past the
        /// body's being freed.
        #[test]
        fn a_lookup_by_a_code_address_searches_once_and_never_answers_a_freed_body() {
            let mut state = JitState::for_test(1 << 16, false);
            let first = body_with_a_loop();
            let second = body_with_a_loop();
            enter_twice(&mut state, &first);
            enter_twice(&mut state, &second);
            let zone = state.zone.as_ref().expect("a zone");
            let address = |code: &Rc<CompiledCode>| {
                let start = machine_entry(&state, code).expect("compiled");
                zone.writer.zone().executable_address(start) + 8
            };
            let (inside_first, inside_second) = (address(&first), address(&second));
            let searches = |state: &JitState| state.body_lookup.searches.get();
            // The offset `installed_index_at` keys the entry by: the byte
            // before the address, as a return address names its call.
            let offset_of = |state: &JitState, address: usize| {
                let zone = state.zone.as_ref().expect("a zone");
                let base = zone.writer.zone().executable_address(CodeOffset(0));
                u32::try_from(address - base - 1).expect("inside the zone")
            };
            assert_eq!(state.installed_index_at(inside_first), Some(0));
            assert_eq!(searches(&state), 1);
            for _ in 0..3 {
                assert_eq!(state.installed_index_at(inside_first), Some(0));
            }
            assert_eq!(searches(&state), 1, "answered without a search");
            assert_eq!(state.installed_index_at(inside_second), Some(1));
            assert_eq!(state.installed_index_at(inside_second), Some(1));
            assert_eq!(searches(&state), 2);
            // An entry naming a live body that no longer holds the address
            // -- as after a compaction renumbered `bodies` -- or no body at
            // all is not taken: the search answers the body holding it.
            for stale in [2, 99] {
                let (entry, other) = state
                    .body_lookup
                    .entries_of(offset_of(&state, inside_first));
                entry.set(stale);
                other.set(stale);
                assert_eq!(
                    state.installed_index_at(inside_first),
                    Some(0),
                    "the body holding the address, not the remembered {}",
                    stale - 1
                );
            }
            assert_eq!(searches(&state), 4);
            state.bodies[0].state = crate::jit::BodyState::NotEntrant;
            assert_eq!(
                state.installed_index_at(inside_first),
                Some(0),
                "a frame may stand in it"
            );
            state.bodies[0].state = crate::jit::BodyState::Reclaimed;
            assert_eq!(state.installed_index_at(inside_first), None, "reclaimed");
        }

        /// Offsets that meet in a pair of the body lookup's entries agree on
        /// which of the two is the first: each one's body, written into the
        /// first, moves the other's to the second rather than over it, so
        /// that two leaf calls of a loop that meet keep both bodies found.
        #[test]
        fn offsets_meeting_in_a_pair_of_entries_agree_on_its_first() {
            let lookup = crate::jit::BodyLookup::default();
            let pair_of = |offset: u32| {
                let (first, second) = lookup.entries_of(offset);
                (std::ptr::from_ref(first), std::ptr::from_ref(second))
            };
            let base = pair_of(0);
            let meeting: Vec<u32> = (1..200_000)
                .filter(|offset| {
                    let (first, second) = pair_of(*offset);
                    first == base.1 || second == base.0 || (first, second) == base
                })
                .collect();
            assert!(meeting.len() > 1, "offsets meet in the pair");
            for offset in meeting {
                assert_eq!(pair_of(offset), base, "offset {offset}");
            }
        }

        #[test]
        fn every_return_address_into_an_installed_body_names_it() {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.enter(|mutator| every_return_address_names_its_body(&mut mutator.heap));
        }

        fn every_return_address_names_its_body(heap: &mut crate::heap::Heap<'_>) {
            let mut state = JitState::for_test(1 << 16, false);
            let first = body_with_a_loop();
            let second = body_with_a_loop();
            enter_twice(&mut state, &first);
            enter_twice(&mut state, &second);
            let third = body_with_a_loop();
            enter_twice(&mut state, &third);
            let zone = state.zone.as_ref().expect("a zone");
            let address = |offset| zone.writer.zone().executable_address(offset);
            let first_start = address(machine_entry(&state, &first).expect("compiled"));
            let second_start = address(machine_entry(&state, &second).expect("compiled"));
            let third_start = address(machine_entry(&state, &third).expect("compiled"));
            let length =
                |index: usize| (state.bodies[index].end - state.bodies[index].start) as usize;
            for (start, end, code) in [
                (first_start, first_start + length(0), &first),
                (second_start, second_start + length(1), &second),
            ] {
                // A return address lies past its call, so one at the body's
                // very end still names it, and one at its start does not.
                for return_address in [start + 1, (start + end) / 2, end] {
                    let (code_id, map) = state.body_at(return_address, heap).expect("in a body");
                    let named = heap.code(code_id).expect("a live row");
                    assert!(Rc::ptr_eq(&named, code), "its own body");
                    assert!(
                        map.machine_offset(0).is_some_and(|start| start > 0),
                        "past the prologue"
                    );
                    assert_eq!(state.body_start(return_address), Some(start));
                }
            }
            assert!(
                state.body_at(first_start, heap).is_none(),
                "the stubs' code, or the padding after them"
            );
            assert!(
                state
                    .body_at(address(ns_memory::CodeOffset(1)), heap)
                    .is_none()
            );
            assert!(state.body_at(0, heap).is_none(), "outside the zone");
            // A body that died answers nothing, never another body. (The
            // two above live on in the heap's code rows, which `body_at`
            // registered them in, until a full collection.)
            drop(third);
            assert!(state.body_at(third_start + 1, heap).is_none());
            assert!(state.body_at(second_start + 1, heap).is_some());
        }

        /// A body's row is armed with the budget when its baseline code is
        /// installed, before the code runs, and its data word names the
        /// row; a spend that ran the armed row out parks the row and
        /// answers the optimization due, which the exit that follows
        /// requests once its walk has found the frame to request
        /// (`find_recompilee`), while a spend from the unpointed budget, or
        /// from a row cleared since, points the word and arms the row and
        /// asks for nothing.
        #[test]
        fn a_budget_that_runs_out_asks_for_its_body_s_optimization() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::jit::OPTIMIZATION_BUDGET)
                );
                let index = code.jit.map.get();
                let word = |mutator: &crate::interpreter::Mutator<'_>| {
                    let body = &mutator.jit.bodies[index as usize];
                    let offset = body.start + body.budget_word.expect("a budget word");
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    let bytes = zone
                        .writer
                        .bytes(offset..offset + 8)
                        .expect("committed")
                        .to_vec();
                    u64::from_le_bytes(bytes.try_into().expect("a word"))
                };
                let row = mutator.heap.optimization_budget_of(&code).address;
                assert_eq!(word(mutator), row, "pointed at install");
                let inside = {
                    let body = &mutator.jit.bodies[index as usize];
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start + 1))
                };
                let unpointed = mutator.jit.unpointed_budget_address();
                assert!(
                    !crate::jit::budget_spent(
                        mutator,
                        unpointed,
                        0,
                        inside,
                        crate::jit::macro_assembler::Spend::BackJump
                    ),
                    "a spend from the unpointed budget"
                );
                assert_eq!(word(mutator), row, "pointed again");
                assert!(crate::jit::budget_spent(
                    mutator,
                    row,
                    0,
                    inside,
                    crate::jit::macro_assembler::Spend::BackJump
                ));
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::heap::OPTIMIZATION_BUDGET_PARKED)
                );
                assert!(
                    mutator.jit.optimization_requests.is_empty(),
                    "the exit's to request"
                );
                mutator.heap.forget_optimization_budget(&code);
                assert!(
                    !crate::jit::budget_spent(
                        mutator,
                        row,
                        0,
                        inside,
                        crate::jit::macro_assembler::Spend::BackJump
                    ),
                    "a cleared row asks for nothing"
                );
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "a cleared row is armed afresh"
                );
                assert_eq!(mutator.jit.statistics.optimization_requests, 0);
            });
        }

        /// Which exits count against an exit budget: an exit at an
        /// instruction and a refused push, but no push refused for a real
        /// safepoint request at the depth limit word -- the request lowered
        /// it, whatever the depth -- nor one refused for the inlined scopes
        /// of optimized code, nor a call refused for an uncompiled callee,
        /// nor a call of a builtin operation, nor a forced exit, nor an exit
        /// the debugger made, nor any exit under the stress mode
        /// `COMPILE_EARLY`; and never a poll, a trap or a budget's run-out.
        #[test]
        fn only_exits_that_say_something_of_the_code_count() {
            use crate::jit::stubs::MachineExit;
            use crate::jit::{ExitCircumstances, exit_counts};
            let plain = ExitCircumstances::default();
            let at_the_bound = MachineExit::PushRefused {
                at_the_bound: true,
                for_its_inlining: false,
            };
            let refused = MachineExit::PushRefused {
                at_the_bound: false,
                for_its_inlining: false,
            };
            let reexecute = MachineExit::Reexecute { program_counter: 3 };
            assert!(exit_counts(reexecute, plain));
            assert!(exit_counts(refused, plain));
            assert!(exit_counts(at_the_bound, plain), "the depth limit itself");
            let requested = ExitCircumstances {
                real_request: true,
                ..plain
            };
            assert!(
                !exit_counts(at_the_bound, requested),
                "refused for a request"
            );
            assert!(exit_counts(refused, requested));
            let inlining = MachineExit::PushRefused {
                at_the_bound: false,
                for_its_inlining: true,
            };
            assert!(!exit_counts(inlining, plain));
            let uncompiled = ExitCircumstances {
                refused_for_an_uncompiled_callee: true,
                ..plain
            };
            assert!(!exit_counts(refused, uncompiled));
            assert!(exit_counts(at_the_bound, uncompiled));
            let operation = ExitCircumstances {
                at_a_builtin_operation: true,
                ..plain
            };
            assert!(!exit_counts(refused, operation));
            assert!(!exit_counts(reexecute, operation));
            assert!(
                exit_counts(at_the_bound, operation),
                "the limit, not the operation"
            );
            let forced = ExitCircumstances {
                forced: true,
                ..plain
            };
            assert!(!exit_counts(reexecute, forced));
            let stress = ExitCircumstances {
                installed_whatever_it_exits_at: true,
                ..plain
            };
            assert!(!exit_counts(reexecute, stress));
            let for_the_debugger = ExitCircumstances {
                for_the_debugger: true,
                ..plain
            };
            assert!(!exit_counts(reexecute, for_the_debugger));
            for exit in [
                MachineExit::Safepoint { program_counter: 3 },
                MachineExit::Trap {
                    program_counter: 3,
                    site: 0,
                },
                MachineExit::BudgetSpent { program_counter: 3 },
            ] {
                assert!(!exit_counts(exit, plain), "{exit:?}");
            }
        }

        /// A run-out of a body optimized as one copy, by a frame that went
        /// on mid-body in its baseline code once the copy was installed,
        /// asks for no compile -- no request `optimize` would drop -- but
        /// for the switch into the copy: the leaf answers the exit, which
        /// the run loop's next backward jump of the frame follows into
        /// the copy, and the install armed the row to run out at once.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn a_body_with_its_one_copy_installed_asks_for_the_switch() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert!(
                    mutator.jit.optimized(&code).is_some(),
                    "the copy is installed"
                );
                let index = code.jit.map.get();
                let inside = {
                    let body = &mutator.jit.bodies[index as usize];
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start + 1))
                };
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(0),
                    "the install arms the row to run out at once"
                );
                let row = mutator.heap.optimization_budget_of(&code).address;
                assert!(crate::jit::budget_spent(
                    mutator,
                    row,
                    0,
                    inside,
                    crate::jit::macro_assembler::Spend::BackJump
                ));
                assert!(mutator.jit.switch_exit, "the exit asks for the switch");
                assert!(mutator.jit.optimization_requests.is_empty());
            });
        }

        /// The same run-out at the body's entry, where the frame stands at
        /// no backward jump that could switch it, asks for nothing: no
        /// exit, and the row armed at the plain wait, so that the frame
        /// runs its baseline code on rather than the interpreter to its
        /// end.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn a_run_out_at_the_entry_asks_for_no_switch() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                let index = code.jit.map.get();
                let inside = {
                    let body = &mutator.jit.bodies[index as usize];
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start + 1))
                };
                let row = mutator.heap.optimization_budget_of(&code).address;
                assert!(!crate::jit::budget_spent(
                    mutator,
                    row,
                    0,
                    inside,
                    crate::jit::macro_assembler::Spend::Entry
                ));
                assert!(!mutator.jit.switch_exit);
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(mutator.jit.optimization_budget)
                );
                assert!(mutator.jit.optimization_requests.is_empty());
            });
        }

        /// An arming made again keeps the wait it replaced: a second
        /// arming keeps the first's, a cache fill raises the wait and not
        /// the row, and the run-out puts the wait back less what was
        /// spent, asking for nothing at the body's entry and for the
        /// switch at a backward jump, a body without a copy of its own
        /// included. A wait spent out as well is the ordinary run-out, and
        /// a parked one stays parked.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn an_arming_made_again_puts_the_wait_it_replaced_back() {
            use crate::jit::budgets;
            use crate::jit::macro_assembler::Spend;

            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let inside = {
                    let body = &mutator.jit.bodies[code.jit.map.get() as usize];
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start + 1))
                };
                // The row at `wait`, armed for a collection and spent by 7,
                // the run-out at `spend`: whether it exits.
                let run_out =
                    |mutator: &mut crate::interpreter::Mutator<'_>, wait: i64, spend: Spend| {
                        let budget = mutator.heap.optimization_budget_of(&code);
                        budgets::arm_wait(mutator, &code, wait, wait);
                        assert!(budgets::arm_again(mutator, &code));
                        assert!(!budgets::arm_again(mutator, &code));
                        assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(0));
                        assert_eq!(crate::jit::budget_left(&mutator.heap, &code), Some(wait));
                        budgets::spend_down_to(mutator, &code, -7);
                        crate::jit::budget_spent(mutator, budget.address, 0, inside, spend)
                    };
                assert!(!run_out(mutator, 1_000, Spend::Entry));
                assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(993));
                assert_eq!(code.jit.budget.replaced_wait(), None);

                assert!(run_out(mutator, 1_000, Spend::BackJump));
                assert_eq!(mutator.jit.replaced_wait.take(), Some(993));
                assert!(!mutator.jit.switch_exit, "it has no copy of its own");

                assert!(run_out(mutator, 5, Spend::Entry), "the wait ran out too");
                assert_eq!(mutator.jit.replaced_wait, None);

                let parked = crate::heap::OPTIMIZATION_BUDGET_PARKED;
                assert!(!run_out(mutator, parked, Spend::Entry));
                assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(parked));

                budgets::arm_wait(mutator, &code, 1_000, 1_000);
                assert!(budgets::arm_again(mutator, &code));
                assert!(code.jit.budget.raise_replaced_wait(3_000));
                assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(0));
                assert_eq!(crate::jit::budget_left(&mutator.heap, &code), Some(3_000));
                assert!(mutator.jit.optimization_requests.is_empty());
            });
        }

        /// A cache fill's raise lifts the running body's wait where it
        /// stands: in the row, or beside it while a switch back is
        /// pending, whose 0 the row keeps; the arming grows with it, and a
        /// wait past the raise is left alone.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn a_cache_fill_raises_the_running_body_s_wait() {
            use crate::jit::budgets;

            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
                let activation = mutator
                    .heap
                    .push_activation(
                        crate::heap::ActivationHeader {
                            receiver: crate::Value::object(class),
                            current_class: Some(class),
                            kind: crate::types::ActivationKind::Factory(class),
                            method: None,
                            feedback_base: FeedbackBase::NOT_ASSIGNED,
                            code: Rc::clone(&code),
                            then: crate::types::Continuation::Deliver,
                            counted: true,
                        },
                        crate::interpreter::Arguments::NONE,
                        code.registers_above_header(),
                    )
                    .unwrap_or_else(|_| panic!("the stack holds the frame"));
                let stands = |mutator: &crate::interpreter::Mutator<'_>, row, wait, armed| {
                    assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(row));
                    assert_eq!(code.jit.budget.replaced_wait(), wait);
                    assert_eq!(code.jit.budget.arming().armed, armed);
                };
                budgets::arm_wait(mutator, &code, 1_000, 1_000);
                budgets::raise_running(&mut mutator.heap, 3_000);
                stands(mutator, 3_000, None, 3_000);
                budgets::raise_running(&mut mutator.heap, 2_000);
                stands(mutator, 3_000, None, 3_000);

                assert!(budgets::arm_again(mutator, &code));
                budgets::raise_running(&mut mutator.heap, 5_000);
                stands(mutator, 0, Some(5_000), 5_000);
                budgets::raise_running(&mut mutator.heap, 4_000);
                stands(mutator, 0, Some(5_000), 5_000);
                let _ = mutator.heap.pop_activation(activation);
            });
        }

        /// Every arming that ends a parked budget -- after the compile of
        /// another frame's body, for an optimization put off, for a
        /// request dropped -- keeps an arming made again since the row was
        /// parked: the row stays at 0, and the wait is what its run-out puts
        /// back. A row nothing armed for a
        /// switch takes the wait itself. In a full collection, what is
        /// carried to the body's new id is what the row holds.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn arming_a_parked_budget_keeps_an_arming_made_again() {
            use crate::jit::budgets;

            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let wait =
                    crate::jit::optimization_budget_after(mutator.jit.optimization_budget, 1);
                let pointer = Rc::as_ptr(&code) as usize;
                type Arming = fn(&mut crate::interpreter::Mutator<'_>, &Rc<CompiledCode>) -> u8;
                let armings: [(&str, Arming); 2] = [
                    ("after another's compile", |mutator, code| {
                        let parked = &mut mutator.jit.parked_for_recompilees;
                        parked.push((Rc::downgrade(code), 1));
                        crate::jit::optimize_requested(mutator);
                        1
                    }),
                    ("put off", |mutator, code| {
                        crate::jit::defer_optimization(
                            mutator,
                            code,
                            None,
                            crate::jit::Deferral::ZoneFull,
                        );
                        0
                    }),
                ];
                let park = |mutator: &mut crate::interpreter::Mutator<'_>, for_switch: bool| {
                    budgets::end_switch_arming(mutator, &code);
                    budgets::arm_wait(mutator, &code, 1_000, 1_000);
                    budgets::park(mutator, &code);
                    assert!(!for_switch || budgets::arm_again(mutator, &code));
                };
                for (name, arming) in armings {
                    for for_switch in [true, false] {
                        park(mutator, for_switch);
                        let version = arming(mutator, &code);
                        let wait = crate::jit::optimization_budget_after(
                            mutator.jit.optimization_budget,
                            version,
                        );
                        let row = mutator.heap.armed_optimization_budget(&code);
                        let expected = if for_switch { 0 } else { wait };
                        assert_eq!(row, Some(expected), "{name}, {for_switch}");
                        assert_eq!(
                            code.jit.budget.replaced_wait(),
                            for_switch.then_some(wait),
                            "{name}, {for_switch}"
                        );
                    }
                }
                for for_switch in [true, false] {
                    park(mutator, for_switch);
                    let mut carried = crate::hash::IdentityMap::default();
                    crate::jit::rearm_after_dropped_requests(
                        mutator,
                        vec![(Rc::clone(&code), 1)],
                        Some(&mut carried),
                    );
                    let row = mutator.heap.armed_optimization_budget(&code);
                    assert_eq!(row, Some(if for_switch { 0 } else { wait }));
                    assert_eq!(code.jit.budget.replaced_wait(), for_switch.then_some(wait));
                    assert_eq!(carried.get(&pointer).copied(), row);
                }
            });
        }

        /// Whoever writes a budget row for something else leaves a pending
        /// arming in place: a compile parked for, another key's copy
        /// installed, a copy freed while another is left. It ends where
        /// nothing is left to switch into: the last copy freed, or the
        /// row cleared with the body's machine code. The row holds the
        /// body's wait then.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn a_pending_arming_ends_only_where_it_is_said_to() {
            use crate::jit::budgets;

            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let plain = mutator.jit.optimization_budget;
                let stands = |mutator: &crate::interpreter::Mutator<'_>, row, wait| {
                    assert_eq!(mutator.heap.armed_optimization_budget(&code), row);
                    assert_eq!(code.jit.budget.replaced_wait(), wait);
                };
                budgets::arm_wait(mutator, &code, 1_000, 1_000);
                assert!(budgets::arm_again(mutator, &code));
                stands(mutator, Some(0), Some(1_000));
                budgets::park(mutator, &code);
                stands(
                    mutator,
                    Some(0),
                    Some(crate::heap::OPTIMIZATION_BUDGET_PARKED),
                );
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert!(mutator.jit.optimized(&code).is_some());
                stands(mutator, Some(0), Some(plain));
                let row = crate::jit::rearm_after_a_free(mutator, &code, 1);
                assert_eq!(row, 0, "a copy is left");
                stands(mutator, Some(0), Some(plain * 4));
                assert!(crate::jit::retire_optimized(
                    mutator,
                    &code,
                    None,
                    crate::trace_events::RetireReason::Traps,
                ));
                stands(mutator, Some(plain * 4), None);

                assert!(budgets::arm_again(mutator, &code));
                mutator.heap.forget_optimization_budget(&code);
                stands(mutator, None, None);
            });
        }

        /// A switch of the JIT and a replaced zone clear every budget row,
        /// and end with it whatever the row was armed for: a slot that said
        /// otherwise would leave a run-out to the arming of a row no machine
        /// code spends from.
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn clearing_every_row_ends_every_pending_switch() {
            use crate::jit::budgets;

            type Arming = fn(&mut crate::interpreter::Mutator<'_>, &Rc<CompiledCode>);
            let armings: [(&str, Arming); 2] = [
                ("one made again", |mutator, code| {
                    assert!(budgets::arm_again(mutator, code));
                }),
                ("an install's", budgets::arm_for_install),
            ];
            type Clear = fn(&mut crate::Interpreter);
            let clears: [(&str, Clear); 2] = [
                ("the zone replaced", |interpreter| {
                    interpreter.set_jit_zone_bytes(1 << 20);
                }),
                ("the JIT switched off", |interpreter| {
                    interpreter.set_jit_enabled(false);
                }),
            ];
            for (armed_by, arming) in armings {
                for (cleared_by, clear) in clears {
                    let mut interpreter = pinning_the_budget();
                    let code = body_with_a_loop();
                    interpreter.enter(|mutator| {
                        enter_twice(&mut mutator.jit, &code);
                        crate::jit::after_compile_trigger(mutator);
                        budgets::arm_wait(mutator, &code, 1_000, 1_000);
                        arming(mutator, &code);
                        assert_eq!(mutator.heap.armed_optimization_budget(&code), Some(0));
                    });
                    clear(&mut interpreter);
                    interpreter.enter(|mutator| {
                        let row = |mutator: &crate::interpreter::Mutator<'_>| {
                            mutator.heap.armed_optimization_budget(&code)
                        };
                        assert_eq!(row(mutator), None, "{armed_by}, {cleared_by}");
                        assert_eq!(code.jit.budget.replaced_wait(), None);
                        budgets::end_switch_arming(mutator, &code);
                        assert_eq!(row(mutator), None, "{armed_by}, {cleared_by}");
                    });
                }
            }
        }

        /// A requested body's optimized code is installed beside its
        /// baseline code at the safepoint: a push and a compiled call
        /// enter the optimized code, a frame that goes on mid-body the
        /// baseline code, and freeing the baseline code frees the
        /// optimized code with it, so that no lookup finds it.
        #[test]
        fn optimized_code_is_entered_at_the_start_and_baseline_code_mid_body() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let base = FeedbackBase::NOT_ASSIGNED;
                let lean = code.jit.map.get();
                let baseline_start = mutator.jit.bodies[lean as usize].start;
                let baseline_push = mutator.jit.interpreter_entry(&code, base, 0);
                assert!(mutator.jit.optimized(&code).is_none());
                assert_eq!(
                    mutator.jit.machine_entry_of(&code, base, None),
                    Some(CodeOffset(baseline_start))
                );
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert!(mutator.jit.optimization_requests.is_empty());
                assert_eq!(mutator.jit.statistics.optimized_bodies, 1);
                let optimized = code.jit.optimized.get();
                let body = &mutator.jit.bodies[optimized as usize];
                assert_eq!(body.tier, crate::jit::Tier::Optimized);
                assert_eq!(body.baseline, Some(lean));
                let optimized_start = body.start;
                assert_eq!(
                    mutator.jit.machine_entry_of(&code, base, None),
                    Some(CodeOffset(optimized_start)),
                    "a compiled call enters the optimized prologue"
                );
                assert_eq!(
                    mutator.jit.optimized_push_entry(&code, base, None),
                    Some(CodeOffset(optimized_start + body.push_entry)),
                    "a push enters the optimized code past its prologue"
                );
                assert_eq!(
                    mutator.jit.interpreter_entry(&code, base, 0),
                    baseline_push,
                    "a frame that goes on mid-body, at the loop's head, enters baseline code"
                );
                // A second request finds the optimized code installed.
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert_eq!(mutator.jit.statistics.optimized_bodies, 1);
                // Freed whenever its baseline body is.
                mutator
                    .jit
                    .unlink(lean, Some(crate::trace_events::FreeCause::Abandoned));
                assert!(!mutator.jit.bodies[optimized as usize].is_entrant());
                code.jit.forget();
                assert!(mutator.jit.optimized(&code).is_none());
                assert_eq!(code.jit.optimized.get(), crate::jit::NO_BODY);
            });
        }

        /// No room for the optimized code is no refusal of the body: as a
        /// baseline compile that finds the zone full, the optimizing one
        /// asks for a compaction and records what it needed, and the body's
        /// parked budget is armed afresh, so that it is requested again.
        #[test]
        fn a_full_zone_at_the_optimizing_install_compacts_and_rearms_the_budget() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                // Bodies before the hot one, so that a zone without room
                // left would still hold its optimized code once compacted.
                let fillers: Vec<_> = (0..4).map(|_| body_with_a_loop()).collect();
                let hot = body_with_a_loop();
                for code in fillers.iter().chain([&hot]) {
                    enter_twice(&mut mutator.jit, code);
                }
                crate::jit::after_compile_trigger(mutator);
                let zone = mutator.jit.zone.as_mut().expect("a zone");
                zone.limit = zone.next_offset;
                crate::jit::budgets::park(mutator, &hot);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&hot));
                crate::jit::optimize_requested(mutator);
                assert_eq!(mutator.jit.statistics.optimized_bodies, 0);
                assert!(mutator.jit.optimized(&hot).is_none());
                assert!(mutator.jit.compaction_requested());
                assert!(mutator.jit.zone_exhausted);
                assert!(mutator.jit.wanted_bytes > 0);
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&hot),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "armed afresh"
                );
            });
        }

        /// While the zone stays exhausted, a body whose optimized code
        /// found no room is not snapshotted, compiled and emitted again
        /// until the room left holds what it needed: the request is held,
        /// counting towards the next compaction, and its budget armed
        /// afresh, as the baseline and twin compiles hold theirs.
        #[test]
        fn an_exhausted_zone_holds_an_optimization_known_not_to_fit() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let hot = body_with_a_loop();
                enter_twice(&mut mutator.jit, &hot);
                crate::jit::after_compile_trigger(mutator);
                let zone = mutator.jit.zone.as_mut().expect("a zone");
                zone.limit = zone.next_offset;
                let lean = hot.jit.map.get();
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&hot));
                crate::jit::optimize_requested(mutator);
                let needed = mutator.jit.bodies[lean as usize].optimized_needed;
                assert!(needed > 0, "what it needed is recorded");
                assert!(mutator.jit.zone_exhausted);
                let (held, spent) = (
                    mutator.jit.held_compiles,
                    mutator.jit.statistics.optimize_nanoseconds,
                );
                crate::jit::budgets::park(mutator, &hot);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&hot));
                crate::jit::optimize_requested(mutator);
                assert_eq!(mutator.jit.held_compiles, held + 1, "held");
                assert_eq!(
                    mutator.jit.statistics.optimize_nanoseconds, spent,
                    "nothing compiled"
                );
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&hot),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "armed afresh"
                );
                // With the room it needed, it is compiled.
                let zone = mutator.jit.zone.as_mut().expect("a zone");
                zone.limit = zone.next_offset + needed;
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&hot));
                crate::jit::optimize_requested(mutator);
                assert!(mutator.jit.optimized(&hot).is_some());
                assert_eq!(mutator.jit.bodies[lean as usize].optimized_needed, 0);
            });
        }

        /// A body whose optimized code the zone could not hold even empty
        /// is refused for good: once the refusal is recorded, a budget
        /// armed afresh -- as a recompile of its baseline code arms one --
        /// runs out without requesting the body, and a request still
        /// pending compiles nothing.
        #[test]
        fn an_optimization_refused_for_good_is_never_requested_again() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let zone = mutator.jit.zone.as_mut().expect("a zone");
                zone.limit = zone.bodies_start + 1;
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert!(mutator.jit.optimized(&code).is_none());
                assert!(code.jit.optimized_refused.get(), "the refusal is recorded");
                let spent = mutator.jit.statistics.optimize_nanoseconds;
                let index = code.jit.map.get();
                let inside = {
                    let body = &mutator.jit.bodies[index as usize];
                    let zone = mutator.jit.zone.as_ref().expect("a zone");
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(body.start + 1))
                };
                let row = mutator.heap.optimization_budget_of(&code).address;
                mutator.heap.forget_optimization_budget(&code);
                crate::jit::budget_spent(
                    mutator,
                    row,
                    0,
                    inside,
                    crate::jit::macro_assembler::Spend::BackJump,
                );
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "armed afresh"
                );
                let requests = mutator.jit.statistics.optimization_requests;
                crate::jit::budget_spent(
                    mutator,
                    row,
                    0,
                    inside,
                    crate::jit::macro_assembler::Spend::BackJump,
                );
                assert!(mutator.jit.optimization_requests.is_empty());
                assert_eq!(
                    mutator.jit.statistics.optimization_requests, requests,
                    "not requested"
                );
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::heap::OPTIMIZATION_BUDGET_PARKED),
                    "parked"
                );
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert_eq!(
                    mutator.jit.statistics.optimize_nanoseconds, spent,
                    "nothing compiled"
                );
            });
        }

        /// The keyed request for `code` its budget's run-out would record,
        /// after parking the budget, for the key of `receiver` and
        /// `entered`.
        fn park_with_a_keyed_request(
            mutator: &mut crate::interpreter::Mutator<'_>,
            code: &Rc<CompiledCode>,
            receiver: crate::mixin::DispatchId,
            entered: crate::mixin::DispatchId,
        ) {
            crate::jit::budgets::park(mutator, code);
            mutator
                .jit
                .optimization_requests
                .push(crate::jit::OptimizationRequest {
                    code: Rc::downgrade(code),
                    key: Some(crate::jit::CustomizationKey { receiver, entered }),
                    entered: std::rc::Weak::new(),
                    replaces: None,
                });
        }

        /// An install that drops a body's pending request for a key it
        /// rebuilt arms the budget the run-out parked afresh, so that the
        /// body is requested again; while another request for the body
        /// stays pending, the budget stays parked for it.
        #[test]
        fn an_install_that_drops_a_pending_request_rearms_the_budget() {
            use crate::mixin::DispatchId;
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let (rebuilt, kept) = (DispatchId::from_counter(40), DispatchId::from_counter(41));
                park_with_a_keyed_request(mutator, &code, rebuilt, rebuilt);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest {
                        code: Rc::downgrade(&code),
                        key: Some(crate::jit::CustomizationKey {
                            receiver: kept,
                            entered: kept,
                        }),
                        entered: std::rc::Weak::new(),
                        replaces: None,
                    });
                crate::jit::invalidate_applications(mutator, &[rebuilt]);
                assert_eq!(mutator.jit.optimization_requests.len(), 1);
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::heap::OPTIMIZATION_BUDGET_PARKED),
                    "parked for the request still pending"
                );
                crate::jit::invalidate_applications(mutator, &[kept]);
                assert!(mutator.jit.optimization_requests.is_empty());
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "armed afresh once nothing is pending"
                );
            });
        }

        /// A reclaim that drops a body's pending request for a key whose
        /// id it freed arms the budget the run-out parked afresh, at the
        /// plain wait, and what the collection carries of the budget
        /// across the ids it frees takes the arming too.
        #[test]
        fn a_reclaim_that_drops_a_pending_request_rearms_the_budget() {
            use crate::mixin::DispatchId;
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let freed_id = DispatchId::from_counter(40);
                park_with_a_keyed_request(mutator, &code, freed_id, freed_id);
                let mut carried = crate::jit::budgets_before_collection(mutator);
                let key = Rc::as_ptr(&code) as usize;
                assert_eq!(
                    carried.get(&key).copied(),
                    Some(crate::heap::OPTIMIZATION_BUDGET_PARKED)
                );
                let mut freed = crate::heap::reclaim::FreedIds::default();
                freed.guards.insert(freed_id);
                crate::jit::forget_freed_copies(mutator, &freed, &mut carried);
                assert!(mutator.jit.optimization_requests.is_empty());
                assert_eq!(
                    mutator.heap.armed_optimization_budget(&code),
                    Some(crate::jit::OPTIMIZATION_BUDGET)
                );
                assert_eq!(
                    carried.get(&key).copied(),
                    Some(crate::jit::OPTIMIZATION_BUDGET),
                    "carried across the collection"
                );
            });
        }

        /// Optimized code that spends its exit budget is abandoned alone:
        /// its exits are its own, never the baseline code's, its baseline
        /// code stays installed and entered at its start again, and each
        /// abandonment raises its version, the budget armed at four times
        /// the last; abandoned past its last version, it is refused for
        /// good, and a request compiles nothing.
        #[test]
        fn optimized_code_that_keeps_exiting_is_abandoned_alone_and_backs_off() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let base = FeedbackBase::NOT_ASSIGNED;
                let lean = code.jit.map.get();
                let baseline_start = mutator.jit.bodies[lean as usize].start;
                let budget = crate::jit::OPTIMIZATION_BUDGET;
                let last = crate::jit::LAST_VERSION;
                for abandonments in 1..=last + 2 {
                    mutator
                        .jit
                        .optimization_requests
                        .push(crate::jit::OptimizationRequest::uncustomized(&code));
                    crate::jit::optimize_requested(mutator);
                    let optimized = code.jit.optimized.get();
                    assert_ne!(optimized, crate::jit::NO_BODY, "optimized again");
                    for _ in 0..crate::jit::EXIT_BUDGET - 1 {
                        crate::jit::count_exit(mutator, &code, Some(code.jit.optimized.get()));
                    }
                    assert!(mutator.jit.optimized(&code).is_some(), "not yet");
                    crate::jit::count_exit(mutator, &code, Some(code.jit.optimized.get()));
                    assert!(!mutator.jit.bodies[optimized as usize].is_entrant());
                    assert!(mutator.jit.optimized(&code).is_none());
                    assert_eq!(code.jit.optimized.get(), crate::jit::NO_BODY);
                    assert!(
                        mutator.jit.bodies[lean as usize].is_entrant(),
                        "baseline stays"
                    );
                    assert_eq!(code.jit.exits.get(), 0, "the baseline's exits untouched");
                    assert_eq!(
                        mutator.jit.machine_entry_of(&code, base, None),
                        Some(CodeOffset(baseline_start)),
                        "a compiled call enters the baseline code again"
                    );
                    if abandonments <= last + 1 {
                        assert_eq!(
                            mutator.heap.armed_optimization_budget(&code),
                            Some(budget * 4_i64.pow(u32::from(abandonments))),
                            "abandonment {abandonments}"
                        );
                        assert!(!code.jit.optimized_refused.get());
                    }
                    assert_eq!(
                        mutator.jit.statistics.abandoned_optimized_bodies,
                        u64::from(abandonments)
                    );
                }
                assert!(code.jit.optimized_refused.get(), "refused for good");
                assert_eq!(mutator.jit.statistics.refused_for_good, 1);
                let spent = mutator.jit.statistics.optimize_nanoseconds;
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                assert_eq!(
                    mutator.jit.statistics.optimize_nanoseconds, spent,
                    "nothing compiled"
                );
                assert_eq!(mutator.jit.statistics.abandoned_bodies, 0);
            });
        }

        /// An optimization put off for want of room keeps the back-off
        /// its body's abandoned optimized code earned: the budget is armed
        /// afresh at four times the plain one after one abandonment, both
        /// when the install finds no room and when the exhausted zone
        /// holds it.
        #[test]
        fn a_deferred_optimization_keeps_its_back_off() {
            let mut interpreter = pinning_the_budget();
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                for _ in 0..crate::jit::EXIT_BUDGET {
                    crate::jit::count_exit(mutator, &code, Some(code.jit.optimized.get()));
                }
                assert_eq!(code.jit.optimized_version.get(), 1);
                let backed_off = Some(crate::jit::OPTIMIZATION_BUDGET * 4);
                let zone = mutator.jit.zone.as_mut().expect("a zone");
                zone.limit = zone.next_offset;
                for held in [false, true] {
                    crate::jit::budgets::park(mutator, &code);
                    mutator
                        .jit
                        .optimization_requests
                        .push(crate::jit::OptimizationRequest::uncustomized(&code));
                    crate::jit::optimize_requested(mutator);
                    assert!(mutator.jit.optimized(&code).is_none());
                    assert_eq!(
                        mutator.heap.armed_optimization_budget(&code),
                        backed_off,
                        "held: {held}"
                    );
                }
            });
        }

        /// Baseline code that spends its exit budget is abandoned, and
        /// its optimized code is freed with it: the pair goes, and no
        /// lookup finds either.
        #[test]
        fn an_abandoned_baseline_body_frees_its_optimized_code_too() {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let code = body_with_a_loop();
                enter_twice(&mut mutator.jit, &code);
                crate::jit::after_compile_trigger(mutator);
                let lean = code.jit.map.get();
                mutator
                    .jit
                    .optimization_requests
                    .push(crate::jit::OptimizationRequest::uncustomized(&code));
                crate::jit::optimize_requested(mutator);
                let optimized = code.jit.optimized.get();
                assert_ne!(optimized, crate::jit::NO_BODY);
                for _ in 0..crate::jit::EXIT_BUDGET {
                    crate::jit::count_exit(mutator, &code, Some(lean));
                }
                assert!(mutator.jit.bodies[lean as usize].is_reclaimed());
                assert!(!mutator.jit.bodies[optimized as usize].is_entrant());
                assert!(code.jit.is_abandoned());
                assert!(mutator.jit.installed(&code).is_none());
                assert!(mutator.jit.optimized(&code).is_none());
                assert_eq!(mutator.jit.statistics.abandoned_bodies, 1);
                assert_eq!(mutator.jit.statistics.abandoned_optimized_bodies, 0);
            });
        }

        /// `total`, a method of `A`, run on an `A` by `runA` and on a `B`,
        /// a subclass of `A`, by `runB`.
        const ONE_METHOD_ON_TWO_APPLICATIONS: &str = indoc::indoc! {"
            class Subject = Object new () (
              class A = Object new (
                |
                  step = 2.
                |
              ) (
                public total = (
                  |
                    sum ::= 0.
                    index ::= 0.
                  |
                  [index < 100] whileTrue: [
                    sum:: sum + step.
                    index:: index + 1.
                  ].
                  ^sum.
                )
              )

              class B = A new () ()

              public aClass = (
                ^A.
              )

              public bClass = (
                ^B.
              )

              public runA = (
                ^A new total.
              )

              public runB = (
                ^B new total.
              )
            ) : ()
        "};

        /// Whether the environment turns on a stress mode that may free
        /// the copies a run made before the test reads them.
        fn a_stress_mode_frees_copies() -> bool {
            [
                StressMode::CompactCode,
                StressMode::CollectHeap,
                StressMode::CollectNursery,
                StressMode::MoveObjects,
                StressMode::SuspendFrames,
                StressMode::ExitLoops,
                StressMode::ClearCaches,
                StressMode::DiscardOptimized,
                StressMode::LeaveCallers,
                StressMode::InterpretCallees,
            ]
            .into_iter()
            .any(StressMode::is_on_in_environment)
        }

        /// The answer of `subject`'s unary `selector`.
        fn sent(
            interpreter: &mut Interpreter,
            subject: &crate::Root,
            selector: &str,
        ) -> crate::Root {
            match interpreter.send(subject, crate::Symbol::intern(selector), &[]) {
                Ok(root) => root,
                Err(_) => panic!("{selector}: an error"),
            }
        }

        /// A cell guarded by the receiver's own id names the copy whose key
        /// its guard and its target's level make -- the receiver's
        /// application and the application the level reaches above it --
        /// and the baseline code while that key has no copy; a `super`
        /// cell, whose guard tells nothing of the receiver, names the
        /// body's dispatching entry once it has a copy.
        #[test]
        fn a_receiver_guarded_cell_names_its_copy() {
            use crate::interpreter::inline_cache::{CacheEntry, Target};
            use crate::interpreter::resolve::Chain;
            use crate::jit::{CustomizationKey, cell_entry};

            let source = ONE_METHOD_ON_TWO_APPLICATIONS;
            let module = ns_syntax::parse(source).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(source),
                crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` patched is neither
            // optimized nor inlined, and its baseline code exits at every
            // statement.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::PatchStatements, false);
            // The stress mode `STEP_DEBUGGER` is off for the same reason: a
            // body a step's one-shot breakpoints patched loses its machine code
            // and every copy that inlined it.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            // The stress mode `REENTER_LOOPS` leaves the frames here for the
            // exit's walk, which optimizes their callers in their stead: the
            // copies this test reads are `OPTIMIZE_EARLY`'s own.
            interpreter.set_stress(StressMode::ReenterLoops, false);
            let class = interpreter.load_module(&resolved);
            let Ok(subject) = interpreter.instantiate(&class, &[]) else {
                panic!("instantiate: an error");
            };
            sent(&mut interpreter, &subject, "runA");
            let base_class = sent(&mut interpreter, &subject, "aClass");
            let subclass = sent(&mut interpreter, &subject, "bClass");
            let check = |interpreter: &mut Interpreter, subclass_has_a_copy: bool| {
                interpreter.enter(|mutator| {
                    let base_object = mutator.fetch(&base_class).as_object().expect("a class");
                    let subclass_object = mutator.fetch(&subclass).as_object().expect("a class");
                    let (base_id, subclass_id) = (
                        mutator.heap.class_dispatch_ids(base_object).instances,
                        mutator.heap.class_dispatch_ids(subclass_object).instances,
                    );
                    let application = mutator
                        .heap
                        .class_application(base_object)
                        .expect("applied");
                    let method = application
                        .mixin
                        .compiled_method(crate::Symbol::intern("total"))
                        .expect("total")
                        .clone();
                    let code = Rc::clone(&method.code);
                    let feedback_base = mutator.feedback_base_for(&code);
                    let entry = |guard, level, chain| CacheEntry {
                        guard,
                        target: Target::Method {
                            method: Rc::clone(&method),
                            feedback_base,
                            level,
                            chain,
                        },
                    };
                    let jit = &mutator.jit;
                    let zone = jit.zone.as_ref().expect("a zone");
                    let address = |start: u32| {
                        zone.writer.zone().executable_address(CodeOffset(start)) as u64
                    };
                    let baseline = address(jit.installed(&code).expect("compiled").start);
                    let copy = |receiver| {
                        let key = CustomizationKey {
                            receiver,
                            entered: base_id,
                        };
                        jit.copy_of(&code, key).map(|body| address(body.start))
                    };
                    let base_copy = copy(base_id).expect("A's copy");
                    assert_eq!(
                        cell_entry(jit, &entry(base_id, 0, Chain::Public)),
                        base_copy
                    );
                    // A `super` cell's guard says nothing of the receiver:
                    // it names the body's dispatching entry, which the
                    // receiver's copy is reached through.
                    assert_eq!(
                        Some(cell_entry(jit, &entry(base_id, 0, Chain::Super))),
                        jit.dispatching_entry_address(&code),
                        "a super cell names the dispatching entry"
                    );
                    match copy(subclass_id) {
                        Some(subclass_copy) => {
                            assert!(subclass_has_a_copy);
                            assert_ne!(subclass_copy, base_copy);
                            assert_eq!(
                                cell_entry(jit, &entry(subclass_id, 1, Chain::Public)),
                                subclass_copy
                            );
                        }
                        None => {
                            assert!(!subclass_has_a_copy);
                            assert_eq!(
                                cell_entry(jit, &entry(subclass_id, 1, Chain::Public)),
                                baseline,
                                "B's baseline code before B's copy exists"
                            );
                        }
                    }
                });
            };
            if a_stress_mode_frees_copies() {
                return;
            }
            check(&mut interpreter, false);
            sent(&mut interpreter, &subject, "runB");
            check(&mut interpreter, true);
        }

        /// Freeing a method's lean body, which frees its copies with it,
        /// leaves its block of dispatching rows vacant: the lean body is
        /// freed first, so that no copy's freeing writes the block again,
        /// and a row naming a freed copy would enter whatever the zone
        /// holds there after the next compaction.
        #[test]
        fn a_freed_lean_body_leaves_its_dispatching_rows_vacant() {
            let source = ONE_METHOD_ON_TWO_APPLICATIONS;
            let module = ns_syntax::parse(source).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(source),
                crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` patched is neither
            // optimized nor inlined, and its baseline code exits at every
            // statement.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::PatchStatements, false);
            // The stress mode `STEP_DEBUGGER` is off for the same reason: a
            // body a step's one-shot breakpoints patched loses its machine code
            // and every copy that inlined it.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::StepDebugger, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            // The stress mode `REENTER_LOOPS` leaves the frames here for the
            // exit's walk, which optimizes their callers in their stead: the
            // copies this test reads are `OPTIMIZE_EARLY`'s own.
            interpreter.set_stress(StressMode::ReenterLoops, false);
            let class = interpreter.load_module(&resolved);
            let Ok(subject) = interpreter.instantiate(&class, &[]) else {
                panic!("instantiate: an error");
            };
            sent(&mut interpreter, &subject, "runA");
            sent(&mut interpreter, &subject, "runB");
            let base_class = sent(&mut interpreter, &subject, "aClass");
            if a_stress_mode_frees_copies() {
                return;
            }
            interpreter.enter(|mutator| {
                let base_object = mutator.fetch(&base_class).as_object().expect("a class");
                let application = mutator
                    .heap
                    .class_application(base_object)
                    .expect("applied");
                let code = Rc::clone(
                    &application
                        .mixin
                        .compiled_method(crate::Symbol::intern("total"))
                        .expect("total")
                        .code,
                );
                let lean = code.jit.map.get();
                let block = mutator.jit.bodies[lean as usize]
                    .dispatching
                    .expect("a method's lean body has a dispatching entry")
                    .rows;
                let rows = |mutator: &crate::interpreter::Mutator<'_>| {
                    mutator
                        .jit
                        .optimized_copies
                        .as_ref()
                        .expect("a table")
                        .rows(block)
                };
                assert!(!rows(mutator).is_empty(), "the copies' rows");
                mutator
                    .jit
                    .unlink(lean, Some(crate::trace_events::FreeCause::Abandoned));
                assert!(rows(mutator).is_empty(), "vacant once the body is freed");
                #[cfg(debug_assertions)]
                mutator.jit.verify_dispatching_rows();
            });
        }

        /// The dependency index names a copy under its key's applications
        /// while it is installed, and forgets it once it is freed: no
        /// handle of a freed copy is left in any list, so that no
        /// invalidation meets one, and no list outlives its last copy.
        // spec: vm.machine.stale-copies-freed
        #[test]
        fn the_dependency_index_forgets_a_freed_copy() {
            let source = ONE_METHOD_ON_TWO_APPLICATIONS;
            let module = ns_syntax::parse(source).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(source),
                crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` or `STEP_DEBUGGER`
            // patched is neither optimized nor inlined.
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::PatchStatements, false);
                interpreter.set_stress(StressMode::StepDebugger, false);
            }
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            // The stress mode `REENTER_LOOPS` leaves the frames here for the
            // exit's walk, which optimizes their callers in their stead: the
            // copies this test reads are `OPTIMIZE_EARLY`'s own.
            interpreter.set_stress(StressMode::ReenterLoops, false);
            let class = interpreter.load_module(&resolved);
            let Ok(subject) = interpreter.instantiate(&class, &[]) else {
                panic!("instantiate: an error");
            };
            sent(&mut interpreter, &subject, "runA");
            let base_class = sent(&mut interpreter, &subject, "aClass");
            if a_stress_mode_frees_copies() {
                return;
            }
            interpreter.enter(|mutator| {
                let base_object = mutator.fetch(&base_class).as_object().expect("a class");
                let guard = mutator.heap.class_dispatch_ids(base_object).instances;
                let application = mutator
                    .heap
                    .class_application(base_object)
                    .expect("applied");
                let code = Rc::clone(
                    &application
                        .mixin
                        .compiled_method(crate::Symbol::intern("total"))
                        .expect("total")
                        .code,
                );
                let key = crate::jit::CustomizationKey {
                    receiver: guard,
                    entered: guard,
                };
                assert!(mutator.jit.copy_of(&code, key).is_some(), "A's copy");
                let guards: std::collections::HashSet<_, crate::hash::IdentityBuildHasher> =
                    std::iter::once(guard).collect();
                let named = mutator.jit.copies_depending_on(&guards);
                assert!(
                    named
                        .iter()
                        .any(|(named, named_key)| Rc::ptr_eq(named, &code)
                            && *named_key == Some(key)),
                    "the index names the copy under its key's application"
                );
                crate::jit::invalidate_all_optimized(
                    mutator,
                    crate::trace_events::InvalidationCause::Stress,
                );
                assert!(mutator.jit.copy_of(&code, key).is_none(), "freed");
                assert!(mutator.jit.copies_depending_on(&guards).is_empty());
                assert!(
                    mutator
                        .jit
                        .dependents
                        .values()
                        .all(|handles| !handles.is_empty()),
                    "no list outlives its last copy"
                );
                assert!(
                    !mutator.jit.dependents.contains_key(&guard),
                    "the freed copy's list is gone"
                );
            });
        }

        /// `M`'s private lazy slot `step`, read by `total` in a loop, `M`
        /// applied twice in `Twice`'s chain, its slot holding 10 at the
        /// upper level and 1 at the lower one.
        const ONE_MIXIN_APPLIED_TWICE: &str = indoc::indoc! {"
            class Subject = Object new () (
              class Base = Object new () ()

              class M step: value = Object new (
                |
                  private seed = value.
                |
              ) (
                lazy private step = seed.

                public total = (
                  |
                    sum ::= 0.
                    index ::= 0.
                  |
                  [index < 100] whileTrue: [
                    sum:: sum + step.
                    index:: index + 1.
                  ].
                  ^sum.
                )
              )

              class Middle = Object new () (
                public lowerTotal = (
                  ^super total.
                )
              )

              class Twice = Base new <: M step: 1 <: Middle <: M step: 10.

              public mixinClass = (
                ^M.
              )

              public twiceClass = (
                ^Twice.
              )

              public run = (
                |
                  twice = Twice new.
                |
                ^twice total + twice lowerTotal.
              )
            ) : ()
        "};

        /// A mixin applied twice has a copy of its lazy slot's getter per
        /// level, each reading its own level's field, and a cell guarded by
        /// the receiver's id names, at each level, that level's copy: the
        /// level reaches the entered application the copy's key names.
        #[test]
        fn a_receiver_guarded_cell_at_each_level_names_that_level_s_copy() {
            use crate::interpreter::inline_cache::{CacheEntry, Target};
            use crate::interpreter::resolve::Chain;
            use crate::jit::{CustomizationKey, cell_entry};

            let source = ONE_MIXIN_APPLIED_TWICE;
            let module = ns_syntax::parse(source).expect("parse");
            let resolved = crate::resolve(
                module,
                Rc::from(source),
                crate::types::SourceOrigin::File(std::path::PathBuf::from("t.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` patched is neither
            // optimized nor inlined, and its baseline code exits at every
            // statement.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::PatchStatements, false);
            interpreter.set_jit_enabled(true);
            interpreter.set_stress(StressMode::CompileEarly, true);
            interpreter.set_stress(StressMode::OptimizeEarly, true);
            // The stress mode `REENTER_LOOPS` leaves the frames here for the
            // exit's walk, which optimizes their callers in their stead: the
            // copies this test reads are `OPTIMIZE_EARLY`'s own.
            interpreter.set_stress(StressMode::ReenterLoops, false);
            let class = interpreter.load_module(&resolved);
            let Ok(subject) = interpreter.instantiate(&class, &[]) else {
                panic!("instantiate: an error");
            };
            for _ in 0..3 {
                let answer = sent(&mut interpreter, &subject, "run");
                let answer = interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer());
                assert_eq!(answer, Some(1100), "each level reads its own slot");
            }
            if a_stress_mode_frees_copies() {
                return;
            }
            let mixin_class = sent(&mut interpreter, &subject, "mixinClass");
            let twice_class = sent(&mut interpreter, &subject, "twiceClass");
            interpreter.enter(|mutator| {
                let mixin_object = mutator.fetch(&mixin_class).as_object().expect("a class");
                let twice_object = mutator.fetch(&twice_class).as_object().expect("a class");
                let mixin = Rc::clone(
                    &mutator
                        .heap
                        .class_application(mixin_object)
                        .expect("applied")
                        .mixin,
                );
                let method = mixin
                    .compiled_method(crate::Symbol::intern("step"))
                    .expect("the getter")
                    .clone();
                let code = Rc::clone(&method.code);
                let feedback_base = mutator.feedback_base_for(&code);
                let receiver = mutator.heap.class_dispatch_ids(twice_object).instances;
                // The levels of `Twice`'s chain that apply `M`, by their
                // steps from `Twice`, and the id each is entered at.
                let mut levels = Vec::new();
                let mut current = Some(twice_object);
                let mut steps: u16 = 0;
                while let Some(level) = current {
                    if let Some(application) = mutator.heap.class_application(level)
                        && Rc::ptr_eq(&application.mixin, &mixin)
                    {
                        levels.push((steps, application.dispatch_ids.instances));
                    }
                    current = mutator.heap.class_superclass(level);
                    steps += 1;
                }
                assert_eq!(levels.len(), 2, "M is applied twice");
                let jit = &mutator.jit;
                let zone = jit.zone.as_ref().expect("a zone");
                let address =
                    |start: u32| zone.writer.zone().executable_address(CodeOffset(start)) as u64;
                let mut copies = Vec::new();
                for (level, entered) in levels {
                    let key = CustomizationKey { receiver, entered };
                    let copy = jit
                        .copy_of(&code, key)
                        .map(|body| address(body.start))
                        .expect("the level's copy");
                    let entry = CacheEntry {
                        guard: receiver,
                        target: Target::Method {
                            method: Rc::clone(&method),
                            feedback_base,
                            level,
                            chain: Chain::Public,
                        },
                    };
                    assert_eq!(cell_entry(jit, &entry), copy, "level {level}");
                    copies.push(copy);
                }
                assert_ne!(copies[0], copies[1], "a copy per level");
            });
        }

        /// A body that makes a closure, so that its lean code transfers its
        /// frame into its twin, but returns 7 from its first named local
        /// before it does.
        pub(in crate::jit) fn body_making_a_closure() -> Rc<CompiledCode> {
            let block = Rc::new(CompiledCode::new(
                CodeKind::Block,
                vec![
                    Instruction::LoadOuterLocal {
                        destination: 14,
                        depth: 1,
                        index: 14,
                    },
                    Instruction::ImplicitReturn { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ));
            let mut code = CompiledCode::new(
                CodeKind::Method,
                vec![
                    Instruction::LoadLiteral {
                        destination: 14,
                        literal: Literal::SmallInteger(7),
                    },
                    Instruction::Return { register: 14 },
                    Instruction::MakeClosure {
                        destination: 14,
                        parameters: Rc::new(Vec::new()),
                        code: block,
                        copied: Vec::new(),
                    },
                    Instruction::Return { register: 14 },
                ],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            );
            // Register 14 is a named local the block names by reference,
            // which a retained frame keeps.
            code.local_count = 15;
            Rc::new(code)
        }

        /// The frame object machine code makes of a superclass clause's
        /// frame names the class the frame has as its current class, not
        /// what its operand holds.
        // spec: vm.machine.optimized-frame-is-interpreters
        #[test]
        fn a_clauses_frame_object_names_its_current_class() {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let method = body_making_a_closure();
                let instructions = method.instructions();
                let code = Rc::new(CompiledCode::new(
                    CodeKind::SuperclassClause,
                    instructions[2..].to_vec(),
                    0,
                    15,
                    0,
                    Vec::new(),
                    ns_syntax::Span::new(0, 0),
                ));
                for _ in 0..2 {
                    note_entry(
                        &mut mutator.jit,
                        &code,
                        FeedbackBase::NOT_ASSIGNED,
                        None,
                        None,
                        crate::trace_events::CompileTrigger::Entry,
                    );
                }
                let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
                let activation = mutator
                    .heap
                    .push_activation(
                        crate::heap::ActivationHeader {
                            receiver: crate::Value::nil(),
                            current_class: Some(class),
                            kind: crate::types::ActivationKind::SuperclassClause(class),
                            method: None,
                            feedback_base: FeedbackBase::NOT_ASSIGNED,
                            code: Rc::clone(&code),
                            then: crate::types::Continuation::Deliver,
                            counted: true,
                        },
                        crate::interpreter::Arguments::NONE,
                        code.registers_above_header(),
                    )
                    .unwrap_or_else(|_| panic!("the stack holds the frame"));
                mutator.heap.spoil_operand(activation);
                let register_base = mutator.heap.activation_register_base(activation);
                let crate::jit::Resumption::Returned { value } =
                    crate::jit::entered(mutator, activation, &code, register_base)
                else {
                    panic!("the body makes its block and returns in machine code");
                };
                let block = mutator.heap.machine_value(value).as_object();
                let block = block.expect("the block the body made");
                let frame = mutator.heap.closure_captured_frame(block);
                let frame = frame.expect("the block's home");
                let crate::types::FrameKind::SuperclassClause(named) =
                    mutator.heap.frame_kind(frame)
                else {
                    panic!("the frame object is a clause's");
                };
                assert!(named.same(class), "it names the declaring class");
                mutator.heap.pop_returned();
            });
        }

        /// The return of a frame running its body's twin divorces the
        /// frame object in machine code -- inline, or through the divorce
        /// leaf for one that retains its registers -- as the pop divorces
        /// it, and nothing is left to divorce for the run loop's pop, which
        /// reads nothing of the frame any more: the frame the run loop
        /// entered machine code at, reified before, as the interpreter
        /// reifies a frame an exit left, which enters the twin.
        #[test]
        fn a_reified_frame_is_divorced_by_its_return_in_machine_code() {
            for retains_registers in [false, true] {
                let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
                interpreter.set_jit_enabled(true);
                interpreter.enter(|mutator| {
                    divorced_by_its_return(mutator, retains_registers);
                });
            }
        }

        fn divorced_by_its_return(
            mutator: &mut crate::interpreter::Mutator<'_>,
            retains_registers: bool,
        ) {
            let code = body_making_a_closure();
            note_entry(
                &mut mutator.jit,
                &code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            note_entry(
                &mut mutator.jit,
                &code,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            let depth = mutator.heap.activation_depth();
            // A factory's activation, as the body compiled without a method
            // runs: a top-level one is never entered in machine code.
            let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
            let activation = mutator
                .heap
                .push_activation(
                    crate::heap::ActivationHeader {
                        receiver: crate::Value::object(class),
                        current_class: Some(class),
                        kind: crate::types::ActivationKind::Factory(class),
                        method: None,
                        feedback_base: FeedbackBase::NOT_ASSIGNED,
                        code: Rc::clone(&code),
                        then: crate::types::Continuation::Deliver,
                        counted: true,
                    },
                    crate::interpreter::Arguments::NONE,
                    code.registers_above_header(),
                )
                .unwrap_or_else(|_| panic!("the stack holds the frame"));
            let frame = mutator.heap.reify(activation);
            // A program counter the frame stored, which the divorce copies.
            mutator.heap.activation_set_program_counter(activation, 1);
            if retains_registers {
                mutator.heap.retain_registers(activation);
            }
            let leaf_calls = mutator.jit.statistics.leaf_calls;
            let register_base = mutator.heap.activation_register_base(activation);
            let crate::jit::Resumption::Returned { value } =
                crate::jit::entered(mutator, activation, &code, register_base)
            else {
                panic!("the body runs to its return in machine code");
            };
            assert_eq!(
                value,
                Immediate::small_integer(7).expect("a small integer").bits()
            );
            assert_eq!(
                mutator.jit.statistics.leaf_calls - leaf_calls,
                u64::from(retains_registers),
                "only a frame that retains its registers calls the divorce leaf"
            );
            assert!(
                mutator.heap.frame_activation(frame).is_none(),
                "the frame is married no longer"
            );
            assert!(mutator.heap.frame_is_uncontinuable(frame));
            assert_eq!(mutator.heap.frame_sender(frame).map(|_| ()), None);
            assert_eq!(
                mutator.heap.frame_register_shape(frame).0,
                1,
                "the program counter the frame stored"
            );
            let local = mutator.heap.frame_local(frame, 14).as_small_integer();
            if retains_registers {
                assert_eq!(local, Some(7), "the registers were copied out");
            } else {
                assert_eq!(local, None, "no register was copied out");
            }
            mutator.heap.pop_returned();
            assert_eq!(mutator.heap.activation_depth(), depth);
        }

        /// A sink that keeps every listing it receives where the test
        /// reads it.
        #[cfg(debug_assertions)]
        struct ListingCollector(Rc<std::cell::RefCell<Vec<crate::trace_events::Listing>>>);

        #[cfg(debug_assertions)]
        impl crate::trace_events::TraceSink for ListingCollector {
            fn event(&mut self, _event: &crate::trace_events::TraceEvent) {}

            fn listing(&mut self, listing: &crate::trace_events::Listing) {
                self.0.borrow_mut().push(listing.clone());
            }
        }

        /// A listing is captured at the install, not read at the flush: a
        /// body whose code a compaction freed -- its bytes written over
        /// with stops -- between its install and the flush lists the
        /// bytes, the base address and the positions it was installed
        /// with. The run loop's safepoint flushes before it compacts, so
        /// only a body compiled in a leaf waits that long, and the test
        /// makes the order itself, by `COMPACT_CODE`'s compaction,
        /// which frees every body no activation runs and exists only with
        /// debug assertions.
        #[cfg(debug_assertions)]
        // spec: vm.handle.trace-holds-no-handle
        #[test]
        fn a_listing_survives_a_compaction_before_its_flush() {
            use crate::trace_events::{
                CodeTier, Listing, Position, Printing, TraceCategories, TraceFilter, TraceSettings,
            };
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            let listings = Rc::new(std::cell::RefCell::new(Vec::new()));
            interpreter.set_trace(
                TraceSettings {
                    categories: TraceCategories::default(),
                    filter: TraceFilter::everything(),
                    printing: Printing {
                        code: true,
                        ..Printing::default()
                    },
                    print_filter: TraceFilter::everything(),
                    describe_bodies: false,
                },
                Box::new(ListingCollector(Rc::clone(&listings))),
            );
            let code = body();
            let installed = interpreter.enter(|mutator| {
                for _ in 0..2 {
                    note_entry(
                        &mut mutator.jit,
                        &code,
                        FeedbackBase::NOT_ASSIGNED,
                        None,
                        None,
                        crate::trace_events::CompileTrigger::Entry,
                    );
                }
                let installed = mutator
                    .jit
                    .installed(&code)
                    .expect("compiled at the second entry");
                let zone = mutator.jit.zone.as_ref().expect("a zone");
                let base =
                    zone.writer
                        .zone()
                        .executable_address(CodeOffset(installed.start)) as u64;
                let bytes = zone
                    .writer
                    .bytes(installed.start..installed.words)
                    .expect("the body's code");
                let starts = installed.map.starts().to_vec();
                mutator.compact_code_zone_for_stress(false);
                assert_eq!(
                    mutator.jit.body_offset(&code),
                    None,
                    "the compaction freed the body no activation runs"
                );
                crate::trace_events::flush(mutator);
                (base, bytes, starts)
            });
            let (base, bytes, starts) = installed;
            let listings = listings.borrow();
            let [Listing::Code(listing)] = listings.as_slice() else {
                panic!("one code listing");
            };
            assert_eq!(listing.tier, CodeTier::Baseline);
            assert_eq!(listing.base_address, base);
            assert_eq!(
                listing.bytes.get(..bytes.len()),
                Some(bytes.as_slice()),
                "the bytes as installed"
            );
            let instruction_starts: Vec<u32> = listing
                .positions
                .iter()
                .filter_map(|(offset, position)| match position {
                    Position::Instruction { .. } => Some(*offset),
                    Position::OutOfLine => None,
                })
                .collect();
            assert_eq!(instruction_starts, starts);
        }

        /// A frame the interpreter reified -- as a sender walk, or the
        /// interpreter's run of a `MakeClosure` an exit handed over,
        /// reifies a frame an exit left -- goes on in machine code only in
        /// its body's twin, compiled for it even for a body that makes no
        /// closure: the twin's sends store their program counters and its
        /// return divorces the frame, so that the frame object records the
        /// program counter the interpreter would have, as the lean code,
        /// which stores none and divorces nothing, left it to the run
        /// loop's pop to record the one the frame was resumed at. A frame
        /// unreified goes on in the lean code, which compiles no twin.
        #[test]
        fn a_frame_the_interpreter_reified_resumes_in_the_twin() {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let code = body();
                note_entry(
                    &mut mutator.jit,
                    &code,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                note_entry(
                    &mut mutator.jit,
                    &code,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                let resume = |mutator: &mut crate::interpreter::Mutator<'_>, reified: bool| {
                    let activation = push_factory(mutator, &code);
                    let frame = reified.then(|| mutator.heap.reify(activation));
                    // The program counter of the last send the frame
                    // stopped at, as the exit's walk wrote it.
                    mutator.heap.activation_set_program_counter(activation, 1);
                    let register_base = mutator.heap.activation_register_base(activation);
                    let crate::jit::Resumption::Returned { value } =
                        crate::jit::resumed(mutator, activation, &code, register_base, 0)
                    else {
                        panic!("the body runs to its return in machine code");
                    };
                    assert_eq!(
                        value,
                        Immediate::small_integer(3).expect("a small integer").bits()
                    );
                    let divorced = frame.map(|frame| {
                        (
                            mutator.heap.frame_activation(frame).is_none(),
                            mutator.heap.frame_register_shape(frame).0,
                        )
                    });
                    mutator.heap.pop_returned();
                    divorced
                };
                assert_eq!(resume(mutator, false), None);
                assert_eq!(
                    mutator.jit.statistics.compiled_twins, 0,
                    "an unreified frame goes on in the lean code"
                );
                assert_eq!(
                    resume(mutator, true),
                    Some((true, 1)),
                    "the twin's return divorced the frame at the program counter it stored"
                );
                assert_eq!(mutator.jit.statistics.compiled_twins, 1);
                assert_eq!(resume(mutator, true), Some((true, 1)));
                assert_eq!(
                    mutator.jit.statistics.compiled_twins, 1,
                    "the twin is compiled once"
                );
            });
        }

        /// Machine code entered without a run is a program to the reach
        /// record (`Mutator::record_program`).
        #[cfg(debug_assertions)]
        #[test]
        fn an_entry_by_hand_reaches_the_program() {
            use crate::reach::{Reach, is_recorded};

            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let code = body();
                enter_twice(&mut mutator.jit, &code);
                let activation = push_factory(mutator, &code);
                mutator.heap.activation_set_program_counter(activation, 1);
                let register_base = mutator.heap.activation_register_base(activation);
                assert!(!is_recorded(Reach::Program));
                assert!(matches!(
                    crate::jit::resumed(mutator, activation, &code, register_base, 0),
                    crate::jit::Resumption::Returned { .. }
                ));
                assert!(is_recorded(Reach::Program));
                mutator.heap.pop_returned();
            });
        }

        /// Pushes a factory's activation of `code`, as the run loop pushes
        /// one: a top-level activation is never entered in machine code.
        fn push_factory(
            mutator: &mut crate::interpreter::Mutator<'_>,
            code: &Rc<CompiledCode>,
        ) -> crate::heap::ActivationReference {
            let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
            mutator
                .heap
                .push_activation(
                    crate::heap::ActivationHeader {
                        receiver: crate::Value::object(class),
                        current_class: Some(class),
                        kind: crate::types::ActivationKind::Factory(class),
                        method: None,
                        feedback_base: FeedbackBase::NOT_ASSIGNED,
                        code: Rc::clone(code),
                        then: crate::types::Continuation::Deliver,
                        counted: true,
                    },
                    crate::interpreter::Arguments::NONE,
                    code.registers_above_header(),
                )
                .unwrap_or_else(|_| panic!("the stack holds the frame"))
        }

        /// Once machine code has returned from the frame the run loop entered
        /// it at, a debug build has written over the whole of it, and the pop
        /// takes the caller, the continuation and whether it counted from
        /// before the entry -- and from the leaf that withholds an arming, the
        /// one thing that changes one of them meanwhile.
        #[cfg(debug_assertions)]
        // spec: vm.machine.returned-frame-never-read
        #[test]
        fn the_pop_of_a_returned_frame_reads_nothing_of_it() {
            use crate::types::Continuation;
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                let code = body_making_a_closure();
                for _ in 0..2 {
                    note_entry(
                        &mut mutator.jit,
                        &code,
                        FeedbackBase::NOT_ASSIGNED,
                        None,
                        None,
                        crate::trace_events::CompileTrigger::Entry,
                    );
                }
                let push = |mutator: &mut crate::interpreter::Mutator<'_>, delivers, counted| {
                    let class = mutator.builtin_class(crate::types::BuiltinClass::Object);
                    let header = crate::heap::ActivationHeader {
                        receiver: crate::Value::object(class),
                        current_class: Some(class),
                        kind: crate::types::ActivationKind::Factory(class),
                        method: None,
                        feedback_base: FeedbackBase::NOT_ASSIGNED,
                        code: Rc::clone(&code),
                        then: if delivers {
                            Continuation::Deliver
                        } else {
                            Continuation::Reexecute
                        },
                        counted,
                    };
                    let registers = code.registers_above_header();
                    mutator
                        .heap
                        .push_activation(header, crate::interpreter::Arguments::NONE, registers)
                        .unwrap_or_else(|_| panic!("the stack holds the frame"))
                };
                let caller = push(mutator, true, true);
                let top = mutator.heap.activation_stack_top();
                let depth = mutator.heap.counted_depth();
                for counted in [true, false] {
                    let entered = push(mutator, false, counted);
                    let register_base = mutator.heap.activation_register_base(entered);
                    let crate::jit::Resumption::Returned { .. } =
                        crate::jit::entered(mutator, entered, &code, register_base)
                    else {
                        panic!("the body runs to its return in machine code");
                    };
                    assert!(
                        mutator.heap.returned_frame_is_overwritten(),
                        "counted {counted}"
                    );
                    let popped = mutator.heap.pop_returned();
                    assert!(matches!(popped.then, Continuation::Reexecute));
                    assert_eq!(popped.counted, counted);
                    let on_top = mutator.heap.top_activation().expect("the caller");
                    assert!(on_top.same(caller));
                    assert_eq!(mutator.heap.activation_stack_top(), top);
                    assert_eq!(mutator.heap.counted_depth(), depth);
                }
                let entered = push(mutator, true, true);
                mutator.heap.note_entered_frame(entered);
                mutator.heap.withhold_arming_until_return(entered);
                let place = mutator.heap.machine_return_address_place(entered);
                mutator.heap.overwrite_returned_frame(place);
                let popped = mutator.heap.pop_returned();
                assert!(matches!(popped.then, Continuation::ArmingWithheld(_)));
                mutator.heap.pop_activation(caller);
            });
        }

        /// A body's data words lie in the zone past its last instruction,
        /// on a cache line no instruction shares, before the next body's
        /// code, and zeroed at install, so that their first run fills
        /// them -- the lean body's transfer word, until the twin is
        /// compiled, and the twin's closure site -- but for the lean body's
        /// budget word, which names the unpointed budget until a state
        /// with a heap points it. The compile of the twin writes the
        /// transfer word with the twin's address of the `MakeClosure`.
        #[test]
        fn data_words_live_with_their_body() {
            let mut state = JitState::for_test(1 << 16, true);
            let making = body_making_a_closure();
            let next = body();
            enter_twice(&mut state, &making);
            enter_twice(&mut state, &next);
            assert_eq!(state.statistics().compiled_bodies, 2);
            let alignment = crate::jit::macro_assembler::BODY_WORDS_ALIGNMENT;
            let words = |state: &JitState, index: usize| {
                let body = &state.bodies[index];
                let zone = state.zone.as_ref().expect("a zone");
                zone.writer
                    .bytes(body.words..body.words_end)
                    .expect("committed")
                    .to_vec()
            };
            assert!(
                words(&state, 0)[8..].iter().all(|byte| *byte == 0),
                "the transfer word zeroed at install"
            );
            let twin = compile_twin(&mut state, 0).expect("the twin fits");
            assert_eq!(twin, 2, "installed after the bodies before it");
            assert_eq!(compile_twin(&mut state, 0), Ok(twin), "compiled once");
            assert_eq!(state.statistics().compiled_twins, 1);
            for (index, word_bytes) in [(0, 16), (1, 8), (2, 24)] {
                let body = &state.bodies[index];
                assert!(body.words < body.end, "the body has data words");
                assert_eq!(body.words_end - body.words, word_bytes);
                assert_eq!(body.words % alignment, 0, "the words start a line");
                assert_eq!(body.end % alignment, 0, "the words end a line");
                let last_instruction = body
                    .map
                    .starts
                    .iter()
                    .map(|offset| body.start + offset)
                    .max()
                    .expect("an instruction");
                assert!(last_instruction < body.words, "past the body's code");
            }
            let (first, second, twin) = (&state.bodies[0], &state.bodies[1], &state.bodies[2]);
            assert!(first.end <= second.start, "before the next body's");
            assert!(second.end <= twin.start, "the twin after both");
            assert_eq!(
                second.budget_word,
                Some(second.words - second.start),
                "a body without transfers has its budget word alone"
            );
            assert!(!first.reifies && twin.reifies);
            assert_eq!((first.twin, twin.lean), (Some(2), Some(0)), "paired");
            assert!(
                words(&state, 2).iter().all(|byte| *byte == 0),
                "the twin's site is zeroed at install"
            );
            let zone = state.zone.as_ref().expect("a zone");
            let expected = zone.writer.zone().executable_address(CodeOffset(
                twin.start + twin.map.machine_offset(2).expect("mapped"),
            )) as u64;
            let mut lean_words = state.unpointed_budget_address().to_le_bytes().to_vec();
            lean_words.extend_from_slice(&expected.to_le_bytes());
            assert_eq!(
                words(&state, 0),
                lean_words,
                "the budget word naming the unpointed budget, and the transfer the twin's"
            );
        }

        /// A zone with room for a body's code but not for its closure
        /// site refuses the body, as a zone too full for its code does:
        /// sites take their room from the zone's.
        #[test]
        fn a_zone_without_room_for_a_body_s_sites_refuses_it() {
            let mut probe = JitState::for_test(1 << 16, true);
            let making = body_making_a_closure();
            enter_twice(&mut probe, &making);
            let installed = &probe.bodies[0];
            let (end, words) = (installed.end as usize, installed.words as usize);
            for (bytes, compiles) in [(words + 8, false), (end - 1, false), (end, true)] {
                let mut state = JitState::for_test(bytes, true);
                let code = body_making_a_closure();
                enter_twice(&mut state, &code);
                assert_eq!(
                    machine_entry(&state, &code).is_some(),
                    compiles,
                    "a zone of {bytes} bytes, the body's words at {words}, its end at {end}"
                );
            }
        }

        /// A twin the zone could not hold even empty is refused for good:
        /// the refusal is recorded on the body's slot, and the twin is
        /// never assembled again, so that the next exit or resumption that
        /// needed it refuses the body (`refuse_for_its_twin`).
        #[test]
        fn a_twin_too_large_for_the_zone_is_never_assembled_again() {
            let mut probe = JitState::for_test(1 << 16, true);
            let making = body_making_a_closure();
            enter_twice(&mut probe, &making);
            compile_twin(&mut probe, 0).expect("a twin fits the probe");
            let (lean, twin) = (&probe.bodies[0], &probe.bodies[1]);
            assert!(
                twin.size() > lean.size(),
                "the twin reifies inline and holds a site of three words"
            );
            let bytes = lean.end as usize;
            let mut state = JitState::for_test(bytes, true);
            let code = body_making_a_closure();
            enter_twice(&mut state, &code);
            assert!(machine_entry(&state, &code).is_some(), "the lean body fits");
            assert_eq!(
                compile_twin(&mut state, 0),
                Err(crate::jit::Refusal::TooLarge)
            );
            assert!(code.jit.twin_refused.get(), "the refusal is recorded");
            assert_eq!(
                compile_twin(&mut state, 0),
                Err(crate::jit::Refusal::TooLarge),
                "and answered without assembling the twin again"
            );
            assert_eq!(state.statistics().compiled_twins, 0);
        }

        /// `call:` sends `value:value:value:`, whose closure stub copies
        /// the three arguments past the send's slots, which end one word
        /// below `call:`'s window end. With every push seating the
        /// ordinary end at the pushed frame's window end -- where the
        /// committed stack may end -- the copies would reach past it: the
        /// stub declines before it writes them, the interpreter's push of
        /// the block grows the stack, and `run` answers what it answers
        /// with the JIT off.
        const AT_THE_ORDINARY_END: &str = indoc::indoc! {"
            class Subject = Object new () (
              call: block = (
                ^block value: 1 value: 2 value: 3
              )
              public run = (
                |
                  index ::= 0.
                  sum ::= 0.
                |
                [index < 20] whileTrue: [
                  sum:: sum + (self call: [:first :second :third | first + second + third + index]).
                  index:: index + 1.
                ].
                ^sum
              )
            ) : ()
        "};

        /// `source` loaded, and an instance of its class.
        fn loaded(source: &str) -> (Interpreter, crate::Root) {
            let module = ns_syntax::parse(source).expect("parse");
            let resolved = crate::resolve(
                module,
                std::rc::Rc::from(source),
                crate::SourceOrigin::File(std::path::PathBuf::from("edge.ns")),
            )
            .expect("resolve");
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            // A body the stress mode `PATCH_STATEMENTS` patched is neither
            // optimized nor inlined, and its baseline code exits at every
            // statement.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::PatchStatements, false);
            // The stress mode `STEP_DEBUGGER` is off for the same reason: a
            // body a step's one-shot breakpoints patched loses its machine code
            // and every copy that inlined it.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::StepDebugger, false);
            let class = interpreter.load_module(&resolved);
            let subject = match interpreter.instantiate(&class, &[]) {
                Ok(subject) => subject,
                Err(_) => panic!("instantiate"),
            };
            (interpreter, subject)
        }

        fn run_at_the_ordinary_end(jit: bool) -> (i64, crate::jit::JitStatistics, u64) {
            let (mut interpreter, subject) = loaded(AT_THE_ORDINARY_END);
            // The calls are to reach the prologues and the closure stubs.
            #[cfg(debug_assertions)]
            interpreter.set_stress(StressMode::InterpretCallees, false);
            interpreter.set_jit_enabled(jit);
            interpreter.enter(|mutator| mutator.heap.set_seat_ordinary_end_at_top(true));
            let mut answer = 0;
            let mut before = interpreter.jit_statistics();
            for round in 0..4 {
                if round == 3 {
                    before = interpreter.jit_statistics();
                }
                let Ok(result) = interpreter.send(&subject, crate::Symbol::intern("run"), &[])
                else {
                    panic!("run raised");
                };
                answer = interpreter.enter(|mutator| {
                    mutator
                        .fetch(&result)
                        .as_small_integer()
                        .expect("a small integer")
                });
            }
            let after = interpreter.jit_statistics();
            let mut statistics = after;
            statistics.exits = after.exits - before.exits;
            statistics.machine_entries = after.machine_entries - before.machine_entries;
            statistics.stack_growths = after.stack_growths - before.stack_growths;
            let disturbances = interpreter.enter(|mutator| mutator.heap.seat_disturbances());
            (answer, statistics, disturbances)
        }

        /// Runs `action` with less of the thread's stack left than an entry
        /// into machine code needs, the rest taken by frames of its own: by
        /// two of them less, since the last may give its room back before
        /// it calls `action`.
        fn short_of_native_stack<T>(action: &mut dyn FnMut() -> T) -> T {
            const TAKEN: usize = 4 << 10;
            let remaining = ns_memory::native_stack::remaining_bytes().expect("known here");
            if remaining < crate::jit::NATIVE_STACK_NEED - 2 * TAKEN {
                return action();
            }
            let taken = std::hint::black_box([0u8; TAKEN]);
            let answer = short_of_native_stack(action);
            std::hint::black_box(&taken);
            answer
        }

        /// A program whose frames are entered in every way there is, and
        /// which answers 20,100 whichever of them are refused.
        const EVERY_WAY_IN: &str = indoc::indoc! {"
            class Subject = Object new () (
              public doesNotUnderstand: message = (
                ^message selector size
              )
              add: value = (
                ^value + 1
              )
              apply: block to: value = (
                ^(block value: value) - (add: 0)
              )
              leaving: value = (
                ^value + self missing
              )
              printed: value = (
                ^value printString size
              )
              public run = (
                |
                  sum ::= 0.
                  index ::= 0.
                |
                [index < 200] whileTrue: [
                  sum:: sum + (apply: [:value | value + 2] to: index).
                  printed: sum.
                  index = 100 ifTrue: [leaving: index].
                  index:: index + 1.
                ].
                ^sum
              )
            ) : ()
        "};

        /// `count` statements, each a send and an assignment, of `sum` and
        /// the parameter `value`.
        fn statements(count: usize) -> String {
            "sum:: sum + (value max: sum).\n".repeat(count)
        }

        /// A program whose `run` has machine code before `isLast` has it
        /// evaluate `last`, in a method nothing else sends, whose leaf
        /// compiles what `members` declare.
        fn compiling_in_a_leaf(members: &str, last: &str) -> String {
            indoc::formatdoc! {"
                class Subject = Object new (
                  |
                    public isLast ::= false.
                    kept
                  |
                ) (
                  {members}
                  last: value = (
                    ^{last}
                  )
                  small: value = (
                    ^value + 1
                  )
                  public run = (
                    |
                      index ::= 0.
                    |
                    [index < 50] whileTrue: [
                      small: index.
                      isLast ifTrue: [
                        last: index.
                      ].
                      index:: index + 1.
                    ].
                    ^index
                  )
                ) : ()
            "}
        }

        /// A program whose `run` has machine code that sends `operator` to
        /// `LargeInteger`s of two digits, and once `isLast` to those of
        /// `left` and `right` digits, none of them zero, which `prepare`
        /// makes: one third and one seventh of a power of two.
        fn calculating_in_a_leaf(operator: &str, left: usize, right: usize) -> String {
            indoc::formatdoc! {"
                class Subject = Object new (
                  |
                    public isLast ::= false.
                    left
                    right
                  |
                ) (
                  apply: receiver to: argument = (
                    ^receiver {operator} argument
                  )
                  public prepare = (
                    left:: (1 << {left_bits}) // 3.
                    right:: (1 << {right_bits}) // 7.
                  )
                  public run = (
                    |
                      small = (1 << 100) // 3.
                      index ::= 0.
                    |
                    [index < 50] whileTrue: [
                      apply: small to: small.
                      index:: index + 1.
                    ].
                    isLast ifTrue: [
                      apply: left to: right.
                    ].
                    ^index
                  )
                ) : ()
            ", left_bits = left * 64, right_bits = right * 64}
        }

        /// The room an entry checks for on the thread's stack holds the
        /// deepest leaves with as much to spare as they take. A leaf that
        /// compiles -- the miss, the initializer, the forcing and the twin
        /// leaf -- takes the same whatever the body's length and its
        /// frame's width, since a baseline compile recurses over nothing. A
        /// mirror method's leaf recurses only in `ArbitraryInteger`'s
        /// multiplication and division, once a halving of an operand. The
        /// use is counted from the check, on a painted stack.
        // spec: vm.machine.native-stack-room
        #[test]
        fn the_deepest_leaves_fit_the_room_an_entry_checks_for() {
            /// How long the bodies are: in statements, one near the largest a
            /// zone takes and one whose twin it takes beside it; in slots and
            /// in locals, one long and one wide. On AArch64 a conditional
            /// branch reaches 1 MiB and a longer body is refused, so that no
            /// leaf would compile it: a statement takes about 920 bytes there,
            /// a slot 980 and a local 90, by which each body, lean or twin,
            /// stays under half of that.
            const LONGEST: usize = if cfg!(target_arch = "aarch64") {
                500
            } else {
                8_000
            };
            const LONG: usize = if cfg!(target_arch = "aarch64") {
                500
            } else {
                4_000
            };
            const SLOTS: usize = if cfg!(target_arch = "aarch64") {
                500
            } else {
                2_000
            };
            const WIDE: usize = if cfg!(target_arch = "aarch64") {
                5_000
            } else {
                20_000
            };
            let long = statements(LONG);
            let locals: String = (0..WIDE)
                .map(|local| format!("l{local} ::= {local}. "))
                .collect();
            let slots: String = (0..SLOTS)
                .map(|slot| format!("s{slot} = value max: {slot}. "))
                .collect();
            let method = |locals: &str, body: &str| {
                format!("callee: value = (| sum ::= 0. {locals} | {body} ^sum)")
            };
            let programs = [
                ("miss, small", method("", ""), "callee: value"),
                (
                    "miss, long",
                    method("", &statements(LONGEST)),
                    "callee: value",
                ),
                (
                    "miss, wide",
                    method(&locals, "sum:: l0 + value."),
                    "callee: value",
                ),
                (
                    "initializer, long",
                    format!("class Big on: value = Object new (| {slots} |) ()"),
                    "Big on: value",
                ),
                (
                    "forcing",
                    "forced: value = (|| first = second + 1. second = value max: 3. || ^first)"
                        .to_owned(),
                    "forced: value",
                ),
                (
                    "twin, long",
                    format!("keeping: value = (| sum ::= 0. | {long} kept:: [value]. ^sum)"),
                    "keeping: value",
                ),
            ];
            fn on_a_thread<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn(run)
                    .expect("a thread")
                    .join()
                    .expect("the run finished")
            }
            let fits = |what: &str, used: usize| {
                assert!(
                    used <= crate::jit::NATIVE_STACK_NEED / 2,
                    "{what}: {used} bytes leave no margin"
                );
            };
            for (what, members, last) in programs {
                let source = compiling_in_a_leaf(&members, last);
                let (used, [bodies, twins, refused]) =
                    on_a_thread(move || deepest_compiling_leaf(&source));
                eprintln!("{what}: {used} bytes, {bodies} bodies and {twins} twins compiled");
                assert!(used > 0, "{what}: no leaf compiled");
                // `last:` and the body itself, besides what `long` sends.
                let least = if what == "miss, long" { 3 } else { 2 };
                assert!(
                    bodies >= least,
                    "{what}: {bodies} bodies compiled of at least {least}, and {refused} refused"
                );
                if what.starts_with("twin") {
                    assert!(twins > 0, "{what}: no leaf compiled the twin");
                }
                fits(what, used);
            }
            for (operator, left, right) in [("*", 300, 1 << 20), ("\\\\", 524_293, 262_145)] {
                let source = calculating_in_a_leaf(operator, left, right);
                let (small, used) = on_a_thread(move || deepest_calculating_leaf(&source));
                let what = format!("{left} digits {operator} {right}");
                eprintln!("{what}: {used} bytes, of two digits {small}");
                assert!(used > small + (2 << 10), "{what}: no leaf calculated it");
                fits(&what, used);
            }
        }

        /// Sends `selector` to `subject`, which raises nothing.
        fn send_quietly(
            interpreter: &mut Interpreter,
            subject: &crate::Root,
            selector: &str,
            arguments: &[crate::Root],
        ) {
            let sent = crate::Symbol::intern(selector);
            if interpreter.send(subject, sent, arguments).is_err() {
                panic!("{selector} raised");
            }
        }

        /// How deep the leaves went on the thread's stack in a run of
        /// `source` (`calculating_in_a_leaf`) over small operands, and in
        /// one that ends with the large ones.
        fn deepest_calculating_leaf(source: &str) -> (usize, usize) {
            use super::super::leaf_stack::{Over, deepest_over};
            let (mut interpreter, subject) = loaded(source);
            interpreter.set_jit_enabled(true);
            interpreter.set_optimization_budget(i64::MAX);
            unstressed(&mut interpreter);
            send_quietly(&mut interpreter, &subject, "prepare", &[]);
            for _ in 0..3 {
                send_quietly(&mut interpreter, &subject, "run", &[]);
            }
            let small = deepest_over(Over::EveryEntry, || {
                send_quietly(&mut interpreter, &subject, "run", &[]);
            });
            let is_last = interpreter.stash(crate::Value::boolean(true));
            send_quietly(&mut interpreter, &subject, "isLast:", &[is_last]);
            let used = deepest_over(Over::EveryEntry, || {
                send_quietly(&mut interpreter, &subject, "run", &[]);
            });
            (small, used)
        }

        /// How deep the leaves went on the thread's stack in the run of
        /// `source` that evaluates `last` first (`compiling_in_a_leaf`), and
        /// the bodies and the twins compiled in it and the bodies refused.
        fn deepest_compiling_leaf(source: &str) -> (usize, [u64; 3]) {
            use super::super::leaf_stack::{Over, deepest_over};
            let (mut interpreter, subject) = loaded(source);
            interpreter.set_jit_enabled(true);
            // Nothing is optimized: that compile runs at a safepoint, not in
            // a leaf. And no stress mode compiles `last` before it is sent,
            // or collects at every step of a body this long.
            interpreter.set_optimization_budget(i64::MAX);
            unstressed(&mut interpreter);
            for _ in 0..2 {
                send_quietly(&mut interpreter, &subject, "run", &[]);
            }
            let is_last = interpreter.stash(crate::Value::boolean(true));
            send_quietly(&mut interpreter, &subject, "isLast:", &[is_last]);
            let before = interpreter.jit_statistics();
            let used = deepest_over(Over::CompilingEntries, || {
                send_quietly(&mut interpreter, &subject, "run", &[]);
            });
            let after = interpreter.jit_statistics();
            let counts = [
                after.compiled_bodies - before.compiled_bodies,
                after.compiled_twins - before.compiled_twins,
                after.refused_bodies - before.refused_bodies,
            ];
            (used, counts)
        }

        /// Turns off the environment's stress modes that decide by
        /// themselves what is compiled, collected, freed or stopped, for a
        /// test that counts what its own program does.
        fn unstressed(interpreter: &mut Interpreter) {
            interpreter.set_stress(StressMode::CompileEarly, false);
            interpreter.set_stress(StressMode::OptimizeEarly, false);
            interpreter.set_stress(StressMode::ForceDeopts, false);
            interpreter.set_stress(StressMode::DiscardOptimized, false);
            #[cfg(debug_assertions)]
            {
                interpreter.set_stress(StressMode::ClearCaches, false);
                interpreter.set_stress(StressMode::CompactCode, false);
                interpreter.set_stress(StressMode::CollectNursery, false);
                interpreter.set_stress(StressMode::CollectHeap, false);
                interpreter.set_stress(StressMode::MoveObjects, false);
                interpreter.set_stress(StressMode::SuspendFrames, false);
                interpreter.set_stress(StressMode::PauseDebugger, false);
                interpreter.set_stress(StressMode::LeaveCallers, false);
                interpreter.set_stress(StressMode::InterpretCallees, false);
            }
        }

        /// `run`'s statistics before and after.
        fn over_a_run(
            interpreter: &mut Interpreter,
            subject: &crate::Root,
        ) -> (crate::JitStatistics, crate::JitStatistics) {
            let before = interpreter.jit_statistics();
            let answer = interpreter.send(subject, crate::Symbol::intern("run"), &[]);
            let Ok(answer) = answer else {
                panic!("run raised");
            };
            let answer = interpreter.enter(|mutator| mutator.fetch(&answer).as_small_integer());
            assert_eq!(answer, Some(200 * 201 / 2));
            (before, interpreter.jit_statistics())
        }

        /// The entries `EVERY_WAY_IN` had refused for lack of room: at a
        /// push, at a loop's head, by a call and by a call of a block, each
        /// counted alone, while the run entered no machine code.
        fn all_refused(interpreter: &mut Interpreter, subject: &crate::Root, what: &str) {
            let (before, after) = over_a_run(interpreter, subject);
            assert_eq!(
                (after.machine_entries, after.called_entries),
                (before.machine_entries, before.called_entries),
                "{what}"
            );
            let (now, then) = (after.entries_without_room, before.entries_without_room);
            for (way, count) in [
                ("at a push", now.at_a_push - then.at_a_push),
                ("at a loop's head", now.at_a_loop_head - then.at_a_loop_head),
                ("by a call", now.by_a_call - then.by_a_call),
                (
                    "by a closure call",
                    now.by_a_closure_call - then.by_a_closure_call,
                ),
            ] {
                assert!(count > 0, "{what}, {way}: {now:?}");
            }
        }

        /// An entry into machine code -- at a push, at a loop's head, and by
        /// a call of a method and of a block -- is made
        /// only where the thread's stack has the room its leaves need and the
        /// activation stack the room the operating system may write in;
        /// without either the program runs interpreted, to the same answer.
        // spec: vm.machine.native-stack-room
        #[test]
        fn an_entry_is_refused_where_either_stack_lacks_room() {
            std::thread::Builder::new()
                .stack_size(8 << 20)
                .spawn(|| {
                    let (mut interpreter, subject) = loaded(EVERY_WAY_IN);
                    unstressed(&mut interpreter);
                    interpreter.set_jit_enabled(true);
                    let enters = |interpreter: &mut Interpreter| {
                        let (before, after) = over_a_run(interpreter, &subject);
                        assert!(after.machine_entries > before.machine_entries);
                        assert_eq!(after.entries_without_room, before.entries_without_room);
                    };
                    over_a_run(&mut interpreter, &subject);
                    enters(&mut interpreter);
                    short_of_native_stack(&mut || {
                        all_refused(&mut interpreter, &subject, "the thread's stack lacks room");
                    });
                    interpreter.enter(|mutator| mutator.heap.withhold_fault_room(true));
                    all_refused(&mut interpreter, &subject, "the activation stack does");
                    interpreter.enter(|mutator| mutator.heap.withhold_fault_room(false));
                    enters(&mut interpreter);
                })
                .expect("a thread")
                .join()
                .expect("the runs finished");
        }

        /// A frame that left machine code goes back in -- after the send it
        /// left at, or in optimized code at the head of the loop whose poll it
        /// left at -- only where both stacks still have their room, and
        /// otherwise goes on in the interpreter, to the same answer: the room
        /// is withheld between the exit and the entry.
        #[cfg(debug_assertions)]
        // spec: vm.machine.native-stack-room
        // spec: vm.machine.switch-into-optimized-code
        #[test]
        fn a_return_into_machine_code_is_refused_where_either_stack_lacks_room() {
            type Withhold = fn(&mut crate::interpreter::Mutator<'_>, bool);
            type BeforeResumption = fn(&mut crate::interpreter::Mutator<'_>);
            let ways: [(
                Withhold,
                crate::jit::inlining_tests::PollHook,
                BeforeResumption,
            ); 2] = [
                (
                    |_, withheld| super::super::NATIVE_STACK_WITHHELD.set(withheld),
                    |_, _| super::super::NATIVE_STACK_WITHHELD.set(true),
                    |_| super::super::NATIVE_STACK_WITHHELD.set(true),
                ),
                (
                    |mutator, withheld| mutator.heap.withhold_fault_room(withheld),
                    |mutator, _| mutator.heap.withhold_fault_room(true),
                    |mutator| mutator.heap.withhold_fault_room(true),
                ),
            ];
            for (withhold, after_poll_exit, before_resumption) in ways {
                let (mut interpreter, subject) = loaded(EVERY_WAY_IN);
                unstressed(&mut interpreter);
                interpreter.set_every_safepoint_exits(true);
                interpreter.set_jit_enabled(true);
                interpreter.set_stress(StressMode::OptimizeEarly, true);
                interpreter.set_scavenge_threshold(4 << 10);
                for _ in 0..3 {
                    over_a_run(&mut interpreter, &subject);
                }
                let (before, after) = over_a_run(&mut interpreter, &subject);
                assert!(
                    after.optimized_switches > before.optimized_switches,
                    "{after:?}"
                );
                interpreter.enter(|mutator| {
                    mutator.jit.after_poll_exit = Some(after_poll_exit);
                });
                // Not every run scavenges in optimized code.
                let before = interpreter.jit_statistics();
                let after = (0..20)
                    .map(|_| over_a_run(&mut interpreter, &subject).1)
                    .find(|after| {
                        after.entries_without_room.at_a_loop_head
                            > before.entries_without_room.at_a_loop_head
                    })
                    .expect("a frame leaves its optimized code at a poll");
                interpreter.enter(|mutator| {
                    mutator.jit.after_poll_exit = None;
                    withhold(mutator, false);
                });
                assert_eq!(
                    after.optimized_switches, before.optimized_switches,
                    "no frame enters optimized code after the first poll's: {after:?}"
                );

                // Baseline code, whose `run` calls `leaving:` rather than
                // inline it.
                let (mut interpreter, subject) = loaded(EVERY_WAY_IN);
                unstressed(&mut interpreter);
                interpreter.set_jit_enabled(true);
                over_a_run(&mut interpreter, &subject);
                let (before, after) = over_a_run(&mut interpreter, &subject);
                assert!(
                    after.returns_into_standing > before.returns_into_standing,
                    "{after:?}"
                );
                interpreter
                    .enter(|mutator| mutator.jit.before_resumption = Some(before_resumption));
                let (before, after) = over_a_run(&mut interpreter, &subject);
                interpreter.enter(|mutator| {
                    mutator.jit.before_resumption = None;
                    withhold(mutator, false);
                });
                assert_eq!(
                    after.returns_into_standing, before.returns_into_standing,
                    "{after:?}"
                );
                assert_eq!(after.resumed_entries, before.resumed_entries, "{after:?}");
                assert!(
                    after.entries_without_room.after_standing
                        > before.entries_without_room.after_standing,
                    "{after:?}"
                );
                assert!(
                    after.entries_without_room.after_a_send
                        > before.entries_without_room.after_a_send,
                    "{after:?}"
                );
            }
        }

        /// A closure stub's copies of a block row's arguments, which lie
        /// past the sender's window before the block's prologue checks its
        /// frame's room, are made only below the ordinary end, and a
        /// prologue's frame only below it or after the growth leaf raised
        /// it: at the end the call declines or the leaf grows the stack
        /// first, the sentinel each seat writes right above the end stays
        /// whole until then, and the program answers the interpreter's
        /// value.
        #[test]
        fn a_closure_stub_declines_copies_past_the_ordinary_end() {
            let (expected, _, interpreted_disturbances) = run_at_the_ordinary_end(false);
            assert_eq!(expected, 20 * 6 + 190);
            assert_eq!(
                interpreted_disturbances, 0,
                "the interpreter writes nothing past it"
            );
            let (answer, statistics, disturbances) = run_at_the_ordinary_end(true);
            assert_eq!(answer, expected, "the interpreter's answer");
            assert!(statistics.machine_entries > 0, "machine code ran");
            assert!(
                statistics.exits + statistics.stack_growths > 0,
                "the calls at the edge are refused, or grow the stack first"
            );
            assert_eq!(
                disturbances, 0,
                "no word past a seated ordinary end is written before the stack grows"
            );
        }

        /// A full zone refuses no body for good: the body that found no
        /// room counts its entries again, a compaction is asked for, and
        /// until one frees room a body that found no room counts its
        /// entries but compiles nothing.
        #[test]
        fn a_full_zone_asks_for_a_compaction() {
            let mut state = JitState::for_test(zone_bytes_with_room(1_344), true);
            let bodies: Vec<Rc<CompiledCode>> = (0..200).map(|_| body()).collect();
            for code in &bodies {
                enter_twice(&mut state, code);
            }
            let statistics = state.statistics();
            assert!(statistics.compiled_bodies >= 1);
            assert!(statistics.compiled_bodies < 200, "the zone fills");
            assert_eq!(statistics.refused_bodies, 0, "no room refuses nothing");
            assert!(state.compaction_requested());
            assert!(state.zone_exhausted);
            let last = bodies.last().expect("a body");
            let first_refused = bodies
                .iter()
                .find(|code| machine_entry(&state, code).is_none())
                .expect("a body found no room");
            assert_eq!(
                format!("{:?}", first_refused.jit),
                "JitSlot::Counting(0)",
                "back to counting"
            );
            assert_eq!(
                format!("{:?}", last.jit),
                "JitSlot::Counting(0)",
                "tried once while exhausted, and found no room either"
            );
            assert_eq!(machine_entry(&state, last), None);
            let compiled = state.statistics().compiled_bodies;
            enter_twice(&mut state, last);
            assert_eq!(state.statistics().compiled_bodies, compiled);
            assert_eq!(
                format!("{:?}", last.jit),
                "JitSlot::Counting(2)",
                "known not to fit: due, held at the entry that compiles"
            );
            state.note_full_collection();
            state.compaction_requested = false;
            note_entry(
                &mut state,
                last,
                FeedbackBase::NOT_ASSIGNED,
                None,
                None,
                crate::trace_events::CompileTrigger::Entry,
            );
            assert!(state.compaction_requested(), "the zone is still full");
        }

        /// An exhausted zone asks for a compaction again once it has held
        /// `COMPILES_HELD_BEFORE_RETRY` compiles, and twice as many after
        /// each further compaction in a row that left it exhausted: its
        /// end waits on entries, never on allocation or time.
        #[test]
        fn an_exhausted_zone_asks_again_after_its_held_compiles() {
            let mut state = JitState::for_test(zone_bytes_with_room(1_344), true);
            let bodies: Vec<Rc<CompiledCode>> = (0..200).map(|_| body()).collect();
            for code in &bodies {
                enter_twice(&mut state, code);
            }
            assert!(state.zone_exhausted);
            let last = bodies.last().expect("a body");
            // Due, and known not to fit: every entry from now on is held.
            enter_twice(&mut state, last);
            for fruitless in 1..=3 {
                // As a fruitless compaction leaves it.
                state.compaction_requested = false;
                state.held_compiles = 0;
                state.fruitless_compactions = fruitless;
                let wait = crate::jit::zone::compiles_held_before_retry(fruitless);
                assert_eq!(
                    wait,
                    crate::jit::zone::COMPILES_HELD_BEFORE_RETRY << (fruitless - 1)
                );
                for _ in 1..wait {
                    note_entry(
                        &mut state,
                        last,
                        FeedbackBase::NOT_ASSIGNED,
                        None,
                        None,
                        crate::trace_events::CompileTrigger::Entry,
                    );
                }
                assert!(!state.compaction_requested(), "one held compile short");
                note_entry(
                    &mut state,
                    last,
                    FeedbackBase::NOT_ASSIGNED,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                assert!(state.compaction_requested(), "asked again");
                assert!(state.zone_exhausted, "but compiling nothing until then");
            }
        }

        /// A zone exhausted for a large body still compiles a small one that
        /// fits the room it has, while a body known not to fit is held.
        #[test]
        fn an_exhausted_zone_compiles_a_body_that_fits() {
            let mut state = JitState::for_test(65_536, true);
            let first = body();
            enter_twice(&mut state, &first);
            assert!(machine_entry(&state, &first).is_some());
            let room = {
                let zone = state.zone.as_ref().expect("a zone");
                zone.limit - zone.next_offset
            };
            assert!(room > 4_096, "room left: {room}");
            // As a compile of a body larger than the room left leaves it.
            state.zone_exhausted = true;
            state.wanted_bytes = room + 1;
            let large = body();
            large.jit.needed.set(room + 1);
            enter_twice(&mut state, &large);
            assert_eq!(machine_entry(&state, &large), None, "held: it does not fit");
            assert_eq!(state.held_compiles, 1);
            let small = body();
            enter_twice(&mut state, &small);
            assert!(
                machine_entry(&state, &small).is_some(),
                "compiled: it fits the room left"
            );
            assert!(state.zone_exhausted, "still exhausted for the large one");
            assert!(!state.compaction_requested(), "and asking for nothing");
        }

        /// A compiled block pushed while the JIT is off is refused for
        /// good, and its machine entry row, which the closure stubs jump
        /// through, names its machine code no more once the JIT is on
        /// again: the switch cleared it, and the refused body's push does
        /// not write it afresh.
        #[test]
        fn a_block_refused_while_the_jit_is_off_keeps_no_machine_entry_row() {
            let mut interpreter = Interpreter::bootstrap_with(crate::Lowering::Optimized);
            interpreter.set_jit_enabled(true);
            let block = Rc::new(CompiledCode::new(
                CodeKind::Block,
                vec![Instruction::ImplicitReturn { register: 14 }],
                0,
                15,
                0,
                Vec::new(),
                ns_syntax::Span::new(0, 0),
            ));
            let feedback_base = FeedbackBase::from_raw(0);
            let id = interpreter.enter(|mutator| {
                note_entry(
                    &mut mutator.jit,
                    &block,
                    feedback_base,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                note_entry(
                    &mut mutator.jit,
                    &block,
                    feedback_base,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                assert!(machine_entry(&mutator.jit, &block).is_some(), "compiled");
                let id = mutator.heap.code_id(&block);
                super::super::note_block_entry(mutator, id, &block);
                assert!(
                    mutator.heap.machine_entry_recorded(id),
                    "its push wrote the row"
                );
                id
            });
            interpreter.set_jit_enabled(false);
            interpreter.enter(|mutator| {
                // The push of the block while the JIT is off.
                note_entry(
                    &mut mutator.jit,
                    &block,
                    feedback_base,
                    None,
                    None,
                    crate::trace_events::CompileTrigger::Entry,
                );
                super::super::note_block_entry(mutator, id, &block);
                assert_eq!(format!("{:?}", block.jit), "JitSlot::Refused");
            });
            interpreter.set_jit_enabled(true);
            interpreter.enter(|mutator| {
                super::super::note_block_entry(mutator, id, &block);
                assert!(
                    !mutator.heap.machine_entry_recorded(id),
                    "no row names the refused body's machine code"
                );
            });
        }
    }
}

/// Machine code for an architecture other than the host's: every stub and
/// every body the shipped core library and the language goldens compile
/// to, assembled for AAPCS64 on whatever host the suite runs on, so that
/// an operation the AArch64 encoder cannot lay out is found without an
/// AArch64 machine.
#[cfg(all(test, ns_jit))]
mod cross_assembly_tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use ns_assembler::Assembled;

    use super::macro_assembler::Abi;
    use super::{CompileSettings, FeedbackBase, assemble, baseline, stubs, targets};
    use crate::Lowering;
    use crate::bytecode::{CompiledCode, Instruction};
    use crate::mixin::{MethodEntry, Mixin, MixinMethod};

    /// The bytes of an assembled stub are whole AArch64 instructions.
    fn assert_instructions(name: &str, bytes: &[u8]) {
        assert!(!bytes.is_empty(), "the {name} stub has code");
        assert_eq!(bytes.len() % 4, 0, "the {name} stub is whole instructions");
    }

    /// The stubs a send's call may go through before its callee has taken it,
    /// but the accessors'.
    fn called_stubs(abi: Abi) -> [(&'static str, Assembled); 6] {
        [
            ("miss", stubs::assemble_miss_stub(abi)),
            ("refusing", stubs::assemble_refusing_stub(abi)),
            ("polymorphic", targets::assemble_polymorphic_stub(abi)),
            ("megamorphic", targets::assemble_megamorphic_stub(abi)),
            (
                "dispatching",
                targets::assemble_dispatching_stub(abi, false),
            ),
            (
                "counting dispatching",
                targets::assemble_dispatching_stub(abi, true),
            ),
        ]
    }

    /// The first instruction of `code` that names one of the registers of
    /// `abi` an operand may lie in, as the disassembler writes it.
    fn names_an_operand_register(abi: Abi, code: &[u8]) -> Option<String> {
        use ns_assembler::Register;
        use yaxpeax_arch::{Decoder, U8Reader};

        /// x64's general registers by number, in each of their widths.
        const X64_NAMES: [[&str; 4]; 16] = [
            ["rax", "eax", "ax", "al"],
            ["rcx", "ecx", "cx", "cl"],
            ["rdx", "edx", "dx", "dl"],
            ["rbx", "ebx", "bx", "bl"],
            ["rsp", "esp", "sp", "spl"],
            ["rbp", "ebp", "bp", "bpl"],
            ["rsi", "esi", "si", "sil"],
            ["rdi", "edi", "di", "dil"],
            ["r8", "r8d", "r8w", "r8b"],
            ["r9", "r9d", "r9w", "r9b"],
            ["r10", "r10d", "r10w", "r10b"],
            ["r11", "r11d", "r11w", "r11b"],
            ["r12", "r12d", "r12w", "r12b"],
            ["r13", "r13d", "r13w", "r13b"],
            ["r14", "r14d", "r14w", "r14b"],
            ["r15", "r15d", "r15w", "r15b"],
        ];

        let roles = super::macro_assembler::Roles::of_abi(abi);
        let operands: Vec<Register> = (roles.allocatable.iter().copied())
            .filter(|register| roles.takes_operand(*register))
            .collect();
        assert!(!operands.is_empty(), "{abi:?}");
        let names: Vec<String> = (operands.iter())
            .flat_map(|register| match abi {
                Abi::Windows64 | Abi::SystemV => X64_NAMES[usize::from(register.0)]
                    .map(str::to_owned)
                    .to_vec(),
                Abi::Aapcs64 => vec![format!("x{}", register.0), format!("w{}", register.0)],
            })
            .collect();
        let named = |text: &String| {
            text.split(|character: char| !character.is_ascii_alphanumeric())
                .any(|word| names.iter().any(|name| name == word))
        };
        match abi {
            Abi::Windows64 | Abi::SystemV => {
                iced_x86::Decoder::new(64, code, iced_x86::DecoderOptions::NONE)
                    .into_iter()
                    .map(|instruction| instruction.to_string())
                    .find(named)
            }
            Abi::Aapcs64 => {
                let decoder = yaxpeax_arm::armv8::a64::InstDecoder::default();
                code.chunks(4)
                    .map(|word| {
                        (decoder.decode(&mut U8Reader::new(word)))
                            .expect("every word decodes")
                            .to_string()
                    })
                    .find(named)
            }
        }
    }

    /// A callee that refuses a call has its send run again with the operands
    /// where the call left them, so nothing between the call and the refusal
    /// touches a register one may lie in: no stub a call reaches, in none of
    /// its ways, no prologue, and no template of a body, whatever register an
    /// idiom of theirs takes.
    // spec: vm.machine.decline-before-write
    #[test]
    fn nothing_a_call_reaches_names_a_register_an_operand_may_lie_in() {
        let bodies = golden_bodies(Lowering::Optimized);
        for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
            for (name, stub) in called_stubs(abi) {
                assert_eq!(
                    names_an_operand_register(abi, &stub.bytes),
                    None,
                    "{abi:?} {name}"
                );
            }
            let (accessors, _) = targets::assemble_accessor_stubs(abi);
            assert_eq!(
                names_an_operand_register(abi, &accessors.bytes),
                None,
                "{abi:?} accessors"
            );
            let mut assembled = 0;
            for (code, method) in &bodies {
                let settings = CompileSettings {
                    counting: true,
                    futures_exit: false,
                    annotate: false,
                    literal_base: None,
                };
                let Ok(body) = assemble(
                    abi,
                    settings,
                    code,
                    FeedbackBase::from_raw(0),
                    method.as_ref(),
                    baseline::BodyCopy::Lean,
                ) else {
                    continue;
                };
                let end = (body.words.as_ref())
                    .map_or(body.code.bytes.len(), |words| words.start as usize);
                assert_eq!(
                    names_an_operand_register(abi, &body.code.bytes[..end]),
                    None,
                    "{abi:?}\n{}",
                    crate::bytecode::disassemble(code, "body")
                );
                assembled += 1;
            }
            assert!(assembled > 1_000, "{abi:?}: {assembled} bodies");
        }
    }

    #[test]
    fn every_stub_assembles_for_aapcs64() {
        let abi = Abi::Aapcs64;
        let stubs = [
            ("entry", stubs::assemble_entry_stub(abi)),
            ("call", stubs::assemble_call_stub(abi)),
            ("closure call", stubs::assemble_closure_call_stub(abi)),
            ("exit", stubs::assemble_exit_stub(abi).0),
            ("resume", stubs::assemble_resume_stub(abi)),
            ("return", stubs::assemble_return_stub(abi)),
            ("cut", stubs::assemble_cut_stub(abi)),
            ("operation", stubs::assemble_operation_stub(abi)),
        ]
        .into_iter()
        .chain(called_stubs(abi));
        for (name, assembled) in stubs {
            assert_instructions(name, &assembled.bytes);
        }
        // The accessor stubs are one piece of code and the offsets of its
        // entries, each of which a cell jumps to, so each must start an
        // instruction inside it.
        let (accessors, entries) = targets::assemble_accessor_stubs(abi);
        assert_instructions("accessor", &accessors.bytes);
        // Destructured, so that an entry added later is checked too.
        let targets::AccessorEntries {
            getters,
            setters,
            parameters,
            mirror_methods,
            row_stubs,
            nil,
            true_constant,
            false_constant,
            receiver,
            act,
            guarded_getters,
            guarded_setters,
            nested_classes,
            guarded_nested_classes,
            closure_values,
            values_of_parameters,
            culls,
            builtin_classes,
        } = entries;
        let offsets = [
            getters,
            setters,
            parameters,
            mirror_methods,
            row_stubs,
            guarded_getters,
            guarded_setters,
            nested_classes,
            guarded_nested_classes,
            closure_values,
            values_of_parameters,
            culls,
            builtin_classes,
        ]
        .into_iter()
        .flatten()
        .chain([nil, true_constant, false_constant, receiver, act]);
        let length = accessors.bytes.len();
        for offset in offsets {
            let offset = usize::try_from(offset).expect("an offset");
            assert!(
                offset < length,
                "an accessor entry at {offset} lies inside the code"
            );
            assert_eq!(
                offset % 4,
                0,
                "the accessor entry at {offset} starts an instruction"
            );
        }
    }

    /// A body to compile: its code, and the method it is the body of when
    /// it is one's.
    type Body = (Rc<CompiledCode>, Option<Rc<MixinMethod>>);

    fn collect(code: &Rc<CompiledCode>, method: Option<&Rc<MixinMethod>>, into: &mut Vec<Body>) {
        // A block several bodies make is one body.
        if into.iter().any(|(body, _)| Rc::ptr_eq(body, code)) {
            return;
        }
        for instruction in code.instructions() {
            if let Instruction::MakeClosure { code: block, .. } = instruction {
                collect(&block, None, into);
            }
        }
        into.push((Rc::clone(code), method.cloned()));
    }

    fn collect_mixin(mixin: &Rc<Mixin>, into: &mut Vec<Body>) {
        for entry in mixin.methods.values() {
            match entry {
                MethodEntry::Compiled(method) => collect(&method.code, Some(method), into),
                MethodEntry::Factory(factory) => collect(&factory.code, None, into),
                MethodEntry::SlotAccessor(_) | MethodEntry::Primitive(_) => {}
            }
        }
        for code in [
            &mixin.initializer_code,
            &mixin.own_initializer_code,
            &mixin.standalone_initializer_code,
        ]
        .into_iter()
        .flatten()
        .chain(&mixin.clause_codes)
        {
            collect(code, None, into);
        }
        if let Some(class_side) = &mixin.class_side {
            collect_mixin(class_side, into);
        }
        for nested in mixin.declared_nested().iter() {
            collect_mixin(nested, into);
        }
    }

    fn sources_under(directory: &Path, into: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
            .expect("a directory")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                sources_under(&path, into);
            } else if path.extension().is_some_and(|extension| extension == "ns") {
                into.push(path);
            }
        }
    }

    /// Every body of the shipped core library and of the programs under
    /// `goldens/language/` that resolve, compiled under `lowering`.
    pub(super) fn golden_bodies(lowering: Lowering) -> Vec<Body> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        sources_under(&root.join("goldens/language"), &mut files);
        let mut modules = vec![crate::interpreter::kernel::resolved_kernel()];
        for shipped in crate::interpreter::core_library::SHIPPED_MODULES {
            modules.push(crate::interpreter::core_library::resolved_shipped_module(
                shipped.name,
            ));
        }
        for file in &files {
            let source = std::fs::read_to_string(file).expect("readable");
            // A golden that does not parse or resolve records that error
            // and compiles nothing.
            let resolved = ns_syntax::parse(&source).ok().and_then(|module| {
                crate::resolve(
                    module,
                    Rc::from(source.as_str()),
                    crate::SourceOrigin::File(file.clone()),
                )
                .ok()
            });
            if let Some(resolved) = resolved {
                modules.push(Rc::new(resolved));
            }
        }
        let mut interpreter = crate::Interpreter::bootstrap_with(lowering);
        let mut bodies = Vec::new();
        for module in &modules {
            collect_mixin(&interpreter.compile_module(module), &mut bodies);
        }
        bodies
    }

    /// A listing's annotations cost the code nothing: every body of the
    /// core library and the goldens assembles to the same bytes with and
    /// without them, for every convention, lean and twin; and annotated,
    /// it names each call and jump out of it.
    // spec: vm.machine.tracing-changes-nothing
    #[test]
    fn annotating_changes_no_byte() {
        use crate::trace_events::{Annotation, Position};
        let mut annotated = 0usize;
        let (mut cells, mut exits) = (0usize, 0usize);
        let mut targets = std::collections::BTreeSet::new();
        for (code, method) in golden_bodies(Lowering::Optimized) {
            for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
                for copy in [baseline::BodyCopy::Lean, baseline::BodyCopy::Twin] {
                    let assembled = |annotate| {
                        let settings = CompileSettings {
                            counting: false,
                            futures_exit: false,
                            annotate,
                            literal_base: None,
                        };
                        assemble(
                            abi,
                            settings,
                            &code,
                            FeedbackBase::from_raw(0),
                            method.as_ref(),
                            copy,
                        )
                    };
                    let (Ok(plain), Ok(listed)) = (assembled(false), assembled(true)) else {
                        continue;
                    };
                    assert_eq!(
                        plain.code.bytes,
                        listed.code.bytes,
                        "{abi:?} {copy:?}\n{}",
                        crate::bytecode::disassemble(&code, "body")
                    );
                    assert!(plain.annotations.is_empty() && plain.positions.is_empty());
                    let instructions = listed
                        .positions
                        .iter()
                        .filter(|(_, position)| matches!(position, Position::Instruction { .. }))
                        .count();
                    assert_eq!(
                        instructions,
                        code.instruction_count(),
                        "a position per instruction"
                    );
                    assert!(listed.positions.is_sorted_by_key(|(offset, _)| *offset));
                    assert!(listed.annotations.is_sorted_by_key(|(offset, _)| *offset));
                    cells += listed
                        .annotations
                        .iter()
                        .filter(|(_, annotation)| matches!(annotation, Annotation::Cell { .. }))
                        .count();
                    exits += listed
                        .annotations
                        .iter()
                        .filter(|(_, annotation)| matches!(annotation, Annotation::Exit { .. }))
                        .count();
                    targets.extend(listed.annotations.iter().filter_map(|(_, annotation)| {
                        match annotation {
                            Annotation::Target(name) => Some(*name),
                            _ => None,
                        }
                    }));
                    annotated += 1;
                }
            }
        }
        assert!(annotated > 10_000, "only {annotated} bodies");
        assert!(cells > 0 && exits > 0, "{cells} cells, {exits} exits");
        // Every indirect call or jump to no stub, leaf or cell is named.
        for target in ["initializer-callee", "forcing-callee", "twin"] {
            assert!(targets.contains(target), "{target} among {targets:?}");
        }
    }

    /// Every byte of a body that depends on the feedback base it is
    /// assembled against lies in a place it lists, whichever instruction and
    /// convention it is of: a body assembled at one base and rewritten to
    /// another is the body assembled there, lean and twin, also where
    /// AArch64 names a cell through its scratch register.
    // spec: vm.machine.moved-base-rewrites-code
    #[test]
    fn a_body_rewritten_to_another_base_is_the_one_assembled_there() {
        let (mut cells, mut closures) = (0usize, 0usize);
        for (code, method) in golden_bodies(Lowering::Optimized) {
            for abi in [Abi::Windows64, Abi::SystemV, Abi::Aapcs64] {
                for copy in [baseline::BodyCopy::Lean, baseline::BodyCopy::Twin] {
                    let assembled = |base| {
                        let settings = CompileSettings {
                            counting: false,
                            futures_exit: false,
                            annotate: false,
                            literal_base: None,
                        };
                        let base = FeedbackBase::from_raw(base);
                        assemble(abi, settings, &code, base, method.as_ref(), copy).ok()
                    };
                    for (old, new) in [(400_000, 3), (900_000, 700_000)] {
                        let (Some(mut body), Some(there)) = (assembled(old), assembled(new)) else {
                            continue;
                        };
                        assert_eq!(body.site_places, there.site_places);
                        super::site_places::rewrite(
                            abi,
                            &mut body.code.bytes,
                            &body.site_places,
                            |site| site - old + new,
                            FeedbackBase::from_raw(new),
                        );
                        assert_eq!(
                            body.code.bytes,
                            there.code.bytes,
                            "{abi:?} {copy:?}\n{}",
                            crate::bytecode::disassemble(&code, "body")
                        );
                        for place in &body.site_places {
                            match place.kind {
                                super::site_places::SitePlaceKind::Cell => cells += 1,
                                super::site_places::SitePlaceKind::ClosureBase => closures += 1,
                            }
                        }
                    }
                }
            }
        }
        assert!(
            cells > 0 && closures > 0,
            "{cells} cells, {closures} closures"
        );
    }

    /// An initializer invocation jumps over nothing: the hit of its cell
    /// falls into the callee's call and the call returns into the code
    /// after the instruction, the deciding leaf's call and the store of a
    /// record that runs no code out of line. A jump right after the return
    /// made a chain of initializers a tenth slower at some places of its
    /// code (`execution.md`, "The one stack, measured 2026-12-25"). Read
    /// off the AArch64 code, whose instructions are words of one size: the
    /// hit's own walk jumps, but nothing in the straight line jumps to where
    /// the leaf's path joins it before the call.
    #[test]
    fn an_initializer_call_has_no_jump_beside_it() {
        use crate::trace_events::{Annotation, Position};
        /// `b`, an unconditional branch without a link, by its top six bits.
        const BRANCH: u32 = 0b00_0101;
        /// The target of the `b` at `offset`: its low 26 bits, signed,
        /// count words from it.
        fn target_of(word: u32, offset: usize) -> Option<usize> {
            let words = (word << 6).cast_signed() >> 6;
            (word >> 26 == BRANCH).then(|| {
                offset
                    .checked_add_signed(words as isize * 4)
                    .expect("a branch within the body")
            })
        }
        let mut calls = 0usize;
        for (code, method) in golden_bodies(Lowering::Optimized) {
            let settings = CompileSettings {
                counting: false,
                futures_exit: false,
                annotate: true,
                literal_base: None,
            };
            let Ok(listed) = assemble(
                Abi::Aapcs64,
                settings,
                &code,
                FeedbackBase::from_raw(0),
                method.as_ref(),
                baseline::BodyCopy::Lean,
            ) else {
                continue;
            };
            let annotated = |wanted: Annotation| -> Vec<usize> {
                listed
                    .annotations
                    .iter()
                    .filter(|(_, annotation)| *annotation == wanted)
                    .map(|&(offset, _)| offset as usize)
                    .collect()
            };
            // The targets of the unconditional branches from `start` to `end`.
            let jumps = |start: usize, end: usize| {
                listed.code.bytes[start..end]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter_map(|(index, word)| {
                        target_of(u32::from_le_bytes(*word), start + index * 4)
                    })
                    .collect::<Vec<usize>>()
            };
            let positions = || {
                listed
                    .positions
                    .iter()
                    .map(|&(offset, position)| (offset as usize, position))
            };
            let body = || crate::bytecode::disassemble(&code, "body");
            let leaves = annotated(Annotation::Leaf("initializer"));
            let callees = annotated(Annotation::Target("initializer-callee"));
            assert_eq!(leaves.len(), callees.len(), "a leaf a call\n{}", body());
            // The paths out of line are laid out in the order of their
            // instructions.
            for (leaf, callee) in leaves.into_iter().zip(callees) {
                assert!(
                    positions().any(|(offset, position)| {
                        position == Position::OutOfLine && offset <= leaf
                    }),
                    "the leaf at {leaf} lies in the straight line\n{}",
                    body()
                );
                let start = positions()
                    .map(|(offset, _)| offset)
                    .take_while(|&offset| offset <= callee)
                    .last()
                    .expect("a call lies in an instruction");
                let end = positions()
                    .map(|(offset, _)| offset)
                    .find(|&offset| offset > callee)
                    .expect("a body with a call has a position after it");
                let join = *jumps(leaf, listed.code.bytes.len() / 4 * 4)
                    .first()
                    .expect("the leaf's path goes back");
                assert!(
                    start < join && join <= callee,
                    "the leaf at {leaf} joins at {join}, the call at {callee}\n{}",
                    body()
                );
                assert!(
                    jumps(start, callee)
                        .iter()
                        .all(|target| !(join..=callee).contains(target)),
                    "a jump to the call at {callee}\n{}",
                    body()
                );
                assert!(
                    jumps(callee, end).is_empty(),
                    "a jump after the call at {callee}\n{}",
                    body()
                );
                calls += 1;
            }
        }
        assert!(calls > 100, "only {calls} calls");
    }

    #[test]
    fn every_golden_body_compiles_for_aapcs64() {
        let mut compiled = 0usize;
        let mut failures = Vec::new();
        for lowering in [Lowering::Optimized, Lowering::Reference] {
            for (code, method) in golden_bodies(lowering) {
                for counting in [false, true] {
                    let settings = CompileSettings {
                        counting,
                        futures_exit: false,
                        annotate: false,
                        literal_base: None,
                    };
                    for copy in [baseline::BodyCopy::Lean, baseline::BodyCopy::Twin] {
                        match assemble(
                            Abi::Aapcs64,
                            settings,
                            &code,
                            FeedbackBase::from_raw(0),
                            method.as_ref(),
                            copy,
                        ) {
                            Ok(body) => {
                                assert_eq!(body.code.bytes.len() % 4, 0);
                                compiled += 1;
                            }
                            Err(refusal) => failures.push(format!(
                                "{lowering:?} {copy:?} counting {counting}: {refusal:?}\n{}",
                                crate::bytecode::disassemble(&code, "body")
                            )),
                        }
                    }
                }
            }
        }
        for failure in failures.iter().take(3) {
            eprintln!("{failure}");
        }
        assert!(failures.is_empty(), "{} bodies failed", failures.len());
        eprintln!("{compiled} bodies compiled");
        assert!(compiled > 10_000, "only {compiled} bodies");
    }
}
